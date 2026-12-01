// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Mesh-level clash detection.
//!
//! [`detect_clashes`](crate::detect_clashes) tests bounding boxes only, so it reports
//! boxes that overlap whether or not the elements do. This module is the narrow
//! phase: two triangles clash when they intersect, or come within a tolerance of one
//! another, and two meshes clash when any of their triangle pairs does.
//!
//! The triangle test is the separating-axis theorem over the candidate axes for two
//! triangles: both face normals, the nine edge-by-edge cross products, and the six
//! in-plane axes (each triangle's normal crossed with an edge of the other). The
//! in-plane axes are what separate coplanar triangles, which the first two cannot.
//! Degenerate triangles, with zero area, are tested with their edge axes only.
//!
//! The broad phase is the bounding-box test in [`detect_clashes`](crate::detect_clashes),
//! applied first. Triangle pairs are visited after a per-triangle box check. The
//! whole search is O(n·m) per mesh pair, so use it on element meshes, not on
//! whole-model soups.

use serde::{Deserialize, Serialize};

use crate::{BoundingBox, Mesh, Point3, Triangle, Vec3};

/// Smallest axis length accepted, below which an axis is treated as degenerate.
const MIN_AXIS: f64 = 1e-12;

/// A clash between two meshes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshClash<I: Clone + Eq> {
    /// First item id.
    pub a: I,
    /// Second item id.
    pub b: I,
    /// Number of triangle pairs that clash.
    pub triangle_pairs: usize,
}

fn dot(p: Point3, u: Vec3) -> f64 {
    p.x * u.x + p.y * u.y + p.z * u.z
}

/// Whether two triangles intersect, or come within `tolerance` of each other.
///
/// A tolerance of zero means touching counts as a clash only when the separating
/// test is exactly zero. A positive tolerance widens every triangle by that distance
/// along each axis, so near misses inside it are reported.
pub fn triangles_clash(a: &Triangle, b: &Triangle, tolerance: f64) -> bool {
    let tol = tolerance.max(0.0);
    let ea = [diff(a.a, a.b), diff(a.b, a.c), diff(a.c, a.a)];
    let eb = [diff(b.a, b.b), diff(b.b, b.c), diff(b.c, b.a)];
    let na = a.normal();
    let nb = b.normal();
    let mut axes: Vec<Vec3> = Vec::with_capacity(17);
    axes.push(na);
    axes.push(nb);
    for e in ea {
        axes.push(na.cross(e));
        for f in eb {
            axes.push(e.cross(f));
        }
    }
    for f in eb {
        axes.push(nb.cross(f));
    }
    for axis in axes {
        let len = axis.length();
        if !(len.is_finite() && len > MIN_AXIS) {
            continue;
        }
        let u = axis * (1.0 / len);
        let (amin, amax) = project(a, u);
        let (bmin, bmax) = project(b, u);
        if amax + tol < bmin || bmax + tol < amin {
            return false;
        }
    }
    true
}

/// The edge vector between two vertices. Its sign does not matter for axes.
fn diff(p: Point3, q: Point3) -> Vec3 {
    p - q
}

fn project(t: &Triangle, u: Vec3) -> (f64, f64) {
    let d = [dot(t.a, u), dot(t.b, u), dot(t.c, u)];
    let lo = d[0].min(d[1]).min(d[2]);
    let hi = d[0].max(d[1]).max(d[2]);
    (lo, hi)
}

/// Whether any triangle of `a` clashes with any triangle of `b`.
pub fn meshes_clash(a: &Mesh, b: &Mesh, tolerance: f64) -> bool {
    triangle_pair_count(a, b, tolerance, true) > 0
}

