// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Exact boolean operations on axis-aligned boxes.
//!
//! A general solid boolean needs a full B-rep kernel. For axis-aligned boxes the
//! difference is simple and exact: the cut-away part of a box is at most six boxes.
//! This covers rectangular openings in walls and slabs, the common case in practice.
//! Anything that is not an axis-aligned box must be handled by the caller.

use crate::{BoundingBox, Mesh, Point3};

/// Tolerance for coordinate equality when testing whether a mesh is a box.
const BOX_TOL: f64 = 1e-9;

/// Whether two boxes overlap with positive extent on every axis.
fn overlaps(a: &BoundingBox, b: &BoundingBox) -> bool {
    let axis = |alo: f64, ahi: f64, blo: f64, bhi: f64| alo.max(blo) < ahi.min(bhi);
    axis(a.min.x, a.max.x, b.min.x, b.max.x)
        && axis(a.min.y, a.max.y, b.min.y, b.max.y)
        && axis(a.min.z, a.max.z, b.min.z, b.max.z)
}

/// Append the box `[min, max]` to `out` if it has positive volume.
fn push_box(out: &mut Vec<BoundingBox>, min: [f64; 3], max: [f64; 3]) {
    if max[0] > min[0] && max[1] > min[1] && max[2] > min[2] {
        out.push(BoundingBox::from_corners(
            Point3::new(min[0], min[1], min[2]),
            Point3::new(max[0], max[1], max[2]),
        ));
    }
}

/// The part of `a` not inside `b`, as disjoint boxes whose union is `a \ b`.
///
/// If the boxes do not overlap with positive volume, the result is `a` unchanged.
/// Otherwise the result holds at most six boxes: the slabs of `a` left and right of
/// `b` along x, then within that x range the parts below and above along y, then
/// within both x and y the parts below and above along z.
pub fn box_difference(a: &BoundingBox, b: &BoundingBox) -> Vec<BoundingBox> {
    if !overlaps(a, b) {
        return vec![*a];
    }
    let (xl, xh) = (a.min.x.max(b.min.x), a.max.x.min(b.max.x));
    let (yl, yh) = (a.min.y.max(b.min.y), a.max.y.min(b.max.y));
    let (zl, zh) = (a.min.z.max(b.min.z), a.max.z.min(b.max.z));
    let (amin, amax) = ([a.min.x, a.min.y, a.min.z], [a.max.x, a.max.y, a.max.z]);

    let mut out = Vec::new();
    // Left and right of the cutter, across the full depth and height of `a`.
    push_box(&mut out, amin, [xl, amax[1], amax[2]]);
    push_box(&mut out, [xh, amin[1], amin[2]], amax);
    // Within the cutter's x range: below and above it along y.
    push_box(&mut out, [xl, amin[1], amin[2]], [xh, yl, amax[2]]);
    push_box(&mut out, [xl, yh, amin[2]], [xh, amax[1], amax[2]]);
    // Within its x and y ranges: below and above it along z.
    push_box(&mut out, [xl, yl, amin[2]], [xh, yh, zl]);
    push_box(&mut out, [xl, yl, zh], [xh, yh, amax[2]]);
    out
}

/// The eight-corner, twelve-triangle outward mesh of a box.
pub fn box_mesh(b: &BoundingBox) -> Mesh {
    let mut vertices = Vec::with_capacity(8);
    for i in 0..8usize {
        let x = if i & 1 == 0 { b.min.x } else { b.max.x };
        let y = if i & 2 == 0 { b.min.y } else { b.max.y };
        let z = if i & 4 == 0 { b.min.z } else { b.max.z };
        vertices.push(Point3::new(x, y, z));
    }
    // Each face as a cyclic quad; corner index bit 0 = x, bit 1 = y, bit 2 = z.
    let quads = [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 3, 7, 5],
    ];
    let centre = [
        (b.min.x + b.max.x) / 2.0,
        (b.min.y + b.max.y) / 2.0,
        (b.min.z + b.max.z) / 2.0,
    ];
    let mut triangles = Vec::with_capacity(12);
    for [a, q1, q2, q3] in quads {
        let (pa, pb, pc) = (vertices[a], vertices[q1], vertices[q2]);
        let face_centre = [
            (pa.x + pb.x + pc.x + vertices[q3].x) / 4.0,
            (pa.y + pb.y + pc.y + vertices[q3].y) / 4.0,
            (pa.z + pb.z + pc.z + vertices[q3].z) / 4.0,
        ];
        let outward = [
            face_centre[0] - centre[0],
            face_centre[1] - centre[1],
            face_centre[2] - centre[2],
        ];
        // Normal of the first corner triangle, to compare with the outward direction.
        let (u, v) = (
            [pb.x - pa.x, pb.y - pa.y, pb.z - pa.z],
            [pc.x - pa.x, pc.y - pa.y, pc.z - pa.z],
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let dot = n[0] * outward[0] + n[1] * outward[1] + n[2] * outward[2];
        if dot >= 0.0 {
            triangles.push([a, q1, q2]);
            triangles.push([a, q2, q3]);
        } else {
            triangles.push([a, q2, q1]);
            triangles.push([a, q3, q2]);
        }
    }
    Mesh::new(vertices, triangles)
}

