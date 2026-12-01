// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The generic pack must reproduce the built-in rules on the same model.

#![allow(clippy::expect_used)]

use std::collections::BTreeMap;

use tpt_c_qto_pack::{run, Inputs, Pack, GENERIC_PACK_JSON};
use tpt_c_qto_rules_nz::{model_rules, Opening};

#[test]
fn generic_pack_matches_builtin_rules_on_the_ifc_fixture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../test-data/ifc/openings-materials.ifc"
    );
    let text = std::fs::read_to_string(path).expect("fixture");
    let doc = tpt_c_ifc::parse(&text).expect("parses");
    let project = tpt_c_ifc::to_model(&doc).expect("maps");
    let openings: Vec<tpt_c_qto_pack::SampleOpening> = tpt_c_ifc::openings(&doc)
        .expect("openings")
        .into_iter()
        .filter_map(|o| {
            o.area_m2
                .map(|area| tpt_c_qto_pack::SampleOpening { host: o.host, area })
        })
        .collect();
    let builtin_openings: Vec<Opening> = openings
        .iter()
        .map(|o| Opening {
            host: o.host,
            area: o.area,
        })
        .collect();

    let pack = Pack::from_bytes(GENERIC_PACK_JSON.as_bytes()).expect("generic pack");
    let inputs = Inputs {
        project: &project,
        openings: &openings,
        grids: None,
    };
    let packed = run(&pack, &inputs).expect("pack runs").lines;
    let builtin = model_rules(&project, &builtin_openings, 2.0).expect("builtin runs");

    let index = |lines: &[tpt_c_qto_rules_nz::RuleLine]| -> BTreeMap<(String, String), f64> {
        lines
            .iter()
            .filter(|l| !l.rule_id.starts_with("EW"))
            .map(|l| ((l.rule_id.clone(), l.key.clone()), l.quantity))
            .collect()
    };
    let (a, b) = (index(&packed), index(&builtin));
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    for (k, v) in &b {
        assert!(
            (a[k] - v).abs() < 1e-9,
            "{k:?}: pack {} vs builtin {v}",
            a[k]
        );
    }
}
