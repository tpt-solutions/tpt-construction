// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Starter project: a minimal, runnable base for a real integration.
//!
//! The flow is the one a production tool would follow:
//!
//! 1. **Model.** Build a neutral [`Project`], or import one from IFC.
//! 2. **Takeoff.** Derive quantities from the model.
//! 3. **Price.** Match quantities to a cost database and build an estimate.
//! 4. **Export.** Write the estimate to an `.xlsx` workbook.
//!
//! Usage:
//!
//! ```text
//! cargo run -p starter                          # built-in demo model
//! cargo run -p starter -- model.ifc             # import an IFC file
//! cargo run -p starter -- model.ifc out.xlsx    # choose the output path
//! ```
//!
//! Copy this crate, rename it, and replace the demo model and rates with your
//! own data source.

use std::process::ExitCode;

use tpt_c_classification::{Classification, ClassificationSystem};
use tpt_c_core::ProjectId;
use tpt_c_cost::{CostDatabase, Money, RateUnit, ResourceKind, ResourceRate};
use tpt_c_estimating::EstimateBuilder;
use tpt_c_ids::IdFactory;
use tpt_c_model::{Element, Project, Quantity, QuantitySet};
use tpt_c_units::{Area, Volume};

/// Default workbook path when none is given on the command line.
const DEFAULT_OUTPUT: &str = "starter-estimate.xlsx";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (model_path, output) = match args.as_slice() {
        [] => (None, DEFAULT_OUTPUT.to_string()),
        [model] => (Some(model.clone()), DEFAULT_OUTPUT.to_string()),
        [model, out, ..] => (Some(model.clone()), out.clone()),
    };

    // Step 1: model. Either import IFC or use the built-in demo.
    let project = match model_path {
        Some(path) => match import_ifc(&path) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        },
        None => demo_project(),
    };
    println!(
        "model: {} ({} elements)",
        project.name,
        project.elements.len()
    );

    // Steps 2 and 3: the estimate builder runs takeoff, then prices the result.
    let estimate = match EstimateBuilder::new(format!("Estimate — {}", project.name), "USD")
        .for_project(&project)
        .with_database(demo_rates())
        .from_project(&project)
    {
        Ok(e) => e,
        Err(e) => {
            eprintln!("estimate failed: {e}");
            return ExitCode::FAILURE;
        }
    };

    // Step 4: export.
    if let Err(e) = tpt_c_xlsx::write_estimate(&output, &estimate) {
        eprintln!("failed to write {output}: {e}");
        return ExitCode::FAILURE;
    }
    match estimate.totals() {
        Ok(t) => println!(
            "wrote {output}: {} line items, total {:.2} {}",
            estimate.line_items.len(),
            t.total.amount(),
            estimate.currency
        ),
        Err(e) => eprintln!("estimate totals unavailable: {e}"),
    }
    ExitCode::SUCCESS
}

/// Import an IFC file into the neutral model.
fn import_ifc(path: &str) -> Result<Project, String> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let doc = tpt_c_ifc::parse(&source).map_err(|e| format!("parse {path}: {e}"))?;
    tpt_c_ifc::to_model(&doc).map_err(|e| format!("convert {path}: {e}"))
}

/// A two-element demo model: a slab and a wall with pre-computed quantities.
///
/// Real models usually carry quantities from an authoring tool or a takeoff
/// step; here they are written out by hand.
fn demo_project() -> Project {
    let mut project = Project::new(ProjectId::nil(), "Starter Demo");

    let slab = Element::new(IdFactory::element(), "SLAB-1", "Slab")
        .classified(Classification::new(
            ClassificationSystem::MasterFormat,
            "03 30 00",
        ))
        .with_quantity_set(
            QuantitySet::new("BaseQuantities")
                .with(
                    "GrossVolume",
                    Quantity::Volume(Volume::from_cubic_yards(10.0)),
                )
                .with(
                    "FormworkArea",
                    Quantity::Area(Area::from_square_feet(400.0)),
                ),
        );
    project.add_element(slab);

    let wall = Element::new(IdFactory::element(), "WALL-1", "Wall")
        .classified(Classification::new(
            ClassificationSystem::MasterFormat,
            "09 30 00",
        ))
        .with_quantity_set(
            QuantitySet::new("Q").with("PaintArea", Quantity::Area(Area::from_square_feet(300.0))),
        );
    project.add_element(wall);

    project
}

/// Unit rates keyed by MasterFormat code. In a real tool, load these from a
/// CSV with `tpt_c_csv::read_cost_database` instead.
fn demo_rates() -> CostDatabase {
    let mut db = CostDatabase::new();
    db.insert(
        "03 30 00",
        ResourceRate::new(
            "concrete-cy",
            ResourceKind::Material,
            RateUnit::Volume,
            Money::new(120.0, "USD"),
        )
        .with_description("Cast-in-place concrete, per CY"),
    );
    db.insert(
        "03 20 00",
        ResourceRate::new(
            "formwork-sf",
            ResourceKind::Material,
            RateUnit::Area,
            Money::new(15.0, "USD"),
        )
        .with_description("Concrete formwork, per SF"),
    );
    db.insert(
        "09 30 00",
        ResourceRate::new(
            "paint-sf",
            ResourceKind::Material,
            RateUnit::Area,
            Money::new(3.0, "USD"),
        )
        .with_description("Painting, per SF"),
    );
    db
}
