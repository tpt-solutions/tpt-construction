# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `boxes` module: exact difference of axis-aligned boxes (`box_difference`, at most six pieces), box meshes (`box_mesh`, `boxes_mesh`), and `as_box` to test whether a mesh is an axis-aligned box. Tests cover disjoint, touching, interior, through and covering cuts.
- `clearance` module: `line_of_sight` (segment versus obstacle meshes, reporting the first blocker), `triangle_distance` and `mesh_clearance` (exact minimum surface distance, zero when meshes touch), and `meets_clearance`. Tests cover blocked and clear sight lines, face, corner and edge distances, touching and empty meshes.
- `bvh` module: `Bvh`, a median-split bounding-volume hierarchy with queries, and
  `detect_clashes_bvh`, a box-clash broad phase (about 50 ms for 100,000 boxes in
  release mode).
- `mesh_clash` module: mesh-level clash detection. `triangles_clash` (separating
  axes, including in-plane axes for coplanar triangles), `meshes_clash`, and
  `detect_mesh_clashes`, which uses the bounding-box test as a broad phase. It
  tests triangle surfaces, so a box fully enclosed by another solid is not
  reported.

## [0.1.0] - 2026-09-17

### Added

- `Point3` (`new`, `origin`, `translate`, vector subtraction) and `Vec3`
  (`new`, `zero`, `distance`, `dot`, `cross`, `length_sq`, `length`,
  `normalize`, `Add`/`Sub`/`Mul<f64>`, `From<Point3>`)
- `Triangle` with `new`, `area`, `normal`, `unit_normal`, `centroid`
- `BoundingBox` with `from_corners`, `empty`, `from_point`, `expand_point`,
  `union`, `intersects`, `contains_point`, `center`, `extents`, `volume`,
  `surface_area`
- `Mesh` with `new`, `with_owner`, `triangle_count`, `iter_triangles`,
  `area`, `triangle_area`, `volume`, `bounds`, `translate`, `surfaces`
- `Solid` with `new`, `with_owner`, `bounds`, `volume`, `surface_area`
- `SpatialIndex<T>` uniform-grid broad-phase index with `new`, `insert`,
  `query`
- `Clash<I>` and `detect_clashes` pairwise box-overlap detection with
  overlap volumes
