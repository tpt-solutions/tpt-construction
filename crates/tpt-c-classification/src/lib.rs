// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Construction classification systems and project-level mapping.
//!
//! Provides first-class support for the major classification taxonomies used
//! in construction (MasterFormat, UniFormat, OmniClass, Uniclass) and lets a
//! project define its own custom classification codes that still map back to a
//! recognized system.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// A supported classification taxonomy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ClassificationSystem {
    /// CSI MasterFormat (specifications / cost codes).
    MasterFormat,
    /// ASTM UniFormat (functional/elemental breakdown).
    UniFormat,
    /// OmniClass (integrated classification).
    OmniClass,
    /// Uniclass (UK taxonomy).
    Uniclass,
    /// A project-specific scheme.
    Custom,
}

/// A single classification code within a system.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Classification {
    /// The taxonomy this code belongs to.
    pub system: ClassificationSystem,
    /// The code itself, e.g. `03 30 00`.
    pub code: String,
    /// Human-readable title when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl Classification {
    /// Build a classification from parts.
    pub fn new(system: ClassificationSystem, code: impl Into<String>) -> Self {
        Self {
            system,
            code: code.into(),
            title: None,
        }
    }
    /// Attach a title.
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// Canonical MasterFormat divisions (00–49) with titles.
pub mod masterformat {
    /// (code, title) pairs for the standard MasterFormat divisions.
    pub const DIVISIONS: &[(&str, &str)] = &[
        ("00", "Procurement and Contracting Requirements"),
        ("01", "General Requirements"),
        ("02", "Existing Conditions"),
        ("03", "Concrete"),
        ("04", "Masonry"),
        ("05", "Metals"),
        ("06", "Wood, Plastics, and Composites"),
        ("07", "Thermal and Moisture Protection"),
        ("08", "Openings"),
        ("09", "Finishes"),
        ("10", "Specialties"),
        ("11", "Equipment"),
        ("12", "Furnishings"),
        ("13", "Special Construction"),
        ("14", "Conveying Equipment"),
        ("21", "Fire Suppression"),
        ("22", "Plumbing"),
        ("23", "Heating, Ventilating, and Air Conditioning"),
        ("25", "Integrated Automation"),
        ("26", "Electrical"),
        ("27", "Communications"),
        ("28", "Electronic Safety and Security"),
        ("31", "Earthwork"),
        ("32", "Exterior Improvements"),
        ("33", "Utilities"),
        ("34", "Transportation"),
        ("35", "Waterway and Marine Construction"),
        ("40", "Process Integration"),
        ("41", "Material Processing and Handling Equipment"),
        (
            "42",
            "Material, Component, and Equipment Storage and Support",
        ),
        ("43", "Process Equipment"),
        ("44", "Pollution Control Equipment"),
        ("45", "Industry-Specific Manufacturing Equipment"),
        ("46", "Water and Wastewater Equipment"),
        ("48", "Electrical Power Generation"),
        ("49", "Electrical Transmission and Distribution"),
    ];

    /// Look up a division title by its two-digit code.
    pub fn title_for(code: &str) -> Option<&'static str> {
        DIVISIONS.iter().find(|(c, _)| *c == code).map(|(_, t)| *t)
    }
}

/// Canonical UniFormat major groups (A–H).
pub mod uniformat {
    /// (code, title) pairs for UniFormat major groups.
    pub const GROUPS: &[(&str, &str)] = &[
        ("A", "Substructure"),
        ("B", "Shell"),
        ("C", "Interiors"),
        ("D", "Services"),
        ("E", "Equipment and Furnishings"),
        ("F", "Special Construction and Demolition"),
        ("G", "Building Sitework"),
        ("H", "Infrastructure"),
    ];

    /// Look up a group title by its letter.
    pub fn title_for(code: &str) -> Option<&'static str> {
        GROUPS.iter().find(|(c, _)| *c == code).map(|(_, t)| *t)
    }
}

