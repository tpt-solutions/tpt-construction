// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Subcontractor prequalification.
//!
//! A [`PrequalRecord`] holds the answers to a checklist. Required criteria that
//! fail reject the subcontractor. Optional criteria that fail make the result
//! conditional. So do a missing or over-limit safety rating, and an expiry within
//! the warning window. An expired record is rejected until it is renewed.

use serde::{Deserialize, Serialize};
use tpt_c_core::SubcontractorId;
use tpt_c_schedule::NaiveDate;

/// One checklist item and its answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Criterion {
    /// What is being checked, for example `Current trade licence`.
    pub name: String,
    /// Whether failing this item rejects the subcontractor.
    pub required: bool,
    /// Whether the subcontractor met it.
    pub passed: bool,
    /// Evidence reference or note, such as a certificate number.
    pub evidence: Option<String>,
}

/// A prequalification record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrequalRecord {
    /// The subcontractor assessed.
    pub subcontractor: SubcontractorId,
    /// Trading name.
    pub name: String,
    /// Trade, for example `Formwork`.
    pub trade: String,
    /// Checklist answers.
    pub criteria: Vec<Criterion>,
    /// Experience modification rate or equivalent safety rating, if held.
    pub safety_rating: Option<f64>,
    /// Highest safety rating accepted. Above it the record is rejected. A
    /// missing rating makes the result conditional.
    pub max_safety_rating: Option<f64>,
    /// Date the prequalification lapses.
    pub valid_until: NaiveDate,
}

/// The outcome of [`PrequalRecord::evaluate`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PrequalDecision {
    /// Every check passed and the record is current.
    Qualified,
    /// Usable, with the listed conditions to resolve.
    Conditional {
        /// What needs attention.
        reasons: Vec<String>,
    },
    /// Not to be engaged until the listed reasons are resolved.
    Rejected {
        /// Why the subcontractor is rejected.
        reasons: Vec<String>,
    },
}

impl PrequalRecord {
    /// Assess the record on `today`, warning `warn_days` ahead of expiry.
    pub fn evaluate(&self, today: NaiveDate, warn_days: i64) -> PrequalDecision {
        let mut rejected = Vec::new();
        let mut conditional = Vec::new();

        for c in &self.criteria {
            if !c.passed {
                if c.required {
                    rejected.push(format!("required criterion not met: {}", c.name));
                } else {
                    conditional.push(format!("optional criterion not met: {}", c.name));
                }
            }
        }

        if today > self.valid_until {
            rejected.push(format!(
                "prequalification expired on {}; renew before engaging",
                self.valid_until
            ));
        } else if days_between(today, self.valid_until) <= warn_days {
            conditional.push(format!(
                "prequalification expires on {}; renew soon",
                self.valid_until
            ));
        }

        match (self.safety_rating, self.max_safety_rating) {
            (Some(rating), Some(max)) if rating > max => rejected.push(format!(
                "safety rating {rating:.2} is above the maximum {max:.2}"
            )),
            (None, Some(_)) => conditional.push("no safety rating on file".to_string()),
            _ => {}
        }

        if !rejected.is_empty() {
            PrequalDecision::Rejected { reasons: rejected }
        } else if !conditional.is_empty() {
            PrequalDecision::Conditional {
                reasons: conditional,
            }
        } else {
            PrequalDecision::Qualified
        }
    }
}

/// Whole days from `from` to `to` (negative if `to` is earlier).
pub(crate) fn days_between(from: NaiveDate, to: NaiveDate) -> i64 {
    to.to_ordinal() - from.to_ordinal()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_core::SubcontractorId;
    use uuid::Uuid;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate {
            year: y,
            month: m,
            day: d,
        }
    }

    fn record() -> PrequalRecord {
        PrequalRecord {
            subcontractor: SubcontractorId::from_uuid(Uuid::from_u128(7)),
            name: "Formwork Ltd".into(),
            trade: "Formwork".into(),
            criteria: vec![
                Criterion {
                    name: "Current trade licence".into(),
                    required: true,
                    passed: true,
                    evidence: Some("LIC-1042".into()),
                },
                Criterion {
                    name: "Method statements on file".into(),
                    required: false,
                    passed: true,
                    evidence: None,
                },
            ],
            safety_rating: Some(0.9),
            max_safety_rating: Some(1.0),
            valid_until: date(2027, 6, 30),
        }
    }

    #[test]
    fn a_clean_record_qualifies() {
        assert_eq!(
            record().evaluate(date(2026, 12, 1), 60),
            PrequalDecision::Qualified
        );
    }

    #[test]
    fn a_failed_required_criterion_rejects() {
        let mut r = record();
        r.criteria[0].passed = false;
        match r.evaluate(date(2026, 12, 1), 60) {
            PrequalDecision::Rejected { reasons } => {
                assert!(reasons[0].contains("Current trade licence"));
            }
            other => panic!("expected rejection, got {other:?}"),
        }
    }

    #[test]
    fn a_failed_optional_criterion_is_conditional() {
        let mut r = record();
        r.criteria[1].passed = false;
        assert!(matches!(
            r.evaluate(date(2026, 12, 1), 60),
            PrequalDecision::Conditional { .. }
        ));
    }

    #[test]
    fn expiry_warns_inside_the_window_and_rejects_after() {
        let r = record();
        // 60 days before expiry at 30 June 2027 is 1 May 2027: inside a 60-day window.
        assert!(matches!(
            r.evaluate(date(2027, 5, 1), 60),
            PrequalDecision::Conditional { .. }
        ));
        assert!(matches!(
            r.evaluate(date(2027, 7, 1), 60),
            PrequalDecision::Rejected { .. }
        ));
    }

    #[test]
    fn safety_rating_above_the_maximum_rejects_and_missing_warns() {
        let mut r = record();
        r.safety_rating = Some(1.4);
        match r.evaluate(date(2026, 12, 1), 60) {
            PrequalDecision::Rejected { reasons } => assert!(reasons[0].contains("1.40")),
            other => panic!("expected rejection, got {other:?}"),
        }
        r.safety_rating = None;
        assert!(matches!(
            r.evaluate(date(2026, 12, 1), 60),
            PrequalDecision::Conditional { .. }
        ));
    }
}
