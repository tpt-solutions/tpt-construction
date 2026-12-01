// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Adjacency graph over a [`Project`].
//!
//! The graph has one node per project, site, building, storey, element,
//! material and named property or quantity set. Three edge kinds connect them:
//!
//! - [`EdgeKind::Contains`]: spatial containment (project → site → building →
//!   storey → element). An element may be listed under a storey and under a
//!   site; both edges are kept.
//! - [`EdgeKind::RelatesTo`]: element → material, from its material layers.
//! - [`EdgeKind::DefinesBy`]: element → named property set or quantity set.
//!
//! Names and ids are interned into [`Symbol`]s, so each string is stored once.
//! Node and edge order follow the project's input order, so the graph is
//! deterministic for a given project.

use std::collections::{BTreeMap, VecDeque};

use tpt_c_core::ElementId;

use crate::Project;

/// An interned string, valid only for the [`Interner`] that issued it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Symbol(usize);

/// Stores each distinct string once and hands out [`Symbol`]s for it.
#[derive(Clone, Debug, Default)]
pub struct Interner {
    names: Vec<String>,
    index: BTreeMap<String, Symbol>,
}

impl Interner {
    /// Create an empty interner.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the symbol for `text`, interning it on first use.
    pub fn intern(&mut self, text: &str) -> Symbol {
        if let Some(&sym) = self.index.get(text) {
            return sym;
        }
        let sym = Symbol(self.names.len());
        self.names.push(text.to_owned());
        self.index.insert(text.to_owned(), sym);
        sym
    }

    /// Look up the symbol for `text` without interning it.
    pub fn get(&self, text: &str) -> Option<Symbol> {
        self.index.get(text).copied()
    }

    /// Return the text a symbol stands for, if this interner issued it.
    pub fn resolve(&self, sym: Symbol) -> Option<&str> {
        self.names.get(sym.0).map(String::as_str)
    }

    /// Number of distinct strings stored.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// True when nothing has been interned.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// What a graph node stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeKind {
    /// The project root.
    Project(Symbol),
    /// A site, by id.
    Site(Symbol),
    /// A building, by id.
    Building(Symbol),
    /// A storey, by id.
    Storey(Symbol),
    /// An element, by id.
    Element(ElementId),
    /// A material, by name.
    Material(Symbol),
    /// A property set, by name.
    PropertySet(Symbol),
    /// A quantity set, by name.
    QuantitySet(Symbol),
}

/// The relation an edge expresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EdgeKind {
    /// Spatial containment; the source contains the target.
    Contains,
    /// The source is made of, or otherwise relates to, the target.
    RelatesTo,
    /// The source is described by the target definition.
    DefinesBy,
}

/// Index of a node in [`ModelGraph`].
pub type NodeId = usize;

/// An adjacency graph over a project's containment, material and definition relations.
#[derive(Clone, Debug, Default)]
pub struct ModelGraph {
    interner: Interner,
    nodes: Vec<NodeKind>,
    index: BTreeMap<NodeKind, NodeId>,
    outgoing: Vec<Vec<(EdgeKind, NodeId)>>,
    incoming: Vec<Vec<(EdgeKind, NodeId)>>,
}

