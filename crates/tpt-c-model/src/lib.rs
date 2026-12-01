// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The neutral construction domain model.
//!
//! File-format parsers (IFC, glTF, ...) and domain engines (takeoff, cost,
//! scheduling) all speak this model. It is serializable, deterministic, and
//! free of any IO. Geometry is referenced opaquely; rich geometric processing
//! lives in `tpt-c-geometry`.

use serde::{Deserialize, Serialize};
use tpt_c_classification::{Classification, ClassificationSystem};
use tpt_c_core::{ElementId, Identified, ProjectId};
use tpt_c_ids::ExternalId;
use tpt_c_units::{Area, Count, Duration, Length, Mass, Volume};

pub mod graph;
pub mod mock;

/// A typed property value carried in a property set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum PropertyValue {
    /// Free text.
    Text(String),
    /// Numeric scalar (no unit).
    Number(f64),
    /// Boolean flag.
    Boolean(bool),
}

/// A named property.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Property {
    /// Property name.
    pub name: String,
    /// Property value.
    pub value: PropertyValue,
}

/// A set of related properties, e.g. `Pset_WallCommon`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PropertySet {
    /// Property set name.
    pub name: String,
    /// Members.
    pub properties: Vec<Property>,
}

impl PropertySet {
    /// Build a property set.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            properties: Vec::new(),
        }
    }
    /// Add a property, returning self for chaining.
    pub fn with(mut self, name: impl Into<String>, value: PropertyValue) -> Self {
        self.properties.push(Property {
            name: name.into(),
            value,
        });
        self
    }
}

/// A physical quantity extracted from (or assigned to) an element.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Quantity {
    /// Linear measure (e.g. length of a beam).
    Length(Length),
    /// Area measure (e.g. formwork).
    Area(Area),
    /// Volume measure (e.g. concrete).
    Volume(Volume),
    /// Count ("each").
    Count(Count),
    /// Mass (e.g. rebar).
    Mass(Mass),
    /// Duration.
    Duration(Duration),
}

impl Quantity {
    /// The magnitude in the unit [`tpt_c_units`] uses for each kind: metres,
    /// square metres, cubic metres, kilograms, hours (durations), or a count.
    /// Not every kind uses SI base units; durations are in hours.
    pub fn base_value(&self) -> f64 {
        match self {
            Quantity::Length(l) => l.meters(),
            Quantity::Area(a) => a.square_meters(),
            Quantity::Volume(v) => v.cubic_meters(),
            Quantity::Count(c) => c.each(),
            Quantity::Mass(m) => m.kilograms(),
            Quantity::Duration(d) => d.hours(),
        }
    }
}

/// A named set of quantities, e.g. `BaseQuantities`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct QuantitySet {
    /// Quantity set name.
    pub name: String,
    /// Members.
    pub quantities: Vec<NamedQuantity>,
}

/// A quantity with a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NamedQuantity {
    /// Quantity name, e.g. `GrossVolume`.
    pub name: String,
    /// The quantity itself.
    pub quantity: Quantity,
}

impl QuantitySet {
    /// Build a quantity set.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            quantities: Vec::new(),
        }
    }
    /// Add a named quantity.
    pub fn with(mut self, name: impl Into<String>, quantity: Quantity) -> Self {
        self.quantities.push(NamedQuantity {
            name: name.into(),
            quantity,
        });
        self
    }
}

/// A single layer of a layered material element (wall, slab, roof).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MaterialLayer {
    /// Material name / identifier.
    pub material: String,
    /// Layer thickness.
    pub thickness: Length,
}

/// A physical, individually identifiable building element.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Element {
    /// Stable element id.
    pub id: ElementId,
    /// Human-readable name.
    pub name: String,
    /// Coarse element category (Wall, Slab, Column, ...).
    pub category: String,
    /// Optional parent storey.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storey_id: Option<String>,
    /// Layer stack for layered elements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub material_layers: Vec<MaterialLayer>,
    /// Attached property sets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub property_sets: Vec<PropertySet>,
    /// Attached quantity sets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quantity_sets: Vec<QuantitySet>,
    /// Optional classification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classification: Option<Classification>,
    /// Optional external id (IFC GUID, Revit id, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_id: Option<ExternalId>,
}

