// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Polyhedral constructive solid geometry on closed triangle meshes.
//!
//! [`union`], [`difference`] and [`intersection`] combine two closed, outward-facing
//! triangle meshes into a new mesh. The method is binary space partitioning: each
//! mesh's triangles are stored in a BSP tree, and one tree clips the other's polygons.
//! Faces that lie in the same plane are kept on the correct side by their normals.
//!
//! Limits:
//!
//! - Inputs must be closed and outward-facing. Open or inward-facing meshes give
//!   undefined results.
//! - Results are floating-point. A point within `EPS` of a face counts as on it, so
//!   near-coincident faces can leave slivers. Check the result's volume against an
//!   expected value where it matters.
//! - Output is a triangle soup with vertices merged by exact coordinate, so it is not
//!   simplified and may have more triangles than the inputs needed.

use std::collections::HashMap;

use tpt_c_geometry::{Mesh, Point3};

/// Distance below which a vertex counts as lying on a plane, in model units.
const EPS: f64 = 1e-9;

/// A 3D vector in plain `f64` form.
#[derive(Clone, Copy, Debug, PartialEq)]
struct V([f64; 3]);

impl V {
    fn dot(self, o: V) -> f64 {
        self.0[0] * o.0[0] + self.0[1] * o.0[1] + self.0[2] * o.0[2]
    }
    fn cross(self, o: V) -> V {
        let (a, b) = (self.0, o.0);
        V([
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ])
    }
    fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    fn sub(self, o: V) -> V {
        V([self.0[0] - o.0[0], self.0[1] - o.0[1], self.0[2] - o.0[2]])
    }
    fn add(self, o: V) -> V {
        V([self.0[0] + o.0[0], self.0[1] + o.0[1], self.0[2] + o.0[2]])
    }
    fn scale(self, s: f64) -> V {
        V([self.0[0] * s, self.0[1] * s, self.0[2] * s])
    }
    fn neg(self) -> V {
        self.scale(-1.0)
    }
}

/// A plane `n · p = w` with unit normal `n`.
#[derive(Clone, Copy, Debug)]
struct Plane {
    n: V,
    w: f64,
}

impl Plane {
    /// Signed distance of `p` from the plane.
    fn distance(&self, p: V) -> f64 {
        self.n.dot(p) - self.w
    }
    fn flip(self) -> Plane {
        Plane {
            n: self.n.neg(),
            w: -self.w,
        }
    }
}

/// The plane through a triangle, with normal by the right-hand rule. `None` for a
/// degenerate (zero-area) triangle.
fn plane_of(a: V, b: V, c: V) -> Option<Plane> {
    let n = b.sub(a).cross(c.sub(a));
    let len = n.len();
    if len < EPS {
        return None;
    }
    let n = n.scale(1.0 / len);
    Some(Plane { n, w: n.dot(a) })
}

/// A convex planar polygon with its supporting plane.
#[derive(Clone, Debug)]
struct Poly {
    v: Vec<V>,
    plane: Plane,
}

impl Poly {
    fn flip(&mut self) {
        self.v.reverse();
        self.plane = self.plane.flip();
    }
}

/// Which side of a plane a vertex is on.
const COPLANAR: u8 = 0;
const FRONT: u8 = 1;
const BACK: u8 = 2;

