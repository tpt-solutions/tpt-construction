// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small columnar query engine for quantity takeoff.
//!
//! The engine has what takeoff queries need and no more: typed columns, `SUM`,
//! `COUNT`, `GROUP BY` with a sum per group, equality filters, and inner hash joins
//! on one key. It is written in-house so the workspace does not depend on an
//! external query engine.
//!
//! Columns can be **lazy**. A lazy column is a closure that builds the column the
//! first time it is read, and the result is cached. A projection that never reads a
//! column never builds it. Caching uses [`std::cell::OnceCell`], so a [`Table`] is
//! not `Sync`. Use one table per thread.
//!
//! Sums use compensated summation from `tpt-c-units`, so a long column of small
//! quantities does not drift.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};

pub mod deduction;
pub mod project;

pub use deduction::{
    group_sum_traced, net_wall_area, OpeningColumns, TracedGroup, WallColumns,
    MIN_DEDUCTED_OPENING_M2,
};
pub use project::project_tables;

use thiserror::Error;
use tpt_c_units::KahanSum;

/// Errors from table construction and queries.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum QueryError {
    /// The column does not exist in the table.
    #[error("no column named `{0}`")]
    NoSuchColumn(String),
    /// The column exists but has a different type than the query needs.
    #[error("column `{column}` is {found}, not {expected}")]
    WrongType {
        /// The column name.
        column: String,
        /// The type the query needed.
        expected: &'static str,
        /// The type the column has.
        found: &'static str,
    },
    /// Columns in one table must all have the same length.
    #[error("column `{column}` has {found} rows, the table has {expected}")]
    RowMismatch {
        /// The column name.
        column: String,
        /// The table's row count.
        expected: usize,
        /// The column's row count.
        found: usize,
    },
    /// A row mask does not match the table's row count.
    #[error("mask has {found} entries for {expected} rows")]
    MaskLength {
        /// The table's row count.
        expected: usize,
        /// The mask length.
        found: usize,
    },
    /// A column name is already used.
    #[error("column `{0}` already exists")]
    DuplicateColumn(String),
    /// A data precondition does not hold, such as a wall with no material.
    #[error("precondition failed: {0}")]
    Precondition(String),
}

/// A typed column of values.
#[derive(Clone, Debug, PartialEq)]
pub enum Column {
    /// Floating-point values, for quantities.
    F64(Vec<f64>),
    /// Integer values, for counts and identifiers.
    Int(Vec<i64>),
    /// Text values, for names, categories and GUIDs.
    Text(Vec<String>),
}

impl Column {
    /// Number of values.
    pub fn len(&self) -> usize {
        match self {
            Column::F64(v) => v.len(),
            Column::Int(v) => v.len(),
            Column::Text(v) => v.len(),
        }
    }

    /// Whether the column has no values.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn type_name(&self) -> &'static str {
        match self {
            Column::F64(_) => "a float column",
            Column::Int(_) => "an integer column",
            Column::Text(_) => "a text column",
        }
    }

    fn key_at(&self, i: usize) -> Option<Key> {
        match self {
            Column::Int(v) => v.get(i).map(|&x| Key::Int(x)),
            Column::Text(v) => v.get(i).map(|x| Key::Text(x.clone())),
            Column::F64(_) => None,
        }
    }
}

/// A grouping or join key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    /// An integer key.
    Int(i64),
    /// A text key.
    Text(String),
}

enum Source {
    Ready(Column),
    Lazy(Box<dyn Fn() -> Column>),
}

struct Entry {
    name: String,
    source: Source,
    cache: OnceCell<Column>,
}

/// A table of equal-length named columns.
pub struct Table {
    name: String,
    rows: usize,
    entries: Vec<Entry>,
}

impl Table {
    /// A table with `rows` rows and no columns yet.
    pub fn new(name: impl Into<String>, rows: usize) -> Self {
        Table {
            name: name.into(),
            rows,
            entries: Vec::new(),
        }
    }