impl Element {
    /// Build an element.
    pub fn new(id: ElementId, name: impl Into<String>, category: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            category: category.into(),
            storey_id: None,
            material_layers: Vec::new(),
            property_sets: Vec::new(),
            quantity_sets: Vec::new(),
            classification: None,
            external_id: None,
        }
    }
    /// Set the parent storey id.
    pub fn in_storey(mut self, storey_id: impl Into<String>) -> Self {
        self.storey_id = Some(storey_id.into());
        self
    }
    /// Attach a classification.
    pub fn classified(mut self, c: Classification) -> Self {
        self.classification = Some(c);
        self
    }
    /// Attach an external id.
    pub fn with_external_id(mut self, id: ExternalId) -> Self {
        self.external_id = Some(id);
        self
    }
    /// Add a material layer.
    pub fn with_layer(mut self, material: impl Into<String>, thickness: Length) -> Self {
        self.material_layers.push(MaterialLayer {
            material: material.into(),
            thickness,
        });
        self
    }
    /// Add a property set.
    pub fn with_property_set(mut self, ps: PropertySet) -> Self {
        self.property_sets.push(ps);
        self
    }
    /// Add a quantity set.
    pub fn with_quantity_set(mut self, qs: QuantitySet) -> Self {
        self.quantity_sets.push(qs);
        self
    }
}

impl Identified for Element {
    type Id = ElementId;
    fn id(&self) -> ElementId {
        self.id
    }
}

/// A grouping of elements assembled together (e.g. a curtain wall unit).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Assembly {
    /// Stable assembly id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Constituent elements.
    pub elements: Vec<ElementId>,
}

/// A spatial zone (room, space) used for area takeoffs and FM.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Zone {
    /// Stable zone id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Gross area if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gross_area: Option<Area>,
}

/// A functional or discipline system grouping elements (HVAC, fire, struct).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct System {
    /// Stable system id.
    pub id: String,
    /// Name.
    pub name: String,
    /// System classification (e.g. `HVAC`, `Structural`).
    pub system_type: String,
    /// Member elements.
    pub elements: Vec<ElementId>,
}

/// A building storey / level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Storey {
    /// Stable storey id.
    pub id: String,
    /// Name (e.g. `Level 2`).
    pub name: String,
    /// Elevation above datum.
    pub elevation: Length,
    /// Member elements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<ElementId>,
}

/// A building aggregating storeys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Building {
    /// Stable building id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Storeys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub storeys: Vec<Storey>,
}

/// A site holding buildings and standalone elements.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Site {
    /// Stable site id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Buildings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buildings: Vec<Building>,
    /// Elements not belonging to a building.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<ElementId>,
}

/// The root project aggregate: containers plus a flat element registry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Project {
    /// Project id.
    pub id: ProjectId,
    /// Project name.
    pub name: String,
    /// Default classification system used by the project.
    pub default_system: ClassificationSystem,
    /// Sites.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sites: Vec<Site>,
    /// All elements, in insertion order. Lookup by id is a linear scan, and
    /// `add_element` does not reject duplicate ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<Element>,
}

impl Project {
    /// Build an empty project.
    pub fn new(id: ProjectId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            default_system: ClassificationSystem::MasterFormat,
            sites: Vec::new(),
            elements: Vec::new(),
        }
    }

    /// Set the default classification system.
    pub fn with_default_system(mut self, system: ClassificationSystem) -> Self {
        self.default_system = system;
        self
    }

    /// Add an element to the registry.
    pub fn add_element(&mut self, element: Element) {
        self.elements.push(element);
    }

    /// Look up an element by id.
    pub fn element(&self, id: ElementId) -> Option<&Element> {
        self.elements.iter().find(|e| e.id == id)
    }

    /// All elements of a given category.
    pub fn elements_of_category<'a>(
        &'a self,
        category: &'a str,
    ) -> impl Iterator<Item = &'a Element> {
        self.elements.iter().filter(move |e| e.category == category)
    }

    /// Total count of elements.
    pub fn element_count(&self) -> usize {
        self.elements.len()
    }
}

/// Errors from validated model operations.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ModelError {
    /// An element with this id is already in the registry.
    #[error("element {0} is already in the registry")]
    DuplicateElement(ElementId),
    /// A quantity is NaN, infinite or negative in its canonical unit.
    #[error("quantity `{name}` on element {element} is not finite and non-negative")]
    InvalidQuantity {
        /// The element that carries the quantity.
        element: ElementId,
        /// The quantity's name.
        name: String,
    },
}

