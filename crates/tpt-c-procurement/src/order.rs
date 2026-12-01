// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Purchase orders: lines, approval, issue, receipt and close.
//!
//! ```text
//! Draft → Submitted → Approved → Issued → PartiallyReceived → Received → Closed
//!    \________\__________\_________\          \
//!                                    → Cancelled (only before any receipt)
//! ```
//!
//! Each transition checks its precondition and returns an error if it does not hold.

use serde::{Deserialize, Serialize};
use tpt_c_core::{PurchaseOrderId, VendorId};
use tpt_c_cost::Money;

use crate::{same_currency, ProcurementError, Vendor};

/// Lifecycle status of a purchase order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PoStatus {
    /// Being prepared; lines may change.
    Draft,
    /// Waiting for approval.
    Submitted,
    /// Approved within the approver's limit; may be issued.
    Approved,
    /// Sent to the vendor; receipts may be recorded.
    Issued,
    /// Some lines fully received, not all.
    PartiallyReceived,
    /// Every line fully received.
    Received,
    /// Finished. No further changes.
    Closed,
    /// Withdrawn before any receipt.
    Cancelled,
}

impl PoStatus {
    fn name(self) -> &'static str {
        match self {
            PoStatus::Draft => "draft",
            PoStatus::Submitted => "submitted",
            PoStatus::Approved => "approved",
            PoStatus::Issued => "issued",
            PoStatus::PartiallyReceived => "partially received",
            PoStatus::Received => "received",
            PoStatus::Closed => "closed",
            PoStatus::Cancelled => "cancelled",
        }
    }
}

/// One line of an order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoLine {
    /// What is being bought.
    pub description: String,
    /// Cost code the line charges to, if any.
    pub cost_code: Option<String>,
    /// Unit of measure, for example `m3` or `each`.
    pub unit: String,
    /// Quantity ordered.
    pub quantity: f64,
    /// Agreed price per unit.
    pub unit_price: Money,
    /// Quantity received so far.
    pub received: f64,
}

impl PoLine {
    /// Ordered value of the line: quantity × unit price.
    pub fn value(&self) -> Money {
        self.unit_price.scaled(self.quantity)
    }

    fn fully_received(&self) -> bool {
        self.received >= self.quantity
    }
}

/// A purchase order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PurchaseOrder {
    /// Order identifier.
    pub id: PurchaseOrderId,
    /// Human-readable order number, for example `PO-2026-0412`.
    pub number: String,
    /// The vendor the order is placed with.
    pub vendor: VendorId,
    /// Lines, in order.
    pub lines: Vec<PoLine>,
    /// Current status.
    pub status: PoStatus,
    /// Who approved the order, once approved.
    pub approved_by: Option<String>,
}

impl PurchaseOrder {
    /// A new draft order with no lines.
    pub fn new(id: PurchaseOrderId, number: impl Into<String>, vendor: VendorId) -> Self {
        PurchaseOrder {
            id,
            number: number.into(),
            vendor,
            lines: Vec::new(),
            status: PoStatus::Draft,
            approved_by: None,
        }
    }

    /// Add a line to a draft order.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::InvalidTransition`] unless the order is a draft,
    /// and [`ProcurementError::Invalid`] for a non-positive or non-finite quantity.
    pub fn add_line(&mut self, line: PoLine) -> Result<(), ProcurementError> {
        self.require(PoStatus::Draft, "add a line to")?;
        if !(line.quantity.is_finite() && line.quantity > 0.0) {
            return Err(ProcurementError::Invalid(format!(
                "quantity {} must be positive",
                line.quantity
            )));
        }
        self.lines.push(PoLine {
            received: 0.0,
            ..line
        });
        Ok(())
    }

    /// Total value of all lines.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::CurrencyMismatch`] if lines use different currencies.
    pub fn total(&self) -> Result<Money, ProcurementError> {
        let Some(first) = self.lines.first() else {
            return Ok(Money::zero("NZD"));
        };
        let mut total = Money::zero(first.unit_price.currency());
        for line in &self.lines {
            same_currency(&total, &line.unit_price)?;
            total = total
                .checked_add(line.value())
                .map_err(|e| ProcurementError::Invalid(e.to_string()))?;
        }
        Ok(total)
    }