/// NRM2 work sections (RICS New Rules of Measurement 2, detailed measurement for
/// building works).
///
/// Provenance: the titles and numbers come from the Designing Buildings wiki page
/// "NRM2: Detailed measurement for building works", which lists 41 numbered work
/// sections with no sub-section numbering. The RICS print
/// (`october_2021_nrm_2.pdf`) could not be read, so the numbering and titles are not
/// checked against it. Confirm them against the RICS document before relying on them
/// for a client deliverable. The wiki also states that NRM2 is strictly a set of
/// measurement rules rather than a classification, so these codes index the rules,
/// and they are not an element classification.
pub mod nrm2 {
    /// (work section number, title) pairs, in section order.
    pub const WORK_SECTIONS: &[(u8, &str)] = &[
        (1, "Preliminaries"),
        (2, "Off-site manufactured materials, components and buildings"),
        (3, "Demolitions"),
        (4, "Alterations, repairs and conservation"),
        (5, "Excavating and filling"),
        (6, "Ground remediation and soil stabilisation"),
        (7, "Piling"),
        (8, "Underpinning"),
        (9, "Diaphragm walls and embedded retaining walls"),
        (10, "Crib walls, gabions and reinforced earth"),
        (11, "In-situ concrete works"),
        (12, "Precast/composite concrete"),
        (13, "Precast concrete"),
        (14, "Masonry"),
        (15, "Structural metalwork"),
        (16, "Carpentry"),
        (17, "Sheet roof coverings"),
        (18, "Tile and slate roof and wall coverings"),
        (19, "Waterproofing"),
        (20, "Proprietary linings and partitions"),
        (21, "Cladding and covering"),
        (22, "General joinery"),
        (23, "Windows, screens and lights"),
        (24, "Doors, shutters and hatches"),
        (25, "Stairs, walkways and balustrades"),
        (26, "Metalwork"),
        (27, "Glazing"),
        (28, "Floor, wall, ceiling and roof finishings"),
        (29, "Decoration"),
        (30, "Suspended ceilings"),
        (31, "Insulation, fire stopping and fire protection"),
        (32, "Furniture, fittings and equipment"),
        (33, "Drainage above ground"),
        (34, "Drainage below ground"),
        (35, "Site works"),
        (36, "Fencing"),
        (37, "Soft landscaping"),
        (38, "Mechanical services"),
        (39, "Electrical services"),
        (40, "Transportation"),
        (41, "Builder's work in connection with mechanical, electrical and transportation installations"),
    ];

    /// Look up a work section's title by its number.
    pub fn title_for(number: u8) -> Option<&'static str> {
        WORK_SECTIONS
            .iter()
            .find(|(n, _)| *n == number)
            .map(|(_, t)| *t)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn forty_one_sections_numbered_one_to_forty_one_in_order() {
            assert_eq!(WORK_SECTIONS.len(), 41);
            for (i, (n, _)) in WORK_SECTIONS.iter().enumerate() {
                assert_eq!(usize::from(*n), i + 1);
            }
        }

        #[test]
        fn titles_are_looked_up_by_number() {
            assert_eq!(title_for(14), Some("Masonry"));
            assert_eq!(title_for(0), None);
            assert_eq!(title_for(42), None);
        }
    }
}

/// Maps a project's own category labels to an external classification.
///
/// Example: a project may call a category `foundation-slab` and map it to
/// MasterFormat `03 30 00` (Cast-in-Place Concrete).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ProjectClassificationMap {
    forward: HashMap<String, Classification>,
    reverse: HashMap<(ClassificationSystem, String), String>,
}

impl ProjectClassificationMap {
    /// Create an empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a mapping from a project category to a classification.
    pub fn insert(&mut self, category: impl Into<String>, classification: Classification) {
        let category = category.into();
        // Re-mapping a category must drop its old reverse entry, or the old
        // code would still resolve back to this category.
        if let Some(previous) = self.forward.get(&category) {
            let old_key = (previous.system, previous.code.clone());
            if self.reverse.get(&old_key) == Some(&category) {
                self.reverse.remove(&old_key);
            }
        }
        self.reverse.insert(
            (classification.system, classification.code.clone()),
            category.clone(),
        );
        self.forward.insert(category, classification);
    }

    /// Resolve a project category to its classification.
    pub fn classify(&self, category: &str) -> Option<&Classification> {
        self.forward.get(category)
    }

    /// Resolve a classification back to the originating project category.
    pub fn category_for(&self, system: ClassificationSystem, code: &str) -> Option<&String> {
        self.reverse.get(&(system, code.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masterformat_lookup() {
        assert_eq!(masterformat::title_for("03"), Some("Concrete"));
        assert_eq!(masterformat::title_for("99"), None);
    }

    #[test]
    fn uniformat_lookup() {
        assert_eq!(uniformat::title_for("A"), Some("Substructure"));
    }

    #[test]
    fn project_map_bidirectional() {
        let mut m = ProjectClassificationMap::new();
        m.insert(
            "foundation-slab",
            Classification::new(ClassificationSystem::MasterFormat, "03 30 00")
                .with_title("Cast-in-Place Concrete"),
        );
        let c = m.classify("foundation-slab").unwrap();
        assert_eq!(c.code, "03 30 00");
        assert_eq!(
            m.category_for(ClassificationSystem::MasterFormat, "03 30 00"),
            Some(&"foundation-slab".to_string())
        );
    }

    #[test]
    fn remapping_a_category_drops_its_old_reverse_entry() {
        let mut map = ProjectClassificationMap::new();
        map.insert(
            "Slab",
            Classification::new(ClassificationSystem::MasterFormat, "03 30 00"),
        );
        map.insert(
            "Slab",
            Classification::new(ClassificationSystem::MasterFormat, "03 31 00"),
        );
        assert_eq!(map.classify("Slab").unwrap().code, "03 31 00");
        assert_eq!(
            map.reverse
                .get(&(ClassificationSystem::MasterFormat, "03 30 00".to_string())),
            None
        );
    }
}