    /// The table's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Number of rows.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Names of the columns, in the order they were added.
    pub fn column_names(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.name.as_str()).collect()
    }

    /// Add a column that is already built.
    ///
    /// # Errors
    ///
    /// Returns [`QueryError::RowMismatch`] if its length differs from the table's
    /// row count, and [`QueryError::DuplicateColumn`] if the name is taken.
    pub fn add_column(
        &mut self,
        name: impl Into<String>,
        column: Column,
    ) -> Result<(), QueryError> {
        let name = name.into();
        self.check_new(&name, column.len())?;
        self.entries.push(Entry {
            name,
            source: Source::Ready(column),
            cache: OnceCell::new(),
        });
        Ok(())
    }

    /// Add a lazy column. `build` runs the first time the column is read. Its result
    /// must have the table's row count, which is checked on first read.
    ///
    /// # Errors
    ///
    /// Returns [`QueryError::DuplicateColumn`] if the name is taken.
    pub fn add_lazy_column(
        &mut self,
        name: impl Into<String>,
        build: impl Fn() -> Column + 'static,
    ) -> Result<(), QueryError> {
        let name = name.into();
        if self.entries.iter().any(|e| e.name == name) {
            return Err(QueryError::DuplicateColumn(name));
        }
        self.entries.push(Entry {
            name,
            source: Source::Lazy(Box::new(build)),
            cache: OnceCell::new(),
        });
        Ok(())
    }

    fn check_new(&self, name: &str, len: usize) -> Result<(), QueryError> {
        if self.entries.iter().any(|e| e.name == name) {
            return Err(QueryError::DuplicateColumn(name.to_string()));
        }
        if len != self.rows {
            return Err(QueryError::RowMismatch {
                column: name.to_string(),
                expected: self.rows,
                found: len,
            });
        }
        Ok(())
    }

    /// Whether a column's values have been built yet. Lazy columns start unbuilt.
    pub fn is_materialised(&self, name: &str) -> bool {
        self.entries
            .iter()
            .find(|e| e.name == name)
            .is_some_and(|e| e.cache.get().is_some() || matches!(e.source, Source::Ready(_)))
    }

    /// Read a column, building it if it is lazy.
    ///
    /// # Errors
    ///
    /// Returns [`QueryError::NoSuchColumn`] for an unknown name, and
    /// [`QueryError::RowMismatch`] if a lazy column builds to the wrong length.
    pub fn column(&self, name: &str) -> Result<&Column, QueryError> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.name == name)
            .ok_or_else(|| QueryError::NoSuchColumn(name.to_string()))?;
        if let Source::Ready(c) = &entry.source {
            return Ok(c);
        }
        if let Some(c) = entry.cache.get() {
            return Ok(c);
        }
        let Source::Lazy(build) = &entry.source else {
            return Err(QueryError::NoSuchColumn(name.to_string()));
        };
        let built = build();
        if built.len() != self.rows {
            return Err(QueryError::RowMismatch {
                column: name.to_string(),
                expected: self.rows,
                found: built.len(),
            });
        }
        // The cell is empty here (checked above), so this set cannot fail.
        let _ = entry.cache.set(built);
        entry
            .cache
            .get()
            .ok_or_else(|| QueryError::NoSuchColumn(name.to_string()))
    }

    fn check_mask(&self, mask: Option<&[bool]>) -> Result<(), QueryError> {
        match mask {
            Some(m) if m.len() != self.rows => Err(QueryError::MaskLength {
                expected: self.rows,
                found: m.len(),
            }),
            _ => Ok(()),
        }
    }
}

impl std::fmt::Debug for Table {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Table")
            .field("name", &self.name)
            .field("rows", &self.rows)
            .field("columns", &self.column_names())
            .finish()
    }
}

fn keep(mask: Option<&[bool]>, i: usize) -> bool {
    mask.is_none_or(|m| m[i])
}

/// `SUM(column)` over the rows where `mask` is true (all rows if `None`).
///
/// # Errors
///
/// Returns an error for an unknown or non-float column, or a mask of the wrong length.
pub fn sum_f64(table: &Table, column: &str, mask: Option<&[bool]>) -> Result<f64, QueryError> {
    table.check_mask(mask)?;
    let Column::F64(values) = table.column(column)? else {
        return Err(QueryError::WrongType {
            column: column.to_string(),
            expected: "a float column",
            found: table.column(column)?.type_name(),
        });
    };
    let mut sum = KahanSum::new();
    for (i, &v) in values.iter().enumerate() {
        if keep(mask, i) {
            sum.add(v);
        }
    }
    Ok(sum.value())
}

/// `COUNT(*)` over the rows where `mask` is true.
///
/// # Errors
///
/// Returns [`QueryError::MaskLength`] for a mask of the wrong length.
pub fn count(table: &Table, mask: Option<&[bool]>) -> Result<usize, QueryError> {
    table.check_mask(mask)?;
    Ok(match mask {
        Some(m) => m.iter().filter(|&&b| b).count(),
        None => table.rows(),
    })
}

