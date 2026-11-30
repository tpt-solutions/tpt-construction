// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Preventive and corrective maintenance, work orders, and service history.
//!
//! Models the maintenance lifecycle for assets: scheduled preventive tasks,
//! reactive corrective work orders, and a read-only service history.

use serde::{Deserialize, Serialize};
use tpt_c_core::AssetId;

/// Maintenance kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaintenanceKind {
    /// Scheduled preventive maintenance.
    Preventive,
    /// Unplanned corrective repair.
    Corrective,
    /// Inspection or condition assessment.
    Inspection,
    /// Upgrade or modification.
    Modification,
}

/// Current state of a maintenance work order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaintenanceStatus {
    /// Work order has been requested.
    Requested,
    /// Work order has been approved and scheduled.
    Scheduled,
    /// Work is in progress.
    InProgress,
    /// Work is complete and verified.
    Completed,
    /// Work order has been cancelled.
    Cancelled,
}

/// A maintenance work order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkOrder {
    /// Work order identifier.
    pub id: String,
    /// Target asset.
    pub asset_id: AssetId,
    /// Kind of maintenance.
    pub kind: MaintenanceKind,
    /// Current status.
    pub status: MaintenanceStatus,
    /// Description of the work.
    pub description: String,
    /// Service history entries, in the order they were recorded. The field is
    /// public, so the order is not enforced by this type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<ServiceEntry>,
}

impl WorkOrder {
    /// Create a new requested work order.
    pub fn new(
        id: impl Into<String>,
        asset_id: AssetId,
        kind: MaintenanceKind,
        description: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            asset_id,
            kind,
            status: MaintenanceStatus::Requested,
            description: description.into(),
            history: Vec::new(),
        }
    }

    /// Advance the work order status.
    pub fn transition(&mut self, status: MaintenanceStatus) {
        self.status = status;
    }

    /// Append a service history entry.
    pub fn add_entry(&mut self, entry: ServiceEntry) {
        self.history.push(entry);
    }
}

