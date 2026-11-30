// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Readers that turn file bytes or text into a [`PointCloud`].
//!
//! Every reader returns an error for malformed input and never panics. Only the
//! fields this crate needs are kept: other PLY elements and properties are
//! skipped by their declared size.

use crate::{Point, PointCloud, PointCloudError};

/// Parse XYZ text: one point per line, whitespace- or comma-separated, with
/// extra columns ignored. Blank lines and lines starting with `#` are skipped.
///
/// # Errors
///
/// Returns [`PointCloudError::Xyz`] for a line with fewer than three numbers or a
/// value that is not a number, and [`PointCloudError::NonFinite`] for NaN or
/// infinite values.
pub fn xyz_from_str(text: &str) -> Result<PointCloud, PointCloudError> {
    let mut cloud = PointCloud::new();
    for (line_no, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line_num = line_no + 1;
        let fields: Vec<&str> = line
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|f| !f.is_empty())
            .collect();
        if fields.len() < 3 {
            return Err(PointCloudError::Xyz {
                line: line_num,
                reason: "expected at least three coordinates".into(),
            });
        }
        let mut xyz = [0.0f64; 3];
        for (slot, field) in xyz.iter_mut().zip(&fields) {
            *slot = field.parse::<f64>().map_err(|_| PointCloudError::Xyz {
                line: line_num,
                reason: format!("`{field}` is not a number"),
            })?;
        }
        cloud.push(Point {
            xyz,
            ..Point::default()
        })?;
    }
    Ok(cloud)
}

/// Scalar PLY property types.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Scalar {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Scalar {
    fn parse(name: &str) -> Option<Scalar> {
        Some(match name {
            "char" | "int8" => Scalar::I8,
            "uchar" | "uint8" => Scalar::U8,
            "short" | "int16" => Scalar::I16,
            "ushort" | "uint16" => Scalar::U16,
            "int" | "int32" => Scalar::I32,
            "uint" | "uint32" => Scalar::U32,
            "float" | "float32" => Scalar::F32,
            "double" | "float64" => Scalar::F64,
            _ => return None,
        })
    }

    fn size(self) -> usize {
        match self {
            Scalar::I8 | Scalar::U8 => 1,
            Scalar::I16 | Scalar::U16 => 2,
            Scalar::I32 | Scalar::U32 | Scalar::F32 => 4,
            Scalar::F64 => 8,
        }
    }
}

/// A PLY property: a scalar, or a list of scalars with a count type.
#[derive(Clone, Debug, PartialEq)]
enum Property {
    Scalar {
        name: String,
        ty: Scalar,
    },
    List {
        name: String,
        count: Scalar,
        item: Scalar,
    },
}

