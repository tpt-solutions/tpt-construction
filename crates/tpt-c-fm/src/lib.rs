// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Facility management: COBie handover data, asset registers, spaces and systems.
//!
//! Provides types for handover data exchange (COBie-style), facility asset
//! registers, and the space/system taxonomy used in FM contexts.

use serde::{Deserialize, Serialize};
use tpt_c_core::AssetId;

/// A facility asset entry for handover registers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FacilityAsset {
    /// Asset identifier.
    pub id: AssetId,
    /// Human-readable name.
    pub name: String,
    /// System this asset belongs to (e.g. HVAC, electrical).
    pub system: String,
    /// Space / zone where the asset is installed.
    pub space: String,
    /// Manufacturer name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    /// Model number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Serial number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial_number: Option<String>,
}

impl FacilityAsset {
    /// Build a facility asset record.
    pub fn new(
        id: AssetId,
        name: impl Into<String>,
        system: impl Into<String>,
        space: impl Into<String>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            system: system.into(),
            space: space.into(),
            manufacturer: None,
            model: None,
            serial_number: None,
        }
    }

    /// Attach manufacturer/model info.
    pub fn with_manufacturer(
        mut self,
        manufacturer: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        self.manufacturer = Some(manufacturer.into());
        self.model = Some(model.into());
        self
    }

    /// Attach a serial number.
    pub fn with_serial(mut self, serial: impl Into<String>) -> Self {
        self.serial_number = Some(serial.into());
        self
    }
}

/// A COBie-style component record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CobieComponent {
    /// Component name.
    pub name: String,
    /// Description.
    pub description: String,
    /// Space where the component is installed.
    pub space: String,
    /// System name.
    pub system: String,
    /// Manufacturer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    /// Model number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_number: Option<String>,
}

impl CobieComponent {
    /// Build a COBie component record.
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        space: impl Into<String>,
        system: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            space: space.into(),
            system: system.into(),
            manufacturer: None,
            model_number: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_ids::IdFactory;

    fn full_asset() -> FacilityAsset {
        FacilityAsset::new(IdFactory::asset(), "AHU-1", "HVAC", "Level 1")
            .with_manufacturer("Trane", "S Helix")
            .with_serial("SN12345")
    }

    #[test]
    fn facility_asset_builder() {
        let id = IdFactory::asset();
        let asset = FacilityAsset::new(id, "AHU-1", "HVAC", "Level 1")
            .with_manufacturer("Trane", "S Helix")
            .with_serial("SN12345");
        assert_eq!(asset.system, "HVAC");
        assert_eq!(asset.space, "Level 1");
        assert_eq!(asset.manufacturer, Some("Trane".to_string()));
    }

    #[test]
    fn cobie_component_roundtrip() {
        let comp = CobieComponent::new("VAV-1", "Variable air volume box", "Room 101", "HVAC");
        let json = serde_json::to_string(&comp).unwrap();
        let back: CobieComponent = serde_json::from_str(&json).unwrap();
        assert_eq!(comp, back);
    }

    #[test]
    fn new_asset_has_no_optional_metadata() {
        let asset = FacilityAsset::new(IdFactory::asset(), "Pump", "Plumbing", "Plant room");
        assert_eq!(asset.name, "Pump");
        assert_eq!(asset.manufacturer, None);
        assert_eq!(asset.model, None);
        assert_eq!(asset.serial_number, None);
    }

    #[test]
    fn manufacturer_builder_sets_manufacturer_and_model_only() {
        let asset = FacilityAsset::new(IdFactory::asset(), "AHU-1", "HVAC", "Level 1")
            .with_manufacturer("Trane", "S Helix");
        assert_eq!(asset.manufacturer.as_deref(), Some("Trane"));
        assert_eq!(asset.model.as_deref(), Some("S Helix"));
        assert_eq!(asset.serial_number, None);
    }

    #[test]
    fn builders_are_last_write_wins_and_keep_identity() {
        let id = IdFactory::asset();
        let asset = FacilityAsset::new(id, "AHU-1", "HVAC", "Level 1")
            .with_manufacturer("Trane", "S Helix")
            .with_manufacturer("Carrier", "30RB")
            .with_serial("SN1")
            .with_serial("SN2");
        assert_eq!(asset.id, id);
        assert_eq!(asset.name, "AHU-1");
        assert_eq!(asset.manufacturer.as_deref(), Some("Carrier"));
        assert_eq!(asset.model.as_deref(), Some("30RB"));
        assert_eq!(asset.serial_number.as_deref(), Some("SN2"));
    }