    /// Submit a draft for approval. The vendor must be approved and the order must
    /// have at least one line.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::VendorNotApproved`] for a vendor that cannot take
    /// orders, [`ProcurementError::Invalid`] for an empty order, and
    /// [`ProcurementError::InvalidTransition`] unless the order is a draft.
    pub fn submit(&mut self, vendor: &Vendor) -> Result<(), ProcurementError> {
        self.require(PoStatus::Draft, "submit")?;
        if vendor.id != self.vendor || !vendor.can_receive_orders() {
            return Err(ProcurementError::VendorNotApproved(vendor.name.clone()));
        }
        if self.lines.is_empty() {
            return Err(ProcurementError::Invalid(
                "an order needs at least one line".into(),
            ));
        }
        self.status = PoStatus::Submitted;
        Ok(())
    }

    /// Approve a submitted order as `approver`, who may approve up to `limit`.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::ApprovalLimitExceeded`] when the total is above
    /// the limit, and [`ProcurementError::InvalidTransition`] unless the order is
    /// submitted.
    pub fn approve(
        &mut self,
        approver: impl Into<String>,
        limit: &Money,
    ) -> Result<(), ProcurementError> {
        self.require(PoStatus::Submitted, "approve")?;
        let total = self.total()?;
        same_currency(&total, limit)?;
        if total.micros() > limit.micros() {
            return Err(ProcurementError::ApprovalLimitExceeded {
                total: format!("{} {}", total.amount(), total.currency()),
                limit: format!("{} {}", limit.amount(), limit.currency()),
            });
        }
        self.approved_by = Some(approver.into());
        self.status = PoStatus::Approved;
        Ok(())
    }

    /// Issue an approved order to the vendor. The vendor must still be approved.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::VendorNotApproved`] if the vendor has since been
    /// held or blocked, and [`ProcurementError::InvalidTransition`] unless approved.
    pub fn issue(&mut self, vendor: &Vendor) -> Result<(), ProcurementError> {
        self.require(PoStatus::Approved, "issue")?;
        if vendor.id != self.vendor || !vendor.can_receive_orders() {
            return Err(ProcurementError::VendorNotApproved(vendor.name.clone()));
        }
        self.status = PoStatus::Issued;
        Ok(())
    }

    /// Record a receipt of `quantity` against line `line`.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::NoSuchLine`] for a bad index,
    /// [`ProcurementError::OverReceipt`] if the receipt would exceed the ordered
    /// quantity, [`ProcurementError::Invalid`] for a non-positive quantity, and
    /// [`ProcurementError::InvalidTransition`] unless the order is issued or
    /// partially received.
    pub fn receive(&mut self, line: usize, quantity: f64) -> Result<(), ProcurementError> {
        if !matches!(self.status, PoStatus::Issued | PoStatus::PartiallyReceived) {
            return Err(ProcurementError::InvalidTransition {
                action: "receive against",
                status: self.status.name(),
            });
        }
        if !(quantity.is_finite() && quantity > 0.0) {
            return Err(ProcurementError::Invalid(format!(
                "receipt {quantity} must be positive"
            )));
        }
        let l = self
            .lines
            .get_mut(line)
            .ok_or(ProcurementError::NoSuchLine(line))?;
        if l.received + quantity > l.quantity + 1e-9 {
            return Err(ProcurementError::OverReceipt {
                line,
                ordered: l.quantity,
            });
        }
        l.received += quantity;
        self.status = if self.lines.iter().all(PoLine::fully_received) {
            PoStatus::Received
        } else {
            PoStatus::PartiallyReceived
        };
        Ok(())
    }

    /// Close a fully received order.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::InvalidTransition`] unless the order is received.
    pub fn close(&mut self) -> Result<(), ProcurementError> {
        self.require(PoStatus::Received, "close")?;
        self.status = PoStatus::Closed;
        Ok(())
    }

    /// Cancel an order that has no receipts.
    ///
    /// # Errors
    ///
    /// Returns [`ProcurementError::InvalidTransition`] for a closed or cancelled
    /// order, or one with any receipt.
    pub fn cancel(&mut self) -> Result<(), ProcurementError> {
        let has_receipts = self.lines.iter().any(|l| l.received > 0.0);
        match self.status {
            PoStatus::Closed | PoStatus::Cancelled => Err(self.invalid("cancel")),
            _ if has_receipts => Err(self.invalid("cancel after receipt of")),
            _ => {
                self.status = PoStatus::Cancelled;
                Ok(())
            }
        }
    }

    fn require(&self, expected: PoStatus, action: &'static str) -> Result<(), ProcurementError> {
        if self.status == expected {
            Ok(())
        } else {
            Err(self.invalid(action))
        }
    }

