// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Export of takeoff rule lines.
//!
//! Four outputs, all from the same [`RuleLine`]s:
//!
//! - [`to_csv`]: one row per line, with RFC 4180 quoting and source ids joined by `;`.
//! - [`to_json`]: a versioned envelope, `{"schema": "tpt-qto-lines", "schema_version": "1", ...}`.
//!   [`validate_json`] checks an envelope against that schema, so a consumer can reject
//!   a file that does not match before it reads the lines.
//! - [`po_items`], [`po_csv`], [`po_json`]: purchase-order line items in a generic
//!   schema (line number, description, quantity, unit, and the rule that produced
//!   it). The ERP ingestion schema is not confirmed, so this is the generic shape
//!   only.
//! - [`to_html`]: a standalone takeoff report with each total's source identifiers
//!   listed under it.
//!
//! Output is deterministic: the same lines always produce the same bytes.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

use tpt_c_qto_rules_nz::RuleLine;

/// Schema name written into and required by the JSON envelope.
pub const SCHEMA_NAME: &str = "tpt-qto-lines";
/// Schema version written into and required by the JSON envelope.
pub const SCHEMA_VERSION: &str = "1";

/// Errors from export and validation.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum ExportError {
    /// A quantity is not finite, so it cannot be written as a number.
    #[error("line {0} has a non-finite quantity")]
    NonFinite(usize),
    /// The JSON does not match the envelope schema. The message names the problem.
    #[error("schema: {0}")]
    Schema(String),
    /// The JSON could not be parsed.
    #[error("JSON: {0}")]
    Json(String),
}

/// One purchase-order line in the generic schema.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoItem {
    /// Line number, from 1.
    pub line_no: usize,
    /// Description, built from the rule id and grouping key.
    pub description: String,
    /// Quantity to order or to account for.
    pub quantity: f64,
    /// Unit of the quantity.
    pub unit: String,
    /// The rule that produced the quantity.
    pub rule_id: String,
    /// Source identifiers behind the quantity.
    pub source_ids: Vec<String>,
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn check_finite(lines: &[RuleLine]) -> Result<(), ExportError> {
    match lines.iter().position(|l| !l.quantity.is_finite()) {
        Some(i) => Err(ExportError::NonFinite(i + 1)),
        None => Ok(()),
    }
}

/// CSV of the rule lines, with a header row.
///
/// # Errors
///
/// Returns [`ExportError::NonFinite`] for a quantity that is NaN or infinite.
pub fn to_csv(lines: &[RuleLine]) -> Result<String, ExportError> {
    check_finite(lines)?;
    let mut out = String::from("rule_id,rule_version,key,quantity,unit,source_ids,standard\n");
    for l in lines {
        out.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            csv_field(&l.rule_id),
            csv_field(&l.rule_version),
            csv_field(&l.key),
            l.quantity + 0.0, // a negative zero would print as -0
            csv_field(&l.unit),
            csv_field(&l.source_ids.join(";")),
            csv_field(&l.standard),
        ));
    }
    Ok(out)
}

/// The JSON envelope for the rule lines.
///
/// # Errors
///
/// Returns [`ExportError::NonFinite`] for a quantity that is NaN or infinite.
pub fn to_json(lines: &[RuleLine]) -> Result<String, ExportError> {
    check_finite(lines)?;
    let envelope = json!({
        "schema": SCHEMA_NAME,
        "schema_version": SCHEMA_VERSION,
        "rule_set_version": tpt_c_qto_rules_nz::RULE_SET_VERSION,
        "lines": lines,
    });
    serde_json::to_string_pretty(&envelope).map_err(|e| ExportError::Json(e.to_string()))
}

/// The JSON envelope for the rule lines, with the pack that produced them. The pack
/// object (`id`, `version`, `sha256`) lets a reader confirm which rules were used.
/// Extra keys do not break [`validate_json`].
///
/// # Errors
///
/// Returns [`ExportError::NonFinite`] for a quantity that is NaN or infinite.
pub fn to_json_with_provenance(
    lines: &[RuleLine],
    pack_id: &str,
    pack_version: &str,
    pack_sha256: &str,
) -> Result<String, ExportError> {
    check_finite(lines)?;
    let envelope = json!({
        "schema": SCHEMA_NAME,
        "schema_version": SCHEMA_VERSION,
        "pack": { "id": pack_id, "version": pack_version, "sha256": pack_sha256 },
        "lines": lines,
    });
    serde_json::to_string_pretty(&envelope).map_err(|e| ExportError::Json(e.to_string()))
}

