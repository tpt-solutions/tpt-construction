# tpt-c-procurement

Procurement: vendor approval status, purchase orders, goods receipting, and
three-way invoice matching. Money is `tpt_c_cost::Money`.

Part of the [tpt-construction](../../README.md) workspace.

## What it does

- `Vendor`: `Pending`, `Approved`, `OnHold` and `Blocked` statuses. Only an
  approved vendor can receive an order. Holds are reversible. Blocking needs a
  fresh approval.
- `PurchaseOrder`: draft → submitted → approved → issued → partially received →
  received → closed, with cancellation before any receipt. Approval is limited by
  amount (`approve(approver, limit)`), and the vendor must still be approved at
  submit and at issue. `receive` refuses receipts above the ordered quantity.
- `match_invoice`: three-way match of an `Invoice` against the order and its
  receipts. It reports every problem: lines that do not exist, invoiced quantity
  above received quantity, price variance beyond a tolerance, and currency
  mismatch.

## Limits

- Approval uses a single limit check. Multi-level approval matrices are for the
  caller to model by choosing the approver and limit.
- Quantities are `f64`. Money is exact micro-units. Quantity arithmetic is not.
- The invoice match does not model freight, tax, or discounts.

## Example

```rust
use tpt_c_procurement::{match_invoice, Invoice, InvoiceLine};
use tpt_c_cost::Money;

let report = match_invoice(&po, &invoice, 0.01)?;
if !report.matched {
    for issue in &report.issues {
        println!("{issue:?}");
    }
}
```

## Minimum supported Rust version

Stable Rust 1.82+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