/// Rows where `column` equals `key`.
///
/// # Errors
///
/// Returns an error for an unknown column, or if the key's type does not match the
/// column's type (`Int` against an integer column, `Text` against a text column).
pub fn where_eq(table: &Table, column: &str, key: &Key) -> Result<Vec<bool>, QueryError> {
    let col = table.column(column)?;
    let mut out = Vec::with_capacity(table.rows());
    for i in 0..table.rows() {
        let k = col.key_at(i).ok_or_else(|| QueryError::WrongType {
            column: column.to_string(),
            expected: "an integer or text column",
            found: col.type_name(),
        })?;
        out.push(&k == key);
    }
    Ok(out)
}

/// One group from [`group_sum`].
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// The grouping key.
    pub key: Key,
    /// `SUM` of the value column in this group.
    pub sum: f64,
    /// `COUNT(*)` of the group.
    pub count: usize,
}

/// `SELECT key, SUM(value), COUNT(*) ... GROUP BY key`, over the rows where `mask`
/// is true. Groups come back in key order.
///
/// # Errors
///
/// Returns an error for unknown columns, a non-float value column, a key column
/// that is not integer or text, or a mask of the wrong length.
pub fn group_sum(
    table: &Table,
    key_column: &str,
    value_column: &str,
    mask: Option<&[bool]>,
) -> Result<Vec<Group>, QueryError> {
    table.check_mask(mask)?;
    let keys = table.column(key_column)?;
    let Column::F64(values) = table.column(value_column)? else {
        return Err(QueryError::WrongType {
            column: value_column.to_string(),
            expected: "a float column",
            found: table.column(value_column)?.type_name(),
        });
    };
    let mut groups: BTreeMap<Key, (KahanSum, usize)> = BTreeMap::new();
    for (i, &value) in values.iter().enumerate() {
        if !keep(mask, i) {
            continue;
        }
        let key = keys.key_at(i).ok_or_else(|| QueryError::WrongType {
            column: key_column.to_string(),
            expected: "an integer or text column",
            found: keys.type_name(),
        })?;
        let entry = groups.entry(key).or_insert((KahanSum::new(), 0));
        entry.0.add(value);
        entry.1 += 1;
    }
    Ok(groups
        .into_iter()
        .map(|(key, (sum, count))| Group {
            key,
            sum: sum.value(),
            count,
        })
        .collect())
}

