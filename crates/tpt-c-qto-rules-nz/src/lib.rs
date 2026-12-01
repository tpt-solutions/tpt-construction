// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Versioned quantity takeoff rules for New Zealand projects.
//!
//! Each rule is a template with an id and a version. It reads a neutral
//! [`tpt_c_model::Project`] (and, for earthworks, two elevation grids), and returns
//! [`RuleLine`]s. Every line carries the source identifiers (IFC GUIDs or other
//! external ids) of the elements it came from, so a total can be traced back.
//!
//! Rule set `0.1.0` has ten rules:
//!
//! | Id | Quantity | Unit |
//! |---|---|---|
//! | `EW-01` | Earthworks cut | m³ |
//! | `EW-02` | Earthworks fill | m³ |
//! | `CO-03` | Cast-in-situ concrete by grade | m³ |
//! | `CO-04` | Precast concrete by grade | m³ |
//! | `FW-05` | Soffit formwork by element type | m² |
//! | `FW-06` | Side formwork by element type | m² |
//! | `FI-07` | Floor finishes by storey | m² |
//! | `FI-08` | Wall finishes by storey (both faces) | m² |
//! | `WV-09` | Net wall volume, openings deducted | m³ |
//! | `CV-10` | Net concrete volume, openings deducted | m³ |
//!
//! **Standard reference: not yet confirmed.** Each rule's `standard` field says so.
//! The NZS 4102 edition named in the todo has not been confirmed, so no rule cites
//! it. The rule definitions here are engineering conventions for takeoff, not a
//! statement of code compliance.
//!
//! Some splits are design choices awaiting confirmation: cast-in-situ against precast
//! (by category name `Precast…`), soffit against side formwork (by element category),
//! and the face count used for wall finishes (two). They are fixed in the rules and
//! tested, so changing one means bumping the rule's version.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use tpt_c_core::ElementId;
use tpt_c_earthwork::{surface_volumes, ElevationGrid, GridError};
use tpt_c_model::{Element, Project};
use tpt_c_qto_query::{net_wall_area, Column, OpeningColumns, QueryError, Table, WallColumns};

/// Version of this rule set. A change to any rule's definition bumps its version.
pub const RULE_SET_VERSION: &str = "0.1.0";

/// The standard reference note carried by each rule until it is confirmed.
pub const STANDARD_NOTE: &str =
    "Standard reference not yet confirmed (NZS 4102 edition to be confirmed); takeoff convention only";

/// Openings at or below this area, in square metres, are not deducted.
pub const MIN_OPENING_M2: f64 = tpt_c_qto_query::MIN_DEDUCTED_OPENING_M2;

/// Errors from running rules.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum RuleError {
    /// A wall has no material layer, so its thickness is unknown.
    #[error("wall `{0}` has no material layer, so its thickness is unknown")]
    MissingThickness(String),
    /// A query or table operation failed.
    #[error("query: {0}")]
    Query(#[from] QueryError),
    /// An elevation grid operation failed.
    #[error("grid: {0}")]
    Grid(#[from] GridError),
}

/// One line of a rule's output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleLine {
    /// Rule identifier, for example `CO-03`.
    pub rule_id: String,
    /// Rule version.
    pub rule_version: String,
    /// Grouping key (grade, storey, element type, or `all`).
    pub key: String,
    /// Quantity in `unit`.
    pub quantity: f64,
    /// Unit of the quantity.
    pub unit: String,
    /// Source identifiers of the elements behind the quantity, in element order.
    pub source_ids: Vec<String>,
    /// The standard reference note. See [`STANDARD_NOTE`].
    pub standard: String,
}

fn line(
    rule: &str,
    key: impl Into<String>,
    quantity: f64,
    unit: &str,
    sources: Vec<String>,
) -> RuleLine {
    RuleLine {
        rule_id: rule.to_string(),
        rule_version: RULE_SET_VERSION.to_string(),
        key: key.into(),
        quantity,
        unit: unit.to_string(),
        source_ids: sources,
        standard: STANDARD_NOTE.to_string(),
    }
}

/// The identifier used in outputs: the external id if the element has one, else its
/// internal id.
fn source_of(e: &Element) -> String {
    e.external_id
        .as_ref()
        .map(|x| x.value().to_string())
        .unwrap_or_else(|| e.id.to_string())
}

