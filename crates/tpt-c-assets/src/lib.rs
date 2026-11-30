// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asset lifecycle, warranties, serial numbers, replacements, maintenance schedules.
//!
//! Tracks physical assets from commissioning through operation to replacement,
//! including warranty windows and service intervals.

use serde::{Deserialize, Serialize};
use tpt_c_core::AssetId;

/// Lifecycle status of an asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetStatus {
    /// Asset is installed and operational.
    Active,
    /// Asset is temporarily out of service.
    Standby,
    /// Asset is undergoing maintenance or repair.
    UnderMaintenance,
    /// Asset has been decommissioned.
    Retired,
    /// Asset has been replaced.
    Replaced,
}

/// An asset record with lifecycle and warranty metadata.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    /// Stable asset identifier.
    pub id: AssetId,
    /// Human-readable name.
    pub name: String,
    /// Current lifecycle status.
    pub status: AssetStatus,
    /// Serial number, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial_number: Option<String>,
    /// Warranty expiry date (ISO 8601).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warranty_expiry: Option<String>,
    /// Installation date (ISO 8601).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_date: Option<String>,
    /// Replacement asset id, if this asset has been replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<AssetId>,
}

impl Asset {
    /// Create a new active asset.
    pub fn new(id: AssetId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            status: AssetStatus::Active,
            serial_number: None,
            warranty_expiry: None,
            install_date: None,
            replaced_by: None,
        }
    }

    /// Attach a serial number.
    pub fn with_serial(mut self, serial: impl Into<String>) -> Self {
        self.serial_number = Some(serial.into());
        self
    }

    /// Set the warranty expiry date.
    pub fn with_warranty(mut self, expiry: impl Into<String>) -> Self {
        self.warranty_expiry = Some(expiry.into());
        self
    }

    /// Set the installation date.
    pub fn with_install_date(mut self, date: impl Into<String>) -> Self {
        self.install_date = Some(date.into());
        self
    }

    /// Mark the asset as replaced by another.
    pub fn replace(mut self, new_id: AssetId) -> Self {
        self.status = AssetStatus::Replaced;
        self.replaced_by = Some(new_id);
        self
    }

    /// True if the asset is still in active service.
    pub fn is_active(&self) -> bool {
        matches!(self.status, AssetStatus::Active | AssetStatus::Standby)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_ids::IdFactory;

    #[test]
    fn asset_lifecycle() {
        let id = IdFactory::asset();
        let mut asset = Asset::new(id, "Chiller-1")
            .with_serial("SN999")
            .with_warranty("2028-06-01")
            .with_install_date("2026-01-15");
        assert!(asset.is_active());
        let new_id = IdFactory::asset();
        asset = asset.replace(new_id);
        assert_eq!(asset.status, AssetStatus::Replaced);
        assert_eq!(asset.replaced_by, Some(new_id));
    }

    #[test]
    fn new_asset_starts_active_with_no_optional_metadata() {
        let asset = Asset::new(IdFactory::asset(), "Pump-7");
        assert_eq!(asset.name, "Pump-7");
        assert_eq!(asset.status, AssetStatus::Active);
        assert!(asset.is_active());
        assert!(asset.serial_number.is_none());
        assert!(asset.warranty_expiry.is_none());
        assert!(asset.install_date.is_none());
        assert!(asset.replaced_by.is_none());
    }

    #[test]
    fn is_active_only_for_active_and_standby() {
        let cases = [
            (AssetStatus::Active, true),
            (AssetStatus::Standby, true),
            (AssetStatus::UnderMaintenance, false),
            (AssetStatus::Retired, false),
            (AssetStatus::Replaced, false),
        ];
        for (status, expected) in cases {
            let mut asset = Asset::new(IdFactory::asset(), "AHU-1");
            asset.status = status;
            assert_eq!(asset.is_active(), expected, "status {status:?}");
        }
    }

    #[test]
    fn replace_keeps_existing_metadata_and_records_successor() {
        let original = IdFactory::asset();
        let successor = IdFactory::asset();
        let asset = Asset::new(original, "Boiler-2")
            .with_serial("B-42")
            .with_warranty("2029-01-01")
            .with_install_date("2020-05-05")
            .replace(successor);
        assert_eq!(asset.id, original);
        assert_eq!(asset.status, AssetStatus::Replaced);
        assert_eq!(asset.replaced_by, Some(successor));
        assert_ne!(asset.replaced_by, Some(original));
        assert_eq!(asset.serial_number.as_deref(), Some("B-42"));
        assert_eq!(asset.warranty_expiry.as_deref(), Some("2029-01-01"));
        assert_eq!(asset.install_date.as_deref(), Some("2020-05-05"));
        assert!(!asset.is_active());
    }

    #[test]
    fn builders_overwrite_previous_values() {
        let asset = Asset::new(IdFactory::asset(), "Fan")
            .with_serial("OLD")
            .with_serial("NEW")
            .with_warranty("2027-01-01")
            .with_warranty("2028-01-01");
        assert_eq!(asset.serial_number.as_deref(), Some("NEW"));
        assert_eq!(asset.warranty_expiry.as_deref(), Some("2028-01-01"));
    }

    #[test]
    fn asset_status_serializes_as_snake_case() {
        let cases = [
            (AssetStatus::Active, "active"),
            (AssetStatus::Standby, "standby"),
            (AssetStatus::UnderMaintenance, "under_maintenance"),
            (AssetStatus::Retired, "retired"),
            (AssetStatus::Replaced, "replaced"),
        ];
        for (status, text) in cases {
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            let back: AssetStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(back, status);
        }
    }

    #[test]
    fn absent_optional_fields_are_omitted_from_json() {
        let asset = Asset::new(IdFactory::asset(), "Lift-1");
        let value = serde_json::to_value(&asset).unwrap();
        let object = value.as_object().unwrap();
        assert!(!object.contains_key("serial_number"));
        assert!(!object.contains_key("warranty_expiry"));
        assert!(!object.contains_key("install_date"));
        assert!(!object.contains_key("replaced_by"));
        assert_eq!(object["status"], "active");
    }

    #[test]
    fn fully_populated_asset_round_trips_through_json() {
        let asset = Asset::new(IdFactory::asset(), "Chiller-9")
            .with_serial("CH-9001")
            .with_warranty("2031-03-31")
            .with_install_date("2025-04-01")
            .replace(IdFactory::asset());
        let json = serde_json::to_string(&asset).unwrap();
        let back: Asset = serde_json::from_str(&json).unwrap();
        assert_eq!(back, asset);
    }

    #[test]
    fn minimal_json_deserializes_with_absent_optionals_as_none() {
        let id = IdFactory::asset();
        let json = serde_json::json!({
            "id": id,
            "name": "Generator",
            "status": "standby",
        });
        let asset: Asset = serde_json::from_value(json).unwrap();
        assert_eq!(asset.id, id);
        assert_eq!(asset.status, AssetStatus::Standby);
        assert!(asset.is_active());
        assert!(asset.serial_number.is_none());
        assert!(asset.replaced_by.is_none());
    }

    #[test]
    fn unknown_status_is_rejected() {
        let json = serde_json::json!({
            "id": IdFactory::asset(),
            "name": "Generator",
            "status": "decommissioned",
        });
        assert!(serde_json::from_value::<Asset>(json).is_err());
    }

    #[test]
    fn malformed_asset_id_is_rejected() {
        let json = serde_json::json!({
            "id": "not-a-uuid",
            "name": "Generator",
            "status": "active",
        });
        assert!(serde_json::from_value::<Asset>(json).is_err());
    }
}