    #[test]
    fn absent_optional_fields_are_omitted_from_json() {
        let asset = FacilityAsset::new(IdFactory::asset(), "Pump", "Plumbing", "Plant room");
        let value = serde_json::to_value(&asset).unwrap();
        let obj = value.as_object().unwrap();
        for key in ["id", "name", "system", "space"] {
            assert!(obj.contains_key(key), "missing {key}");
        }
        for key in ["manufacturer", "model", "serial_number"] {
            assert!(!obj.contains_key(key), "unexpected {key}");
        }
    }

    #[test]
    fn facility_asset_round_trips_with_unicode_text() {
        let asset = FacilityAsset::new(
            IdFactory::asset(),
            "Chiller – Level 1 ✓",
            "HVAC",
            "Plant room",
        )
        .with_manufacturer("Carrier", "30RB")
        .with_serial("SN-0001");
        let json = serde_json::to_string(&asset).unwrap();
        let back: FacilityAsset = serde_json::from_str(&json).unwrap();
        assert_eq!(back, asset);
    }

    #[test]
    fn missing_optional_fields_deserialize_as_none() {
        let mut value = serde_json::to_value(full_asset()).unwrap();
        let obj = value.as_object_mut().unwrap();
        for key in ["manufacturer", "model", "serial_number"] {
            obj.remove(key);
        }
        let back: FacilityAsset = serde_json::from_value(value).unwrap();
        assert_eq!(back.manufacturer, None);
        assert_eq!(back.model, None);
        assert_eq!(back.serial_number, None);
        assert_eq!(back.name, "AHU-1");
    }

    #[test]
    fn missing_required_fields_are_rejected() {
        for key in ["id", "name", "system", "space"] {
            let mut value = serde_json::to_value(full_asset()).unwrap();
            value.as_object_mut().unwrap().remove(key);
            assert!(
                serde_json::from_value::<FacilityAsset>(value).is_err(),
                "removing {key} should fail"
            );
        }
    }

    #[test]
    fn wrong_field_type_is_rejected() {
        let mut value = serde_json::to_value(full_asset()).unwrap();
        value["name"] = serde_json::json!(42);
        assert!(serde_json::from_value::<FacilityAsset>(value).is_err());
    }

    #[test]
    fn assets_differing_only_in_serial_are_not_equal() {
        let id = IdFactory::asset();
        let a = FacilityAsset::new(id, "AHU-1", "HVAC", "Level 1").with_serial("SN1");
        let b = a.clone().with_serial("SN2");
        assert_ne!(a, b);
        assert_eq!(a, a.clone());
    }

    #[test]
    fn cobie_optional_fields_default_to_none_and_are_skipped() {
        let comp = CobieComponent::new("VAV-1", "Box", "Room 101", "HVAC");
        assert_eq!(comp.manufacturer, None);
        assert_eq!(comp.model_number, None);
        let value = serde_json::to_value(&comp).unwrap();
        let obj = value.as_object().unwrap();
        assert!(!obj.contains_key("manufacturer"));
        assert!(!obj.contains_key("model_number"));
    }

    #[test]
    fn cobie_component_with_all_fields_uses_model_number_key() {
        let mut comp = CobieComponent::new("VAV-1", "Box", "Room 101", "HVAC");
        comp.manufacturer = Some("Trane".to_string());
        comp.model_number = Some("VCCX".to_string());
        let value = serde_json::to_value(&comp).unwrap();
        assert_eq!(value["model_number"], "VCCX");
        let back: CobieComponent = serde_json::from_value(value).unwrap();
        assert_eq!(back, comp);
    }

    #[test]
    fn cobie_component_missing_required_field_is_rejected() {
        let json = r#"{"name":"VAV-1","description":"Box","space":"Room 101"}"#;
        assert!(serde_json::from_str::<CobieComponent>(json).is_err());
    }

    #[test]
    fn asset_register_round_trips_in_order() {
        let register = vec![
            full_asset(),
            FacilityAsset::new(IdFactory::asset(), "Pump-2", "Plumbing", "Plant room"),
            full_asset().with_serial("SN-LAST"),
        ];
        let json = serde_json::to_string(&register).unwrap();
        let back: Vec<FacilityAsset> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, register);
    }
}