/// Quantity by name from an element's quantity sets, in canonical units.
fn quantity(e: &Element, name: &str) -> Option<f64> {
    e.quantity_sets
        .iter()
        .flat_map(|s| s.quantities.iter())
        .find(|q| q.name == name)
        .map(|q| q.quantity.base_value())
}

/// Thickness of the first material layer, in metres.
fn thickness(e: &Element) -> Option<f64> {
    e.material_layers.first().map(|l| l.thickness.meters())
}

fn material_name(e: &Element) -> Option<&str> {
    e.material_layers.first().map(|l| l.material.as_str())
}

fn is_concrete(e: &Element) -> bool {
    material_name(e).is_some_and(|m| m.to_ascii_lowercase().contains("concrete"))
}

fn is_precast(e: &Element) -> bool {
    e.category.to_ascii_lowercase().starts_with("precast")
}

/// The concrete grade from a material name, such as `C25` from `Concrete C25`.
fn grade(e: &Element) -> String {
    material_name(e)
        .and_then(|m| {
            m.split_whitespace().find(|t| {
                t.len() > 1 && t.starts_with('C') && t[1..].chars().all(|c| c.is_ascii_digit())
            })
        })
        .unwrap_or("unspecified")
        .to_string()
}

/// Storey of an element, from the containment of the project. Elements with no
/// storey are grouped under `none`.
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
    "none".to_string()
}

/// Rules EW-01 and EW-02: bank cut and fill between a surface and design grade.
///
/// # Errors
///
/// Returns [`RuleError::Grid`] if the grids do not share a geometry.
pub fn earthworks(
    surface: &ElevationGrid,
    design: &ElevationGrid,
) -> Result<Vec<RuleLine>, RuleError> {
    let v = surface_volumes(surface, design)?;
    Ok(vec![
        line("EW-01", "all", v.cut_m3, "m3", vec!["dem".into()]),
        line("EW-02", "all", v.fill_m3, "m3", vec!["dem".into()]),
    ])
}

/// Rule CO-03 (cast-in-situ) and CO-04 (precast): concrete volume by grade.
///
/// Uses each element's `GrossVolume` quantity. Only elements whose first material
/// layer names concrete are included.
pub fn concrete_by_grade(project: &Project) -> Vec<RuleLine> {
    let mut cast: std::collections::BTreeMap<String, (f64, Vec<String>)> = Default::default();
    let mut precast: std::collections::BTreeMap<String, (f64, Vec<String>)> = Default::default();
    for e in project.elements.iter().filter(|e| is_concrete(e)) {
        let Some(v) = quantity(e, "GrossVolume") else {
            continue;
        };
        let bucket = if is_precast(e) {
            &mut precast
        } else {
            &mut cast
        };
        let entry = bucket.entry(grade(e)).or_insert((0.0, Vec::new()));
        entry.0 += v;
        entry.1.push(source_of(e));
    }
    let mut out = Vec::new();
    for (g, (v, src)) in cast {
        out.push(line("CO-03", g, v, "m3", src));
    }
    for (g, (v, src)) in precast {
        out.push(line("CO-04", g, v, "m3", src));
    }
    out
}

/// Rule FW-05: soffit formwork, from `NetArea` of slab elements, by element type.
pub fn soffit_formwork(project: &Project) -> Vec<RuleLine> {
    group_by_category(
        project,
        "FW-05",
        "NetArea",
        |e| e.category == "Slab" && is_concrete(e),
        1.0,
    )
}

/// Rule FW-06: side formwork, from `NetSideArea` of concrete walls and columns, by
/// element type, for `faces` formed faces.
pub fn side_formwork(project: &Project, faces: f64) -> Vec<RuleLine> {
    group_by_category(
        project,
        "FW-06",
        "NetSideArea",
        |e| matches!(e.category.as_str(), "Wall" | "Column") && is_concrete(e),
        faces,
    )
}

/// Rule FI-07: floor finishes, from `NetArea` of slabs, by storey.
pub fn floor_finishes(project: &Project) -> Vec<RuleLine> {
    group_by_storey(project, "FI-07", "NetArea", |e| e.category == "Slab", 1.0)
}

