// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Relationship handling, malformed relationship input, and parse scale for the
//! IFC (STEP) parser. The large generated file is an ignored benchmark: run it
//! with `cargo test -p tpt-c-ifc --release -- --ignored --nocapture`.

#![allow(clippy::expect_used)]

use std::fmt::Write as _;

use tpt_c_ifc::{openings, parse, to_model};
use tpt_c_model::Quantity;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../test-data/ifc/openings-materials.ifc"
);

fn fixture() -> String {
    std::fs::read_to_string(FIXTURE).expect("fixture exists")
}

/// Generate an IFC4 file with `walls` walls, each with a net area quantity set.
fn generated_walls(walls: usize) -> String {
    let mut out = String::with_capacity(walls * 220);
    out.push_str(
        "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCPROJECT('project-bench',$,'Bench',$,$,$,$,$,$);\n",
    );
    for i in 0..walls {
        let base = 2 + 4 * i;
        let (wall, qa, eq, rel) = (base, base + 1, base + 2, base + 3);
        let _ = writeln!(out, "#{wall}=IFCWALL('wall-{i}',$,'Wall {i}',$,$,$,$,$,$);");
        let _ = writeln!(
            out,
            "#{qa}=IFCQUANTITYAREA('NetArea',$,$,{}.,$);",
            1 + i % 40
        );
        let _ = writeln!(
            out,
            "#{eq}=IFCELEMENTQUANTITY('qto-{i}',$,'Qto_WallBaseQuantities',$,$,(#{qa}));"
        );
        let _ = writeln!(
            out,
            "#{rel}=IFCRELDEFINESBYPROPERTIES('rel-{i}',$,$,$,(#{wall}),#{eq});"
        );
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    out
}

#[test]
fn generated_walls_convert_with_their_quantities() {
    let doc = parse(&generated_walls(50)).expect("generated file parses");
    let project = to_model(&doc).expect("generated file converts");
    assert_eq!(project.elements.len(), 50);
    let first = &project.elements[0];
    let area = first
        .quantity_sets
        .iter()
        .flat_map(|s| &s.quantities)
        .find(|q| q.name == "NetArea")
        .expect("NetArea present");
    assert!(matches!(area.quantity, Quantity::Area(_)));
}

#[test]
fn ifc2x3_standard_case_classes_map_to_categories() {
    let src = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC2X3'));\nENDSEC;\nDATA;\n\
        #1=IFCPROJECT('p',$,'P',$,$,$,$,$,$);\n\
        #2=IFCWALLSTANDARDCASE('w1',$,'W',$,$,$,$,$);\n\
        #3=IFCSLABSTANDARDCASE('s1',$,'S',$,$,$,$,$);\n\
        #4=IFCCOLUMNSTANDARDCASE('c1',$,'C',$,$,$,$,$);\n\
        #5=IFCFOOTING('f1',$,'F',$,$,$,$,$,$);\n\
        ENDSEC;\nEND-ISO-10303-21;\n";
    let doc = parse(src).expect("parses");
    let project = to_model(&doc).expect("converts");
    let mut cats: Vec<&str> = project
        .elements
        .iter()
        .map(|e| e.category.as_str())
        .collect();
    cats.sort_unstable();
    assert_eq!(cats, vec!["Column", "Footing", "Slab", "Wall"]);
}

#[test]
fn opening_with_missing_host_is_an_error_not_a_panic() {
    // The void relation names host #99, which does not exist.
    let src = fixture().replace(
        "IFCRELVOIDSELEMENT('rel-void-0001',$,$,$,#2,#4)",
        "IFCRELVOIDSELEMENT('rel-void-0001',$,$,$,#99,#4)",
    );
    let doc = parse(&src).expect("the file still parses");
    assert!(openings(&doc).is_err());
}

#[test]
fn material_relation_to_missing_layer_set_gives_no_layers() {
    // The usage points at #50, which does not exist: the wall keeps no layers.
    let src = fixture().replace(
        "IFCRELASSOCIATESMATERIAL('rel-mat-0001',$,$,$,(#2),#9)",
        "IFCRELASSOCIATESMATERIAL('rel-mat-0001',$,$,$,(#2),#50)",
    );
    let doc = parse(&src).expect("parses");
    let project = to_model(&doc).expect("converts without the layer set");
    let wall = project
        .elements
        .iter()
        .find(|e| e.name == "Concrete wall")
        .expect("wall present");
    assert!(wall.material_layers.is_empty());
}

#[test]
fn every_prefix_of_the_relationship_fixture_is_handled_without_panic() {
    let full = fixture();
    for end in 0..=full.len() {
        if !full.is_char_boundary(end) {
            continue;
        }
        if let Ok(doc) = parse(&full[..end]) {
            let _ = openings(&doc);
            let _ = to_model(&doc);
        }
    }
}

/// Parse and convert a 20,000-wall IFC4 file, and print the timings.
#[test]
#[ignore = "benchmark: run in release mode"]
fn parse_benchmark_20k_walls() {
    let src = generated_walls(20_000);
    let start = std::time::Instant::now();
    let doc = parse(&src).expect("parses");
    let parsed = start.elapsed();
    let project = to_model(&doc).expect("converts");
    let total = start.elapsed();
    println!(
        "{} bytes, {} elements: parse {:?}, parse+to_model {:?}",
        src.len(),
        project.elements.len(),
        parsed,
        total
    );
    assert_eq!(project.elements.len(), 20_000);
}
