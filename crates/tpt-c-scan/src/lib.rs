// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Scan-to-BIM deviation analysis: how far an as-built point cloud sits from the
//! model geometry it should match.
//!
//! [`analyse`] takes plain points (`[x, y, z]` in metres) and the element meshes
//! from `tpt-c-geometry`. For each point it finds the nearest triangle over all
//! meshes. The point's unsigned distance is the distance to that triangle. Its
//! signed distance is positive on the side the triangle's normal points to
//! (outside, for a closed mesh with outward normals), and negative on the other.
//!
//! The crate takes points rather than a point-cloud type, so it does not depend on
//! any file-format crate. Pass `cloud.xyz()` from `tpt-c-pointcloud`.
//!
//! The search is brute force over triangles, with a bounding-box prune per mesh. It
//! is exact, and it suits element-level comparison. It is not a BVH, so very large
//! models should be analysed one zone at a time.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tpt_c_core::ElementId;
use tpt_c_geometry::{BoundingBox, Mesh, Point3, Triangle, Vec3};

/// Errors from deviation analysis.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum ScanError {
    /// A point has a non-finite coordinate.
    #[error("point {0} has a non-finite coordinate")]
    NonFinite(usize),
    /// A configuration value is out of range.
    #[error("invalid parameter: {0}")]
    InvalidParameter(&'static str),
    /// There are no model meshes to compare against.
    #[error("no model meshes given")]
    NoMeshes,
}

/// Settings for [`analyse`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviationConfig {
    /// Allowed unsigned deviation in metres. Points within it are "in tolerance".
    pub tolerance: f64,
    /// Points farther than this from every mesh are excluded as clutter, in
    /// metres. `None` keeps all points.
    pub max_distance: Option<f64>,
    /// Width of each heat-map bin, in metres.
    pub bin_width: f64,
    /// Heat-map range, in metres, covering `[-range, +range]`.
    pub bin_range: f64,
}

impl Default for DeviationConfig {
    fn default() -> Self {
        DeviationConfig {
            tolerance: 0.02,
            max_distance: None,
            bin_width: 0.005,
            bin_range: 0.05,
        }
    }
}

/// The deviation of one point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointDeviation {
    /// Index of the point in the input slice.
    pub index: usize,
    /// Unsigned distance to the nearest mesh, in metres. `None` if excluded by
    /// `max_distance`.
    pub distance: Option<f64>,
    /// Signed distance, positive on the normal side. `None` if excluded.
    pub signed: Option<f64>,
    /// Owner of the nearest mesh, if it has one. `None` if excluded or unowned.
    pub element: Option<ElementId>,
}

/// Summary statistics over a set of unsigned deviations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeviationStats {
    /// Number of points summarised.
    pub count: usize,
    /// Mean unsigned deviation, in metres.
    pub mean_abs: f64,
    /// Root-mean-square deviation, in metres.
    pub rms: f64,
    /// Largest unsigned deviation, in metres.
    pub max_abs: f64,
    /// Points within tolerance.
    pub within_tolerance: usize,
}

impl DeviationStats {
    fn from_distances(distances: &[f64], tolerance: f64) -> Self {
        let n = distances.len();
        if n == 0 {
            return DeviationStats::default();
        }
        let sum: f64 = distances.iter().sum();
        let sum_sq: f64 = distances.iter().map(|d| d * d).sum();
        DeviationStats {
            count: n,
            mean_abs: sum / n as f64,
            rms: (sum_sq / n as f64).sqrt(),
            max_abs: distances.iter().cloned().fold(0.0, f64::max),
            within_tolerance: distances.iter().filter(|&&d| d <= tolerance).count(),
        }
    }

    /// Fraction of points within tolerance, or 0 when there are none.
    pub fn within_fraction(&self) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.within_tolerance as f64 / self.count as f64
        }
    }
}

/// One heat-map bin of signed deviations.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeatBin {
    /// Lower edge, in metres (inclusive).
    pub lower: f64,
    /// Upper edge, in metres (exclusive, except for the last bin).
    pub upper: f64,
    /// Points in the bin.
    pub count: usize,
}

