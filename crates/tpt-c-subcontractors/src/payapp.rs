// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Subcontractor progress claims and sub-tier payment.
//!
//! [`SubcontractPayApp`] is the subcontractor's claim for a period. Earned value is
//! work in place plus stored materials. Retention is held on the earned value. The
//! amount due is the net earned value less what has already been certified.
//!
//! [`pay_when_paid`] handles a subcontractor that engages its own subcontractors
//! (sub-tier work). Under pay-when-paid, the sub-tier is paid only as the head
//! subcontractor is paid for that work. A claim can exceed what has been received,
//! and the excess is withheld until it is paid.

use tpt_c_cost::Money;

use crate::{same_currency, SubError};

/// A subcontractor's progress claim, cumulative to date.
#[derive(Clone, Debug, PartialEq)]
pub struct SubcontractPayApp {
    /// Period number, for reference.
    pub period: u32,
    /// The subcontract sum.
    pub subcontract_value: Money,
    /// Work in place to date, at the agreed values.
    pub completed_to_date: Money,
    /// Materials delivered and stored, not yet installed.
    pub stored_materials: Money,
    /// Retention rate on earned value, between 0 and 1, for example `0.05`.
    pub retention_rate: f64,
    /// Net amount (after retention) certified in earlier periods.
    pub previously_certified: Money,
}

/// The computed claim.
#[derive(Clone, Debug, PartialEq)]
pub struct PayAppResult {
    /// Work in place plus stored materials.
    pub earned: Money,
    /// Retention held on the earned value.
    pub retention: Money,
    /// Earned value less retention.
    pub net_earned: Money,
    /// Net earned value less previously certified amounts: the amount payable now.
    pub amount_due: Money,
}

impl SubcontractPayApp {
    /// Compute the claim.
    ///
    /// # Errors
    ///
    /// Returns [`SubError::Invalid`] if the retention rate is outside `0..=1`, if
    /// earned value exceeds the subcontract sum, or if earlier certificates exceed
    /// the net earned value. Returns [`SubError::CurrencyMismatch`] for mixed
    /// currencies.
    pub fn compute(&self) -> Result<PayAppResult, SubError> {
        if !(0.0..=1.0).contains(&self.retention_rate) {
            return Err(SubError::Invalid(format!(
                "retention rate {} is outside 0..=1",
                self.retention_rate
            )));
        }
        for other in [
            &self.completed_to_date,
            &self.stored_materials,
            &self.previously_certified,
        ] {
            same_currency(&self.subcontract_value, other)?;
        }
        let earned = self
            .completed_to_date
            .checked_add(self.stored_materials.clone())
            .map_err(|e| SubError::Invalid(e.to_string()))?;
        if earned.micros() > self.subcontract_value.micros() {
            return Err(SubError::Invalid(format!(
                "earned value {} exceeds the subcontract sum {}",
                earned.amount(),
                self.subcontract_value.amount()
            )));
        }
        let retention = earned.scaled(self.retention_rate);
        let net_earned = earned
            .checked_sub(retention.clone())
            .map_err(|e| SubError::Invalid(e.to_string()))?;
        if self.previously_certified.micros() > net_earned.micros() {
            return Err(SubError::Invalid(
                "previously certified amounts exceed the net earned value".into(),
            ));
        }
        let amount_due = net_earned
            .checked_sub(self.previously_certified.clone())
            .map_err(|e| SubError::Invalid(e.to_string()))?;
        Ok(PayAppResult {
            earned,
            retention,
            net_earned,
            amount_due,
        })
    }
}

/// The outcome of [`pay_when_paid`].
#[derive(Clone, Debug, PartialEq)]
pub struct PayWhenPaid {
    /// Amount the sub-tier can be paid now.
    pub payable: Money,
    /// Outstanding claim held back until the head subcontractor is paid for it.
    pub withheld: Money,
}

/// A sub-tier claim under pay-when-paid.
#[derive(Clone, Debug, PartialEq)]
pub struct SubtierClaim {
    /// Name of the sub-tier subcontractor, for the report.
    pub subtier: String,
    /// Cumulative amount the sub-tier claims for its work.
    pub claimed_to_date: Money,
    /// Cumulative amount the head subcontractor has been paid for that work.
    pub received_for_subtier_to_date: Money,
    /// Cumulative amount already paid to the sub-tier.
    pub paid_to_date: Money,
}