/// Check a JSON envelope against the schema: the schema name and version, and that
/// `lines` is an array of objects with string `rule_id`, `rule_version`, `key`,
/// `unit` and `standard`, a non-negative numeric `quantity`, and an array of string
/// `source_ids`.
///
/// # Errors
///
/// Returns [`ExportError::Json`] if the text is not JSON, and [`ExportError::Schema`]
/// naming the first thing that does not match.
pub fn validate_json(text: &str) -> Result<(), ExportError> {
    let v: Value = serde_json::from_str(text).map_err(|e| ExportError::Json(e.to_string()))?;
    let obj = v
        .as_object()
        .ok_or_else(|| ExportError::Schema("top level is not an object".into()))?;
    if obj.get("schema").and_then(Value::as_str) != Some(SCHEMA_NAME) {
        return Err(ExportError::Schema(format!(
            "schema must be `{SCHEMA_NAME}`"
        )));
    }
    if obj.get("schema_version").and_then(Value::as_str) != Some(SCHEMA_VERSION) {
        return Err(ExportError::Schema(format!(
            "schema_version must be `{SCHEMA_VERSION}`"
        )));
    }
    let lines = obj
        .get("lines")
        .and_then(Value::as_array)
        .ok_or_else(|| ExportError::Schema("`lines` must be an array".into()))?;
    for (i, line) in lines.iter().enumerate() {
        let n = i + 1;
        let o = line
            .as_object()
            .ok_or_else(|| ExportError::Schema(format!("line {n} is not an object")))?;
        for key in ["rule_id", "rule_version", "key", "unit", "standard"] {
            if o.get(key).and_then(Value::as_str).is_none() {
                return Err(ExportError::Schema(format!(
                    "line {n}: `{key}` must be a string"
                )));
            }
        }
        match o.get("quantity").and_then(Value::as_f64) {
            Some(q) if q >= 0.0 => {}
            _ => {
                return Err(ExportError::Schema(format!(
                    "line {n}: `quantity` must be a non-negative number"
                )))
            }
        }
        let sources = o
            .get("source_ids")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                ExportError::Schema(format!("line {n}: `source_ids` must be an array"))
            })?;
        if sources.iter().any(|s| !s.is_string()) {
            return Err(ExportError::Schema(format!(
                "line {n}: every `source_ids` entry must be a string"
            )));
        }
    }
    Ok(())
}

/// Purchase-order items from the rule lines, one per line, numbered from 1.
///
/// # Errors
///
/// Returns [`ExportError::NonFinite`] for a quantity that is NaN or infinite.
pub fn po_items(lines: &[RuleLine]) -> Result<Vec<PoItem>, ExportError> {
    check_finite(lines)?;
    Ok(lines
        .iter()
        .enumerate()
        .map(|(i, l)| PoItem {
            line_no: i + 1,
            description: format!("{} {}", l.rule_id, l.key),
            quantity: l.quantity,
            unit: l.unit.clone(),
            rule_id: l.rule_id.clone(),
            source_ids: l.source_ids.clone(),
        })
        .collect())
}

/// CSV of purchase-order items.
///
/// # Errors
///
/// Returns [`ExportError::NonFinite`] for a quantity that is NaN or infinite.
pub fn po_csv(lines: &[RuleLine]) -> Result<String, ExportError> {
    let items = po_items(lines)?;
    let mut out = String::from("line_no,description,quantity,unit,rule_id,source_ids\n");
    for it in items {
        out.push_str(&format!(
            "{},{},{},{},{},{}\n",
            it.line_no,
            csv_field(&it.description),
            it.quantity,
            csv_field(&it.unit),
            csv_field(&it.rule_id),
            csv_field(&it.source_ids.join(";")),
        ));
    }
    Ok(out)
}

