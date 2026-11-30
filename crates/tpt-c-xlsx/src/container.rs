// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A minimal ZIP container for OOXML packages.
//!
//! The writer emits stored (uncompressed) entries with fixed timestamps, so the
//! output is deterministic. The reader accepts stored and deflate entries, which
//! covers both this crate's output and common spreadsheet tools. Neither side
//! supports ZIP64, encryption, or multi-disk archives. Every read is
//! bounds-checked and returns an error on malformed input.

use std::io::Read;

use crate::XlsxError;

const LOCAL_SIG: u32 = 0x0403_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;
/// 1980-01-01 in DOS date format, used for every entry so output is reproducible.
const DOS_DATE: u16 = 0x0021;

/// Standard CRC-32 (reflected, polynomial 0xEDB88320), bitwise.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Build a ZIP archive holding `entries` as stored (uncompressed) members.
pub(crate) fn write_stored(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, XlsxError> {
    let too_big = || XlsxError::Container("entry or archive exceeds 4 GiB".into());
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let offset = u32::try_from(out.len()).map_err(|_| too_big())?;
        let size = u32::try_from(data.len()).map_err(|_| too_big())?;
        let name_len = u16::try_from(name.len()).map_err(|_| too_big())?;
        let crc = crc32(data);

        // Local file header (30 bytes plus name), then the data.
        out.extend_from_slice(&LOCAL_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method: stored
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&DOS_DATE.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes()); // compressed size
        out.extend_from_slice(&size.to_le_bytes()); // uncompressed size
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra length
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);

        // Central directory record for the same entry.
        central.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&0u16.to_le_bytes()); // method
        central.extend_from_slice(&0u16.to_le_bytes()); // time
        central.extend_from_slice(&DOS_DATE.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra length
        central.extend_from_slice(&0u16.to_le_bytes()); // comment length
        central.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        central.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }

    let cd_offset = u32::try_from(out.len()).map_err(|_| too_big())?;
    let cd_size = u32::try_from(central.len()).map_err(|_| too_big())?;
    let count = u16::try_from(entries.len()).map_err(|_| too_big())?;
    out.extend_from_slice(&central);
    out.extend_from_slice(&EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0u16.to_le_bytes()); // disk with central directory
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment length
    Ok(out)
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, XlsxError> {
    let s = b
        .get(at..at + 2)
        .ok_or(XlsxError::Container("truncated field".into()))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, XlsxError> {
    let s = b
        .get(at..at + 4)
        .ok_or(XlsxError::Container("truncated field".into()))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Read every entry of a ZIP archive as `(name, bytes)`, in central-directory
/// order.
///
/// Supports stored (method 0) and deflate (method 8) entries. Other methods,
/// ZIP64 archives and malformed structure return [`XlsxError::Container`].
///
/// # Errors
///
/// Returns [`XlsxError::Container`] for malformed or unsupported archives.
pub fn read_package(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, XlsxError> {
    // The end-of-central-directory record is 22 bytes plus an optional comment of
    // at most 65535 bytes, so search backwards from the end.
    let len = bytes.len();
    if len < 22 {
        return Err(XlsxError::Container("too short to be a ZIP archive".into()));
    }
    let lowest = len.saturating_sub(22 + 65_535);
    let mut eocd = None;
    let mut at = len - 22;
    loop {
        if u32_at(bytes, at)? == EOCD_SIG {
            eocd = Some(at);
            break;
        }
        if at == lowest {
            break;
        }
        at -= 1;
    }
    let eocd = eocd.ok_or(XlsxError::Container(
        "no end-of-central-directory record".into(),
    ))?;
    let count = usize::from(u16_at(bytes, eocd + 10)?);
    let cd_offset = u32_at(bytes, eocd + 16)? as usize;

    let mut entries = Vec::with_capacity(count);
    let mut p = cd_offset;
    for _ in 0..count {
        if u32_at(bytes, p)? != CENTRAL_SIG {
            return Err(XlsxError::Container("bad central directory record".into()));
        }
        let method = u16_at(bytes, p + 10)?;
        let compressed = u32_at(bytes, p + 20)? as usize;
        let uncompressed = u32_at(bytes, p + 24)? as usize;
        let name_len = usize::from(u16_at(bytes, p + 28)?);
        let extra_len = usize::from(u16_at(bytes, p + 30)?);
        let comment_len = usize::from(u16_at(bytes, p + 32)?);
        let local = u32_at(bytes, p + 42)? as usize;
        let name_bytes = bytes
            .get(p + 46..p + 46 + name_len)
            .ok_or(XlsxError::Container("truncated entry name".into()))?;
        let name = String::from_utf8(name_bytes.to_vec())
            .map_err(|_| XlsxError::Container("entry name is not UTF-8".into()))?;
        p = p + 46 + name_len + extra_len + comment_len;

        // The local header repeats the name and may carry a different extra
        // field length, so read its lengths rather than reusing the central ones.
        if u32_at(bytes, local)? != LOCAL_SIG {
            return Err(XlsxError::Container("bad local header".into()));
        }
        let local_name = usize::from(u16_at(bytes, local + 26)?);
        let local_extra = usize::from(u16_at(bytes, local + 28)?);
        let start = local + 30 + local_name + local_extra;
        let raw = bytes
            .get(start..start + compressed)
            .ok_or(XlsxError::Container("entry data is truncated".into()))?;

        let data = match method {
            0 => raw.to_vec(),
            8 => {
                let mut out = Vec::with_capacity(uncompressed);
                flate2::read::DeflateDecoder::new(raw)
                    .read_to_end(&mut out)
                    .map_err(|_| XlsxError::Container("deflate data is corrupt".into()))?;
                out
            }
            other => {
                return Err(XlsxError::Container(format!(
                    "unsupported compression method {other}"
                )))
            }
        };
        if data.len() != uncompressed {
            return Err(XlsxError::Container(
                "entry size does not match header".into(),
            ));
        }
        entries.push((name, data));
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_the_standard_check_value() {
        // The CRC-32 check value for the ASCII digits "123456789" is 0xCBF43926.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn stored_archive_round_trips() {
        let entries = vec![
            ("a.txt".to_string(), b"hello".to_vec()),
            ("dir/b.xml".to_string(), b"<x/>".to_vec()),
            ("empty".to_string(), Vec::new()),
        ];
        let bytes = write_stored(&entries).unwrap();
        assert_eq!(read_package(&bytes).unwrap(), entries);
    }

    #[test]
    fn output_is_deterministic() {
        let entries = vec![("a".to_string(), b"same".to_vec())];
        assert_eq!(
            write_stored(&entries).unwrap(),
            write_stored(&entries).unwrap()
        );
    }

    #[test]
    fn truncated_and_garbage_inputs_are_errors_not_panics() {
        let entries = vec![("a.txt".to_string(), b"hello world".to_vec())];
        let bytes = write_stored(&entries).unwrap();
        for end in 0..bytes.len() {
            let _ = read_package(&bytes[..end]);
        }
        assert!(read_package(b"not a zip at all, definitely not").is_err());
    }

    #[test]
    fn reads_deflate_entries_written_by_another_tool() {
        // A minimal deflate-compressed entry: "hi" as a raw deflate stream.
        let raw = [0xCBu8, 0xC8, 0x04, 0x00];
        let name = b"x.txt";
        let mut b = Vec::new();
        b.extend_from_slice(&LOCAL_SIG.to_le_bytes());
        b.extend_from_slice(&[20, 0, 0, 0, 8, 0, 0, 0]); // version, flags, method 8, time
        b.extend_from_slice(&DOS_DATE.to_le_bytes());
        b.extend_from_slice(&crc32(b"hi").to_le_bytes());
        b.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&(name.len() as u16).to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(name);
        b.extend_from_slice(&raw);
        let cd_at = b.len();
        b.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
        b.extend_from_slice(&[20, 0, 20, 0, 0, 0, 8, 0, 0, 0]); // made by, needed, flags, method, time
        b.extend_from_slice(&DOS_DATE.to_le_bytes());
        b.extend_from_slice(&crc32(b"hi").to_le_bytes());
        b.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&(name.len() as u16).to_le_bytes());
        b.extend_from_slice(&[0; 2 + 2 + 2 + 2 + 4]); // extra, comment, disk, attrs
        b.extend_from_slice(&0u32.to_le_bytes()); // local header offset
        b.extend_from_slice(name);
        let cd_size = b.len() - cd_at;
        b.extend_from_slice(&EOCD_SIG.to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0, 1, 0, 1, 0]);
        b.extend_from_slice(&(cd_size as u32).to_le_bytes());
        b.extend_from_slice(&(cd_at as u32).to_le_bytes());
        b.extend_from_slice(&[0, 0]);
        let got = read_package(&b).unwrap();
        assert_eq!(got, vec![("x.txt".to_string(), b"hi".to_vec())]);
    }
}
