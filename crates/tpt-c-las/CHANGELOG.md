# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- Point formats 1-10: optional GPS time, RGB and NIR fields on LasPoint (formats 4, 5, 9, 10 wave packets are skipped by stride)
- LAS 1.4 headers: 64-bit point count at byte 247 and extended scan angle (0.006-degree units) and 4-bit return fields
- write_las for formats 6-8 with a LAS 1.4 header, and GPS/RGB/NIR written for formats that carry them
- LasPoint has a scan_angle field and derives Default
- write_las: LAS 1.2 writer for point formats 0-3 with quantised coordinates and round-trip tests
- Real fixture test-data/las/three-points.las with integration tests
- ASPRS classification constants 7 and 10-18

- Unit tests for LAS parsing: truncated headers and point data, bad signatures, unsupported formats, point count and offset handling, record strides, scale/offset, bit fields, and a deterministic mutation test asserting no panics (20 tests).

### Fixed
- Header bounds are read in the ASPRS order (Max X, Min X, Max Y, Min Y, Max Z, Min Z); they were read as min/max triples
- Classification is masked to its five class bits (bits 5-7 are LAS 1.4 flags)
- Non-finite scale or offset is an InvalidNumber error instead of corrupt coordinates
- Record lengths below the point format minimum are rejected with InvalidRecordLength
- approximate_volume documents that it returns the bounding-box volume

- `read_las` returns `Truncated` instead of panicking on inputs shorter than four bytes.
- `read_las` bounds its up-front allocation by the data length, so a corrupt point count cannot trigger a huge allocation.
- When the record length field is zero, point formats 1-3 now use the ASPRS record sizes (28, 26, 34 bytes).
- Record offset arithmetic uses checked addition.

## [0.1.0] - 2026-09-17

### Added

- `read_las(&[u8])` — parse a LAS public header block and point records
  (point data record formats 0–3) into `(LasHeader, Vec<LasPoint>)`
- `LasHeader` — version, offset to points, point format/record length, point
  count, scale/offset factors, and min/max real-world bounds
- `LasPoint` — real-world x/y/z, intensity, return number, number of returns,
  ASPRS classification code
- `classification` module of ASPRS code constants (`GROUND`, `BUILDING`,
  vegetation bands, `WATER`, ...)
- `approximate_volume(&LasHeader)` — bounding-box volume estimate
- `LasError` — `BadSignature`, `UnsupportedFormat(u8)`, `Truncated`,
  `InvalidNumber`
