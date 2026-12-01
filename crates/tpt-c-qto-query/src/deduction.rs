// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Wall-minus-openings deduction, and source-traceable aggregates.
//!
//! Openings are summed **per host wall before** the walls are joined to them. If the
//! join came first, a wall with several openings would repeat its gross area once
//! per opening, and the gross area would be counted several times. Aggregating first
//! gives one deduction per wall, so the join adds nothing to the walls' area.
//!
//! Only openings above [`MIN_DEDUCTED_OPENING_M2`] are deducted. Smaller openings
//! are ignored, as the usual takeoff convention says.

use std::collections::HashMap;

use crate::{group_sum, Column, Key, QueryError, Table};

/// Openings at or below this area, in square metres, are not deducted from walls.
pub const MIN_DEDUCTED_OPENING_M2: f64 = 1.0;

/// Column names used by [`net_wall_area`].
#[derive(Clone, Copy, Debug)]
pub struct WallColumns<'a> {
    /// Wall identifier (text).
    pub wall_id: &'a str,
    /// Gross wall area (float).
    pub gross_area: &'a str,
    /// Source identifier carried to the result, usually the IFC GUID (text).
    pub source_id: &'a str,
    /// Material name, for the precondition check (text), if the walls have one.
    pub material: Option<&'a str>,
}

/// Column names used by [`net_wall_area`] for the openings table.
#[derive(Clone, Copy, Debug)]
pub struct OpeningColumns<'a> {
    /// Host wall identifier (text), matching [`WallColumns::wall_id`].
    pub host_id: &'a str,
    /// Opening area (float).
    pub area: &'a str,
}

/// Compute each wall's net area after deducting its openings.
///
/// Returns a table with `wall_id`, `source_id`, `gross_area`, `deducted_area` and
/// `net_area`. Every wall appears once, and walls with no deductible openings have a
/// deduction of zero. Openings whose host is not a wall are ignored.
///
/// # Errors
///
/// Returns [`QueryError::Precondition`] if a wall has an empty material name, when
/// the material column is given. Other errors are the usual column and type errors.
pub fn net_wall_area(
    walls: &Table,
    wall_cols: WallColumns<'_>,
    openings: &Table,
    opening_cols: OpeningColumns<'_>,
) -> Result<Table, QueryError> {
    if let Some(material) = wall_cols.material {
        if let Column::Text(names) = walls.column(material)? {
            if let Some(i) = names.iter().position(|m| m.trim().is_empty()) {
                let id = wall_text(walls, wall_cols.wall_id, i)?;
                return Err(QueryError::Precondition(format!(
                    "wall `{id}` has no material; its net area cannot be checked"
                )));
            }
        } else {
            return Err(QueryError::WrongType {
                column: material.to_string(),
                expected: "a text column",
                found: "a non-text column",
            });
        }
    }

    // 1. Deductible openings, aggregated per host wall. This is the step that avoids
    //    double-counting: one deduction per wall before any join.
    let area_values = match openings.column(opening_cols.area)? {
        Column::F64(v) => v.clone(),
        _ => {
            return Err(QueryError::WrongType {
                column: opening_cols.area.to_string(),
                expected: "a float column",
                found: "a non-float column",
            })
        }
    };
    let deductible: Vec<bool> = area_values
        .iter()
        .map(|&a| a > MIN_DEDUCTED_OPENING_M2)
        .collect();
    let per_host = group_sum(
        openings,
        opening_cols.host_id,
        opening_cols.area,
        Some(&deductible),
    )?;
    let deducted: HashMap<Key, f64> = per_host.into_iter().map(|g| (g.key, g.sum)).collect();

    // 2. Left join each wall to its aggregated deduction.
    let wall_count = walls.rows();
    let mut ids = Vec::with_capacity(wall_count);
    let mut sources = Vec::with_capacity(wall_count);
    let mut gross = Vec::with_capacity(wall_count);
    let mut deduct = Vec::with_capacity(wall_count);
    let mut net = Vec::with_capacity(wall_count);
    let gross_values = match walls.column(wall_cols.gross_area)? {
        Column::F64(v) => v.clone(),
        _ => {
            return Err(QueryError::WrongType {
                column: wall_cols.gross_area.to_string(),
                expected: "a float column",
                found: "a non-float column",
            })
        }
    };
    for (i, &g) in gross_values.iter().enumerate() {
        let id = wall_text(walls, wall_cols.wall_id, i)?;
        let key = Key::Text(id.clone());
        let d = deducted.get(&key).copied().unwrap_or(0.0);
        ids.push(id);
        sources.push(wall_text(walls, wall_cols.source_id, i)?);
        gross.push(g);
        deduct.push(d);
        net.push(g - d);
    }

    let mut out = Table::new("net_walls", wall_count);
    out.add_column("wall_id", Column::Text(ids))?;
    out.add_column("source_id", Column::Text(sources))?;
    out.add_column("gross_area", Column::F64(gross))?;
    out.add_column("deducted_area", Column::F64(deduct))?;
    out.add_column("net_area", Column::F64(net))?;
    Ok(out)
}

