# tpt-c-qto-export

Export of takeoff rule lines: CSV, a versioned JSON envelope with a schema check,
purchase-order line items, and an HTML report that lists source identifiers under
each total.

Part of the [tpt-construction](../../README.md) workspace.

## What it does

- `to_csv`: one row per line, RFC 4180 quoting, source ids joined by `;`.
- `to_json`: `{"schema": "tpt-qto-lines", "schema_version": "1", ...}`.
  `validate_json` checks an envelope against that schema and names the first
  problem it finds.
- `po_items`, `po_csv`, `po_json`: purchase-order line items in a generic schema.
- `to_html`: a standalone report, escaped, with each total's source identifiers
  listed.

Non-finite quantities are refused (`ExportError::NonFinite`), so an export never
contains a value that cannot be read back.

## Limits

- The purchase-order schema is generic. The ERP ingestion schema (`tpt-erp-rust`)
  is not confirmed, so the PO output may need mapping before it is imported.
- The HTML report is a single file with inline styles. It has no charts.

## Minimum supported Rust version

Stable Rust 1.86+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