#[derive(Debug)]
struct Element {
    name: String,
    count: usize,
    properties: Vec<Property>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Encoding {
    Ascii,
    BinaryLe,
}

/// Parse a PLY file (ASCII or binary little-endian) into a point cloud.
///
/// The `vertex` element must have `x`, `y` and `z`. Optional properties are
/// read when present: `red`, `green`, `blue` (colour), `intensity`, and
/// `classification` or `class`. Other elements (faces, edges, and so on) are
/// skipped.
///
/// # Errors
///
/// - [`PointCloudError::UnsupportedPly`] for big-endian or unknown formats.
/// - [`PointCloudError::PlyHeader`] for a malformed or incomplete header.
/// - [`PointCloudError::PlyData`] for truncated or malformed body data.
/// - [`PointCloudError::NonFinite`] for NaN or infinite coordinates.
pub fn ply_from_bytes(data: &[u8]) -> Result<PointCloud, PointCloudError> {
    let (header, body_start) = parse_header(data)?;
    let encoding = header.encoding;
    let body = data
        .get(body_start..)
        .ok_or_else(|| PointCloudError::PlyHeader("body offset past end".into()))?;
    let mut reader = Body {
        data: body,
        pos: 0,
        encoding,
        text: std::str::from_utf8(body).ok(),
    };

    let mut cloud = PointCloud::new();
    let mut attributes_seen = false;
    for element in &header.elements {
        if element.name != "vertex" {
            for _ in 0..element.count {
                for property in &element.properties {
                    reader.skip(property)?;
                }
            }
            continue;
        }
        let map = VertexMap::new(&element.properties)?;
        attributes_seen = true;
        for _ in 0..element.count {
            let mut values = Vec::with_capacity(element.properties.len());
            for property in &element.properties {
                values.push(reader.read_value(property)?);
            }
            let point = map.point(&values)?;
            cloud.push(point)?;
        }
    }
    if !attributes_seen {
        return Err(PointCloudError::PlyHeader("no vertex element".into()));
    }
    Ok(cloud)
}

struct Header {
    encoding: Encoding,
    elements: Vec<Element>,
}

/// Parse the header and return it with the byte offset where the body starts.
fn parse_header(data: &[u8]) -> Result<(Header, usize), PointCloudError> {
    let mut lines = Vec::new();
    let mut pos = 0usize;
    loop {
        let rest = data
            .get(pos..)
            .ok_or_else(|| PointCloudError::PlyHeader("truncated before end_header".into()))?;
        let Some(nl) = rest.iter().position(|&b| b == b'\n') else {
            return Err(PointCloudError::PlyHeader("no end_header line".into()));
        };
        let raw = &rest[..nl];
        let line = std::str::from_utf8(raw)
            .map_err(|_| PointCloudError::PlyHeader("header is not text".into()))?
            .trim_end_matches('\r')
            .trim()
            .to_string();
        pos += nl + 1;
        if line == "end_header" {
            break;
        }
        lines.push(line);
        if lines.len() > 10_000 {
            return Err(PointCloudError::PlyHeader("header too long".into()));
        }
    }
    if lines.first().map(String::as_str) != Some("ply") {
        return Err(PointCloudError::PlyHeader("missing ply magic".into()));
    }

    let mut encoding = None;
    let mut elements: Vec<Element> = Vec::new();
    for line in lines.iter().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["format", fmt, _version] => {
                encoding = Some(match *fmt {
                    "ascii" => Encoding::Ascii,
                    "binary_little_endian" => Encoding::BinaryLe,
                    other => return Err(PointCloudError::UnsupportedPly(other.to_string())),
                });
            }
            ["comment", ..] | ["obj_info", ..] => {}
            ["element", name, count] => {
                let count = count.parse::<usize>().map_err(|_| {
                    PointCloudError::PlyHeader(format!("bad element count `{count}`"))
                })?;
                elements.push(Element {
                    name: (*name).to_string(),
                    count,
                    properties: Vec::new(),
                });
            }
            ["property", "list", count_ty, item_ty, name] => {
                let element = elements
                    .last_mut()
                    .ok_or_else(|| PointCloudError::PlyHeader("property before element".into()))?;
                let count = Scalar::parse(count_ty).ok_or_else(|| {
                    PointCloudError::PlyHeader(format!("unknown type `{count_ty}`"))
                })?;
                let item = Scalar::parse(item_ty).ok_or_else(|| {
                    PointCloudError::PlyHeader(format!("unknown type `{item_ty}`"))
                })?;
                element.properties.push(Property::List {
                    name: (*name).to_string(),
                    count,
                    item,
                });
            }
            ["property", ty, name] => {
                let element = elements
                    .last_mut()
                    .ok_or_else(|| PointCloudError::PlyHeader("property before element".into()))?;
                let ty = Scalar::parse(ty)
                    .ok_or_else(|| PointCloudError::PlyHeader(format!("unknown type `{ty}`")))?;
                element.properties.push(Property::Scalar {
                    name: (*name).to_string(),
                    ty,
                });
            }
            _ => {
                return Err(PointCloudError::PlyHeader(format!(
                    "unrecognised line `{line}`"
                )))
            }
        }
    }
    let encoding = encoding.ok_or_else(|| PointCloudError::PlyHeader("no format line".into()))?;
    Ok((Header { encoding, elements }, pos))
}

/// Cursor over the PLY body in either encoding.
struct Body<'a> {
    data: &'a [u8],
    pos: usize,
    encoding: Encoding,
    text: Option<&'a str>,
}

/// A decoded property value, widened to `f64` for simplicity.
type Value = f64;