/// Split `poly` by `plane` into the four output lists: coplanar with the plane's
/// normal (`cf`) or against it (`cb`), wholly in front (`f`) or behind (`b`), or
/// cut into a front and a back piece.
fn split(
    poly: Poly,
    plane: &Plane,
    cf: &mut Vec<Poly>,
    cb: &mut Vec<Poly>,
    f: &mut Vec<Poly>,
    b: &mut Vec<Poly>,
) {
    let types: Vec<u8> = poly
        .v
        .iter()
        .map(|&p| {
            let t = plane.distance(p);
            if t < -EPS {
                BACK
            } else if t > EPS {
                FRONT
            } else {
                COPLANAR
            }
        })
        .collect();
    let mask = types.iter().fold(0u8, |m, &t| m | t);
    match mask {
        0 => {
            // Coplanar: the polygon goes with the side its normal faces.
            if plane.n.dot(poly.plane.n) > 0.0 {
                cf.push(poly);
            } else {
                cb.push(poly);
            }
        }
        FRONT => f.push(poly),
        BACK => b.push(poly),
        _ => {
            let n = poly.v.len();
            let (mut front_v, mut back_v) = (Vec::new(), Vec::new());
            for i in 0..n {
                let j = (i + 1) % n;
                let (ti, tj) = (types[i], types[j]);
                let (vi, vj) = (poly.v[i], poly.v[j]);
                if ti != BACK {
                    front_v.push(vi);
                }
                if ti != FRONT {
                    back_v.push(vi);
                }
                if (ti | tj) == (FRONT | BACK) {
                    // The edge crosses the plane: add the crossing point to both pieces.
                    let di = plane.distance(vi);
                    let dj = plane.distance(vj);
                    let t = di / (di - dj);
                    let p = vi.add(vj.sub(vi).scale(t));
                    front_v.push(p);
                    back_v.push(p);
                }
            }
            if front_v.len() >= 3 {
                f.push(Poly {
                    v: front_v,
                    plane: poly.plane,
                });
            }
            if back_v.len() >= 3 {
                b.push(Poly {
                    v: back_v,
                    plane: poly.plane,
                });
            }
        }
    }
}

/// A BSP tree node: a splitting plane, the polygons lying on it, and the subtrees
/// on each side.
#[derive(Default)]
struct Node {
    plane: Option<Plane>,
    front: Option<Box<Node>>,
    back: Option<Box<Node>>,
    polys: Vec<Poly>,
}

impl Node {
    fn from_polys(polys: Vec<Poly>) -> Node {
        let mut node = Node::default();
        node.build(polys);
        node
    }

    /// Add polygons to the tree, splitting them where they cross this node's plane.
    fn build(&mut self, polys: Vec<Poly>) {
        if polys.is_empty() {
            return;
        }
        let plane = *self.plane.get_or_insert(polys[0].plane);
        let (mut f, mut b) = (Vec::new(), Vec::new());
        for p in polys {
            // Coplanar polygons, on either side, stay at this node.
            let (mut cf, mut cb) = (Vec::new(), Vec::new());
            split(p, &plane, &mut cf, &mut cb, &mut f, &mut b);
            self.polys.append(&mut cf);
            self.polys.append(&mut cb);
        }
        if !f.is_empty() {
            self.front.get_or_insert_with(Default::default).build(f);
        }
        if !b.is_empty() {
            self.back.get_or_insert_with(Default::default).build(b);
        }
    }

