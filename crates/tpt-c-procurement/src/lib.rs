// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Procurement: vendor status, purchase orders, goods receipting, and three-way
//! invoice matching.
//!
//! - [`Vendor`]: a supplier whose status must be `Approved` before it can receive an
//!   order. Holds and blocks are recorded with a reason.
//! - [`PurchaseOrder`]: lines of quantity and unit price, with a status that moves
//!   from draft to issued, then to received and closed. Approval is limited by
//!   amount. Receipts cannot exceed the ordered quantity.
//! - [`match_invoice`]: three-way match of an invoice against the order and the
//!   receipts. Quantities cannot exceed what was received, and prices must agree
//!   with the order within a tolerance.
//!
//! Money is [`tpt_c_cost::Money`].

use thiserror::Error;

mod matching;
mod order;
mod vendor;

pub use matching::{match_invoice, Invoice, InvoiceLine, MatchIssue, MatchReport};
pub use order::{PoLine, PoStatus, PurchaseOrder};
pub use vendor::{Vendor, VendorStatus};

/// Errors raised by procurement operations.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum ProcurementError {
    /// The operation is not allowed from the current status.
    #[error("cannot {action} a {status} purchase order")]
    InvalidTransition {
        /// What was attempted.
        action: &'static str,
        /// The current status.
        status: &'static str,
    },
    /// The vendor is not approved to receive orders.
    #[error("vendor {0} is not approved")]
    VendorNotApproved(String),
    /// The order total exceeds the approver's limit.
    #[error("total {total} is above the approval limit {limit}")]
    ApprovalLimitExceeded {
        /// The order total.
        total: String,
        /// The approver's limit.
        limit: String,
    },
    /// A receipt would exceed the ordered quantity.
    #[error("line {line}: receipt would exceed the ordered quantity ({ordered})")]
    OverReceipt {
        /// Zero-based line index.
        line: usize,
        /// Quantity ordered on the line.
        ordered: f64,
    },
    /// A line index is out of range.
    #[error("no line {0} on this order")]
    NoSuchLine(usize),
    /// A quantity, price or tolerance is invalid.
    #[error("invalid value: {0}")]
    Invalid(String),
    /// Money amounts have different currencies.
    #[error("currency mismatch: {lhs} vs {rhs}")]
    CurrencyMismatch {
        /// Left-hand currency.
        lhs: String,
        /// Right-hand currency.
        rhs: String,
    },
}

pub(crate) fn same_currency(
    a: &tpt_c_cost::Money,
    b: &tpt_c_cost::Money,
) -> Result<(), ProcurementError> {
    if a.currency() == b.currency() {
        Ok(())
    } else {
        Err(ProcurementError::CurrencyMismatch {
            lhs: a.currency().to_string(),
            rhs: b.currency().to_string(),
        })
    }
}