/// Rule FI-08: wall finishes, from `NetSideArea` of walls, by storey, for both faces.
pub fn wall_finishes(project: &Project) -> Vec<RuleLine> {
    group_by_storey(
        project,
        "FI-08",
        "NetSideArea",
        |e| e.category == "Wall",
        2.0,
    )
}

fn group_by_category(
    project: &Project,
    rule: &str,
    quantity_name: &str,
    include: impl Fn(&Element) -> bool,
    factor: f64,
) -> Vec<RuleLine> {
    let mut groups: std::collections::BTreeMap<String, (f64, Vec<String>)> = Default::default();
    for e in project.elements.iter().filter(|e| include(e)) {
        let Some(v) = quantity(e, quantity_name) else {
            continue;
        };
        let entry = groups
            .entry(e.category.clone())
            .or_insert((0.0, Vec::new()));
        entry.0 += v * factor;
        entry.1.push(source_of(e));
    }
    groups
        .into_iter()
        .map(|(k, (v, src))| line(rule, k, v, "m2", src))
        .collect()
}

fn group_by_storey(
    project: &Project,
    rule: &str,
    quantity_name: &str,
    include: impl Fn(&Element) -> bool,
    factor: f64,
) -> Vec<RuleLine> {
    let mut groups: std::collections::BTreeMap<String, (f64, Vec<String>)> = Default::default();
    for e in project.elements.iter().filter(|e| include(e)) {
        let Some(v) = quantity(e, quantity_name) else {
            continue;
        };
        let entry = groups
            .entry(storey_of(project, e.id))
            .or_insert((0.0, Vec::new()));
        entry.0 += v * factor;
        entry.1.push(source_of(e));
    }
    groups
        .into_iter()
        .map(|(k, (v, src))| line(rule, k, v, "m2", src))
        .collect()
}

/// A rectangular opening in a wall. `area` is its face area in square metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    /// The wall the opening is in.
    pub host: ElementId,
    /// Face area of the opening, in square metres.
    pub area: f64,
}

/// Rules WV-09 (all walls) and CV-10 (concrete walls), net of openings above
/// [`MIN_OPENING_M2`].
///
/// Net wall area is the element's `NetArea` less the deductible openings, computed by
/// [`tpt_c_qto_query::net_wall_area`]. Net volume is that area times the first
/// material layer's thickness. Concrete volume also includes the `GrossVolume` of
/// concrete slabs, which have no openings to deduct.
///
/// # Errors
///
/// Returns [`RuleError::MissingThickness`] for a wall with no material layer, and
/// [`RuleError::Query`] for table errors.
pub fn net_walls(
    project: &Project,
    openings: &[Opening],
) -> Result<(Vec<RuleLine>, Vec<RuleLine>), RuleError> {
    let walls: Vec<&Element> = project
        .elements
        .iter()
        .filter(|e| e.category == "Wall" && quantity(e, "NetArea").is_some())
        .collect();
    let mut wall_ids = Vec::with_capacity(walls.len());
    let mut sources = Vec::with_capacity(walls.len());
    let mut materials = Vec::with_capacity(walls.len());
    let mut gross = Vec::with_capacity(walls.len());
    let mut thick = Vec::with_capacity(walls.len());
    for w in &walls {
        let t = thickness(w).ok_or_else(|| RuleError::MissingThickness(source_of(w)))?;
        wall_ids.push(w.id.to_string());
        sources.push(source_of(w));
        materials.push(material_name(w).unwrap_or("").to_string());
        gross.push(quantity(w, "NetArea").unwrap_or(0.0));
        thick.push(t);
    }
    let mut wall_table = Table::new("walls", walls.len());
    wall_table.add_column("wall_id", Column::Text(wall_ids.clone()))?;
    wall_table.add_column("source_id", Column::Text(sources.clone()))?;
    wall_table.add_column("gross_area", Column::F64(gross))?;
    wall_table.add_column("material", Column::Text(materials.clone()))?;

    let mut opening_table = Table::new("openings", openings.len());
    opening_table.add_column(
        "host",
        Column::Text(openings.iter().map(|o| o.host.to_string()).collect()),
    )?;
    opening_table.add_column(
        "area",
        Column::F64(openings.iter().map(|o| o.area).collect()),
    )?;

    let net = net_wall_area(
        &wall_table,
        WallColumns {
            wall_id: "wall_id",
            gross_area: "gross_area",
            source_id: "source_id",
            material: Some("material"),
        },
        &opening_table,
        OpeningColumns {
            host_id: "host",
            area: "area",
        },
    )?;
    let Column::F64(net_area) = net.column("net_area")?.clone() else {
        return Err(RuleError::Query(QueryError::NoSuchColumn(
            "net_area".into(),
        )));
    };

    let mut wall_lines = Vec::new();
    let mut concrete_lines = Vec::new();
    let mut concrete_walls_sources = Vec::new();
    let mut concrete_walls_volume = 0.0;
    for (i, w) in walls.iter().enumerate() {
        let volume = net_area[i] * thick[i];
        wall_lines.push(sources[i].clone());
        if is_concrete(w) {
            concrete_walls_volume += volume;
            concrete_walls_sources.push(sources[i].clone());
        }
    }
    // fold from +0.0: an empty f64 `sum()` starts at -0.0 and would print as -0.
    let total_walls: f64 = net_area
        .iter()
        .zip(&thick)
        .fold(0.0, |acc, (a, t)| acc + a * t);
    let wall_rule = vec![line("WV-09", "all", total_walls, "m3", wall_lines)];

    // Concrete slabs carry no openings, so their gross volume is added as it stands.
    let mut slab_volume = 0.0;
    let mut slab_sources = Vec::new();
    for e in project
        .elements
        .iter()
        .filter(|e| is_concrete(e) && e.category != "Wall")
    {
        if let Some(v) = quantity(e, "GrossVolume") {
            slab_volume += v;
            slab_sources.push(source_of(e));
        }
    }
    let mut concrete_sources = concrete_walls_sources;
    concrete_sources.extend(slab_sources);
    concrete_lines.push(line(
        "CV-10",
        "all",
        concrete_walls_volume + slab_volume,
        "m3",
        concrete_sources,
    ));
    Ok((wall_rule, concrete_lines))
}

