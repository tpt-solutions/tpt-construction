# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `analyse`: deviation of plain points against element meshes, with unsigned and
  signed distances, nearest-element ownership, per-element and overall statistics
  against a tolerance, an exclusion distance for clutter, and a signed heat-map.
- `DeviationConfig`, `DeviationReport`, `DeviationStats`, `PointDeviation`,
  `HeatBin` and `ScanError`.
