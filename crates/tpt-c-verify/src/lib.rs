// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A constraint engine over the neutral model, for compliance checks.
//!
//! This is a predicate engine, not a theorem prover. A [`RuleSet`] has versioned
//! metadata and a list of [`Rule`]s. Each rule applies to some elements, and for each
//! element it returns a [`Outcome`]: pass, fail with a reason, or not applicable.
//! [`verify`] runs a rule set over a project and returns a [`ComplianceReport`] with
//! every result and a summary.
//!
//! Rule sets can also be written as JSON data, see [`declarative`]. The crate ships
//! declarative [`Constraint`]s (minimum or maximum quantity, required
//! property, required material) and takes closures for anything else. **It ships no
//! regulatory rule content.** A rule set for a code such as NZBC clause E2 or F6 has to
//! be written from the clause text and reviewed by someone qualified to do so.
//!
//! Every report carries the rule-set id and version, so an outcome can be tied to the
//! exact rules that produced it.

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod declarative;

use tpt_c_core::ElementId;
use tpt_c_model::{Element, Project, PropertyValue};

/// Errors from building or running rule sets.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum VerifyError {
    /// A rule set was built without an id or version.
    #[error("a rule set needs a non-empty id and version")]
    MissingMetadata,
    /// Two rules in one set share an id.
    #[error("rule `{0}` appears twice in the set")]
    DuplicateRule(String),
    /// A constraint value is not finite.
    #[error("constraint value for `{0}` is not finite")]
    NonFiniteLimit(String),
}

/// Versioned metadata for a rule set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RuleSetMeta {
    /// Identifier, for example `nz-building-code-e2`.
    pub id: String,
    /// Version of the rule content. Bump it whenever a rule changes.
    pub version: String,
    /// Title for reports.
    pub title: String,
    /// Source reference for the rules, for example a clause number and edition. Left
    /// as `not yet confirmed` until someone has checked it.
    pub source: String,
}

/// The result of one rule on one element.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Outcome {
    /// The element meets the rule.
    Pass,
    /// The element does not meet the rule, with the reason.
    Fail {
        /// Why it failed.
        reason: String,
    },
    /// The rule does not apply to this element.
    NotApplicable,
}

/// A declarative check on one element.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Constraint {
    /// The named quantity is at least `min`, in canonical units.
    MinQuantity {
        /// Quantity name, as in the element's quantity sets.
        name: String,
        /// Smallest acceptable value.
        min: f64,
    },
    /// The named quantity is at most `max`, in canonical units.
    MaxQuantity {
        /// Quantity name.
        name: String,
        /// Largest acceptable value.
        max: f64,
    },
    /// A property with this name exists in some property set.
    RequiredProperty {
        /// Property name.
        name: String,
    },
    /// The element has at least one material layer with a non-empty name.
    RequiredMaterial,
}

impl Constraint {
    fn check(&self, e: &Element) -> Outcome {
        match self {
            Constraint::MinQuantity { name, min } => match quantity(e, name) {
                Some(v) if v >= *min => Outcome::Pass,
                Some(v) => Outcome::Fail {
                    reason: format!("{name} is {v:.3}, below the minimum {min:.3}"),
                },
                None => Outcome::Fail {
                    reason: format!("{name} is not recorded"),
                },
            },
            Constraint::MaxQuantity { name, max } => match quantity(e, name) {
                Some(v) if v <= *max => Outcome::Pass,
                Some(v) => Outcome::Fail {
                    reason: format!("{name} is {v:.3}, above the maximum {max:.3}"),
                },
                None => Outcome::Fail {
                    reason: format!("{name} is not recorded"),
                },
            },
            Constraint::RequiredProperty { name } => {
                let found = e
                    .property_sets
                    .iter()
                    .flat_map(|s| s.properties.iter())
                    .any(|p| {
                        &p.name == name
                            && !matches!(p.value, PropertyValue::Text(ref t) if t.trim().is_empty())
                    });
                if found {
                    Outcome::Pass
                } else {
                    Outcome::Fail {
                        reason: format!("property `{name}` is missing"),
                    }
                }
            }
            Constraint::RequiredMaterial => {
                if e.material_layers
                    .iter()
                    .any(|l| !l.material.trim().is_empty())
                {
                    Outcome::Pass
                } else {
                    Outcome::Fail {
                        reason: "no material is recorded".into(),
                    }
                }
            }
        }
    }