/// One mesh holding each box as a closed piece. An empty list gives an empty mesh.
pub fn boxes_mesh(boxes: &[BoundingBox]) -> Mesh {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for b in boxes {
        let piece = box_mesh(b);
        let offset = vertices.len();
        vertices.extend(piece.vertices);
        triangles.extend(
            piece
                .triangles
                .into_iter()
                .map(|[i, j, k]| [i + offset, j + offset, k + offset]),
        );
    }
    Mesh::new(vertices, triangles)
}

/// The box a mesh exactly fills, if it is an axis-aligned box.
///
/// Every vertex must sit on a corner of the mesh's bounds, and the mesh volume must
/// equal the bounds volume. The volume check rules out shapes such as tetrahedra,
/// whose vertices are also at corners.
pub fn as_box(mesh: &Mesh) -> Option<BoundingBox> {
    if mesh.vertices.is_empty() {
        return None;
    }
    let b = mesh.bounds();
    let on = |v: f64, lo: f64, hi: f64| (v - lo).abs() <= BOX_TOL || (v - hi).abs() <= BOX_TOL;
    let corners = mesh.vertices.iter().all(|p| {
        on(p.x, b.min.x, b.max.x) && on(p.y, b.min.y, b.max.y) && on(p.z, b.min.z, b.max.z)
    });
    if !corners {
        return None;
    }
    let (dx, dy, dz) = (b.max.x - b.min.x, b.max.y - b.min.y, b.max.z - b.min.z);
    let volume = dx * dy * dz;
    if (mesh.volume().cubic_meters() - volume).abs() > BOX_TOL * volume.max(1.0) {
        return None;
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(min: [f64; 3], max: [f64; 3]) -> BoundingBox {
        BoundingBox::from_corners(
            Point3::new(min[0], min[1], min[2]),
            Point3::new(max[0], max[1], max[2]),
        )
    }

    fn volume(boxes: &[BoundingBox]) -> f64 {
        boxes
            .iter()
            .map(|b| (b.max.x - b.min.x) * (b.max.y - b.min.y) * (b.max.z - b.min.z))
            .sum()
    }

    #[test]
    fn disjoint_boxes_leave_the_host_unchanged() {
        let a = bx([0.0; 3], [1.0; 3]);
        let b = bx([2.0; 3], [3.0; 3]);
        assert_eq!(box_difference(&a, &b), vec![a]);
    }

    #[test]
    fn touching_boxes_leave_the_host_unchanged() {
        let a = bx([0.0; 3], [1.0; 3]);
        let b = bx([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]);
        assert_eq!(box_difference(&a, &b), vec![a]);
    }

    #[test]
    fn interior_cut_leaves_a_shell_of_six_pieces_with_the_right_volume() {
        let a = bx([0.0; 3], [3.0; 3]);
        let b = bx([1.0; 3], [2.0; 3]);
        let pieces = box_difference(&a, &b);
        assert_eq!(pieces.len(), 6);
        assert!((volume(&pieces) - 26.0).abs() < 1e-9);
    }

    #[test]
    fn through_cut_removes_only_the_overlap() {
        // The opening spans the wall's full thickness, so only the slabs either side remain.
        let wall = bx([-1.0, -0.1, 0.0], [1.0, 0.1, 3.0]);
        let opening = bx([-0.25, -0.1, 1.0], [0.25, 0.1, 2.0]);
        let pieces = box_difference(&wall, &opening);
        assert!((volume(&pieces) - (2.0 * 0.2 * 3.0 - 0.5 * 0.2 * 1.0)).abs() < 1e-9);
        for p in &pieces {
            assert!(!overlaps(p, &opening));
        }
    }

    #[test]
    fn covering_cut_leaves_nothing() {
        let a = bx([0.0; 3], [1.0; 3]);
        let b = bx([-1.0; 3], [2.0; 3]);
        assert!(box_difference(&a, &b).is_empty());
    }

    #[test]
    fn box_mesh_is_outward_and_fills_its_box() {
        let b = bx([0.0; 3], [2.0, 3.0, 4.0]);
        let m = box_mesh(&b);
        assert_eq!(m.triangles.len(), 12);
        assert!((m.volume().cubic_meters() - 24.0).abs() < 1e-9);
        // Signed volume is positive only if every face points outward.
        let signed: f64 = m
            .iter_triangles()
            .map(|t| t.signed_volume_to_origin())
            .sum();
        assert!((signed - 24.0).abs() < 1e-9);
        assert_eq!(as_box(&m), Some(b));
    }

    #[test]
    fn as_box_refuses_a_tetrahedron_with_corner_vertices() {
        let m = Mesh::new(
            vec![
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(1.0, 0.0, 0.0),
                Point3::new(0.0, 1.0, 0.0),
                Point3::new(0.0, 0.0, 1.0),
            ],
            vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
        );
        assert_eq!(as_box(&m), None);
    }

    #[test]
    fn boxes_mesh_sums_the_pieces() {
        let pieces = box_difference(&bx([0.0; 3], [3.0; 3]), &bx([1.0; 3], [2.0; 3]));
        let m = boxes_mesh(&pieces);
        assert!((m.volume().cubic_meters() - 26.0).abs() < 1e-9);
        assert_eq!(boxes_mesh(&[]).triangles.len(), 0);
    }
}
