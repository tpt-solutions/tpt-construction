// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Spaces, occupancy, leases, areas, space planning, space utilization.
//!
//! Provides the space inventory model used by FM and digital twin crates:
//! sites, floors, spaces, occupancy, and lease metadata.

use serde::{Deserialize, Serialize};
use tpt_c_core::ProjectId;

/// A space within a building or site.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Space {
    /// Stable space identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Category (office, corridor, mechanical, ...).
    pub category: String,
    /// Net area in square metres.
    pub net_area: f64,
    /// Gross area in square metres, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gross_area: Option<f64>,
    /// Floor / level name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<String>,
    /// Occupancy count, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occupancy: Option<u32>,
}

impl Space {
    /// Build a space.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        category: impl Into<String>,
        net_area: f64,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            category: category.into(),
            net_area,
            gross_area: None,
            floor: None,
            occupancy: None,
        }
    }

    /// Set gross area.
    pub fn with_gross_area(mut self, gross_area: f64) -> Self {
        self.gross_area = Some(gross_area);
        self
    }

    /// Set the floor / level.
    pub fn with_floor(mut self, floor: impl Into<String>) -> Self {
        self.floor = Some(floor.into());
        self
    }

    /// Set occupancy.
    pub fn with_occupancy(mut self, occupancy: u32) -> Self {
        self.occupancy = Some(occupancy);
        self
    }
}

/// A lease tied to a space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lease {
    /// Lease identifier.
    pub id: String,
    /// Tenant name.
    pub tenant: String,
    /// ISO 8601 start date.
    pub start_date: String,
    /// ISO 8601 end date.
    pub end_date: String,
    /// Net lettable area in square metres.
    pub area: f64,
}

impl Lease {
    /// Build a lease.
    pub fn new(
        id: impl Into<String>,
        tenant: impl Into<String>,
        start_date: impl Into<String>,
        end_date: impl Into<String>,
        area: f64,
    ) -> Self {
        Self {
            id: id.into(),
            tenant: tenant.into(),
            start_date: start_date.into(),
            end_date: end_date.into(),
            area,
        }
    }
}

/// A space inventory for a project.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpaceInventory {
    /// Project this inventory belongs to.
    pub project_id: ProjectId,
    /// Spaces, in insertion order. Ids are not checked for uniqueness.
    pub spaces: Vec<Space>,
    /// Leases, in insertion order. Ids are not checked for uniqueness.
    pub leases: Vec<Lease>,
}

impl Default for SpaceInventory {
    fn default() -> Self {
        Self {
            project_id: ProjectId::nil(),
            spaces: Vec::new(),
            leases: Vec::new(),
        }
    }
}

impl SpaceInventory {
    /// Build an empty inventory for a project.
    pub fn new(project_id: ProjectId) -> Self {
        Self {
            project_id,
            spaces: Vec::new(),
            leases: Vec::new(),
        }
    }

    /// Add a space.
    pub fn add_space(&mut self, space: Space) {
        self.spaces.push(space);
    }

    /// Add a lease.
    pub fn add_lease(&mut self, lease: Lease) {
        self.leases.push(lease);
    }

    /// Total net area across all spaces.
    pub fn total_net_area(&self) -> f64 {
        self.spaces.iter().map(|s| s.net_area).sum()
    }

    /// Total leased area.
    pub fn total_leased_area(&self) -> f64 {
        self.leases.iter().map(|l| l.area).sum()
    }
}

/// Errors from validated space and lease operations.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum SpaceError {
    /// An area is NaN, infinite or negative.
    #[error("{what} must be finite and non-negative, found {value}")]
    InvalidArea {
        /// Which field held the value.
        what: &'static str,
        /// The rejected value.
        value: f64,
    },
    /// A space id is already in the inventory.
    #[error("space id `{0}` is already in the inventory")]
    DuplicateSpace(String),
    /// A lease id is already in the inventory.
    #[error("lease id `{0}` is already in the inventory")]
    DuplicateLease(String),
}

fn check_area(what: &'static str, value: f64) -> Result<(), SpaceError> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(SpaceError::InvalidArea { what, value })
    }
}

impl Space {
    /// Check that the areas are finite and non-negative. `Space::new` does not check,
    /// because it cannot fail; `SpaceInventory::try_add_space` does.
    ///
    /// # Errors
    ///
    /// Returns [`SpaceError::InvalidArea`] for a NaN, infinite or negative area.
    pub fn validate(&self) -> Result<(), SpaceError> {
        check_area("net_area", self.net_area)?;
        if let Some(gross) = self.gross_area {
            check_area("gross_area", gross)?;
        }
        Ok(())
    }
}

impl Lease {
    /// Check that the leased area is finite and non-negative.
    ///
    /// # Errors
    ///
    /// Returns [`SpaceError::InvalidArea`] for a NaN, infinite or negative area.
    pub fn validate(&self) -> Result<(), SpaceError> {
        check_area("area", self.area)
    }
}

