// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Deterministic mock projects for scale tests and benchmarks.
//!
//! [`mock_project`] builds a project of any size with a fixed layout, so the
//! same arguments always give the same model. It is a fixture, not a sample of
//! a real building: its quantities are synthetic.

use tpt_c_classification::ClassificationSystem;
use tpt_c_core::ProjectId;
use tpt_c_ids::IdFactory;
use tpt_c_units::{Area, Length, Volume};

use crate::{Building, Element, Project, PropertySet, Quantity, QuantitySet, Site, Storey};

/// Categories cycled across the mock elements.
const CATEGORIES: [&str; 4] = ["Wall", "Slab", "Column", "Beam"];
/// Materials cycled across the mock elements.
const MATERIALS: [&str; 3] = ["Concrete C25", "Concrete C40", "Steel"];

/// Build a project with `elements` elements, spread over `storeys` storeys in one
/// site and one building.
///
/// Element `i` is in category `CATEGORIES[i % 4]`, has material
/// `MATERIALS[i % 3]`, sits in storey `i % storeys`, and carries a
/// `BaseQuantities` set with a volume and an area that depend only on `i`.
/// Element ids are derived from `i` with `IdFactory::deterministic_element`, so they are stable and
/// unique.
///
/// # Panics
///
/// Panics if `storeys` is zero.
pub fn mock_project(elements: usize, storeys: usize) -> Project {
    assert!(storeys > 0, "a mock project needs at least one storey");

    let mut project = Project::new(ProjectId::nil(), "Mock project")
        .with_default_system(ClassificationSystem::MasterFormat);

    let storey_list: Vec<Storey> = (0..storeys)
        .map(|s| Storey {
            id: format!("L{s:03}"),
            name: format!("Level {s}"),
            elevation: Length::from_meters(3.0 * s as f64),
            elements: Vec::new(),
        })
        .collect();

    project.sites.push(Site {
        id: "site-mock".into(),
        name: "Mock site".into(),
        buildings: vec![Building {
            id: "bld-mock".into(),
            name: "Mock building".into(),
            storeys: storey_list,
        }],
        elements: Vec::new(),
    });

    project.elements.reserve(elements);
    for i in 0..elements {
        let id = IdFactory::deterministic_element(&format!("mock-element-{i}"));
        let storey = format!("L{:03}", i % storeys);
        let category = CATEGORIES[i % CATEGORIES.len()];
        let material = MATERIALS[i % MATERIALS.len()];
        let volume = 0.5 + (i % 17) as f64 * 0.25;
        let area = 2.0 + (i % 11) as f64;

        let quantities = QuantitySet::new("BaseQuantities")
            .with(
                "GrossVolume",
                Quantity::Volume(Volume::from_cubic_meters(volume)),
            )
            .with("GrossArea", Quantity::Area(Area::from_square_meters(area)));

        let element = Element::new(id, format!("{category} {i}"), category)
            .in_storey(&storey)
            .with_layer(material, Length::from_meters(0.2))
            .with_property_set(PropertySet::new("Pset_Common"))
            .with_quantity_set(quantities);
        project.elements.push(element);
    }
    project
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{EdgeKind, ModelGraph};
    use tpt_c_core::ElementId;

    #[test]
    fn layout_is_deterministic_and_spread_over_storeys() {
        let a = mock_project(100, 10);
        let b = mock_project(100, 10);
        assert_eq!(a, b);
        assert_eq!(a.element_count(), 100);
        let storeys = &a.sites[0].buildings[0].storeys;
        assert_eq!(storeys.len(), 10);
        assert_eq!(a.elements_of_category("Wall").count(), 25);
    }

    #[test]
    fn element_ids_are_unique() {
        let p = mock_project(1_000, 5);
        let mut ids: Vec<ElementId> = p.elements.iter().map(|e| e.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 1_000);
    }

    #[test]
    fn graph_of_mock_project_has_expected_shape() {
        let p = mock_project(300, 3);
        let g = ModelGraph::from_project(&p);
        // Project, site, building, 3 storeys, 300 elements, 3 materials,
        // 1 property set and 1 quantity set.
        assert_eq!(g.node_count(), 1 + 1 + 1 + 3 + 300 + 3 + 1 + 1);
        // Containment: root→site, site→building, building→storeys (3),
        // storey→element (300). Each element also has one material edge per
        // layer and one edge to each of its property and quantity sets.
        let containment = 1 + 1 + 3 + 300;
        let materials = 300;
        let definitions = 2 * 300;
        assert_eq!(g.edge_count(), containment + materials + definitions);
        let concrete = g.elements_with_material("Concrete C25");
        assert_eq!(concrete.len(), 100);
        let node = g.element(p.elements[0].id).expect("element is in graph");
        assert_eq!(g.successors(node, EdgeKind::DefinesBy).len(), 2);
    }

    /// Scale check: build the graph for 100,000 elements and time it.
    ///
    /// Run with `cargo test -p tpt-c-model --release -- --ignored --nocapture`.
    #[test]
    #[ignore = "benchmark: run in release mode"]
    fn hundred_thousand_element_graph_build() {
        let p = mock_project(100_000, 40);
        let start = std::time::Instant::now();
        let g = ModelGraph::from_project(&p);
        let elapsed = start.elapsed();
        println!(
            "built graph: {} nodes, {} edges in {:?}",
            g.node_count(),
            g.edge_count(),
            elapsed
        );
        // Indices 2, 5, ... 99998 carry steel: 33_333 of them.
        assert_eq!(g.elements_with_material("Steel").len(), 33_333);
    }
}
