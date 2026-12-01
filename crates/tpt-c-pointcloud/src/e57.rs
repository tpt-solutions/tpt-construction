// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reader for the ASTM E57 3D imaging format, uncompressed subset.
//!
//! Supported: the first `data3D` section whose `points` use the bit-packed
//! (no-compression) layout, with `cartesianX`, `cartesianY` and `cartesianZ`
//! stored as `Float` values of `double` or `single` precision. An `intensity`
//! `Float` is read when present. Anything else is reported as
//! [`PointCloudError::Unsupported`] with the feature named:
//! `ScaledInteger` coordinates, `cartesianInvalidState`, and compressed codecs.
//!
//! The reader follows the E57 page layout (1024-byte pages, 4-byte CRC per page)
//! and the data-packet layout. It has been tested only against files built to that
//! layout in this crate's test suite, not yet against files from other exporters.

use quick_xml::events::Event;

use crate::{Point, PointCloud, PointCloudError};

const SIGNATURE: &[u8] = b"ASTM-E57";
const HEADER_LEN: usize = 48;
const PAGE_SIZE: usize = 1024;
const PAGE_PAYLOAD: usize = PAGE_SIZE - 4;

/// Parse an E57 file and return the points of its first `data3D` section.
///
/// # Errors
///
/// Returns [`PointCloudError::E57`] for a malformed or truncated file,
/// [`PointCloudError::Unsupported`] for a feature listed in the module docs, and
/// [`PointCloudError::NonFinite`] for a coordinate that is not finite.
pub fn e57_from_bytes(data: &[u8]) -> Result<PointCloud, PointCloudError> {
    let header = parse_file_header(data)?;
    let xml = unpage(data, header.xml_offset, header.xml_length)?;
    let section = parse_section(&xml)?;
    let raw = read_records(data, &section)?;
    let mut cloud = PointCloud::new();
    for (i, xyz) in raw.xyz.iter().enumerate() {
        cloud.push(Point {
            xyz: *xyz,
            intensity: raw
                .intensity
                .as_ref()
                .map(|v| v[i].round().clamp(0.0, 65_535.0) as u16),
            ..Point::default()
        })?;
    }
    Ok(cloud)
}

struct FileHeader {
    xml_offset: usize,
    xml_length: usize,
}

fn read_u64(data: &[u8], at: usize) -> Result<u64, PointCloudError> {
    let bytes = data
        .get(at..at + 8)
        .ok_or_else(|| PointCloudError::E57("file header is truncated".into()))?;
    let mut buf = [0u8; 8];
    buf.copy_from_slice(bytes);
    Ok(u64::from_le_bytes(buf))
}

fn parse_file_header(data: &[u8]) -> Result<FileHeader, PointCloudError> {
    if data.len() < HEADER_LEN || &data[..8] != SIGNATURE {
        return Err(PointCloudError::E57("missing ASTM-E57 signature".into()));
    }
    let major = u32::from_le_bytes([data[8], data[9], data[10], data[11]]);
    if major != 1 {
        return Err(PointCloudError::Unsupported(format!(
            "E57 major version {major}"
        )));
    }
    let file_length = read_u64(data, 16)?;
    let xml_offset = read_u64(data, 24)?;
    let xml_length = read_u64(data, 32)?;
    let page_size = read_u64(data, 40)?;
    if page_size != PAGE_SIZE as u64 {
        return Err(PointCloudError::E57(format!(
            "page size {page_size}, expected 1024"
        )));
    }
    if file_length > data.len() as u64 {
        return Err(PointCloudError::E57(format!(
            "header says {file_length} bytes but only {} are present",
            data.len()
        )));
    }
    Ok(FileHeader {
        xml_offset: to_usize(xml_offset)?,
        xml_length: to_usize(xml_length)?,
    })
}

fn to_usize(v: u64) -> Result<usize, PointCloudError> {
    usize::try_from(v).map_err(|_| PointCloudError::E57(format!("offset {v} is too large")))
}

