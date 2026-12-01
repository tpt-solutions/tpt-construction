# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- `GltfDocument::to_json()` now returns `Result<String, GltfError>` instead of
  panicking via `expect`; non-finite (NaN/infinite) float fields are reported as
  `GltfError::NonFinite`.

### Added

- `export_meshes` and `MeshItem`: real triangle meshes, one node per element, with a shared embedded buffer. Refuses non-finite positions (`GltfError::NonFinite`) and out-of-range indices (`GltfError::IndexOutOfRange`). Tests cover bounds, buffer layout, JSON shape and both refusals.
- `GltfDocument::validate()` checks node scales/translations and accessor bounds
  are finite.
- `GltfError` error type.

### Fixed

- NaN dimensions are reported by to_json as NonFinite instead of being clamped to 0.001.
- Every glTF struct now serializes with camelCase field names (`bufferViews`, `byteOffset`, ...). The output used Rust field names, which is not valid glTF, so viewers would reject it.

## [0.1.0] - 2026-09-17

### Added

- `export(&Project) -> GltfDocument` glTF 2.0 scene builder (one node per model
  element plus a project root node)
- `GltfDocument::to_json()` — pretty-printed, standards-compliant glTF 2.0 JSON
- glTF struct model: `Asset`, `Scene`, `Node`, `Mesh`, `Primitive`, `Accessor`,
  `BufferView`, `Buffer`
- Shared unit-cube mesh (8 float positions, 36 `u16` indices) in a single base64
  data-URI buffer
- Element dimensions from `Length`/`Height`/`Width` property-set values with a
  unit-cube fallback
- Element metadata (category, storey, external id, classification) mirrored into
  node `extras`
- Hand-rolled base64 encoder (no external base64 dependency)
