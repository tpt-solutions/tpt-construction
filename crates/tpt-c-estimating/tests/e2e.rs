// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! End-to-end vertical-slice test: model → takeoff → cost items → estimate → xlsx.
//!
//! Uses the golden cost database in `test-data/golden/rates.csv` and a synthetic
//! model, exercising the full pipeline the `tpt estimate` CLI runs.

// Integration test: panicking on setup failure is the test's failure mode.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::path::{Path, PathBuf};

use tpt_c_classification::{Classification, ClassificationSystem};
use tpt_c_core::ProjectId;
use tpt_c_cost::{CostCode, CostDatabase};
use tpt_c_estimating::EstimateBuilder;
use tpt_c_ids::IdFactory;
use tpt_c_model::{Element, Project, PropertySet, PropertyValue, Quantity, QuantitySet};
use tpt_c_quantities::TakeoffEngine;
use tpt_c_units::{Area, Volume};

/// Directory holding the committed golden fixtures (`test-data/golden`).
fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace root")
        .join("test-data/golden")
}

/// The committed cost database, loaded from `rates.csv` so the fixture and
/// the tests cannot drift apart.
fn golden_rates() -> CostDatabase {
    let f = std::fs::File::open(golden_dir().join("rates.csv")).expect("golden rates.csv present");
    tpt_c_csv::read_cost_database(f).expect("parse golden rates.csv")
}

/// The committed model, loaded from `sample-model.json`.
fn golden_project() -> Project {
    let json = std::fs::read_to_string(golden_dir().join("sample-model.json"))
        .expect("golden sample-model.json present");
    serde_json::from_str(&json).expect("parse golden sample-model.json")
}

fn sample_project() -> Project {
    let mut p = Project::new(ProjectId::nil(), "Golden Demo");
    let slab = Element::new(IdFactory::element(), "SLAB-1", "Slab")
        .classified(Classification::new(
            ClassificationSystem::MasterFormat,
            "03 30 00",
        ))
        .with_quantity_set(
            QuantitySet::new("BaseQuantities")
                .with(
                    "GrossVolume",
                    Quantity::Volume(Volume::from_cubic_yards(10.0)),
                )
                .with(
                    "FormworkArea",
                    Quantity::Area(Area::from_square_feet(400.0)),
                ),
        );
    p.add_element(slab);

    let wall = Element::new(IdFactory::element(), "WALL-1", "Wall")
        .classified(Classification::new(
            ClassificationSystem::MasterFormat,
            "09 30 00",
        ))
        .with_property_set(PropertySet::new("R").with("RebarSize", PropertyValue::Number(5.0)))
        .with_quantity_set(
            QuantitySet::new("Q")
                .with("PaintArea", Quantity::Area(Area::from_square_feet(300.0)))
                .with(
                    "RebarLength",
                    Quantity::Length(tpt_c_units::Length::from_meters(20.0)),
                ),
        );
    p.add_element(wall);
    p
}

#[test]
fn model_to_estimate_pipeline() {
    let project = sample_project();
    let takeoff = TakeoffEngine::new().run(&project);
    assert_eq!(takeoff.items.len(), 2);

    let estimate = EstimateBuilder::new("Golden Estimate", "USD")
        .with_database(golden_rates())
        .from_takeoff(&takeoff)
        .expect("estimate builds");

    // Priced lines include derived quantities (slab concrete + formwork, wall
    // paint + rebar weight). At least three, all with positive extensions.
    assert!(estimate.line_items.len() >= 3);
    for line in &estimate.line_items {
        assert!(line.extension.amount() > 0.0);
    }
    let totals = estimate.totals().expect("totals");
    assert!(totals.subtotal.amount() > 0.0);
    assert!(totals.total.amount() > totals.subtotal.amount());
}

#[test]
fn estimate_writes_xlsx() {
    let project = sample_project();
    let takeoff = TakeoffEngine::new().run(&project);
    let estimate = EstimateBuilder::new("Golden Estimate", "USD")
        .with_database(golden_rates())
        .from_takeoff(&takeoff)
        .unwrap();

    let out = std::env::temp_dir().join("tpt_e2e_golden.xlsx");
    tpt_c_xlsx::write_estimate(&out, &estimate).expect("write xlsx");
    assert!(out.exists());
    let _ = std::fs::remove_file(&out);
}

/// Remove every `id` key so that freshly generated (time-based) identifiers do
/// not make otherwise identical models compare unequal.
fn strip_ids(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            map.remove("id");
            map.values_mut().for_each(strip_ids);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(strip_ids),
        _ => {}
    }
}

#[test]
fn golden_model_json_matches_test_model() {
    // The committed model must match the synthetic model the other tests build
    // in code. Compare; never rewrite the fixture from a test run.
    let mut committed = serde_json::to_value(golden_project()).expect("to_value");
    let mut built = serde_json::to_value(sample_project()).expect("to_value");
    strip_ids(&mut committed);
    strip_ids(&mut built);
    assert_eq!(committed, built);
}

#[test]
fn golden_rates_csv_loads() {
    // The committed golden file must round-trip through the CSV loader.
    let db = golden_rates();
    assert!(db.get("03 30 00").is_some());
    let code = CostCode::from_classification(&Classification::new(
        ClassificationSystem::MasterFormat,
        "03 30 00",
    ));
    assert_eq!(db.get(&code.code).unwrap().rate.amount(), 120.0);
}

