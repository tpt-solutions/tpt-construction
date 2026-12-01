// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Surface modelling from point clouds: PCA normals, grid-minimum ground
//! classification, a DEM raster, a regular-grid TIN, and cut/fill volumes against
//! a reference plane or another DEM.
//!
//! Everything is deterministic and uses only `f64` arithmetic. The DEM stores
//! mean elevations per cell, and volumes are sums over cells of the elevation
//! difference times the cell area.

use std::collections::HashMap;

use crate::ops::HashGrid;
use crate::{PointCloud, PointCloudError};

/// Largest number of DEM cells the constructor will allocate.
pub const MAX_DEM_CELLS: usize = 10_000_000;

/// Estimate a unit normal per point by PCA over its neighbours within `radius`.
///
/// The normal is the eigenvector of the neighbourhood covariance with the smallest
/// eigenvalue, oriented to have a non-negative z component. A point with fewer
/// than three neighbours (itself included) gets `None`.
///
/// # Errors
///
/// Returns [`PointCloudError::InvalidParameter`] unless `radius` is finite and
/// positive.
pub fn estimate_normals(
    cloud: &PointCloud,
    radius: f64,
) -> Result<Vec<Option<[f64; 3]>>, PointCloudError> {
    if !(radius.is_finite() && radius > 0.0) {
        return Err(PointCloudError::InvalidParameter(
            "normal radius must be finite and positive",
        ));
    }
    let grid = HashGrid::new(cloud, radius)?;
    let pts = cloud.xyz();
    let mut out = Vec::with_capacity(pts.len());
    for &p in pts {
        let nbrs = grid.radius_query(p, radius);
        if nbrs.len() < 3 {
            out.push(None);
            continue;
        }
        let n = nbrs.len() as f64;
        let mut mean = [0.0f64; 3];
        for &i in &nbrs {
            for (m, &c) in mean.iter_mut().zip(&pts[i]) {
                *m += c;
            }
        }
        for m in &mut mean {
            *m /= n;
        }
        let mut cov = [[0.0f64; 3]; 3];
        for &i in &nbrs {
            let d = [
                pts[i][0] - mean[0],
                pts[i][1] - mean[1],
                pts[i][2] - mean[2],
            ];
            for r in 0..3 {
                for c in 0..3 {
                    cov[r][c] += d[r] * d[c];
                }
            }
        }
        out.push(Some(smallest_eigenvector(cov)));
    }
    Ok(out)
}

