// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! LAS point-cloud reading (LAS 1.2 and 1.4, point formats 0–10) and writing
//! (formats 0–3 and 6–8).
//!
//! Wave packets are skipped, not decoded. LAZ compression is not implemented.
//!
//! Provides a dependency-free parser for the ASPRS LAS public header block and
//! point records, exposing points in real-world coordinates. Classification
//! codes follow the ASPRS classification table.

use thiserror::Error;

/// Errors raised while reading/writing LAS.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LasError {
    /// The file signature was not `LASF`.
    #[error("invalid LAS signature")]
    BadSignature,
    /// The declared point format is unsupported.
    #[error("unsupported point data record format {0}")]
    UnsupportedFormat(u8),
    /// The buffer was too short for the declared structure.
    #[error("truncated LAS data")]
    Truncated,
    /// A numeric conversion failed, or a scale/offset is NaN or infinite.
    #[error("invalid numeric field")]
    InvalidNumber,
    /// The declared record length is shorter than the point format requires.
    #[error("point record length {0} is shorter than the format requires")]
    InvalidRecordLength(u16),
}

type Result<T> = std::result::Result<T, LasError>;

/// ASPRS point classification codes.
pub mod classification {
    /// Never classified.
    pub const NEVER_CLASSIFIED: u8 = 0;
    /// Unclassified.
    pub const UNCLASSIFIED: u8 = 1;
    /// Ground.
    pub const GROUND: u8 = 2;
    /// Low vegetation.
    pub const LOW_VEGETATION: u8 = 3;
    /// Medium vegetation.
    pub const MED_VEGETATION: u8 = 4;
    /// High vegetation.
    pub const HIGH_VEGETATION: u8 = 5;
    /// Building.
    pub const BUILDING: u8 = 6;
    /// Low point (noise).
    pub const LOW_POINT: u8 = 7;
    /// Water.
    pub const WATER: u8 = 9;
    /// Rail.
    pub const RAIL: u8 = 10;
    /// Road surface.
    pub const ROAD_SURFACE: u8 = 11;
    /// Overlap (reserved for overlapping swaths).
    pub const OVERLAP: u8 = 12;
    /// Wire: guard shield.
    pub const WIRE_GUARD: u8 = 13;
    /// Wire: conductor.
    pub const WIRE_CONDUCTOR: u8 = 14;
    /// Transmission tower.
    pub const TRANSMISSION_TOWER: u8 = 15;
    /// Wire-structure connector.
    pub const WIRE_CONNECTOR: u8 = 16;
    /// Bridge deck.
    pub const BRIDGE_DECK: u8 = 17;
    /// High noise.
    pub const HIGH_NOISE: u8 = 18;
}

/// LAS public header block.
#[derive(Clone, Debug, PartialEq)]
pub struct LasHeader {
    /// Version major (e.g. 1).
    pub version_major: u8,
    /// Version minor (e.g. 2).
    pub version_minor: u8,
    /// Offset in bytes from start of file to first point record.
    pub offset_to_points: u32,
    /// Point data record format (0–3 supported).
    pub point_format: u8,
    /// Length in bytes of each point record.
    pub point_record_length: u16,
    /// Number of point records (64-bit, as LAS 1.4 stores it).
    pub point_count: u64,
    /// Scale factors applied to integer coordinates.
    pub scale: [f64; 3],
    /// Offsets added after scaling.
    pub offset: [f64; 3],
    /// Minimum x/y/z in real-world units.
    pub min: [f64; 3],
    /// Maximum x/y/z in real-world units.
    pub max: [f64; 3],
}

