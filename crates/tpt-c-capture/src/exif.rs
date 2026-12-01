// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Minimal JPEG EXIF reader.
//!
//! Reads the APP1 segment, the TIFF header, IFD0, the Exif sub-IFD and the GPS
//! IFD. Every read is bounds-checked, so malformed files produce an error rather
//! than a panic. Thumbnails, maker notes and XMP are ignored.

use crate::CaptureError;

/// A GPS fix from the EXIF GPS IFD.
#[derive(Clone, Debug, PartialEq)]
pub struct GpsPosition {
    /// Latitude in decimal degrees, positive north.
    pub latitude: f64,
    /// Longitude in decimal degrees, positive east.
    pub longitude: f64,
    /// Altitude in metres, if recorded. Negative when below sea level.
    pub altitude_m: Option<f64>,
}

/// The EXIF values the capture pipeline uses. Anything absent is `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExifInfo {
    /// Pixel width of the full image (`PixelXDimension`).
    pub image_width: Option<u32>,
    /// Pixel height of the full image (`PixelYDimension`).
    pub image_height: Option<u32>,
    /// Focal length in millimetres (`FocalLength`).
    pub focal_length_mm: Option<f64>,
    /// 35 mm equivalent focal length (`FocalLengthIn35mmFilm`).
    pub focal_length_35mm: Option<f64>,
    /// Physical sensor width in millimetres, derived from the focal-plane
    /// resolution tags. Absent if those tags are missing.
    pub sensor_width_mm: Option<f64>,
    /// EXIF orientation, 1 to 8 (`Orientation`).
    pub orientation: Option<u16>,
    /// Capture time as written in EXIF, `YYYY:MM:DD HH:MM:SS`.
    pub date_time: Option<String>,
    /// GPS position, if the GPS IFD holds a latitude and longitude.
    pub gps: Option<GpsPosition>,
}

const TYPE_BYTE: u16 = 1;
const TYPE_ASCII: u16 = 2;
const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;
const TYPE_RATIONAL: u16 = 5;

/// Read EXIF from JPEG bytes.
///
/// # Errors
///
/// Returns [`CaptureError::Exif`] if the bytes are not a JPEG, the APP1 Exif segment
/// is missing, or the TIFF structure is malformed. A file with an EXIF segment that
/// lacks particular tags still succeeds, with those fields `None`.
pub fn read_exif(jpeg: &[u8]) -> Result<ExifInfo, CaptureError> {
    if jpeg.get(..2) != Some(&[0xff, 0xd8]) {
        return Err(CaptureError::Exif("not a JPEG (missing SOI)".into()));
    }
    let tiff = find_exif_segment(jpeg)?;
    parse_tiff(tiff)
}

fn find_exif_segment(jpeg: &[u8]) -> Result<&[u8], CaptureError> {
    let mut pos = 2usize;
    loop {
        if jpeg.get(pos) != Some(&0xff) {
            return Err(CaptureError::Exif(
                "no APP1 Exif segment before image data".into(),
            ));
        }
        // Skip fill bytes.
        while jpeg.get(pos) == Some(&0xff) {
            pos += 1;
        }
        let marker = *jpeg
            .get(pos)
            .ok_or_else(|| CaptureError::Exif("truncated marker".into()))?;
        pos += 1;
        if marker == 0xda || marker == 0xd9 {
            return Err(CaptureError::Exif(
                "no APP1 Exif segment before image data".into(),
            ));
        }
        // Standalone markers without a length.
        if (0xd0..=0xd7).contains(&marker) || marker == 0x01 {
            continue;
        }
        let len_bytes = jpeg
            .get(pos..pos + 2)
            .ok_or_else(|| CaptureError::Exif("truncated segment length".into()))?;
        let len = u16::from_be_bytes([len_bytes[0], len_bytes[1]]) as usize;
        if len < 2 {
            return Err(CaptureError::Exif("segment length below 2".into()));
        }
        let body = jpeg
            .get(pos + 2..pos + len)
            .ok_or_else(|| CaptureError::Exif("segment runs past the end of the file".into()))?;
        if marker == 0xe1 && body.starts_with(b"Exif\0\0") {
            return Ok(&body[6..]);
        }
        pos += len;
    }
}

