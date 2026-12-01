# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Rule set `0.1.0` with ten rules: `earthworks` (EW-01, EW-02), `concrete_by_grade`
  (CO-03, CO-04), `soffit_formwork` (FW-05), `side_formwork` (FW-06),
  `floor_finishes` (FI-07), `wall_finishes` (FI-08), and `net_walls` (WV-09, CV-10).
- `run_all`, `RuleLine` and `Opening`.
- A standard-reference note on every line, saying the reference is not yet
  confirmed.
- Hand-checked expected-quantity tests for every rule on a small model.
