// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Scan-to-earthwork on a synthetic site: deviation against the design, then
//! cut/fill and mass haul from the same as-built surface.

#![allow(clippy::expect_used)] // example: a failing synthetic input should stop the run

use tpt_c_earthwork::{CutFillBalance, ElevationGrid, MassHaulDiagram, SwellShrink};
use tpt_c_geometry::{Mesh, Point3};
use tpt_c_pointcloud::{surface::Dem, PointCloud};
use tpt_c_scan::{analyse, DeviationConfig};

/// Design floor: a 20 m square at z = 0, split into two triangles.
fn design_floor() -> Mesh {
    Mesh::new(
        vec![
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(20.0, 0.0, 0.0),
            Point3::new(20.0, 20.0, 0.0),
            Point3::new(0.0, 20.0, 0.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .with_owner(tpt_c_ids::IdFactory::element())
}

/// The as-built surface: a gentle ripple, a 0.15 m mound and a 0.30 m pit.
fn as_built_height(x: f64, y: f64) -> f64 {
    let ripple = 0.01 * (x * 0.7).sin() * (y * 0.5).cos();
    let mound = if (x - 6.0).abs() < 2.0 && (y - 14.0).abs() < 2.0 {
        0.15
    } else {
        0.0
    };
    let pit = if (x - 14.0).abs() < 2.5 && (y - 5.0).abs() < 2.5 {
        -0.30
    } else {
        0.0
    };
    ripple + mound + pit
}

fn as_built_cloud() -> PointCloud {
    let mut pts = Vec::new();
    for i in 0..=40 {
        for j in 0..=40 {
            let (x, y) = (i as f64 * 0.5, j as f64 * 0.5);
            pts.push([x, y, as_built_height(x, y)]);
        }
    }
    PointCloud::from_xyz(pts).expect("finite synthetic points")
}

fn main() {
    let cloud = as_built_cloud();
    let floor = design_floor();

    // 1. Deviation against the design floor.
    let cfg = DeviationConfig::default();
    let report = analyse(cloud.xyz(), std::slice::from_ref(&floor), &cfg)
        .expect("analysis of a valid cloud");
    println!("== Deviation against the design floor ==");
    println!("points compared:      {}", report.overall.count);
    println!(
        "within {:.0} mm:        {:.1}%",
        cfg.tolerance * 1000.0,
        report.overall.within_fraction() * 100.0
    );
    println!(
        "largest deviation:    {:.0} mm",
        report.overall.max_abs * 1000.0
    );
    println!(
        "RMS deviation:        {:.1} mm",
        report.overall.rms * 1000.0
    );
    let above = report
        .heatmap
        .iter()
        .filter(|b| b.lower >= cfg.tolerance)
        .map(|b| b.count)
        .sum::<usize>();
    let below = report
        .heatmap
        .iter()
        .filter(|b| b.upper <= -cfg.tolerance)
        .map(|b| b.count)
        .sum::<usize>();
    println!("above design by more than tolerance: {above} points");
    println!("below design by more than tolerance: {below} points");

    // 2. Cut and fill from a 1 m DEM of the as-built cloud, against design grade.
    let dem = Dem::from_points(cloud.xyz(), 1.0).expect("DEM of a valid cloud");
    let as_built = to_grid(&dem);
    let design = ElevationGrid::new(
        as_built.origin(),
        as_built.cell(),
        as_built.cols(),
        as_built.rows(),
        vec![Some(0.0); as_built.cols() * as_built.rows()],
    )
    .expect("design grid matches the as-built grid");

    let haul_factor = 1.2;
    let balance = CutFillBalance::from_grids(&as_built, &design, haul_factor)
        .expect("grids share a geometry");
    let rate_per_m3 = 12.0;
    println!();
    println!("== Cut and fill against design grade (1 m cells) ==");
    println!("cut (bank):   {:.1} m³", balance.cut_bank);
    println!("fill (bank):  {:.1} m³", balance.fill_bank);
    println!("excess cut:   {:.1} m³", balance.excess_cut);
    println!(
        "haul cost:    {:.2} at {:.2} per m³ with haul factor {haul_factor}",
        balance.haul_cost(rate_per_m3),
        rate_per_m3
    );

    // 3. Mass haul by column (station), with the default swell and shrink.
    let diagram = MassHaulDiagram::from_grid_columns(&as_built, &design, SwellShrink::default())
        .expect("grids share a geometry");
    let mut running = 0.0;
    println!();
    println!("== Mass haul by station (cumulative cut − fill, m³) ==");
    for s in diagram.stations.iter().step_by(4) {
        running += s.net();
        println!("station {:>5.1} m  {:>8.2}", s.station, running);
    }
}

/// Convert a point-cloud DEM into the earthwork grid type.
fn to_grid(dem: &Dem) -> ElevationGrid {
    let values = (0..dem.rows())
        .flat_map(|r| (0..dem.cols()).map(move |c| (c, r)))
        .map(|(c, r)| dem.value(c, r))
        .collect();
    ElevationGrid::new(dem.origin(), dem.cell(), dem.cols(), dem.rows(), values)
        .expect("DEM values are finite and sized correctly")
}
