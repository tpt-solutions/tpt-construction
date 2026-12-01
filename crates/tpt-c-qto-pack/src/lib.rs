// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Takeoff rule packs: data, not code.
//!
//! A **pack** is one JSON file. It holds a manifest (id, version, licence, the
//! source the rules are based on), a list of declarative rules, and self-test samples.
//! Anyone can write a pack. The tool checks it, so no maintainer has to review it:
//!
//! - the format and every field are checked, and unknown fields are refused, so a
//!   typo fails loudly instead of being ignored;
//! - the samples are run before a pack is accepted, and a pack whose samples fail is
//!   rejected;
//! - packs contain no code. Rules are selections of elements and measurements of
//!   quantities, so a pack cannot do anything a rule file could not.
//!
//! Rules are built from **terms**. A term selects elements (by category, material,
//! available quantity), measures them (a sum of a quantity, a net volume with openings
//! deducted, or an earthworks cut or fill), and scales the result. A rule adds up its
//! terms and groups the total by category, storey, grade, or not at all.
//!
//! See [`store`] for installing, updating, pinning and removing packs.

pub mod store;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use tpt_c_core::ElementId;
use tpt_c_earthwork::{surface_volumes, ElevationGrid};
use tpt_c_model::{Element, Project, Quantity};
use tpt_c_qto_rules_nz::RuleLine;

/// The format name every pack must declare.
pub const FORMAT: &str = "tpt-qto-pack";
/// The only format version this build reads.
pub const FORMAT_VERSION: u32 = 1;
/// Default openings threshold, in square metres, if a pack does not set one.
pub const DEFAULT_MIN_OPENING_M2: f64 = 1.0;
/// The bundled generic pack, which is installed on first use.
pub const GENERIC_PACK_ID: &str = "tpt/generic-takeoff";
/// The bundled generic pack as shipped.
pub const GENERIC_PACK_JSON: &str = include_str!("../packs/generic-takeoff.json");

/// Errors from reading, checking, running and storing packs.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum PackError {
    /// The file is not JSON, or does not match the pack shape.
    #[error("pack is not valid JSON for this format: {0}")]
    Parse(String),
    /// A field has a value the format does not allow.
    #[error("pack field `{field}`: {problem}")]
    Invalid {
        /// The field, or a dotted path to it.
        field: String,
        /// What is wrong with it.
        problem: String,
    },
    /// A sample's expected total does not match what the pack computes.
    #[error("sample `{sample}` failed: {problem}")]
    SampleFailed {
        /// The sample's name.
        sample: String,
        /// What did not match.
        problem: String,
    },
    /// A rule could not be computed for a reason in the data.
    #[error("rule `{rule}`: {problem}")]
    RuleFailed {
        /// The rule id.
        rule: String,
        /// What went wrong.
        problem: String,
    },
    /// A store operation was refused.
    #[error("store: {0}")]
    Store(String),
    /// A file could not be read or written.
    #[error("I/O: {0}")]
    Io(String),
}

fn invalid(field: impl Into<String>, problem: impl Into<String>) -> PackError {
    PackError::Invalid {
        field: field.into(),
        problem: problem.into(),
    }
}

/// The manifest and rules of a pack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PackManifest {
    /// Must be `tpt-qto-pack`.
    pub format: String,
    /// Must be `1`.
    pub format_version: u32,
    /// `namespace/name`, lowercase letters, digits and hyphens, for example `acme/concrete`.
    pub id: String,
    /// Semantic version `MAJOR.MINOR.PATCH`. Bump it whenever a rule changes.
    pub version: String,
    /// Title for reports.
    pub title: String,
    /// What the pack covers.
    #[serde(default)]
    pub description: String,
    /// Who wrote it.
    #[serde(default)]
    pub author: String,
    /// Licence of the pack text, for example `MIT OR Apache-2.0`.
    pub license: String,
    /// Place the rules apply to, or `none` for jurisdiction-free conventions.
    #[serde(default = "default_jurisdiction")]
    pub jurisdiction: String,
    /// What the rules are based on. Shown on every line this pack produces. Use
    /// "convention" when no standard is cited, and never claim compliance the pack
    /// does not establish.
    pub source: String,
    /// Openings above this area, in square metres, are deducted from their host.
    #[serde(default = "default_min_opening")]
    pub min_opening_area_m2: f64,
    /// The rules, evaluated in order.
    pub rules: Vec<RuleDef>,
    /// Self-tests run before the pack is accepted.
    #[serde(default)]
    pub samples: Vec<Sample>,
}