/// Eigenvector of the smallest eigenvalue of a symmetric 3×3 matrix, found with
/// cyclic Jacobi rotations. The result has a non-negative z component.
fn smallest_eigenvector(mut a: [[f64; 3]; 3]) -> [f64; 3] {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let off = a[0][1] * a[0][1] + a[0][2] * a[0][2] + a[1][2] * a[1][2];
        let diag = a[0][0] * a[0][0] + a[1][1] * a[1][1] + a[2][2] * a[2][2];
        if off <= 1e-30 * diag.max(1e-300) {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            // signum(0.0) is 1.0, which gives t = 1 for a zero angle as required.
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            // A ← A·J: rotate columns p and q.
            for row in &mut a {
                let (akp, akq) = (row[p], row[q]);
                row[p] = c * akp - s * akq;
                row[q] = s * akp + c * akq;
            }
            // A ← Jᵀ·A: rotate rows p and q.
            let (rp, rq) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
            a[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
            for row in &mut v {
                let (vkp, vkq) = (row[p], row[q]);
                row[p] = c * vkp - s * vkq;
                row[q] = s * vkp + c * vkq;
            }
        }
    }
    let mut best = 0;
    for i in 1..3 {
        if a[i][i] < a[best][best] {
            best = i;
        }
    }
    let mut n = [v[0][best], v[1][best], v[2][best]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 0.0 {
        for c in &mut n {
            *c /= len;
        }
    }
    if n[2] < 0.0 {
        n = [-n[0], -n[1], -n[2]];
    }
    n
}

/// Classify ground with a grid-minimum rule.
///
/// The plane is divided into square cells of edge `cell`. In each cell, the lowest
/// point is the local ground estimate, and a point is ground when it lies no more
/// than `height_threshold` above that minimum. This works on gently varying
/// terrain. It does not handle steep slopes well, and it can keep low objects
/// inside the same cell as ground.
///
/// Returns one flag per point, in cloud order.
///
/// # Errors
///
/// Returns [`PointCloudError::InvalidParameter`] unless `cell` and
/// `height_threshold` are finite and positive (`height_threshold` may be zero).
pub fn classify_ground_grid_min(
    cloud: &PointCloud,
    cell: f64,
    height_threshold: f64,
) -> Result<Vec<bool>, PointCloudError> {
    if !(cell.is_finite() && cell > 0.0) {
        return Err(PointCloudError::InvalidParameter(
            "ground cell must be finite and positive",
        ));
    }
    if !(height_threshold.is_finite() && height_threshold >= 0.0) {
        return Err(PointCloudError::InvalidParameter(
            "height threshold must be finite and non-negative",
        ));
    }
    let pts = cloud.xyz();
    let key = |p: [f64; 3]| [(p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64];
    let mut minima: HashMap<[i64; 2], f64> = HashMap::new();
    for p in pts {
        let e = minima.entry(key(*p)).or_insert(f64::INFINITY);
        if p[2] < *e {
            *e = p[2];
        }
    }
    Ok(pts
        .iter()
        .map(|p| p[2] - minima[&key(*p)] <= height_threshold)
        .collect())
}

/// A digital elevation model: mean elevation per square cell.
///
/// Cell `(col, row)` covers `[origin.x + col·cell, origin.x + (col+1)·cell)` by
/// the same rule for `y`. Values are stored row-major. A cell with no points is
/// `None`, and no value is invented for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Dem {
    origin: [f64; 2],
    cell: f64,
    cols: usize,
    rows: usize,
    values: Vec<Option<f64>>,
}

impl Dem {
    /// Build a DEM from points over their bounding box.
    ///
    /// # Errors
    ///
    /// Returns [`PointCloudError::InvalidParameter`] when `cell` is not finite and
    /// positive, when there are no points, or when the grid would exceed
    /// [`MAX_DEM_CELLS`].
    pub fn from_points(points: &[[f64; 3]], cell: f64) -> Result<Self, PointCloudError> {
        if !(cell.is_finite() && cell > 0.0) {
            return Err(PointCloudError::InvalidParameter(
                "DEM cell must be finite and positive",
            ));
        }
        let first = points.first().ok_or(PointCloudError::InvalidParameter(
            "DEM needs at least one point",
        ))?;
        let mut min = [first[0], first[1]];
        let mut max = min;
        for p in points {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let cols = ((max[0] - min[0]) / cell).floor() as usize + 1;
        let rows = ((max[1] - min[1]) / cell).floor() as usize + 1;
        let total = cols
            .checked_mul(rows)
            .filter(|&t| t <= MAX_DEM_CELLS)
            .ok_or(PointCloudError::InvalidParameter(
                "DEM grid would exceed the cell limit; use a larger cell",
            ))?;
        let mut sums = vec![0.0f64; total];
        let mut counts = vec![0usize; total];
        for p in points {
            let c = ((p[0] - min[0]) / cell).floor() as usize;
            let r = ((p[1] - min[1]) / cell).floor() as usize;
            let idx = r * cols + c;
            sums[idx] += p[2];
            counts[idx] += 1;
        }
        let values = sums
            .iter()
            .zip(&counts)
            .map(|(&s, &n)| (n > 0).then(|| s / n as f64))
            .collect();
        Ok(Dem {
            origin: min,
            cell,
            cols,
            rows,
            values,
        })
    }

    /// Lower-left corner of cell `(0, 0)`.
    pub fn origin(&self) -> [f64; 2] {
        self.origin
    }

    /// Cell edge length.
    pub fn cell(&self) -> f64 {
        self.cell
    }

    /// Number of columns (along x).
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// Number of rows (along y).
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Elevation of a cell, or `None` if it holds no points.
    pub fn value(&self, col: usize, row: usize) -> Option<f64> {
        if col >= self.cols || row >= self.rows {
            return None;
        }
        self.values[row * self.cols + col]
    }

    /// Centre of a cell in plan.
    pub fn cell_center(&self, col: usize, row: usize) -> [f64; 2] {
        [
            self.origin[0] + (col as f64 + 0.5) * self.cell,
            self.origin[1] + (row as f64 + 0.5) * self.cell,
        ]
    }

    /// Elevation of the cell containing plan position `(x, y)`, if in the grid and
    /// populated.
    pub fn sample(&self, x: f64, y: f64) -> Option<f64> {
        let c = ((x - self.origin[0]) / self.cell).floor();
        let r = ((y - self.origin[1]) / self.cell).floor();
        if !(c >= 0.0 && r >= 0.0) {
            return None;
        }
        self.value(c as usize, r as usize)
    }
}

/// A plane `n · p + d = 0` with a unit normal whose z component is non-zero, so it
/// can be written as a surface `z = f(x, y)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    normal: [f64; 3],
    offset: f64,
}

impl Plane {
    /// Build a plane from any non-zero normal and an offset. The normal is
    /// normalised. Its z component must be non-negligible.
    ///
    /// # Errors
    ///
    /// Returns [`PointCloudError::InvalidParameter`] for a zero, non-finite or
    /// near-vertical normal, or a non-finite offset.
    pub fn new(normal: [f64; 3], offset: f64) -> Result<Self, PointCloudError> {
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        if !(len.is_finite() && len > 0.0) || !offset.is_finite() {
            return Err(PointCloudError::InvalidParameter(
                "plane needs a finite non-zero normal and a finite offset",
            ));
        }
        let n = [normal[0] / len, normal[1] / len, normal[2] / len];
        if n[2].abs() < 1e-9 {
            return Err(PointCloudError::InvalidParameter(
                "plane must not be vertical (normal z component is zero)",
            ));
        }
        Ok(Plane {
            normal: n,
            offset: offset / len,
        })
    }

    /// Elevation of the plane at `(x, y)`.
    pub fn z_at(&self, x: f64, y: f64) -> f64 {
        -(self.normal[0] * x + self.normal[1] * y + self.offset) / self.normal[2]
    }
}

/// Cut and fill volumes of a surface relative to a reference.
///
/// Where the surface is above the reference, the difference is **cut** (material
/// to remove). Where it is below, the difference is **fill** (material to add).
/// Both are non-negative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutFill {
    /// Volume to cut, in cubic units of the point coordinates.
    pub cut: f64,
    /// Volume to fill.
    pub fill: f64,
    /// Number of cells where both surfaces had an elevation.
    pub cells_compared: usize,
}