/// The full report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviationReport {
    /// Per-point results, in input order.
    pub points: Vec<PointDeviation>,
    /// Statistics over every included point.
    pub overall: DeviationStats,
    /// Statistics per owning element, in element-id order.
    pub elements: Vec<(ElementId, DeviationStats)>,
    /// Points excluded by `max_distance`.
    pub excluded: usize,
    /// Signed-deviation histogram over `[-bin_range, +bin_range]`.
    pub heatmap: Vec<HeatBin>,
}

/// Compare points against meshes.
///
/// # Errors
///
/// Returns [`ScanError::NoMeshes`] for an empty mesh list,
/// [`ScanError::NonFinite`] for a point with a NaN or infinite coordinate, and
/// [`ScanError::InvalidParameter`] for a negative tolerance, a non-positive bin
/// width or range, or a bin width larger than the range.
pub fn analyse(
    points: &[[f64; 3]],
    meshes: &[Mesh],
    cfg: &DeviationConfig,
) -> Result<DeviationReport, ScanError> {
    if meshes.is_empty() {
        return Err(ScanError::NoMeshes);
    }
    if !(cfg.tolerance.is_finite() && cfg.tolerance >= 0.0) {
        return Err(ScanError::InvalidParameter(
            "tolerance must be finite and non-negative",
        ));
    }
    if !(cfg.bin_width.is_finite() && cfg.bin_width > 0.0)
        || !(cfg.bin_range.is_finite() && cfg.bin_range > 0.0)
        || cfg.bin_width > cfg.bin_range
    {
        return Err(ScanError::InvalidParameter(
            "bin width and range must be positive, with width no larger than range",
        ));
    }
    if let Some(m) = cfg.max_distance {
        if !(m.is_finite() && m >= 0.0) {
            return Err(ScanError::InvalidParameter(
                "max_distance must be finite and non-negative",
            ));
        }
    }
    if let Some(i) = points.iter().position(|p| !p.iter().all(|v| v.is_finite())) {
        return Err(ScanError::NonFinite(i));
    }

    let boxes: Vec<Option<BoundingBox>> = meshes.iter().map(mesh_bounds).collect();
    let mut out = Vec::with_capacity(points.len());
    let mut excluded = 0usize;
    for (index, p) in points.iter().enumerate() {
        let (best, owner) = nearest(*p, meshes, &boxes);
        let limit = cfg.max_distance.unwrap_or(f64::INFINITY);
        match best {
            Some((d, signed)) if d <= limit => out.push(PointDeviation {
                index,
                distance: Some(d),
                signed: Some(signed),
                element: owner,
            }),
            _ => {
                excluded += 1;
                out.push(PointDeviation {
                    index,
                    distance: None,
                    signed: None,
                    element: None,
                });
            }
        }
    }

    let included: Vec<&PointDeviation> = out.iter().filter(|p| p.distance.is_some()).collect();
    let all_d: Vec<f64> = included.iter().filter_map(|p| p.distance).collect();
    let overall = DeviationStats::from_distances(&all_d, cfg.tolerance);

    let mut by_element: BTreeMap<ElementId, Vec<f64>> = BTreeMap::new();
    for p in &included {
        if let (Some(e), Some(d)) = (p.element, p.distance) {
            by_element.entry(e).or_default().push(d);
        }
    }
    let elements = by_element
        .into_iter()
        .map(|(e, ds)| (e, DeviationStats::from_distances(&ds, cfg.tolerance)))
        .collect();

    // Subtract a tiny epsilon so that an exact multiple (0.1 / 0.01) does not round
    // up to one extra bin.
    let bins = ((2.0 * cfg.bin_range / cfg.bin_width) - 1e-9).ceil() as usize;
    let mut heatmap: Vec<HeatBin> = (0..bins)
        .map(|i| HeatBin {
            lower: -cfg.bin_range + i as f64 * cfg.bin_width,
            upper: (-cfg.bin_range + (i + 1) as f64 * cfg.bin_width).min(cfg.bin_range),
            count: 0,
        })
        .collect();
    for p in &included {
        if let Some(s) = p.signed {
            let clamped = s.clamp(-cfg.bin_range, cfg.bin_range);
            let mut i = ((clamped + cfg.bin_range) / cfg.bin_width).floor() as usize;
            if i >= bins {
                i = bins - 1;
            }
            heatmap[i].count += 1;
        }
    }

    Ok(DeviationReport {
        points: out,
        overall,
        elements,
        excluded,
        heatmap,
    })
}