fn default_jurisdiction() -> String {
    "none".into()
}

fn default_min_opening() -> f64 {
    DEFAULT_MIN_OPENING_M2
}

/// One rule: an id, a unit, how to group the total, and the terms that make it up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RuleDef {
    /// Identifier, unique within the pack, for example `CO-03`.
    pub id: String,
    /// What the rule measures.
    pub title: String,
    /// Unit of the result, for example `m3`.
    pub unit: String,
    /// How the total is grouped.
    #[serde(default)]
    pub group_by: GroupBy,
    /// The terms that are added together.
    pub terms: Vec<Term>,
}

/// How a rule's total is grouped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    /// One total, keyed `all`.
    #[default]
    All,
    /// One total per element category.
    Category,
    /// One total per storey (`none` for elements not in a storey).
    Storey,
    /// One total per concrete grade parsed from the material name (`unspecified` if none).
    Grade,
}

/// One term of a rule: which elements, what to measure, and a scale factor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Term {
    /// Which elements the term applies to.
    #[serde(default)]
    pub select: Select,
    /// What is measured on each selected element.
    pub measure: Measure,
    /// Multiplier applied to the measured value.
    #[serde(default = "one")]
    pub factor: f64,
}

fn one() -> f64 {
    1.0
}

/// Filters on elements. Every filter that is set must hold. Text comparisons ignore case.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Select {
    /// Category must be one of these (empty means any).
    #[serde(default)]
    pub categories: Vec<String>,
    /// Category must not be one of these.
    #[serde(default)]
    pub not_categories: Vec<String>,
    /// Category must start with this text.
    #[serde(default)]
    pub category_prefix: Option<String>,
    /// Category must not start with this text.
    #[serde(default)]
    pub not_category_prefix: Option<String>,
    /// The first material layer's name must contain this text.
    #[serde(default)]
    pub material_contains: Option<String>,
    /// The element must carry this quantity.
    #[serde(default)]
    pub has_quantity: Option<String>,
}

/// What is measured on each selected element.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Measure {
    /// The element's quantity, in canonical units.
    Sum {
        /// Quantity name, as in the element's quantity sets.
        quantity: String,
    },
    /// The area quantity, less openings above the pack's threshold, times the first
    /// material layer's thickness. Fails if a selected element has no thickness.
    NetVolume {
        /// Area quantity name, for example `NetArea`.
        area_quantity: String,
    },
    /// The bank cut between the two elevation grids. Needs grids at run time, and is
    /// skipped without them.
    EarthworksCut,
    /// The bank fill between the two elevation grids. Needs grids at run time.
    EarthworksFill,
    /// One per selected element, for `each` units.
    Count,
    /// The product of two quantities on the same element, for example
    /// `Length` times `Height`. An element missing either quantity is skipped.
    Product {
        /// First quantity name.
        quantity: String,
        /// Second quantity name, multiplied into the first.
        by: String,
    },
}

/// A self-test: a small model, its openings, and the totals it must produce.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Sample {
    /// Name for messages.
    pub name: String,
    /// Absolute tolerance for every expected value.
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
    /// The model to run.
    pub model: Project,
    /// Openings in the model's walls.
    #[serde(default)]
    pub openings: Vec<SampleOpening>,
    /// Lines that must be produced. Other lines are not checked.
    pub expect: Vec<Expect>,
}

fn default_tolerance() -> f64 {
    1e-9
}

/// An opening in a sample model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SampleOpening {
    /// The wall the opening is in.
    pub host: ElementId,
    /// Face area, in square metres.
    pub area: f64,
}

/// An expected line in a sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// Rule id.
    pub rule_id: String,
    /// Group key.
    pub key: String,
    /// Expected quantity.
    pub quantity: f64,
}

/// A parsed, checked pack, with the hash of the bytes it was read from.
#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    /// The manifest.
    pub manifest: PackManifest,
    /// SHA-256 of the file bytes, lowercase hex. This identifies the exact content.
    pub sha256: String,
}

