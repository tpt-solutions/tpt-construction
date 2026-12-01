# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `grid` module: `ElevationGrid` (a neutral DEM input), `surface_volumes` for
  bank cut and fill between two grids, `CutFillBalance::from_grids`,
  `MassHaulDiagram::from_grid_columns` (one station per column), and
  `CutFillBalance::haul_cost`, which applies the haul factor to cost only.

### Fixed

- CutFillBalance haul_factor documentation states it is recorded for reporting only; it is not applied to any quantity.

## [0.1.0] - 2026-09-17

### Added

- `MassHaulDiagram` with `new`, `add_station`, `total_cut`, `total_fill`, `net_cut`, `loose_volume`, and `compacted_volume`.
- `StationVolume` per-station cut/fill record with `new` and `net`.
- `SwellShrink` bank→loose / bank→compacted factors with `Default` (25% swell, 12% shrink).
- `CutFillBalance::compute` with `cut_bank`, `fill_bank`, `excess_cut`, `haul_factor`, `has_excess_cut`, and `has_deficit`.
