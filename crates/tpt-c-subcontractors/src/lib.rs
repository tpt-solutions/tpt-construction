// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Subcontractor management: prequalification, insurance compliance, and
//! sub-tier payment.
//!
//! - [`prequal`]: a checklist of criteria with required and optional items, an
//!   optional safety-rating ceiling, and an expiry date. The result is qualified,
//!   conditional or rejected, with reasons.
//! - [`insurance`]: policies against minimum limits. The result lists missing,
//!   expired, soon-to-expire and under-limit cover.
//! - [`payapp`]: a subcontractor's progress claim with retainage and the amount due
//!   after earlier payments, and sub-tier pay-when-paid, which limits what a
//!   subcontractor passes down to what its own customer has paid.
//!
//! Dates are [`tpt_c_schedule::NaiveDate`]. Money is [`tpt_c_cost::Money`].

use thiserror::Error;

pub mod insurance;
pub mod payapp;
pub mod prequal;

pub use insurance::{check_compliance, ComplianceGap, CoverageKind, CoverageRequirement, Policy};
pub use payapp::{pay_when_paid, SubcontractPayApp, SubtierClaim};
pub use prequal::{Criterion, PrequalDecision, PrequalRecord};

/// Errors raised by subcontractor operations.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum SubError {
    /// Two amounts that must be combined have different currencies.
    #[error("currency mismatch: {lhs} vs {rhs}")]
    CurrencyMismatch {
        /// Left-hand currency.
        lhs: String,
        /// Right-hand currency.
        rhs: String,
    },
    /// A value is outside its valid range, or two values are inconsistent.
    #[error("invalid value: {0}")]
    Invalid(String),
}

pub(crate) fn same_currency(a: &tpt_c_cost::Money, b: &tpt_c_cost::Money) -> Result<(), SubError> {
    if a.currency() == b.currency() {
        Ok(())
    } else {
        Err(SubError::CurrencyMismatch {
            lhs: a.currency().to_string(),
            rhs: b.currency().to_string(),
        })
    }
}
