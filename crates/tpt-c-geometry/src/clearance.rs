// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Line-of-sight and clearance between triangle meshes.
//!
//! [`line_of_sight`] asks whether a straight segment passes through any obstacle.
//! [`mesh_clearance`] gives the smallest distance between two meshes, which is
//! what a clearance check compares against a minimum. Both work on triangle
//! surfaces, so a mesh that is fully inside another solid is not detected as
//! blocking, in the same way as [`crate::mesh_clash`].
//!
//! Clearance is a brute-force pairwise search over triangles. It is exact, and
//! cost grows with the product of the two triangle counts. Use it on element
//! pairs that the bounding-box broad phase has already selected.

use crate::mesh_clash::triangles_clash;
use crate::{BoundingBox, Mesh, Point3, Triangle, Vec3};

/// Tolerance for parallel rays and degenerate segments, in model units.
const EPS: f64 = 1e-12;

/// Result of a line-of-sight query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineOfSight {
    /// True when no obstacle crosses the segment.
    pub clear: bool,
    /// Index into the obstacle list of the first mesh that blocks the segment.
    pub blocked_by: Option<usize>,
}

/// Whether the segment `from`→`to` crosses the triangle, using the Möller–Trumbore
/// test. Crossings within `EPS` of either end do not count, so a segment that starts
/// on a surface is not blocked by that surface.
fn segment_hits_triangle(from: Point3, to: Point3, tri: &Triangle) -> bool {
    let dir: Vec3 = to - from;
    let e1: Vec3 = tri.b - tri.a;
    let e2: Vec3 = tri.c - tri.a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < EPS {
        return false;
    }
    let inv = 1.0 / det;
    let s: Vec3 = from - tri.a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let t = e2.dot(q) * inv;
    t > EPS && t < 1.0 - EPS
}

/// Whether the segment from `from` to `to` is free of every obstacle.
///
/// Obstacles are checked in order, and the first one that blocks the segment is
/// reported. A bounding-box test skips meshes the segment cannot reach.
pub fn line_of_sight(from: Point3, to: Point3, obstacles: &[Mesh]) -> LineOfSight {
    let mut segment = BoundingBox::from_point(from);
    segment.expand_point(to);
    for (index, mesh) in obstacles.iter().enumerate() {
        if !segment.intersects(&mesh.bounds()) {
            continue;
        }
        if mesh
            .iter_triangles()
            .any(|tri| segment_hits_triangle(from, to, &tri))
        {
            return LineOfSight {
                clear: false,
                blocked_by: Some(index),
            };
        }
    }
    LineOfSight {
        clear: true,
        blocked_by: None,
    }
}

