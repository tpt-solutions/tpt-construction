# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `openings`: openings from `IFCRELVOIDSELEMENT`, each with its host's `ElementId`
  (the id `to_model` gives the host), the opening GUID, and its area quantity.
- Material layers from `IFCRELASSOCIATESMATERIAL` (through a layer-set usage or
  directly), so walls carry their material and thickness. A plain `IFCMATERIAL`
  has no thickness and is not turned into a layer.
- IFC4 openings fixture `test-data/ifc/openings-materials.ifc`, with tests.
- Malformed-input tests (`tests/malformed_input.rs`): every truncation, single-character
  deletion and stray-character substitution of the sample file must not panic.

### Fixed

- Quantity names and values are read at the IFC positions (name 0, value 3), with
  the old positions as a fallback. Relationship readers accept the IFC positions
  (related objects 4, relating object 5) before the legacy ones, so files written
  to the standard now give containment, property and quantity sets.

## [0.1.0] - 2026-09-17

### Added

- `parse` for ISO-10303-21 (STEP) physical files, returning a `StepDoc`
- `StepValue` enum (`Ref`, `Str`, `Real`, `Int`, `Enum`, `List`,
  `Unspecified`, `Star`) covering the STEP parameter grammar
- `StepEntity` with `id`, `ty`, `params` and the `str_at`, `real_at`,
  `int_at`, `ref_at`, `list_at` accessors
- `StepDoc` with `get`, `by_type`, and `by_type_prefix` lookups
- `to_model` mapping a `StepDoc` to a `tpt_c_model::Project`: elements for
  `IfcWall`/`IfcSlab`/`IfcColumn`/`IfcBeam`/`IfcDoor`/`IfcWindow`/
  `IfcSpace` with deterministic ids from IFC GUIDs, storey containment via
  `IfcRelContainedInSpatialStructure`, property sets via
  `IfcRelDefinesByProperties`/`IfcPropertySingleValue`, and quantity sets
  via `IfcElementQuantity` (`IfcQuantityLength`, `IfcQuantityArea`,
  `IfcQuantityVolume`, `IfcQuantityCount`, `IfcQuantityWeight`)
- `IfcError` (`InvalidHeader`, `Parse`, `DanglingRef`, `MissingProject`)
