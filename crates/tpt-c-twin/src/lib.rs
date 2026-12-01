// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Digital twin state, sensor mapping, live telemetry, spatial asset context.
//!
//! Provides the live state layer for digital twins: a snapshot of asset state,
//! sensor readings mapped to assets, and telemetry event streams.

use serde::{Deserialize, Serialize};
use tpt_c_ids::AssetId;

/// A reading from a sensor at a point in time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SensorReading {
    /// Sensor identifier.
    pub sensor_id: String,
    /// ISO 8601 timestamp of the reading.
    pub timestamp: String,
    /// Numeric value.
    pub value: f64,
    /// Unit of measure (e.g. "C", "kPa", "RPM").
    pub unit: String,
}

impl SensorReading {
    /// Build a sensor reading.
    pub fn new(
        sensor_id: impl Into<String>,
        timestamp: impl Into<String>,
        value: f64,
        unit: impl Into<String>,
    ) -> Self {
        Self {
            sensor_id: sensor_id.into(),
            timestamp: timestamp.into(),
            value,
            unit: unit.into(),
        }
    }
}

/// A mapping between an asset and its sensors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SensorMapping {
    /// Asset being monitored.
    pub asset_id: AssetId,
    /// Sensor identifiers attached to this asset.
    pub sensor_ids: Vec<String>,
}

impl SensorMapping {
    /// Build a sensor mapping.
    pub fn new(asset_id: AssetId) -> Self {
        Self {
            asset_id,
            sensor_ids: Vec::new(),
        }
    }

    /// Attach a sensor id.
    pub fn add_sensor(mut self, sensor_id: impl Into<String>) -> Self {
        self.sensor_ids.push(sensor_id.into());
        self
    }
}

/// The live digital twin state for a set of assets.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TwinState {
    /// Latest sensor readings keyed by sensor id.
    pub readings: Vec<SensorReading>,
    /// Asset-to-sensor mappings.
    pub mappings: Vec<SensorMapping>,
}

impl TwinState {
    /// Build an empty twin state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Push a new sensor reading.
    pub fn push_reading(&mut self, reading: SensorReading) {
        self.readings.push(reading);
    }

    /// Add a sensor mapping.
    pub fn add_mapping(&mut self, mapping: SensorMapping) {
        self.mappings.push(mapping);
    }

