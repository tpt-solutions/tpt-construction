// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! End to end: IFC file → neutral model → openings → NZ rules → JSON export →
//! schema check. Uses the committed fixture `test-data/ifc/openings-materials.ifc`.

#![allow(clippy::expect_used)]

use tpt_c_ifc::{parse, to_model};
use tpt_c_qto_export::{to_csv, to_json, validate_json};
use tpt_c_qto_rules_nz::{model_rules, Opening, RuleLine};

fn lines_from_fixture() -> Vec<RuleLine> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../test-data/ifc/openings-materials.ifc"
    );
    let text = std::fs::read_to_string(path).expect("fixture exists");
    let doc = parse(&text).expect("fixture parses");
    let project = to_model(&doc).expect("fixture maps to the model");
    let openings: Vec<Opening> = tpt_c_ifc::openings(&doc)
        .expect("openings resolve")
        .into_iter()
        .filter_map(|o| o.area_m2.map(|area| Opening { host: o.host, area }))
        .collect();
    model_rules(&project, &openings, 2.0).expect("rules run")
}

fn quantity(lines: &[RuleLine], rule: &str, key: &str) -> f64 {
    lines
        .iter()
        .find(|l| l.rule_id == rule && l.key == key)
        .unwrap_or_else(|| panic!("no {rule}/{key} in {lines:?}"))
        .quantity
}

#[test]
fn ifc_to_rules_gives_the_hand_checked_totals() {
    let lines = lines_from_fixture();
    // Concrete wall: (30 − 2.0 m² window) × 0.2 m = 5.6 m³. Block wall: 40 × 0.1 = 4.0.
    assert!((quantity(&lines, "WV-09", "all") - 9.6).abs() < 1e-9);
    assert!((quantity(&lines, "CV-10", "all") - 5.6).abs() < 1e-9);
    // Cast-in-situ concrete by grade: the gross 6.0 m³ of the concrete wall.
    assert!((quantity(&lines, "CO-03", "C25") - 6.0).abs() < 1e-9);
}

#[test]
fn ifc_rule_lines_trace_back_to_the_wall_guids() {
    let lines = lines_from_fixture();
    let net_walls = lines
        .iter()
        .find(|l| l.rule_id == "WV-09")
        .expect("WV-09 line");
    assert!(net_walls.source_ids.contains(&"wall-guid-0001".to_string()));
    assert!(net_walls.source_ids.contains(&"wall-guid-0002".to_string()));
}

#[test]
fn ifc_rule_lines_export_and_pass_the_schema() {
    let lines = lines_from_fixture();
    let json = to_json(&lines).expect("json");
    validate_json(&json).expect("schema");
    assert!(to_csv(&lines).expect("csv").lines().count() > 1);
}