/// The point of triangle `t` nearest to `p` (Ericson, *Real-Time Collision
/// Detection*, section 5.1.5).
fn closest_point_on_triangle(p: Point3, t: &Triangle) -> Point3 {
    let (a, b, c) = (t.a, t.b, t.c);
    let ab: Vec3 = b - a;
    let ac: Vec3 = c - a;
    let ap: Vec3 = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp: Vec3 = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a.translate(ab * (d1 / (d1 - d3)));
    }
    let cp: Vec3 = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a.translate(ac * (d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b.translate((c - b) * w);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a.translate(ab * v + ac * w)
}

/// The shortest distance between two segments (Ericson, section 5.1.9).
fn segment_distance(p1: Point3, q1: Point3, p2: Point3, q2: Point3) -> f64 {
    let d1: Vec3 = q1 - p1;
    let d2: Vec3 = q2 - p2;
    let r: Vec3 = p1 - p2;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let (s, t) = if a <= EPS && e <= EPS {
        (0.0, 0.0)
    } else if a <= EPS {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= EPS {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > EPS {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    let c1 = p1.translate(d1 * s);
    let c2 = p2.translate(d2 * t);
    (c1 - c2).length()
}

/// The smallest distance between two triangles. Zero when they touch or overlap.
///
/// For triangles that do not meet, the nearest pair of features is a vertex with
/// the other triangle's face, or an edge with an edge, so those are the candidates.
pub fn triangle_distance(a: &Triangle, b: &Triangle) -> f64 {
    if triangles_clash(a, b, 0.0) {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for p in [a.a, a.b, a.c] {
        best = best.min((closest_point_on_triangle(p, b) - p).length());
    }
    for p in [b.a, b.b, b.c] {
        best = best.min((closest_point_on_triangle(p, a) - p).length());
    }
    let edges_a = [(a.a, a.b), (a.b, a.c), (a.c, a.a)];
    let edges_b = [(b.a, b.b), (b.b, b.c), (b.c, b.a)];
    for (p1, q1) in edges_a {
        for (p2, q2) in edges_b {
            best = best.min(segment_distance(p1, q1, p2, q2));
        }
    }
    best
}

/// The smallest distance between the surfaces of two meshes.
///
/// Returns `f64::INFINITY` if either mesh has no triangles.
pub fn mesh_clearance(a: &Mesh, b: &Mesh) -> f64 {
    let tris_b: Vec<Triangle> = b.iter_triangles().collect();
    let mut best = f64::INFINITY;
    for ta in a.iter_triangles() {
        for tb in &tris_b {
            best = best.min(triangle_distance(&ta, tb));
            if best == 0.0 {
                return 0.0;
            }
        }
    }
    best
}

/// Whether two meshes are at least `minimum` apart. A negative or non-finite
/// minimum is treated as `0`, so a bad input cannot make the check trivially pass.
pub fn meets_clearance(a: &Mesh, b: &Mesh, minimum: f64) -> bool {
    let minimum = if minimum.is_finite() {
        minimum.max(0.0)
    } else {
        0.0
    };
    mesh_clearance(a, b) >= minimum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Axis-aligned box as a closed triangle mesh.
    fn cuboid(min: [f64; 3], max: [f64; 3]) -> Mesh {
        let mut vertices = Vec::new();
        for i in 0..8usize {
            let x = if i & 1 == 0 { min[0] } else { max[0] };
            let y = if i & 2 == 0 { min[1] } else { max[1] };
            let z = if i & 4 == 0 { min[2] } else { max[2] };
            vertices.push(Point3::new(x, y, z));
        }
        let quads = [
            [0, 1, 3, 2],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 3, 7, 5],
        ];
        let mut triangles = Vec::new();
        for [a, b, c, d] in quads {
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
        Mesh::new(vertices, triangles)
    }

    fn unit() -> Mesh {
        cuboid([0.0; 3], [1.0; 3])
    }

    #[test]
    fn segment_through_an_obstacle_is_blocked_and_reports_it() {
        let obstacles = [unit()];
        let blocked = line_of_sight(
            Point3::new(-1.0, 0.5, 0.5),
            Point3::new(2.0, 0.5, 0.5),
            &obstacles,
        );
        assert!(!blocked.clear);
        assert_eq!(blocked.blocked_by, Some(0));
    }

    #[test]
    fn segment_past_an_obstacle_is_clear() {
        let obstacles = [unit()];
        let clear = line_of_sight(
            Point3::new(-1.0, 2.0, 0.5),
            Point3::new(2.0, 2.0, 0.5),
            &obstacles,
        );
        assert!(clear.clear);
        assert_eq!(clear.blocked_by, None);
    }

    #[test]
    fn segment_that_stops_short_of_the_obstacle_is_clear() {
        let obstacles = [unit()];
        let short = line_of_sight(
            Point3::new(-2.0, 0.5, 0.5),
            Point3::new(-0.5, 0.5, 0.5),
            &obstacles,
        );
        assert!(short.clear);
    }

    #[test]
    fn parallel_faces_are_two_metres_apart() {
        let a = unit();
        let b = cuboid([3.0, 0.0, 0.0], [4.0, 1.0, 1.0]);
        assert!((mesh_clearance(&a, &b) - 2.0).abs() < 1e-9);
        assert!(meets_clearance(&a, &b, 1.5));
        assert!(!meets_clearance(&a, &b, 2.5));
    }

    #[test]
    fn corner_to_corner_distance_is_the_space_diagonal() {
        let a = unit();
        let b = cuboid([2.0; 3], [3.0; 3]);
        assert!((mesh_clearance(&a, &b) - 3f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn touching_and_overlapping_meshes_have_zero_clearance() {
        let a = unit();
        let touching = cuboid([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]);
        let overlapping = cuboid([0.5; 3], [1.5; 3]);
        assert!(mesh_clearance(&a, &touching) < 1e-9);
        assert!(mesh_clearance(&a, &overlapping) < 1e-9);
    }

    #[test]
    fn edge_to_edge_distance_is_found() {
        // Nearest features are parallel edges, offset by 1 in x and 1 in z.
        let a = unit();
        let b = cuboid([2.0, 0.0, 2.0], [3.0, 1.0, 3.0]);
        assert!((mesh_clearance(&a, &b) - 2f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn point_is_projected_inside_the_triangle_or_to_a_vertex() {
        let t = Triangle::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(2.0, 0.0, 0.0),
            Point3::new(0.0, 2.0, 0.0),
        );
        let inside = closest_point_on_triangle(Point3::new(0.5, 0.5, 3.0), &t);
        assert!(inside.z.abs() < 1e-12 && (inside.x - 0.5).abs() < 1e-12);
        let beyond_vertex = closest_point_on_triangle(Point3::new(-1.0, -1.0, 0.0), &t);
        assert_eq!(beyond_vertex, t.a);
    }

    #[test]
    fn empty_mesh_has_infinite_clearance_and_bad_minimum_is_zero() {
        let empty = Mesh::new(Vec::new(), Vec::new());
        assert!(mesh_clearance(&unit(), &empty).is_infinite());
        assert!(meets_clearance(
            &unit(),
            &cuboid([5.0; 3], [6.0; 3]),
            f64::NAN
        ));
    }
}
