# TPT Construction — Project Todo

Dual-licensed MIT OR Apache-2.0 · TPT Solutions

## Phase 0: Repository Scaffolding
- [x] Root Cargo.toml (workspace, resolver = "2", workspace.package, workspace.dependencies)
- [x] LICENSE-MIT
- [x] LICENSE-APACHE
- [x] README.md (with license section per spec §25)
- [x] deny.toml (license enforcement, spec §21)
- [x] rustfmt.toml
- [x] clippy.toml
- [x] .github/workflows/ci.yml (fmt, clippy, test, deny)
- [x] .github/workflows/license.yml
- [x] crates/, examples/, test-data/ directory scaffolding
- [x] Source file header template (SPDX-License-Identifier: MIT OR Apache-2.0)

## Phase 1: Foundation
### tpt-c-core
- [x] Scaffold Cargo.toml + lib.rs (tpt_c_core)
- [x] Define ID types (ProjectId, ContractId, ModelId, ElementId, EstimateId, ScheduleId, ActivityId, RFIId, SubmittalId, AssetId)
- [x] Common traits, error types (thiserror), project context, audit metadata
- [x] Unit tests
- [x] Rustdoc + SPDX header
- [x] Uncommitted: adds ClaimId, ContractItemId, DocumentId, IssueId, NoticeId, PaymentApplicationId, PunchListId, SafetyIncidentId, TransmittalId for Phase 6 crates — commit these ID additions
### tpt-c-ids
- [x] Scaffold crate
- [x] Deterministic ID generation, UUIDv7 support
- [x] External ID mapping (IFC GUID, Revit element IDs, cost codes, asset tags)
- [x] Unit tests
- [x] Rustdoc + SPDX header
### tpt-c-units
- [x] Scaffold crate
- [x] Unit types (LF, SF, SY, CY, each, hour, day, week, kg, ton, m3, m2)
- [x] Conversions, rounding, precision, waste factors
- [x] Bank/loose/compacted measure, formwork area, rebar weight, paint coverage
- [x] Unit tests
- [x] Rustdoc + SPDX header
### tpt-c-classification
- [x] Scaffold crate
- [x] MasterFormat, UniFormat, OmniClass, Uniclass support
- [x] Custom project classification mapping
- [x] Unit tests
- [x] Rustdoc + SPDX header
### tpt-c-model
- [x] Scaffold crate
- [x] Core types (Project, Site, Building, Storey, Zone, System, Element, Assembly, MaterialLayer, PropertySet, QuantitySet)
- [x] Unit tests
- [x] Rustdoc + SPDX header
- [x] Phase 1 integration check: crates compile together in workspace, `cargo test --workspace` green

## Phase 2: Geometry and Formats
### tpt-c-geometry
- [x] Scaffold crate (depends on tpt-math, tpt-engineering)
- [x] Points, vectors, meshes, solids, bounding boxes, spatial indexes
- [x] Area/volume calculation, surface extraction, clash detection primitives
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-geo
- [x] Scaffold crate
- [x] CRS, local site coordinates, lat/long, elevation, grids, datums, transformations
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-ifc
- [x] Scaffold crate
- [x] IFC parser (IfcProject, IfcSite, IfcBuilding, IfcBuildingStorey, IfcWall, IfcSlab, IfcColumn, IfcBeam, IfcDoor, IfcWindow, IfcSpace, IfcPropertySet, IfcQuantitySet)
- [x] Map IFC entities to tpt-c-model
- [x] Unit tests (golden test-data/ifc fixtures) + rustdoc + SPDX header
### tpt-c-bcf
- [x] Scaffold crate
- [x] Issue tracking, viewpoints, comments, statuses, assignments
- [x] Unit tests (test-data/bcf fixtures) + rustdoc + SPDX header
### tpt-c-gltf
- [x] Scaffold crate
- [x] Export construction models to glTF/web-ready meshes with metadata mapping
- [x] Unit tests + rustdoc + SPDX header
- [x] Phase 2 integration check: example `examples/ifc-import` parses a sample IFC into tpt-c-model

## Phase 3: Estimating MVP
### tpt-c-quantities
- [x] Scaffold crate
- [x] Takeoff engine: count, length, area, volume, weight, net vs gross, waste factors, manual overrides
- [x] Rule set (concrete volume, formwork area, rebar weight, paint area, flooring area deductions)
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-cost
- [x] Scaffold crate
- [x] Types: CostItem, CostAssembly, ResourceRate, LineItem, CostCode, Budget, Estimate
- [x] Labor/material/equipment/subcontractor rates, overhead, profit, tax, escalation
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-estimating
- [x] Scaffold crate
- [x] Estimate builder, bid prep, pricing workflows, revisions, estimate comparison, cost planning
- [x] Workflow: model/drawing → quantities → cost items → line items → estimate → budget
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-csv
- [x] Scaffold crate
- [x] Import/export tabular data (estimates, cost DBs, schedules, equipment logs, daily reports)
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-xlsx
- [x] Scaffold crate
- [x] Excel import/export (estimator workflows, owner reports, bid summaries, budget exports)
- [x] Unit tests + rustdoc + SPDX header
### Dependency hygiene: eliminate ryu / zopfli (Apache-2.0-only transitives, spec §4)
- [x] tpt-c-csv: replace the `csv` crate with a hand-rolled RFC4180-ish encoder/decoder scoped to `CostRateRow` (drops `csv` + `ryu`); keep `read_cost_database`/`write_cost_database` signatures unchanged; add quoting-edge-case tests
- [x] tpt-c-xlsx: replace `rust_xlsxwriter` with a hand-rolled OOXML writer over `zip`/`flate2` (`zip = "4.6"`, `default-features = false, features = ["deflate-flate2"]`; `flate2` with `rust_backend`) — drops `rust_xlsxwriter` and `zip`'s bundled `zopfli`; keep `write_table`/`write_estimate` signatures unchanged; add zip-structural + XML well-formedness tests (quick-xml as dev-dependency)
- [x] Verify `cargo tree -i ryu`, `cargo tree -i zopfli`, `cargo tree -i csv`, and `cargo tree -i rust_xlsxwriter` all resolve to nothing; `cargo deny check licenses` still green; `tpt-c-wasm` builds for `wasm32-unknown-unknown`
### First Vertical Slice (spec §24)
- [x] Build `examples/quantity-takeoff` and `examples/estimate-export`
- [x] Implement CLI: `examples/tpt` ships an `estimate` subcommand (`tpt estimate model.json --cost-db rates.csv --output estimate.xlsx`); it consumes the neutral `tpt-c-model` JSON rather than a raw `.ifc` directly — IFC→JSON conversion goes through `tpt-c-ifc` (`examples/ifc-import` shows that path; an earlier note here claimed a Phase 2 parser bug, but no such bug existed)
- [x] End-to-end test: IFC → elements → properties/quantities → classification → cost items → exported estimate (`crates/tpt-c-estimating/tests/e2e.rs`, 4 tests passing)
- [x] Golden test-data validation (test-data/golden)

