# 24. Check a model with constraint rules

> **Crates used:** `tpt-c-model`, `tpt-c-verify`, `tpt-c-events`

`tpt-c-verify` runs a versioned rule set over a model, element by element, and
returns a report that names the rule set and its version. This recipe uses **made-up
example checks** (a minimum wall area, a required material, and a required fire-rating
property). They are not a code requirement. Real compliance rules need their clause
text checked by a qualified person, and the engine does not ship them.

## Cargo.toml

```toml
[dependencies]
tpt-c-core = "0.1"
tpt-c-model = "0.1"
tpt-c-units = "0.1"
tpt-c-verify = "0.1"
uuid = "1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_core::{ElementId, ProjectId};
use tpt_c_model::{Element, MaterialLayer, NamedQuantity, Project, Property, PropertySet, PropertyValue, Quantity, QuantitySet};
use tpt_c_units::{Area, Length};
use tpt_c_verify::{compliance_event, verify, Constraint, Rule, RuleSet, RuleSetMeta};
use uuid::Uuid;

fn wall(n: u128, area: f64, material: Option<&str>, fire_rating: Option<&str>) -> Element {
    Element {
        id: ElementId::from_uuid(Uuid::from_u128(n)),
        name: format!("Wall {n}"),
        category: "Wall".into(),
        storey_id: None,
        material_layers: material
            .map(|m| {
                vec![MaterialLayer {
                    material: m.into(),
                    thickness: Length::from_meters(0.2),
                }]
            })
            .unwrap_or_default(),
        property_sets: fire_rating
            .map(|r| {
                vec![PropertySet {
                    name: "Pset_WallCommon".into(),
                    properties: vec![Property {
                        name: "FireRating".into(),
                        value: PropertyValue::Text(r.into()),
                    }],
                }]
            })
            .unwrap_or_default(),
        quantity_sets: vec![QuantitySet {
            name: "Qto_WallBaseQuantities".into(),
            quantities: vec![NamedQuantity {
                name: "NetArea".into(),
                quantity: Quantity::Area(Area::from_square_meters(area)),
            }],
        }],
        classification: None,
        external_id: None,
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut project = Project::new(ProjectId::nil(), "Demo block");
    project.add_element(wall(1, 12.0, Some("Concrete C25"), Some("FRL 60/60/60")));
    project.add_element(wall(2, 3.0, Some("Block 190"), None));
    project.add_element(wall(3, 9.0, None, None));

    // Versioned metadata: the report carries these, so every outcome is traceable.
    let mut set = RuleSet::new(RuleSetMeta {
        id: "demo-wall-checks".into(),
        version: "0.1.0".into(),
        title: "Example wall checks (not a code requirement)".into(),
        source: "example only".into(),
    })?;
    set.add(Rule::constraint(
        "W1",
        "Walls have at least 5 m² net area",
        Some("Wall"),
        Constraint::MinQuantity {
            name: "NetArea".into(),
            min: 5.0,
        },
    )?)?;
    set.add(Rule::constraint(
        "W2",
        "Walls record a material",
        Some("Wall"),
        Constraint::RequiredMaterial,
    )?)?;
    set.add(Rule::constraint(
        "W3",
        "Walls record a fire rating",
        Some("Wall"),
        Constraint::RequiredProperty {
            name: "FireRating".into(),
        },
    )?)?;

    let report = verify(&project, &set);
    println!(
        "{} v{}: {} passed, {} failed, compliant: {}",
        report.rule_set_id,
        report.rule_set_version,
        report.passed,
        report.failed,
        report.is_compliant()
    );
    for failure in report.failures() {
        if let tpt_c_verify::Outcome::Fail { reason } = &failure.outcome {
            println!("  {} on {}: {}", failure.rule_id, failure.element, reason);
        }
    }

    // The audit event records the rule-set version with the counts.
    println!("{:?}", compliance_event(&report));
    Ok(())
}
```

## What to expect

Three walls, three example checks: nine results. Wall 1 passes all three. Wall 2 is
3 m², so it fails `W1`, and it has no fire rating, so it fails `W3`. Wall 3 has no
material and no fire rating, so it fails `W2` and `W3`. In total: 5 results pass and
4 fail, so the report is not compliant. It lists the four failures with reasons, and
the audit event records the rule-set version `0.1.0` with those counts.

## Notes

- A rule that cannot be written as a constraint takes a closure, with `Rule::custom`.
- Keep the rule-set `source` field honest. Leave it as `not yet confirmed` until the
  clause text has been checked.
