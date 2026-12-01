# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `Vendor` and `VendorStatus`, with approve, hold, reinstate, block and
  resubmit transitions.
- `PurchaseOrder`, `PoLine` and `PoStatus`: draft, submit, approve with an amount
  limit, issue, receive with an over-receipt guard, close and cancel.
- `match_invoice`, `Invoice`, `InvoiceLine`, `MatchIssue` and `MatchReport` for
  three-way invoice matching with a price tolerance.
- `ProcurementError`.
