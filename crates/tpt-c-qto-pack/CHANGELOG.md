# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Measure kinds `count` (one per selected element) and `product` (one quantity
  times another on the same element). Both are additive to format version 1, and
  unknown fields are still refused. Tests cover the new measures and a refused
  misspelt field.

- `tpt pack install|update|check` accept https URLs (fetched with the system `curl`,
  capped at 5 MB, https only) and an optional `--sha256` that must match.
- `origin.txt` beside each installed version: source, fetch time and hash.
- Pack format version 1: a JSON manifest with declarative rules (`select`, `measure`,
  `group_by`, `factor`) and self-test samples. Unknown fields are refused.
- `Pack::from_bytes` checks every field, runs the samples, and records the SHA-256
  of the file. `run` evaluates a pack over a model, with optional elevation grids.
- `store::PackStore`: install, update, list, pin, unpin, remove, and load, as plain
  files. Same-version different-content installs are refused. Writes are atomic.
- The bundled generic pack `tpt/generic-takeoff` 1.0.0, with ten rules and a
  sample. A test checks it against the built-in rules on the IFC fixture.
- Optional `schema` feature (`schemars`): `PackManifest` implements `JsonSchema`. `tpt schema pack` prints the schema.