/// Cut and fill of a DEM against a plane. Cells without an elevation are skipped.
pub fn volume_against_plane(dem: &Dem, plane: &Plane) -> CutFill {
    let area = dem.cell() * dem.cell();
    let mut out = CutFill {
        cut: 0.0,
        fill: 0.0,
        cells_compared: 0,
    };
    for row in 0..dem.rows() {
        for col in 0..dem.cols() {
            let Some(z) = dem.value(col, row) else {
                continue;
            };
            let c = dem.cell_center(col, row);
            accumulate(&mut out, z - plane.z_at(c[0], c[1]), area);
        }
    }
    out
}

/// Cut and fill of one DEM against another on the same grid.
///
/// # Errors
///
/// Returns [`PointCloudError::InvalidParameter`] when the two grids differ in
/// origin, cell size or dimensions.
pub fn volume_against_dem(surface: &Dem, reference: &Dem) -> Result<CutFill, PointCloudError> {
    if surface.origin() != reference.origin()
        || surface.cell() != reference.cell()
        || surface.cols() != reference.cols()
        || surface.rows() != reference.rows()
    {
        return Err(PointCloudError::InvalidParameter(
            "DEMs must share origin, cell size and dimensions",
        ));
    }
    let area = surface.cell() * surface.cell();
    let mut out = CutFill {
        cut: 0.0,
        fill: 0.0,
        cells_compared: 0,
    };
    for row in 0..surface.rows() {
        for col in 0..surface.cols() {
            if let (Some(a), Some(b)) = (surface.value(col, row), reference.value(col, row)) {
                accumulate(&mut out, a - b, area);
            }
        }
    }
    Ok(out)
}

fn accumulate(out: &mut CutFill, diff: f64, area: f64) {
    out.cells_compared += 1;
    if diff > 0.0 {
        out.cut += diff * area;
    } else {
        out.fill += -diff * area;
    }
}

/// A triangulated surface with vertices at DEM cell centres.
///
/// This is a regular-grid triangulation (two triangles per square of four
/// populated cells), not a Delaunay triangulation of irregular points. Squares
/// with a missing corner produce no triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct Tin {
    vertices: Vec<[f64; 3]>,
    triangles: Vec<[usize; 3]>,
}