/// A single point record.
///
/// Optional fields are `None` when the point format does not carry them. Formats
/// 4, 5, 9 and 10 carry a wave packet, which is skipped and not exposed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LasPoint {
    /// X in real-world units.
    pub x: f64,
    /// Y in real-world units.
    pub y: f64,
    /// Z in real-world units.
    pub z: f64,
    /// Return intensity.
    pub intensity: u16,
    /// Return number (1-based).
    pub return_number: u8,
    /// Number of returns for the pulse.
    pub number_of_returns: u8,
    /// ASPRS classification code. Formats 0-5 keep five class bits; formats 6-10
    /// keep the full byte, which LAS 1.4 uses for extended classes.
    pub classification: u8,
    /// Scan angle in degrees. Formats 0-5 store an integer rank that is read as
    /// degrees; formats 6-10 store 0.006-degree units.
    pub scan_angle: f32,
    /// GPS time (formats 1, 3-10).
    pub gps_time: Option<f64>,
    /// 16-bit RGB colour (formats 2, 3, 5, 7, 8, 10).
    pub rgb: Option<[u16; 3]>,
    /// Near-infrared channel (formats 8 and 10).
    pub nir: Option<u16>,
}

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Result<u8> {
        let v = *self.b.get(self.pos).ok_or(LasError::Truncated)?;
        self.pos += 1;
        Ok(v)
    }
    fn u16(&mut self) -> Result<u16> {
        let s = self
            .b
            .get(self.pos..self.pos + 2)
            .ok_or(LasError::Truncated)?;
        self.pos += 2;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Result<u32> {
        let s = self
            .b
            .get(self.pos..self.pos + 4)
            .ok_or(LasError::Truncated)?;
        self.pos += 4;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn f64(&mut self) -> Result<f64> {
        let s = self
            .b
            .get(self.pos..self.pos + 8)
            .ok_or(LasError::Truncated)?;
        self.pos += 8;
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        Ok(f64::from_le_bytes(a))
    }
    fn skip(&mut self, n: usize) -> Result<()> {
        if self.pos + n > self.b.len() {
            return Err(LasError::Truncated);
        }
        self.pos += n;
        Ok(())
    }
}

/// Parse a LAS buffer into a header and point list.
pub fn read_las(data: &[u8]) -> Result<(LasHeader, Vec<LasPoint>)> {
    let mut r = Reader { b: data, pos: 0 };
    let sig = data.get(..4).ok_or(LasError::Truncated)?;
    if sig != b"LASF" {
        return Err(LasError::BadSignature);
    }
    r.pos = 4;
    r.skip(2 + 2 + 16)?; // source id, global encoding, project id
    let version_major = r.u8()?;
    let version_minor = r.u8()?;
    r.skip(32 + 32)?; // system id, generating software
    r.skip(2 + 2)?; // creation date
    let _header_size = r.u16()?; // points are located via offset_to_points
    let offset_to_points = r.u32()?;
    r.skip(4)?; // number of var length records
    let point_format = r.u8()?;
    let point_record_length = r.u16()?;
    let legacy_point_count = r.u32()?;
    r.skip(20)?; // legacy points by return
    let scale = [r.f64()?, r.f64()?, r.f64()?];
    let offset = [r.f64()?, r.f64()?, r.f64()?];
    // The ASPRS header stores bounds as Max X, Min X, Max Y, Min Y, Max Z, Min Z.
    let max_x = r.f64()?;
    let min_x = r.f64()?;
    let max_y = r.f64()?;
    let min_y = r.f64()?;
    let max_z = r.f64()?;
    let min_z = r.f64()?;
    let min = [min_x, min_y, min_z];
    let max = [max_x, max_y, max_z];

    // LAS 1.4 moved the authoritative count to a 64-bit field at byte 247.
    let point_count = if version_minor >= 4 {
        let bytes = data.get(247..255).ok_or(LasError::Truncated)?;
        u64::from_le_bytes(bytes.try_into().map_err(|_| LasError::Truncated)?)
    } else {
        u64::from(legacy_point_count)
    };

    if scale.iter().chain(offset.iter()).any(|v| !v.is_finite()) {
        return Err(LasError::InvalidNumber);
    }
    if point_format > 10 {
        return Err(LasError::UnsupportedFormat(point_format));
    }
    let minimum = base_point_len(point_format);
    let record_len = if point_record_length == 0 {
        minimum
    } else if (point_record_length as usize) < minimum {
        return Err(LasError::InvalidRecordLength(point_record_length));
    } else {
        point_record_length as usize
    };

    let header = LasHeader {
        version_major,
        version_minor,
        offset_to_points,
        point_format,
        point_record_length,
        point_count,
        scale,
        offset,
        min,
        max,
    };

    // Bound the up-front allocation by what the buffer can actually hold so a
    // corrupt point count cannot trigger a huge allocation.
    let max_records = data.len().saturating_sub(offset_to_points as usize) / record_len;
    let mut points = Vec::with_capacity((point_count as usize).min(max_records));
    let mut p = offset_to_points as usize;
    for _ in 0..point_count {
        let end = p.checked_add(record_len).ok_or(LasError::Truncated)?;
        let rec = data.get(p..end).ok_or(LasError::Truncated)?;
        points.push(decode_point(rec, point_format, scale, offset));
        p = end;
    }
    Ok((header, points))
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn i16_at(b: &[u8], at: usize) -> i16 {
    u16_at(b, at) as i16
}

fn i32_at(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn f64_at(b: &[u8], at: usize) -> f64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[at..at + 8]);
    f64::from_le_bytes(a)
}

/// Whether `format` stores a GPS time field.
fn has_gps(format: u8) -> bool {
    matches!(format, 1 | 3 | 4 | 5 | 6..=10)
}

/// Whether `format` stores an RGB colour field.
fn has_rgb(format: u8) -> bool {
    matches!(format, 2 | 3 | 5 | 7 | 8 | 10)
}

/// Whether `format` stores a near-infrared field.
fn has_nir(format: u8) -> bool {
    matches!(format, 8 | 10)
}

/// Decode one point record. The caller guarantees `rec` is at least
/// `base_point_len(format)` bytes, so every fixed offset below is in range.
fn decode_point(rec: &[u8], format: u8, scale: [f64; 3], offset: [f64; 3]) -> LasPoint {
    let xi = i32_at(rec, 0);
    let yi = i32_at(rec, 4);
    let zi = i32_at(rec, 8);
    let intensity = u16_at(rec, 12);
    let extended = format >= 6;
    let (return_number, number_of_returns, classification, scan_angle, gps_at, rgb_at) = if extended
    {
        let returns = rec[14];
        let class = rec[16];
        let angle = f32::from(i16_at(rec, 18)) * 0.006;
        (returns & 0x0F, returns >> 4, class, angle, 22, 30)
    } else {
        let bits = rec[14];
        let class = rec[15] & 0x1F;
        let rank = f32::from(rec[16] as i8);
        let rgb_at = if has_gps(format) { 28 } else { 20 };
        (bits & 0x07, (bits >> 3) & 0x07, class, rank, 20, rgb_at)
    };
    let gps_time = has_gps(format).then(|| f64_at(rec, gps_at));
    let rgb = has_rgb(format).then(|| {
        [
            u16_at(rec, rgb_at),
            u16_at(rec, rgb_at + 2),
            u16_at(rec, rgb_at + 4),
        ]
    });
    let nir = has_nir(format).then(|| u16_at(rec, rgb_at + 6));
    LasPoint {
        x: f64::from(xi) * scale[0] + offset[0],
        y: f64::from(yi) * scale[1] + offset[1],
        z: f64::from(zi) * scale[2] + offset[2],
        intensity,
        return_number: return_number.max(1),
        number_of_returns: number_of_returns.max(1),
        classification,
        scan_angle,
        gps_time,
        rgb,
        nir,
    }
}

/// Minimum point record length for `format`, including any wave packet.
fn base_point_len(format: u8) -> usize {
    match format {
        0 => 20,
        1 => 28,
        2 => 26,
        3 => 34,
        4 => 57,
        5 => 63,
        6 => 30,
        7 => 36,
        8 => 38,
        9 => 59,
        10 => 67,
        _ => 20,
    }
}

/// Write points as a LAS file.
///
/// Formats 0-3 use a LAS 1.2 header. Formats 6-8 use a LAS 1.4 header with a
/// 64-bit point count. Coordinates are quantised with `scale` and `offset`
/// (`stored = (x - offset) / scale`, rounded), so reading the result back
/// recovers each coordinate to within half a scale step. Fields a format
/// carries but [`LasPoint`] leaves as `None` are written as zero. The header
/// bounds are the points' extents, or zero for an empty set.
///
/// # Errors
///
/// - [`LasError::UnsupportedFormat`] for formats other than 0-3 and 6-8.
/// - [`LasError::InvalidNumber`] for a zero or non-finite scale or offset, a
///   non-finite coordinate, scan angle or GPS time, or a quantised value that
///   does not fit in `i32`.
pub fn write_las(
    points: &[LasPoint],
    point_format: u8,
    scale: [f64; 3],
    offset: [f64; 3],
) -> Result<Vec<u8>> {
    if !matches!(point_format, 0..=3 | 6..=8) {
        return Err(LasError::UnsupportedFormat(point_format));
    }
    if scale.iter().chain(offset.iter()).any(|v| !v.is_finite()) || scale.contains(&0.0) {
        return Err(LasError::InvalidNumber);
    }
    let extended = point_format >= 6;
    let header_len: usize = if extended { 375 } else { 227 };
    let record_len = base_point_len(point_format);
    let quantise = |v: f64, axis: usize| -> Result<i32> {
        if !v.is_finite() {
            return Err(LasError::InvalidNumber);
        }
        let q = ((v - offset[axis]) / scale[axis]).round();
        if q < i32::MIN as f64 || q > i32::MAX as f64 {
            return Err(LasError::InvalidNumber);
        }
        Ok(q as i32)
    };

    // Bounds from the real-world extents, in ASPRS order: Max X, Min X, ...
    let mut min = [0.0f64; 3];
    let mut max = [0.0f64; 3];
    if let Some(first) = points.first() {
        min = [first.x, first.y, first.z];
        max = min;
        for p in points {
            for (axis, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                min[axis] = min[axis].min(v);
                max[axis] = max[axis].max(v);
            }
        }
    }

    let mut out = vec![0u8; header_len];
    out[0..4].copy_from_slice(b"LASF");
    out[24] = 1; // version major
    out[25] = if extended { 4 } else { 2 }; // version minor
    out[94..96].copy_from_slice(&(header_len as u16).to_le_bytes());
    out[96..100].copy_from_slice(&(header_len as u32).to_le_bytes());
    out[104] = point_format;
    out[105..107].copy_from_slice(&(record_len as u16).to_le_bytes());
    let count = points.len() as u64;
    out[107..111].copy_from_slice(&(count.min(u64::from(u32::MAX)) as u32).to_le_bytes());
    for (i, v) in scale.iter().chain(offset.iter()).enumerate() {
        out[131 + 8 * i..139 + 8 * i].copy_from_slice(&v.to_le_bytes());
    }
    let bounds = [max[0], min[0], max[1], min[1], max[2], min[2]];
    for (i, v) in bounds.iter().enumerate() {
        out[179 + 8 * i..187 + 8 * i].copy_from_slice(&v.to_le_bytes());
    }
    if extended {
        out[247..255].copy_from_slice(&count.to_le_bytes());
    }

    for p in points {
        if !p.scan_angle.is_finite() || p.gps_time.is_some_and(|t| !t.is_finite()) {
            return Err(LasError::InvalidNumber);
        }
        let mut rec = vec![0u8; record_len];
        rec[0..4].copy_from_slice(&quantise(p.x, 0)?.to_le_bytes());
        rec[4..8].copy_from_slice(&quantise(p.y, 1)?.to_le_bytes());
        rec[8..12].copy_from_slice(&quantise(p.z, 2)?.to_le_bytes());
        rec[12..14].copy_from_slice(&p.intensity.to_le_bytes());
        let ret = p.return_number & 0x0F;
        let nret = p.number_of_returns & 0x0F;
        let (gps_at, rgb_at) = if extended {
            // Formats 6-8: 2-byte count/return byte, scan angle in 0.006-degree units.
            rec[14] = ret | (nret << 4);
            rec[16] = p.classification;
            let angle = (p.scan_angle / 0.006)
                .round()
                .clamp(f32::from(i16::MIN), f32::from(i16::MAX));
            rec[18..20].copy_from_slice(&(angle as i16).to_le_bytes());
            (22, 30)
        } else {
            rec[14] = (ret & 0x07) | ((nret & 0x07) << 3);
            rec[15] = p.classification & 0x1F;
            rec[16] = p.scan_angle.round().clamp(-128.0, 127.0) as i8 as u8;
            (20, if has_gps(point_format) { 28 } else { 20 })
        };
        if has_gps(point_format) {
            rec[gps_at..gps_at + 8].copy_from_slice(&p.gps_time.unwrap_or(0.0).to_le_bytes());
        }
        if has_rgb(point_format) {
            for (i, c) in p.rgb.unwrap_or([0; 3]).iter().enumerate() {
                rec[rgb_at + 2 * i..rgb_at + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
            }
        }
        if has_nir(point_format) {
            rec[rgb_at + 6..rgb_at + 8].copy_from_slice(&p.nir.unwrap_or(0).to_le_bytes());
        }
        out.extend_from_slice(&rec);
    }
    Ok(out)
}

/// Volume of the header's bounding box, in real-world units cubed.
///
/// This is the box volume, not a volume derived from the points. Degenerate or
/// inverted bounds give zero.
pub fn approximate_volume(header: &LasHeader) -> f64 {
    let dx = (header.max[0] - header.min[0]).max(0.0);
    let dy = (header.max[1] - header.min[1]).max(0.0);
    let dz = (header.max[2] - header.min[2]).max(0.0);
    dx * dy * dz
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER_LEN: usize = 227;

    fn push_f64s(b: &mut Vec<u8>, vals: [f64; 3]) {
        for v in vals {
            b.extend_from_slice(&v.to_le_bytes());
        }
    }

    /// Build a LAS 1.2 file: a 227-byte public header followed by `body`, the
    /// bytes after the header (padding and point records).
    fn build_file(
        point_format: u8,
        record_len: u16,
        point_count: u32,
        offset_to_points: u32,
        scale: f64,
        offset: [f64; 3],
        body: &[u8],
    ) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"LASF");
        b.extend_from_slice(&[0u8; 2 + 2 + 16]); // source id, encoding, project id
        b.push(1); // version major
        b.push(2); // version minor
        b.extend_from_slice(&[0u8; 32 + 32 + 2 + 2]); // system, software, creation date
        b.extend_from_slice(&(HEADER_LEN as u16).to_le_bytes()); // header size
        b.extend_from_slice(&offset_to_points.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes()); // VLR count
        b.push(point_format);
        b.extend_from_slice(&record_len.to_le_bytes());
        b.extend_from_slice(&point_count.to_le_bytes());
        b.extend_from_slice(&[0u8; 20]); // legacy points by return
        push_f64s(&mut b, [scale; 3]);
        push_f64s(&mut b, offset);
        // Max X, Min X, Max Y, Min Y, Max Z, Min Z (ASPRS order).
        b.extend_from_slice(&10.0f64.to_le_bytes());
        b.extend_from_slice(&0.0f64.to_le_bytes());
        b.extend_from_slice(&10.0f64.to_le_bytes());
        b.extend_from_slice(&0.0f64.to_le_bytes());
        b.extend_from_slice(&5.0f64.to_le_bytes());
        b.extend_from_slice(&0.0f64.to_le_bytes());
        assert_eq!(b.len(), HEADER_LEN);
        b.extend_from_slice(body);
        b
    }

    /// One point record: x/y/z as scaled integers, then the bit byte and
    /// classification, zero-padded to `size` bytes.
    fn record(x: i32, y: i32, z: i32, intensity: u16, bits: u8, class: u8, size: usize) -> Vec<u8> {
        let mut r = Vec::new();
        r.extend_from_slice(&x.to_le_bytes());
        r.extend_from_slice(&y.to_le_bytes());
        r.extend_from_slice(&z.to_le_bytes());
        r.extend_from_slice(&intensity.to_le_bytes());
        r.push(bits);
        r.push(class);
        r.resize(size, 0);
        r
    }

    /// Two format-0 records: (1.0, 2.0, 3.0) ground and (2.0, 3.0, 4.0) building.
    fn sample_bytes() -> Vec<u8> {
        let mut body = record(100, 200, 300, 0, 0b0000_1001, classification::GROUND, 20);
        body.extend(record(
            200,
            300,
            400,
            0,
            0b0000_1001,
            classification::BUILDING,
            20,
        ));
        build_file(0, 20, 2, 227, 0.01, [0.0; 3], &body)
    }

    #[test]
    fn round_trip_points() {
        let buf = sample_bytes();
        let (h, pts) = read_las(&buf).unwrap();
        assert_eq!(h.point_count, 2);
        assert!((pts[0].x - 1.0).abs() < 1e-9);
        assert!((pts[0].y - 2.0).abs() < 1e-9);
        assert!((pts[0].z - 3.0).abs() < 1e-9);
        assert_eq!(pts[0].classification, classification::GROUND);
        assert_eq!(pts[1].classification, classification::BUILDING);
        assert!((approximate_volume(&h) - 500.0).abs() < 1e-6);
    }

    #[test]
    fn header_fields_are_parsed() {
        let (h, _) = read_las(&sample_bytes()).unwrap();
        assert_eq!(h.version_major, 1);
        assert_eq!(h.version_minor, 2);
        assert_eq!(h.offset_to_points, 227);
        assert_eq!(h.point_format, 0);
        assert_eq!(h.point_record_length, 20);
        assert_eq!(h.point_count, 2);
        assert_eq!(h.scale, [0.01; 3]);
        assert_eq!(h.offset, [0.0; 3]);
        assert_eq!(h.min, [0.0, 0.0, 0.0]);
        assert_eq!(h.max, [10.0, 10.0, 5.0]);
    }

    #[test]
    fn header_bounds_follow_asprs_max_then_min_order() {
        // Distinct value per field so a swapped read cannot pass by accident.
        let mut buf = sample_bytes();
        let fields = [
            ("max_x", 179usize, 11.0),
            ("min_x", 187, -1.0),
            ("max_y", 195, 12.0),
            ("min_y", 203, -2.0),
            ("max_z", 211, 13.0),
            ("min_z", 219, -3.0),
        ];
        for (_, at, v) in fields {
            buf[at..at + 8].copy_from_slice(&f64::to_le_bytes(v));
        }
        let (h, _) = read_las(&buf).unwrap();
        assert_eq!(h.max, [11.0, 12.0, 13.0]);
        assert_eq!(h.min, [-1.0, -2.0, -3.0]);
    }

    #[test]
    fn non_finite_scale_or_offset_is_invalid_number() {
        let body = record(0, 0, 0, 0, 0, 0, 20);
        for bad in [f64::NAN, f64::INFINITY] {
            let buf = build_file(0, 20, 1, 227, bad, [0.0; 3], &body);
            assert_eq!(read_las(&buf).unwrap_err(), LasError::InvalidNumber);
        }
    }

    #[test]
    fn record_length_below_format_minimum_is_rejected() {
        // Format 1 needs 28 bytes per record.
        let body = vec![0u8; 40];
        let buf = build_file(1, 20, 1, 227, 0.01, [0.0; 3], &body);
        assert_eq!(
            read_las(&buf).unwrap_err(),
            LasError::InvalidRecordLength(20)
        );
    }

    #[test]
    fn classification_keeps_only_the_five_class_bits() {
        // 0xE9 = flags 0b111 in bits 5-7 plus class 9 (water).
        let body = record(0, 0, 0, 0, 0b0000_1001, 0xE9, 20);
        let buf = build_file(0, 20, 1, 227, 0.01, [0.0; 3], &body);
        let (_, pts) = read_las(&buf).unwrap();
        assert_eq!(pts[0].classification, classification::WATER);
    }

    #[test]
    fn bad_signature() {
        assert_eq!(read_las(b"XXXX").unwrap_err(), LasError::BadSignature);
    }

    #[test]
    fn signature_must_match_exactly() {
        for sig in [b"LASX", b"lasf", b"LAS\0", b"FSAL"] {
            let mut buf = sample_bytes();
            buf[..4].copy_from_slice(sig);
            assert_eq!(read_las(&buf).unwrap_err(), LasError::BadSignature);
        }
    }

    #[test]
    fn inputs_shorter_than_signature_are_truncated() {
        for n in 0..4 {
            assert_eq!(read_las(&b"LASF"[..n]).unwrap_err(), LasError::Truncated);
        }
    }

    #[test]
    fn every_truncated_header_prefix_is_rejected() {
        let buf = sample_bytes();
        for n in 0..HEADER_LEN {
            assert_eq!(
                read_las(&buf[..n]).unwrap_err(),
                LasError::Truncated,
                "prefix length {n}"
            );
        }
    }

    #[test]
    fn every_truncated_point_prefix_is_rejected() {
        let buf = sample_bytes();
        for n in HEADER_LEN..buf.len() {
            assert_eq!(
                read_las(&buf[..n]).unwrap_err(),
                LasError::Truncated,
                "prefix length {n}"
            );
        }
    }

    #[test]
    fn point_count_beyond_data_is_truncated() {
        let body = record(100, 200, 300, 0, 0b0000_1001, classification::GROUND, 20);
        let buf = build_file(0, 20, u32::MAX, 227, 0.01, [0.0; 3], &body);
        assert_eq!(read_las(&buf).unwrap_err(), LasError::Truncated);
    }

    #[test]
    fn trailing_records_beyond_point_count_are_ignored() {
        let mut buf = sample_bytes();
        // Point count is the little-endian u32 at byte offset 107.
        buf[107..111].copy_from_slice(&1u32.to_le_bytes());
        let (h, pts) = read_las(&buf).unwrap();
        assert_eq!(h.point_count, 1);
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].classification, classification::GROUND);
    }

    #[test]
    fn zero_point_count_yields_no_points() {
        let buf = build_file(0, 20, 0, 227, 0.01, [0.0; 3], &[]);
        let (h, pts) = read_las(&buf).unwrap();
        assert_eq!(h.point_count, 0);
        assert!(pts.is_empty());
    }

    #[test]
    fn offset_past_end_of_file_is_truncated() {
        let body = record(100, 200, 300, 0, 0b0000_1001, classification::GROUND, 20);
        let past_end = build_file(0, 20, 1, 100_000, 0.01, [0.0; 3], &body);
        assert_eq!(read_las(&past_end).unwrap_err(), LasError::Truncated);
        let max_offset = build_file(0, 20, 1, u32::MAX, 0.01, [0.0; 3], &body);
        assert_eq!(read_las(&max_offset).unwrap_err(), LasError::Truncated);
    }

    #[test]
    fn offset_to_points_locates_records() {
        let mut body = vec![0xAB; 13];
        body.extend(sample_bytes().split_off(HEADER_LEN));
        let buf = build_file(0, 20, 2, 227 + 13, 0.01, [0.0; 3], &body);
        let (_, pts) = read_las(&buf).unwrap();
        assert_eq!(pts.len(), 2);
        assert!((pts[0].x - 1.0).abs() < 1e-9);
        assert!((pts[1].x - 2.0).abs() < 1e-9);
        assert_eq!(pts[1].classification, classification::BUILDING);
    }

    #[test]
    fn unsupported_point_formats_are_rejected() {
        for fmt in [11u8, 12, 255] {
            let buf = build_file(fmt, 20, 0, 227, 0.01, [0.0; 3], &[]);
            assert_eq!(
                read_las(&buf).unwrap_err(),
                LasError::UnsupportedFormat(fmt)
            );
        }
    }

    #[test]
    fn zero_record_length_uses_format_default_stride() {
        // ASPRS record sizes: format 0 = 20, 1 = 28, 2 = 26, 3 = 34 bytes.
        for (fmt, size) in [(0u8, 20usize), (1, 28), (2, 26), (3, 34)] {
            let mut body = record(100, 200, 300, 7, 0b0000_1001, classification::GROUND, size);
            body.extend(record(
                200,
                300,
                400,
                8,
                0b0000_1001,
                classification::BUILDING,
                size,
            ));
            let buf = build_file(fmt, 0, 2, 227, 0.01, [0.0; 3], &body);
            let (h, pts) = read_las(&buf).unwrap();
            assert_eq!(h.point_record_length, 0);
            assert_eq!(pts.len(), 2, "format {fmt}");
            assert!((pts[1].x - 2.0).abs() < 1e-9, "format {fmt}");
            assert_eq!(pts[1].intensity, 8, "format {fmt}");
            assert_eq!(pts[1].classification, classification::BUILDING);
        }
    }

    #[test]
    fn explicit_record_length_sets_stride() {
        // 24-byte records in format 0 leave four padding bytes per record.
        let mut body = record(100, 200, 300, 0, 0b0000_1001, classification::GROUND, 24);
        body.extend(record(
            200,
            300,
            400,
            0,
            0b0000_1001,
            classification::BUILDING,
            24,
        ));
        let buf = build_file(0, 24, 2, 227, 0.01, [0.0; 3], &body);
        let (h, pts) = read_las(&buf).unwrap();
        assert_eq!(h.point_record_length, 24);
        assert_eq!(pts.len(), 2);
        assert!((pts[1].z - 4.0).abs() < 1e-9);
        assert_eq!(pts[1].classification, classification::BUILDING);
    }

    #[test]
    fn scale_and_offset_are_applied_to_integer_coordinates() {
        let body = record(123_456, -500, 0, 0, 0b0000_1001, classification::GROUND, 20);
        let buf = build_file(0, 20, 1, 227, 0.001, [1000.0, -2000.0, 50.0], &body);
        let (h, pts) = read_las(&buf).unwrap();
        assert_eq!(h.scale, [0.001; 3]);
        assert_eq!(h.offset, [1000.0, -2000.0, 50.0]);
        assert!((pts[0].x - 1123.456).abs() < 1e-9);
        assert!((pts[0].y - (-2000.5)).abs() < 1e-9);
        assert!((pts[0].z - 50.0).abs() < 1e-9);
    }

    #[test]
    fn return_number_and_count_are_decoded_from_bit_fields() {
        // Bits 0-2 return number, bits 3-5 number of returns, bits 6-7 scan flags.
        let cases = [
            ((3u8 << 6) | (5 << 3) | 4, 4u8, 5u8),
            ((2 << 6) | (1 << 3) | 1, 1, 1),
            (0b0000_1000, 1, 1), // return number 0 is reported as 1
            ((1 << 3) | 3, 3, 1),
        ];
        for (bits, ret, count) in cases {
            let body = record(0, 0, 0, 0, bits, classification::GROUND, 20);
            let buf = build_file(0, 20, 1, 227, 0.01, [0.0; 3], &body);
            let (_, pts) = read_las(&buf).unwrap();
            assert_eq!(pts[0].return_number, ret, "bits {bits:#010b}");
            assert_eq!(pts[0].number_of_returns, count, "bits {bits:#010b}");
        }
    }

    #[test]
    fn intensity_and_classification_are_read_verbatim() {
        let body = record(0, 0, 0, 0xBEEF, 0b0000_1001, classification::WATER, 20);
        let buf = build_file(0, 20, 1, 227, 0.01, [0.0; 3], &body);
        let (_, pts) = read_las(&buf).unwrap();
        assert_eq!(pts[0].intensity, 0xBEEF);
        assert_eq!(pts[0].classification, 9);
    }

    #[test]
    fn approximate_volume_is_bounding_box_product() {
        let (mut h, _) = read_las(&sample_bytes()).unwrap();
        h.min = [1.0, 1.0, 1.0];
        h.max = [4.0, 5.0, 7.0];
        assert!((approximate_volume(&h) - 72.0).abs() < 1e-9);
    }

    #[test]
    fn approximate_volume_is_zero_for_degenerate_or_inverted_bounds() {
        let (mut h, _) = read_las(&sample_bytes()).unwrap();
        h.min = [0.0, 20.0, 0.0];
        h.max = [10.0, 10.0, 5.0];
        assert_eq!(approximate_volume(&h), 0.0, "inverted y bounds");
        h.min = [0.0, 0.0, 3.0];
        h.max = [10.0, 10.0, 3.0];
        assert_eq!(approximate_volume(&h), 0.0, "flat z bounds");
    }

    #[test]
    fn classification_codes_match_asprs_table() {
        assert_eq!(classification::NEVER_CLASSIFIED, 0);
        assert_eq!(classification::UNCLASSIFIED, 1);
        assert_eq!(classification::GROUND, 2);
        assert_eq!(classification::LOW_VEGETATION, 3);
        assert_eq!(classification::MED_VEGETATION, 4);
        assert_eq!(classification::HIGH_VEGETATION, 5);
        assert_eq!(classification::BUILDING, 6);
        assert_eq!(classification::WATER, 9);
    }

    #[test]
    fn mutated_and_truncated_inputs_never_panic() {
        // Deterministic xorshift so any failure is reproducible.
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let format1 = build_file(
            1,
            0,
            1,
            227,
            0.01,
            [0.0; 3],
            &record(5, 6, 7, 1, 0b0000_1001, classification::GROUND, 28),
        );
        for seed in [sample_bytes(), format1] {
            for _ in 0..2_000 {
                let mut buf = seed.clone();
                for _ in 0..(next() % 4 + 1) {
                    let idx = next() as usize % buf.len();
                    buf[idx] = next() as u8;
                }
                if next() % 4 == 0 {
                    let cut = next() as usize % (buf.len() + 1);
                    buf.truncate(cut);
                }
                if let Ok((h, pts)) = read_las(&buf) {
                    assert_eq!(pts.len(), h.point_count as usize);
                }
            }
        }
    }

    #[test]
    fn write_then_read_round_trips_formats_0_to_3() {
        let points = vec![
            LasPoint {
                x: 12.34,
                y: -5.67,
                z: 0.89,
                intensity: 700,
                return_number: 2,
                number_of_returns: 3,
                classification: classification::BUILDING,
                ..Default::default()
            },
            LasPoint {
                x: 100.0,
                y: 0.0,
                z: 42.5,
                intensity: 65535,
                return_number: 1,
                number_of_returns: 1,
                classification: classification::GROUND,
                ..Default::default()
            },
        ];
        for format in [0u8, 1, 2, 3, 6, 7, 8] {
            let buf = write_las(&points, format, [0.01; 3], [0.0; 3]).unwrap();
            let (h, back) = read_las(&buf).unwrap();
            assert_eq!(h.point_format, format);
            assert_eq!(h.point_count, 2);
            assert_eq!(back.len(), 2);
            for (a, b) in points.iter().zip(&back) {
                assert!((a.x - b.x).abs() <= 0.005 + 1e-9, "format {format}");
                assert!((a.y - b.y).abs() <= 0.005 + 1e-9, "format {format}");
                assert!((a.z - b.z).abs() <= 0.005 + 1e-9, "format {format}");
                assert_eq!(a.intensity, b.intensity);
                assert_eq!(a.return_number, b.return_number);
                assert_eq!(a.number_of_returns, b.number_of_returns);
                assert_eq!(a.classification, b.classification);
            }
        }
    }

    #[test]
    fn written_header_bounds_are_the_point_extents() {
        let points = vec![
            LasPoint {
                x: 1.0,
                y: 2.0,
                z: 3.0,
                intensity: 0,
                return_number: 1,
                number_of_returns: 1,
                classification: 0,
                ..Default::default()
            },
            LasPoint {
                x: 4.0,
                y: -1.0,
                z: 9.0,
                intensity: 0,
                return_number: 1,
                number_of_returns: 1,
                classification: 0,
                ..Default::default()
            },
        ];
        let buf = write_las(&points, 0, [0.001; 3], [0.0; 3]).unwrap();
        let (h, _) = read_las(&buf).unwrap();
        assert_eq!(h.min, [1.0, -1.0, 3.0]);
        assert_eq!(h.max, [4.0, 2.0, 9.0]);
    }

    #[test]
    fn writer_rejects_bad_input() {
        let p = LasPoint {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            intensity: 0,
            return_number: 1,
            number_of_returns: 1,
            classification: 0,
            ..Default::default()
        };
        assert_eq!(
            write_las(&[p], 4, [0.01; 3], [0.0; 3]).unwrap_err(),
            LasError::UnsupportedFormat(4)
        );
        assert_eq!(
            write_las(&[p], 0, [0.0, 0.01, 0.01], [0.0; 3]).unwrap_err(),
            LasError::InvalidNumber
        );
        let far = LasPoint { x: 1e12, ..p };
        assert_eq!(
            write_las(&[far], 0, [0.01; 3], [0.0; 3]).unwrap_err(),
            LasError::InvalidNumber
        );
        let nan = LasPoint { x: f64::NAN, ..p };
        assert_eq!(
            write_las(&[nan], 0, [0.01; 3], [0.0; 3]).unwrap_err(),
            LasError::InvalidNumber
        );
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;

    fn point(gps: f64, rgb: [u16; 3], nir: u16) -> LasPoint {
        LasPoint {
            x: 1.0,
            y: 2.0,
            z: 3.0,
            intensity: 7,
            return_number: 2,
            number_of_returns: 3,
            classification: 2,
            scan_angle: 12.0,
            gps_time: Some(gps),
            rgb: Some(rgb),
            nir: Some(nir),
        }
    }

    #[test]
    fn optional_fields_round_trip_for_each_format() {
        let p = point(1234.5, [100, 200, 300], 4000);
        for format in [1u8, 2, 3, 6, 7, 8] {
            let buf = write_las(&[p], format, [0.01; 3], [0.0; 3]).unwrap();
            let (_, back) = read_las(&buf).unwrap();
            let b = back[0];
            if has_gps(format) {
                assert_eq!(b.gps_time, Some(1234.5), "format {format}");
            } else {
                assert_eq!(b.gps_time, None, "format {format}");
            }
            if has_rgb(format) {
                assert_eq!(b.rgb, Some([100, 200, 300]), "format {format}");
            } else {
                assert_eq!(b.rgb, None, "format {format}");
            }
            if has_nir(format) {
                assert_eq!(b.nir, Some(4000), "format {format}");
            } else {
                assert_eq!(b.nir, None, "format {format}");
            }
        }
    }

    #[test]
    fn extended_scan_angle_and_full_class_byte() {
        let p = LasPoint {
            scan_angle: -30.0,
            classification: 233, // extended class kept whole in format 6
            ..point(0.0, [0; 3], 0)
        };
        let buf = write_las(&[p], 6, [0.01; 3], [0.0; 3]).unwrap();
        let (_, back) = read_las(&buf).unwrap();
        assert!((back[0].scan_angle + 30.0).abs() < 0.01);
        assert_eq!(back[0].classification, 233);
        assert_eq!(back[0].return_number, 2);
        assert_eq!(back[0].number_of_returns, 3);
    }

    #[test]
    fn las_14_header_carries_the_64_bit_point_count() {
        let p = point(0.0, [0; 3], 0);
        let buf = write_las(&[p, p], 6, [0.01; 3], [0.0; 3]).unwrap();
        let (h, back) = read_las(&buf).unwrap();
        assert_eq!((h.version_major, h.version_minor), (1, 4));
        assert_eq!(h.point_count, 2);
        assert_eq!(back.len(), 2);
        assert_eq!(h.offset_to_points, 375);
    }

    #[test]
    fn wave_packet_formats_are_read_by_stride() {
        // Format 4 is a format-1 record plus a 29-byte wave packet. Two records
        // must decode to two points with the packet skipped.
        let mut body = Vec::new();
        for i in 0..2i32 {
            let mut rec = vec![0u8; 57];
            rec[0..4].copy_from_slice(&(i * 100).to_le_bytes());
            rec[20..28].copy_from_slice(&(9.5 + f64::from(i)).to_le_bytes());
            body.extend_from_slice(&rec);
        }
        let mut buf = vec![0u8; 227];
        buf[0..4].copy_from_slice(b"LASF");
        buf[24] = 1;
        buf[25] = 2;
        buf[96..100].copy_from_slice(&227u32.to_le_bytes());
        buf[104] = 4;
        buf[105..107].copy_from_slice(&57u16.to_le_bytes());
        buf[107..111].copy_from_slice(&2u32.to_le_bytes());
        for (i, v) in [0.01f64; 3].iter().enumerate() {
            buf[131 + 8 * i..139 + 8 * i].copy_from_slice(&v.to_le_bytes());
        }
        buf.extend_from_slice(&body);
        let (_, pts) = read_las(&buf).unwrap();
        assert_eq!(pts.len(), 2);
        assert!((pts[1].x - 1.0).abs() < 1e-9);
        assert_eq!(pts[1].gps_time, Some(10.5));
        assert_eq!(pts[0].rgb, None);
    }
}
