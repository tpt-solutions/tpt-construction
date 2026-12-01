// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Insurance tracking: check a subcontractor's policies against the cover a
//! contract requires.
//!
//! Each requirement names a coverage kind and a minimum limit. A policy of that kind
//! satisfies it when it is in date for the whole window the check looks ahead, and
//! its limit is at least the minimum. [`check_compliance`] reports every gap it
//! finds, so the report can be sent back to the subcontractor as a list.

use serde::{Deserialize, Serialize};
use tpt_c_cost::Money;
use tpt_c_schedule::NaiveDate;

use crate::prequal::days_between;

/// Kinds of cover a contract can require.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CoverageKind {
    /// Public and products liability.
    GeneralLiability,
    /// Workers' compensation or employers' liability.
    WorkersCompensation,
    /// Motor vehicle liability.
    MotorVehicle,
    /// Excess or umbrella cover above the primary policies.
    Umbrella,
    /// Professional indemnity, for design or advisory work.
    ProfessionalIndemnity,
}

/// A policy the subcontractor holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    /// What the policy covers.
    pub kind: CoverageKind,
    /// The insurer's name.
    pub insurer: String,
    /// Policy number, for the audit trail.
    pub policy_number: String,
    /// Limit of indemnity.
    pub limit: Money,
    /// Last day of cover.
    pub expires: NaiveDate,
}

/// A minimum the contract requires.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoverageRequirement {
    /// Kind of cover required.
    pub kind: CoverageKind,
    /// Smallest acceptable limit, in the contract's currency.
    pub min_limit: Money,
}

/// One problem found by [`check_compliance`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ComplianceGap {
    /// No policy of this kind is on file.
    Missing {
        /// The kind of cover required.
        kind: CoverageKind,
    },
    /// A policy has lapsed by the check date.
    Expired {
        /// The kind of cover required.
        kind: CoverageKind,
        /// The date the policy ended.
        expired: NaiveDate,
    },
    /// A policy ends within the warning window.
    ExpiringSoon {
        /// The kind of cover required.
        kind: CoverageKind,
        /// The date the policy ends.
        expires: NaiveDate,
        /// Days from the check date to expiry.
        days: i64,
    },
    /// The best policy of this kind is below the required limit.
    Underinsured {
        /// The kind of cover required.
        kind: CoverageKind,
        /// Largest limit held, in micro-units.
        held_micros: i64,
        /// Minimum required, in micro-units.
        required_micros: i64,
    },
}

/// Check policies against requirements on `today`, warning `warn_days` ahead.
///
/// For each requirement, the policies of that kind are considered together. A gap
/// is reported only once, at the most serious level that applies. Missing cover
/// wins over expired, expired over expiring, and underinsured is checked last
/// against in-date policies.
///
/// # Errors
///
/// Returns [`crate::SubError::CurrencyMismatch`] if a policy limit and its
/// requirement use different currencies.
pub fn check_compliance(
    policies: &[Policy],
    requirements: &[CoverageRequirement],
    today: NaiveDate,
    warn_days: i64,
) -> Result<Vec<ComplianceGap>, crate::SubError> {
    let mut gaps = Vec::new();
    for req in requirements {
        let of_kind: Vec<&Policy> = policies.iter().filter(|p| p.kind == req.kind).collect();
        if of_kind.is_empty() {
            gaps.push(ComplianceGap::Missing { kind: req.kind });
            continue;
        }
        let in_date: Vec<&Policy> = of_kind
            .iter()
            .copied()
            .filter(|p| p.expires >= today)
            .collect();
        if in_date.is_empty() {
            let latest = of_kind.iter().map(|p| p.expires).max().unwrap_or(today);
            gaps.push(ComplianceGap::Expired {
                kind: req.kind,
                expired: latest,
            });
            continue;
        }
        let soonest = in_date.iter().map(|p| p.expires).min().unwrap_or(today);
        let days = days_between(today, soonest);
        if days <= warn_days {
            gaps.push(ComplianceGap::ExpiringSoon {
                kind: req.kind,
                expires: soonest,
                days,
            });
        }
        let mut best: Option<i64> = None;
        for p in &in_date {
            crate::same_currency(&p.limit, &req.min_limit)?;
            best = Some(best.map_or(p.limit.micros(), |b| b.max(p.limit.micros())));
        }
        let held = best.unwrap_or(0);
        if held < req.min_limit.micros() {
            gaps.push(ComplianceGap::Underinsured {
                kind: req.kind,
                held_micros: held,
                required_micros: req.min_limit.micros(),
            });
        }
    }
    Ok(gaps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate {
            year: y,
            month: m,
            day: d,
        }
    }

    fn policy(kind: CoverageKind, limit: f64, expires: NaiveDate) -> Policy {
        Policy {
            kind,
            insurer: "Example Insurance".into(),
            policy_number: "GL-001".into(),
            limit: Money::new(limit, "NZD"),
            expires,
        }
    }

    fn req(kind: CoverageKind, min: f64) -> CoverageRequirement {
        CoverageRequirement {
            kind,
            min_limit: Money::new(min, "NZD"),
        }
    }

    #[test]
    fn compliant_cover_produces_no_gaps() {
        let today = date(2026, 12, 1);
        let policies = [policy(
            CoverageKind::GeneralLiability,
            5_000_000.0,
            date(2027, 12, 1),
        )];
        let gaps = check_compliance(
            &policies,
            &[req(CoverageKind::GeneralLiability, 5_000_000.0)],
            today,
            60,
        )
        .unwrap();
        assert!(gaps.is_empty(), "{gaps:?}");
    }

    #[test]
    fn missing_expired_expiring_and_underinsured_are_each_reported() {
        let today = date(2026, 12, 1);
        let policies = [
            policy(
                CoverageKind::GeneralLiability,
                2_000_000.0,
                date(2027, 1, 15),
            ),
            policy(CoverageKind::MotorVehicle, 1_000_000.0, date(2026, 6, 30)),
        ];
        let requirements = [
            req(CoverageKind::GeneralLiability, 5_000_000.0),
            req(CoverageKind::MotorVehicle, 1_000_000.0),
            req(CoverageKind::Umbrella, 2_000_000.0),
        ];
        let gaps = check_compliance(&policies, &requirements, today, 60).unwrap();
        assert!(gaps.contains(&ComplianceGap::Missing {
            kind: CoverageKind::Umbrella
        }));
        assert!(gaps.contains(&ComplianceGap::Expired {
            kind: CoverageKind::MotorVehicle,
            expired: date(2026, 6, 30),
        }));
        assert!(gaps.iter().any(|g| matches!(
            g,
            ComplianceGap::ExpiringSoon { kind: CoverageKind::GeneralLiability, days, .. } if *days == 45
        )));
        assert!(gaps.contains(&ComplianceGap::Underinsured {
            kind: CoverageKind::GeneralLiability,
            held_micros: 2_000_000 * 1_000_000,
            required_micros: 5_000_000 * 1_000_000,
        }));
    }

    #[test]
    fn a_currency_mismatch_is_an_error_not_a_silent_pass() {
        let today = date(2026, 12, 1);
        let policies = [policy(
            CoverageKind::GeneralLiability,
            5.0,
            date(2027, 12, 1),
        )];
        let requirement = CoverageRequirement {
            kind: CoverageKind::GeneralLiability,
            min_limit: Money::new(1.0, "AUD"),
        };
        assert!(matches!(
            check_compliance(&policies, &[requirement], today, 60),
            Err(crate::SubError::CurrencyMismatch { .. })
        ));
    }
}
