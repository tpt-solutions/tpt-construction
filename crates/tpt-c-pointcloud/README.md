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
  - `pcd_from_bytes`: PCD `DATA ascii` and `DATA binary`. Packed RGB is read from
    its bits. `binary_compressed` is an explicit unsupported error.
  - `e57_from_bytes`: uncompressed E57 subset (see Not supported below).
- Processing (`ops`):
  - `voxel_downsample`: one point per voxel. Idempotent and bounded.
  - `crop`, `filter_classes`, `filter_intensity`.
  - `statistical_outlier_removal`: brute force, O(n²). Documented as such.
  - `HashGrid`: uniform hash grid with `radius_query`, checked against brute force.
  - `ransac_plane`: seeded and deterministic, with inlier indices.
- Surfaces (`surface`):
  - `estimate_normals`: PCA normals over radius neighbours, oriented upwards.
  - `classify_ground_grid_min`: grid-minimum ground rule (simple; see its docs).
  - `Dem::from_points`: mean elevation per cell, with empty cells left unset.
  - `volume_against_plane` and `volume_against_dem`: cut and fill volumes.
  - `Tin::from_dem`: regular-grid triangulation of a DEM, with 2D and 3D area.

## Not supported yet

- E57: `ScaledInteger` coordinates, `cartesianInvalidState` (points flagged
  invalid are not filtered), compressed codecs, and more than one `data3D`
  section (the first is read). The E57 reader is tested only against files built
  to the spec layout in this crate, not yet against files from other exporters.
- PCD: `binary_compressed` (LZF).
- Big-endian PLY (returns `UnsupportedPly`).
- `Tin` is a regular-grid triangulation of the DEM, not a Delaunay triangulation
  of irregular points.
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

Stable Rust 1.86+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