impl ModelGraph {
    /// Build the graph for a project.
    ///
    /// Elements that name no storey, and are not listed under a site, hang
    /// directly off the project root so that every element is reachable.
    pub fn from_project(project: &Project) -> Self {
        let mut g = Self::default();
        let root_name = g.interner.intern(&project.id.to_string());
        let root = g.node(NodeKind::Project(root_name));

        let mut placed: Vec<ElementId> = Vec::new();

        for site in &project.sites {
            let site_sym = g.interner.intern(&site.id);
            let site_node = g.node(NodeKind::Site(site_sym));
            g.edge(root, EdgeKind::Contains, site_node);
            for element in &site.elements {
                let child = g.element_node(*element);
                g.edge(site_node, EdgeKind::Contains, child);
                placed.push(*element);
            }
            for building in &site.buildings {
                let building_sym = g.interner.intern(&building.id);
                let building_node = g.node(NodeKind::Building(building_sym));
                g.edge(site_node, EdgeKind::Contains, building_node);
                for storey in &building.storeys {
                    let storey_sym = g.interner.intern(&storey.id);
                    let storey_node = g.node(NodeKind::Storey(storey_sym));
                    g.edge(building_node, EdgeKind::Contains, storey_node);
                    for element in &storey.elements {
                        let child = g.element_node(*element);
                        g.edge(storey_node, EdgeKind::Contains, child);
                        placed.push(*element);
                    }
                }
            }
        }

        for element in &project.elements {
            let element_node = g.element_node(element.id);
            match &element.storey_id {
                Some(storey_id) => {
                    let storey_sym = g.interner.intern(storey_id);
                    let storey_node = g.node(NodeKind::Storey(storey_sym));
                    g.edge(storey_node, EdgeKind::Contains, element_node);
                }
                None if !placed.contains(&element.id) => {
                    g.edge(root, EdgeKind::Contains, element_node);
                }
                None => {}
            }
            for layer in &element.material_layers {
                let sym = g.interner.intern(&layer.material);
                let material = g.node(NodeKind::Material(sym));
                g.edge(element_node, EdgeKind::RelatesTo, material);
            }
            for set in &element.property_sets {
                let sym = g.interner.intern(&set.name);
                let definition = g.node(NodeKind::PropertySet(sym));
                g.edge(element_node, EdgeKind::DefinesBy, definition);
            }
            for set in &element.quantity_sets {
                let sym = g.interner.intern(&set.name);
                let definition = g.node(NodeKind::QuantitySet(sym));
                g.edge(element_node, EdgeKind::DefinesBy, definition);
            }
        }
        g
    }

    /// Number of nodes.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Number of edges.
    pub fn edge_count(&self) -> usize {
        self.outgoing.iter().map(Vec::len).sum()
    }

    /// The interner holding every name and id in the graph.
    pub fn interner(&self) -> &Interner {
        &self.interner
    }

    /// The kind of a node, if the node exists.
    pub fn kind(&self, node: NodeId) -> Option<NodeKind> {
        self.nodes.get(node).copied()
    }

    /// The node for an element, if the element is in the graph.
    pub fn element(&self, id: ElementId) -> Option<NodeId> {
        self.index.get(&NodeKind::Element(id)).copied()
    }