#[derive(Clone, Copy)]
struct Order {
    little: bool,
}

impl Order {
    fn u16(self, b: &[u8], at: usize) -> Option<u16> {
        let s = b.get(at..at + 2)?;
        Some(if self.little {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    }

    fn u32(self, b: &[u8], at: usize) -> Option<u32> {
        let s = b.get(at..at + 4)?;
        let a = [s[0], s[1], s[2], s[3]];
        Some(if self.little {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        })
    }
}

/// One IFD entry: tag, type, count, and the byte offset of its value in the TIFF
/// block (inline values are mapped to where they sit in the entry).
struct Entry {
    tag: u16,
    typ: u16,
    count: u32,
    value_at: usize,
}

fn read_ifd(tiff: &[u8], order: Order, offset: usize) -> Result<Vec<Entry>, CaptureError> {
    let n = order
        .u16(tiff, offset)
        .ok_or_else(|| CaptureError::Exif("IFD offset out of range".into()))? as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let at = offset + 2 + i * 12;
        tiff.get(at..at + 12)
            .ok_or_else(|| CaptureError::Exif("IFD entry runs past the end".into()))?;
        let tag = order.u16(tiff, at).unwrap_or(0);
        let typ = order.u16(tiff, at + 2).unwrap_or(0);
        let count = order.u32(tiff, at + 4).unwrap_or(0);
        let size = type_size(typ).saturating_mul(count as usize);
        let value_at = if size <= 4 {
            at + 8
        } else {
            order.u32(tiff, at + 8).unwrap_or(0) as usize
        };
        out.push(Entry {
            tag,
            typ,
            count,
            value_at,
        });
    }
    Ok(out)
}

fn type_size(typ: u16) -> usize {
    match typ {
        TYPE_BYTE | TYPE_ASCII | 7 => 1,
        TYPE_SHORT => 2,
        TYPE_LONG | 9 => 4,
        TYPE_RATIONAL | 10 => 8,
        _ => 0,
    }
}

fn find(entries: &[Entry], tag: u16) -> Option<&Entry> {
    entries.iter().find(|e| e.tag == tag)
}

fn short(tiff: &[u8], order: Order, e: &Entry) -> Option<u16> {
    if e.typ != TYPE_SHORT || e.count < 1 {
        return None;
    }
    order.u16(tiff, e.value_at)
}

fn long(tiff: &[u8], order: Order, e: &Entry) -> Option<u32> {
    match e.typ {
        TYPE_LONG => order.u32(tiff, e.value_at),
        TYPE_SHORT => order.u16(tiff, e.value_at).map(u32::from),
        _ => None,
    }
}

fn rational(tiff: &[u8], order: Order, e: &Entry, index: usize) -> Option<f64> {
    if e.typ != TYPE_RATIONAL || (index as u32) >= e.count {
        return None;
    }
    let at = e.value_at + index * 8;
    let num = order.u32(tiff, at)? as f64;
    let den = order.u32(tiff, at + 4)? as f64;
    if den == 0.0 {
        None
    } else {
        Some(num / den)
    }
}

fn ascii(tiff: &[u8], e: &Entry) -> Option<String> {
    if e.typ != TYPE_ASCII {
        return None;
    }
    let bytes = tiff.get(e.value_at..e.value_at + e.count as usize)?;
    let text: String = bytes
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect();
    Some(text.trim().to_owned()).filter(|s| !s.is_empty())
}

fn parse_tiff(tiff: &[u8]) -> Result<ExifInfo, CaptureError> {
    let order = match tiff.get(..2) {
        Some(b"II") => Order { little: true },
        Some(b"MM") => Order { little: false },
        _ => return Err(CaptureError::Exif("TIFF byte-order mark missing".into())),
    };
    if order.u16(tiff, 2) != Some(42) {
        return Err(CaptureError::Exif("TIFF magic number is not 42".into()));
    }
    let ifd0_at = order
        .u32(tiff, 4)
        .ok_or_else(|| CaptureError::Exif("TIFF header is truncated".into()))?
        as usize;
    let ifd0 = read_ifd(tiff, order, ifd0_at)?;
    let mut info = ExifInfo::default();

    if let Some(e) = find(&ifd0, 0x0112) {
        info.orientation = short(tiff, order, e);
    }
    let mut x_res: Option<f64> = None;
    let mut res_unit: Option<u16> = None;

    if let Some(e) = find(&ifd0, 0x8769) {
        if let Some(off) = long(tiff, order, e) {
            let exif = read_ifd(tiff, order, off as usize)?;
            info.image_width = find(&exif, 0xa002)
                .and_then(|e| long(tiff, order, e))
                .filter(|&v| v > 0);
            info.image_height = find(&exif, 0xa003)
                .and_then(|e| long(tiff, order, e))
                .filter(|&v| v > 0);
            info.focal_length_mm = find(&exif, 0x920a).and_then(|e| rational(tiff, order, e, 0));
            info.focal_length_35mm = find(&exif, 0xa405)
                .and_then(|e| short(tiff, order, e))
                .map(f64::from)
                .filter(|&v| v > 0.0);
            info.date_time = find(&exif, 0x9003).and_then(|e| ascii(tiff, e));
            x_res = find(&exif, 0xa20e).and_then(|e| rational(tiff, order, e, 0));
            res_unit = find(&exif, 0xa210).and_then(|e| short(tiff, order, e));
        }
    }
    if let (Some(px), Some(res)) = (info.image_width, x_res) {
        // The focal-plane resolution is pixels per unit, so sensor width is the
        // pixel width over that density, converted to millimetres.
        let unit_mm = match res_unit {
            Some(2) | None => 25.4, // inches (the EXIF default)
            Some(3) => 10.0,        // centimetres
            _ => 0.0,
        };
        if unit_mm > 0.0 && res > 0.0 {
            info.sensor_width_mm = Some(f64::from(px) / res * unit_mm);
        }
    }

    if let Some(e) = find(&ifd0, 0x8825) {
        if let Some(off) = long(tiff, order, e) {
            let gps = read_ifd(tiff, order, off as usize)?;
            info.gps = parse_gps(tiff, order, &gps);
        }
    }
    Ok(info)
}

fn dms(tiff: &[u8], order: Order, e: &Entry) -> Option<f64> {
    if e.typ != TYPE_RATIONAL || e.count < 3 {
        return None;
    }
    let d = rational(tiff, order, e, 0)?;
    let m = rational(tiff, order, e, 1)?;
    let s = rational(tiff, order, e, 2)?;
    Some(d + m / 60.0 + s / 3600.0)
}

fn parse_gps(tiff: &[u8], order: Order, entries: &[Entry]) -> Option<GpsPosition> {
    let lat_ref = find(entries, 1).and_then(|e| ascii(tiff, e));
    let lat = find(entries, 2).and_then(|e| dms(tiff, order, e))?;
    let lon_ref = find(entries, 3).and_then(|e| ascii(tiff, e));
    let lon = find(entries, 4).and_then(|e| dms(tiff, order, e))?;
    let altitude_m = find(entries, 6)
        .and_then(|e| rational(tiff, order, e, 0))
        .map(|alt| {
            // GPSAltitudeRef 1 means below sea level.
            let below = find(entries, 5).and_then(|e| {
                (e.typ == TYPE_BYTE)
                    .then(|| tiff.get(e.value_at).copied())
                    .flatten()
            }) == Some(1);
            if below {
                -alt
            } else {
                alt
            }
        });
    let latitude = if lat_ref.as_deref() == Some("S") {
        -lat
    } else {
        lat
    };
    let longitude = if lon_ref.as_deref() == Some("W") {
        -lon
    } else {
        lon
    };
    if !(latitude.is_finite() && longitude.is_finite()) {
        return None;
    }
    Some(GpsPosition {
        latitude,
        longitude,
        altitude_m,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a little-endian TIFF block with IFD0 holding Orientation and an
    /// Exif pointer, the Exif IFD holding the camera tags, and a GPS IFD.
    fn exif_block() -> Vec<u8> {
        let mut t: Vec<u8> = b"II*\0".to_vec();
        t.extend_from_slice(&8u32.to_le_bytes()); // IFD0 at 8

        // IFD0: Orientation (inline), ExifIFD pointer, GPSIFD pointer.
        let entries0: Vec<[u8; 12]> = vec![
            entry(0x0112, TYPE_SHORT, 1, &6u16.to_le_bytes()),
            entry(0x8769, TYPE_LONG, 1, &0u32.to_le_bytes()), // patched below
            entry(0x8825, TYPE_LONG, 1, &0u32.to_le_bytes()), // patched below
        ];
        t.extend_from_slice(&(entries0.len() as u16).to_le_bytes());
        let ptr_positions: Vec<usize> = (0..entries0.len()).map(|i| t.len() + i * 12 + 8).collect();
        for e in &entries0 {
            t.extend_from_slice(e);
        }
        t.extend_from_slice(&0u32.to_le_bytes());

        // Exif IFD: PixelX, PixelY, FocalLength (rational, out-of-line),
        // FocalLengthIn35mm, DateTimeOriginal (out-of-line), FocalPlaneXRes,
        // FocalPlaneResUnit.
        let exif_at = t.len();
        let mut exif_entries: Vec<[u8; 12]> = vec![
            entry(0xa002, TYPE_LONG, 1, &4000u32.to_le_bytes()),
            entry(0xa003, TYPE_LONG, 1, &3000u32.to_le_bytes()),
            entry(0x920a, TYPE_RATIONAL, 1, &[0u8; 4]), // patched: offset of rational
            entry(0xa405, TYPE_SHORT, 1, &26u16.to_le_bytes()),
            entry(0x9003, TYPE_ASCII, 20, &[0u8; 4]), // patched: offset of string
            entry(0xa20e, TYPE_RATIONAL, 1, &[0u8; 4]), // patched
            entry(0xa210, TYPE_SHORT, 1, &2u16.to_le_bytes()),
        ];
        t.extend_from_slice(&(exif_entries.len() as u16).to_le_bytes());
        let exif_entries_at = t.len();
        t.extend_from_slice(&vec![0u8; exif_entries.len() * 12]);
        t.extend_from_slice(&0u32.to_le_bytes());
        // Out-of-line values.
        let rat_focal = t.len();
        t.extend_from_slice(&4500u32.to_le_bytes()); // 4.5 mm
        t.extend_from_slice(&1000u32.to_le_bytes());
        let date_at = t.len();
        t.extend_from_slice(b"2026:05:01 10:20:30\0");
        let rat_xres = t.len();
        t.extend_from_slice(&3000u32.to_le_bytes()); // 3000 px per inch
        t.extend_from_slice(&1u32.to_le_bytes());
        exif_entries[2] = entry(0x920a, TYPE_RATIONAL, 1, &(rat_focal as u32).to_le_bytes());
        exif_entries[4] = entry(0x9003, TYPE_ASCII, 20, &(date_at as u32).to_le_bytes());
        exif_entries[5] = entry(0xa20e, TYPE_RATIONAL, 1, &(rat_xres as u32).to_le_bytes());
        for (i, e) in exif_entries.iter().enumerate() {
            t[exif_entries_at + i * 12..exif_entries_at + i * 12 + 12].copy_from_slice(e);
        }

        // GPS IFD: lat ref N, lat 36 deg 50' 0", lon ref E, lon 174 deg 45' 0",
        // altitude ref 0, altitude 12.5 m.
        let gps_at = t.len();
        let mut gps_entries: Vec<[u8; 12]> = vec![
            entry(1, TYPE_ASCII, 2, b"N\0\0\0"),
            entry(2, TYPE_RATIONAL, 3, &[0u8; 4]),
            entry(3, TYPE_ASCII, 2, b"E\0\0\0"),
            entry(4, TYPE_RATIONAL, 3, &[0u8; 4]),
            entry(5, TYPE_BYTE, 1, &[0, 0, 0, 0]),
            entry(6, TYPE_RATIONAL, 1, &[0u8; 4]),
        ];
        t.extend_from_slice(&(gps_entries.len() as u16).to_le_bytes());
        let gps_entries_at = t.len();
        t.extend_from_slice(&vec![0u8; gps_entries.len() * 12]);
        t.extend_from_slice(&0u32.to_le_bytes());
        let lat_at = t.len();
        for (n, d) in [(36u32, 1u32), (50, 1), (0, 1)] {
            t.extend_from_slice(&n.to_le_bytes());
            t.extend_from_slice(&d.to_le_bytes());
        }
        let lon_at = t.len();
        for (n, d) in [(174u32, 1u32), (45, 1), (0, 1)] {
            t.extend_from_slice(&n.to_le_bytes());
            t.extend_from_slice(&d.to_le_bytes());
        }
        let alt_at = t.len();
        t.extend_from_slice(&125u32.to_le_bytes());
        t.extend_from_slice(&10u32.to_le_bytes());
        gps_entries[1] = entry(2, TYPE_RATIONAL, 3, &(lat_at as u32).to_le_bytes());
        gps_entries[3] = entry(4, TYPE_RATIONAL, 3, &(lon_at as u32).to_le_bytes());
        gps_entries[5] = entry(6, TYPE_RATIONAL, 1, &(alt_at as u32).to_le_bytes());
        for (i, e) in gps_entries.iter().enumerate() {
            t[gps_entries_at + i * 12..gps_entries_at + i * 12 + 12].copy_from_slice(e);
        }

        // Patch IFD0's pointers.
        t[ptr_positions[1]..ptr_positions[1] + 4].copy_from_slice(&(exif_at as u32).to_le_bytes());
        t[ptr_positions[2]..ptr_positions[2] + 4].copy_from_slice(&(gps_at as u32).to_le_bytes());
        t
    }

    fn entry(tag: u16, typ: u16, count: u32, value: &[u8]) -> [u8; 12] {
        let mut e = [0u8; 12];
        e[0..2].copy_from_slice(&tag.to_le_bytes());
        e[2..4].copy_from_slice(&typ.to_le_bytes());
        e[4..8].copy_from_slice(&count.to_le_bytes());
        let n = value.len().min(4);
        e[8..8 + n].copy_from_slice(&value[..n]);
        e
    }

    fn jpeg_with_exif(tiff: &[u8]) -> Vec<u8> {
        let mut seg = b"Exif\0\0".to_vec();
        seg.extend_from_slice(tiff);
        let mut out = vec![0xff, 0xd8, 0xff, 0xe1];
        out.extend_from_slice(&((seg.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&seg);
        out.extend_from_slice(&[0xff, 0xda, 0x00, 0x02, 0xff, 0xd9]);
        out
    }

    #[test]
    fn reads_camera_gps_and_orientation_tags() {
        let info = read_exif(&jpeg_with_exif(&exif_block())).unwrap();
        assert_eq!(info.image_width, Some(4000));
        assert_eq!(info.image_height, Some(3000));
        assert!((info.focal_length_mm.unwrap() - 4.5).abs() < 1e-12);
        assert_eq!(info.focal_length_35mm, Some(26.0));
        // 4000 px at 3000 px/inch is 1.3333 inch = 33.867 mm.
        assert!((info.sensor_width_mm.unwrap() - 4000.0 / 3000.0 * 25.4).abs() < 1e-9);
        assert_eq!(info.orientation, Some(6));
        assert_eq!(info.date_time.as_deref(), Some("2026:05:01 10:20:30"));
        let gps = info.gps.unwrap();
        assert!((gps.latitude - 36.8333333).abs() < 1e-6, "{gps:?}");
        assert!((gps.longitude - 174.75).abs() < 1e-9);
        assert!((gps.altitude_m.unwrap() - 12.5).abs() < 1e-12);
    }

    #[test]
    fn rejects_non_jpeg_and_missing_exif() {
        assert!(matches!(read_exif(b"PNG..."), Err(CaptureError::Exif(_))));
        let no_exif = [0xff, 0xd8, 0xff, 0xda, 0x00, 0x02, 0xff, 0xd9];
        assert!(matches!(read_exif(&no_exif), Err(CaptureError::Exif(_))));
    }

    #[test]
    fn every_truncation_of_a_jpeg_is_handled_without_panic() {
        let bytes = jpeg_with_exif(&exif_block());
        for n in 0..bytes.len() {
            let _ = read_exif(&bytes[..n]);
        }
    }
}