impl SpaceInventory {
    /// Add a space after validating its areas and checking its id is new.
    ///
    /// # Errors
    ///
    /// Returns [`SpaceError::InvalidArea`] or [`SpaceError::DuplicateSpace`]. The
    /// inventory is unchanged on error.
    pub fn try_add_space(&mut self, space: Space) -> Result<(), SpaceError> {
        space.validate()?;
        if self.spaces.iter().any(|s| s.id == space.id) {
            return Err(SpaceError::DuplicateSpace(space.id));
        }
        self.spaces.push(space);
        Ok(())
    }

    /// Add a lease after validating its area and checking its id is new.
    ///
    /// # Errors
    ///
    /// Returns [`SpaceError::InvalidArea`] or [`SpaceError::DuplicateLease`]. The
    /// inventory is unchanged on error.
    pub fn try_add_lease(&mut self, lease: Lease) -> Result<(), SpaceError> {
        lease.validate()?;
        if self.leases.iter().any(|l| l.id == lease.id) {
            return Err(SpaceError::DuplicateLease(lease.id));
        }
        self.leases.push(lease);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_inventory_totals() {
        let project_id = ProjectId::nil();
        let mut inv = SpaceInventory::new(project_id);
        inv.add_space(Space::new("S1", "Office A", "office", 25.0).with_gross_area(30.0));
        inv.add_space(Space::new("S2", "Office B", "office", 35.0));
        inv.add_lease(Lease::new(
            "L1",
            "Acme Corp",
            "2026-01-01",
            "2027-01-01",
            25.0,
        ));
        assert_eq!(inv.total_net_area(), 60.0);
        assert_eq!(inv.total_leased_area(), 25.0);
    }

    #[test]
    fn new_space_has_no_optional_metadata() {
        let s = Space::new("S9", "Plant room", "mechanical", 18.5);
        assert_eq!(s.id, "S9");
        assert_eq!(s.name, "Plant room");
        assert_eq!(s.category, "mechanical");
        assert_eq!(s.net_area, 18.5);
        assert!(s.gross_area.is_none());
        assert!(s.floor.is_none());
        assert!(s.occupancy.is_none());
    }

    #[test]
    fn space_builders_set_each_optional_field() {
        let s = Space::new("S10", "Open plan", "office", 120.0)
            .with_gross_area(140.0)
            .with_floor("Level 3")
            .with_occupancy(48);
        assert_eq!(s.gross_area, Some(140.0));
        assert_eq!(s.floor.as_deref(), Some("Level 3"));
        assert_eq!(s.occupancy, Some(48));
    }

    #[test]
    fn default_inventory_is_empty_under_nil_project() {
        let inv = SpaceInventory::default();
        assert_eq!(inv.project_id, ProjectId::nil());
        assert!(inv.spaces.is_empty());
        assert!(inv.leases.is_empty());
        assert_eq!(inv.total_net_area(), 0.0);
        assert_eq!(inv.total_leased_area(), 0.0);
    }

    #[test]
    fn new_inventory_keeps_its_project_id() {
        let project_id: ProjectId = "01234567-89ab-cdef-0123-456789abcdef".parse().unwrap();
        let inv = SpaceInventory::new(project_id);
        assert_eq!(inv.project_id, project_id);
        assert_ne!(inv.project_id, ProjectId::nil());
        assert_eq!(SpaceInventory::new(ProjectId::nil()).total_net_area(), 0.0);
    }

    #[test]
    fn net_area_total_ignores_gross_area_and_leases() {
        let mut inv = SpaceInventory::new(ProjectId::nil());
        inv.add_space(Space::new("A", "Hall", "corridor", 10.0).with_gross_area(100.0));
        inv.add_lease(Lease::new("L", "Tenant", "2026-01-01", "2026-12-31", 500.0));
        assert_eq!(inv.total_net_area(), 10.0);
        assert_eq!(inv.total_leased_area(), 500.0);
    }

    #[test]
    fn totals_sum_fractional_areas_exactly() {
        let mut inv = SpaceInventory::new(ProjectId::nil());
        inv.add_space(Space::new("A", "Store", "storage", 12.25));
        inv.add_space(Space::new("B", "Kitchen", "service", 0.5));
        inv.add_lease(Lease::new("L1", "X", "2026-01-01", "2027-01-01", 6.75));
        inv.add_lease(Lease::new("L2", "Y", "2026-01-01", "2027-01-01", 0.25));
        assert_eq!(inv.total_net_area(), 12.75);
        assert_eq!(inv.total_leased_area(), 7.0);
    }

    #[test]
    fn spaces_and_leases_are_kept_in_insertion_order() {
        let mut inv = SpaceInventory::new(ProjectId::nil());
        inv.add_space(Space::new("S-b", "B", "office", 1.0));
        inv.add_space(Space::new("S-a", "A", "office", 2.0));
        inv.add_lease(Lease::new("L-2", "Second", "2026-01-01", "2026-06-01", 1.0));
        inv.add_lease(Lease::new("L-1", "First", "2025-01-01", "2025-06-01", 1.0));
        let ids: Vec<&str> = inv.spaces.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["S-b", "S-a"]);
        assert_eq!(inv.leases[0].tenant, "Second");
    }

