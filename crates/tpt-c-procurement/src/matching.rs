// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Three-way invoice matching: the order, the goods receipt and the invoice must
//! agree before an invoice is paid.
//!
//! For each invoice line, the matching rules are:
//!
//! - the line must refer to an order line;
//! - the invoiced quantity must not exceed the quantity received on that line;
//! - the invoiced unit price must match the order price within the tolerance (a
//!   fraction of the order price, for example `0.01` for 1%).
//!
//! Lines that match produce no issue. The report lists every problem, not just the
//! first, so the supplier can correct them in one pass.

use serde::{Deserialize, Serialize};
use tpt_c_cost::Money;

use crate::{same_currency, ProcurementError, PurchaseOrder};

/// One line on a supplier's invoice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvoiceLine {
    /// Zero-based index of the order line this invoice line bills against.
    pub po_line: usize,
    /// Quantity invoiced.
    pub quantity: f64,
    /// Unit price invoiced.
    pub unit_price: Money,
}

/// A supplier's invoice against one order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Invoice {
    /// The supplier's invoice number.
    pub number: String,
    /// Lines billed.
    pub lines: Vec<InvoiceLine>,
}

/// One problem found in matching.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MatchIssue {
    /// The invoice refers to an order line that does not exist.
    UnknownLine {
        /// The invoice's index for the line.
        invoice_line: usize,
        /// The order-line index it named.
        po_line: usize,
    },
    /// More was invoiced than was received.
    QuantityExceedsReceipt {
        /// Order-line index.
        po_line: usize,
        /// Quantity invoiced.
        invoiced: f64,
        /// Quantity received.
        received: f64,
    },
    /// The invoiced price differs from the order price beyond the tolerance.
    PriceVariance {
        /// Order-line index.
        po_line: usize,
        /// Price on the order, per unit.
        order_price: Money,
        /// Price on the invoice, per unit.
        invoice_price: Money,
    },
    /// The invoice line is in a different currency from the order.
    CurrencyMismatch {
        /// Order-line index.
        po_line: usize,
    },
}

/// The result of matching an invoice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatchReport {
    /// Every problem found. Empty means the invoice matches.
    pub issues: Vec<MatchIssue>,
    /// Total invoiced, at invoice prices.
    pub invoiced_total: Money,
    /// Whether the invoice can be paid as it stands.
    pub matched: bool,
}

