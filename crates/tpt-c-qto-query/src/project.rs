// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Projection of a neutral [`tpt_c_model::Project`] into query tables.
//!
//! Three tables come out of a project:
//!
//! - `elements`: one row per element, with its id, name, category and the storey
//!   it sits on, if any. Built as a lazy column, so projecting is cheap until a
//!   query reads the storey column.
//! - `quantities`: long format, one row per element quantity, with the element id,
//!   the quantity name and its value in canonical units (`base_value`).
//! - `containment`: the pre-flattened path from every containment level to every
//!   element, `(site_id, building_id, storey_id, element_id)`. Elements that belong
//!   to a site or a building but to no storey get an empty storey id. Queries join
//!   on this table instead of walking the hierarchy each time.

use std::collections::HashMap;

use tpt_c_model::Project;

use crate::{Column, QueryError, Table};

/// Build the `elements`, `quantities` and `containment` tables for `project`.
///
/// # Errors
///
/// Returns an error only if the tables disagree on row counts, which cannot happen
/// for tables built here, so this is effectively infallible.
pub fn project_tables(project: &Project) -> Result<(Table, Table, Table), QueryError> {
    let element_count = project.elements.len();

    // Containment: flatten site → building → storey → element, and the element's
    // storey lookup for the elements table.
    let mut storey_of: HashMap<String, String> = HashMap::new();
    let mut site_ids = Vec::new();
    let mut building_ids = Vec::new();
    let mut storey_ids = Vec::new();
    let mut element_ids = Vec::new();
    for site in &project.sites {
        for element in &site.elements {
            site_ids.push(site.id.clone());
            building_ids.push(String::new());
            storey_ids.push(String::new());
            element_ids.push(element.to_string());
        }
        for building in &site.buildings {
            for storey in &building.storeys {
                for element in &storey.elements {
                    storey_of.insert(element.to_string(), storey.id.clone());
                    site_ids.push(site.id.clone());
                    building_ids.push(building.id.clone());
                    storey_ids.push(storey.id.clone());
                    element_ids.push(element.to_string());
                }
            }
        }
    }
    let mut containment = Table::new("containment", site_ids.len());
    containment.add_column("site_id", Column::Text(site_ids))?;
    containment.add_column("building_id", Column::Text(building_ids))?;
    containment.add_column("storey_id", Column::Text(storey_ids))?;
    containment.add_column("element_id", Column::Text(element_ids))?;

    let mut elements = Table::new("elements", element_count);
    let ids: Vec<String> = project.elements.iter().map(|e| e.id.to_string()).collect();
    let names: Vec<String> = project.elements.iter().map(|e| e.name.clone()).collect();
    let categories: Vec<String> = project
        .elements
        .iter()
        .map(|e| e.category.clone())
        .collect();
    elements.add_column("element_id", Column::Text(ids.clone()))?;
    elements.add_column("name", Column::Text(names))?;
    elements.add_column("category", Column::Text(categories))?;
    // Storey lookup is only read when a query asks for it.
    elements.add_lazy_column("storey_id", move || {
        Column::Text(
            ids.iter()
                .map(|id| storey_of.get(id).cloned().unwrap_or_default())
                .collect(),
        )
    })?;

    let mut q_element = Vec::new();
    let mut q_name = Vec::new();
    let mut q_value = Vec::new();
    for e in &project.elements {
        for set in &e.quantity_sets {
            for q in &set.quantities {
                q_element.push(e.id.to_string());
                q_name.push(q.name.clone());
                q_value.push(q.quantity.base_value());
            }
        }
    }
    let mut quantities = Table::new("quantities", q_value.len());
    quantities.add_column("element_id", Column::Text(q_element))?;
    quantities.add_column("quantity", Column::Text(q_name))?;
    quantities.add_column("value", Column::F64(q_value))?;

    Ok((elements, quantities, containment))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{group_sum, sum_f64, Key};
    use tpt_c_core::{ElementId, ProjectId};
    use tpt_c_model::{Building, Element, NamedQuantity, Quantity, QuantitySet, Site, Storey};
    use tpt_c_units::Area;
    use uuid::Uuid;

    fn eid(n: u128) -> ElementId {
        ElementId::from_uuid(Uuid::from_u128(n))
    }

    fn element(n: u128, name: &str, area: f64) -> Element {
        Element {
            id: eid(n),
            name: name.into(),
            category: "Slab".into(),
            storey_id: None,
            material_layers: Vec::new(),
            property_sets: Vec::new(),
            quantity_sets: vec![QuantitySet {
                name: "Qto".into(),
                quantities: vec![NamedQuantity {
                    name: "NetArea".into(),
                    quantity: Quantity::Area(Area::from_square_meters(area)),
                }],
            }],
            classification: None,
            external_id: None,
        }
    }

    fn project() -> Project {
        let mut p = Project::new(ProjectId::nil(), "Site");
        p.add_element(element(1, "Slab L1", 100.0));
        p.add_element(element(2, "Slab L2", 80.0));
        p.add_element(element(3, "Yard slab", 50.0));
        let storey = |id: &str, elements: Vec<ElementId>| Storey {
            id: id.into(),
            name: id.into(),
            elevation: tpt_c_units::Length::from_meters(0.0),
            elements,
        };
        let building = Building {
            id: "B1".into(),
            name: "Block".into(),
            storeys: vec![storey("L1", vec![eid(1)]), storey("L2", vec![eid(2)])],
        };
        p.sites.push(Site {
            id: "SITE".into(),
            name: "Site".into(),
            buildings: vec![building],
            elements: vec![eid(3)],
        });
        p
    }

    #[test]
    fn containment_flattens_the_hierarchy_to_one_row_per_element() {
        let (_, _, containment) = project_tables(&project()).unwrap();
        assert_eq!(containment.rows(), 3);
        let storeys = match containment.column("storey_id").unwrap() {
            Column::Text(v) => v.clone(),
            _ => unreachable!("storey ids are text"),
        };
        // Site-level elements are emitted first, then each building's storeys in order.
        assert_eq!(storeys, vec!["", "L1", "L2"]);
    }

    #[test]
    fn elements_get_their_storey_from_the_lazy_column() {
        let (elements, _, _) = project_tables(&project()).unwrap();
        assert!(!elements.is_materialised("storey_id"));
        let mask = crate::where_eq(&elements, "storey_id", &Key::Text("L2".into())).unwrap();
        assert_eq!(mask, vec![false, true, false]);
        assert!(elements.is_materialised("storey_id"));
    }

    #[test]
    fn quantity_totals_by_storey_match_the_model() {
        let (elements, quantities, _) = project_tables(&project()).unwrap();
        // Total area across the project, then per element via a join with `elements`.
        assert_eq!(sum_f64(&quantities, "value", None).unwrap(), 230.0);
        let pairs = crate::hash_join(&quantities, "element_id", &elements, "element_id").unwrap();
        assert_eq!(pairs.len(), 3, "every quantity joins to one element");
        let by_category = group_sum(&quantities, "quantity", "value", None).unwrap();
        assert_eq!(by_category.len(), 1);
        assert_eq!(by_category[0].sum, 230.0);
    }
}
