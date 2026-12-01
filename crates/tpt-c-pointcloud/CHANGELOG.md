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
- `pcd_from_bytes`: PCD ASCII and binary (little-endian). `binary_compressed`
  is reported as unsupported. Packed RGB is read from its bits.
- `e57_from_bytes`: uncompressed E57 subset. The first `data3D` section, with
  `Float` double or single coordinates and an optional `Float` intensity. Refuses
  `ScaledInteger` coordinates, `cartesianInvalidState`, and non-bit-packed codecs
  with a named `Unsupported` error. Tested against files built to the E57 page and
  packet layout in this crate, not yet against files from other exporters.
- `surface` module: `estimate_normals` (PCA over radius neighbours, cyclic Jacobi
  eigen-solve), `classify_ground_grid_min`, `Dem` (mean elevation per cell),
  `Plane`, `volume_against_plane` and `volume_against_dem` (cut/fill), and `Tin`
  (regular-grid triangulation of a DEM, not Delaunay).
- `PointCloudError` variants `Pcd`, `E57` and `Unsupported`.
