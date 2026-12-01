// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reader for the Point Cloud Library (PCD) format, version 0.7.
//!
//! `DATA ascii` and `DATA binary` (little-endian) are supported.
//! `DATA binary_compressed` is reported as [`PointCloudError::Unsupported`]
//! because it needs an LZF decoder this crate does not carry.

use crate::{Point, PointCloud, PointCloudError};

/// Largest header the reader will scan before giving up.
const MAX_HEADER_BYTES: usize = 1 << 20;

/// Parse a PCD file.
///
/// Reads `x`, `y` and `z`, plus `rgb` or `rgba` (packed as float or `u32`),
/// `intensity`, and `label`, `class` or `classification`. Other fields are skipped
/// by their declared size. Intensity is rounded and clamped to `0..=65535`, and
/// classification to `0..=255`.
///
/// # Errors
///
/// Returns [`PointCloudError::Pcd`] for a malformed header or body,
/// [`PointCloudError::Unsupported`] for `binary_compressed` data or field types
/// outside the PCD spec, and [`PointCloudError::NonFinite`] for a coordinate that
/// is not finite.
pub fn pcd_from_bytes(data: &[u8]) -> Result<PointCloud, PointCloudError> {
    let header = parse_header(data)?;
    let body = &data[header.body_start..];
    let layout = Layout::new(&header.fields)?;
    let rows = match header.format {
        Format::Ascii => ascii_rows(body, &layout)?,
        Format::Binary => binary_rows(body, &layout)?,
    };
    if let Some(expected) = header.points {
        if rows.len() != expected {
            return Err(PointCloudError::Pcd(format!(
                "header declares {expected} points but the body holds {}",
                rows.len()
            )));
        }
    }
    let mut cloud = PointCloud::new();
    for row in rows {
        cloud.push(layout.point(&row))?;
    }
    Ok(cloud)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Format {
    Ascii,
    Binary,
}

#[derive(Clone, Debug)]
struct Field {
    name: String,
    size: usize,
    kind: u8,
    count: usize,
}

struct Header {
    fields: Vec<Field>,
    points: Option<usize>,
    format: Format,
    body_start: usize,
}

fn parse_header(data: &[u8]) -> Result<Header, PointCloudError> {
    let mut names: Option<Vec<String>> = None;
    let mut sizes: Option<Vec<usize>> = None;
    let mut kinds: Option<Vec<u8>> = None;
    let mut counts: Option<Vec<usize>> = None;
    let mut points: Option<usize> = None;
    let mut width: Option<usize> = None;
    let mut height: Option<usize> = None;
    let mut pos = 0usize;
    let format = loop {
        if pos > MAX_HEADER_BYTES.min(data.len()) {
            return Err(PointCloudError::Pcd("header is too long".into()));
        }
        let Some(nl) = data[pos..].iter().position(|&b| b == b'\n') else {
            return Err(PointCloudError::Pcd("no DATA line".into()));
        };
        let line = std::str::from_utf8(&data[pos..pos + nl])
            .map_err(|_| PointCloudError::Pcd("header is not UTF-8".into()))?
            .trim();
        pos += nl + 1;
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        if key.starts_with('#') {
            // Comment line, such as the `# .PCD v0.7` banner.
            continue;
        }
        let values: Vec<&str> = parts.collect();
        match key {
            "VERSION" | "VIEWPOINT" => {}
            "FIELDS" => names = Some(values.iter().map(|s| (*s).to_owned()).collect()),
            "SIZE" => sizes = Some(parse_list(&values, "SIZE")?),
            "TYPE" => {
                let mut out = Vec::with_capacity(values.len());
                for v in &values {
                    let byte = match *v {
                        "F" => b'F',
                        "U" => b'U',
                        "I" => b'I',
                        other => {
                            return Err(PointCloudError::Unsupported(format!(
                                "PCD field type `{other}`"
                            )))
                        }
                    };
                    out.push(byte);
                }
                kinds = Some(out);
            }
            "COUNT" => counts = Some(parse_list(&values, "COUNT")?),
            "WIDTH" => width = Some(parse_one(&values, "WIDTH")?),
            "HEIGHT" => height = Some(parse_one(&values, "HEIGHT")?),
            "POINTS" => points = Some(parse_one(&values, "POINTS")?),
            "DATA" => {
                break match values.first().copied() {
                    Some("ascii") => Format::Ascii,
                    Some("binary") => Format::Binary,
                    Some("binary_compressed") => {
                        return Err(PointCloudError::Unsupported(
                            "PCD binary_compressed data".into(),
                        ))
                    }
                    other => {
                        return Err(PointCloudError::Pcd(format!(
                            "unknown DATA format {other:?}"
                        )))
                    }
                };
            }
            other => {
                return Err(PointCloudError::Pcd(format!(
                    "unknown header key `{other}`"
                )));
            }
        }
    };
    let names = names.ok_or_else(|| PointCloudError::Pcd("missing FIELDS".into()))?;
    let sizes = sizes.ok_or_else(|| PointCloudError::Pcd("missing SIZE".into()))?;
    let kinds = kinds.ok_or_else(|| PointCloudError::Pcd("missing TYPE".into()))?;
    let counts = counts.unwrap_or_else(|| vec![1; names.len()]);
    if sizes.len() != names.len() || kinds.len() != names.len() || counts.len() != names.len() {
        return Err(PointCloudError::Pcd(
            "FIELDS, SIZE, TYPE and COUNT disagree on the number of fields".into(),
        ));
    }
    // Some writers omit POINTS and only give WIDTH and HEIGHT.
    let points = points.or_else(|| match (width, height) {
        (Some(w), Some(h)) => w.checked_mul(h),
        _ => None,
    });
    let fields = names
        .into_iter()
        .zip(sizes)
        .zip(kinds)
        .zip(counts)
        .map(|(((name, size), kind), count)| Field {
            name,
            size,
            kind,
            count,
        })
        .collect();
    Ok(Header {
        fields,
        points,
        format,
        body_start: pos,
    })
}

fn parse_list<T: std::str::FromStr>(values: &[&str], key: &str) -> Result<Vec<T>, PointCloudError> {
    values
        .iter()
        .map(|v| {
            v.parse::<T>()
                .map_err(|_| PointCloudError::Pcd(format!("{key} has a non-numeric value `{v}`")))
        })
        .collect()
}

fn parse_one<T: std::str::FromStr>(values: &[&str], key: &str) -> Result<T, PointCloudError> {
    match values {
        [one] => one
            .parse::<T>()
            .map_err(|_| PointCloudError::Pcd(format!("{key} is not a number"))),
        _ => Err(PointCloudError::Pcd(format!("{key} needs one value"))),
    }
}

/// Where each attribute sits inside a row of values.
struct Layout {
    /// Byte offset of each field within a binary record, and its field.
    fields: Vec<Field>,
    offsets: Vec<usize>,
    record_len: usize,
    /// Index of each recognised attribute in `fields`.
    x: usize,
    y: usize,
    z: usize,
    rgb: Option<usize>,
    intensity: Option<usize>,
    class: Option<usize>,
}

impl Layout {
    fn new(fields: &[Field]) -> Result<Self, PointCloudError> {
        for f in fields {
            let valid_size = match f.kind {
                b'F' => f.size == 4 || f.size == 8,
                _ => matches!(f.size, 1 | 2 | 4 | 8),
            };
            if !valid_size || f.count == 0 {
                return Err(PointCloudError::Unsupported(format!(
                    "PCD field `{}` with type {} and size {}",
                    f.name, f.kind as char, f.size
                )));
            }
        }
        let find = |names: &[&str]| fields.iter().position(|f| names.contains(&f.name.as_str()));
        let x = find(&["x"]).ok_or_else(|| PointCloudError::Pcd("no x field".into()))?;
        let y = find(&["y"]).ok_or_else(|| PointCloudError::Pcd("no y field".into()))?;
        let z = find(&["z"]).ok_or_else(|| PointCloudError::Pcd("no z field".into()))?;
        for i in [x, y, z] {
            if fields[i].count != 1 {
                return Err(PointCloudError::Pcd(format!(
                    "coordinate `{}` must have COUNT 1",
                    fields[i].name
                )));
            }
        }
        let mut offsets = Vec::with_capacity(fields.len());
        let mut acc = 0usize;
        for f in fields {
            offsets.push(acc);
            acc += f.size * f.count;
        }
        Ok(Layout {
            fields: fields.to_vec(),
            offsets,
            record_len: acc,
            x,
            y,
            z,
            rgb: find(&["rgb", "rgba"]),
            intensity: find(&["intensity"]),
            class: find(&["label", "class", "classification"]),
        })
    }

    /// Build a point from one row of decoded values (one `f64` per field, taking
    /// the first element of multi-element fields).
    fn point(&self, row: &[f64]) -> Point {
        let rgb = self.rgb.map(|i| {
            // The rgb value is stored as an exact integer (see `decode`).
            let packed = row[i] as u32;
            [
                ((packed >> 16) & 0xff) as u16 * 257,
                ((packed >> 8) & 0xff) as u16 * 257,
                (packed & 0xff) as u16 * 257,
            ]
        });
        Point {
            xyz: [row[self.x], row[self.y], row[self.z]],
            rgb,
            intensity: self
                .intensity
                .map(|i| row[i].round().clamp(0.0, 65_535.0) as u16),
            classification: self.class.map(|i| row[i].round().clamp(0.0, 255.0) as u8),
            gps_time: None,
        }
    }

    /// Index into a flat row vector of the first value of each field.
    fn value_index(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.fields.len());
        let mut acc = 0usize;
        for f in &self.fields {
            out.push(acc);
            acc += f.count;
        }
        out
    }
}