## Phase 4: Scheduling
### tpt-c-schedule
- [x] Scaffold crate
- [x] Activities, relationships (FS/SS/FF/SF), constraints, calendars, durations, lag/lead
- [x] CPM engine, float, baselines, actuals
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-risk
- [x] Scaffold crate (self-contained prob module stands in for tpt-math-prob-dist; does not depend on the absent tpt-c-estimating)
- [x] Schedule/cost risk, Monte Carlo simulation, weather risk, productivity uncertainty
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-earned-value
- [x] Scaffold crate
- [x] EVM: SPI, CPI, TCPI, BCWS, BCWP, ACWP
- [x] Unit tests + rustdoc + SPDX header
- [x] Phase 4 integration check: `examples/cpm-schedule` runs a sample CPM schedule end-to-end

## Phase 5: Civil and Earthwork
### tpt-c-earthwork
- [x] Scaffold crate (depends on tpt-c-geo, tpt-c-geometry, tpt-c-units)
- [x] Cut/fill calculation, mass haul diagrams, volume balancing, shrink/swell factors
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-alignment
- [x] Scaffold crate
- [x] Horizontal/vertical alignments, curves, superelevation, stationing, corridor modeling
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-las
- [x] Scaffold crate
- [x] LAS/LAZ point cloud parsing, filtering, downsampling, classification, point cloud volumes
- [x] Unit tests (test-data/las fixtures) + rustdoc + SPDX header
### tpt-c-dxf (not in original spec — added during implementation)
- [x] Scaffold crate
- [x] DXF import/export, unit tests + rustdoc + SPDX header
- [x] Phase 5 integration check: `examples/earthwork-cut-fill` runs end-to-end — registered in workspace.members; currently a stub depending only on `tpt-c-core`

## Phase 6: Field Execution
### tpt-c-field
- [x] Scaffold crate
- [x] Daily logs, field reports, work records, manpower tracking, weather records, site observations
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-workflow
- [x] Scaffold crate
- [x] Approval workflows/state machines for RFI, Submittal, Punch List, Issue, Change Order, Notice, Transmittal
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-documents
- [x] Scaffold crate
- [x] Documents, drawings, specifications, revisions, transmittals, document control
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-contracts
- [x] Scaffold crate
- [x] Contracts, contract items, responsibilities, notices, claims, compliance events
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-payapps
- [x] Scaffold crate
- [x] Progress claims, payment applications, schedule of values, retention, approvals, certified amounts
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-safety
- [x] Scaffold crate
- [x] Incidents, near misses, safety observations, toolbox talks, inspections, compliance checklists
- [x] Unit tests + rustdoc + SPDX header
- [x] Phase 6 integration check: field workflow end-to-end (daily log → RFI → document → pay app) test (`examples/field-execution-e2e`, passing)

## Phase 7: Equipment and Sync
### tpt-c-equipment
- [x] Scaffold crate
- [x] Equipment registry, utilization tracking, fuel tracking, idle time, maintenance triggers, telematics events (J1939 CAN bus, OEM telematics, GPS, fuel/maintenance logs)
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-sync
- [x] Scaffold crate
- [x] Offline-first sync, local storage, conflict resolution, CRDTs, connectivity resilience
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-events
- [x] Scaffold crate
- [x] Domain events, audit trail, event sourcing, projections, replay (ModelImported, QuantityAdjusted, CostItemApplied, EstimateApproved, ScheduleUpdated, RFICreated, RFIAnswered, SubmittalApproved, PaymentApplicationSubmitted)
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-db
- [x] Scaffold crate
- [x] Persistence patterns: PostgreSQL, SQLite, migrations, repositories
- [x] Unit tests + rustdoc + SPDX header
- [x] Phase 7 integration check: `examples/field-offline-sync` demonstrates offline write + resync — registered in workspace.members and builds successfully

## Phase 8: Facility Management and Digital Twins
### tpt-c-fm
- [x] Scaffold crate
- [x] COBie support, handover data, asset registers, spaces and systems
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-assets
- [x] Scaffold crate
- [x] Asset lifecycle, warranties, serial numbers, replacements, maintenance schedules
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-maintenance
- [x] Scaffold crate
- [x] Preventive/corrective maintenance, work orders, service history
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-twin
- [x] Scaffold crate (depends on tpt-c-model, tpt-c-equipment, tpt-c-assets, tpt-c-fm)
- [x] Digital twin state, sensor mapping, live telemetry, spatial asset context
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-space
- [x] Scaffold crate
- [x] Spaces, occupancy, leases, areas, space planning, space utilization
- [x] Unit tests + rustdoc + SPDX header
- [x] Phase 8 integration check: FM/twin crates compile and interoperate in a sample scenario

## Phase 9: Web Platform Enablement
### tpt-c-wasm
- [x] Scaffold crate
- [x] WASM bindings for IFC parsing, quantity takeoff, CPM scheduling, clash detection prep, model simplification, glTF export
- [x] Browser build target verified (wasm32-unknown-unknown)
- [x] Unit tests + rustdoc + SPDX header
### tpt-c-api
- [x] Scaffold crate
- [x] REST/GraphQL API models, auth patterns, authorization, project access control, webhooks, audit logging
- [x] Unit tests + rustdoc + SPDX header
- [x] Phase 9 integration check: browser demo consuming tpt-c-wasm (`examples/wasm-browser-demo`, passing)

## Ongoing / Cross-Cutting
- [x] Maintain cargo-deny license checks passing on every phase (spec §21)
- [x] Keep CI green (fmt, clippy, test, deny) after each crate lands
- [x] Update Industry Coverage Map (spec §19) as crates land — README map now lists every domain as covered (tpt-c-change real, las/dxf/db no longer caveated, tpt-c-api added to web tooling)
- [x] Isolate any unavoidable Apache-only dependency behind an optional feature, documented per spec §4 — audit of the full 95-package graph (cargo deny licenses + `cargo metadata`): no Apache-only crates remain (`zmij`, via serde_json, is license-clean), so no feature isolation is needed; wasm-bindgen/web-sys were already optional behind `tpt-c-wasm`'s `js`/`web` features