/// Run the model-level rules (FW-05 to CV-10), without earthworks. This is what a
/// browser can run, because it has no elevation grids.
///
/// # Errors
///
/// Returns the first error from a wall rule.
pub fn model_rules(
    project: &Project,
    openings: &[Opening],
    formwork_faces: f64,
) -> Result<Vec<RuleLine>, RuleError> {
    let mut out = concrete_by_grade(project);
    out.extend(soffit_formwork(project));
    out.extend(side_formwork(project, formwork_faces));
    out.extend(floor_finishes(project));
    out.extend(wall_finishes(project));
    let (walls, concrete) = net_walls(project, openings)?;
    out.extend(walls);
    out.extend(concrete);
    Ok(out)
}

/// Run every rule over a project and its elevation grids.
///
/// `openings` are the deductible openings for the walls. `faces` is the number of
/// formed faces for side formwork, and the wall finish count is fixed at two.
///
/// # Errors
///
/// Returns the first error from an earthwork or wall rule.
pub fn run_all(
    project: &Project,
    earthworks_grids: (&ElevationGrid, &ElevationGrid),
    openings: &[Opening],
    formwork_faces: f64,
) -> Result<Vec<RuleLine>, RuleError> {
    let mut out = earthworks(earthworks_grids.0, earthworks_grids.1)?;
    out.extend(concrete_by_grade(project));
    out.extend(soffit_formwork(project));
    out.extend(side_formwork(project, formwork_faces));
    out.extend(floor_finishes(project));
    out.extend(wall_finishes(project));
    let (walls, concrete) = net_walls(project, openings)?;
    out.extend(walls);
    out.extend(concrete);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_core::ProjectId;
    use tpt_c_model::{
        Building, MaterialLayer, NamedQuantity, Quantity, QuantitySet, Site, Storey,
    };
    use tpt_c_units::{Area, Length, Volume};
    use uuid::Uuid;

    fn eid(n: u128) -> ElementId {
        ElementId::from_uuid(Uuid::from_u128(n))
    }

    fn qset(items: Vec<(&str, Quantity)>) -> Vec<QuantitySet> {
        vec![QuantitySet {
            name: "Qto".into(),
            quantities: items
                .into_iter()
                .map(|(n, q)| NamedQuantity {
                    name: n.into(),
                    quantity: q,
                })
                .collect(),
        }]
    }

    fn element(
        n: u128,
        category: &str,
        material: Option<(&str, f64)>,
        quantities: Vec<(&str, Quantity)>,
    ) -> Element {
        Element {
            id: eid(n),
            name: format!("{category} {n}"),
            category: category.into(),
            storey_id: None,
            material_layers: material
                .map(|(m, t)| {
                    vec![MaterialLayer {
                        material: m.into(),
                        thickness: Length::from_meters(t),
                    }]
                })
                .unwrap_or_default(),
            property_sets: Vec::new(),
            quantity_sets: qset(quantities),
            classification: None,
            external_id: Some(tpt_c_ids::ExternalId::IfcGuid(format!("guid-{n}"))),
        }
    }

    fn m2(v: f64) -> Quantity {
        Quantity::Area(Area::from_square_meters(v))
    }

    fn m3(v: f64) -> Quantity {
        Quantity::Volume(Volume::from_cubic_meters(v))
    }

    /// The small NZ-style test model. Every quantity is set by hand, so every
    /// expected total below can be checked on paper.
    ///
    /// * S1 (Slab, L1, Concrete C25): NetArea 100 m², GrossVolume 20 m³.
    /// * S2 (Precast Slab, L2, Concrete C40): NetArea 50 m², GrossVolume 10 m³.
    /// * W1 (Wall, L1, Concrete C25, 0.2 m): NetArea 30 m², NetSideArea 30 m²,
    ///   GrossVolume 6 m³; one window of 2.0 m² and a door of 0.5 m² (kept).
    /// * W2 (Wall, L1, Block 190, 0.1 m): NetArea 40 m², NetSideArea 40 m².
    /// * C1 (Column, L1, Concrete C25): NetSideArea 4 m².
    fn project() -> (Project, Vec<Opening>) {
        let mut p = Project::new(ProjectId::nil(), "Test");
        p.add_element(element(
            1,
            "Slab",
            Some(("Concrete C25", 0.2)),
            vec![("NetArea", m2(100.0)), ("GrossVolume", m3(20.0))],
        ));
        p.add_element(element(
            2,
            "Precast Slab",
            Some(("Concrete C40", 0.2)),
            vec![("NetArea", m2(50.0)), ("GrossVolume", m3(10.0))],
        ));
        p.add_element(element(
            3,
            "Wall",
            Some(("Concrete C25", 0.2)),
            vec![
                ("NetArea", m2(30.0)),
                ("NetSideArea", m2(30.0)),
                ("GrossVolume", m3(6.0)),
            ],
        ));
        p.add_element(element(
            4,
            "Wall",
            Some(("Block 190", 0.1)),
            vec![("NetArea", m2(40.0)), ("NetSideArea", m2(40.0))],
        ));
        p.add_element(element(
            5,
            "Column",
            Some(("Concrete C25", 0.3)),
            vec![("NetSideArea", m2(4.0))],
        ));
        let storey = |id: &str, elements: Vec<ElementId>| Storey {
            id: id.into(),
            name: id.into(),
            elevation: Length::from_meters(0.0),
            elements,
        };
        p.sites.push(Site {
            id: "SITE".into(),
            name: "Site".into(),
            buildings: vec![Building {
                id: "B".into(),
                name: "B".into(),
                storeys: vec![
                    storey("L1", vec![eid(1), eid(3), eid(4), eid(5)]),
                    storey("L2", vec![eid(2)]),
                ],
            }],
            elements: Vec::new(),
        });
        let openings = vec![
            Opening {
                host: eid(3),
                area: 2.0,
            },
            Opening {
                host: eid(3),
                area: 0.5,
            },
        ];
        (p, openings)
    }

    fn grid(values: [f64; 4]) -> ElevationGrid {
        ElevationGrid::new(
            [0.0, 0.0],
            1.0,
            2,
            2,
            values.iter().map(|&v| Some(v)).collect(),
        )
        .unwrap()
    }

    fn find<'a>(lines: &'a [RuleLine], rule: &str, key: &str) -> &'a RuleLine {
        lines
            .iter()
            .find(|l| l.rule_id == rule && l.key == key)
            .unwrap_or_else(|| panic!("no line {rule}/{key} in {lines:?}"))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn earthworks_cut_and_fill_match_the_grid_arithmetic() {
        // Surface minus design (0): cut 3+1+2+4 = 10 m³ on 1 m cells; no fill.
        let lines = earthworks(&grid([3.0, 1.0, 2.0, 4.0]), &grid([0.0; 4])).unwrap();
        assert!(close(find(&lines, "EW-01", "all").quantity, 10.0));
        assert!(close(find(&lines, "EW-02", "all").quantity, 0.0));
    }

    #[test]
    fn concrete_is_split_by_grade_and_precast() {
        let (p, _) = project();
        let lines = concrete_by_grade(&p);
        // Cast-in-situ C25: slab 20 + wall 6 (the column has no GrossVolume).
        assert!(close(find(&lines, "CO-03", "C25").quantity, 26.0));
        // Precast C40: 10.
        assert!(close(find(&lines, "CO-04", "C40").quantity, 10.0));
        assert_eq!(
            find(&lines, "CO-03", "C25").source_ids,
            vec!["guid-1", "guid-3"]
        );
    }

    #[test]
    fn formwork_by_element_type() {
        let (p, _) = project();
        // Soffit: the cast-in-situ slab only (the precast slab is not formwork here).
        assert!(close(
            find(&soffit_formwork(&p), "FW-05", "Slab").quantity,
            100.0
        ));
        // Side: concrete walls and columns, two faces. W1 30 and column 4, doubled.
        let side = side_formwork(&p, 2.0);
        assert!(close(find(&side, "FW-06", "Wall").quantity, 60.0));
        assert!(close(find(&side, "FW-06", "Column").quantity, 8.0));
    }

    #[test]
    fn finishes_by_storey() {
        let (p, _) = project();
        // Floor finishes: the cast-in-situ slab on L1.
        assert!(close(
            find(&floor_finishes(&p), "FI-07", "L1").quantity,
            100.0
        ));
        // Wall finishes, two faces: W1 30 + W2 40 on L1, doubled.
        assert!(close(
            find(&wall_finishes(&p), "FI-08", "L1").quantity,
            140.0
        ));
    }

    #[test]
    fn net_walls_deduct_only_openings_above_one_square_metre() {
        let (p, openings) = project();
        let (walls, concrete) = net_walls(&p, &openings).unwrap();
        // W1: (30 − 2.0) m² × 0.2 m = 5.6 m³; the 0.5 m² door stays in.
        // W2: 40 m² × 0.1 m = 4.0 m³. Total 9.6 m³.
        assert!(close(find(&walls, "WV-09", "all").quantity, 9.6));
        // Concrete: W1 5.6 + the concrete cast-in-situ slab 20 (the precast slab is
        // concrete too, so 10 more) = 35.6 m³.
        assert!(close(find(&concrete, "CV-10", "all").quantity, 35.6));
    }

    #[test]
    fn a_wall_with_no_material_layer_is_an_error() {
        let mut p = Project::new(ProjectId::nil(), "Bad");
        p.add_element(element(9, "Wall", None, vec![("NetArea", m2(10.0))]));
        assert!(matches!(
            net_walls(&p, &[]),
            Err(RuleError::MissingThickness(_))
        ));
    }

    #[test]
    fn every_line_carries_the_rule_version_and_standard_note() {
        let (p, openings) = project();
        let lines = run_all(
            &p,
            (&grid([3.0, 1.0, 2.0, 4.0]), &grid([0.0; 4])),
            &openings,
            2.0,
        )
        .unwrap();
        assert!(!lines.is_empty());
        for l in &lines {
            assert_eq!(l.rule_version, RULE_SET_VERSION);
            assert!(l.standard.contains("not yet confirmed"));
        }
        // All ten rule ids are present.
        for id in [
            "EW-01", "EW-02", "CO-03", "CO-04", "FW-05", "FW-06", "FI-07", "FI-08", "WV-09",
            "CV-10",
        ] {
            assert!(lines.iter().any(|l| l.rule_id == id), "missing {id}");
        }
    }
}