fn mesh_bounds(m: &Mesh) -> Option<BoundingBox> {
    let mut it = m.vertices.iter();
    let first = *it.next()?;
    let mut b = BoundingBox::from_point(first);
    for v in it {
        b.expand_point(*v);
    }
    Some(b)
}

/// Distance from `p` to the box `b`, zero if inside.
fn box_distance(p: Point3, b: &BoundingBox) -> f64 {
    let axis = |v: f64, lo: f64, hi: f64| {
        if v < lo {
            lo - v
        } else if v > hi {
            v - hi
        } else {
            0.0
        }
    };
    let dx = axis(p.x, b.min.x, b.max.x);
    let dy = axis(p.y, b.min.y, b.max.y);
    let dz = axis(p.z, b.min.z, b.max.z);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Nearest triangle over all meshes: unsigned distance, signed distance, and the
/// owner of the mesh that holds it.
fn nearest(
    p: [f64; 3],
    meshes: &[Mesh],
    boxes: &[Option<BoundingBox>],
) -> (Option<(f64, f64)>, Option<ElementId>) {
    let pt = Point3::new(p[0], p[1], p[2]);
    let mut best: Option<(f64, f64)> = None;
    let mut owner = None;
    for (m, b) in meshes.iter().zip(boxes) {
        let Some(b) = b else { continue };
        if let Some((d, _)) = best {
            if box_distance(pt, b) > d {
                continue;
            }
        }
        for tri in m.iter_triangles() {
            let q = closest_point_on_triangle(pt, &tri);
            let v = Vec3::new(pt.x - q.x, pt.y - q.y, pt.z - q.z);
            let d = v.length();
            let better = match best {
                Some((bd, _)) => d < bd,
                None => true,
            };
            if better {
                let n = tri.unit_normal();
                let side = v.dot(n);
                let signed = if d == 0.0 {
                    0.0
                } else if side < 0.0 {
                    -d
                } else {
                    d
                };
                best = Some((d, signed));
                owner = m.owner;
            }
        }
    }
    (best, owner)
}

/// Closest point on a triangle to `p` (Ericson, *Real-Time Collision Detection*,
/// section 5.1.5).
fn closest_point_on_triangle(p: Point3, t: &Triangle) -> Point3 {
    let sub = |a: Point3, b: Point3| Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z);
    let dot = |a: Vec3, b: Vec3| a.x * b.x + a.y * b.y + a.z * b.z;
    let add = |a: Point3, v: Vec3, s: f64| Point3::new(a.x + s * v.x, a.y + s * v.y, a.z + s * v.z);
    let (a, b, c) = (t.a, t.b, t.c);
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return add(a, ab, v);
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return add(a, ac, w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return add(b, sub(c, b), w);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    Point3::new(
        a.x + ab.x * v + ac.x * w,
        a.y + ab.y * v + ac.y * w,
        a.z + ab.z * v + ac.z * w,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn id(n: u128) -> ElementId {
        ElementId::from_uuid(Uuid::from_u128(n))
    }

    /// A unit square floor at z = 0, two triangles, normal +z.
    fn floor(owner: ElementId) -> Mesh {
        Mesh::new(
            vec![
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(10.0, 0.0, 0.0),
                Point3::new(10.0, 10.0, 0.0),
                Point3::new(0.0, 10.0, 0.0),
            ],
            vec![[0, 1, 2], [0, 2, 3]],
        )
        .with_owner(owner)
    }

    #[test]
    fn closest_point_regions_are_right() {
        let t = Triangle::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        );
        let interior = closest_point_on_triangle(Point3::new(0.2, 0.2, 3.0), &t);
        assert!((interior.z).abs() < 1e-12 && (interior.x - 0.2).abs() < 1e-12);
        let vertex = closest_point_on_triangle(Point3::new(-1.0, -1.0, 0.0), &t);
        assert_eq!((vertex.x, vertex.y), (0.0, 0.0));
        let edge = closest_point_on_triangle(Point3::new(0.5, -1.0, 0.0), &t);
        assert!((edge.x - 0.5).abs() < 1e-12 && edge.y.abs() < 1e-12);
        let hyp = closest_point_on_triangle(Point3::new(1.0, 1.0, 0.0), &t);
        assert!((hyp.x - 0.5).abs() < 1e-12 && (hyp.y - 0.5).abs() < 1e-12);
    }

    #[test]
    fn points_above_and_below_a_floor_get_signed_distances() {
        let owner = id(1);
        let pts = [[5.0, 5.0, 0.01], [5.0, 5.0, -0.03], [5.0, 5.0, 0.0]];
        let report = analyse(&pts, &[floor(owner)], &DeviationConfig::default()).unwrap();
        assert!((report.points[0].signed.unwrap() - 0.01).abs() < 1e-12);
        assert!((report.points[1].signed.unwrap() + 0.03).abs() < 1e-12);
        assert_eq!(report.points[2].signed, Some(0.0));
        assert_eq!(report.points[0].element, Some(owner));
    }

    #[test]
    fn stats_and_tolerance_are_per_element() {
        let (a, b) = (id(1), id(2));
        // Floor A at z = 0 and floor B at z = 5 (x offset so the two do not overlap).
        let mut floor_b = floor(b);
        for v in &mut floor_b.vertices {
            v.z = 5.0;
            v.x += 20.0;
        }
        let pts = [
            [5.0, 5.0, 0.01],  // A, 1 cm: within 2 cm
            [5.0, 5.0, 0.05],  // A, 5 cm: outside
            [25.0, 5.0, 5.02], // B, 2 cm: on the edge of tolerance
        ];
        let report = analyse(&pts, &[floor(a), floor_b], &DeviationConfig::default()).unwrap();
        let stats_a = report.elements.iter().find(|(e, _)| *e == a).unwrap().1;
        assert_eq!(stats_a.count, 2);
        assert_eq!(stats_a.within_tolerance, 1);
        assert!((stats_a.max_abs - 0.05).abs() < 1e-12);
        let stats_b = report.elements.iter().find(|(e, _)| *e == b).unwrap().1;
        assert_eq!(stats_b.within_tolerance, 1);
        assert!((report.overall.within_fraction() - 2.0 / 3.0).abs() < 1e-12);
    }

    #[test]
    fn far_points_are_excluded_and_counted() {
        let cfg = DeviationConfig {
            max_distance: Some(1.0),
            ..DeviationConfig::default()
        };
        let pts = [[5.0, 5.0, 0.1], [5.0, 5.0, 9.0]];
        let report = analyse(&pts, &[floor(id(1))], &cfg).unwrap();
        assert_eq!(report.excluded, 1);
        assert_eq!(report.overall.count, 1);
        assert!(report.points[1].distance.is_none());
    }

    #[test]
    fn heatmap_counts_every_included_point_once() {
        let cfg = DeviationConfig {
            bin_width: 0.01,
            bin_range: 0.05,
            ..DeviationConfig::default()
        };
        let pts = [
            [5.0, 5.0, 0.0],
            [5.0, 5.0, 0.004],
            [5.0, 5.0, -0.02],
            [5.0, 5.0, 0.2],
        ];
        let report = analyse(&pts, &[floor(id(1))], &cfg).unwrap();
        let total: usize = report.heatmap.iter().map(|b| b.count).sum();
        assert_eq!(total, 4);
        assert_eq!(report.heatmap.len(), 10);
        // The 0.2 m point clamps into the top bin rather than being dropped.
        assert!(report.heatmap.last().unwrap().count >= 1);
    }

    #[test]
    fn bad_inputs_are_rejected() {
        let mesh = floor(id(1));
        assert_eq!(
            analyse(&[[0.0; 3]], &[], &DeviationConfig::default()),
            Err(ScanError::NoMeshes)
        );
        assert_eq!(
            analyse(
                &[[f64::NAN, 0.0, 0.0]],
                std::slice::from_ref(&mesh),
                &DeviationConfig::default()
            ),
            Err(ScanError::NonFinite(0))
        );
        let bad = DeviationConfig {
            tolerance: -1.0,
            ..DeviationConfig::default()
        };
        assert!(matches!(
            analyse(&[[0.0; 3]], std::slice::from_ref(&mesh), &bad),
            Err(ScanError::InvalidParameter(_))
        ));
    }
}