impl Body<'_> {
    fn next_token(&mut self) -> Result<&str, PointCloudError> {
        let text = self
            .text
            .ok_or_else(|| PointCloudError::PlyData("ascii body is not UTF-8".into()))?;
        let bytes = text.as_bytes();
        while self.pos < bytes.len() && bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
        let start = self.pos;
        while self.pos < bytes.len() && !bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
        if start == self.pos {
            return Err(PointCloudError::PlyData("unexpected end of data".into()));
        }
        text.get(start..self.pos)
            .ok_or_else(|| PointCloudError::PlyData("invalid token boundary".into()))
    }

    fn take(&mut self, n: usize) -> Result<&[u8], PointCloudError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| PointCloudError::PlyData("offset overflow".into()))?;
        let bytes = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| PointCloudError::PlyData("binary body is truncated".into()))?;
        self.pos = end;
        Ok(bytes)
    }

    /// Read one scalar as `f64`.
    fn read_scalar(&mut self, ty: Scalar) -> Result<Value, PointCloudError> {
        match self.encoding {
            Encoding::Ascii => {
                let token = self.next_token()?.to_string();
                token
                    .parse::<f64>()
                    .map_err(|_| PointCloudError::PlyData(format!("`{token}` is not a number")))
            }
            Encoding::BinaryLe => {
                let b = self.take(ty.size())?;
                Ok(match ty {
                    Scalar::I8 => f64::from(b[0] as i8),
                    Scalar::U8 => f64::from(b[0]),
                    Scalar::I16 => f64::from(i16::from_le_bytes([b[0], b[1]])),
                    Scalar::U16 => f64::from(u16::from_le_bytes([b[0], b[1]])),
                    Scalar::I32 => f64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    Scalar::U32 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    Scalar::F32 => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    Scalar::F64 => {
                        let mut a = [0u8; 8];
                        a.copy_from_slice(b);
                        f64::from_le_bytes(a)
                    }
                })
            }
        }
    }

    /// Read one property. Lists yield their item count (as the value) and skip
    /// their items; scalars yield their value.
    fn read_value(&mut self, property: &Property) -> Result<Value, PointCloudError> {
        match property {
            Property::Scalar { ty, .. } => self.read_scalar(*ty),
            Property::List { count, item, .. } => {
                let n = self.read_scalar(*count)?;
                if !(n >= 0.0 && n.fract() == 0.0) {
                    return Err(PointCloudError::PlyData(
                        "list count is not a whole number".into(),
                    ));
                }
                for _ in 0..(n as usize) {
                    self.read_scalar(*item)?;
                }
                Ok(n)
            }
        }
    }

    fn skip(&mut self, property: &Property) -> Result<(), PointCloudError> {
        self.read_value(property).map(|_| ())
    }
}

/// Where each recognised vertex property sits in a row of values.
struct VertexMap {
    x: usize,
    y: usize,
    z: usize,
    rgb: Option<[usize; 3]>,
    intensity: Option<usize>,
    classification: Option<usize>,
}

impl VertexMap {
    fn new(properties: &[Property]) -> Result<Self, PointCloudError> {
        let names: Vec<&str> = properties
            .iter()
            .map(|p| match p {
                Property::Scalar { name, .. } | Property::List { name, .. } => name.as_str(),
            })
            .collect();
        let find =
            |wanted: &[&str]| -> Option<usize> { names.iter().position(|n| wanted.contains(n)) };
        let need = |wanted: &str| {
            find(&[wanted])
                .ok_or_else(|| PointCloudError::PlyHeader(format!("vertex has no `{wanted}`")))
        };
        let rgb = match (find(&["red"]), find(&["green"]), find(&["blue"])) {
            (Some(r), Some(g), Some(b)) => Some([r, g, b]),
            _ => None,
        };
        Ok(VertexMap {
            x: need("x")?,
            y: need("y")?,
            z: need("z")?,
            rgb,
            intensity: find(&["intensity"]),
            classification: find(&["classification", "class"]),
        })
    }

    fn point(&self, values: &[Value]) -> Result<Point, PointCloudError> {
        let at = |i: usize| values.get(i).copied().unwrap_or(f64::NAN);
        let xyz = [at(self.x), at(self.y), at(self.z)];
        let to_u16 = |v: f64| v.clamp(0.0, f64::from(u16::MAX)).round() as u16;
        let to_u8 = |v: f64| v.clamp(0.0, f64::from(u8::MAX)).round() as u8;
        Ok(Point {
            xyz,
            rgb: self
                .rgb
                .map(|[r, g, b]| [to_u16(at(r)), to_u16(at(g)), to_u16(at(b))]),
            intensity: self.intensity.map(|i| to_u16(at(i))),
            classification: self.classification.map(|c| to_u8(at(c))),
            gps_time: None,
        })
    }
}