## Phase 10: Platform Review Follow-ups (2026-09-16)
### Workspace / build integrity
- [x] Register `tpt-c-las`, `tpt-c-dxf`, `tpt-c-equipment`, `tpt-c-sync`, `tpt-c-events`, `tpt-c-db` in `[workspace] members` (Cargo.toml) so `cargo test --workspace` actually covers them, or document per-crate why each stays excluded — registered; this surfaced real breakage: tpt-c-dxf never compiled (rewritten around a tokenized pair list), tpt-c-las had a classification-offset parser bug and a broken round-trip fixture (both fixed)
- [x] Scaffold `crates/tpt-c-change` for real (it's referenced in `Cargo.toml` workspace.dependencies and the README's crate tables but doesn't exist on disk), or remove the dangling reference — scaffolded for real: `ChangeOrder` state machine, `ChangeRegister`, `RevisionDiff`/`QuantityDelta`/`CostDelta`, 13 tests (spec §12)
- [x] Reconcile the Phase 3 "IFC→JSON conversion blocked by the Phase 2 parser bug" note (line 107) with the fact that Phase 2 is fully checked off with no documented bug — clarified: the claim was stale; the IFC parser works and `examples/ifc-import` demonstrates it; note removed along with the stale status text
- [x] Implement `examples/earthwork-cut-fill` for real (currently a 7-line stub that only depends on `tpt-c-core`, despite `tpt-c-earthwork`/`tpt-c-alignment` being implemented) — implemented: corridor alignment + profile vs synthetic ground, mass haul with swell/shrink, cut/fill balance report
- [x] Add a CI check that fails if a `crates/*` directory exists but isn't listed in `[workspace] members`, to prevent this drift recurring — `scripts/check-workspace-members.sh`, wired into CI (also catches listed-but-missing members)
### Robustness
- [x] Audit and reduce `.unwrap()`/`.expect()`/`panic!` usage in `tpt-c-schedule` (30), `tpt-c-xlsx` (18 + 1 panic!), `tpt-c-workflow` (18), `tpt-c-csv` (17), `tpt-c-equipment` (14) — convert to the `thiserror`-based Result pattern already standard in the rest of the workspace — audit result: all but 3 of the counted instances were inside `#[cfg(test)]` test code (idiomatic, kept); the 3 production instances fixed: CPM topological sort now uses the entry API, xlsx sheet-row handling is panic-free. Library code in all five crates is now unwrap-free
- [x] Decide whether `tpt-c-alignment`'s own `Point2D`/`distance_to` should be consolidated with `tpt-c-geometry` primitives or documented as an intentionally distinct 2D/station type — decided: intentionally distinct; `tpt-c-geometry` models 3D space for meshes/clash, alignment is plan-view with `Length`-typed distances; documented in the crate's rustdoc and README
### Adoption / usability
- [x] Write a getting-started guide (smallest possible end-to-end flow: build a model → takeoff → estimate → export) — `docs/getting-started.md`
- [x] Add a `templates/`/`cookbook/` folder of minimal, heavily-commented copy-paste recipes, distinct from the existing integration-test-style `examples/` — `cookbook/` with 11 recipes; every recipe is compile-verified in a scratch crate and its output checked against a real run
- [x] Add a thin HTTP server binary/example (e.g. `tpt serve`, behind a feature flag) exposing takeoff/estimate/schedule via `tpt-c-api` models over HTTP — `tpt serve` behind the `serve` feature: hand-rolled HTTP/1.1 over `std::net` (zero new deps), bearer-token auth/scopes via `AuthToken`/`Permission`, `AuditLogEntry` logging, 5 HTTP integration tests
- [x] Add CONTRIBUTING.md (dev commands, phase/crate conventions, source-header requirement) and CHANGELOG.md — both added at the root; every crate and example also carries its own CHANGELOG.md
- [x] Add `cargo doc --workspace` as a CI check — rustdoc job with `RUSTDOCFLAGS="-D warnings"`

## Phase 11: Platform Review Follow-ups (2026-09-27)
### Bugs / correctness
- [x] Fix `tpt-c-gltf::to_json()` (`crates/tpt-c-gltf/src/lib.rs:332`) to return a `Result` instead of `.expect()`-panicking on non-finite (NaN/Infinity) vertex/accessor floats — now `Result<String, GltfError>`; `validate()` checks scales, translations and accessor bounds; a test covers an infinite dimension
- [x] Migrate `tpt-c-cost::Money` (`crates/tpt-c-cost/src/money.rs:16-21`) off raw `f64` to a fixed-point/integer-cents (or decimal crate) representation before the API stabilizes further — stores exact `i64` micro-units (1e-6 of the major unit, so sub-cent rates stay exact); `new(f64)` and `scaled` round to the nearest micro-unit; `amount()` is now a lossy display view; overflowing sums return `CostError::AmountOverflow`. The serialized form changed from `amount` to `micros`
- [x] Remove the unused `tpt-c-csv` dependency from `crates/tpt-c-estimating/Cargo.toml` (manifest-level violation of "domain engines never depend on file formats"; no code actually uses it) — moved to `[dev-dependencies]`, because `tests/e2e.rs` reads the golden rates through it; the library no longer depends on any file-format crate
- [x] Make `crates/tpt-c-estimating/tests/e2e.rs`'s `golden_rates()` read `test-data/golden/rates.csv` directly instead of hardcoding matching values, so the fixture and test can't silently drift apart — the model is also loaded from `sample-model.json`, and `golden_model_json_matches_test_model` compares it with the in-code model. The old test rewrote the committed fixture on every run; it no longer does
- [x] Add a test that actually exercises/validates `test-data/golden/estimate.xlsx` (currently an unread static sample output) — `golden_estimate_xlsx_matches_pipeline` reruns the CLI pipeline and compares the worksheet cell by cell (numbers to a relative 1e-9). It found a real bug: `tpt-c-xlsx` wrote the first column as `r="1"` and shifted every column one place left, because `column_label` is 1-based and the caller passed 0-based indices. Fixed, with regression tests
- [x] Add `clippy.toml` `disallowed-methods`/`disallowed-types` entries to mechanically enforce "no unwrap/expect in lib code" and "no f64 for money" going forward — done with the lint route instead: `workspace.lints.clippy` sets `unwrap_used` and `expect_used` to `warn` (CI's `-D warnings` makes them fail), and `clippy.toml` allows both in tests. Clippy with `-D warnings` passes workspace-wide. Operator impls that must panic carry a documented local `allow`; examples and integration-test files opt out. "No f64 for money" cannot be a clippy rule (the `f64` primitive cannot be disallowed), so it is enforced in review and documented in CONTRIBUTING.md
- [x] Document (in AGENTS.md/CONTRIBUTING.md) that SPDX header enforcement runs in a separate `.github/workflows/license.yml`, not inside `ci.yml` — documented in CONTRIBUTING.md ("Source file headers")
- [x] Raise test coverage in the thinnest crates (≤2 `#[test]` fns): `tpt-c-assets`, `tpt-c-maintenance`, `tpt-c-model`, `tpt-c-space`, `tpt-c-twin`, `tpt-c-fm`, `tpt-c-geo`, `tpt-c-gltf`, `tpt-c-las`, `tpt-c-wasm` — prioritize the format-parser crates (`tpt-c-ifc`, `tpt-c-bcf`, `tpt-c-dxf`) given malformed-external-input risk
  - Done: assets 11, maintenance 10, model 16, space 13, twin 12, fm 15, geo 18, las 22 tests (gltf and wasm already had 3 and 5). `tests/malformed_input.rs` in `tpt-c-ifc`, `tpt-c-bcf` and `tpt-c-dxf` runs every truncation, single-character deletion and stray-character substitution of a valid input and asserts no panic. That fuzzing found a real hang in `tpt-c-bcf`: end of input inside element content looped forever (`parse_text` consumed nothing). Fixed, with a regression test. The thin-crate work also fixed `tpt-c-las::read_las` panicking on inputs shorter than 4 bytes, an unbounded `Vec::with_capacity` from a corrupt point count, and wrong point-record base lengths for formats 1-3

### Architecture
- [x] Decide `tpt-c-events`'s status: either wire it into at least one domain crate (e.g. `tpt-c-change` or `tpt-c-workflow`) as a proof of the "event-first auditability" pattern, or update AGENTS.md/README to stop describing it as a current property — decided: it stays a standalone library. Its README no longer claims that every mutation is recorded, and it has a Status section. Wiring it into a domain crate is a separate per-crate decision
- [x] Decide and document whether `tpt-c-api`/`tpt-c-db` are meant to grow real HTTP/DB backends or stay intentionally as pluggable trait scaffolding — decided: they stay scaffolding (types and traits, with in-memory or JSON-file backends only). Their READMEs say so. Production HTTP or database code belongs in a deployment-specific crate
- [x] Expand `tpt-c-wasm`'s `#[wasm_bindgen]` surface to match its stated scope (currently only `parse_ifc` is JS-callable; takeoff/CPM/geometry/glTF export are Rust-only re-exports) — or narrow the Cargo.toml description to match reality — partly both: `takeoff_json` and `export_gltf_json` are now JS-callable, with logic in testable pure-Rust helpers. CPM and geometry stay Rust-only, and the description says so
- [x] Remove or wire up the unused `web` feature flag in `tpt-c-wasm/Cargo.toml` (currently a dead alias for `js`) — removed; the root README and crate docs are updated
- [x] Consider new crates for missing domain areas: `tpt-c-subcontractors` (prequalification, insurance tracking, sub-tier pay apps) and `tpt-c-procurement` (purchase orders, vendor/supplier management) — no existing crate needs reshaping to add these — done: `tpt-c-subcontractors` (prequalification, insurance compliance, sub-tier pay apps with pay-when-paid) and `tpt-c-procurement` (vendors, purchase orders with approval limits, receipts, three-way invoice match). Both use the core `SubcontractorId` / `VendorId` / `PurchaseOrderId`
- [x] Upgrade `tpt-c-geometry::detect_clashes` from AABB bounding-box overlap to real mesh/solid-level intersection, with a clash-issue lifecycle tied into `tpt-c-workflow` — done: `tpt-c-geometry::mesh_clash` (triangle-pair separating-axis test with in-plane axes for coplanar triangles; `detect_mesh_clashes` keeps the AABB test as the broad phase). `tpt-c-workflow::clash_issue` opens an `IssueWorkflow` for a clash. Limit: it tests triangle surfaces, so a box fully enclosed by another solid is not reported; solid-volume intersection is not done

### Adoption / usability
- [x] Add a crate-scaffolding tool (`cargo-generate` template or `scripts/new-crate.sh`) that generates a new `tpt-c-*` crate with SPDX header, Cargo.toml boilerplate, README/CHANGELOG shape, and workspace-members wiring in one step — `scripts/new-crate.sh <name> "<description>"`. Tested in a scratch copy; `check-workspace-members.sh` passes afterwards. The author still fills in `categories` and `keywords`
- [x] Fill cookbook gaps with recipes for: BIM/format crates (IFC/BCF/DXF/LAS/glTF), civil crates (earthwork/alignment), classification (MasterFormat/UniFormat/OmniClass/Uniclass), and facility-management crates (assets/maintenance/space/fm/twin) — recipes 12-20 cover BIM/format (12-15), civil (16-17), classification (18) and FM (19-20); each was verified by running it in a scratch crate
- [x] Add an `examples/starter/` scaffold — a minimal runnable project (model + takeoff + estimate + one format import) meant to be cloned/renamed as a base for a real integration, distinct from the single-purpose demo examples — `examples/starter` (in-code model, inline rates, optional IFC import, xlsx export); its README lists what to replace
- [x] Improve the `tpt` CLI's own `--help` output so a user with only the compiled binary (no repo clone) gets meaningful guidance, not just the current 2-line usage string — `tpt --help`, `tpt help <command>` and `tpt <command> --help` document the commands, input formats, flags and endpoints. `tpt serve` without the feature now says how to enable it

## Phase 12: tpt-bim / tpt-bim-qto Integration (2026-12-01)
Both external repos (`tpt-solutions/tpt-bim`, local `tpt-bim-qto`) are design-only (spec.txt + todo.md, no code), so their requirements are folded in here. Constraints: no new git deps on tpt-strata/archon/math/erp-rust, pure Rust, WASM-compatible, MIT OR Apache-2.0, SPDX headers, README/CHANGELOG per crate, register new crates in `[workspace] members`.

### Phase 12.1: Foundations
- [x] Add Kahan/fixed-point summation helpers for quantity aggregation (the `Money` fixed-point migration from Phase 11 is done; the `tpt-c-earned-value::Amount` f64 exception is still open) — done: `tpt-c-units::summation` has `KahanSum` and `NeumaierSum` (tests: 10^6 additions of 0.1, and a case where a naive sum returns 0). Fixed-point is `tpt_c_cost::Money`, which is already integer micro-units. The earned-value `Amount` migration is done (Phase 11)
- [ ] Harden `tpt-c-ifc`: IFC2x3 and IFC4 entity coverage, `IfcRel*` relationship resolution (material, containment, openings, property definitions), malformed-input tests — PARTIAL: materials, openings and containment/definition relations are read, and each relation type is now indexed once per conversion. Added: standard-case classes and more building element categories (IFC2x3 and IFC4). Malformed-relationship tests are in `tests/relationships.rs` (dangling host and layer-set references, every prefix of the fixture). Not done: openings as model elements, and wider entity coverage
- [x] Add parse performance benchmark for `tpt-c-ifc` (target: large IFC4 file parse speed tracked in README) — done: ignored benchmark `parse_benchmark_20k_walls` (run in release). The first run took over two minutes, because conversion rescanned every relationship for each element. The relationship index fixed it: a 20,000-wall file (about 5 MB) now parses and converts in about 135 ms; the figure is in the crate README
- [x] Add graph/adjacency layer (Contains / RelatesTo / DefinesBy) with string interning to `tpt-c-model` or new `tpt-c-graph` — done in `tpt-c-model::graph`: `ModelGraph` (containment, material, property/quantity-set edges), `Interner`, and containers/material/definition queries. Edges are deduplicated; the 100,000-element build takes about 135 ms in release (ignored benchmark)
- [ ] Add fixtures: small NZ-style model with known quantities, IFC2x3 + IFC4 samples, 100,000-element mock-model generator — PARTIAL (a second IFC2x3 sample, `test-data/ifc/walls-openings-ifc2x3.ifc`, is now committed and tested in `tests/ifc2x3_sample.rs`): `test-data/ifc/openings-materials.ifc` (IFC4, with openings, materials and known quantities) drives an end-to-end test; the rules crate has a hand-checked NZ-style model; `tpt-c-model::mock::mock_project(n, storeys)` generates a deterministic model of any size (100,000 elements is used in a release benchmark). Not done: IFC files written by real authoring tools (none are committed yet; every fixture is hand-written)

### Phase 12.2: QTO query engine (from tpt-bim-qto)
- [x] New crate `tpt-c-qto-query`: in-house columnar tables with SUM/COUNT/GROUP BY and hash joins (replaces tpt-strata), lazy column materialisation — done: `tpt-c-qto-query` has typed columns, SUM, COUNT, GROUP BY (sum and count per key, in key order), equality filters, and inner hash joins. Lazy columns build once, on first read
- [ ] Project `tpt-c-model` (IfcWall, IfcMaterial, IfcOpeningElement, etc.) into query tables; pre-flatten relationship paths into join tables — PARTIAL:  `qto-query::project_tables` gives `elements`, `quantities` (long format) and a pre-flattened `containment` join table (site, building, storey, element). Materials and openings are not in the model yet (IfcRel resolution is open under 12.1), so no material or opening join table is built
- [x] Reusable wall-minus-openings deduction (openings > 1.0 m²); aggregate openings per wall BEFORE joining to avoid the double-count in the spec's sample SQL; material-validity precondition — PARTIAL (query layer done):  `qto-query::net_wall_area` aggregates openings above 1.0 m² per host wall before the left join, and refuses a wall with no material. The openings table has to come from the caller until IfcOpeningElement is modelled
- [x] Carry source IFC GUIDs on every aggregated total (traceability) in `tpt-c-quantities` results, with a traceability test — done: each `TakeoffItem` carries its external id (`source_id()`), and `TakeoffResult::traced_totals` gives per-category net and gross totals with the contributing source ids. Tested. The query layer's `group_sum_traced` (earlier) is unchanged
- [x] Floating-point drift test and benchmark (target: 100k-element model aggregate query < 50 ms) — done: a 100,000-row drift test (compensated sum within 1e-6), and an ignored release-mode benchmark: 100,000-row GROUP BY in about 1.4 ms, against the 50 ms target

### Phase 12.3: Rules and export
- [ ] New crate `tpt-c-qto-rules-nz`: versioned parameterised rule templates with standard reference (confirm NZS 4102 edition); NRM2 / UniFormat / MasterFormat mapping via `tpt-c-classification` — PARTIAL: crate done with rule set 0.1.0 and a standard note on every line. BLOCKED on the standard: the NZS 4102 edition is not confirmed, so no rule cites a standard. NRM2 work sections are now listed in `tpt-c-classification::nrm2` (41 sections, from a third-party wiki; the RICS print returned 403, so they are unverified against it). No element-to-NRM2 mapping is written: it is an estimator judgement, not a lookup
- [x] First 10 rules: earthworks cut, earthworks fill, concrete m³ by grade (x2), formwork m² by surface type (x2), finishes (x2), net wall volume and net concrete volume with openings deducted — each with an expected-quantity test
- [ ] New crate `tpt-c-qto-export`: CSV/JSON purchase-order line items (generic schema first; confirm tpt-erp-rust ingestion schema), HTML takeoff report listing contributing GUIDs; PDF later — PARTIAL: CSV, JSON envelope with schema validation, purchase-order items (generic schema), and HTML with source GUIDs are done. RESOLVED: checked tpt-solutions/tpt-erp-rust. It has no purchase-order or procurement schema (MES, WMS, TMS and POS examples, plus telemetry ingestion only), so there is nothing to match. The generic PO schema stands, and it needs an ERP schema from its owner before it is used as an ingestion contract. PDF is deferred, as the todo says
- [x] End-to-end milestone test: load IFC -> run NZ rule -> export JSON -> validate against schema — done for the IFC path: `tpt-c-qto-rules-nz/tests/ifc_end_to_end.rs` runs IFC → model → openings → rules → JSON → schema check on the committed fixture. It is a test fixture, not a real project survey
- [x] Add `tpt qto` CLI subcommand and a cookbook recipe — done: `tpt qto <MODEL.json> [--openings FILE] [--format json|csv|po-csv|html]`; cookbook recipe 23

### Phase 12.4: Geometry and spatial (from tpt-bim)
- [ ] Extract IFC representations into meshes (extruded solids, B-Rep, mapped items) and tessellate — PARTIAL: `tpt-c-ifc::geometry::element_meshes` meshes extruded area solids (rectangle and closed polyline profiles, ear-clipped), faceted B-reps (closed shells of single-loop planar faces, each triangulated in its plane), and mapped items (IfcRepresentationMap with a Cartesian transformation operator; scaled targets refused), all through IfcLocalPlacement chains. Circle profiles (128-gon tessellation) and uniform-scale mapped items are also done. Revolved area solids (full or partial turn, capped) are also done. Faces with holes are also done (hole bridging before ear clipping). Swept solids are done for a polyline directrix: `IfcSweptDiskSolid` (solid disks only) and `IfcSurfaceCurveSweptAreaSolid` (the directrix must start along the profile's Position Z axis). Opening subtraction is done for axis-aligned boxes only: `tpt-c-ifc::subtract_openings` cuts box openings out of box hosts exactly (`tpt-c-geometry::boxes`), and reports any other opening or host in `skipped`. Swept solids are done for straight paths: `IfcSweptDiskSolid` (solid disks) and `IfcSurfaceCurveSweptAreaSolid`. Bent sweeps are done for `IfcSweptDiskSolid`: each leg is cut at its joints by the mitre plane, and the legs are joined with CSG union (`tpt-c-csg`). `IfcSurfaceCurveSweptAreaSolid` also handles bends, by the convention in `sweep_polyline`: a rotation-minimising frame carries the profile, each joint is mitred, and the legs are joined with CSG union. Exact for profiles symmetric about the bend plane; other profiles follow the same convention. CSG for non-box shapes is done: `tpt-c-csg` (new crate) implements union, difference and intersection of closed triangle meshes by binary space partitioning, and `subtract_openings` uses it when a host or opening is not a box. Limits: inputs must be closed and outward-facing, and results are floating-point. A product with any unsupported item gets no mesh
- [x] Opening/boolean subtraction for walls and slabs (CSG evaluation for parametric objects) — done: axis-aligned boxes are cut exactly (`tpt-c-geometry::boxes`), and any other host or opening goes through `tpt-c-csg::difference` in `tpt-c-ifc::subtract_openings`, which is covered by `tests/ifc2x3_sample.rs`. Limits: inputs must be closed, outward-facing triangle meshes, and results are floating-point (no B-rep kernel)
- [x] BVH/octree spatial index in `tpt-c-geometry` (query + build; multi-threaded optional) — done: `tpt-c-geometry::bvh::Bvh` (median-split BVH; build O(n log n); query visits only overlapping nodes; checked against a linear scan). No multi-threaded build (optional, not done)
- [x] Mesh-level clash detection plus line-of-sight and clearance analysis (supersedes the Phase 11 clash item); clash -> `tpt-c-workflow` issue lifecycle -> `tpt-c-bcf` topics — done: `tpt-c-geometry::clearance` (`line_of_sight`, `mesh_clearance`, `meets_clearance`), `tpt-c-geometry::mesh_clash` and `tpt-c-workflow::clash_issue`, and `tpt-c-bcf::BcfMarkup::clash`. The workflow issue and BCF topic share a key (`clash:<a>:<b>`, with a UUID v5 guid), but nothing is wired automatically
- [ ] Defer: GPU (wgpu) clash detection pending dependency/licence review
- [x] Milestone: clash detection on 100,000 elements in < 5 s — done for the bounding-box broad phase: `detect_clashes_bvh` over 100,000 boxes takes about 50 ms in release (ignored benchmark in `tpt-c-geometry::bvh`). Debug builds are much slower

### Phase 12.5: Compliance verification (from tpt-bim)
- [x] New crate `tpt-c-verify`: predicate/constraint rule engine over `tpt-c-model` (not a full theorem prover), versioned rule metadata — done: predicate and constraint engine with versioned rule sets and compliance reports. Ships no regulatory rule content
- [ ] NZBC Clause E2 (External Moisture) and F6 (Safety from Falling) rule sets — BLOCKED: the rule sets need the clause text read and checked by a qualified person. They are not written here, so no compliance claim is made
- [x] Compliance report with audit trail via `tpt-c-events`/`tpt-c-core` audit metadata — done: `ComplianceReport` carries the rule-set id and version, and `compliance_event` writes a `ComplianceChecked` domain event
- [x] Add `tpt verify` CLI subcommand and a cookbook recipe — CLI done: `tpt verify <MODEL.json> <RULES.json>` runs a JSON rule set (declarative format, `tpt-c-verify::declarative`) and exits 1 on failure. Cookbook recipe 24 is still on example checks. Regulatory rule sets (E2/F6) stay blocked, as noted above

### Phase 12.6: Surface and housekeeping
- [x] Expose QTO, verify and glTF via `tpt-c-wasm` `#[wasm_bindgen]` bindings (ties to Phase 11 wasm item) — done: `qto_lines_json_js`, `export_gltf_json`, and `verify_json_js`. Verify works because rule sets are now data (`declarative`), not closures. Both wasm builds (js and pure Rust) pass
- [x] glTF viewer example (browser) consuming `tpt-c-gltf` output — done in `examples/gltf-viewer`: `export_meshes` writes real geometry (openings cut), and `web/index.html` loads it with three.js r160. NOT verified in a browser: the build environment has none. Open it and check the walls render before relying on it. Also fixed: glTF field names were snake_case, which is not valid glTF
- [ ] Update README, AGENTS.md (crate count), and architecture docs; decide naming (`tpt-qto` vs `tpt-bim-qto`) and align licence wording in both source specs (spec says MIT-only; decided MIT OR Apache-2.0) — PARTIAL: crate counts and tables are updated in README and AGENTS.md. Naming decided: keep the `tpt-c-qto-*` names, following the workspace prefix rule. Licence wording in the two external specs is not changed, because those specs are not in this repo
- [ ] Archive/redirect the `tpt-bim` and `tpt-bim-qto` repos once content is migrated — BLOCKED on you: the `tpt-bim` and `tpt-bim-qto` repositories are outside this workspace, so this needs an action in those repos

### Follow-ups found while working Phase 11
- [x] `cargo deny check advisories` fails on `zip` 4.6.1 (resolved by removing the zip crate) (RUSTSEC-2026-0367 and RUSTSEC-2026-0368). The lockfile entry is unchanged from `master`, so this predates Phase 11. The only fix is `zip` >= 9.0.0, and zip 9 needs Rust 1.89, above the workspace MSRV of 1.82. Decide between raising the MSRV or adding a reasoned, dated ignore in `deny.toml`. The affected paths are `ZipArchive::extract` and symlink handling. This workspace only writes archives (`tpt-c-xlsx`) and reads the golden workbook, so exposure looks low, but that call is for a human to make
- [x] Migrate `tpt-c-earned-value::Amount` off `f64` (same treatment as `Money`). It is still a known exception to the "no f64 for money" rule in CONTRIBUTING.md — integer micro-units like Money; overflow is an error
- [x] `tpt-c-xlsx` writes text cells as `t="str"` (the formula-string type) with no formula. Strict OOXML expects shared strings or `inlineStr` for constant text. Verify in Excel before changing, because the generated file is currently tested only for structure — constant text now uses inlineStr; the golden comparison test reads it
- [x] Cargo reports unused `[workspace.dependencies]` entries (`calamine`, `tpt-c-bcf`, `tpt-c-change`, `tpt-c-db`, and others). Cosmetic, but it adds warning noise to every build — ten unused entries removed
- [x] Verify and fix LAS header min/max order in `tpt-c-las` (around `src/lib.rs:179`). The reported suspicion is that the ASPRS spec stores Max X, Min X, Max Y, Min Y, Max Z, Min Z; the code reads them the other way. Untested. Confirm against the spec before changing
- [x] `tpt-c-las` classification byte (around `src/lib.rs:208`) is used unmasked. LAS 1.4 uses bits 5-7 as flags (withheld, synthetic, key-point), so those points would report a class above 31. Mask to 5 bits. Also: `LasError::InvalidNumber` is never produced; `approximate_volume` documents "point count times cell volume" but returns the bounding-box volume; a record length smaller than the point format needs is not rejected — done in Phase 13.1 (classification masked to 5 bits, InvalidNumber for non-finite scale/offset, InvalidRecordLength below the format minimum). Note: `approximate_volume` now documents bounding-box volume (see Phase 13.1)
- [x] `tpt-c-geo` rotation sign (around `src/lib.rs:115-132`): the docs say "clockwise from true north", but the code appears to rotate points the other way. Not asserted in tests. Confirm the convention and fix the doc or the code — grid north is clockwise from true north; a test pins the convention
- [x] `tpt-c-geo::Crs` has `name: &'static str`, so `Deserialize` only works for static strings and cannot read runtime input. Switch to an owned `String` — name is now Cow<'static, str>, so Deserialize accepts runtime strings
- [x] Doc-accuracy issues reported by test-writing agents — Doc comments corrected; NaN, negative and duplicate-id validation added (see the note): `tpt-c-twin` `TwinState::latest_for` returns the last-pushed reading, not the greatest timestamp (the name suggests timestamp order); `tpt-c-model` `Project::elements` is documented as indexed by id but is a Vec with linear search, and `add_element` does not reject duplicate ids; `NamedQuantity` doc mentions a classification code the struct lacks; `Quantity::base_value` says SI base units but Duration is in hours; `tpt-c-space` `SpaceInventory` says "keyed by id" with no uniqueness check; `tpt-c-maintenance` `WorkOrder::history` is documented as append-only but the field is pub and mutable; space and model accept NaN and negative areas, and serde_json cannot serialize NaN — done: the doc corrections were made earlier; the NaN and negative-area checks are now `try_add_space` / `try_add_lease` (`space`) and `try_add_element` (`model`), which also refuse duplicate ids, with tests. `Space::new` and `Project::add_element` remain non-validating and say so in their docs

## Phase 13: LiDAR and Mobile Photogrammetry (2026-12-01)
Plan: `C:\Users\Phillip\.claude\plans\i-m-wondering-can-we-functional-harbor.md`. Pure Rust, no new dependencies, WASM-compatible. Scope decisions: photogrammetry is capture ingest + QA only (no full SfM/MVS); LiDAR covers bug fixes, LAS 1.4, processing, more formats and scan-to-BIM. Phases are independently shippable; each new crate needs the usual housekeeping (members, workspace deps, README/CHANGELOG, SPDX, rustdoc, root CHANGELOG).

### Phase 13.1: `tpt-c-las` hardening
- [x] Verify the header min/max order against the ASPRS spec (Max X, Min X, ...) and fix, with a hand-built-header test (closes the Phase 11 follow-up) — reads Max X, Min X, Max Y, Min Y, Max Z, Min Z from byte 179; hand-built-header test added
- [x] Mask classification to 5 bits; produce `InvalidNumber` for NaN/inf scale; reject record length below the format minimum; fix the `approximate_volume` doc — classification masked to 5 bits, InvalidNumber for non-finite scale/offset, InvalidRecordLength below the format minimum, approximate_volume doc corrected
- [x] Point formats 0-10: expose RGB, GPS time and NIR; skip wave packets safely — formats 0-10 decoded (wave packets skipped by stride); RGB, GPS time and NIR are optional fields on LasPoint
- [x] LAS 1.4 header (extended header size, 64-bit point count, EVLR start) and 1.4 extended classification, scan angle and return counts — LAS 1.4 reads the 64-bit point count and 4-bit return fields; the EVLR start is not exposed
- [x] `write_las` for formats 0-3 and 6-8 — formats 0-3 (LAS 1.2) and 6-8 (LAS 1.4) written, with round-trip tests
- [x] Complete the ASPRS classification constants (7, 8, 10-18) — constants 7 and 10-18 added (8 is reserved and has no constant)
- [x] Fix the crate description and module docs: LAZ compression is out of scope, and the "and writing" claim must become true — description and module docs now state that LAZ and writing are not implemented, then writing was implemented for formats 0-3
- [x] Add real `test-data/las/` fixtures — PARTIAL: test-data/las/three-points.las added with fixture tests; the Phase 5 'done' claim in the todo is not yet corrected (`todo.md` Phase 5 claims they exist; they don't) and correct the Phase 5 filtering/downsampling "done" claim — done: `test-data/las/three-points.las` is committed and read by `tpt-c-las/tests/fixture.rs`; the Phase 5 claim is now true
- [x] Fix the `cookbook/01-build-a-neutral-model.md` claim that LAS parsers produce the neutral model — the recipe now says only the IFC parser produces the neutral model

### Phase 13.2: `tpt-c-pointcloud` (new crate)
- [x] Neutral `PointCloud` type (structure-of-arrays: xyz, optional rgb/intensity/class/gps_time, CRS tag, bounds) with serde — structure-of-arrays with validated columns, finiteness checks and serde that enforces the same invariants
- [x] Readers: PLY (ascii and binary), XYZ/CSV, PCD, E57 (uncompressed subset via `quick-xml`, clear errors for unsupported features), plus a `from_las` adapter — `pcd_from_bytes` (ASCII and binary; `binary_compressed` is an explicit unsupported error), `e57_from_bytes` (first `data3D`, Float double/single coordinates; ScaledInteger, cartesianInvalidState and non-bit-packed codecs are refused by name). E57 is tested against files built to the spec page/packet layout in-crate, not yet against files from other exporters. Big-endian PLY is an explicit unsupported error
- [x] Ops: voxel downsample, crop/class/intensity filters, statistical outlier removal, PCA normals — `estimate_normals` (PCA over radius neighbours, Jacobi eigen-solve, upward orientation); voxel downsample, crop, class/intensity filters and brute-force outlier removal were already done
- [x] Deterministic seeded RANSAC plane fitting — seeded LCG; recovers a known plane despite gross outliers; reproducible for a seed
- [x] Grid-min ground classification, DEM raster, simple TIN, volume against a reference plane or surface — `classify_ground_grid_min`, `Dem::from_points` (mean per cell), `Tin::from_dem` (regular-grid, not Delaunay), `volume_against_plane` and `volume_against_dem` (cut/fill)
- [x] Uniform hash-grid spatial index (octree only if benchmarks demand it) — HashGrid with radius_query, checked against brute force; octree not started (benchmarks not yet run)
- [x] Tests: malformed-input no-panic, downsample idempotent/bounded, format fixtures — every prefix and single-byte corruption of test-data/pointcloud/cube.ply, XYZ prefixes, and the LAS fixture; committed `test-data/pointcloud/cube.pcd`; E57 fixtures are built in-test to the spec layout (no committed .e57 file)

### Phase 13.3: `tpt-c-capture` (new crate, mobile photogrammetry ingest + QA)
- [x] Minimal JPEG EXIF parser (focal length, 35mm equivalent, sensor size, GPS, timestamp, orientation) — `exif::read_exif`; bounds-checked, tested on a hand-built TIFF block and every truncation
- [x] ARKit / ARCore frame-JSON import (pose, intrinsics, tracking state) and a camera model with projection/unprojection — `camera::frames_from_json` (ARKit column-major transform or ARCore quaternion); `Intrinsics::project` / `unproject_direction`
- [x] Phone LiDAR/ToF depth map + confidence to `PointCloud` — `depth::depth_to_points`, z-depth convention, confidence and range filters
- [x] QA report: Laplacian-variance blur, exposure, pairwise overlap, coverage gaps, GSD, tracking loss, with actionable messages — `qa::assess`; the caller decodes JPEG pixels into `GrayImage`, because the crate has no decoder
- [x] Ground-control-point georeferencing via Umeyama similarity transform with RMS residuals — `georef::georeference` (Horn quaternion rotation, optional scale)
- [x] Capture-set manifest export (COLMAP-style cameras/images) and import of external SfM results as `PointCloud` — `manifest::colmap_cameras_txt`, `colmap_images_txt`, `colmap_points3d_from_txt`
- [x] Tests: Umeyama recovers a known transform; QA flags a synthetic blurred frame and a coverage gap — `georef` unit tests and `tests/capture_qa.rs`

### Phase 13.4: Scan-to-BIM and integrations
- [x] Deviation analysis: as-built cloud vs `tpt-c-model` element geometry (signed distance, tolerance report, heat-map data). Inspect `tpt-c-model`/`tpt-c-geometry` first; fall back to a small `tpt-c-scan` crate if it would break the format/engine boundary — done in `tpt-c-scan` (the fallback crate, because `tpt-c-geometry` has meshes but no point-cloud link, and folding the scan engine into `tpt-c-pointcloud` would have made it depend on a file-format crate). It takes plain points, so it has no format dependency
- [x] `tpt-c-earthwork`: cut/fill from two DEMs/surfaces feeding `CutFillBalance` and `MassHaulDiagram` — done: `tpt-c-earthwork::grid` (`ElevationGrid`, `surface_volumes`, `CutFillBalance::from_grids`, `MassHaulDiagram::from_grid_columns`). The grid is a neutral type, so the engine does not depend on the point-cloud crate
- [x] `tpt-c-events`: capture, QA and deviation events — done: `DomainEvent::CaptureQaCompleted` and `DomainEvent::DeviationAnalysed`
- [x] `tpt-c-wasm`: `las_summary_json`, `capture_qa_json`, `pointcloud_downsample` (feature-gated like the existing bindings) — done: pure helpers with `js`-gated bindings (`las_summary_json`, `pointcloud_downsample`, `capture_qa_json`); the helper tests run natively. The wasm32 build still needs checking (see the final verification)
- [x] Example `examples/scan-cut-fill` and cookbook recipes for point clouds and phone capture — done: `examples/scan-cut-fill` runs; cookbook 21 (point clouds) and 22 (phone capture) were compiled and run in scratch crates
- [x] Update AGENTS.md crate count (40 -> 42), root CHANGELOG and README — done: AGENTS.md and the root README now say 45 crates (the count includes the scan, subcontractors and procurement crates added after the original 42 estimate); root CHANGELOG updated
- [x] `tpt-c-earthwork` `CutFillBalance.haul_factor` is recorded but not applied. Its doc now says so. Decide the haul-cost model before applying it — decided: the haul factor is a cost weight. `CutFillBalance::haul_cost(rate)` applies it to excess cut, and volumes are never scaled by it. Its doc says so
- [x] `tpt-c-alignment` and `tpt-c-earthwork` are horizontal and volume primitives only. Vertical alignment, superelevation and corridor work are covered by existing code but not validated against a textbook example beyond the parabola fix — validated against worked examples: the crest-curve apex (x = -g1·L/(g2-g1), elevation +0.9 m) and the superelevation level point (25% of the runoff for a -2% crown to +6%). Corridor work and the rest of the superelevation model are still not checked against a textbook
- [x] `cargo deny check advisories` (zip RUSTSEC-2026-0367/0368): resolved by removing the zip crate (see below). The interim ignores were removed the fix needs an approval decision. I recommended a dated, reasoned ignore in deny.toml because this workspace never calls zip extract(). The auto-mode classifier blocked the edit that would add it, since it suppresses a security check. Needs your explicit approval; then add the ignore with the reason and a review date
- [x] Superseded: the zip crate was removed, so the four further advisories no longer apply
- [x] Replace the `zip` crate with an in-house ZIP container in tpt-c-xlsx (stored writer with CRC-32, stored and deflate reader), keeping the 1.82 MSRV. Removed from the workspace; cargo deny passes with no advisory ignores. Tests: container round-trip, deflate read against a hand-built archive, golden workbook comparison

## Phase 14: Takeoff packs (plugin-style rules, 2026-12-01)
Packs are data, not code. Users install, update, pin and remove them without a maintainer
reviewing them. The tool checks each pack and runs its samples before accepting it.
- [x] Pack format v1: declarative rules (select, measure, group_by, factor), samples, unknown fields refused — `tpt-c-qto-pack`
- [x] Validation with field-named errors, and sample self-tests that must pass before install
- [x] Store as plain files: install (same bytes is a no-op, different bytes under one version is refused), update, list, pin, unpin, remove, atomic writes
- [x] Bundled generic pack `tpt/generic-takeoff` 1.0.0; a test checks it matches the built-in rules on the IFC fixture
- [x] `tpt pack install|update|list|pin|unpin|remove|check`; `tpt qto --pack <ID|FILE>`; JSON output records pack id, version and sha256
- [x] Cookbook recipe 25 (write, check, install)
- [x] Download packs from a URL — `tpt pack install|update|check https://…` via system curl (https only, 5 MB cap, optional `--sha256`), with `origin.txt` recorded
- [x] Pack signing — decided against (not planned). Packs are unsigned and can be uploaded by anyone; installing a pack is the user's own risk, and users choose whom to trust. A third party can host a signing scheme if there is a real need
- [x] Expression kinds beyond sum, net_volume and earthworks — added `count` (one per selected element) and `product` (one quantity times another on the same element, e.g. Length × Height). Still no references between rules, and products are limited to two quantities on one element
- [x] Pack-based earthworks in `tpt qto` (needs grids; the command line does not take them yet) — done: `tpt qto --surface <FILE> --design <FILE>` reads JSON elevation grids (format in `tpt qto --help`); without them the earthworks rules are reported as skipped
- [x] `tpt-c-verify` rule sets as packs (its rules are closures today) — done as a separate store, following the recommendation: `tpt rules install|list|pin|unpin|remove` keeps verify rule sets under `~/.tpt/rules` (or `TPT_RULES_DIR`, `--rules-dir`). Each set must carry self-test `samples` (a model and its expected failure count), and install refuses a set that fails them. `tpt verify` takes a file or an installed id (`ns/name[@version]`). The takeoff pack store and format are unchanged, because the two formats differ and a single store would need a kind field and a format change

## Phase 15: Repository review follow-ups (2026-12-02)
Review of stubs, todos and tooling. No stub bodies were found (`todo!`, `unimplemented!`), so this phase fixes drift, gaps and tooling.

- [x] Remove the unused dependencies that cargo flagged (`tpt-c-api`, `tpt-c-bcf`, `tpt-c-fm`, `tpt-c-maintenance`, `tpt-c-space`, `tpt-c-twin`, `tpt-c-wasm` `web-sys`, and the unused root workspace entries); `cargo check --workspace --all-targets --all-features` is now warning-free
- [x] Fix `cargo deny check --all-features`: cargo-deny 0.20 rejects that flag, so the CI deny job and AGENTS.md used an invalid command. CI and AGENTS now use `cargo deny check`, which passes
- [x] Add the wasm builds (js and pure Rust) and the golden estimate run to CI, as AGENTS.md already listed them
- [x] Add `scripts/check.sh`: runs every gate in the documented order with CI's flags (`--quick` runs fmt, clippy and tests only). It passes end to end
- [x] Correct the README crate count (50 -> 51) to match the workspace and AGENTS.md
- [x] Correct stale todo claims: the box-and-CSG opening subtraction in Phase 12 is done (`tpt-c-csg` handles non-box shapes), and the "second IFC2x3 sample" contradiction is replaced with the real gap
- [x] Decide the MSRV: raised to 1.86. The workspace did not build on 1.82 or 1.85 (`quick-xml` 0.42 needs rustc 1.86; `uuid` 1.26 pulls in `getrandom` 0.4, edition 2024). It builds on 1.86 with `-D warnings`, so no dependency was changed. `clippy.toml`, AGENTS.md, CONTRIBUTING.md, README, getting-started and all crate READMEs now say 1.86; the root CHANGELOG records the change; CI has an MSRV job (`cargo check --workspace --all-targets --all-features` on 1.86). Not verified: the CI job itself, which has not run on GitHub yet
- [x] Commit the working tree (done in d0ae1b6). The gltf-viewer work that was still in progress is not included
### Adoption tooling (proposed, not started)
- [x] Prebuilt `tpt` binaries from release tags for Windows, macOS (arm64) and Linux (x86_64), so estimators do not need a Rust toolchain. Done in `.github/workflows/release.yml` (hand-written, not cargo-dist): a `v*` tag builds `tpt --release --locked`, smoke-tests it, packages a zip or tar.gz, and publishes SHA256SUMS. Verified locally: a clean HEAD worktree builds with `--locked`, and the binary runs. Not verified: the workflow itself has not run on GitHub. Gaps: no Intel macOS build (the `macos-13` runner is retired), and the tag is not checked against the Cargo version. Priority 1
- [x] Add `.gitattributes` to fix line endings (`* text=auto eol=lf`, with binary rules for xlsx, las and images). The index already held LF in every text file, so no content changed. Priority 2
- [x] `tpt doctor`: checks curl (needed for pack downloads), `core.autocrlf` inside a git repository, and the wasm32 target, and prints a fix for each warning — done in `examples/tpt/src/doctor.rs`, with unit tests. Not checked: the Rust toolchain version itself, because a `tpt` binary built from a release would not need it
- [x] `tpt mcp`: a stdio MCP server exposing takeoff, verify and estimate to AI assistants — done in `examples/tpt/src/mcp.rs`: newline-delimited JSON-RPC 2.0, protocol 2024-11-05. The server is read-only, following the recommendation: `takeoff` (bundled pack, JSON or CSV), `verify` (file, installed id or inline rules), and `estimate` (totals and line items as text, each with its quantity, rate and extension; no file is written, the CLI writes .xlsx). Checked: 10 unit tests, and a stdio session driven from a shell. NOT checked: a real MCP client.
- [x] JSON Schema export for the neutral model, takeoff pack and verify rule-set formats, so editors can validate files as they are written. Done: an optional `schema` feature (schemars) on tpt-c-model, tpt-c-qto-pack and tpt-c-verify, with the ID, unit and classification types covered too, and `tpt schema model|pack|rules`. Checked: the bundled pack and the golden model validate against their schemas, and an unknown key is rejected. Not checked: the rules schema against a real rule file, and the editor integration in VS Code