/// Text value at row `i` of a text column, with the column's name in the error.
fn wall_text(table: &Table, column: &str, i: usize) -> Result<String, QueryError> {
    match table.column(column)? {
        Column::Text(v) => v.get(i).cloned().ok_or(QueryError::MaskLength {
            expected: table.rows(),
            found: v.len(),
        }),
        Column::Int(v) => v
            .get(i)
            .map(|x| x.to_string())
            .ok_or(QueryError::MaskLength {
                expected: table.rows(),
                found: v.len(),
            }),
        Column::F64(_) => Err(QueryError::WrongType {
            column: column.to_string(),
            expected: "a text or integer column",
            found: "a float column",
        }),
    }
}

/// One aggregated total with the source identifiers that produced it.
#[derive(Clone, Debug, PartialEq)]
pub struct TracedGroup {
    /// The grouping key.
    pub key: Key,
    /// `SUM` of the value column.
    pub sum: f64,
    /// `COUNT(*)` of the group.
    pub count: usize,
    /// Source identifiers (for example IFC GUIDs) of every row in the group, in row order.
    pub sources: Vec<String>,
}

/// `GROUP BY key` with a sum, and the source identifier of every contributing row.
///
/// Each aggregated total can therefore be traced back to the elements behind it.
///
/// # Errors
///
/// Returns the usual column and type errors, or a mask-length error.
pub fn group_sum_traced(
    table: &Table,
    key_column: &str,
    value_column: &str,
    source_column: &str,
    mask: Option<&[bool]>,
) -> Result<Vec<TracedGroup>, QueryError> {
    let groups = group_sum(table, key_column, value_column, mask)?;
    let keys = table.column(key_column)?;
    let sources = table.column(source_column)?;
    let mut out = Vec::with_capacity(groups.len());
    for g in groups {
        let mut src = Vec::with_capacity(g.count);
        for i in 0..table.rows() {
            if mask.is_some_and(|m| !m[i]) {
                continue;
            }
            let row_key = match keys {
                Column::Text(v) => Key::Text(v[i].clone()),
                Column::Int(v) => Key::Int(v[i]),
                Column::F64(_) => continue,
            };
            if row_key == g.key {
                src.push(source_text(sources, i)?);
            }
        }
        out.push(TracedGroup {
            key: g.key,
            sum: g.sum,
            count: g.count,
            sources: src,
        });
    }
    Ok(out)
}

