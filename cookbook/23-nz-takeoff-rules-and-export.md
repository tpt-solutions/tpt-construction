# 23. Run the NZ takeoff rules and export the lines

> **Crates used:** `tpt-c-model`, `tpt-c-qto-rules-nz`, `tpt-c-qto-export`

The takeoff rules turn a neutral model into quantity lines, and each line carries the
IFC GUIDs (or other external ids) of the elements behind it. The export crate writes
those lines as JSON, CSV, a purchase-order CSV, or an HTML report. This recipe builds a
two-wall model in code, so it runs without a file. In a project, read the model with
`serde_json::from_str` on `std::fs::read_to_string("model.json")?`.

The standard reference on every line is not yet confirmed. Treat the output as takeoff
convention, not a compliance statement.

## Cargo.toml

```toml
[dependencies]
tpt-c-core = "0.1"
tpt-c-ids = "0.1"
tpt-c-model = "0.1"
tpt-c-qto-export = "0.1"
tpt-c-qto-rules-nz = "0.1"
tpt-c-units = "0.1"
uuid = "1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_core::{ElementId, ProjectId};
use tpt_c_ids::ExternalId;
use tpt_c_model::{Element, MaterialLayer, NamedQuantity, Project, Quantity, QuantitySet};
use tpt_c_qto_export::{to_csv, to_html, to_json, validate_json};
use tpt_c_qto_rules_nz::{model_rules, Opening};
use tpt_c_units::{Area, Length, Volume};
use uuid::Uuid;

/// A wall element with a net area, a net side area, a gross volume and one material.
fn wall(n: u128, guid: &str, material: &str, thickness: f64, area: f64, volume: f64) -> Element {
    Element {
        id: ElementId::from_uuid(Uuid::from_u128(n)),
        name: format!("Wall {n}"),
        category: "Wall".into(),
        storey_id: None,
        material_layers: vec![MaterialLayer {
            material: material.into(),
            thickness: Length::from_meters(thickness),
        }],
        property_sets: Vec::new(),
        quantity_sets: vec![QuantitySet {
            name: "Qto_WallBaseQuantities".into(),
            quantities: vec![
                NamedQuantity {
                    name: "NetArea".into(),
                    quantity: Quantity::Area(Area::from_square_meters(area)),
                },
                NamedQuantity {
                    name: "NetSideArea".into(),
                    quantity: Quantity::Area(Area::from_square_meters(area)),
                },
                NamedQuantity {
                    name: "GrossVolume".into(),
                    quantity: Quantity::Volume(Volume::from_cubic_meters(volume)),
                },
            ],
        }],
        classification: None,
        external_id: Some(ExternalId::IfcGuid(guid.into())),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut project = Project::new(ProjectId::nil(), "Demo block");
    let concrete = wall(1, "0YvctVUKr0kugbFTf53O9L", "Concrete C25", 0.2, 30.0, 6.0);
    let block = wall(2, "1ZvctVUKr0kugbFTf53O9M", "Block 190", 0.1, 40.0, 4.0);
    let (concrete_id, block_id) = (concrete.id, block.id);
    project.add_element(concrete);
    project.add_element(block);

    // A 2.0 m² window in the concrete wall. The 0.5 m² door below is too small to deduct.
    let openings = vec![
        Opening {
            host: concrete_id,
            area: 2.0,
        },
        Opening {
            host: concrete_id,
            area: 0.5,
        },
    ];
    let _ = block_id;

    let lines = model_rules(&project, &openings, 2.0)?;
    for line in &lines {
        println!(
            "{:<6} {:<10} {:>8.2} {:<3} sources: {}",
            line.rule_id,
            line.key,
            line.quantity,
            line.unit,
            line.source_ids.join(", ")
        );
    }

    // Export, and check the JSON against the schema before anyone reads it.
    let json = to_json(&lines)?;
    validate_json(&json)?;
    println!("\nJSON envelope validates ({} bytes)", json.len());
    println!("\n{}", to_csv(&lines)?);
    let html = to_html("Demo block takeoff", &lines)?;
    println!("HTML report: {} bytes", html.len());
    Ok(())
}
```

## What to expect

The concrete wall nets to 30 − 2.0 = 28 m² × 0.2 m = 5.6 m³. The block wall nets to
40 m² × 0.1 m = 4.0 m³. Walls total 9.6 m³ (`WV-09`), and concrete totals 5.6 m³
(`CV-10`). The cast-in-situ concrete by grade (`CO-03`) is the gross 6.0 m³ of the
concrete wall. The 0.5 m² door stays in, because openings must be above 1.0 m² to be
deducted. Each line lists the GUID of the wall it came from.

## Notes

- The rules take openings as an explicit list, because the neutral model does not
  carry openings yet. Build the list from your IFC openings, or from a schedule.
- Earthworks (`EW-01`, `EW-02`) need two elevation grids, so `model_rules` does not
  run them. Call `tpt_c_qto_rules_nz::earthworks` with the grids.
- The command line runs the same rules: `tpt qto model.json --openings openings.json --format csv`.