    /// The most recently pushed reading for a sensor, if any. This is push order,
    /// not timestamp order: an out-of-order push still counts as the latest.
    pub fn latest_for(&self, sensor_id: &str) -> Option<&SensorReading> {
        self.readings
            .iter()
            .rev()
            .find(|r| r.sensor_id == sensor_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_ids::IdFactory;

    #[test]
    fn twin_state_latest_reading() {
        let mut state = TwinState::new();
        let asset_id = IdFactory::asset();
        state.push_reading(SensorReading::new("T-1", "2026-01-01T00:00:00Z", 22.5, "C"));
        state.push_reading(SensorReading::new("T-1", "2026-01-01T01:00:00Z", 23.0, "C"));
        state.add_mapping(SensorMapping::new(asset_id).add_sensor("T-1"));
        let latest = state.latest_for("T-1").unwrap();
        assert_eq!(latest.value, 23.0);
    }

    #[test]
    fn new_state_is_empty_and_default_matches_new() {
        let fresh = TwinState::new();
        assert!(fresh.readings.is_empty());
        assert!(fresh.mappings.is_empty());
        assert!(fresh.latest_for("T-1").is_none());
        let default = TwinState::default();
        assert_eq!(
            serde_json::to_value(&fresh).unwrap(),
            serde_json::to_value(&default).unwrap()
        );
    }

    #[test]
    fn latest_for_unknown_sensor_is_none() {
        let mut state = TwinState::new();
        state.push_reading(SensorReading::new(
            "P-1",
            "2026-01-01T00:00:00Z",
            101.3,
            "kPa",
        ));
        assert!(state.latest_for("T-1").is_none());
    }

    #[test]
    fn latest_for_matches_sensor_id_exactly() {
        let mut state = TwinState::new();
        state.push_reading(SensorReading::new(
            "T-10",
            "2026-01-01T00:00:00Z",
            10.0,
            "C",
        ));
        state.push_reading(SensorReading::new("t-1", "2026-01-01T00:00:00Z", 1.0, "C"));
        assert!(state.latest_for("T-1").is_none());
        assert!(state.latest_for("T").is_none());
        assert_eq!(state.latest_for("T-10").unwrap().value, 10.0);
    }

    #[test]
    fn latest_for_tracks_each_sensor_independently() {
        let mut state = TwinState::new();
        state.push_reading(SensorReading::new("T-1", "2026-01-01T00:00:00Z", 20.0, "C"));
        state.push_reading(SensorReading::new(
            "RPM-1",
            "2026-01-01T00:00:00Z",
            1500.0,
            "RPM",
        ));
        state.push_reading(SensorReading::new("T-1", "2026-01-01T00:05:00Z", 21.0, "C"));
        state.push_reading(SensorReading::new(
            "P-1",
            "2026-01-01T00:05:00Z",
            101.0,
            "kPa",
        ));

        let t = state.latest_for("T-1").unwrap();
        assert_eq!(t.value, 21.0);
        assert_eq!(t.timestamp, "2026-01-01T00:05:00Z");
        assert_eq!(state.latest_for("RPM-1").unwrap().unit, "RPM");
        assert_eq!(state.latest_for("P-1").unwrap().value, 101.0);
        assert_eq!(state.readings.len(), 4);
    }

    #[test]
    fn sensor_mapping_collects_sensors_in_order() {
        let asset_id = IdFactory::asset();
        let mapping = SensorMapping::new(asset_id)
            .add_sensor("T-1")
            .add_sensor("P-1");
        assert_eq!(mapping.asset_id, asset_id);
        assert_eq!(mapping.sensor_ids, ["T-1", "P-1"]);
        assert!(SensorMapping::new(asset_id).sensor_ids.is_empty());
    }

    #[test]
    fn add_mapping_does_not_affect_readings() {
        let mut state = TwinState::new();
        state.add_mapping(SensorMapping::new(IdFactory::asset()).add_sensor("T-1"));
        assert_eq!(state.mappings.len(), 1);
        assert!(state.readings.is_empty());
        assert!(state.latest_for("T-1").is_none());
    }

    #[test]
    fn sensor_reading_round_trips_through_json() {
        let reading = SensorReading::new("FLOW-3", "2026-07-04T12:30:00Z", -0.75, "L/s");
        let json = serde_json::to_string(&reading).unwrap();
        let back: SensorReading = serde_json::from_str(&json).unwrap();
        assert_eq!(back, reading);
    }

    #[test]
    fn twin_state_round_trips_through_json() {
        let asset_id = IdFactory::asset();
        let mut state = TwinState::new();
        state.push_reading(SensorReading::new("T-1", "2026-01-01T00:00:00Z", 22.5, "C"));
        state.push_reading(SensorReading::new("T-1", "2026-01-01T01:00:00Z", 23.0, "C"));
        state.add_mapping(SensorMapping::new(asset_id).add_sensor("T-1"));

        let json = serde_json::to_string(&state).unwrap();
        let back: TwinState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.readings, state.readings);
        assert_eq!(back.mappings, state.mappings);
        assert_eq!(back.latest_for("T-1").unwrap().value, 23.0);
    }

    #[test]
    fn empty_state_serializes_to_empty_arrays() {
        let value = serde_json::to_value(TwinState::new()).unwrap();
        assert_eq!(value, serde_json::json!({"readings": [], "mappings": []}));
    }

    #[test]
    fn non_numeric_reading_value_is_rejected() {
        let json = serde_json::json!({
            "sensor_id": "T-1",
            "timestamp": "2026-01-01T00:00:00Z",
            "value": "hot",
            "unit": "C",
        });
        assert!(serde_json::from_value::<SensorReading>(json).is_err());
    }

    #[test]
    fn malformed_asset_id_in_mapping_is_rejected() {
        let json = serde_json::json!({"asset_id": "nope", "sensor_ids": ["T-1"]});
        assert!(serde_json::from_value::<SensorMapping>(json).is_err());
    }

    #[test]
    fn latest_is_push_order_not_timestamp_order() {
        // Documented behaviour: an out-of-order push still counts as the latest.
        let mut state = TwinState::new();
        state.push_reading(SensorReading::new(
            "P-1",
            "2026-01-01T10:00:00Z",
            101.0,
            "kPa",
        ));
        state.push_reading(SensorReading::new(
            "P-1",
            "2026-01-01T09:00:00Z",
            99.0,
            "kPa",
        ));
        let latest = state.latest_for("P-1").expect("a reading");
        assert_eq!(latest.timestamp, "2026-01-01T09:00:00Z");
    }
}