    fn validate(&self) -> Result<(), VerifyError> {
        match self {
            Constraint::MinQuantity { name, min } if !min.is_finite() => {
                Err(VerifyError::NonFiniteLimit(name.clone()))
            }
            Constraint::MaxQuantity { name, max } if !max.is_finite() => {
                Err(VerifyError::NonFiniteLimit(name.clone()))
            }
            _ => Ok(()),
        }
    }
}

fn quantity(e: &Element, name: &str) -> Option<f64> {
    e.quantity_sets
        .iter()
        .flat_map(|s| s.quantities.iter())
        .find(|q| q.name == name)
        .map(|q| q.quantity.base_value())
}

type Predicate = Box<dyn Fn(&Element) -> bool>;
type Check = Box<dyn Fn(&Element) -> Outcome>;

/// One rule: an id, a title, the elements it applies to, and its check.
pub struct Rule {
    /// Stable identifier within the set.
    pub id: String,
    /// Human-readable statement of the rule.
    pub title: String,
    applies: Predicate,
    check: Check,
}

impl Rule {
    /// A rule built from a declarative constraint. It applies to every element whose
    /// category is `category`, or to every element if `category` is `None`.
    ///
    /// # Errors
    ///
    /// Returns [`VerifyError::NonFiniteLimit`] for a non-finite limit.
    pub fn constraint(
        id: impl Into<String>,
        title: impl Into<String>,
        category: Option<&str>,
        constraint: Constraint,
    ) -> Result<Self, VerifyError> {
        constraint.validate()?;
        let category = category.map(str::to_string);
        let applies: Predicate =
            Box::new(move |e: &Element| category.as_deref().is_none_or(|c| e.category == c));
        let check: Check = Box::new(move |e: &Element| constraint.check(e));
        Ok(Rule {
            id: id.into(),
            title: title.into(),
            applies,
            check,
        })
    }

    /// A rule built from closures. `applies` says whether the rule covers an element,
    /// and `check` gives the outcome for elements it covers.
    pub fn custom(
        id: impl Into<String>,
        title: impl Into<String>,
        applies: impl Fn(&Element) -> bool + 'static,
        check: impl Fn(&Element) -> Outcome + 'static,
    ) -> Self {
        Rule {
            id: id.into(),
            title: title.into(),
            applies: Box::new(applies),
            check: Box::new(check),
        }
    }
}

/// A versioned set of rules.
pub struct RuleSet {
    meta: RuleSetMeta,
    rules: Vec<Rule>,
}

impl RuleSet {
    /// A rule set with metadata and no rules yet.
    ///
    /// # Errors
    ///
    /// Returns [`VerifyError::MissingMetadata`] if the id or version is empty.
    pub fn new(meta: RuleSetMeta) -> Result<Self, VerifyError> {
        if meta.id.trim().is_empty() || meta.version.trim().is_empty() {
            return Err(VerifyError::MissingMetadata);
        }
        Ok(RuleSet {
            meta,
            rules: Vec::new(),
        })
    }

    /// Metadata of the set.
    pub fn meta(&self) -> &RuleSetMeta {
        &self.meta
    }

    /// Add a rule.
    ///
    /// # Errors
    ///
    /// Returns [`VerifyError::DuplicateRule`] if a rule with the same id is present.
    pub fn add(&mut self, rule: Rule) -> Result<(), VerifyError> {
        if self.rules.iter().any(|r| r.id == rule.id) {
            return Err(VerifyError::DuplicateRule(rule.id));
        }
        self.rules.push(rule);
        Ok(())
    }

    /// Number of rules.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether the set has no rules.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

/// One result: a rule applied to an element.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CheckResult {
    /// The element checked.
    pub element: ElementId,
    /// The rule that produced the result.
    pub rule_id: String,
    /// The outcome. `NotApplicable` results are not listed.
    pub outcome: Outcome,
}

