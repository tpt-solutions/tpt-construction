# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `nrm2::WORK_SECTIONS` and `nrm2::title_for`: the 41 NRM2 work sections (RICS New Rules of Measurement 2). The numbers and titles come from a third-party wiki, because the RICS print could not be read. They are not checked against the RICS document, and the module says so.
- Optional `schema` feature (`schemars`): classification types implement `JsonSchema`, for the `tpt schema` export.

### Fixed

- Re-mapping a category removes its old reverse entry, so the previous code no longer resolves back to it.

## [0.1.0] - 2026-09-17

### Added

- `ClassificationSystem` enum (`MasterFormat`, `UniFormat`, `OmniClass`,
  `Uniclass`, `Custom`)
- `Classification` value with `new` and `with_title`
- `masterformat` module with the canonical `DIVISIONS` table (00–49) and
  `title_for` lookup
- `uniformat` module with the canonical `GROUPS` table (A–H) and
  `title_for` lookup
- `ProjectClassificationMap` with `new`, `insert`, `classify`, and
  `category_for` for bi-directional project-category↔classification mapping