/// Parsed contents of the first worksheet: `(cell reference, value)` pairs,
/// with shared-string indices resolved to their text.
fn sheet_cells(path: &Path) -> Vec<(String, String)> {
    use quick_xml::events::Event;

    /// Read one zip entry as text, or `None` if the package lacks it.
    fn read_entry(path: &Path, name: &str) -> Option<String> {
        let parts = tpt_c_xlsx::read_package(&std::fs::read(path).expect("read xlsx"))
            .expect("valid package");
        let (_, data) = parts.into_iter().find(|(n, _)| n == name)?;
        Some(String::from_utf8(data).expect("utf-8 entry"))
    }

    // Shared strings (golden files): each <si> concatenates its <t> runs.
    // The writer stores text inline as `t="str"`, so this table may be absent.
    let mut strings: Vec<String> = Vec::new();
    let shared_xml = read_entry(path, "xl/sharedStrings.xml").unwrap_or_default();
    let mut reader = quick_xml::Reader::from_str(&shared_xml);
    let (mut in_si, mut in_t) = (false, false);
    let mut current = String::new();
    loop {
        match reader.read_event().expect("well-formed sharedStrings") {
            Event::Eof => break,
            Event::Start(e) => match e.local_name().as_ref() {
                "si" => {
                    in_si = true;
                    current.clear();
                }
                "t" if in_si => in_t = true,
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                "si" => {
                    in_si = false;
                    strings.push(std::mem::take(&mut current));
                }
                "t" => in_t = false,
                _ => {}
            },
            Event::Text(t) if in_t => {
                current.push_str(&t.xml10_content());
            }
            _ => {}
        }
    }

    // Worksheet cells.
    let mut cells = Vec::new();
    let sheet_xml = read_entry(path, "xl/worksheets/sheet1.xml").expect("sheet1 present");
    let mut reader = quick_xml::Reader::from_str(&sheet_xml);
    let (mut cell_ref, mut is_shared, mut in_v, mut in_inline) =
        (String::new(), false, false, false);
    let mut value = String::new();
    loop {
        match reader.read_event().expect("well-formed sheet") {
            Event::Eof => break,
            Event::Start(e) if e.local_name().as_ref() == "c" => {
                cell_ref.clear();
                is_shared = false;
                value.clear();
                for attr in e.attributes().flatten() {
                    match attr.key.as_ref() {
                        "r" => {
                            cell_ref = attr
                                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .expect("cell ref")
                                .into_owned()
                        }
                        "t" => {
                            is_shared = attr
                                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .expect("cell type")
                                == "s"
                        }
                        _ => {}
                    }
                }
            }
            Event::Start(e) if e.local_name().as_ref() == "v" => in_v = true,
            // Inline strings (what the writer emits) keep their text in <is><t>.
            Event::Start(e) if e.local_name().as_ref() == "t" => in_inline = true,
            Event::End(e) if e.local_name().as_ref() == "t" => in_inline = false,
            Event::End(e) if e.local_name().as_ref() == "v" => in_v = false,
            Event::End(e) if e.local_name().as_ref() == "c" => {
                let text = if is_shared {
                    let idx: usize = value.parse().expect("shared-string index");
                    strings[idx].clone()
                } else {
                    value.clone()
                };
                cells.push((cell_ref.clone(), text));
            }
            Event::Text(t) if in_v || in_inline => value.push_str(&t.xml10_content()),
            _ => {}
        }
    }
    cells
}

#[test]
fn golden_estimate_xlsx_matches_pipeline() {
    // Reproduce `tpt estimate test-data/golden/sample-model.json --cost-db
    // test-data/golden/rates.csv` and compare its worksheet with the committed
    // `estimate.xlsx`. Numbers are compared with a relative tolerance because
    // the committed file stores full-precision floats, not byte-identical XML.
    let project = golden_project();
    let estimate = EstimateBuilder::new(format!("Estimate — {}", project.name), "USD")
        .for_project(&project)
        .with_database(golden_rates())
        .from_project(&project)
        .expect("estimate builds");

    let out = std::env::temp_dir().join(format!("tpt_golden_{}.xlsx", std::process::id()));
    tpt_c_xlsx::write_estimate(&out, &estimate).expect("write xlsx");
    let actual = sheet_cells(&out);
    let _ = std::fs::remove_file(&out);

    let expected = sheet_cells(&golden_dir().join("estimate.xlsx"));
    assert_eq!(
        actual.len(),
        expected.len(),
        "cell count differs: actual {actual:?} vs golden {expected:?}"
    );
    for ((a_ref, a_val), (e_ref, e_val)) in actual.iter().zip(&expected) {
        assert_eq!(a_ref, e_ref, "cell layout differs");
        match (a_val.parse::<f64>(), e_val.parse::<f64>()) {
            (Ok(a), Ok(e)) => assert!(
                (a - e).abs() <= 1e-9 * e.abs().max(1.0),
                "{a_ref}: actual {a} vs golden {e}"
            ),
            _ => assert_eq!(a_val, e_val, "{a_ref}"),
        }
    }
}