/// Identifying details of the pack that produced a set of lines.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PackRef {
    /// Pack id.
    pub id: String,
    /// Pack version.
    pub version: String,
    /// SHA-256 of the pack file.
    pub sha256: String,
}

/// The result of running a pack.
#[derive(Clone, Debug, PartialEq)]
pub struct PackRun {
    /// Which pack produced the lines.
    pub pack: PackRef,
    /// The lines, in rule order then group order.
    pub lines: Vec<RuleLine>,
    /// Rules that were not run, and why (for example, earthworks without grids).
    pub skipped: Vec<String>,
}

/// Inputs to a run.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    /// The model to take off.
    pub project: &'a Project,
    /// Openings, with their host elements.
    pub openings: &'a [SampleOpening],
    /// Surface and design grids, for earthworks rules. `None` skips them.
    pub grids: Option<(&'a ElevationGrid, &'a ElevationGrid)>,
}

impl Pack {
    /// Read, check and self-test a pack from its bytes.
    ///
    /// # Errors
    ///
    /// Returns [`PackError::Parse`] for bad JSON or unknown fields, [`PackError::Invalid`]
    /// for a value outside the format, and [`PackError::SampleFailed`] if a self-test
    /// does not produce its expected totals.
    pub fn from_bytes(bytes: &[u8]) -> Result<Pack, PackError> {
        let manifest: PackManifest =
            serde_json::from_slice(bytes).map_err(|e| PackError::Parse(e.to_string()))?;
        validate(&manifest)?;
        let pack = Pack {
            manifest,
            sha256: sha256_hex(bytes),
        };
        pack.run_samples()?;
        Ok(pack)
    }

    /// Identifying reference to this pack.
    pub fn reference(&self) -> PackRef {
        PackRef {
            id: self.manifest.id.clone(),
            version: self.manifest.version.clone(),
            sha256: self.sha256.clone(),
        }
    }

    /// Run every sample and compare its expected lines.
    ///
    /// # Errors
    ///
    /// Returns [`PackError::SampleFailed`] for the first sample whose expectations do
    /// not hold.
    pub fn run_samples(&self) -> Result<(), PackError> {
        for sample in &self.manifest.samples {
            let inputs = Inputs {
                project: &sample.model,
                openings: &sample.openings,
                grids: None,
            };
            let run = run(self, &inputs).map_err(|e| PackError::SampleFailed {
                sample: sample.name.clone(),
                problem: e.to_string(),
            })?;
            for want in &sample.expect {
                let found = run
                    .lines
                    .iter()
                    .find(|l| l.rule_id == want.rule_id && l.key == want.key);
                match found {
                    None => {
                        return Err(PackError::SampleFailed {
                            sample: sample.name.clone(),
                            problem: format!("no line for {}/{}", want.rule_id, want.key),
                        })
                    }
                    Some(l) if (l.quantity - want.quantity).abs() > sample.tolerance => {
                        return Err(PackError::SampleFailed {
                            sample: sample.name.clone(),
                            problem: format!(
                                "{}/{} is {} but the sample expects {}",
                                want.rule_id, want.key, l.quantity, want.quantity
                            ),
                        })
                    }
                    Some(_) => {}
                }
            }
        }
        Ok(())
    }
}