    #[test]
    fn space_json_omits_absent_optionals_and_round_trips() {
        let bare = Space::new("S11", "Corridor", "corridor", 30.0);
        let value = serde_json::to_value(&bare).unwrap();
        let object = value.as_object().unwrap();
        assert!(!object.contains_key("gross_area"));
        assert!(!object.contains_key("floor"));
        assert!(!object.contains_key("occupancy"));
        let back: Space = serde_json::from_value(value).unwrap();
        assert_eq!(back, bare);

        let full = Space::new("S12", "Ward", "clinical", 64.0)
            .with_gross_area(80.0)
            .with_floor("Ground")
            .with_occupancy(6);
        let json = serde_json::to_string(&full).unwrap();
        let back: Space = serde_json::from_str(&json).unwrap();
        assert_eq!(back, full);
    }

    #[test]
    fn space_deserializes_without_optional_fields() {
        let json = serde_json::json!({
            "id": "S13",
            "name": "Store",
            "category": "storage",
            "net_area": 9.0,
        });
        let s: Space = serde_json::from_value(json).unwrap();
        assert_eq!(s.net_area, 9.0);
        assert!(s.gross_area.is_none());
        assert!(s.occupancy.is_none());
    }

    #[test]
    fn negative_occupancy_and_missing_area_are_rejected() {
        let negative = serde_json::json!({
            "id": "S14",
            "name": "Hall",
            "category": "office",
            "net_area": 5.0,
            "occupancy": -1,
        });
        assert!(serde_json::from_value::<Space>(negative).is_err());

        let missing_area = serde_json::json!({
            "id": "S15",
            "name": "Hall",
            "category": "office",
        });
        assert!(serde_json::from_value::<Space>(missing_area).is_err());
    }

    #[test]
    fn lease_round_trips_and_requires_all_fields() {
        let lease = Lease::new("L9", "Globex", "2026-03-01", "2029-02-28", 310.5);
        let json = serde_json::to_string(&lease).unwrap();
        let back: Lease = serde_json::from_str(&json).unwrap();
        assert_eq!(back, lease);

        let missing_tenant = serde_json::json!({
            "id": "L10",
            "start_date": "2026-01-01",
            "end_date": "2027-01-01",
            "area": 10.0,
        });
        assert!(serde_json::from_value::<Lease>(missing_tenant).is_err());
    }

    #[test]
    fn inventory_json_round_trips() {
        let mut inv = SpaceInventory::new("01234567-89ab-cdef-0123-456789abcdef".parse().unwrap());
        inv.add_space(Space::new("S1", "Office", "office", 25.0).with_floor("L1"));
        inv.add_lease(Lease::new("L1", "Acme", "2026-01-01", "2027-01-01", 25.0));
        let json = serde_json::to_string(&inv).unwrap();
        let back: SpaceInventory = serde_json::from_str(&json).unwrap();
        assert_eq!(back.project_id, inv.project_id);
        assert_eq!(back.spaces, inv.spaces);
        assert_eq!(back.leases, inv.leases);
        assert_eq!(back.total_net_area(), inv.total_net_area());
    }

    #[test]
    fn validated_inserts_refuse_nan_negative_and_duplicate_records() {
        let mut inv = SpaceInventory::new(tpt_c_core::ProjectId::nil());
        assert!(matches!(
            inv.try_add_space(Space::new("S1", "Hall", "office", f64::NAN)),
            Err(SpaceError::InvalidArea {
                what: "net_area",
                ..
            })
        ));
        assert!(matches!(
            inv.try_add_space(Space::new("S1", "Hall", "office", -3.0)),
            Err(SpaceError::InvalidArea { .. })
        ));
        assert!(matches!(
            inv.try_add_space(
                Space::new("S1", "Hall", "office", 10.0).with_gross_area(f64::INFINITY)
            ),
            Err(SpaceError::InvalidArea {
                what: "gross_area",
                ..
            })
        ));
        assert!(inv.spaces.is_empty(), "a rejected space must not be stored");

        inv.try_add_space(Space::new("S1", "Hall", "office", 10.0))
            .unwrap();
        assert_eq!(
            inv.try_add_space(Space::new("S1", "Other", "office", 5.0)),
            Err(SpaceError::DuplicateSpace("S1".into()))
        );
        assert_eq!(inv.spaces.len(), 1);

        assert!(matches!(
            inv.try_add_lease(Lease::new(
                "L1",
                "Tenant",
                "2026-01-01",
                "2027-01-01",
                f64::NAN
            )),
            Err(SpaceError::InvalidArea { what: "area", .. })
        ));
        inv.try_add_lease(Lease::new("L1", "Tenant", "2026-01-01", "2027-01-01", 40.0))
            .unwrap();
        assert!(inv
            .try_add_lease(Lease::new("L1", "Other", "2026-01-01", "2027-01-01", 5.0))
            .is_err());
    }
}