/// Number of clashing triangle pairs. With `stop_at_first` the count stops at one,
/// which is all [`meshes_clash`] needs.
fn triangle_pair_count(a: &Mesh, b: &Mesh, tolerance: f64, stop_at_first: bool) -> usize {
    let tol = tolerance.max(0.0);
    let tris_a: Vec<(Triangle, BoundingBox)> =
        a.iter_triangles().map(|t| (t, tri_box(&t, tol))).collect();
    let tris_b: Vec<(Triangle, BoundingBox)> =
        b.iter_triangles().map(|t| (t, tri_box(&t, tol))).collect();
    let mut count = 0usize;
    for (ta, ba) in &tris_a {
        for (tb, bb) in &tris_b {
            if !ba.intersects(bb) {
                continue;
            }
            if triangles_clash(ta, tb, tolerance) {
                count += 1;
                if stop_at_first {
                    return count;
                }
            }
        }
    }
    count
}

fn tri_box(t: &Triangle, pad: f64) -> BoundingBox {
    let mut bb = BoundingBox::from_point(t.a);
    bb.expand_point(t.b);
    bb.expand_point(t.c);
    BoundingBox::from_corners(
        Point3::new(bb.min.x - pad, bb.min.y - pad, bb.min.z - pad),
        Point3::new(bb.max.x + pad, bb.max.y + pad, bb.max.z + pad),
    )
}

/// Find mesh-level clashes among items keyed by `I`.
///
/// Items whose bounding boxes do not overlap (after the tolerance) are skipped
/// first. The remaining pairs are checked triangle by triangle.
pub fn detect_mesh_clashes<I: Clone + Eq>(
    items: &[(I, Mesh)],
    tolerance: f64,
) -> Vec<MeshClash<I>> {
    let tol = tolerance.max(0.0);
    let boxes: Vec<Option<BoundingBox>> = items
        .iter()
        .map(|(_, m)| {
            if m.triangles.is_empty() {
                None
            } else {
                Some(pad_box(m.bounds(), tol))
            }
        })
        .collect();
    let mut out = Vec::new();
    for i in 0..items.len() {
        for j in (i + 1)..items.len() {
            let (Some(bi), Some(bj)) = (&boxes[i], &boxes[j]) else {
                continue;
            };
            if !bi.intersects(bj) {
                continue;
            }
            let pairs = triangle_pair_count(&items[i].1, &items[j].1, tolerance, false);
            if pairs > 0 {
                out.push(MeshClash {
                    a: items[i].0.clone(),
                    b: items[j].0.clone(),
                    triangle_pairs: pairs,
                });
            }
        }
    }
    out
}

