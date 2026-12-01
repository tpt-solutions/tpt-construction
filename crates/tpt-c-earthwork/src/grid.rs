// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cut and fill from two elevation grids (DEMs or surfaces on the same grid).
//!
//! [`ElevationGrid`] is a neutral input type: an origin, a square cell size, and
//! one optional elevation per cell. This crate does not depend on the point-cloud
//! crate, so a caller converts its own DEM into an `ElevationGrid`. Cells with no
//! elevation on either surface are skipped, and their area is excluded.
//!
//! Volumes are bank cubic metres. Above the reference is cut, below is fill.

use thiserror::Error;

use crate::{CutFillBalance, MassHaulDiagram, SwellShrink};

/// Largest number of cells an [`ElevationGrid`] may hold.
pub const MAX_GRID_CELLS: usize = 10_000_000;

/// Errors from building or comparing elevation grids.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum GridError {
    /// The grid dimensions, cell size or values are invalid.
    #[error("invalid elevation grid: {0}")]
    Invalid(&'static str),
    /// Two grids do not share origin, cell size and dimensions.
    #[error("the two grids do not share origin, cell size and dimensions")]
    Mismatch,
}

/// A square-cell elevation grid with optional values.
#[derive(Clone, Debug, PartialEq)]
pub struct ElevationGrid {
    origin: [f64; 2],
    cell: f64,
    cols: usize,
    rows: usize,
    values: Vec<Option<f64>>,
}

impl ElevationGrid {
    /// Build a grid. `values` is row-major with `cols × rows` entries.
    ///
    /// # Errors
    ///
    /// Returns [`GridError::Invalid`] for a non-positive cell, a zero dimension, a
    /// grid above [`MAX_GRID_CELLS`], a wrong value count, or a non-finite elevation.
    pub fn new(
        origin: [f64; 2],
        cell: f64,
        cols: usize,
        rows: usize,
        values: Vec<Option<f64>>,
    ) -> Result<Self, GridError> {
        if !(cell.is_finite() && cell > 0.0) {
            return Err(GridError::Invalid("cell size must be finite and positive"));
        }
        if !origin.iter().all(|v| v.is_finite()) {
            return Err(GridError::Invalid("origin must be finite"));
        }
        if cols == 0 || rows == 0 {
            return Err(GridError::Invalid("grid needs at least one column and row"));
        }
        let total = cols
            .checked_mul(rows)
            .filter(|&t| t <= MAX_GRID_CELLS)
            .ok_or(GridError::Invalid("grid exceeds the cell limit"))?;
        if values.len() != total {
            return Err(GridError::Invalid("value count does not match cols × rows"));
        }
        if values.iter().flatten().any(|z| !z.is_finite()) {
            return Err(GridError::Invalid("elevations must be finite"));
        }
        Ok(ElevationGrid {
            origin,
            cell,
            cols,
            rows,
            values,
        })
    }

    /// Elevation of a cell, or `None` if it has none (or is out of range).
    pub fn value(&self, col: usize, row: usize) -> Option<f64> {
        if col >= self.cols || row >= self.rows {
            return None;
        }
        self.values[row * self.cols + col]
    }

    /// Cell edge length.
    pub fn cell(&self) -> f64 {
        self.cell
    }

    /// Number of columns.
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// Number of rows.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Lower-left corner of cell `(0, 0)`.
    pub fn origin(&self) -> [f64; 2] {
        self.origin
    }

    fn same_grid(&self, other: &ElevationGrid) -> bool {
        self.origin == other.origin
            && self.cell == other.cell
            && self.cols == other.cols
            && self.rows == other.rows
    }
}

/// Bank volumes of cut and fill between two surfaces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceVolumes {
    /// Cut volume (surface above reference), in cubic metres.
    pub cut_m3: f64,
    /// Fill volume (surface below reference), in cubic metres.
    pub fill_m3: f64,
    /// Number of cells where both surfaces had an elevation.
    pub cells_compared: usize,
}

/// Bank cut and fill of `surface` against `reference`.
///
/// # Errors
///
/// Returns [`GridError::Mismatch`] when the grids do not share origin, cell size
/// and dimensions.
pub fn surface_volumes(
    surface: &ElevationGrid,
    reference: &ElevationGrid,
) -> Result<SurfaceVolumes, GridError> {
    if !surface.same_grid(reference) {
        return Err(GridError::Mismatch);
    }
    let area = surface.cell * surface.cell;
    let mut out = SurfaceVolumes {
        cut_m3: 0.0,
        fill_m3: 0.0,
        cells_compared: 0,
    };
    for row in 0..surface.rows {
        for col in 0..surface.cols {
            if let (Some(a), Some(b)) = (surface.value(col, row), reference.value(col, row)) {
                out.cells_compared += 1;
                let d = a - b;
                if d > 0.0 {
                    out.cut_m3 += d * area;
                } else {
                    out.fill_m3 += -d * area;
                }
            }
        }
    }
    Ok(out)
}

impl CutFillBalance {
    /// Balance a surface against a reference grid, using their bank volumes.
    ///
    /// # Errors
    ///
    /// Returns [`GridError::Mismatch`] when the grids differ.
    pub fn from_grids(
        surface: &ElevationGrid,
        reference: &ElevationGrid,
        haul_factor: f64,
    ) -> Result<Self, GridError> {
        let v = surface_volumes(surface, reference)?;
        Ok(CutFillBalance::compute(v.cut_m3, v.fill_m3, haul_factor))
    }

    /// Cost of hauling the excess cut at `rate_per_m3`, weighted by the haul factor.
    ///
    /// The haul factor scales cost only. The volumes are never scaled by it. A
    /// balance with no excess cut has no haul cost.
    pub fn haul_cost(&self, rate_per_m3: f64) -> f64 {
        self.excess_cut.max(0.0) * rate_per_m3 * self.haul_factor
    }
}

