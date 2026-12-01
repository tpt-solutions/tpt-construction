# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `verify_json` and the `verify_json_js` binding: run a declarative rule set (JSON) against a model (JSON) and return the compliance report.
- `las_summary_json`, `pointcloud_downsample` and `capture_qa_json` (point-cloud
  and capture helpers, with `js` bindings), and `qto_lines_json` (model-level
  takeoff rules as a validated JSON envelope).
- `parse_model_json`, `takeoff_summary` and `gltf_json`: pure-Rust helpers over
  the neutral model's JSON form.
- `takeoff_json` and `export_gltf_json` `#[wasm_bindgen]` exports (behind `js`).

### Changed

- Crate description narrowed to what is actually exposed; CPM scheduling and
  clash detection are not part of the WASM surface.

### Removed

- The `web` feature, which was a dead alias for `js`.

## [0.1.0] - 2026-09-17

### Added

- Re-exports of the engine stack: `Project`, `Element`, `PropertySet`,
  `PropertyValue`, `Quantity`, `QuantitySet` (model); `parse`, `to_model`,
  `IfcError` (IFC); `TakeoffEngine`, `TakeoffResult` (quantities);
  `Activity`, `Schedule` (scheduling); `BoundingBox`, `Mesh`, `Point3`,
  `Vec3` (geometry); `export` (glTF).
- `WasmResult<T>` serializable result envelope with `ok` and `err`
  constructors.
- `js` feature (default) with the `parse_ifc` `#[wasm_bindgen]` export that
  converts IFC text into the neutral project model as JSON; optional so native
  consumers can build with `--no-default-features`.
