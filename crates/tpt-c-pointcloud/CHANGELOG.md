# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `PointCloud` structure-of-arrays type with validated columns, `Point`, and
  `PointCloudError`. Deserialization enforces the same invariants.
- Readers: `xyz_from_str`, `ply_from_bytes` (ASCII and binary little-endian),
  and `from_las` (adapter over `tpt-c-las`).
- Processing: `voxel_downsample`, `crop`, `filter_classes`, `filter_intensity`,
  `statistical_outlier_removal`, `HashGrid` radius queries, and seeded
  `ransac_plane`.
- Committed fixture `test-data/pointcloud/cube.ply`, and malformed-input tests
  that run every prefix and every single-byte corruption of it.
