// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The committed IFC2x3 sample `test-data/ifc/walls-openings-ifc2x3.ifc`: standard-case
//! walls and a slab, a two-layer and a one-layer material set, an opening in a wall, and
//! base quantities. It has no shape geometry, so only the model and relation readers run.

#![allow(clippy::expect_used)]

use tpt_c_ids::IdFactory;
use tpt_c_ifc::{openings, parse, subtract_openings, to_model};
use tpt_c_model::Quantity;

fn fixture() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../test-data/ifc/walls-openings-ifc2x3.ifc"
    );
    std::fs::read_to_string(path).expect("fixture exists")
}

#[test]
fn standard_case_classes_become_walls_and_slabs() {
    let project = to_model(&parse(&fixture()).expect("parses")).expect("converts");
    let mut cats: Vec<&str> = project
        .elements
        .iter()
        .map(|e| e.category.as_str())
        .collect();
    cats.sort_unstable();
    assert_eq!(cats, vec!["Slab", "Wall", "Wall"]);
}

#[test]
fn walls_sit_in_their_storeys() {
    let project = to_model(&parse(&fixture()).expect("parses")).expect("converts");
    let cladding = project
        .elements
        .iter()
        .find(|e| e.name == "Cladding wall")
        .expect("cladding wall");
    assert_eq!(cladding.storey_id.as_deref(), Some("Level 1"));
    let partition = project
        .elements
        .iter()
        .find(|e| e.name == "Partition wall")
        .expect("partition wall");
    assert_eq!(partition.storey_id.as_deref(), Some("Level 2"));
}

#[test]
fn material_layer_sets_keep_their_order_and_thicknesses() {
    let project = to_model(&parse(&fixture()).expect("parses")).expect("converts");
    let cladding = project
        .elements
        .iter()
        .find(|e| e.name == "Cladding wall")
        .expect("cladding wall");
    let layers: Vec<(&str, f64)> = cladding
        .material_layers
        .iter()
        .map(|l| (l.material.as_str(), l.thickness.meters()))
        .collect();
    assert_eq!(layers, vec![("Concrete C30", 0.2), ("Mineral wool", 0.05)]);
    let partition = project
        .elements
        .iter()
        .find(|e| e.name == "Partition wall")
        .expect("partition wall");
    assert_eq!(partition.material_layers.len(), 1);
}

#[test]
fn base_quantities_are_read() {
    let project = to_model(&parse(&fixture()).expect("parses")).expect("converts");
    let cladding = project
        .elements
        .iter()
        .find(|e| e.name == "Cladding wall")
        .expect("cladding wall");
    let net_area = cladding
        .quantity_sets
        .iter()
        .flat_map(|s| &s.quantities)
        .find(|q| q.name == "NetArea")
        .expect("NetArea present");
    assert!(
        matches!(net_area.quantity, Quantity::Area(a) if (a.square_meters() - 40.0).abs() < 1e-9)
    );
}

#[test]
fn the_opening_names_its_host_and_carries_its_area() {
    let doc = parse(&fixture()).expect("parses");
    let found = openings(&doc).expect("openings read");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].host,
        IdFactory::deterministic_element("2x3-wall-0001")
    );
    assert!((found[0].area_m2.expect("area") - 0.54).abs() < 1e-9);
}

#[test]
fn subtraction_reports_the_opening_because_the_fixture_has_no_geometry() {
    let doc = parse(&fixture()).expect("parses");
    let report = subtract_openings(&doc);
    assert!(report.elements.is_empty());
    assert_eq!(report.skipped.len(), 1);
    assert!(report.skipped[0].contains("no supported geometry"));
}