impl Tin {
    /// Triangulate a DEM.
    pub fn from_dem(dem: &Dem) -> Self {
        let mut index = vec![None; dem.cols() * dem.rows()];
        let mut vertices = Vec::new();
        for row in 0..dem.rows() {
            for col in 0..dem.cols() {
                if let Some(z) = dem.value(col, row) {
                    let c = dem.cell_center(col, row);
                    index[row * dem.cols() + col] = Some(vertices.len());
                    vertices.push([c[0], c[1], z]);
                }
            }
        }
        let id = |c: usize, r: usize| index[r * dem.cols() + c];
        let mut triangles = Vec::new();
        for row in 0..dem.rows().saturating_sub(1) {
            for col in 0..dem.cols().saturating_sub(1) {
                if let (Some(a), Some(b), Some(c), Some(d)) = (
                    id(col, row),
                    id(col + 1, row),
                    id(col, row + 1),
                    id(col + 1, row + 1),
                ) {
                    triangles.push([a, b, d]);
                    triangles.push([a, d, c]);
                }
            }
        }
        Tin {
            vertices,
            triangles,
        }
    }

    /// Vertices as `[x, y, z]`.
    pub fn vertices(&self) -> &[[f64; 3]] {
        &self.vertices
    }

    /// Triangles as indices into [`Tin::vertices`].
    pub fn triangles(&self) -> &[[usize; 3]] {
        &self.triangles
    }

