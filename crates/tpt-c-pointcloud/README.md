# tpt-c-pointcloud

A neutral point-cloud type with readers and deterministic processing. The
`PointCloud` stores coordinates as `[x, y, z]` plus optional colour, intensity,
classification and GPS-time columns. The column-length and finiteness invariants
hold on construction, on `push`, and on deserialization.

Part of the [tpt-construction](../../README.md) workspace.

## Features

- `PointCloud` (structure-of-arrays, serde): `from_xyz`, `push`, `xyz`, `rgb`,
  `intensity`, `classification`, `gps_time`, `bounds`, `select`.
- Readers:
  - `xyz_from_str`: whitespace- or comma-separated text, `#` comments.
  - `ply_from_bytes`: ASCII and binary little-endian PLY. Reads `x y z`, optional
    `red green blue`, `intensity`, and `classification` or `class`. Other elements
    and list properties are skipped by size.
  - `from_las`: adapter over `tpt-c-las` (LAS 1.2 and 1.4, point formats 0-10).
- Processing (`ops`):
  - `voxel_downsample`: one point per voxel. Idempotent and bounded.
  - `crop`, `filter_classes`, `filter_intensity`.
  - `statistical_outlier_removal`: brute force, O(n²). Documented as such.
  - `HashGrid`: uniform hash grid with `radius_query`, checked against brute force.
  - `ransac_plane`: seeded and deterministic, with inlier indices.

## Not supported yet

- PCD and E57 readers.
- Big-endian PLY (returns `UnsupportedPly`).
- PCA normals, ground classification, DEM raster, TIN, and volume against a
  surface.
- Octree indexing (the hash grid is the only index).
- Dropping return numbers, scan angle and NIR when converting from LAS. The
  neutral cloud does not store them.

## Example

```rust
use tpt_c_pointcloud::{ops, ply_from_bytes};

let bytes = std::fs::read("scan.ply")?;
let cloud = ply_from_bytes(&bytes)?;
let thin = ops::voxel_downsample(&cloud, 0.05)?;
let plane = ops::ransac_plane(&thin, 500, 0.02, 42)?;
```

## Minimum supported Rust version

Stable Rust 1.82+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
