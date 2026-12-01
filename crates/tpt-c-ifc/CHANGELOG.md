# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `geometry::element_meshes` also meshes faceted B-reps (`IfcFacetedBrep` with single-loop planar faces) and mapped items (`IfcMappedItem`, uniform-scale Cartesian transformation operators), and circle profiles (tessellated as 128-gons, area within 0.02% of the circle).
- `test-data/ifc/walls-openings-ifc2x3.ifc`, a committed IFC2x3 sample with standard-case walls and a slab, two material layer sets, an opening, and base quantities, tested in `tests/ifc2x3_sample.rs`.
- `subtract_openings` now cuts non-box openings and hosts with the polyhedral CSG difference (`tpt-c-csg`). Box openings in box hosts are still cut exactly. Openings with no supported geometry are still skipped.
- `subtract_openings` and `OpeningReport`: cuts `IfcRelVoidsElement` openings out of their hosts where both are axis-aligned boxes (exact, via `tpt_c_geometry::boxes`). Other openings or hosts are reported in `skipped` and the host keeps its uncut mesh.
- Faceted B-rep faces with holes: holes are bridged into the outer loop before ear clipping.
- Swept solids along an `IfcPolyline` directrix: `IfcSweptDiskSolid` (solid disks) and `IfcSurfaceCurveSweptAreaSolid`. `IfcSweptDiskSolid` along bent (multi-segment) polylines: each leg is cut at its joints by the mitre plane and the legs are joined with `tpt-c-csg`, so bends are exact for a circle. Hollow disks and trimmed parameter ranges are refused. `IfcSurfaceCurveSweptAreaSolid` along bent polylines, with the bend convention documented in `sweep_polyline`: the profile is carried by a rotation-minimising frame, each joint is mitred, and the legs are joined with CSG union. Exact for circles and for profiles symmetric about the bend plane.
- Revolved area solids (`IfcRevolvedAreaSolid`): full or partial turns about an axis in the profile plane, partial turns capped at both ends.
- `geometry::element_meshes`: triangle meshes for products whose shape is an extruded area solid (rectangle or closed polyline profile, placed through `IfcLocalPlacement` chains). Concave profiles are ear-clipped. Unsupported shapes (B-rep, mapped items, swept solids, circles) are left out, not guessed. Openings are not subtracted.
- Relationship index built once per conversion (`Relations`). Conversion was quadratic in the number of relationships: a 20,000-wall file took over two minutes; it now takes about 135 ms in release.
- Entity categories for IFC2x3 standard-case classes, members, plates, roofs, stairs, railings, coverings, footings and piles.
- Relationship and malformed-input tests (`tests/relationships.rs`): dangling host and layer-set references, every prefix of the fixture, and an ignored 20,000-wall parse benchmark.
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