    /// Targets of edges of `kind` leaving `node`, in insertion order.
    pub fn successors(&self, node: NodeId, kind: EdgeKind) -> Vec<NodeId> {
        self.outgoing
            .get(node)
            .map(|edges| {
                edges
                    .iter()
                    .filter(|(k, _)| *k == kind)
                    .map(|(_, to)| *to)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Sources of edges of `kind` arriving at `node`, in insertion order.
    pub fn predecessors(&self, node: NodeId, kind: EdgeKind) -> Vec<NodeId> {
        self.incoming
            .get(node)
            .map(|edges| {
                edges
                    .iter()
                    .filter(|(k, _)| *k == kind)
                    .map(|(_, from)| *from)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Every container above an element, nearest first, by breadth-first walk
    /// of containment edges. An element listed under both a storey and a site
    /// reports both chains.
    pub fn containers_of(&self, id: ElementId) -> Vec<NodeKind> {
        let Some(start) = self.element(id) else {
            return Vec::new();
        };
        let mut seen = vec![false; self.nodes.len()];
        seen[start] = true;
        let mut queue = VecDeque::from([start]);
        let mut found = Vec::new();
        while let Some(node) = queue.pop_front() {
            for parent in self.predecessors(node, EdgeKind::Contains) {
                if !seen[parent] {
                    seen[parent] = true;
                    found.push(self.nodes[parent]);
                    queue.push_back(parent);
                }
            }
        }
        found
    }

    /// Elements whose material layers include `material` (exact name match).
    pub fn elements_with_material(&self, material: &str) -> Vec<ElementId> {
        self.elements_pointing_at(material, NodeKind::Material, EdgeKind::RelatesTo)
    }

    /// Elements defined by the property set named `name`.
    pub fn elements_with_property_set(&self, name: &str) -> Vec<ElementId> {
        self.elements_pointing_at(name, NodeKind::PropertySet, EdgeKind::DefinesBy)
    }

    /// Elements defined by the quantity set named `name`.
    pub fn elements_with_quantity_set(&self, name: &str) -> Vec<ElementId> {
        self.elements_pointing_at(name, NodeKind::QuantitySet, EdgeKind::DefinesBy)
    }

    /// Element ids of sources of `kind` edges into the node named `name`
    /// (built with `make`). An unknown name has no elements.
    fn elements_pointing_at(
        &self,
        name: &str,
        make: impl Fn(Symbol) -> NodeKind,
        kind: EdgeKind,
    ) -> Vec<ElementId> {
        let Some(sym) = self.interner.get(name) else {
            return Vec::new();
        };
        let Some(&target) = self.index.get(&make(sym)) else {
            return Vec::new();
        };
        self.predecessors(target, kind)
            .into_iter()
            .filter_map(|node| match self.nodes[node] {
                NodeKind::Element(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    fn node(&mut self, kind: NodeKind) -> NodeId {
        if let Some(&id) = self.index.get(&kind) {
            return id;
        }
        let id = self.nodes.len();
        self.nodes.push(kind);
        self.index.insert(kind, id);
        self.outgoing.push(Vec::new());
        self.incoming.push(Vec::new());
        id
    }

    fn element_node(&mut self, id: ElementId) -> NodeId {
        self.node(NodeKind::Element(id))
    }

    fn edge(&mut self, from: NodeId, kind: EdgeKind, to: NodeId) {
        if self.outgoing[from].contains(&(kind, to)) {
            return;
        }
        self.outgoing[from].push((kind, to));
        self.incoming[to].push((kind, from));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Building, Element, MaterialLayer, PropertySet, QuantitySet, Site, Storey};
    use tpt_c_classification::ClassificationSystem;
    use tpt_c_core::ProjectId;
    use tpt_c_ids::IdFactory;
    use tpt_c_units::Length;

    fn sample() -> (Project, ElementId, ElementId, ElementId) {
        let wall = IdFactory::element();
        let slab = IdFactory::element();
        let loose = IdFactory::element();

        let mut project = Project::new(ProjectId::nil(), "Demo")
            .with_default_system(ClassificationSystem::MasterFormat);
        project.sites.push(Site {
            id: "site-1".into(),
            name: "Site".into(),
            buildings: vec![Building {
                id: "bld-1".into(),
                name: "Block A".into(),
                storeys: vec![Storey {
                    id: "L1".into(),
                    name: "Level 1".into(),
                    elevation: Length::from_meters(0.0),
                    elements: vec![slab],
                }],
            }],
            elements: Vec::new(),
        });

        let mut wall_el = Element::new(wall, "W1", "Wall").in_storey("L1");
        wall_el.material_layers.push(MaterialLayer {
            material: "Concrete".into(),
            thickness: Length::from_meters(0.2),
        });
        wall_el
            .property_sets
            .push(PropertySet::new("Pset_WallCommon"));
        wall_el
            .quantity_sets
            .push(QuantitySet::new("Qto_WallBaseQuantities"));
        project.add_element(wall_el);

        let slab_el = Element::new(slab, "S1", "Slab")
            .in_storey("L1")
            .with_layer("Concrete", Length::from_meters(0.15));
        project.add_element(slab_el);

        project.add_element(Element::new(loose, "Loose", "Furniture"));
        (project, wall, slab, loose)
    }

    #[test]
    fn interner_deduplicates_and_resolves() {
        let mut i = Interner::new();
        assert!(i.is_empty());
        let a = i.intern("Concrete");
        let b = i.intern("Steel");
        assert_eq!(i.intern("Concrete"), a);
        assert_ne!(a, b);
        assert_eq!(i.len(), 2);
        assert_eq!(i.resolve(b), Some("Steel"));
        assert_eq!(i.get("Timber"), None);
    }

    #[test]
    fn containment_chain_reaches_site() {
        let (project, wall, slab, _) = sample();
        let g = ModelGraph::from_project(&project);

        let chain = g.containers_of(slab);
        let names: Vec<&str> = chain
            .iter()
            .filter_map(|k| match k {
                NodeKind::Storey(s) | NodeKind::Building(s) | NodeKind::Site(s) => {
                    g.interner().resolve(*s)
                }
                _ => None,
            })
            .collect();
        assert_eq!(names, vec!["L1", "bld-1", "site-1"]);

        // The wall is only in the storey, so its chain is storey, building, site, project.
        let wall_chain = g.containers_of(wall);
        assert_eq!(wall_chain.len(), 4);
        assert!(matches!(wall_chain.last(), Some(NodeKind::Project(_))));
    }

    #[test]
    fn element_without_storey_hangs_off_project() {
        let (project, _, _, loose) = sample();
        let g = ModelGraph::from_project(&project);
        let chain = g.containers_of(loose);
        assert_eq!(chain.len(), 1);
        assert!(matches!(chain[0], NodeKind::Project(_)));
    }

    #[test]
    fn material_and_definition_queries() {
        let (project, wall, slab, _) = sample();
        let g = ModelGraph::from_project(&project);

        let concrete = g.elements_with_material("Concrete");
        assert_eq!(concrete, vec![wall, slab]);
        assert!(g.elements_with_material("Timber").is_empty());

        assert_eq!(g.elements_with_property_set("Pset_WallCommon"), vec![wall]);
        assert_eq!(
            g.elements_with_quantity_set("Qto_WallBaseQuantities"),
            vec![wall]
        );
        assert!(g.elements_with_property_set("Pset_Missing").is_empty());
    }

    #[test]
    fn edges_are_deduplicated_and_counted() {
        let (project, wall, _, _) = sample();
        let g = ModelGraph::from_project(&project);
        // Project, site, building, storey, 3 elements, 1 material, 2 definitions.
        assert_eq!(g.node_count(), 1 + 1 + 1 + 1 + 3 + 1 + 2);
        let wall_node = g.element(wall).expect("wall is in graph");
        assert_eq!(g.successors(wall_node, EdgeKind::RelatesTo).len(), 1);
        assert_eq!(g.successors(wall_node, EdgeKind::DefinesBy).len(), 2);
    }

    #[test]
    fn element_listed_under_site_and_storey_keeps_both_chains() {
        let mut project = Project::new(ProjectId::nil(), "Dup");
        let id = IdFactory::element();
        project.sites.push(Site {
            id: "site".into(),
            name: "Site".into(),
            buildings: vec![Building {
                id: "b".into(),
                name: "B".into(),
                storeys: vec![Storey {
                    id: "L0".into(),
                    name: "Ground".into(),
                    elevation: Length::from_meters(0.0),
                    elements: vec![id],
                }],
            }],
            elements: vec![id],
        });
        project.add_element(Element::new(id, "X", "Thing").in_storey("L0"));

        let g = ModelGraph::from_project(&project);
        let chain = g.containers_of(id);
        assert!(chain.iter().any(|k| matches!(k, NodeKind::Site(_))));
        assert!(chain.iter().any(|k| matches!(k, NodeKind::Storey(_))));
        // The storey edge is shared between the registry and the hierarchy, so
        // only one edge from the storey to the element exists.
        let element = g.element(id).expect("element is in graph");
        assert_eq!(g.predecessors(element, EdgeKind::Contains).len(), 2);
    }

    #[test]
    fn empty_project_has_only_root() {
        let project = Project::new(ProjectId::nil(), "Empty");
        let g = ModelGraph::from_project(&project);
        assert_eq!(g.node_count(), 1);
        assert_eq!(g.edge_count(), 0);
        assert!(g.containers_of(IdFactory::element()).is_empty());
    }
}