/// JSON array of purchase-order items.
///
/// # Errors
///
/// Returns [`ExportError::NonFinite`] for a quantity that is NaN or infinite.
pub fn po_json(lines: &[RuleLine]) -> Result<String, ExportError> {
    let items = po_items(lines)?;
    serde_json::to_string_pretty(&items).map_err(|e| ExportError::Json(e.to_string()))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A standalone HTML takeoff report. Each line lists its source identifiers, so a
/// reader can find every element behind a total.
///
/// # Errors
///
/// Returns [`ExportError::NonFinite`] for a quantity that is NaN or infinite.
pub fn to_html(title: &str, lines: &[RuleLine]) -> Result<String, ExportError> {
    check_finite(lines)?;
    let mut rows = String::new();
    for l in lines {
        let sources: String = l
            .source_ids
            .iter()
            .map(|s| format!("<li><code>{}</code></li>", html_escape(s)))
            .collect();
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td class=\"num\">{:.3}</td><td>{}</td><td><ul>{}</ul></td></tr>\n",
            html_escape(&l.rule_id),
            html_escape(&l.key),
            l.quantity + 0.0, // a negative zero would print as -0
            html_escape(&l.unit),
            sources,
        ));
    }
    let t = html_escape(title);
    Ok(format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{t}</title>\n\
<style>body{{font-family:system-ui,sans-serif;margin:16px}}table{{border-collapse:collapse;width:100%}}\
th,td{{border-bottom:1px solid #ccc;padding:6px;text-align:left;vertical-align:top}}\
td.num{{text-align:right;font-variant-numeric:tabular-nums}}ul{{margin:0;padding-left:16px}}</style>\n\
</head><body><h1>{t}</h1>\n<p>Rule set {rs}. {note}</p>\n<table><thead><tr><th>Rule</th><th>Key</th>\
<th>Quantity</th><th>Unit</th><th>Source identifiers</th></tr></thead><tbody>\n{rows}</tbody></table>\n\
</body></html>\n",
        rs = tpt_c_qto_rules_nz::RULE_SET_VERSION,
        note = html_escape(tpt_c_qto_rules_nz::STANDARD_NOTE),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(rule: &str, key: &str, q: f64, sources: &[&str]) -> RuleLine {
        RuleLine {
            rule_id: rule.into(),
            rule_version: "0.1.0".into(),
            key: key.into(),
            quantity: q,
            unit: "m3".into(),
            source_ids: sources.iter().map(|s| s.to_string()).collect(),
            standard: "note".into(),
        }
    }

    fn sample() -> Vec<RuleLine> {
        vec![
            line("CO-03", "C25", 26.0, &["guid-1", "guid-3"]),
            line("CV-10", "all", 35.6, &["guid-3", "guid-1"]),
        ]
    }

    #[test]
    fn csv_has_a_header_and_one_row_per_line() {
        let csv = to_csv(&sample()).unwrap();
        let rows: Vec<&str> = csv.lines().collect();
        assert_eq!(rows.len(), 3);
        assert!(rows[0].starts_with("rule_id,rule_version,key,quantity"));
        assert!(rows[1].starts_with("CO-03,0.1.0,C25,26,m3,guid-1;guid-3,"));
    }

    #[test]
    fn csv_quotes_fields_with_commas_and_quotes() {
        let mut l = line("CO-03", "C25, \"precast\"", 1.0, &["a"]);
        l.standard = "plain".into();
        let csv = to_csv(&[l]).unwrap();
        assert!(csv.contains("\"C25, \"\"precast\"\"\""), "{csv}");
    }

    #[test]
    fn json_envelope_validates_against_the_schema() {
        let text = to_json(&sample()).unwrap();
        validate_json(&text).unwrap();
    }

    #[test]
    fn schema_check_names_what_is_wrong() {
        assert!(matches!(validate_json("[1]"), Err(ExportError::Schema(_))));
        assert!(matches!(
            validate_json(r#"{"schema":"other","schema_version":"1","lines":[]}"#),
            Err(ExportError::Schema(m)) if m.contains("tpt-qto-lines")
        ));
        let negative = r#"{"schema":"tpt-qto-lines","schema_version":"1","lines":[
            {"rule_id":"X","rule_version":"1","key":"k","unit":"m3","standard":"s","quantity":-1,"source_ids":[]}]}"#;
        assert!(matches!(
            validate_json(negative),
            Err(ExportError::Schema(m)) if m.contains("non-negative")
        ));
        assert!(matches!(validate_json("{"), Err(ExportError::Json(_))));
    }

    #[test]
    fn non_finite_quantities_are_refused_not_written() {
        let bad = vec![line("CO-03", "C25", f64::NAN, &[])];
        assert_eq!(to_csv(&bad), Err(ExportError::NonFinite(1)));
        assert_eq!(to_json(&bad), Err(ExportError::NonFinite(1)));
    }

    #[test]
    fn po_items_are_numbered_and_keep_their_sources() {
        let items = po_items(&sample()).unwrap();
        assert_eq!(items[0].line_no, 1);
        assert_eq!(items[0].description, "CO-03 C25");
        assert_eq!(items[1].source_ids, vec!["guid-3", "guid-1"]);
        let csv = po_csv(&sample()).unwrap();
        assert!(csv.starts_with("line_no,description,quantity,unit,rule_id,source_ids\n1,"));
        let json: Vec<PoItem> = serde_json::from_str(&po_json(&sample()).unwrap()).unwrap();
        assert_eq!(json.len(), 2);
    }

    #[test]
    fn html_escapes_and_lists_every_source() {
        let mut l = line("CO-03", "<script>", 1.0, &["guid-1", "a&b"]);
        l.unit = "m3".into();
        let html = to_html("Report & summary", &[l]).unwrap();
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("Report &amp; summary"));
        assert!(html.contains("<code>a&amp;b</code>"));
        assert!(html.contains("<code>guid-1</code>"));
        assert!(html.contains("not yet confirmed"));
    }

    /// End to end over the export layer: lines → CSV, JSON, PO items, HTML, and the
    /// JSON validates. The model-to-lines step is covered by `tpt-c-qto-rules-nz`.
    #[test]
    fn every_output_is_produced_from_the_same_lines() {
        let lines = sample();
        assert_eq!(to_csv(&lines).unwrap().lines().count(), 3);
        validate_json(&to_json(&lines).unwrap()).unwrap();
        assert_eq!(po_items(&lines).unwrap().len(), 2);
        assert!(to_html("T", &lines).unwrap().contains("guid-3"));
    }
}