fn source_text(column: &Column, i: usize) -> Result<String, QueryError> {
    match column {
        Column::Text(v) => Ok(v[i].clone()),
        Column::Int(v) => Ok(v[i].to_string()),
        Column::F64(_) => Err(QueryError::WrongType {
            column: "source".into(),
            expected: "a text or integer column",
            found: "a float column",
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walls() -> Table {
        let mut t = Table::new("walls", 3);
        t.add_column(
            "id",
            Column::Text(vec!["W1".into(), "W2".into(), "W3".into()]),
        )
        .unwrap();
        t.add_column(
            "guid",
            Column::Text(vec!["g1".into(), "g2".into(), "g3".into()]),
        )
        .unwrap();
        t.add_column("gross", Column::F64(vec![30.0, 20.0, 10.0]))
            .unwrap();
        t.add_column(
            "material",
            Column::Text(vec!["Concrete".into(), "Concrete".into(), "Block".into()]),
        )
        .unwrap();
        t
    }

    fn openings() -> Table {
        let mut t = Table::new("openings", 5);
        t.add_column(
            "host",
            Column::Text(vec![
                "W1".into(),
                "W1".into(),
                "W1".into(),
                "W2".into(),
                "W9".into(),
            ]),
        )
        .unwrap();
        // W1 has two deductible windows (2.0 and 1.5) and one small door (0.5), which
        // is not deducted. W2 has a 3.0 window. W9 is not a wall.
        t.add_column("area", Column::F64(vec![2.0, 1.5, 0.5, 3.0, 4.0]))
            .unwrap();
        t
    }

    fn cols() -> (WallColumns<'static>, OpeningColumns<'static>) {
        (
            WallColumns {
                wall_id: "id",
                gross_area: "gross",
                source_id: "guid",
                material: Some("material"),
            },
            OpeningColumns {
                host_id: "host",
                area: "area",
            },
        )
    }

    #[test]
    fn each_wall_is_deducted_once_and_small_openings_are_kept() {
        let (wc, oc) = cols();
        let net = net_wall_area(&walls(), wc, &openings(), oc).unwrap();
        let gross = match net.column("gross_area").unwrap() {
            Column::F64(v) => v.clone(),
            _ => unreachable!(),
        };
        let deducted = match net.column("deducted_area").unwrap() {
            Column::F64(v) => v.clone(),
            _ => unreachable!(),
        };
        let net_area = match net.column("net_area").unwrap() {
            Column::F64(v) => v.clone(),
            _ => unreachable!(),
        };
        assert_eq!(gross, vec![30.0, 20.0, 10.0], "gross is never repeated");
        assert_eq!(deducted, vec![3.5, 3.0, 0.0]);
        assert_eq!(net_area, vec![26.5, 17.0, 10.0]);
    }

    #[test]
    fn guids_travel_with_each_wall() {
        let (wc, oc) = cols();
        let net = net_wall_area(&walls(), wc, &openings(), oc).unwrap();
        match net.column("source_id").unwrap() {
            Column::Text(v) => assert_eq!(v, &vec!["g1", "g2", "g3"]),
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_wall_without_a_material_fails_the_precondition() {
        let mut w = walls();
        let mut bad = Table::new("walls", 3);
        bad.add_column("id", w.column("id").unwrap().clone())
            .unwrap();
        bad.add_column("guid", w.column("guid").unwrap().clone())
            .unwrap();
        bad.add_column("gross", w.column("gross").unwrap().clone())
            .unwrap();
        bad.add_column(
            "material",
            Column::Text(vec!["Concrete".into(), "".into(), "Block".into()]),
        )
        .unwrap();
        w = bad;
        let (wc, oc) = cols();
        match net_wall_area(&w, wc, &openings(), oc) {
            Err(QueryError::Precondition(msg)) => assert!(msg.contains("W2"), "{msg}"),
            other => panic!("expected a precondition error, got {other:?}"),
        }
    }

    #[test]
    fn traced_totals_list_the_contributing_sources() {
        let mut t = Table::new("elements", 3);
        t.add_column(
            "level",
            Column::Text(vec!["L1".into(), "L1".into(), "L2".into()]),
        )
        .unwrap();
        t.add_column("volume", Column::F64(vec![1.0, 2.0, 4.0]))
            .unwrap();
        t.add_column(
            "guid",
            Column::Text(vec!["a".into(), "b".into(), "c".into()]),
        )
        .unwrap();
        let groups = group_sum_traced(&t, "level", "volume", "guid", None).unwrap();
        assert_eq!(groups[0].sum, 3.0);
        assert_eq!(groups[0].sources, vec!["a", "b"]);
        assert_eq!(groups[1].sources, vec!["c"]);
        let mask = [true, false, true];
        let filtered = group_sum_traced(&t, "level", "volume", "guid", Some(&mask)).unwrap();
        assert_eq!(filtered[0].sources, vec!["a"]);
    }
}