/// Gather `logical_len` bytes from a paged section that starts at physical
/// offset `phys`. Each page holds 1020 bytes followed by a 4-byte CRC, which this
/// reader does not verify.
fn unpage(data: &[u8], phys: usize, logical_len: usize) -> Result<Vec<u8>, PointCloudError> {
    let mut out = Vec::with_capacity(logical_len);
    let mut page = phys;
    while out.len() < logical_len {
        let remaining = logical_len - out.len();
        let take = remaining.min(PAGE_PAYLOAD);
        let end = page
            .checked_add(take)
            .ok_or_else(|| PointCloudError::E57("page offset overflows".into()))?;
        let slice = data.get(page..end).ok_or_else(|| {
            PointCloudError::E57("paged section runs past the end of the file".into())
        })?;
        out.extend_from_slice(slice);
        page = page
            .checked_add(PAGE_SIZE)
            .ok_or_else(|| PointCloudError::E57("page offset overflows".into()))?;
    }
    Ok(out)
}

/// What the XML says about the first point set.
struct Section {
    records: usize,
    binary_offset: usize,
    /// Field name and precision (`4` or `8` bytes) for each prototype element, in
    /// prototype order, which is also bytestream order.
    fields: Vec<(String, Precision)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Precision {
    Single,
    Double,
    /// A field type this reader does not decode. Its bytestream is skipped.
    Other,
}

impl Precision {
    fn size(self) -> Option<usize> {
        match self {
            Precision::Single => Some(4),
            Precision::Double => Some(8),
            Precision::Other => None,
        }
    }
}

/// Element or attribute name without its namespace prefix.
fn local(name: &str) -> String {
    match name.rsplit_once(':') {
        Some((_, l)) => l.to_owned(),
        None => name.to_owned(),
    }
}

fn attr(
    e: &quick_xml::events::BytesStart<'_>,
    key: &str,
) -> Result<Option<String>, PointCloudError> {
    for a in e.attributes() {
        let a = a.map_err(|err| PointCloudError::E57(format!("XML attribute: {err}")))?;
        if local(a.key.as_ref()) == key {
            let v = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(|err| PointCloudError::E57(format!("XML attribute value: {err}")))?;
            return Ok(Some(v.into_owned()));
        }
    }
    Ok(None)
}

fn parse_section(xml: &[u8]) -> Result<Section, PointCloudError> {
    let text = std::str::from_utf8(xml)
        .map_err(|_| PointCloudError::E57("XML section is not UTF-8".into()))?;
    let mut reader = quick_xml::Reader::from_str(text);
    // State: inside the first data3D, inside its `points`, inside `prototype`,
    // and inside `codecs`.
    let mut depth_in_data3d: Option<usize> = None;
    let mut depth = 0usize;
    let mut points_depth: Option<usize> = None;
    let mut prototype_depth: Option<usize> = None;
    let mut codecs_depth: Option<usize> = None;
    let mut found_points: Option<(usize, usize)> = None;
    let mut fields: Vec<(String, Precision)> = Vec::new();
    let mut seen_invalid_state = false;
    let mut in_data3d_done = false;

    loop {
        let event = reader
            .read_event()
            .map_err(|e| PointCloudError::E57(format!("XML: {e}")))?;
        let self_closing = matches!(event, Event::Empty(_));
        match event {
            Event::Eof => break,
            Event::Start(e) | Event::Empty(e) => {
                let name = local(e.name().as_ref());
                if depth_in_data3d.is_none() && name == "data3D" && !in_data3d_done {
                    depth_in_data3d = Some(depth);
                }
                if depth_in_data3d.is_some() && !in_data3d_done {
                    if name == "points" && points_depth.is_none() && found_points.is_none() {
                        let records = attr(&e, "recordCount")?.ok_or_else(|| {
                            PointCloudError::E57("points has no recordCount".into())
                        })?;
                        let offset = attr(&e, "fileOffset")?.ok_or_else(|| {
                            PointCloudError::E57("points has no fileOffset".into())
                        })?;
                        let records = records.parse::<usize>().map_err(|_| {
                            PointCloudError::E57("recordCount is not a number".into())
                        })?;
                        let offset = offset.parse::<usize>().map_err(|_| {
                            PointCloudError::E57("fileOffset is not a number".into())
                        })?;
                        found_points = Some((records, offset));
                        points_depth = Some(depth);
                    } else if points_depth.is_some()
                        && name == "prototype"
                        && prototype_depth.is_none()
                    {
                        prototype_depth = Some(depth);
                    } else if points_depth.is_some() && name == "codecs" && codecs_depth.is_none() {
                        codecs_depth = Some(depth);
                    } else if prototype_depth.is_some() && depth == prototype_depth.unwrap_or(0) + 1
                    {
                        if name == "cartesianInvalidState" {
                            seen_invalid_state = true;
                        }
                        let ty = attr(&e, "type")?.unwrap_or_default();
                        let precision = match (ty.as_str(), attr(&e, "precision")?.as_deref()) {
                            ("Float", Some("double")) | ("Float", None) => Precision::Double,
                            ("Float", Some("single")) => Precision::Single,
                            ("ScaledInteger", _) | ("Integer", _) => Precision::Other,
                            _ => Precision::Other,
                        };
                        if precision == Precision::Other
                            && name.starts_with("cartesian")
                            && name != "cartesianInvalidState"
                        {
                            return Err(PointCloudError::Unsupported(format!(
                                "E57 `{name}` stored as `{ty}`; only Float coordinates are read"
                            )));
                        }
                        fields.push((name, precision));
                    } else if codecs_depth.is_some() && depth > codecs_depth.unwrap_or(0) {
                        // Wrapper elements (vector and similar) are ignored. Any codec
                        // other than bit-packed is refused.
                        let lower = name.to_ascii_lowercase();
                        if lower.contains("codec") && lower != "bitpackedcodec" {
                            return Err(PointCloudError::Unsupported(format!(
                                "E57 codec `{name}`; only the bit-packed (uncompressed) codec is read"
                            )));
                        }
                    }
                }
                if !self_closing {
                    depth += 1;
                }
            }
            Event::End(e) => {
                depth = depth.saturating_sub(1);
                let name = local(e.name().as_ref());
                if name == "data3D" && depth_in_data3d == Some(depth) {
                    in_data3d_done = true;
                }
                if points_depth == Some(depth) {
                    points_depth = None;
                }
                if prototype_depth == Some(depth) {
                    prototype_depth = None;
                }
                if codecs_depth == Some(depth) {
                    codecs_depth = None;
                }
            }
            _ => {}
        }
        if in_data3d_done {
            break;
        }
    }

    let (records, binary_offset) =
        found_points.ok_or_else(|| PointCloudError::E57("no data3D points section".into()))?;
    if seen_invalid_state {
        return Err(PointCloudError::Unsupported(
            "E57 cartesianInvalidState (points flagged invalid are not filtered)".into(),
        ));
    }
    for axis in ["cartesianX", "cartesianY", "cartesianZ"] {
        match fields.iter().find(|(n, _)| n == axis) {
            Some((_, Precision::Double | Precision::Single)) => {}
            Some(_) => {
                return Err(PointCloudError::Unsupported(format!(
                    "E57 `{axis}` is not a Float coordinate"
                )))
            }
            None => return Err(PointCloudError::E57(format!("prototype has no `{axis}`"))),
        }
    }
    Ok(Section {
        records,
        binary_offset,
        fields,
    })
}

/// Decoded coordinate and intensity columns.
struct Raw {
    xyz: Vec<[f64; 3]>,
    intensity: Option<Vec<f64>>,
}

/// Walk the data packets of the binary section and collect the wanted fields.
fn read_records(data: &[u8], section: &Section) -> Result<Raw, PointCloudError> {
    let index = |name: &str| section.fields.iter().position(|(n, _)| n == name);
    let xi = index("cartesianX").ok_or_else(|| PointCloudError::E57("no cartesianX".into()))?;
    let yi = index("cartesianY").ok_or_else(|| PointCloudError::E57("no cartesianY".into()))?;
    let zi = index("cartesianZ").ok_or_else(|| PointCloudError::E57("no cartesianZ".into()))?;
    let ii = index("intensity").filter(|&i| section.fields[i].1 != Precision::Other);

    let mut columns: Vec<Vec<f64>> = vec![Vec::new(); section.fields.len()];
    let mut page = section.binary_offset;
    while columns[xi].len() < section.records {
        let payload = data.get(page..page + PAGE_PAYLOAD).ok_or_else(|| {
            PointCloudError::E57("binary section runs past the end of the file".into())
        })?;
        read_page(payload, section, &mut columns)?;
        page += PAGE_SIZE;
    }
    if columns[xi].len() != section.records {
        return Err(PointCloudError::E57(format!(
            "section declares {} records but {} were decoded",
            section.records,
            columns[xi].len()
        )));
    }
    let xyz = (0..section.records)
        .map(|i| [columns[xi][i], columns[yi][i], columns[zi][i]])
        .collect();
    let intensity = ii.map(|i| columns[i].clone());
    Ok(Raw { xyz, intensity })
}

/// Decode the data packets in one page payload. Index packets are skipped.
fn read_page(
    payload: &[u8],
    section: &Section,
    columns: &mut [Vec<f64>],
) -> Result<(), PointCloudError> {
    let mut pos = 0usize;
    let total = section.records;
    while pos + 4 <= payload.len() {
        let kind = payload[pos];
        if kind == 0 {
            // Index packet: the page is not padded beyond its declared length.
            let len = u16_at(payload, pos + 2)? as usize;
            if len == 0 {
                break;
            }
            pos += len;
            continue;
        }
        if kind != 1 {
            return Err(PointCloudError::E57(format!("unknown packet type {kind}")));
        }
        let logical = u16_at(payload, pos + 2)? as usize + 1;
        let streams = u16_at(payload, pos + 4)? as usize;
        if streams != section.fields.len() {
            return Err(PointCloudError::E57(format!(
                "packet has {streams} bytestreams, prototype has {}",
                section.fields.len()
            )));
        }
        let lengths_at = pos + 6;
        let mut body_at = lengths_at + 2 * streams;
        let mut lengths = Vec::with_capacity(streams);
        for s in 0..streams {
            lengths.push(u16_at(payload, lengths_at + 2 * s)? as usize);
        }
        for (s, &len) in lengths.iter().enumerate() {
            let slice = payload
                .get(body_at..body_at + len)
                .ok_or_else(|| PointCloudError::E57("data packet runs past its page".into()))?;
            let (_, precision) = &section.fields[s];
            if let Some(size) = precision.size() {
                if len != logical * size {
                    return Err(PointCloudError::E57(format!(
                        "bytestream {s} holds {len} bytes, expected {}",
                        logical * size
                    )));
                }
                if columns[s].len() + logical <= total {
                    for chunk in slice.chunks_exact(size) {
                        columns[s].push(decode_float(chunk));
                    }
                }
            }
            body_at += len;
        }
        // Packets are padded to a multiple of four bytes.
        pos = align4(body_at);
    }
    Ok(())
}

fn align4(v: usize) -> usize {
    (v + 3) & !3
}

fn u16_at(payload: &[u8], at: usize) -> Result<u16, PointCloudError> {
    let b = payload
        .get(at..at + 2)
        .ok_or_else(|| PointCloudError::E57("packet header is truncated".into()))?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn decode_float(b: &[u8]) -> f64 {
    match b.len() {
        4 => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        _ => {
            let mut buf = [0u8; 8];
            buf.copy_from_slice(&b[..8]);
            f64::from_le_bytes(buf)
        }
    }
}