/// The full result of running a rule set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ComplianceReport {
    /// Id of the rule set that was run.
    pub rule_set_id: String,
    /// Version of the rule set that was run. This is the audit link.
    pub rule_set_version: String,
    /// Source reference of the rule set, as it was written.
    pub source: String,
    /// Results, for every applicable rule and element, in element order.
    pub results: Vec<CheckResult>,
    /// Count of passing results.
    pub passed: usize,
    /// Count of failing results.
    pub failed: usize,
}

impl ComplianceReport {
    /// True when no result failed.
    pub fn is_compliant(&self) -> bool {
        self.failed == 0
    }

    /// The failing results.
    pub fn failures(&self) -> impl Iterator<Item = &CheckResult> {
        self.results
            .iter()
            .filter(|r| matches!(r.outcome, Outcome::Fail { .. }))
    }
}

/// Run a rule set over every element of a project.
pub fn verify(project: &Project, set: &RuleSet) -> ComplianceReport {
    let mut results = Vec::new();
    let (mut passed, mut failed) = (0usize, 0usize);
    for element in &project.elements {
        for rule in &set.rules {
            if !(rule.applies)(element) {
                continue;
            }
            let outcome = (rule.check)(element);
            match outcome {
                Outcome::Pass => passed += 1,
                Outcome::Fail { .. } => failed += 1,
                Outcome::NotApplicable => continue,
            }
            results.push(CheckResult {
                element: element.id,
                rule_id: rule.id.clone(),
                outcome,
            });
        }
    }
    ComplianceReport {
        rule_set_id: set.meta.id.clone(),
        rule_set_version: set.meta.version.clone(),
        source: set.meta.source.clone(),
        results,
        passed,
        failed,
    }
}