    /// Plan-view area of the triangulated surface.
    pub fn area_2d(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = [
                    self.vertices[t[0]],
                    self.vertices[t[1]],
                    self.vertices[t[2]],
                ];
                0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs()
            })
            .sum()
    }

    /// Area of the surface in three dimensions.
    pub fn area_3d(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = [
                    self.vertices[t[0]],
                    self.vertices[t[1]],
                    self.vertices[t[2]],
                ];
                let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let x = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                0.5 * (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt()
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_grid(z: f64) -> Vec<[f64; 3]> {
        let mut v = Vec::new();
        for i in 0..10 {
            for j in 0..10 {
                v.push([i as f64, j as f64, z]);
            }
        }
        v
    }

    #[test]
    fn normals_of_a_flat_patch_point_up() {
        let cloud = PointCloud::from_xyz(flat_grid(2.0)).unwrap();
        let normals = estimate_normals(&cloud, 1.5).unwrap();
        for n in normals.iter().flatten() {
            assert!(n[2] > 0.999, "normal {n:?}");
        }
    }

    #[test]
    fn normals_of_a_tilted_plane_match_its_normal() {
        // z = 0.5 x  →  normal ∝ (-0.5, 0, 1)
        let pts: Vec<[f64; 3]> = flat_grid(0.0)
            .into_iter()
            .map(|p| [p[0], p[1], 0.5 * p[0]])
            .collect();
        let cloud = PointCloud::from_xyz(pts).unwrap();
        let expected = {
            let l = (0.25f64 + 1.0).sqrt();
            [-0.5 / l, 0.0, 1.0 / l]
        };
        let normals = estimate_normals(&cloud, 1.5).unwrap();
        let n = normals[44].unwrap();
        for k in 0..3 {
            assert!((n[k] - expected[k]).abs() < 1e-6, "{n:?} vs {expected:?}");
        }
    }

    #[test]
    fn normals_are_none_for_isolated_points() {
        let cloud = PointCloud::from_xyz(vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0]]).unwrap();
        assert_eq!(estimate_normals(&cloud, 1.0).unwrap(), vec![None, None]);
        assert!(estimate_normals(&cloud, 0.0).is_err());
    }

    #[test]
    fn grid_min_ground_keeps_the_floor_and_drops_a_box() {
        let mut pts = flat_grid(0.0);
        // A 1 m box on the floor, with its top at z = 1.
        for i in 4..6 {
            for j in 4..6 {
                pts.push([i as f64 + 0.5, j as f64 + 0.5, 1.0]);
            }
        }
        let cloud = PointCloud::from_xyz(pts.clone()).unwrap();
        let mask = classify_ground_grid_min(&cloud, 2.0, 0.2).unwrap();
        let ground = mask.iter().filter(|&&g| g).count();
        // Floor points are all ground; the box top is not, because the cell's
        // minimum is the floor.
        assert_eq!(ground, 100);
        assert!(mask[100..].iter().all(|&g| !g));
    }

    #[test]
    fn grid_min_rejects_bad_parameters() {
        let cloud = PointCloud::from_xyz(flat_grid(0.0)).unwrap();
        assert!(classify_ground_grid_min(&cloud, 0.0, 0.1).is_err());
        assert!(classify_ground_grid_min(&cloud, 1.0, -0.1).is_err());
    }

    #[test]
    fn dem_averages_points_per_cell_and_leaves_gaps_empty() {
        let pts = [[0.1, 0.1, 1.0], [0.2, 0.3, 3.0], [2.5, 0.1, 5.0]];
        let dem = Dem::from_points(&pts, 1.0).unwrap();
        assert_eq!((dem.cols(), dem.rows()), (3, 1));
        assert_eq!(dem.value(0, 0), Some(2.0));
        assert_eq!(dem.value(1, 0), None);
        assert_eq!(dem.value(2, 0), Some(5.0));
        assert_eq!(dem.sample(0.5, 0.5), Some(2.0));
        assert_eq!(dem.sample(-1.0, 0.5), None);
    }

    #[test]
    fn dem_rejects_empty_input_and_oversized_grids() {
        assert!(Dem::from_points(&[], 1.0).is_err());
        assert!(Dem::from_points(&[[0.0, 0.0, 0.0], [1e9, 1e9, 0.0]], 1.0).is_err());
    }

    #[test]
    fn plane_rejects_vertical_and_zero_normals() {
        assert!(Plane::new([1.0, 0.0, 0.0], 0.0).is_err());
        assert!(Plane::new([0.0, 0.0, 0.0], 0.0).is_err());
        let p = Plane::new([0.0, 0.0, 2.0], -4.0).unwrap();
        assert!((p.z_at(7.0, -3.0) - 2.0).abs() < 1e-12);
    }

    #[test]
    fn cut_fill_against_a_plane_balances_a_known_wedge() {
        // Surface z = 1 everywhere on a 2×2 grid of unit cells, reference z = 0:
        // cut = 4 cells × 1 × area 1 = 4, fill = 0.
        let pts = [
            [0.5, 0.5, 1.0],
            [1.5, 0.5, 1.0],
            [0.5, 1.5, 1.0],
            [1.5, 1.5, 1.0],
        ];
        let dem = Dem::from_points(&pts, 1.0).unwrap();
        let flat = Plane::new([0.0, 0.0, 1.0], 0.0).unwrap();
        let cf = volume_against_plane(&dem, &flat);
        assert_eq!(cf.cells_compared, 4);
        assert!((cf.cut - 4.0).abs() < 1e-12);
        assert_eq!(cf.fill, 0.0);
        // A reference at z = 2 is above the surface everywhere: fill = 4.
        let high = Plane::new([0.0, 0.0, 1.0], -2.0).unwrap();
        let cf = volume_against_plane(&dem, &high);
        assert!((cf.fill - 4.0).abs() < 1e-12);
        assert_eq!(cf.cut, 0.0);
    }

    #[test]
    fn cut_fill_between_dems_and_grid_mismatch() {
        let a = Dem::from_points(&[[0.5, 0.5, 3.0], [1.5, 0.5, 1.0]], 1.0).unwrap();
        let b = Dem::from_points(&[[0.5, 0.5, 1.0], [1.5, 0.5, 2.0]], 1.0).unwrap();
        let cf = volume_against_dem(&a, &b).unwrap();
        assert!((cf.cut - 2.0).abs() < 1e-12);
        assert!((cf.fill - 1.0).abs() < 1e-12);
        let c = Dem::from_points(&[[0.5, 0.5, 1.0], [2.5, 0.5, 2.0]], 1.0).unwrap();
        assert!(volume_against_dem(&a, &c).is_err());
    }

    #[test]
    fn tin_has_two_triangles_per_full_square() {
        let dem = Dem::from_points(&flat_grid(1.0), 1.0).unwrap();
        let tin = Tin::from_dem(&dem);
        assert_eq!(tin.vertices().len(), 100);
        assert_eq!(tin.triangles().len(), 2 * 81);
        assert!((tin.area_2d() - 81.0).abs() < 1e-9);
        assert!((tin.area_3d() - 81.0).abs() < 1e-9);
    }
}
