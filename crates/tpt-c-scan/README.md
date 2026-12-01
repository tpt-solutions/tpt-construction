# tpt-c-scan

Scan-to-BIM deviation analysis: how far an as-built point cloud sits from the
model geometry it should match. For each point it reports the distance to the
nearest element mesh, signed by the side of the surface it lies on, then summarises
the result per element against a tolerance and in a heat-map.

Part of the [tpt-construction](../../README.md) workspace.

## What it does

- `analyse(points, meshes, config)` takes plain `[x, y, z]` points and the element
  meshes from `tpt-c-geometry`. Each mesh can carry an owning `ElementId`.
- Unsigned distance is to the nearest triangle, over all meshes. Signed distance is
  positive on the side the triangle's normal points to.
- `DeviationReport` gives per-point results, overall statistics (mean, RMS, max,
  count within tolerance), per-element statistics, the count of points excluded
  by `max_distance`, and a signed heat-map over `[-range, +range]`.

The crate takes points, not a point-cloud type. It therefore has no dependency on
a file-format crate. Pass `cloud.xyz()` from `tpt-c-pointcloud`.

## Limits

- The nearest-triangle search is brute force, with a bounding-box prune per mesh.
  It is exact, but it is not a BVH. Analyse very large models one zone at a time.
- Signed distance depends on the mesh's normals. Meshes must be consistently
  oriented (outward for a closed solid) for the sign to mean "outside".
- Points are compared to surfaces, not to solids. A point inside a closed solid is
  signed by the nearest face's normal.

## Example

```rust
use tpt_c_scan::{analyse, DeviationConfig};

let report = analyse(&cloud.xyz(), &element_meshes, &DeviationConfig::default())?;
println!("{:.1}% within {} m", report.overall.within_fraction() * 100.0, 0.02);
```

## Minimum supported Rust version

Stable Rust 1.86+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
