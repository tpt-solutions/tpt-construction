# tpt-c-csg

Polyhedral constructive solid geometry: union, difference and intersection of
closed triangle meshes.

Part of the [tpt-construction](../../README.md) workspace.

## Features

- `union`, `difference` and `intersection` on `tpt_c_geometry::Mesh` values.
- Binary space partitioning over triangles, with coplanar faces kept on the
  side their normals face.
- No external dependencies beyond `tpt-c-geometry`, and no `unsafe`.

## Example

```rust
use tpt_c_csg::difference;
use tpt_c_geometry::Mesh;

// `wall` and `opening` are closed, outward-facing meshes.
fn cut(wall: &Mesh, opening: &Mesh) -> Mesh {
    difference(wall, opening)
}
```

## Limits

- Inputs must be closed and outward-facing. Open or inward-facing meshes give
  undefined results.
- Arithmetic is `f64`. A point within `1e-9` of a face counts as on it, so
  near-coincident faces can leave slivers. Check volumes where it matters.
- Output is a triangle soup with exactly-equal vertices merged. It is not
  simplified.

## Minimum supported Rust version

Stable Rust 1.82+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