    /// Reverse every polygon and plane, so the tree describes the complement.
    fn invert(&mut self) {
        for p in &mut self.polys {
            p.flip();
        }
        self.plane = self.plane.map(Plane::flip);
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    /// Remove the parts of `polys` that lie inside this tree's solid.
    fn clip_polys(&self, polys: Vec<Poly>) -> Vec<Poly> {
        let Some(plane) = self.plane else {
            return polys;
        };
        let (mut cf, mut cb, mut f, mut b) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for p in polys {
            split(p, &plane, &mut cf, &mut cb, &mut f, &mut b);
        }
        f.append(&mut cf);
        b.append(&mut cb);
        let mut out = match &self.front {
            Some(node) => node.clip_polys(f),
            None => f,
        };
        // Outside the solid, the back side is kept only when the tree has no back
        // subtree; behind a subtree, the parts inside it are dropped.
        if let Some(node) = &self.back {
            out.append(&mut node.clip_polys(b));
        }
        out
    }

    /// Clip every polygon in this tree against `other`'s solid.
    fn clip_to(&mut self, other: &Node) {
        self.polys = other.clip_polys(std::mem::take(&mut self.polys));
        if let Some(f) = &mut self.front {
            f.clip_to(other);
        }
        if let Some(b) = &mut self.back {
            b.clip_to(other);
        }
    }

    /// Every polygon in the tree.
    fn all_polys(&self) -> Vec<Poly> {
        let mut out = self.polys.clone();
        if let Some(f) = &self.front {
            out.append(&mut f.all_polys());
        }
        if let Some(b) = &self.back {
            out.append(&mut b.all_polys());
        }
        out
    }
}

/// Triangles of a mesh as polygons. Degenerate triangles are dropped.
fn polygons_of(mesh: &Mesh) -> Vec<Poly> {
    let pt = |i: usize| {
        let p = mesh.vertices[i];
        V([p.x, p.y, p.z])
    };
    mesh.triangles
        .iter()
        .filter_map(|&[a, b, c]| {
            let (va, vb, vc) = (pt(a), pt(b), pt(c));
            plane_of(va, vb, vc).map(|plane| Poly {
                v: vec![va, vb, vc],
                plane,
            })
        })
        .collect()
}

/// A mesh from polygons: each polygon is fan-triangulated, and vertices with the
/// same coordinates are shared.
fn mesh_of(polys: &[Poly]) -> Mesh {
    let mut index: HashMap<[u64; 3], usize> = HashMap::new();
    let mut vertices: Vec<Point3> = Vec::new();
    let mut triangles: Vec<[usize; 3]> = Vec::new();
    let mut id = |p: V| -> usize {
        let key = [p.0[0].to_bits(), p.0[1].to_bits(), p.0[2].to_bits()];
        *index.entry(key).or_insert_with(|| {
            vertices.push(Point3::new(p.0[0], p.0[1], p.0[2]));
            vertices.len() - 1
        })
    };
    for poly in polys {
        if poly.v.len() < 3 {
            continue;
        }
        let ids: Vec<usize> = poly.v.iter().map(|&p| id(p)).collect();
        for k in 1..ids.len() - 1 {
            triangles.push([ids[0], ids[k], ids[k + 1]]);
        }
    }
    Mesh::new(vertices, triangles)
}

/// The solid `a` with `b` removed.
pub fn difference(a: &Mesh, b: &Mesh) -> Mesh {
    let mut na = Node::from_polys(polygons_of(a));
    let mut nb = Node::from_polys(polygons_of(b));
    na.invert();
    na.clip_to(&nb);
    nb.clip_to(&na);
    nb.invert();
    nb.clip_to(&na);
    nb.invert();
    na.build(nb.all_polys());
    na.invert();
    mesh_of(&na.all_polys())
}

/// The solid covered by `a` or `b`.
pub fn union(a: &Mesh, b: &Mesh) -> Mesh {
    let mut na = Node::from_polys(polygons_of(a));
    let mut nb = Node::from_polys(polygons_of(b));
    na.clip_to(&nb);
    nb.clip_to(&na);
    nb.invert();
    nb.clip_to(&na);
    nb.invert();
    na.build(nb.all_polys());
    mesh_of(&na.all_polys())
}

/// The solid covered by both `a` and `b`.
pub fn intersection(a: &Mesh, b: &Mesh) -> Mesh {
    let mut na = Node::from_polys(polygons_of(a));
    let mut nb = Node::from_polys(polygons_of(b));
    na.invert();
    nb.clip_to(&na);
    nb.invert();
    na.clip_to(&nb);
    nb.clip_to(&na);
    na.build(nb.all_polys());
    na.invert();
    mesh_of(&na.all_polys())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Axis-aligned box as an outward triangle mesh.
    fn cuboid(min: [f64; 3], max: [f64; 3]) -> Mesh {
        let mut vertices = Vec::new();
        for i in 0..8usize {
            let x = if i & 1 == 0 { min[0] } else { max[0] };
            let y = if i & 2 == 0 { min[1] } else { max[1] };
            let z = if i & 4 == 0 { min[2] } else { max[2] };
            vertices.push(Point3::new(x, y, z));
        }
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let mut triangles = Vec::new();
        for [a, b, c, d] in quads {
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
        Mesh::new(vertices, triangles)
    }

    /// Signed volume: positive for a closed, outward-facing mesh.
    fn signed_volume(m: &Mesh) -> f64 {
        m.triangles
            .iter()
            .map(|&[a, b, c]| {
                let (p, q, r) = (m.vertices[a], m.vertices[b], m.vertices[c]);
                let (p, q, r) = (V([p.x, p.y, p.z]), V([q.x, q.y, q.z]), V([r.x, r.y, r.z]));
                p.dot(q.cross(r)) / 6.0
            })
            .sum()
    }

    #[test]
    fn box_minus_overlapping_box_matches_the_exact_box_difference() {
        // Same case as tpt-c-geometry's box difference: 1.2 m3 less 0.1 m3.
        let wall = cuboid([-1.0, -0.1, 0.0], [1.0, 0.1, 3.0]);
        let opening = cuboid([-0.25, -0.1, 1.0], [0.25, 0.1, 2.0]);
        let out = difference(&wall, &opening);
        assert!(
            (signed_volume(&out) - 1.1).abs() < 1e-9,
            "{}",
            signed_volume(&out)
        );
    }

    #[test]
    fn union_and_intersection_of_overlapping_boxes() {
        let a = cuboid([0.0; 3], [2.0; 3]);
        let b = cuboid([1.0; 3], [3.0; 3]);
        // Overlap is a unit cube.
        assert!((signed_volume(&union(&a, &b)) - 15.0).abs() < 1e-9);
        assert!((signed_volume(&intersection(&a, &b)) - 1.0).abs() < 1e-9);
        assert!((signed_volume(&difference(&a, &b)) - 7.0).abs() < 1e-9);
    }

    #[test]
    fn disjoint_boxes_leave_the_host_unchanged() {
        let a = cuboid([0.0; 3], [1.0; 3]);
        let b = cuboid([5.0; 3], [6.0; 3]);
        assert!((signed_volume(&difference(&a, &b)) - 1.0).abs() < 1e-9);
        assert!((signed_volume(&union(&a, &b)) - 2.0).abs() < 1e-9);
        assert!(signed_volume(&intersection(&a, &b)).abs() < 1e-9);
    }

    #[test]
    fn cutter_that_contains_the_host_leaves_nothing() {
        let a = cuboid([0.0; 3], [1.0; 3]);
        let b = cuboid([-1.0; 3], [2.0; 3]);
        assert!(signed_volume(&difference(&a, &b)).abs() < 1e-9);
    }

    #[test]
    fn coplanar_faces_are_handled() {
        // The cutter shares the host's top, bottom and side faces.
        let a = cuboid([0.0; 3], [2.0; 3]);
        let b = cuboid([0.0, 0.0, 0.0], [1.0, 1.0, 2.0]);
        assert!((signed_volume(&difference(&a, &b)) - 6.0).abs() < 1e-9);
        assert!((signed_volume(&union(&a, &b)) - 8.0).abs() < 1e-9);
        assert!((signed_volume(&intersection(&a, &b)) - 2.0).abs() < 1e-9);
    }

    /// Regular `n`-sided prism of radius `r`, from z = 0 to z = `h`, outward.
    fn prism(n: usize, r: f64, h: f64) -> Mesh {
        let mut vertices = Vec::new();
        for i in 0..n {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            vertices.push(Point3::new(r * a.cos(), r * a.sin(), 0.0));
        }
        for i in 0..n {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            vertices.push(Point3::new(r * a.cos(), r * a.sin(), h));
        }
        let mut triangles = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            // Outward sides, then the bottom (facing down) and top (facing up) caps.
            triangles.push([i, j, n + j]);
            triangles.push([i, n + j, n + i]);
        }
        for k in 1..n - 1 {
            triangles.push([0, k + 1, k]);
            triangles.push([n, n + k, n + k + 1]);
        }
        Mesh::new(vertices, triangles)
    }

    /// The mesh rotated by `angle` radians about the z axis through the origin.
    fn rotated_z(m: &Mesh, angle: f64) -> Mesh {
        let (c, s) = (angle.cos(), angle.sin());
        let vertices = m
            .vertices
            .iter()
            .map(|p| Point3::new(c * p.x - s * p.y, s * p.x + c * p.y, p.z))
            .collect();
        Mesh::new(vertices, m.triangles.clone())
    }

    #[test]
    fn prism_against_rotated_box_satisfies_the_volume_identities() {
        let a = prism(24, 1.0, 2.0);
        let b = rotated_z(&cuboid([0.2, -0.3, 0.5], [1.4, 0.4, 2.5]), 0.5);
        let (va, vb) = (signed_volume(&a), signed_volume(&b));
        let inter = signed_volume(&intersection(&a, &b));
        let diff = signed_volume(&difference(&a, &b));
        let uni = signed_volume(&union(&a, &b));
        assert!(inter > 0.0 && diff > 0.0, "inter {inter} diff {diff}");
        assert!(
            (diff + inter - va).abs() < 1e-6 * va,
            "A = (A-B) + (A&B): {diff} + {inter} vs {va}"
        );
        assert!(
            (uni - (va + vb - inter)).abs() < 1e-6 * uni,
            "A|B = A + B - (A&B): {uni}"
        );
    }

    #[test]
    fn a_prism_minus_a_box_through_its_middle_removes_the_box_volume() {
        // A box spanning the prism's full height and crossing its middle: the removed
        // volume is the box's cross-section inside the prism times the height.
        let a = prism(48, 1.0, 2.0);
        let b = cuboid([-2.0, -0.25, -1.0], [2.0, 0.25, 3.0]);
        let diff = signed_volume(&difference(&a, &b));
        let removed = signed_volume(&intersection(&a, &b));
        assert!((diff + removed - signed_volume(&a)).abs() < 1e-6);
        // The strip |y| <= 0.25 across a unit disk has area 0.98948; times height 2.
        assert!((removed - 2.0 * 0.98948).abs() < 2e-2, "removed {removed}");
    }

    #[test]
    fn volume_identities_hold_across_many_rotations() {
        // Sweep the rotation of the cutter so that cut faces land at many angles, and
        // check A = (A-B) + (A&B) and A|B = A + B - (A&B) each time.
        let a = prism(24, 1.0, 2.0);
        let base = cuboid([0.2, -0.3, 0.5], [1.4, 0.4, 2.5]);
        for k in 0..12 {
            let angle = 0.1 + 0.25 * k as f64;
            let b = rotated_z(&base, angle);
            let (va, vb) = (signed_volume(&a), signed_volume(&b));
            let inter = signed_volume(&intersection(&a, &b));
            let diff = signed_volume(&difference(&a, &b));
            let uni = signed_volume(&union(&a, &b));
            assert!(
                (diff + inter - va).abs() < 1e-6 * va,
                "angle {angle}: A = (A-B) + (A&B) gave {diff} + {inter} vs {va}"
            );
            assert!(
                (uni - (va + vb - inter)).abs() < 1e-6 * uni,
                "angle {angle}: A|B gave {uni}"
            );
        }
    }

    #[test]
    fn results_are_outward_facing() {
        let a = cuboid([0.0; 3], [2.0; 3]);
        let b = cuboid([1.0; 3], [3.0; 3]);
        // Signed volume is positive only if faces point outward.
        assert!(signed_volume(&difference(&a, &b)) > 0.0);
        assert!(signed_volume(&union(&a, &b)) > 0.0);
        assert!(signed_volume(&intersection(&a, &b)) > 0.0);
    }
}
