// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rule sets as data.
//!
//! A [`DeclarativeRuleSet`] is a JSON document holding the set's metadata and a
//! list of rules, each made of one [`Constraint`]. Because it is data, it can be
//! read from a file by the command line, passed to the browser through wasm, or
//! checked and versioned like any other input. It cannot run code.
//!
//! Example:
//!
//! ```json
//! {
//!   "meta": { "id": "acme/checks", "version": "0.1.0",
//!             "title": "Example checks", "source": "convention" },
//!   "rules": [
//!     { "id": "V-01", "title": "Walls have a volume", "category": "Wall",
//!       "constraint": { "MinQuantity": { "name": "GrossVolume", "min": 0.1 } } }
//!   ]
//! }
//! ```

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Constraint, Rule, RuleSet, RuleSetMeta, VerifyError};

/// Errors from reading a declarative rule set.
#[derive(Debug, Error, PartialEq)]
pub enum DeclarativeError {
    /// The document is not valid JSON for this format, or names an unknown field.
    #[error("rule set JSON: {0}")]
    Json(String),
    /// The rule set itself is invalid.
    #[error(transparent)]
    Verify(#[from] VerifyError),
    /// The rule set declares no self-test samples.
    #[error("rule set has no samples; add at least one self-test")]
    NoSamples,
    /// A sample produced a different number of failing results than it declares.
    #[error("sample `{name}` expected {expected} failing result(s) but got {actual}")]
    SampleFailed {
        /// The sample's name.
        name: String,
        /// Failing results the sample declares.
        expected: usize,
        /// Failing results the rules produced.
        actual: usize,
    },
}

/// A self-test: a small model and the number of failing results it must produce.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RuleSample {
    /// Name for messages.
    pub name: String,
    /// The model to check.
    pub model: tpt_c_model::Project,
    /// Failing results the rules must produce on this model.
    pub expect_failed: usize,
}

/// A rule set as written in a JSON file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeclarativeRuleSet {
    /// Set metadata. Its id, version and source end up in every report.
    pub meta: RuleSetMeta,
    /// The rules, in the order they are run.
    pub rules: Vec<DeclaredRule>,
    /// Self-tests. Installing a rule set requires them to pass.
    #[serde(default)]
    pub samples: Vec<RuleSample>,
}

/// One rule as written in a JSON file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeclaredRule {
    /// Identifier, unique within the set.
    pub id: String,
    /// Human-readable statement of the rule.
    pub title: String,
    /// Element category the rule applies to. Omit it to apply to every element.
    #[serde(default)]
    pub category: Option<String>,
    /// The check made on each applicable element.
    pub constraint: Constraint,
}

impl DeclarativeRuleSet {
    /// Parse a rule set from JSON. Unknown fields are refused, so a misspelt key
    /// fails loudly instead of being ignored.
    ///
    /// # Errors
    ///
    /// Returns [`DeclarativeError::Json`] for malformed input.
    pub fn from_json(text: &str) -> Result<Self, DeclarativeError> {
        serde_json::from_str(text).map_err(|e| DeclarativeError::Json(e.to_string()))
    }

    /// Run the rule set's self-tests. Each sample must produce the number of failing
    /// results it declares. A set with no samples is refused, so every installed rule
    /// set has at least one check of its own behaviour.
    ///
    /// # Errors
    ///
    /// Returns [`DeclarativeError::NoSamples`] when there are none,
    /// [`DeclarativeError::Verify`] when the rules do not build, and
    /// [`DeclarativeError::SampleFailed`] for the first sample that disagrees.
    pub fn check_samples(&self) -> Result<(), DeclarativeError> {
        if self.samples.is_empty() {
            return Err(DeclarativeError::NoSamples);
        }
        let set = self.build()?;
        for sample in &self.samples {
            let report = crate::verify(&sample.model, &set);
            if report.failed != sample.expect_failed {
                return Err(DeclarativeError::SampleFailed {
                    name: sample.name.clone(),
                    expected: sample.expect_failed,
                    actual: report.failed,
                });
            }
        }
        Ok(())
    }

    /// Turn the document into a runnable [`RuleSet`].
    ///
    /// # Errors
    ///
    /// Returns an error for missing metadata, a duplicate rule id, or a
    /// non-finite limit.
    pub fn build(&self) -> Result<RuleSet, DeclarativeError> {
        let mut set = RuleSet::new(self.meta.clone())?;
        for rule in &self.rules {
            let built = Rule::constraint(
                rule.id.clone(),
                rule.title.clone(),
                rule.category.as_deref(),
                rule.constraint.clone(),
            )?;
            set.add(built)?;
        }
        Ok(set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify;
    use tpt_c_core::ProjectId;
    use tpt_c_model::{Element, Project, Quantity, QuantitySet};
    use tpt_c_units::Volume;

    const RULES: &str = r#"{
        "meta": {"id": "acme/checks", "version": "0.1.0", "title": "T", "source": "convention"},
        "rules": [
          {"id": "V-01", "title": "Walls have volume", "category": "Wall",
           "constraint": {"MinQuantity": {"name": "GrossVolume", "min": 0.5}}},
          {"id": "P-01", "title": "Walls are described", "category": "Wall",
           "constraint": {"RequiredProperty": {"name": "LoadBearing"}}}
        ]
    }"#;

    fn wall(volume: f64) -> Element {
        Element::new(tpt_c_core::ElementId::nil(), "W", "Wall").with_quantity_set(
            QuantitySet::new("BaseQuantities").with(
                "GrossVolume",
                Quantity::Volume(Volume::from_cubic_meters(volume)),
            ),
        )
    }

    #[test]
    fn document_builds_a_runnable_set_and_reports_its_version() {
        let set = DeclarativeRuleSet::from_json(RULES)
            .expect("parses")
            .build()
            .expect("builds");
        assert_eq!(set.len(), 2);
        let mut p = Project::new(ProjectId::nil(), "P");
        p.add_element(wall(1.0));
        let report = verify(&p, &set);
        assert_eq!(report.rule_set_version, "0.1.0");
        assert_eq!(report.passed, 1);
        assert_eq!(report.failed, 1);
        assert_eq!(
            report.failures().next().map(|r| r.rule_id.as_str()),
            Some("P-01")
        );
    }

    #[test]
    fn unknown_fields_are_refused() {
        let bad = RULES.replace("\"title\": \"T\"", "\"title\": \"T\", \"colour\": \"red\"");
        assert!(matches!(
            DeclarativeRuleSet::from_json(&bad),
            Err(DeclarativeError::Json(_))
        ));
        let bad_rule = RULES.replace("\"category\": \"Wall\",", "\"catgory\": \"Wall\",");
        assert!(DeclarativeRuleSet::from_json(&bad_rule).is_err());
    }

    #[test]
    fn duplicate_ids_and_non_finite_limits_are_refused() {
        let dup = RULES.replace("\"P-01\"", "\"V-01\"");
        let set = DeclarativeRuleSet::from_json(&dup).expect("parses");
        assert!(matches!(
            set.build(),
            Err(DeclarativeError::Verify(VerifyError::DuplicateRule(_)))
        ));
        let mut set = DeclarativeRuleSet::from_json(RULES).expect("parses");
        set.rules[0].constraint = Constraint::MinQuantity {
            name: "GrossVolume".into(),
            min: f64::NAN,
        };
        assert!(matches!(
            set.build(),
            Err(DeclarativeError::Verify(VerifyError::NonFiniteLimit(_)))
        ));
    }
}
