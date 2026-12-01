# Changelog

All notable changes to the tpt-construction workspace are documented in this
file. Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versioning follows [Semantic Versioning](https://semver.org/). Per-crate
changes are documented in each crate's own `CHANGELOG.md`.

## [Unreleased]

### Changed

- Minimum supported Rust version raised from 1.82 to 1.86. The workspace did not
  build on 1.82 or 1.85: `quick-xml` 0.42 needs rustc 1.86, and `uuid` 1.26 pulls
  in `getrandom` 0.4 (edition 2024). No dependency was downgraded or replaced. A
  CI job checks the workspace on 1.86.
- `.gitattributes` sets LF line endings for text files and marks binary formats (xlsx, las, images, wasm, zip) as binary. The index already held LF, so no file content changed.

### Added

- Takeoff packs: `tpt-c-qto-pack` loads versioned rule packs written as JSON data,
  checks and self-tests them, and stores them like plugins (install, update, pin,
  unpin, remove). `tpt pack` manages the store, `tpt qto --pack` uses a pack, and
  the bundled `tpt/generic-takeoff` pack matches the built-in rules. Cookbook recipe 25
  shows how to write one.
- Quantity takeoff: `tpt-c-qto-query` (an in-house columnar query engine with SUM,
  COUNT, GROUP BY, hash joins, lazy columns, and wall-minus-openings deduction),
  `tpt-c-qto-rules-nz` (NZ takeoff rule set 0.1.0, ten rules; the standard reference
  is not yet confirmed), and `tpt-c-qto-export` (CSV, JSON with schema validation,
  purchase-order items, and HTML reports listing source GUIDs). `tpt qto` runs the
  rules from the command line, and cookbook recipe 23 covers them.
- `tpt-c-verify`: a constraint engine over the neutral model with versioned rule
  sets and compliance reports. It ships no regulatory rule content, and cookbook
  recipe 24 shows it on example checks.
- `tpt-c-subcontractors` (prequalification, insurance compliance, sub-tier pay
  applications with pay-when-paid) and `tpt-c-procurement` (vendor status, purchase
  orders with approval limits, receipts, and three-way invoice matching).
- `tpt-c-units::summation` (Kahan and Neumaier compensated sums).
- `tpt-c-geometry`: mesh-level clash detection (`mesh_clash`) and a bounding-volume
  hierarchy (`bvh`), with a box-clash broad phase that runs 100,000 boxes in about
  50 ms in release mode.
- `tpt-c-workflow::clash_issue`, which opens an issue workflow for a clash.
- `tpt-c-ifc`: openings (`openings`) and material layers, read from the IFC
  relationships.
- `tpt-c-model` and `tpt-c-space`: validated insert methods that refuse duplicate
  ids and non-finite or negative values.
- `tpt-c-pointcloud`: neutral `PointCloud` with PLY (ASCII and binary), XYZ, PCD
  (ASCII and binary), uncompressed E57 and LAS readers; voxel, crop and attribute
  filters; RANSAC plane fitting; PCA normals; grid-minimum ground classification;
  DEM; regular-grid TIN; cut/fill against a plane or DEM.
- `tpt-c-capture`: mobile capture ingest and QA: JPEG EXIF reader, ARKit/ARCore
  frame import, depth maps to point clouds, capture QA (blur, exposure, GSD,
  overlap, coverage gaps, tracking), Umeyama georeferencing with RMS residuals,
  and COLMAP text export and `points3D.txt` import.
- `tpt-c-scan`: scan-to-BIM deviation analysis of points against element meshes,
  with signed distances, per-element tolerance statistics and a heat-map.
- `tpt-c-earthwork`: `ElevationGrid`, grid cut/fill (`surface_volumes`,
  `CutFillBalance::from_grids`), a station-by-station `MassHaulDiagram` from grid
  columns, and `CutFillBalance::haul_cost`.
- `tpt-c-events`: `CaptureQaCompleted` and `DeviationAnalysed` domain events.
- `tpt-c-wasm`: `las_summary_json`, `pointcloud_downsample` and `capture_qa_json`
  (pure-Rust helpers, with `js`-gated bindings).
- `examples/scan-cut-fill` and cookbook recipes 21 (point clouds) and 22 (phone
  capture), each compile-checked and run.
- `tpt-c-change`: new crate for change control — `ChangeOrder` with a
  guarded review state machine (`Draft → Submitted → UnderReview →
  Approved/Rejected → Implemented/Withdrawn`), `ChangeRegister` with
  approved cost/time roll-ups, and `RevisionDiff` producing quantity deltas
  (`QuantityDelta`, spec §12's 1000 CY → 1050 CY example) and cost deltas
  per revision.
- `tpt serve` subcommand (behind the `serve` feature): thin dependency-free
  HTTP/1.1 server exposing takeoff, estimate, and CPM scheduling over JSON,
  with bearer-token auth/scopes (`tpt-c-api` `AuthToken`/`Permission`) and
  `AuditLogEntry` logging.
- Per-crate `README.md` and `CHANGELOG.md` for every crate, plus
  `readme`/`categories`/`keywords` manifest metadata workspace-wide.
- `cookbook/` — minimal, heavily-commented, copy-paste recipes covering the
  model → takeoff → estimate → export flow, CPM, Monte Carlo risk, change
  orders, sync, twins, and the HTTP server.
- `docs/getting-started.md` — smallest end-to-end flow (CLI and library).
- `CONTRIBUTING.md` — dev commands, crate conventions, header requirement.
- CI: workspace-membership check (`scripts/check-workspace-members.sh`)
  failing when a `crates/*` directory is not in `[workspace] members`, and
  a `cargo doc --workspace --no-deps` rustdoc job (warnings denied).
- JSON Schema export: `tpt schema model|pack|rules` prints the schema for the model, takeoff pack and verify rule-set formats. The types sit behind an optional `schema` feature (`schemars`) in `tpt-c-model`, `tpt-c-qto-pack`, `tpt-c-verify` and their core, id, unit and classification dependencies.
- `tpt doctor`: checks `curl`, `core.autocrlf` inside a git repository, and the wasm32 target, and prints a fix for each warning.
- `tpt mcp`: a stdio Model Context Protocol server with read-only `takeoff`, `verify` and `estimate` tools. Not yet tested with a real MCP client.
- Release workflow `.github/workflows/release.yml`: a `v*` tag builds prebuilt `tpt` binaries for Linux x86_64, Windows x86_64 and macOS arm64, and publishes them with a SHA256SUMS file. Not yet run on GitHub; there is no Intel macOS build.
- `tpt-c-gltf::export_meshes` writes real triangle meshes to glTF, and `examples/gltf-viewer` cuts IFC openings and shows the result in a static three.js page. The viewer has not been opened in a browser.

### Changed

- `tpt-c-las`, `tpt-c-dxf`, `tpt-c-db`, `tpt-c-equipment`, `tpt-c-events`,
  and `tpt-c-sync` are now regular workspace members, so
  `cargo test --workspace` and all CI gates cover them.

### Fixed
- `tpt-c-ifc`: quantity names and values are read at the IFC positions, and
  relationship readers accept the IFC positions before the legacy ones. Files written
  to the standard now give quantities, property sets and containment.

- `tpt-c-dxf`: the parser never compiled (type errors in section/entity
  lookahead); parsing is rebuilt around a `(group code, value)` pair list,
  with LWPOLYLINE/TEXT/POINT handling and error-path tests.
- `tpt-c-las`: format-0 point parsing read the classification from the wrong
  byte (scan-direction/edge flags live inside the returns byte), and the
  test fixture mis-declared its header size/point offset so the round-trip
  test never ran green.
- `tpt-c-ifc`: removed a leftover `eprintln!` debug trace from `parse`.
- `tpt-c-schedule` and `tpt-c-xlsx`: removed the last production-code
  `unwrap()`s (CPM topological sort and sheet-row handling are now
  panic-free); library code is unwrap-free apart from tests.

## [0.1.0] - 2026-08-17

### Added

- Initial workspace: foundation (`tpt-c-core`, `tpt-c-ids`, `tpt-c-units`,
  `tpt-c-classification`, `tpt-c-model`), geometry & formats
  (`tpt-c-geometry`, `tpt-c-geo`, `tpt-c-ifc`, `tpt-c-bcf`, `tpt-c-gltf`,
  `tpt-c-las`, `tpt-c-dxf`), estimating (`tpt-c-quantities`, `tpt-c-cost`,
  `tpt-c-estimating`, `tpt-c-csv`, `tpt-c-xlsx`), scheduling & controls
  (`tpt-c-schedule`, `tpt-c-risk`, `tpt-c-earned-value`), civil
  (`tpt-c-earthwork`, `tpt-c-alignment`), field execution (`tpt-c-field`,
  `tpt-c-workflow`, `tpt-c-documents`, `tpt-c-contracts`, `tpt-c-payapps`,
  `tpt-c-safety`), equipment & sync (`tpt-c-equipment`, `tpt-c-events`,
  `tpt-c-sync`, `tpt-c-db`), FM & twins (`tpt-c-fm`, `tpt-c-assets`,
  `tpt-c-maintenance`, `tpt-c-twin`, `tpt-c-space`), and web platform
  (`tpt-c-wasm`, `tpt-c-api`).
- `tpt` CLI with `estimate` subcommand; runnable examples for IFC import,
  quantity takeoff, estimate export, CPM scheduling, earthwork cut/fill,
  field execution, offline sync, and a WASM browser demo.
- CI (fmt, clippy, test, cargo-deny, SPDX headers) and dual MIT OR
  Apache-2.0 licensing with `deny.toml` enforcement.

[Unreleased]: https://github.com/tpt-solutions/tpt-construction/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tpt-solutions/tpt-construction/releases/tag/v0.1.0