/// Check a manifest's values. Parsing already checked the shape.
///
/// # Errors
///
/// Returns [`PackError::Invalid`] naming the first field that is out of range.
pub fn validate(m: &PackManifest) -> Result<(), PackError> {
    if m.format != FORMAT {
        return Err(invalid("format", format!("must be `{FORMAT}`")));
    }
    if m.format_version != FORMAT_VERSION {
        return Err(invalid(
            "format_version",
            format!("this build reads version {FORMAT_VERSION} only"),
        ));
    }
    if !valid_id(&m.id) {
        return Err(invalid(
            "id",
            "must be `namespace/name` with lowercase letters, digits and hyphens",
        ));
    }
    if parse_version(&m.version).is_none() {
        return Err(invalid(
            "version",
            "must be MAJOR.MINOR.PATCH with numbers only",
        ));
    }
    for (field, value) in [
        ("title", &m.title),
        ("license", &m.license),
        ("source", &m.source),
    ] {
        if value.trim().is_empty() {
            return Err(invalid(field, "must not be empty"));
        }
    }
    if !(m.min_opening_area_m2.is_finite() && m.min_opening_area_m2 >= 0.0) {
        return Err(invalid(
            "min_opening_area_m2",
            "must be finite and non-negative",
        ));
    }
    if m.rules.is_empty() {
        return Err(invalid("rules", "a pack needs at least one rule"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for rule in &m.rules {
        let at = format!("rules[{}]", rule.id);
        if rule.id.trim().is_empty() {
            return Err(invalid("rules", "a rule has an empty id"));
        }
        if !seen.insert(rule.id.clone()) {
            return Err(invalid(&at, "rule id appears twice"));
        }
        if rule.unit.trim().is_empty() {
            return Err(invalid(format!("{at}.unit"), "must not be empty"));
        }
        if rule.terms.is_empty() {
            return Err(invalid(
                format!("{at}.terms"),
                "a rule needs at least one term",
            ));
        }
        for (i, term) in rule.terms.iter().enumerate() {
            let tat = format!("{at}.terms[{i}]");
            if !(term.factor.is_finite() && term.factor >= 0.0) {
                return Err(invalid(
                    format!("{tat}.factor"),
                    "must be finite and non-negative",
                ));
            }
            match &term.measure {
                Measure::Sum { quantity }
                | Measure::NetVolume {
                    area_quantity: quantity,
                } => {
                    if quantity.trim().is_empty() {
                        return Err(invalid(
                            format!("{tat}.measure"),
                            "quantity name must not be empty",
                        ));
                    }
                }
                Measure::Product { quantity, by } => {
                    if quantity.trim().is_empty() || by.trim().is_empty() {
                        return Err(invalid(
                            format!("{tat}.measure"),
                            "both quantity names must not be empty",
                        ));
                    }
                }
                Measure::EarthworksCut | Measure::EarthworksFill | Measure::Count => {}
            }
            if term.select.categories.iter().any(|c| c.trim().is_empty()) {
                return Err(invalid(
                    format!("{tat}.select"),
                    "category names must not be empty",
                ));
            }
        }
    }
    for (i, s) in m.samples.iter().enumerate() {
        let sat = format!("samples[{i}]");
        if !(s.tolerance.is_finite() && s.tolerance >= 0.0) {
            return Err(invalid(
                format!("{sat}.tolerance"),
                "must be finite and non-negative",
            ));
        }
        for e in &s.expect {
            if !seen.contains(&e.rule_id) {
                return Err(invalid(
                    format!("{sat}.expect"),
                    format!("rule `{}` is not in the pack", e.rule_id),
                ));
            }
            if !e.quantity.is_finite() {
                return Err(invalid(
                    format!("{sat}.expect"),
                    "expected quantity must be finite",
                ));
            }
        }
    }
    Ok(())
}

/// `namespace/name`: lowercase ASCII letters, digits and hyphens, no leading hyphen,
/// one slash. This keeps ids safe to use as directory names.
pub fn valid_id(id: &str) -> bool {
    let Some((ns, name)) = id.split_once('/') else {
        return false;
    };
    let part_ok = |p: &str| {
        !p.is_empty()
            && p.len() <= 64
            && !p.starts_with('-')
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    part_ok(ns) && part_ok(name) && !name.contains('/')
}

/// Parse `MAJOR.MINOR.PATCH`, numbers only.
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.split('.');
    let mut next = || -> Option<u64> {
        let p = parts.next()?;
        if p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()) || p.len() > 9 {
            return None;
        }
        p.parse().ok()
    };
    let out = (next()?, next()?, next()?);
    if parts.next().is_some() {
        return None;
    }
    Some(out)
}

/// SHA-256 of `bytes` as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Run a pack's rules over a model.
///
/// Rules with no matching elements produce no line. Earthworks rules are skipped when
/// no grids are given, and listed in [`PackRun::skipped`].
///
/// # Errors
///
/// Returns [`PackError::RuleFailed`] for a selected element that has a thickness
/// problem, or for grids that do not match.
pub fn run(pack: &Pack, inputs: &Inputs<'_>) -> Result<PackRun, PackError> {
    let m = &pack.manifest;
    let mut lines = Vec::new();
    let mut skipped = Vec::new();
    for rule in &m.rules {
        let mut groups: BTreeMap<String, (f64, Vec<String>)> = BTreeMap::new();
        let mut needs_grids = false;
        for term in &rule.terms {
            match &term.measure {
                Measure::EarthworksCut | Measure::EarthworksFill => {
                    let Some((surface, design)) = inputs.grids else {
                        needs_grids = true;
                        break;
                    };
                    let v =
                        surface_volumes(surface, design).map_err(|e| PackError::RuleFailed {
                            rule: rule.id.clone(),
                            problem: e.to_string(),
                        })?;
                    let value = if matches!(term.measure, Measure::EarthworksCut) {
                        v.cut_m3
                    } else {
                        v.fill_m3
                    };
                    add(&mut groups, "all", value * term.factor, "dem".into());
                }
                Measure::Sum { quantity } => {
                    for e in inputs
                        .project
                        .elements
                        .iter()
                        .filter(|e| selects(&term.select, e))
                    {
                        let Some(v) = quantity_of(e, quantity) else {
                            continue;
                        };
                        let key = group_key(rule.group_by, inputs.project, e);
                        add(&mut groups, &key, v * term.factor, source_of(e));
                    }
                }
                Measure::Count => {
                    for e in inputs
                        .project
                        .elements
                        .iter()
                        .filter(|e| selects(&term.select, e))
                    {
                        let key = group_key(rule.group_by, inputs.project, e);
                        add(&mut groups, &key, term.factor, source_of(e));
                    }
                }
                Measure::Product { quantity, by } => {
                    for e in inputs
                        .project
                        .elements
                        .iter()
                        .filter(|e| selects(&term.select, e))
                    {
                        let (Some(a), Some(b)) = (quantity_of(e, quantity), quantity_of(e, by))
                        else {
                            continue;
                        };
                        let key = group_key(rule.group_by, inputs.project, e);
                        add(&mut groups, &key, a * b * term.factor, source_of(e));
                    }
                }
                Measure::NetVolume { area_quantity } => {
                    for e in inputs
                        .project
                        .elements
                        .iter()
                        .filter(|e| selects(&term.select, e))
                    {
                        let Some(area) = quantity_of(e, area_quantity) else {
                            continue;
                        };
                        let thickness = e
                            .material_layers
                            .first()
                            .map(|l| l.thickness.meters())
                            .ok_or_else(|| PackError::RuleFailed {
                                rule: rule.id.clone(),
                                problem: format!(
                                    "`{}` has no material layer, so its thickness is unknown",
                                    source_of(e)
                                ),
                            })?;
                        let deducted: f64 = inputs
                            .openings
                            .iter()
                            .filter(|o| o.host == e.id && o.area > m.min_opening_area_m2)
                            .map(|o| o.area)
                            .sum();
                        let value = (area - deducted) * thickness;
                        let key = group_key(rule.group_by, inputs.project, e);
                        add(&mut groups, &key, value * term.factor, source_of(e));
                    }
                }
            }
        }
        if needs_grids {
            skipped.push(rule.id.clone());
            continue;
        }
        for (key, (quantity, sources)) in groups {
            lines.push(RuleLine {
                rule_id: rule.id.clone(),
                rule_version: m.version.clone(),
                key,
                // Fold from +0.0: an empty f64 sum would start at -0.0.
                quantity: quantity + 0.0,
                unit: rule.unit.clone(),
                source_ids: sources,
                standard: m.source.clone(),
            });
        }
    }
    Ok(PackRun {
        pack: pack.reference(),
        lines,
        skipped,
    })
}

fn add(groups: &mut BTreeMap<String, (f64, Vec<String>)>, key: &str, value: f64, source: String) {
    let entry = groups.entry(key.to_string()).or_insert((0.0, Vec::new()));
    entry.0 += value;
    if !entry.1.contains(&source) {
        entry.1.push(source);
    }
}

fn selects(sel: &Select, e: &Element) -> bool {
    let cat = e.category.to_ascii_lowercase();
    let material = e
        .material_layers
        .first()
        .map(|l| l.material.to_ascii_lowercase());
    (sel.categories.is_empty() || sel.categories.iter().any(|c| c == &e.category))
        && sel.not_categories.iter().all(|c| c != &e.category)
        && sel
            .category_prefix
            .as_ref()
            .is_none_or(|p| cat.starts_with(&p.to_ascii_lowercase()))
        && sel
            .not_category_prefix
            .as_ref()
            .is_none_or(|p| !cat.starts_with(&p.to_ascii_lowercase()))
        && sel.material_contains.as_ref().is_none_or(|t| {
            material
                .as_ref()
                .is_some_and(|m| m.contains(&t.to_ascii_lowercase()))
        })
        && sel
            .has_quantity
            .as_ref()
            .is_none_or(|q| quantity_of(e, q).is_some())
}

fn quantity_of(e: &Element, name: &str) -> Option<f64> {
    e.quantity_sets
        .iter()
        .flat_map(|s| s.quantities.iter())
        .find(|q| q.name == name)
        .map(|q| match &q.quantity {
            Quantity::Area(a) => a.square_meters(),
            other => other.base_value(),
        })
}

fn source_of(e: &Element) -> String {
    e.external_id
        .as_ref()
        .map(|x| x.value().to_string())
        .unwrap_or_else(|| e.id.to_string())
}

fn group_key(by: GroupBy, project: &Project, e: &Element) -> String {
    match by {
        GroupBy::All => "all".into(),
        GroupBy::Category => e.category.clone(),
        GroupBy::Storey => storey_of(project, e.id),
        GroupBy::Grade => grade_of(e),
    }
}

fn storey_of(project: &Project, id: ElementId) -> String {
    for site in &project.sites {
        for building in &site.buildings {
            for storey in &building.storeys {
                if storey.elements.contains(&id) {
                    return storey.id.clone();
                }
            }
        }
    }
    "none".into()
}

fn grade_of(e: &Element) -> String {
    e.material_layers
        .first()
        .and_then(|l| {
            l.material.split_whitespace().find(|t| {
                t.len() > 1 && t.starts_with('C') && t[1..].chars().all(|c| c.is_ascii_digit())
            })
        })
        .unwrap_or("unspecified")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_generic_pack_loads_and_its_samples_pass() {
        let pack = Pack::from_bytes(GENERIC_PACK_JSON.as_bytes()).expect("generic pack is valid");
        assert_eq!(pack.manifest.id, GENERIC_PACK_ID);
        assert_eq!(pack.sha256.len(), 64);
    }

    #[test]
    fn valid_ids_and_versions() {
        assert!(valid_id("acme/concrete-2026"));
        assert!(!valid_id("acme"));
        assert!(!valid_id("Acme/concrete"));
        assert!(!valid_id("acme/../x"));
        assert!(!valid_id("acme/a/b"));
        assert!(!valid_id("-acme/x"));
        assert_eq!(parse_version("1.20.3"), Some((1, 20, 3)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3-beta"), None);
        assert_eq!(parse_version("1..3"), None);
    }

    fn with_patch(patch: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let mut v: serde_json::Value = serde_json::from_str(GENERIC_PACK_JSON).unwrap();
        patch(&mut v);
        serde_json::to_vec(&v).unwrap()
    }

    #[test]
    fn unknown_fields_are_refused_so_typos_fail_loudly() {
        let bytes = with_patch(|v| v["rules"][0]["titel"] = "typo".into());
        assert!(matches!(Pack::from_bytes(&bytes), Err(PackError::Parse(_))));
    }

    #[test]
    fn bad_values_are_named_by_field() {
        let bytes = with_patch(|v| v["version"] = "one".into());
        match Pack::from_bytes(&bytes) {
            Err(PackError::Invalid { field, .. }) => assert_eq!(field, "version"),
            other => panic!("expected an invalid version, got {other:?}"),
        }
        let bytes = with_patch(|v| v["rules"][1]["id"] = "EW-01".into());
        assert!(matches!(
            Pack::from_bytes(&bytes),
            Err(PackError::Invalid { .. })
        ));
        let bytes = with_patch(|v| v["rules"][2]["terms"][0]["factor"] = (-1.0).into());
        assert!(matches!(
            Pack::from_bytes(&bytes),
            Err(PackError::Invalid { .. })
        ));
    }

    #[test]
    fn a_pack_whose_sample_fails_is_rejected() {
        let bytes = with_patch(|v| v["samples"][0]["expect"][0]["quantity"] = 99.0.into());
        match Pack::from_bytes(&bytes) {
            Err(PackError::SampleFailed { sample, problem }) => {
                assert_eq!(sample, "two-storey block with one window");
                assert!(problem.contains("CO-03"), "{problem}");
            }
            other => panic!("expected a failed sample, got {other:?}"),
        }
    }

    #[test]
    fn count_and_product_measures_run_per_element() {
        use tpt_c_core::ProjectId;
        use tpt_c_model::{Element, QuantitySet};
        use tpt_c_units::Length;

        let bytes = with_patch(|v| {
            let rules = v["rules"].as_array_mut().expect("rules is an array");
            rules.push(serde_json::json!({
                "id": "X-01",
                "title": "Count walls and length times height",
                "unit": "m2",
                "terms": [
                    {"select": {"categories": ["Wall"]}, "measure": {"kind": "count"}},
                    {"measure": {"kind": "product", "quantity": "Length", "by": "Height"}}
                ]
            }));
        });
        let pack = Pack::from_bytes(&bytes).expect("pack with new measures is valid");

        let qs = QuantitySet::new("Qto")
            .with("Length", Quantity::Length(Length::from_meters(4.0)))
            .with("Height", Quantity::Length(Length::from_meters(2.5)));
        let mut project = Project::new(ProjectId::nil(), "Measures");
        project.add_element(
            Element::new(ElementId::from_uuid(uuid::Uuid::from_u128(1)), "W", "Wall")
                .with_quantity_set(qs.clone()),
        );
        project.add_element(
            Element::new(ElementId::from_uuid(uuid::Uuid::from_u128(2)), "S", "Slab")
                .with_quantity_set(qs),
        );
        let inputs = Inputs {
            project: &project,
            openings: &[],
            grids: None,
        };
        let out = run(&pack, &inputs).expect("run succeeds");
        let line = out
            .lines
            .iter()
            .find(|l| l.rule_id == "X-01")
            .expect("X-01 produces a line");
        // One wall counted (1), plus 4.0 * 2.5 on both elements (20).
        assert!((line.quantity - 21.0).abs() < 1e-9, "got {}", line.quantity);
    }

    #[test]
    fn product_with_unknown_measure_field_is_refused() {
        let bytes = with_patch(|v| {
            let rules = v["rules"].as_array_mut().expect("rules is an array");
            rules.push(serde_json::json!({
                "id": "X-02", "title": "Bad", "unit": "m2",
                "terms": [{"measure": {"kind": "product", "quantity": "Length", "by": "Height", "extra": 1}}]
            }));
        });
        assert!(Pack::from_bytes(&bytes).is_err());
    }

    #[test]
    fn earthworks_are_skipped_without_grids_and_reported() {
        let pack = Pack::from_bytes(GENERIC_PACK_JSON.as_bytes()).unwrap();
        let sample = &pack.manifest.samples[0];
        let inputs = Inputs {
            project: &sample.model,
            openings: &sample.openings,
            grids: None,
        };
        let out = run(&pack, &inputs).unwrap();
        assert_eq!(out.skipped, vec!["EW-01", "EW-02"]);
        assert!(out.lines.iter().all(|l| !l.rule_id.starts_with("EW")));
        assert_eq!(out.pack.id, GENERIC_PACK_ID);
    }

    #[test]
    fn earthworks_use_the_grids_when_given() {
        let pack = Pack::from_bytes(GENERIC_PACK_JSON.as_bytes()).unwrap();
        let sample = &pack.manifest.samples[0];
        let surface =
            ElevationGrid::new([0.0, 0.0], 1.0, 2, 1, vec![Some(3.0), Some(1.0)]).unwrap();
        let design = ElevationGrid::new([0.0, 0.0], 1.0, 2, 1, vec![Some(0.0), Some(0.0)]).unwrap();
        let inputs = Inputs {
            project: &sample.model,
            openings: &sample.openings,
            grids: Some((&surface, &design)),
        };
        let out = run(&pack, &inputs).unwrap();
        let cut = out.lines.iter().find(|l| l.rule_id == "EW-01").unwrap();
        assert!((cut.quantity - 4.0).abs() < 1e-12);
        assert!(out.skipped.is_empty());
    }
}