/// Build a cloud from LAS file bytes, using [`tpt_c_las::read_las`].
///
/// Coordinates, intensity and classification are always carried across. GPS time
/// and RGB are carried when the point format has them. Return numbers, scan
/// angle and NIR are dropped, because the neutral cloud does not store them.
///
/// # Errors
///
/// Returns [`PointCloudError::Las`] if the LAS data cannot be read, and
/// [`PointCloudError::NonFinite`] for a coordinate that is not finite.
pub fn from_las(data: &[u8]) -> Result<PointCloud, PointCloudError> {
    let (_, points) = tpt_c_las::read_las(data)?;
    let mut cloud = PointCloud::new();
    for p in points {
        cloud.push(Point {
            xyz: [p.x, p.y, p.z],
            rgb: p.rgb,
            intensity: Some(p.intensity),
            classification: Some(p.classification),
            gps_time: p.gps_time,
        })?;
    }
    Ok(cloud)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xyz_reads_whitespace_and_comma_separated_lines() {
        let c = xyz_from_str("# header\n1 2 3\n4,5,6,99\n\n7 8 9\n").unwrap();
        assert_eq!(
            c.xyz(),
            &[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]
        );
    }

    #[test]
    fn xyz_reports_bad_lines_with_their_number() {
        assert!(matches!(
            xyz_from_str("1 2 3\n1 two 3\n"),
            Err(PointCloudError::Xyz { line: 2, .. })
        ));
        assert!(matches!(
            xyz_from_str("1 2\n"),
            Err(PointCloudError::Xyz { line: 1, .. })
        ));
        assert_eq!(
            xyz_from_str("1 2 nan\n"),
            Err(PointCloudError::NonFinite { index: 0 })
        );
    }

    fn ascii_ply(body: &str) -> String {
        format!(
            "ply\nformat ascii 1.0\nelement vertex 2\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar classification\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n{body}"
        )
    }

    #[test]
    fn ascii_ply_reads_colour_class_and_skips_faces() {
        let text = ascii_ply("0 0 0 255 0 0 2\n1 2 3 0 255 0 6\n3 0 1 0\n");
        let c = ply_from_bytes(text.as_bytes()).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c.xyz()[1], [1.0, 2.0, 3.0]);
        assert_eq!(c.rgb(), Some(&[[255u16, 0, 0], [0, 255, 0]][..]));
        assert_eq!(c.classification(), Some(&[2u8, 6][..]));
    }

    #[test]
    fn binary_le_ply_reads_mixed_property_types() {
        let mut data = b"ply\nformat binary_little_endian 1.0\nelement vertex 1\nproperty double x\nproperty double y\nproperty float z\nproperty ushort intensity\nend_header\n".to_vec();
        data.extend_from_slice(&1.5f64.to_le_bytes());
        data.extend_from_slice(&(-2.5f64).to_le_bytes());
        data.extend_from_slice(&3.0f32.to_le_bytes());
        data.extend_from_slice(&777u16.to_le_bytes());
        let c = ply_from_bytes(&data).unwrap();
        assert_eq!(c.xyz(), &[[1.5, -2.5, 3.0]]);
        assert_eq!(c.intensity(), Some(&[777u16][..]));
    }

    #[test]
    fn big_endian_and_unknown_formats_are_unsupported() {
        let data = b"ply\nformat binary_big_endian 1.0\nelement vertex 0\nproperty float x\nproperty float y\nproperty float z\nend_header\n";
        assert!(matches!(
            ply_from_bytes(data),
            Err(PointCloudError::UnsupportedPly(_))
        ));
    }

    #[test]
    fn ply_without_xyz_is_a_header_error() {
        let data = b"ply\nformat ascii 1.0\nelement vertex 0\nproperty float x\nend_header\n";
        assert!(matches!(
            ply_from_bytes(data),
            Err(PointCloudError::PlyHeader(_))
        ));
    }

    #[test]
    fn from_las_carries_coordinates_and_attributes() {
        let bytes = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../test-data/las/three-points.las"
        ))
        .unwrap();
        let c = from_las(&bytes).unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c.xyz()[0], [1.0, 2.0, 3.0]);
        assert_eq!(c.classification(), Some(&[2u8, 6, 9][..]));
        assert_eq!(c.rgb(), None);
    }
}
