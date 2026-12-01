// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Material layers and openings from the committed IFC4 fixture
//! `test-data/ifc/openings-materials.ifc`.

#![allow(clippy::expect_used)]

use tpt_c_ids::IdFactory;
use tpt_c_ifc::{openings, parse, to_model};
use tpt_c_model::{Project, Quantity};

fn fixture() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../test-data/ifc/openings-materials.ifc"
    );
    std::fs::read_to_string(path).expect("fixture exists")
}

fn model() -> Project {
    let doc = parse(&fixture()).expect("fixture parses");
    to_model(&doc).expect("fixture maps to the model")
}

#[test]
fn walls_carry_their_material_layers_and_thicknesses() {
    let project = model();
    let concrete = project
        .elements
        .iter()
        .find(|e| e.name == "Concrete wall")
        .expect("concrete wall");
    assert_eq!(concrete.material_layers.len(), 1);
    assert_eq!(concrete.material_layers[0].material, "Concrete C25");
    assert!((concrete.material_layers[0].thickness.meters() - 0.2).abs() < 1e-12);

    let block = project
        .elements
        .iter()
        .find(|e| e.name == "Block wall")
        .expect("block wall");
    assert_eq!(block.material_layers[0].material, "Block 190");
    assert!((block.material_layers[0].thickness.meters() - 0.1).abs() < 1e-12);
}

#[test]
fn quantities_read_their_names_and_values_from_the_spec_positions() {
    let project = model();
    let concrete = project
        .elements
        .iter()
        .find(|e| e.name == "Concrete wall")
        .expect("concrete wall");
    let quantities: Vec<(&str, f64)> = concrete
        .quantity_sets
        .iter()
        .flat_map(|s| s.quantities.iter())
        .map(|q| (q.name.as_str(), q.quantity.base_value()))
        .collect();
    assert!(quantities.contains(&("NetArea", 30.0)), "{quantities:?}");
    assert!(quantities.contains(&("GrossVolume", 6.0)), "{quantities:?}");
    assert!(matches!(
        concrete.quantity_sets[0].quantities[0].quantity,
        Quantity::Area(_)
    ));
}

#[test]
fn openings_point_at_their_host_element_and_carry_their_area() {
    let doc = parse(&fixture()).expect("fixture parses");
    let found = openings(&doc).expect("openings resolve");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].host,
        IdFactory::deterministic_element("wall-guid-0001")
    );
    assert_eq!(found[0].guid, "opening-guid-0001");
    assert_eq!(found[0].area_m2, Some(2.0));

    // The host id matches the id the model gives the wall, so joins line up.
    let project = model();
    assert!(project.elements.iter().any(|e| e.id == found[0].host));
}

#[test]
fn an_opening_without_an_area_quantity_reports_none() {
    let text = fixture().replace(
        "#18=IFCRELDEFINESBYPROPERTIES('rel-qto-opening-1',$,$,$,(#4),#17);",
        "",
    );
    let doc = parse(&text).expect("still parses");
    let found = openings(&doc).expect("openings resolve");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].area_m2, None);
}
