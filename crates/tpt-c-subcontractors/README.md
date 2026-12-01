# tpt-c-subcontractors

Subcontractor management: prequalification, insurance compliance, and
sub-tier payment. Money is `tpt_c_cost::Money` and dates are
`tpt_c_schedule::NaiveDate`.

Part of the [tpt-construction](../../README.md) workspace.

## What it does

- `prequal`: a `PrequalRecord` holds a checklist of `Criterion` items, each
  required or optional. `evaluate(today, warn_days)` returns `Qualified`,
  `Conditional` or `Rejected`, with reasons. Required failures and an expired
  record reject. Optional failures, expiry inside the warning window, and a missing
  safety rating make the result conditional. A rating above the maximum rejects.
- `insurance`: `Policy` records checked against `CoverageRequirement`s with
  `check_compliance`. It reports `Missing`, `Expired`, `ExpiringSoon` and
  `Underinsured` gaps. A currency mismatch is an error.
- `payapp`: `SubcontractPayApp::compute` gives earned value (work in place plus
  stored materials), retention, net earned value and the amount due after earlier
  certificates. It refuses over-billing and over-certification.
  `pay_when_paid` limits a sub-tier claim to what the head subcontractor has
  received for that work, and holds back the rest.

## Limits

- Prequalification criteria are free text with a required flag. The crate does
  not model a specific prequalification standard.
- Insurance limits are compared as stored micro-units. Each limit must be in the
  same currency as its requirement.
- Pay-when-paid is one rule. It does not model contract-specific conditions such
  as pay-if-paid or liquidated damages.

## Example

```rust
use tpt_c_subcontractors::{pay_when_paid, SubtierClaim};
use tpt_c_cost::Money;

let claim = SubtierClaim {
    subtier: "Steel Fixers Ltd".into(),
    claimed_to_date: Money::new(12_000.0, "NZD"),
    received_for_subtier_to_date: Money::new(9_000.0, "NZD"),
    paid_to_date: Money::new(0.0, "NZD"),
};
let r = pay_when_paid(&claim)?;
assert_eq!(r.payable, Money::new(9_000.0, "NZD"));
```

## Minimum supported Rust version

Stable Rust 1.86+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