/// Apply pay-when-paid to a sub-tier claim.
///
/// The payable amount is the outstanding claim, limited to the outstanding amount
/// received from the customer, and never negative. The remainder is withheld until
/// the head subcontractor is paid for it.
///
/// # Errors
///
/// Returns [`SubError::CurrencyMismatch`] if the amounts have different currencies.
pub fn pay_when_paid(claim: &SubtierClaim) -> Result<PayWhenPaid, SubError> {
    same_currency(&claim.claimed_to_date, &claim.received_for_subtier_to_date)?;
    same_currency(&claim.claimed_to_date, &claim.paid_to_date)?;
    let zero = Money::zero(claim.claimed_to_date.currency());
    let outstanding_claim = claim
        .claimed_to_date
        .checked_sub(claim.paid_to_date.clone())
        .unwrap_or_else(|_| zero.clone())
        .micros()
        .max(0);
    let outstanding_received = claim
        .received_for_subtier_to_date
        .checked_sub(claim.paid_to_date.clone())
        .unwrap_or_else(|_| zero.clone())
        .micros()
        .max(0);
    let currency = claim.claimed_to_date.currency();
    let payable = outstanding_claim.min(outstanding_received);
    Ok(PayWhenPaid {
        payable: Money::from_micros(payable, currency),
        withheld: Money::from_micros(outstanding_claim - payable, currency),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nzd(v: f64) -> Money {
        Money::new(v, "NZD")
    }

    fn app() -> SubcontractPayApp {
        SubcontractPayApp {
            period: 3,
            subcontract_value: nzd(100_000.0),
            completed_to_date: nzd(40_000.0),
            stored_materials: nzd(10_000.0),
            retention_rate: 0.05,
            previously_certified: nzd(20_000.0),
        }
    }

    #[test]
    fn retention_is_held_on_earned_value_and_deducted_before_certified() {
        let r = app().compute().unwrap();
        assert_eq!(r.earned, nzd(50_000.0));
        assert_eq!(r.retention, nzd(2_500.0));
        assert_eq!(r.net_earned, nzd(47_500.0));
        assert_eq!(r.amount_due, nzd(27_500.0));
    }

    #[test]
    fn invalid_claims_are_refused() {
        let mut over = app();
        over.completed_to_date = nzd(95_000.0);
        assert!(matches!(over.compute(), Err(SubError::Invalid(_))));

        let mut bad_rate = app();
        bad_rate.retention_rate = 1.5;
        assert!(matches!(bad_rate.compute(), Err(SubError::Invalid(_))));

        let mut over_certified = app();
        over_certified.previously_certified = nzd(48_000.0);
        assert!(matches!(
            over_certified.compute(),
            Err(SubError::Invalid(_))
        ));

        let mut wrong_currency = app();
        wrong_currency.stored_materials = Money::new(1.0, "AUD");
        assert!(matches!(
            wrong_currency.compute(),
            Err(SubError::CurrencyMismatch { .. })
        ));
    }

    #[test]
    fn pay_when_paid_limits_payment_to_what_the_head_received() {
        // Claimed 12,000; the head has received 9,000 for this work; nothing paid yet.
        let claim = SubtierClaim {
            subtier: "Steel Fixers Ltd".into(),
            claimed_to_date: nzd(12_000.0),
            received_for_subtier_to_date: nzd(9_000.0),
            paid_to_date: nzd(0.0),
        };
        let r = pay_when_paid(&claim).unwrap();
        assert_eq!(r.payable, nzd(9_000.0));
        assert_eq!(r.withheld, nzd(3_000.0));
    }

    #[test]
    fn pay_when_paid_never_goes_negative() {
        // Already paid more than the head has received: nothing more is payable.
        let claim = SubtierClaim {
            subtier: "Crane Hire".into(),
            claimed_to_date: nzd(5_000.0),
            received_for_subtier_to_date: nzd(4_000.0),
            paid_to_date: nzd(4_500.0),
        };
        let r = pay_when_paid(&claim).unwrap();
        assert_eq!(r.payable.micros(), 0);
        assert_eq!(r.withheld, nzd(500.0));
    }
}
