# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `Table`, `Column` and `Key`: typed columns, with lazy columns that build once on
  first read.
- `sum_f64`, `count`, `where_eq`, `group_sum`, `hash_join`.
- `group_sum_traced` and `TracedGroup`: totals with their source identifiers.
- `net_wall_area`: wall-minus-openings deduction, with openings above 1.0 m²
  aggregated per wall before the join, and a material precondition.
- `project_tables`: `elements`, `quantities` and a flattened `containment` table
  from a `tpt_c_model::Project`.
- A drift test (100,000 rows) and an ignored release-mode benchmark.