    fn invalid(&self, action: &'static str) -> ProcurementError {
        ProcurementError::InvalidTransition {
            action,
            status: self.status.name(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_core::{PurchaseOrderId, VendorId};
    use uuid::Uuid;

    fn vendor_id() -> VendorId {
        VendorId::from_uuid(Uuid::from_u128(3))
    }

    fn approved_vendor() -> Vendor {
        let mut v = Vendor::new(vendor_id(), "Ready Mix Co", vec![]);
        v.approve().unwrap();
        v
    }

    fn order() -> PurchaseOrder {
        let mut po = PurchaseOrder::new(
            PurchaseOrderId::from_uuid(Uuid::from_u128(9)),
            "PO-2026-0001",
            vendor_id(),
        );
        po.add_line(PoLine {
            description: "Concrete 25 MPa".into(),
            cost_code: Some("03-30".into()),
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
        po
    }

    #[test]
    fn total_is_quantity_times_price_summed() {
        assert_eq!(order().total().unwrap(), Money::new(10_400.0, "NZD"));
    }

    #[test]
    fn approval_limit_is_enforced() {
        let v = approved_vendor();
        let mut po = order();
        po.submit(&v).unwrap();
        let small = Money::new(5_000.0, "NZD");
        assert!(matches!(
            po.approve("site manager", &small),
            Err(ProcurementError::ApprovalLimitExceeded { .. })
        ));
        po.approve("project director", &Money::new(20_000.0, "NZD"))
            .unwrap();
        assert_eq!(po.status, PoStatus::Approved);
        assert_eq!(po.approved_by.as_deref(), Some("project director"));
    }

    #[test]
    fn orders_need_an_approved_vendor_at_submit_and_issue() {
        let mut po = order();
        let pending = Vendor::new(vendor_id(), "Ready Mix Co", vec![]);
        assert!(matches!(
            po.submit(&pending),
            Err(ProcurementError::VendorNotApproved(_))
        ));
        let v = approved_vendor();
        po.submit(&v).unwrap();
        po.approve("pd", &Money::new(50_000.0, "NZD")).unwrap();
        let mut blocked = approved_vendor();
        blocked.block("late deliveries");
        assert!(matches!(
            po.issue(&blocked),
            Err(ProcurementError::VendorNotApproved(_))
        ));
        po.issue(&v).unwrap();
        assert_eq!(po.status, PoStatus::Issued);
    }

    #[test]
    fn receipts_are_capped_at_the_ordered_quantity_and_drive_status() {
        let v = approved_vendor();
        let mut po = order();
        po.submit(&v).unwrap();
        po.approve("pd", &Money::new(50_000.0, "NZD")).unwrap();
        po.issue(&v).unwrap();
        assert!(matches!(
            po.receive(0, 41.0),
            Err(ProcurementError::OverReceipt { line: 0, .. })
        ));
        po.receive(0, 40.0).unwrap();
        assert_eq!(po.status, PoStatus::PartiallyReceived);
        po.receive(1, 100.0).unwrap();
        assert_eq!(po.status, PoStatus::Received);
        assert!(po.receive(0, 1.0).is_err());
        po.close().unwrap();
        assert_eq!(po.status, PoStatus::Closed);
    }

    #[test]
    fn cancel_is_allowed_only_before_any_receipt() {
        let v = approved_vendor();
        let mut po = order();
        po.submit(&v).unwrap();
        po.cancel().unwrap();
        assert_eq!(po.status, PoStatus::Cancelled);

        let mut po = order();
        po.submit(&v).unwrap();
        po.approve("pd", &Money::new(50_000.0, "NZD")).unwrap();
        po.issue(&v).unwrap();
        po.receive(0, 1.0).unwrap();
        assert!(po.cancel().is_err());
    }

    #[test]
    fn empty_orders_and_bad_lines_are_refused() {
        let v = approved_vendor();
        let mut empty = PurchaseOrder::new(
            PurchaseOrderId::from_uuid(Uuid::from_u128(10)),
            "PO-empty",
            vendor_id(),
        );
        assert!(matches!(
            empty.submit(&v),
            Err(ProcurementError::Invalid(_))
        ));
        let mut po = order();
        assert!(po
            .add_line(PoLine {
                description: "bad".into(),
                cost_code: None,
                unit: "each".into(),
                quantity: 0.0,
                unit_price: Money::new(1.0, "NZD"),
                received: 0.0,
            })
            .is_err());
    }
}