fn ascii_rows(body: &[u8], layout: &Layout) -> Result<Vec<Vec<f64>>, PointCloudError> {
    let text = std::str::from_utf8(body)
        .map_err(|_| PointCloudError::Pcd("ASCII body is not UTF-8".into()))?;
    let per_row: usize = layout.fields.iter().map(|f| f.count).sum();
    let idx = layout.value_index();
    let mut rows = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() != per_row {
            return Err(PointCloudError::Pcd(format!(
                "ASCII row {} has {} values, expected {per_row}",
                line_no + 1,
                tokens.len()
            )));
        }
        let mut row = vec![0.0f64; layout.fields.len()];
        for (i, slot) in row.iter_mut().enumerate() {
            let v = tokens[idx[i]];
            *slot = v
                .parse::<f64>()
                .map_err(|_| PointCloudError::Pcd(format!("`{v}` is not a number")))?;
        }
        rows.push(row);
    }
    Ok(rows)
}

fn binary_rows(body: &[u8], layout: &Layout) -> Result<Vec<Vec<f64>>, PointCloudError> {
    if layout.record_len == 0 {
        return Err(PointCloudError::Pcd("zero-length records".into()));
    }
    if body.len() % layout.record_len != 0 {
        return Err(PointCloudError::Pcd(format!(
            "binary body of {} bytes is not a whole number of {}-byte records",
            body.len(),
            layout.record_len
        )));
    }
    let mut rows = Vec::with_capacity(body.len() / layout.record_len);
    for record in body.chunks_exact(layout.record_len) {
        let mut row = Vec::with_capacity(layout.fields.len());
        for (i, (f, &off)) in layout.fields.iter().zip(&layout.offsets).enumerate() {
            let raw = &record[off..off + f.size];
            // A packed RGB float holds the colour in its bits, not its value.
            let is_packed_rgb = Some(i) == layout.rgb && f.kind == b'F' && f.size == 4;
            row.push(if is_packed_rgb {
                f64::from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
            } else {
                decode(f, raw)
            });
        }
        rows.push(row);
    }
    Ok(rows)
}

/// Decode the first element of a field from little-endian bytes. The slice is
/// exactly `f.size` bytes long, which `Layout::new` has already checked.
fn decode(f: &Field, b: &[u8]) -> f64 {
    match (f.kind, f.size) {
        (b'F', 4) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
        (b'F', 8) => f64::from_le_bytes(b[..8].try_into().unwrap_or([0; 8])),
        (b'U', 1) => b[0] as f64,
        (b'U', 2) => u16::from_le_bytes([b[0], b[1]]) as f64,
        (b'U', 4) => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
        (b'U', 8) => u64::from_le_bytes(b[..8].try_into().unwrap_or([0; 8])) as f64,
        (b'I', 1) => (b[0] as i8) as f64,
        (b'I', 2) => i16::from_le_bytes([b[0], b[1]]) as f64,
        (b'I', 4) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
        (b'I', 8) => i64::from_le_bytes(b[..8].try_into().unwrap_or([0; 8])) as f64,
        _ => 0.0,
    }
}