/// Match an invoice against an order and its receipts.
///
/// # Errors
///
/// Returns [`ProcurementError::Invalid`] for a negative tolerance or a non-positive
/// invoiced quantity, and [`ProcurementError::CurrencyMismatch`] if the invoice lines
/// use mixed currencies.
pub fn match_invoice(
    po: &PurchaseOrder,
    invoice: &Invoice,
    price_tolerance: f64,
) -> Result<MatchReport, ProcurementError> {
    if !(price_tolerance.is_finite() && price_tolerance >= 0.0) {
        return Err(ProcurementError::Invalid(
            "price tolerance must be finite and non-negative".into(),
        ));
    }
    let currency = po
        .lines
        .first()
        .map(|l| l.unit_price.currency().to_string())
        .unwrap_or_else(|| "NZD".to_string());
    let mut issues = Vec::new();
    let mut total = Money::zero(&currency);
    for (i, inv) in invoice.lines.iter().enumerate() {
        if !(inv.quantity.is_finite() && inv.quantity > 0.0) {
            return Err(ProcurementError::Invalid(format!(
                "invoice line {i} has a non-positive quantity"
            )));
        }
        same_currency(&total, &inv.unit_price)?;
        let line_total = inv.unit_price.scaled(inv.quantity);
        total = total
            .checked_add(line_total)
            .map_err(|e| ProcurementError::Invalid(e.to_string()))?;

        let Some(order_line) = po.lines.get(inv.po_line) else {
            issues.push(MatchIssue::UnknownLine {
                invoice_line: i,
                po_line: inv.po_line,
            });
            continue;
        };
        if order_line.unit_price.currency() != inv.unit_price.currency() {
            issues.push(MatchIssue::CurrencyMismatch {
                po_line: inv.po_line,
            });
            continue;
        }
        if inv.quantity > order_line.received + 1e-9 {
            issues.push(MatchIssue::QuantityExceedsReceipt {
                po_line: inv.po_line,
                invoiced: inv.quantity,
                received: order_line.received,
            });
        }
        let order_micros = order_line.unit_price.micros() as f64;
        let invoice_micros = inv.unit_price.micros() as f64;
        let variance = if order_micros == 0.0 {
            if invoice_micros == 0.0 {
                0.0
            } else {
                f64::INFINITY
            }
        } else {
            ((invoice_micros - order_micros) / order_micros).abs()
        };
        if variance > price_tolerance {
            issues.push(MatchIssue::PriceVariance {
                po_line: inv.po_line,
                order_price: order_line.unit_price.clone(),
                invoice_price: inv.unit_price.clone(),
            });
        }
    }
    let matched = issues.is_empty();
    Ok(MatchReport {
        issues,
        invoiced_total: total,
        matched,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PoLine, Vendor};
    use tpt_c_core::{PurchaseOrderId, VendorId};
    use uuid::Uuid;

    /// An order for 40 m³ at 250 and 100 L at 4, with 30 m³ and 100 L received.
    fn received_order() -> PurchaseOrder {
        let vid = VendorId::from_uuid(Uuid::from_u128(3));
        let mut v = Vendor::new(vid, "Ready Mix Co", vec![]);
        v.approve().unwrap();
        let mut po =
            PurchaseOrder::new(PurchaseOrderId::from_uuid(Uuid::from_u128(9)), "PO-1", vid);
        po.add_line(PoLine {
            description: "Concrete".into(),
            cost_code: None,
            unit: "m3".into(),
            quantity: 40.0,
            unit_price: Money::new(250.0, "NZD"),
            received: 0.0,
        })
        .unwrap();
        po.add_line(PoLine {
            description: "Admixture".into(),
            cost_code: None,
            unit: "L".into(),
            quantity: 100.0,
            unit_price: Money::new(4.0, "NZD"),
            received: 0.0,
        })
        .unwrap();
        po.submit(&v).unwrap();
        po.approve("pd", &Money::new(50_000.0, "NZD")).unwrap();
        po.issue(&v).unwrap();
        po.receive(0, 30.0).unwrap();
        po.receive(1, 100.0).unwrap();
        po
    }

    fn invoice(lines: Vec<InvoiceLine>) -> Invoice {
        Invoice {
            number: "INV-7781".into(),
            lines,
        }
    }

    #[test]
    fn an_invoice_within_receipts_and_prices_matches() {
        let po = received_order();
        let inv = invoice(vec![
            InvoiceLine {
                po_line: 0,
                quantity: 30.0,
                unit_price: Money::new(250.0, "NZD"),
            },
            InvoiceLine {
                po_line: 1,
                quantity: 100.0,
                unit_price: Money::new(4.0, "NZD"),
            },
        ]);
        let r = match_invoice(&po, &inv, 0.0).unwrap();
        assert!(r.matched, "{:?}", r.issues);
        assert_eq!(r.invoiced_total, Money::new(7_900.0, "NZD"));
    }

    #[test]
    fn over_invoicing_and_price_drift_are_reported_together() {
        let po = received_order();
        let inv = invoice(vec![
            // 35 m³ invoiced against 30 received, and 5% over the order price.
            InvoiceLine {
                po_line: 0,
                quantity: 35.0,
                unit_price: Money::new(262.5, "NZD"),
            },
            InvoiceLine {
                po_line: 9,
                quantity: 1.0,
                unit_price: Money::new(1.0, "NZD"),
            },
        ]);
        let r = match_invoice(&po, &inv, 0.01).unwrap();
        assert!(!r.matched);
        assert!(r
            .issues
            .iter()
            .any(|i| matches!(i, MatchIssue::QuantityExceedsReceipt { po_line: 0, .. })));
        assert!(r
            .issues
            .iter()
            .any(|i| matches!(i, MatchIssue::PriceVariance { po_line: 0, .. })));
        assert!(r
            .issues
            .iter()
            .any(|i| matches!(i, MatchIssue::UnknownLine { po_line: 9, .. })));
    }

    #[test]
    fn price_tolerance_allows_small_variance() {
        let po = received_order();
        let inv = invoice(vec![InvoiceLine {
            po_line: 0,
            quantity: 30.0,
            unit_price: Money::new(252.0, "NZD"),
        }]);
        assert!(match_invoice(&po, &inv, 0.01).unwrap().matched);
        assert!(!match_invoice(&po, &inv, 0.005).unwrap().matched);
    }

    #[test]
    fn bad_inputs_are_errors() {
        let po = received_order();
        let inv = invoice(vec![InvoiceLine {
            po_line: 0,
            quantity: 0.0,
            unit_price: Money::new(250.0, "NZD"),
        }]);
        assert!(match_invoice(&po, &inv, 0.0).is_err());
        assert!(match_invoice(&po, &invoice(vec![]), -0.1).is_err());
    }
}
