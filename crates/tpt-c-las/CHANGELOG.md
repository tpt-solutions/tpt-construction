# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Unit tests for LAS parsing: truncated headers and point data, bad signatures, unsupported formats, point count and offset handling, record strides, scale/offset, bit fields, and a deterministic mutation test asserting no panics (20 tests).

### Fixed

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