/// A single service history record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceEntry {
    /// ISO 8601 date of the service.
    pub date: String,
    /// Who performed the work.
    pub performed_by: String,
    /// Notes about the service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl ServiceEntry {
    /// Build a service entry.
    pub fn new(date: impl Into<String>, performed_by: impl Into<String>) -> Self {
        Self {
            date: date.into(),
            performed_by: performed_by.into(),
            notes: None,
        }
    }

    /// Attach notes.
    pub fn with_notes(mut self, notes: impl Into<String>) -> Self {
        self.notes = Some(notes.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_ids::IdFactory;

    #[test]
    fn work_order_lifecycle() {
        let asset_id = IdFactory::asset();
        let mut wo = WorkOrder::new(
            "WO-1",
            asset_id,
            MaintenanceKind::Preventive,
            "Filter change",
        );
        assert_eq!(wo.status, MaintenanceStatus::Requested);
        wo.transition(MaintenanceStatus::InProgress);
        wo.add_entry(ServiceEntry::new("2026-03-01", "alice").with_notes("Replaced filter"));
        assert_eq!(wo.history.len(), 1);
        wo.transition(MaintenanceStatus::Completed);
        assert_eq!(wo.status, MaintenanceStatus::Completed);
    }

    #[test]
    fn new_work_order_is_requested_with_empty_history() {
        let asset_id = IdFactory::asset();
        let wo = WorkOrder::new("WO-2", asset_id, MaintenanceKind::Corrective, "Leak repair");
        assert_eq!(wo.id, "WO-2");
        assert_eq!(wo.asset_id, asset_id);
        assert_eq!(wo.kind, MaintenanceKind::Corrective);
        assert_eq!(wo.description, "Leak repair");
        assert_eq!(wo.status, MaintenanceStatus::Requested);
        assert!(wo.history.is_empty());
    }

    #[test]
    fn transition_changes_status_without_touching_history() {
        let mut wo = WorkOrder::new(
            "WO-3",
            IdFactory::asset(),
            MaintenanceKind::Inspection,
            "Annual check",
        );
        wo.add_entry(ServiceEntry::new("2026-02-01", "bob"));
        wo.transition(MaintenanceStatus::Scheduled);
        wo.transition(MaintenanceStatus::InProgress);
        assert_eq!(wo.status, MaintenanceStatus::InProgress);
        assert_eq!(wo.history.len(), 1);
        wo.transition(MaintenanceStatus::Cancelled);
        assert_eq!(wo.status, MaintenanceStatus::Cancelled);
        assert_eq!(wo.history.len(), 1);
    }

    #[test]
    fn service_entries_are_kept_in_insertion_order() {
        let mut wo = WorkOrder::new(
            "WO-4",
            IdFactory::asset(),
            MaintenanceKind::Preventive,
            "Quarterly service",
        );
        wo.add_entry(ServiceEntry::new("2026-01-10", "alice").with_notes("Oil changed"));
        wo.add_entry(ServiceEntry::new("2026-01-11", "bob"));
        wo.add_entry(ServiceEntry::new("2026-01-12", "carol").with_notes("Signed off"));
        let who: Vec<&str> = wo.history.iter().map(|e| e.performed_by.as_str()).collect();
        assert_eq!(who, ["alice", "bob", "carol"]);
        assert_eq!(wo.history[0].notes.as_deref(), Some("Oil changed"));
        assert!(wo.history[1].notes.is_none());
    }

    #[test]
    fn service_entry_notes_are_optional() {
        let plain = ServiceEntry::new("2026-04-01", "dave");
        assert_eq!(plain.date, "2026-04-01");
        assert_eq!(plain.performed_by, "dave");
        assert!(plain.notes.is_none());
        let noted = plain.with_notes("Belt tensioned");
        assert_eq!(noted.notes.as_deref(), Some("Belt tensioned"));
    }

    #[test]
    fn kind_and_status_serialize_as_snake_case() {
        let kinds = [
            (MaintenanceKind::Preventive, "preventive"),
            (MaintenanceKind::Corrective, "corrective"),
            (MaintenanceKind::Inspection, "inspection"),
            (MaintenanceKind::Modification, "modification"),
        ];
        for (kind, text) in kinds {
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            assert_eq!(
                serde_json::from_str::<MaintenanceKind>(&json).unwrap(),
                kind
            );
        }
        let statuses = [
            (MaintenanceStatus::Requested, "requested"),
            (MaintenanceStatus::Scheduled, "scheduled"),
            (MaintenanceStatus::InProgress, "in_progress"),
            (MaintenanceStatus::Completed, "completed"),
            (MaintenanceStatus::Cancelled, "cancelled"),
        ];
        for (status, text) in statuses {
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            assert_eq!(
                serde_json::from_str::<MaintenanceStatus>(&json).unwrap(),
                status
            );
        }
    }

    #[test]
    fn empty_history_and_absent_notes_are_omitted_from_json() {
        let wo = WorkOrder::new(
            "WO-5",
            IdFactory::asset(),
            MaintenanceKind::Preventive,
            "Filter",
        );
        let value = serde_json::to_value(&wo).unwrap();
        assert!(!value.as_object().unwrap().contains_key("history"));

        let entry = serde_json::to_value(ServiceEntry::new("2026-05-05", "erin")).unwrap();
        assert!(!entry.as_object().unwrap().contains_key("notes"));
    }

    #[test]
    fn work_order_with_history_round_trips_through_json() {
        let mut wo = WorkOrder::new(
            "WO-6",
            IdFactory::asset(),
            MaintenanceKind::Modification,
            "Add VFD",
        );
        wo.transition(MaintenanceStatus::Completed);
        wo.add_entry(ServiceEntry::new("2026-06-01", "frank").with_notes("Commissioned"));
        let json = serde_json::to_string(&wo).unwrap();
        let back: WorkOrder = serde_json::from_str(&json).unwrap();
        assert_eq!(back, wo);
    }

    #[test]
    fn work_order_json_without_history_defaults_to_empty() {
        let json = serde_json::json!({
            "id": "WO-7",
            "asset_id": IdFactory::asset(),
            "kind": "inspection",
            "status": "scheduled",
            "description": "Boiler inspection",
        });
        let wo: WorkOrder = serde_json::from_value(json).unwrap();
        assert_eq!(wo.kind, MaintenanceKind::Inspection);
        assert_eq!(wo.status, MaintenanceStatus::Scheduled);
        assert!(wo.history.is_empty());
    }

    #[test]
    fn unknown_kind_and_status_are_rejected() {
        let bad_kind = serde_json::json!({
            "id": "WO-8",
            "asset_id": IdFactory::asset(),
            "kind": "emergency",
            "status": "requested",
            "description": "Fire",
        });
        assert!(serde_json::from_value::<WorkOrder>(bad_kind).is_err());

        let bad_status = serde_json::json!({
            "id": "WO-8",
            "asset_id": IdFactory::asset(),
            "kind": "corrective",
            "status": "archived",
            "description": "Fire",
        });
        assert!(serde_json::from_value::<WorkOrder>(bad_status).is_err());
    }
}