fn pad_box(b: BoundingBox, pad: f64) -> BoundingBox {
    BoundingBox::from_corners(
        Point3::new(b.min.x - pad, b.min.y - pad, b.min.z - pad),
        Point3::new(b.max.x + pad, b.max.y + pad, b.max.z + pad),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn p(x: f64, y: f64, z: f64) -> Point3 {
        Point3::new(x, y, z)
    }

    fn tri(a: Point3, b: Point3, c: Point3) -> Triangle {
        Triangle::new(a, b, c)
    }

    /// A closed axis-aligned box as a mesh (12 triangles), from `min` to `max`.
    fn cube(min: [f64; 3], max: [f64; 3]) -> Mesh {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let v = vec![
            p(x0, y0, z0),
            p(x1, y0, z0),
            p(x1, y1, z0),
            p(x0, y1, z0),
            p(x0, y0, z1),
            p(x1, y0, z1),
            p(x1, y1, z1),
            p(x0, y1, z1),
        ];
        let t = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [2, 3, 7],
            [2, 7, 6],
            [1, 2, 6],
            [1, 6, 5],
            [0, 4, 7],
            [0, 7, 3],
        ];
        Mesh::new(v, t)
    }

    #[test]
    fn piercing_triangles_clash_and_distant_ones_do_not() {
        // A vertical triangle through the middle of a horizontal one.
        let floor = tri(p(-2.0, -2.0, 0.0), p(2.0, -2.0, 0.0), p(0.0, 2.0, 0.0));
        let wall = tri(p(0.0, -1.0, -1.0), p(0.0, 1.0, -1.0), p(0.0, 0.0, 1.0));
        assert!(triangles_clash(&floor, &wall, 0.0));
        let far = tri(p(10.0, 0.0, 5.0), p(11.0, 0.0, 5.0), p(10.0, 1.0, 5.0));
        assert!(!triangles_clash(&floor, &far, 0.0));
    }

    #[test]
    fn coplanar_triangles_are_separated_by_their_in_plane_axes() {
        // Lower-left and upper-right corners of a square: their boxes overlap, but
        // the triangles do not, because x + y < 2 for one and x + y >= 3 for the other.
        let a = tri(p(0.0, 0.0, 0.0), p(2.0, 0.0, 0.0), p(0.0, 2.0, 0.0));
        let b = tri(p(1.5, 1.5, 0.0), p(2.5, 1.5, 0.0), p(2.5, 2.5, 0.0));
        assert!(!triangles_clash(&a, &b, 0.0));
        // Overlapping coplanar triangles do clash.
        let c = tri(p(0.5, 0.5, 0.0), p(3.0, 0.5, 0.0), p(0.5, 3.0, 0.0));
        assert!(triangles_clash(&a, &c, 0.0));
    }

    #[test]
    fn tolerance_widens_near_misses() {
        let a = tri(p(0.0, 0.0, 0.0), p(1.0, 0.0, 0.0), p(0.0, 1.0, 0.0));
        let b = tri(p(0.0, 0.0, 0.05), p(1.0, 0.0, 0.05), p(0.0, 1.0, 0.05));
        assert!(!triangles_clash(&a, &b, 0.0));
        assert!(!triangles_clash(&a, &b, 0.02));
        assert!(triangles_clash(&a, &b, 0.1));
    }

    #[test]
    fn a_box_passing_through_a_slab_clashes_and_a_box_beside_it_does_not() {
        let slab = cube([0.0, 0.0, 0.0], [10.0, 10.0, 0.3]);
        let column = cube([4.0, 4.0, -1.0], [5.0, 5.0, 2.0]);
        assert!(meshes_clash(&slab, &column, 0.0));
        let beside = cube([20.0, 0.0, -1.0], [21.0, 1.0, 2.0]);
        assert!(!meshes_clash(&slab, &beside, 0.0));
    }

    #[test]
    fn overlapping_boxes_with_disjoint_meshes_are_not_a_mesh_clash() {
        // Two coplanar triangles whose bounding boxes overlap in a corner, but whose
        // areas do not meet. The AABB test alone would report a clash.
        let a = Mesh::new(
            vec![p(0.0, 0.0, 0.0), p(2.0, 0.0, 0.0), p(0.0, 2.0, 0.0)],
            vec![[0, 1, 2]],
        );
        let b = Mesh::new(
            vec![p(1.5, 1.5, 0.0), p(2.5, 1.5, 0.0), p(2.5, 2.5, 0.0)],
            vec![[0, 1, 2]],
        );
        assert!(!meshes_clash(&a, &b, 0.0));
        let items = vec![(1u8, a.clone()), (2u8, b.clone())];
        assert!(detect_mesh_clashes(&items, 0.0).is_empty());
        let boxes = vec![(1u8, a.bounds()), (2u8, b.bounds())];
        assert_eq!(crate::detect_clashes(&boxes).len(), 1);
    }

    #[test]
    fn detect_mesh_clashes_reports_pairs_with_counts() {
        let id = |n: u128| Uuid::from_u128(n);
        let items = vec![
            (id(1), cube([0.0, 0.0, 0.0], [4.0, 4.0, 0.3])), // slab
            (id(2), cube([1.0, 1.0, -1.0], [2.0, 2.0, 2.0])), // column through slab
            (id(3), cube([30.0, 0.0, 0.0], [31.0, 1.0, 1.0])), // far away
        ];
        let clashes = detect_mesh_clashes(&items, 0.0);
        assert_eq!(clashes.len(), 1);
        assert_eq!((clashes[0].a, clashes[0].b), (id(1), id(2)));
        assert!(clashes[0].triangle_pairs > 0);
    }
}