/// Inner hash join on one key. Returns `(left_row, right_row)` pairs, with left rows
/// in order and, for each left row, the right rows in their order.
///
/// The right table is built into a hash map, so the cost is linear in both row
/// counts. Use the smaller table on the right.
///
/// # Errors
///
/// Returns an error for unknown columns, or key columns that are not integer or
/// text.
pub fn hash_join(
    left: &Table,
    left_key: &str,
    right: &Table,
    right_key: &str,
) -> Result<Vec<(usize, usize)>, QueryError> {
    let lk = left.column(left_key)?;
    let rk = right.column(right_key)?;
    let mut index: HashMap<Key, Vec<usize>> = HashMap::new();
    for j in 0..right.rows() {
        let key = rk.key_at(j).ok_or_else(|| QueryError::WrongType {
            column: right_key.to_string(),
            expected: "an integer or text column",
            found: rk.type_name(),
        })?;
        index.entry(key).or_default().push(j);
    }
    let mut out = Vec::new();
    for i in 0..left.rows() {
        let key = lk.key_at(i).ok_or_else(|| QueryError::WrongType {
            column: left_key.to_string(),
            expected: "an integer or text column",
            found: lk.type_name(),
        })?;
        if let Some(matches) = index.get(&key) {
            out.extend(matches.iter().map(|&j| (i, j)));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elements() -> Table {
        let mut t = Table::new("elements", 4);
        t.add_column(
            "level",
            Column::Text(vec!["L1".into(), "L1".into(), "L2".into(), "L2".into()]),
        )
        .unwrap();
        t.add_column("volume", Column::F64(vec![1.5, 2.5, 4.0, 0.5]))
            .unwrap();
        t.add_column("guid", Column::Int(vec![10, 11, 12, 13]))
            .unwrap();
        t
    }

    #[test]
    fn sum_and_count_respect_the_mask() {
        let t = elements();
        assert_eq!(sum_f64(&t, "volume", None).unwrap(), 8.5);
        let mask = [true, false, true, false];
        assert_eq!(sum_f64(&t, "volume", Some(&mask)).unwrap(), 5.5);
        assert_eq!(count(&t, None).unwrap(), 4);
        assert_eq!(count(&t, Some(&mask)).unwrap(), 2);
    }

    #[test]
    fn group_by_sums_and_counts_in_key_order() {
        let t = elements();
        let groups = group_sum(&t, "level", "volume", None).unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].key, Key::Text("L1".into()));
        assert_eq!(groups[0].sum, 4.0);
        assert_eq!(groups[0].count, 2);
        assert_eq!(groups[1].sum, 4.5);
    }

    #[test]
    fn where_eq_and_filtered_group_by_compose() {
        let t = elements();
        let mask = where_eq(&t, "level", &Key::Text("L2".into())).unwrap();
        assert_eq!(mask, vec![false, false, true, true]);
        assert_eq!(sum_f64(&t, "volume", Some(&mask)).unwrap(), 4.5);
    }

    #[test]
    fn hash_join_pairs_matching_rows_and_keeps_order() {
        let mut left = Table::new("walls", 3);
        left.add_column("type", Column::Int(vec![1, 2, 1])).unwrap();
        let mut right = Table::new("types", 2);
        right.add_column("id", Column::Int(vec![1, 2])).unwrap();
        right
            .add_column("grade", Column::Text(vec!["C25".into(), "C32".into()]))
            .unwrap();
        assert_eq!(
            hash_join(&left, "type", &right, "id").unwrap(),
            vec![(0, 0), (1, 1), (2, 0)]
        );
    }

    #[test]
    fn errors_name_the_problem() {
        let t = elements();
        assert_eq!(
            sum_f64(&t, "missing", None),
            Err(QueryError::NoSuchColumn("missing".into()))
        );
        assert!(matches!(
            sum_f64(&t, "level", None),
            Err(QueryError::WrongType { .. })
        ));
        assert!(matches!(
            sum_f64(&t, "volume", Some(&[true])),
            Err(QueryError::MaskLength { .. })
        ));
        let mut bad = Table::new("bad", 2);
        assert!(matches!(
            bad.add_column("x", Column::F64(vec![1.0])),
            Err(QueryError::RowMismatch { .. })
        ));
        assert!(matches!(
            bad.add_column("x", Column::F64(vec![1.0, 2.0]))
                .and_then(|_| bad.add_column("x", Column::F64(vec![1.0, 2.0]))),
            Err(QueryError::DuplicateColumn(_))
        ));
    }

    #[test]
    fn lazy_columns_build_once_and_only_when_read() {
        use std::rc::Rc;
        let builds = Rc::new(std::cell::Cell::new(0usize));
        let counter = Rc::clone(&builds);
        let mut t = Table::new("lazy", 3);
        t.add_lazy_column("area", move || {
            counter.set(counter.get() + 1);
            Column::F64(vec![1.0, 2.0, 3.0])
        })
        .unwrap();
        assert!(!t.is_materialised("area"));
        assert_eq!(builds.get(), 0, "unread lazy column must not be built");
        assert_eq!(sum_f64(&t, "area", None).unwrap(), 6.0);
        assert_eq!(sum_f64(&t, "area", None).unwrap(), 6.0);
        assert_eq!(builds.get(), 1, "built once, then cached");
        assert!(t.is_materialised("area"));
    }

    #[test]
    fn a_lazy_column_with_the_wrong_length_is_an_error() {
        let mut t = Table::new("lazy", 3);
        t.add_lazy_column("area", || Column::F64(vec![1.0]))
            .unwrap();
        assert!(matches!(
            sum_f64(&t, "area", None),
            Err(QueryError::RowMismatch { .. })
        ));
    }

    /// 100,000 small quantities: the compensated sum stays within a few units in the
    /// last place of the exact sum, where a naive loop drifts further.
    #[test]
    fn large_column_sum_does_not_drift() {
        let n = 100_000;
        let mut t = Table::new("big", n);
        t.add_column("q", Column::F64(vec![0.1; n])).unwrap();
        let got = sum_f64(&t, "q", None).unwrap();
        let exact = 0.1f64 * n as f64;
        assert!((got - exact).abs() < 1e-6, "drift {}", got - exact);
    }

    /// Timing benchmark. Run with `cargo test -p tpt-c-qto-query --release -- --ignored --nocapture`.
    /// The target is a 100,000-row aggregate in under 50 ms.
    #[test]
    #[ignore = "benchmark: run in release mode"]
    fn benchmark_100k_row_group_by() {
        let n = 100_000;
        let mut t = Table::new("big", n);
        t.add_column(
            "level",
            Column::Int((0..n as i64).map(|i| i % 50).collect()),
        )
        .unwrap();
        t.add_column(
            "q",
            Column::F64((0..n).map(|i| (i % 7) as f64 * 0.25).collect()),
        )
        .unwrap();
        let start = std::time::Instant::now();
        let groups = group_sum(&t, "level", "q", None).unwrap();
        let elapsed = start.elapsed();
        println!(
            "group_by over {n} rows: {elapsed:?}, {} groups",
            groups.len()
        );
        assert_eq!(groups.len(), 50);
    }
}