/// The audit event for a compliance report, carrying the rule-set id and version.
pub fn compliance_event(report: &ComplianceReport) -> tpt_c_events::DomainEvent {
    tpt_c_events::DomainEvent::ComplianceChecked {
        rule_set_id: report.rule_set_id.clone(),
        rule_set_version: report.rule_set_version.clone(),
        passed: report.passed as u64,
        failed: report.failed as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_core::ProjectId;
    use tpt_c_model::{MaterialLayer, NamedQuantity, Property, PropertySet, Quantity, QuantitySet};
    use tpt_c_units::{Area, Length};
    use uuid::Uuid;

    fn eid(n: u128) -> ElementId {
        ElementId::from_uuid(Uuid::from_u128(n))
    }

    fn wall(n: u128, area: f64, material: Option<&str>, with_fire_rating: bool) -> Element {
        Element {
            id: eid(n),
            name: format!("Wall {n}"),
            category: "Wall".into(),
            storey_id: None,
            material_layers: material
                .map(|m| {
                    vec![MaterialLayer {
                        material: m.into(),
                        thickness: Length::from_meters(0.2),
                    }]
                })
                .unwrap_or_default(),
            property_sets: if with_fire_rating {
                vec![PropertySet {
                    name: "Pset_WallCommon".into(),
                    properties: vec![Property {
                        name: "FireRating".into(),
                        value: PropertyValue::Text("FRL 60/60/60".into()),
                    }],
                }]
            } else {
                Vec::new()
            },
            quantity_sets: vec![QuantitySet {
                name: "Qto".into(),
                quantities: vec![NamedQuantity {
                    name: "NetArea".into(),
                    quantity: Quantity::Area(Area::from_square_meters(area)),
                }],
            }],
            classification: None,
            external_id: None,
        }
    }

    fn project() -> Project {
        let mut p = Project::new(ProjectId::nil(), "Test");
        p.add_element(wall(1, 12.0, Some("Concrete C25"), true));
        p.add_element(wall(2, 3.0, Some("Block"), false));
        p.add_element(wall(3, 9.0, None, false));
        p
    }

    fn meta() -> RuleSetMeta {
        RuleSetMeta {
            id: "test-set".into(),
            version: "0.1.0".into(),
            title: "Test set".into(),
            source: "not yet confirmed".into(),
        }
    }

    #[test]
    fn declarative_constraints_pass_and_fail_with_reasons() {
        let mut set = RuleSet::new(meta()).unwrap();
        set.add(
            Rule::constraint(
                "R1",
                "Walls have at least 5 m² net area",
                Some("Wall"),
                Constraint::MinQuantity {
                    name: "NetArea".into(),
                    min: 5.0,
                },
            )
            .unwrap(),
        )
        .unwrap();
        set.add(
            Rule::constraint(
                "R2",
                "Walls record a material",
                Some("Wall"),
                Constraint::RequiredMaterial,
            )
            .unwrap(),
        )
        .unwrap();
        let report = verify(&project(), &set);
        // R1: wall 12 passes, wall 3 fails, wall 9 passes. R2: wall 3 has no material,
        // so it fails; the other two pass.
        assert_eq!(report.passed, 4);
        assert_eq!(report.failed, 2);
        assert!(!report.is_compliant());
        let reasons: Vec<&str> = report
            .failures()
            .filter_map(|r| match &r.outcome {
                Outcome::Fail { reason } => Some(reason.as_str()),
                _ => None,
            })
            .collect();
        assert!(reasons.iter().any(|r| r.contains("below the minimum")));
        assert!(reasons.iter().any(|r| r.contains("no material")));
    }

    #[test]
    fn required_property_is_looked_up_across_property_sets() {
        let mut set = RuleSet::new(meta()).unwrap();
        set.add(
            Rule::constraint(
                "R3",
                "Fire rating recorded",
                None,
                Constraint::RequiredProperty {
                    name: "FireRating".into(),
                },
            )
            .unwrap(),
        )
        .unwrap();
        let report = verify(&project(), &set);
        assert_eq!((report.passed, report.failed), (1, 2));
    }

    #[test]
    fn the_report_carries_the_rule_set_version_for_audit() {
        let mut set = RuleSet::new(meta()).unwrap();
        set.add(Rule::custom(
            "R4",
            "Always applies",
            |_| true,
            |_| Outcome::Pass,
        ))
        .unwrap();
        let report = verify(&project(), &set);
        assert_eq!(report.rule_set_id, "test-set");
        assert_eq!(report.rule_set_version, "0.1.0");
        assert_eq!(report.source, "not yet confirmed");
        assert!(report.is_compliant());
    }

    #[test]
    fn the_audit_event_carries_the_rule_set_version() {
        let mut set = RuleSet::new(meta()).unwrap();
        set.add(Rule::custom(
            "R5",
            "Never passes",
            |_| true,
            |_| Outcome::Fail {
                reason: "no".into(),
            },
        ))
        .unwrap();
        let report = verify(&project(), &set);
        match compliance_event(&report) {
            tpt_c_events::DomainEvent::ComplianceChecked {
                rule_set_version,
                failed,
                ..
            } => {
                assert_eq!(rule_set_version, "0.1.0");
                assert_eq!(failed, 3);
            }
            other => panic!("unexpected event {other:?}"),
        }
    }

    #[test]
    fn metadata_duplicates_and_non_finite_limits_are_refused() {
        assert_eq!(
            RuleSet::new(RuleSetMeta {
                version: " ".into(),
                ..meta()
            })
            .err(),
            Some(VerifyError::MissingMetadata)
        );
        let mut set = RuleSet::new(meta()).unwrap();
        set.add(Rule::custom("R", "a", |_| true, |_| Outcome::Pass))
            .unwrap();
        assert_eq!(
            set.add(Rule::custom("R", "b", |_| true, |_| Outcome::Pass)),
            Err(VerifyError::DuplicateRule("R".into()))
        );
        assert!(matches!(
            Rule::constraint(
                "X",
                "x",
                None,
                Constraint::MaxQuantity {
                    name: "NetArea".into(),
                    max: f64::NAN,
                },
            ),
            Err(VerifyError::NonFiniteLimit(_))
        ));
    }
}
