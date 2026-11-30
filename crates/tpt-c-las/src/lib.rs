// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! LAS / LAZ point-cloud reading (LAS binary, formats 0–3) and writing.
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
    /// A numeric conversion failed.
    #[error("invalid numeric field")]
    InvalidNumber,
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
    /// Water.
    pub const WATER: u8 = 9;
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
    /// Number of point records.
    pub point_count: u32,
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
#[derive(Clone, Copy, Debug, PartialEq)]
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
    /// ASPRS classification code.
    pub classification: u8,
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
    fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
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
    let _header_size = r.u16()?; // kept for stream alignment; points are located via offset_to_points
    let offset_to_points = r.u32()?;
    r.skip(4)?; // number of var length records
    let point_format = r.u8()?;
    let point_record_length = r.u16()?;
    let point_count = r.u32()?;
    r.skip(20)?; // legacy points by return
    let scale = [r.f64()?, r.f64()?, r.f64()?];
    let offset = [r.f64()?, r.f64()?, r.f64()?];
    let min = [r.f64()?, r.f64()?, r.f64()?];
    let max = [r.f64()?, r.f64()?, r.f64()?];

    if point_format > 3 {
        return Err(LasError::UnsupportedFormat(point_format));
    }
    let record_len = if point_record_length == 0 {
        base_point_len(point_format)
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
        if end > data.len() {
            return Err(LasError::Truncated);
        }
        let mut pr = Reader { b: data, pos: p };
        let xi = pr.i32()?;
        let yi = pr.i32()?;
        let zi = pr.i32()?;
        let intensity = pr.u16()?;
        let bits = pr.u8()?;
        let return_number = bits & 0x07;
        let number_of_returns = (bits >> 3) & 0x07;
        // Classification follows immediately; scan direction and edge-of-flight
        // are bits 6-7 of the same byte. The remaining record bytes (scan angle
        // rank, user data, point source id) are skipped via record_len strides.
        let classification = pr.u8()?;
        points.push(LasPoint {
            x: xi as f64 * scale[0] + offset[0],
            y: yi as f64 * scale[1] + offset[1],
            z: zi as f64 * scale[2] + offset[2],
            intensity,
            return_number: return_number.max(1),
            number_of_returns: number_of_returns.max(1),
            classification,
        });
        p = end;
    }
    Ok((header, points))
}

/// Size in bytes of the ASPRS point data record for formats 0-3.
fn base_point_len(format: u8) -> usize {
    match format {
        1 => 28,
        2 => 26,
        3 => 34,
        _ => 20,
    }
}

/// Approximate point-cloud volume by multiplying point count by cell volume of
/// the bounding box divided evenly (a coarse but deterministic estimate).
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
        push_f64s(&mut b, [0.0; 3]); // min
        push_f64s(&mut b, [10.0, 10.0, 5.0]); // max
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
        for fmt in [4u8, 5, 6, 7, 8, 9, 10, 255] {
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
}
