# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Worked-example tests for the crest vertical curve (apex location and
  elevation) and the superelevation level point.

### Fixed

- Vertical curve elevation used (g2 - g1) / L; the parabola needs (g2 - g1) / (2L). Test expectations corrected.
- Station::format prints a single sign for negative stations (-1+500.0, not -1+-500.0).

## [0.1.0] - 2026-09-17

### Added

- `Point2D` plan-view point with `new` and `distance_to` (typed `Length`).
- `HorizontalElement` enum (`Tangent`, `Circular`, `Spiral`) with `length`.
- `VerticalElement` enum (`Grade`, `VerticalCurve`) with `elevation_at` and `length`.
- `Station` stationing newtype with `from_metres`, `metres`, and `format`.
- `Superelevation` cross-slope definition with `new` and `rate_at` linear runoff transition.