impl MassHaulDiagram {
    /// Build a mass-haul diagram from two grids, one station per grid column.
    ///
    /// Station `i` is placed at the centre of column `i`, measured from the grid
    /// origin along x. Each station's cut and fill are the sums over that column.
    /// The diagram is then cumulative through [`MassHaulDiagram::net_cut`] and the
    /// station records.
    ///
    /// # Errors
    ///
    /// Returns [`GridError::Mismatch`] when the grids differ.
    pub fn from_grid_columns(
        surface: &ElevationGrid,
        reference: &ElevationGrid,
        swell_shrink: SwellShrink,
    ) -> Result<Self, GridError> {
        if !surface.same_grid(reference) {
            return Err(GridError::Mismatch);
        }
        let area = surface.cell * surface.cell;
        let mut diagram = MassHaulDiagram::new(swell_shrink);
        for col in 0..surface.cols {
            let (mut cut, mut fill) = (0.0, 0.0);
            for row in 0..surface.rows {
                if let (Some(a), Some(b)) = (surface.value(col, row), reference.value(col, row)) {
                    let d = a - b;
                    if d > 0.0 {
                        cut += d * area;
                    } else {
                        fill += -d * area;
                    }
                }
            }
            let station = surface.origin[0] + (col as f64 + 0.5) * surface.cell;
            diagram.add_station(station, cut, fill);
        }
        Ok(diagram)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 × 2 grid of 1 m cells with the given values.
    fn grid(values: [Option<f64>; 4]) -> ElevationGrid {
        ElevationGrid::new([0.0, 0.0], 1.0, 2, 2, values.to_vec()).unwrap()
    }

    #[test]
    fn cut_and_fill_are_summed_over_cells() {
        // Surface minus reference per cell: +2, -1, +0.5, skipped.
        let surface = grid([Some(3.0), Some(1.0), Some(2.5), None]);
        let reference = grid([Some(1.0), Some(2.0), Some(2.0), Some(9.0)]);
        let v = surface_volumes(&surface, &reference).unwrap();
        assert!((v.cut_m3 - 2.5).abs() < 1e-12);
        assert!((v.fill_m3 - 1.0).abs() < 1e-12);
        assert_eq!(v.cells_compared, 3);
    }

    #[test]
    fn cell_area_scales_the_volumes() {
        let s = ElevationGrid::new([0.0, 0.0], 2.0, 1, 1, vec![Some(3.0)]).unwrap();
        let r = ElevationGrid::new([0.0, 0.0], 2.0, 1, 1, vec![Some(1.0)]).unwrap();
        // 2 m deep over a 2 m × 2 m cell is 8 m³.
        assert!((surface_volumes(&s, &r).unwrap().cut_m3 - 8.0).abs() < 1e-12);
    }

    #[test]
    fn balance_feeds_cut_fill_and_haul_cost_is_weighted_not_volume() {
        let surface = grid([Some(3.0), Some(3.0), Some(3.0), Some(3.0)]);
        let reference = grid([Some(1.0), Some(1.0), Some(1.0), Some(2.0)]);
        let balance = CutFillBalance::from_grids(&surface, &reference, 1.5).unwrap();
        assert!((balance.cut_bank - 7.0).abs() < 1e-12);
        assert_eq!(balance.fill_bank, 0.0);
        assert!((balance.excess_cut - 7.0).abs() < 1e-12);
        assert!((balance.haul_factor - 1.5).abs() < 1e-12);
        // Cost is volume × rate × haul factor; the volume itself is unchanged.
        assert!((balance.haul_cost(10.0) - 105.0).abs() < 1e-9);
        assert!((balance.excess_cut - 7.0).abs() < 1e-12);
        let deficit = CutFillBalance::from_grids(&reference, &surface, 1.5).unwrap();
        assert_eq!(deficit.haul_cost(10.0), 0.0);
        assert!(deficit.has_deficit());
    }

    #[test]
    fn mass_haul_has_one_station_per_column() {
        let surface = grid([Some(3.0), Some(1.0), Some(3.0), Some(1.0)]);
        let reference = grid([Some(2.0), Some(2.0), Some(2.0), Some(2.0)]);
        let d = MassHaulDiagram::from_grid_columns(&surface, &reference, SwellShrink::default())
            .unwrap();
        assert_eq!(d.stations.len(), 2);
        // Column 0: cut 1 + 1; column 1: fill 1 + 1.
        assert!((d.stations[0].cut - 2.0).abs() < 1e-12);
        assert!((d.stations[1].fill - 2.0).abs() < 1e-12);
        assert!((d.stations[0].station - 0.5).abs() < 1e-12);
        assert!((d.net_cut()).abs() < 1e-12);
    }

    #[test]
    fn mismatched_grids_and_bad_inputs_are_rejected() {
        let a = grid([Some(1.0); 4]);
        let b = ElevationGrid::new([5.0, 0.0], 1.0, 2, 2, vec![Some(1.0); 4]).unwrap();
        assert_eq!(surface_volumes(&a, &b), Err(GridError::Mismatch));
        assert_eq!(
            CutFillBalance::from_grids(&a, &b, 1.0).err(),
            Some(GridError::Mismatch)
        );
        assert!(ElevationGrid::new([0.0, 0.0], 0.0, 1, 1, vec![Some(0.0)]).is_err());
        assert!(ElevationGrid::new([0.0, 0.0], 1.0, 2, 2, vec![Some(0.0); 3]).is_err());
        assert!(ElevationGrid::new([0.0, 0.0], 1.0, 1, 1, vec![Some(f64::NAN)]).is_err());
    }
}