impl Element {
    /// Check that every quantity is finite and non-negative in its canonical unit.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidQuantity`] for the first quantity that fails.
    pub fn validate(&self) -> Result<(), ModelError> {
        for set in &self.quantity_sets {
            for q in &set.quantities {
                let v = q.quantity.base_value();
                if !(v.is_finite() && v >= 0.0) {
                    return Err(ModelError::InvalidQuantity {
                        element: self.id,
                        name: q.name.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

impl Project {
    /// Add an element after validating its quantities and checking its id is new.
    /// [`Project::add_element`] does neither check, and is kept for callers that
    /// have already validated their input.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::InvalidQuantity`] or [`ModelError::DuplicateElement`].
    /// The registry is unchanged on error.
    pub fn try_add_element(&mut self, element: Element) -> Result<(), ModelError> {
        element.validate()?;
        if self.elements.iter().any(|e| e.id == element.id) {
            return Err(ModelError::DuplicateElement(element.id));
        }
        self.elements.push(element);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_classification::ClassificationSystem;
    use tpt_c_ids::IdFactory;

    #[test]
    fn build_and_query_project() {
        let mut p = Project::new(ProjectId::nil(), "Demo")
            .with_default_system(ClassificationSystem::UniFormat);
        let e = Element::new(IdFactory::element(), "W1", "Wall")
            .classified(Classification::new(
                ClassificationSystem::MasterFormat,
                "03 30 00",
            ))
            .with_quantity_set(
                QuantitySet::new("BaseQuantities")
                    .with("Length", Quantity::Length(Length::from_feet(20.0))),
            );
        p.add_element(e);
        assert_eq!(p.element_count(), 1);
        assert_eq!(p.elements_of_category("Wall").count(), 1);
        let el = p.elements.first().unwrap();
        assert_eq!(
            el.quantity_sets[0].quantities[0].quantity,
            Quantity::Length(Length::from_feet(20.0))
        );
    }

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn new_project_defaults_to_masterformat_and_is_empty() {
        let p = Project::new(ProjectId::nil(), "Empty");
        assert_eq!(p.name, "Empty");
        assert_eq!(p.default_system, ClassificationSystem::MasterFormat);
        assert!(p.sites.is_empty());
        assert!(p.elements.is_empty());
        assert_eq!(p.element_count(), 0);
        assert!(p.element(IdFactory::element()).is_none());
    }

    #[test]
    fn element_lookup_finds_only_the_matching_id() {
        let mut p = Project::new(ProjectId::nil(), "Lookup");
        let wanted = IdFactory::element();
        let other = IdFactory::element();
        p.add_element(Element::new(other, "Slab-A", "Slab"));
        p.add_element(Element::new(wanted, "Column-1", "Column"));
        assert_eq!(p.element_count(), 2);
        assert_eq!(p.element(wanted).unwrap().name, "Column-1");
        assert_eq!(p.element(other).unwrap().name, "Slab-A");
        assert!(p.element(IdFactory::element()).is_none());
    }

    #[test]
    fn category_filter_is_exact_and_preserves_order() {
        let mut p = Project::new(ProjectId::nil(), "Filter");
        p.add_element(Element::new(IdFactory::element(), "W1", "Wall"));
        p.add_element(Element::new(IdFactory::element(), "S1", "Slab"));
        p.add_element(Element::new(IdFactory::element(), "W2", "Wall"));
        let names: Vec<&str> = p
            .elements_of_category("Wall")
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(names, ["W1", "W2"]);
        assert_eq!(p.elements_of_category("wall").count(), 0);
        assert_eq!(p.elements_of_category("Roof").count(), 0);
    }

    #[test]
    fn element_builders_populate_every_field() {
        let id = IdFactory::element();
        let external = ExternalId::IfcGuid("0YvctVUKr0kugbFTf53O9L".to_string());
        let e = Element::new(id, "Wall-A", "Wall")
            .in_storey("L2")
            .classified(Classification::new(
                ClassificationSystem::Uniclass,
                "Ss_25_10_30",
            ))
            .with_external_id(external.clone())
            .with_layer("Brick", Length::from_meters(0.1))
            .with_layer("Insulation", Length::from_meters(0.05))
            .with_property_set(
                PropertySet::new("Pset_WallCommon")
                    .with("IsExternal", PropertyValue::Boolean(true)),
            )
            .with_quantity_set(QuantitySet::new("BaseQuantities"));

        assert_eq!(e.id(), id);
        assert_eq!(e.storey_id.as_deref(), Some("L2"));
        assert_eq!(e.classification.as_ref().unwrap().code, "Ss_25_10_30");
        assert_eq!(e.external_id, Some(external));
        assert_eq!(e.material_layers.len(), 2);
        assert_eq!(e.material_layers[1].material, "Insulation");
        assert_close(e.material_layers[0].thickness.meters(), 0.1);
        assert_eq!(e.property_sets[0].name, "Pset_WallCommon");
        assert_eq!(e.quantity_sets[0].name, "BaseQuantities");
    }

    #[test]
    fn property_set_keeps_members_in_order() {
        let ps = PropertySet::new("Pset_Test")
            .with("Label", PropertyValue::Text("A".into()))
            .with("Rating", PropertyValue::Number(2.5))
            .with("Flag", PropertyValue::Boolean(false));
        assert_eq!(ps.properties.len(), 3);
        assert_eq!(ps.properties[0].name, "Label");
        assert_eq!(ps.properties[1].value, PropertyValue::Number(2.5));
        assert_eq!(ps.properties[2].value, PropertyValue::Boolean(false));
    }

    #[test]
    fn base_value_converts_each_quantity_to_canonical_unit() {
        assert_close(
            Quantity::Length(Length::from_feet(20.0)).base_value(),
            6.096,
        );
        assert_close(Quantity::Length(Length::from_meters(3.5)).base_value(), 3.5);
        assert_close(
            Quantity::Area(Area::from_square_meters(12.5)).base_value(),
            12.5,
        );
        assert_close(
            Quantity::Volume(Volume::from_cubic_yards(1.0)).base_value(),
            0.9144_f64.powi(3),
        );
        assert_close(Quantity::Count(Count::from_each(4.0)).base_value(), 4.0);
        assert_close(
            Quantity::Mass(Mass::from_kilograms(250.0)).base_value(),
            250.0,
        );
        assert_close(
            Quantity::Duration(Duration::from_days(2.0)).base_value(),
            48.0,
        );
    }

    #[test]
    fn quantity_serializes_with_type_tag_and_round_trips() {
        let q = Quantity::Mass(Mass::from_kilograms(12.0));
        let value = serde_json::to_value(q).unwrap();
        assert_eq!(value["type"], "mass");
        assert_close(value["value"].as_f64().unwrap(), 12.0);
        let back: Quantity = serde_json::from_value(value).unwrap();
        assert_eq!(back, q);
    }

    #[test]
    fn property_value_round_trips_every_variant() {
        let values = [
            PropertyValue::Text("concrete".into()),
            PropertyValue::Number(-0.125),
            PropertyValue::Boolean(true),
        ];
        for v in values {
            let json = serde_json::to_string(&v).unwrap();
            let back: PropertyValue = serde_json::from_str(&json).unwrap();
            assert_eq!(back, v);
        }
        let text = serde_json::to_value(PropertyValue::Text("x".into())).unwrap();
        assert_eq!(text, serde_json::json!({"type": "text", "value": "x"}));
    }

    #[test]
    fn unknown_property_value_tag_is_rejected() {
        let json = serde_json::json!({"type": "date", "value": "2026-01-01"});
        assert!(serde_json::from_value::<PropertyValue>(json).is_err());
    }

    #[test]
    fn element_json_omits_empty_optionals() {
        let e = Element::new(IdFactory::element(), "Bare", "Beam");
        let value = serde_json::to_value(&e).unwrap();
        let object = value.as_object().unwrap();
        for key in [
            "storey_id",
            "material_layers",
            "property_sets",
            "quantity_sets",
            "classification",
            "external_id",
        ] {
            assert!(!object.contains_key(key), "unexpected key {key}");
        }
        let back: Element = serde_json::from_value(value).unwrap();
        assert_eq!(back, e);
    }

    #[test]
    fn fully_populated_element_round_trips_through_json() {
        let e = Element::new(IdFactory::element(), "Slab-2", "Slab")
            .in_storey("L1")
            .classified(
                Classification::new(ClassificationSystem::MasterFormat, "03 30 00")
                    .with_title("Cast-in-place concrete"),
            )
            .with_external_id(ExternalId::RevitId("123456".into()))
            .with_layer("Concrete", Length::from_meters(0.2))
            .with_property_set(
                PropertySet::new("Pset_SlabCommon")
                    .with("LoadBearing", PropertyValue::Boolean(true))
                    .with("Grade", PropertyValue::Text("C32".into())),
            )
            .with_quantity_set(
                QuantitySet::new("BaseQuantities")
                    .with(
                        "GrossVolume",
                        Quantity::Volume(Volume::from_cubic_meters(14.5)),
                    )
                    .with("Count", Quantity::Count(Count::from_each(1.0))),
            );
        let json = serde_json::to_string(&e).unwrap();
        let back: Element = serde_json::from_str(&json).unwrap();
        assert_eq!(back, e);
    }

    #[test]
    fn external_id_variants_round_trip() {
        let ids = [
            ExternalId::IfcGuid("guid".into()),
            ExternalId::RevitId("rev".into()),
            ExternalId::CostCode("03 30 00".into()),
            ExternalId::AssetTag("TAG-1".into()),
            ExternalId::Other("misc".into()),
        ];
        for id in ids {
            let json = serde_json::to_string(&id).unwrap();
            let back: ExternalId = serde_json::from_str(&json).unwrap();
            assert_eq!(back, id);
        }
    }

    #[test]
    fn groupings_and_containers_round_trip_through_json() {
        let wall = IdFactory::element();
        let slab = IdFactory::element();
        let storey = Storey {
            id: "L1".into(),
            name: "Level 1".into(),
            elevation: Length::from_meters(0.0),
            elements: vec![wall, slab],
        };
        let project = Project {
            id: ProjectId::nil(),
            name: "Tower".into(),
            default_system: ClassificationSystem::OmniClass,
            sites: vec![Site {
                id: "SITE".into(),
                name: "Main".into(),
                buildings: vec![Building {
                    id: "B1".into(),
                    name: "Block A".into(),
                    storeys: vec![storey],
                }],
                elements: vec![slab],
            }],
            elements: vec![
                Element::new(wall, "W", "Wall"),
                Element::new(slab, "S", "Slab"),
            ],
        };
        let json = serde_json::to_string(&project).unwrap();
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back, project);

        let groupings = (
            Assembly {
                id: "A1".into(),
                name: "Curtain unit".into(),
                elements: vec![wall, slab],
            },
            Zone {
                id: "Z1".into(),
                name: "Lobby".into(),
                gross_area: Some(Area::from_square_meters(80.0)),
            },
            System {
                id: "SY1".into(),
                name: "Supply air".into(),
                system_type: "HVAC".into(),
                elements: vec![wall],
            },
        );
        let json = serde_json::to_string(&groupings).unwrap();
        let back: (Assembly, Zone, System) = serde_json::from_str(&json).unwrap();
        assert_eq!(back, groupings);
    }

    #[test]
    fn zone_without_gross_area_omits_the_key() {
        let zone = Zone {
            id: "Z2".into(),
            name: "Store".into(),
            gross_area: None,
        };
        let value = serde_json::to_value(&zone).unwrap();
        assert!(!value.as_object().unwrap().contains_key("gross_area"));
    }

    #[test]
    fn project_rejects_unknown_classification_system() {
        let json = serde_json::json!({
            "id": ProjectId::nil(),
            "name": "Bad",
            "default_system": "dewey",
        });
        assert!(serde_json::from_value::<Project>(json).is_err());
    }

    #[test]
    fn try_add_element_refuses_duplicates_and_invalid_quantities() {
        use tpt_c_core::ProjectId;
        let mut p = Project::new(ProjectId::nil(), "Site");
        let id = ElementId::from_uuid(uuid::Uuid::from_u128(11));
        let mut bad = Element {
            id,
            name: "Slab".into(),
            category: "Slab".into(),
            storey_id: None,
            material_layers: Vec::new(),
            property_sets: Vec::new(),
            quantity_sets: vec![QuantitySet {
                name: "Qto_SlabBaseQuantities".into(),
                quantities: vec![NamedQuantity {
                    name: "NetArea".into(),
                    quantity: Quantity::Area(Area::from_square_meters(f64::NAN)),
                }],
            }],
            classification: None,
            external_id: None,
        };
        assert!(matches!(
            p.try_add_element(bad.clone()),
            Err(ModelError::InvalidQuantity { .. })
        ));
        assert!(p.elements.is_empty());

        bad.quantity_sets[0].quantities[0].quantity =
            Quantity::Area(Area::from_square_meters(12.0));
        p.try_add_element(bad.clone()).unwrap();
        assert_eq!(
            p.try_add_element(bad),
            Err(ModelError::DuplicateElement(id))
        );
        assert_eq!(p.elements.len(), 1);
    }
}
