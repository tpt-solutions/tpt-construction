# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `to_csv` and `to_json` for rule lines, with a versioned JSON envelope.
- `validate_json`, which checks an envelope against the `tpt-qto-lines` schema.
- `po_items`, `po_csv` and `po_json` for purchase-order line items (generic
  schema).
- `to_html`, a standalone takeoff report that lists source identifiers.
- `ExportError`, which refuses non-finite quantities.
