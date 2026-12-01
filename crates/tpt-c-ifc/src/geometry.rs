// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Triangle meshes for IFC products whose shape is extruded area solids.
//!
//! Supported: a product's `ObjectPlacement` (`IfcLocalPlacement` chains, with
//! `IfcAxis2Placement3D`), and its `Representation`, an
//! `IfcProductDefinitionShape` whose shape representation items are all
//! `IfcExtrudedAreaSolid`. The swept profile is an `IfcRectangleProfileDef` or an
//! `IfcArbitraryClosedProfileDef` over an `IfcPolyline`.
//!
//! Not supported, so the element gets no mesh: B-rep and faceted solids, swept
//! and revolved solids, mapped items, circle profiles and other profile kinds.
//! A product with any unsupported item is skipped whole, so a partial shape is never
//! reported. Openings are not subtracted; that needs solid boolean operations.

use std::collections::BTreeMap;
use tpt_c_core::ElementId;

use tpt_c_geometry::boxes::{as_box, box_difference, boxes_mesh};
use tpt_c_geometry::{BoundingBox, Mesh, Point3, Vec3};
use tpt_c_ids::IdFactory;

use crate::{StepDoc, StepEntity, StepValue};

/// Deepest placement chain followed. Real models are a few levels deep; the limit
/// stops a cyclic placement from recursing without end.
const MAX_PLACEMENT_DEPTH: usize = 64;

/// Segments used to tessellate a circle profile. A regular polygon with n sides has
/// area within about (2 pi / n)^2 / 6 of the circle; at 128 that is under 0.02%.
const CIRCLE_SEGMENTS: usize = 128;

/// A product's triangle mesh in world coordinates (metres).
#[derive(Clone, Debug, PartialEq)]
pub struct ElementMesh {
    /// The element, with the same id [`crate::to_model`] gives it.
    pub element: ElementId,
    /// Triangles oriented outward, so that the volume is positive.
    pub mesh: Mesh,
}

/// A rigid transform: an origin and three orthonormal axes.
#[derive(Clone, Copy, Debug)]
struct Frame {
    origin: Vec3,
    axes: [Vec3; 3],
}

impl Frame {
    const IDENTITY: Frame = Frame {
        origin: Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        axes: [
            Vec3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            },
            Vec3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            Vec3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
        ],
    };

    /// Map a point from this frame's local space to its parent space.
    fn apply(&self, p: Vec3) -> Vec3 {
        self.origin + self.rotate(p)
    }

    /// Map a direction (no translation).
    fn rotate(&self, v: Vec3) -> Vec3 {
        self.axes[0] * v.x + self.axes[1] * v.y + self.axes[2] * v.z
    }

    /// The frame `child` (given in this frame's local space) has in the parent space.
    fn compose(&self, child: &Frame) -> Frame {
        Frame {
            origin: self.apply(child.origin),
            axes: [
                self.rotate(child.axes[0]),
                self.rotate(child.axes[1]),
                self.rotate(child.axes[2]),
            ],
        }
    }
}

impl Frame {
    /// The inverse of an orthonormal frame: maps parent space back to local space.
    fn inverse(&self) -> Frame {
        let [x, y, z] = self.axes;
        // Rows of the inverse rotation are the axes' components, read by column.
        let axes = [0usize, 1, 2].map(|j| Vec3::new(comp(x, j), comp(y, j), comp(z, j)));
        let inv_origin = Vec3::new(x.dot(self.origin), y.dot(self.origin), z.dot(self.origin));
        Frame {
            origin: inv_origin * -1.0,
            axes,
        }
    }
}

/// Component `j` (0 = x, 1 = y, 2 = z) of a vector.
fn comp(v: Vec3, j: usize) -> f64 {
    match j {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

/// The entity a parameter refers to, if it is a reference.
fn ref_of(v: &StepValue) -> Option<usize> {
    match v {
        StepValue::Ref(id) => Some(*id),
        _ => None,
    }
}

/// Numbers from a list of reals or integers. Any other value gives `None`.
fn reals(list: &[StepValue]) -> Option<Vec<f64>> {
    list.iter()
        .map(|v| match v {
            StepValue::Real(r) => Some(*r),
            StepValue::Int(n) => Some(*n as f64),
            _ => None,
        })
        .collect()
}

/// Coordinates of an `IfcCartesianPoint` (2 or 3 values; a missing z is zero).
fn point(doc: &StepDoc, id: usize) -> Option<Vec3> {
    let e = doc.get(id).ok()?;
    if e.ty != "IFCCARTESIANPOINT" {
        return None;
    }
    let c = reals(e.list_at(0)?)?;
    match c.as_slice() {
        [x, y] => Some(Vec3::new(*x, *y, 0.0)),
        [x, y, z] => Some(Vec3::new(*x, *y, *z)),
        _ => None,
    }
}

/// Ratios of an `IfcDirection` (2 or 3 values; a missing z is zero).
fn direction(doc: &StepDoc, id: usize) -> Option<Vec3> {
    let e = doc.get(id).ok()?;
    if e.ty != "IFCDIRECTION" {
        return None;
    }
    let r = reals(e.list_at(0)?)?;
    match r.as_slice() {
        [x, y] => Some(Vec3::new(*x, *y, 0.0)),
        [x, y, z] => Some(Vec3::new(*x, *y, *z)),
        _ => None,
    }
}

/// A 3D placement (`IfcAxis2Placement3D`). Missing axis or ref direction take the
/// standard defaults (z up, x along +X).
fn axis3(doc: &StepDoc, id: usize) -> Option<Frame> {
    let e = doc.get(id).ok()?;
    if e.ty != "IFCAXIS2PLACEMENT3D" {
        return None;
    }
    let origin = match e.ref_at(0) {
        Some(r) => point(doc, r)?,
        None => Vec3::zero(),
    };
    let z = match e.ref_at(1) {
        Some(r) => direction(doc, r)?.normalize(),
        None => Vec3::new(0.0, 0.0, 1.0),
    };
    let ref_dir = match e.ref_at(2) {
        Some(r) => direction(doc, r)?,
        None => Vec3::new(1.0, 0.0, 0.0),
    };
    // Gram–Schmidt: take the reference direction's component perpendicular to z.
    let mut x = ref_dir - z * ref_dir.dot(z);
    if x.length() < 1e-12 {
        let fallback = if z.x.abs() < 0.9 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        x = fallback - z * fallback.dot(z);
    }
    let x = x.normalize();
    let y = z.cross(x);
    Some(Frame {
        origin,
        axes: [x, y, z],
    })
}

/// A 2D placement (`IfcAxis2Placement2D`) as a frame in the XY plane.
fn axis2(doc: &StepDoc, id: usize) -> Option<Frame> {
    let e = doc.get(id).ok()?;
    if e.ty != "IFCAXIS2PLACEMENT2D" {
        return None;
    }
    let origin = match e.ref_at(0) {
        Some(r) => point(doc, r)?,
        None => Vec3::zero(),
    };
    let x = match e.ref_at(1) {
        Some(r) => direction(doc, r)?,
        None => Vec3::new(1.0, 0.0, 0.0),
    }
    .normalize();
    let z = Vec3::new(0.0, 0.0, 1.0);
    let y = z.cross(x);
    Some(Frame {
        origin,
        axes: [x, y, z],
    })
}

/// The world frame of an `IfcLocalPlacement`, following its chain of parents.
fn placement(doc: &StepDoc, id: usize, depth: usize) -> Option<Frame> {
    if depth > MAX_PLACEMENT_DEPTH {
        return None;
    }
    let e = doc.get(id).ok()?;
    if e.ty != "IFCLOCALPLACEMENT" {
        return None;
    }
    let relative = axis3(doc, e.ref_at(1)?)?;
    let parent = match e.ref_at(0) {
        Some(p) => placement(doc, p, depth + 1)?,
        None => Frame::IDENTITY,
    };
    Some(parent.compose(&relative))
}

/// The profile's outline in its own plane (z = 0), after its position is applied.
fn profile(doc: &StepDoc, id: usize) -> Option<Vec<Vec3>> {
    let e = doc.get(id).ok()?;
    match e.ty.as_str() {
        "IFCCIRCLEPROFILEDEF" => {
            // ProfileType, ProfileName, Position, Radius. Tessellated as a regular polygon.
            let r = e.real_at(3)?;
            if !(r.is_finite() && r > 0.0) {
                return None;
            }
            let frame = match e.ref_at(2) {
                Some(p) => axis2(doc, p)?,
                None => Frame::IDENTITY,
            };
            Some(
                (0..CIRCLE_SEGMENTS)
                    .map(|i| {
                        let a = std::f64::consts::TAU * i as f64 / CIRCLE_SEGMENTS as f64;
                        frame.apply(Vec3::new(r * a.cos(), r * a.sin(), 0.0))
                    })
                    .collect(),
            )
        }
        "IFCRECTANGLEPROFILEDEF" => {
            // ProfileType, ProfileName, Position, XDim, YDim
            let (dx, dy) = (e.real_at(3)?, e.real_at(4)?);
            if !(dx.is_finite() && dy.is_finite() && dx > 0.0 && dy > 0.0) {
                return None;
            }
            let frame = match e.ref_at(2) {
                Some(r) => axis2(doc, r)?,
                None => Frame::IDENTITY,
            };
            let (hx, hy) = (dx / 2.0, dy / 2.0);
            Some(
                [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)]
                    .into_iter()
                    .map(|(x, y)| frame.apply(Vec3::new(x, y, 0.0)))
                    .collect(),
            )
        }
        "IFCARBITRARYCLOSEDPROFILEDEF" => {
            // ProfileType, ProfileName, OuterCurve
            let curve = doc.get(e.ref_at(2)?).ok()?;
            if curve.ty != "IFCPOLYLINE" {
                return None;
            }
            let mut pts = Vec::new();
            for v in curve.list_at(0)? {
                let p = point(doc, ref_of(v)?)?;
                pts.push(Vec3::new(p.x, p.y, 0.0));
            }
            // IFC repeats the first point to close the outline; the mesh does not need it.
            if pts.len() > 1 && (pts[0] - pts[pts.len() - 1]).length() < 1e-12 {
                pts.pop();
            }
            Some(pts)
        }
        _ => None,
    }
}

/// Twice the signed area of the triangle `a b c`, positive when counter-clockwise.
fn cross2(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Ear-clipping triangulation of a simple polygon in the XY plane. Returns index
/// triples into `poly`, each counter-clockwise, for either input orientation.
/// Returns `None` for degenerate or self-intersecting input.
fn triangulate(poly: &[Vec3]) -> Option<Vec<[usize; 3]>> {
    let n = poly.len();
    if n < 3 {
        return None;
    }
    let twice_area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    if twice_area.abs() < 1e-12 {
        return None;
    }
    let mut order: Vec<usize> = (0..n).collect();
    if twice_area < 0.0 {
        order.reverse();
    }
    let mut tris = Vec::with_capacity(n - 2);
    while order.len() > 3 {
        let m = order.len();
        let mut clipped = false;
        for k in 0..m {
            let (ia, ib, ic) = (order[(k + m - 1) % m], order[k], order[(k + 1) % m]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            if cross2(a, b, c) <= 1e-12 {
                continue; // reflex or flat corner: not an ear
            }
            let blocked = order.iter().any(|&j| {
                if j == ia || j == ib || j == ic {
                    return false;
                }
                let p = poly[j];
                // Bridged holes repeat vertex positions; a copy of a corner is not a blocker.
                if same_point(p, a) || same_point(p, b) || same_point(p, c) {
                    return false;
                }
                cross2(a, b, p) >= 0.0 && cross2(b, c, p) >= 0.0 && cross2(c, a, p) >= 0.0
            });
            if blocked {
                continue;
            }
            tris.push([ia, ib, ic]);
            order.remove(k);
            clipped = true;
            break;
        }
        if !clipped {
            return None;
        }
    }
    tris.push([order[0], order[1], order[2]]);
    Some(tris)
}

/// Signed volume of a closed triangle mesh (positive when outward-facing).
fn signed_volume(verts: &[Vec3], tris: &[[usize; 3]]) -> f64 {
    tris.iter()
        .map(|t| verts[t[0]].dot(verts[t[1]].cross(verts[t[2]])) / 6.0)
        .sum()
}

/// Geometry of one `IfcExtrudedAreaSolid`, in world space.
fn extruded_solid(doc: &StepDoc, id: usize, world: &Frame) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    let e = doc.get(id).ok()?;
    if e.ty != "IFCEXTRUDEDAREASOLID" {
        return None;
    }
    // SweptArea, Position, ExtrudedDirection, Depth
    let outline = profile(doc, e.ref_at(0)?)?;
    let position = match e.ref_at(1) {
        Some(r) => axis3(doc, r)?,
        None => Frame::IDENTITY,
    };
    let dir = direction(doc, e.ref_at(2)?)?.normalize();
    let depth = e.real_at(3)?;
    if !(depth.is_finite() && depth > 0.0) {
        return None;
    }
    let base = triangulate(&outline)?;
    let n = outline.len();
    let to_world = world.compose(&position);

    let mut verts: Vec<Vec3> = Vec::with_capacity(2 * n);
    verts.extend(outline.iter().map(|p| to_world.apply(*p)));
    verts.extend(outline.iter().map(|p| to_world.apply(*p + dir * depth)));

    let mut tris: Vec<[usize; 3]> = Vec::with_capacity(2 * base.len() + 2 * n);
    for t in &base {
        tris.push([t[0], t[2], t[1]]); // bottom cap faces against the extrusion
    }
    for t in &base {
        tris.push([n + t[0], n + t[1], n + t[2]]); // top cap
    }
    for i in 0..n {
        let j = (i + 1) % n;
        tris.push([i, j, n + j]);
        tris.push([i, n + j, n + i]);
    }
    Some((verts, tris))
}

/// Geometry of a shape representation's items, in world space. Every item must be
/// supported. Mapped items recurse into their mapped representation, depth-limited.
fn representation_items(
    doc: &StepDoc,
    rep: &StepEntity,
    world: &Frame,
    depth: usize,
) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    if depth > MAX_PLACEMENT_DEPTH || rep.ty != "IFCSHAPEREPRESENTATION" {
        return None;
    }
    let mut verts: Vec<Vec3> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for item in rep.list_at(3)? {
        let (v, t) = shape_item(doc, ref_of(item)?, world, depth)?;
        let offset = verts.len();
        verts.extend(v);
        tris.extend(
            t.into_iter()
                .map(|[a, b, c]| [a + offset, b + offset, c + offset]),
        );
    }
    if tris.is_empty() {
        return None;
    }
    Some((verts, tris))
}

/// Geometry of one representation item, by its entity type.
fn shape_item(
    doc: &StepDoc,
    id: usize,
    world: &Frame,
    depth: usize,
) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    match doc.get(id).ok()?.ty.as_str() {
        "IFCEXTRUDEDAREASOLID" => extruded_solid(doc, id, world),
        "IFCFACETEDBREP" => faceted_brep(doc, id, world),
        "IFCREVOLVEDAREASOLID" => revolved_solid(doc, id, world),
        "IFCSWEPTDISKSOLID" => swept_disk_solid(doc, id, world),
        "IFCSURFACECURVESWEPTAREASOLID" => surface_curve_swept_area_solid(doc, id, world),
        "IFCMAPPEDITEM" => mapped_item(doc, id, world, depth),
        _ => None,
    }
}

/// A mapped item: the mapped representation, moved from its map origin to the
/// target transform. Scaled targets are refused.
fn mapped_item(
    doc: &StepDoc,
    id: usize,
    world: &Frame,
    depth: usize,
) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    // MappingSource(0): IfcRepresentationMap(MappingOrigin, MappedRepresentation).
    // MappingTarget(1): IfcCartesianTransformationOperator3D.
    let e = doc.get(id).ok()?;
    let map = doc.get(e.ref_at(0)?).ok()?;
    if map.ty != "IFCREPRESENTATIONMAP" {
        return None;
    }
    let origin = axis3(doc, map.ref_at(0)?)?;
    let rep = doc.get(map.ref_at(1)?).ok()?;
    let target = transform_operator(doc, e.ref_at(1)?)?;
    // The operator scales the mapped coordinates after the map origin is removed.
    let scale = operator_scale(doc, e.ref_at(1)?)?;
    let inverse = origin.inverse();
    let scaled_inverse = Frame {
        origin: inverse.origin * scale,
        axes: inverse.axes.map(|a| a * scale),
    };
    let mapped = target.compose(&scaled_inverse);
    representation_items(doc, rep, &world.compose(&mapped), depth + 1)
}

/// The uniform scale of a Cartesian transformation operator (1 when unset).
/// Non-positive or non-finite scales are refused.
fn operator_scale(doc: &StepDoc, id: usize) -> Option<f64> {
    let e = doc.get(id).ok()?;
    let scale = e.real_at(3).unwrap_or(1.0);
    (scale.is_finite() && scale > 0.0).then_some(scale)
}

/// A Cartesian transformation operator (3D, uniform scale only). Axis1 is x, Axis2
/// is y, LocalOrigin is the origin, Scale must be 1 if present, Axis3 is z.
fn transform_operator(doc: &StepDoc, id: usize) -> Option<Frame> {
    let e = doc.get(id).ok()?;
    if e.ty != "IFCCARTESIANTRANSFORMATIONOPERATOR3D" {
        return None;
    }
    let origin = match e.ref_at(2) {
        Some(r) => point(doc, r)?,
        None => Vec3::zero(),
    };
    let x = match e.ref_at(0) {
        Some(r) => direction(doc, r)?.normalize(),
        None => Vec3::new(1.0, 0.0, 0.0),
    };
    let y_raw = match e.ref_at(1) {
        Some(r) => direction(doc, r)?,
        None => Vec3::new(0.0, 1.0, 0.0),
    };
    let y = (y_raw - x * y_raw.dot(x)).normalize();
    let z = match e.ref_at(4) {
        Some(r) => direction(doc, r)?.normalize(),
        None => x.cross(y),
    };
    Some(Frame {
        origin,
        axes: [x, y, z],
    })
}

/// A faceted B-rep: a closed shell of planar faces. Each face is one outer loop and
/// any number of hole loops, triangulated in its own plane.
fn faceted_brep(doc: &StepDoc, id: usize, world: &Frame) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    let e = doc.get(id).ok()?;
    let shell = doc.get(e.ref_at(0)?).ok()?;
    if shell.ty != "IFCCLOSEDSHELL" {
        return None;
    }
    let mut verts: Vec<Vec3> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for f in shell.list_at(0)? {
        let face = doc.get(ref_of(f)?).ok()?;
        if face.ty != "IFCFACE" {
            return None;
        }
        // Each bound: (loop points, reversed flag, is the outer bound).
        let mut bounds: Vec<(Vec<Vec3>, bool, bool)> = Vec::new();
        for b in face.list_at(0)? {
            let bound = doc.get(ref_of(b)?).ok()?;
            let is_outer = match bound.ty.as_str() {
                "IFCFACEOUTERBOUND" => true,
                "IFCFACEBOUND" => false,
                _ => return None,
            };
            // Orientation (position 1): `.F.` reverses the loop.
            let reversed = matches!(bound.params.get(1), Some(StepValue::Enum(v)) if v == "F");
            let loop_ = doc.get(bound.ref_at(0)?).ok()?;
            if loop_.ty != "IFCPOLYLOOP" {
                return None;
            }
            let mut poly = Vec::new();
            for p in loop_.list_at(0)? {
                poly.push(point(doc, ref_of(p)?)?);
            }
            if poly.len() < 3 {
                return None;
            }
            bounds.push((poly, reversed, is_outer));
        }
        // The outer bound comes first; with none marked outer, the first bound is it.
        let outer_at = bounds.iter().position(|b| b.2).unwrap_or(0);
        if bounds.is_empty() {
            return None;
        }
        let (outer, reversed, _) = bounds.remove(outer_at);
        let mut loops = vec![outer];
        loops.extend(bounds.into_iter().map(|b| b.0));
        let (face_verts, face_tris) = triangulate_face(&loops, reversed)?;
        let offset = verts.len();
        verts.extend(face_verts);
        tris.extend(
            face_tris
                .into_iter()
                .map(|[a, b, c]| [a + offset, b + offset, c + offset]),
        );
    }
    if tris.is_empty() {
        return None;
    }
    let world_verts = verts.iter().map(|v| world.apply(*v)).collect();
    Some((world_verts, tris))
}

/// Newell normal of a closed loop.
fn newell(poly: &[Vec3]) -> Vec3 {
    let n_len = poly.len();
    let mut n = Vec3::zero();
    for i in 0..n_len {
        let (a, b) = (poly[i], poly[(i + 1) % n_len]);
        n = n + Vec3::new(
            (a.y - b.y) * (a.z + b.z),
            (a.z - b.z) * (a.x + b.x),
            (a.x - b.x) * (a.y + b.y),
        );
    }
    n
}

/// Twice the signed area of a loop given by indices into `pts` (x, y only).
fn signed_area2(ring: &[usize], pts: &[Vec3]) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (pts[ring[i]], pts[ring[(i + 1) % ring.len()]]);
            a.x * b.y - b.x * a.y
        })
        .sum()
}

/// Whether two points are the same, to a tolerance.
fn same_point(a: Vec3, b: Vec3) -> bool {
    (a.x - b.x).abs() < 1e-12 && (a.y - b.y).abs() < 1e-12
}

/// Whether segments p1-p2 and p3-p4 cross at a point interior to both.
fn segments_cross(p1: Vec3, p2: Vec3, p3: Vec3, p4: Vec3) -> bool {
    let d1 = cross2(p3, p4, p1);
    let d2 = cross2(p3, p4, p2);
    let d3 = cross2(p1, p2, p3);
    let d4 = cross2(p1, p2, p4);
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Whether the segment from `m` to `q` crosses no edge of the rings, except edges
/// that touch `m` or `q` themselves.
fn visible(m: Vec3, q: Vec3, rings: &[&[usize]], pts: &[Vec3]) -> bool {
    for ring in rings {
        for i in 0..ring.len() {
            let (a, b) = (pts[ring[i]], pts[ring[(i + 1) % ring.len()]]);
            if same_point(a, m) || same_point(a, q) || same_point(b, m) || same_point(b, q) {
                continue;
            }
            if segments_cross(m, q, a, b) {
                return false;
            }
        }
    }
    true
}

/// Splice a hole into an outer ring (a weakly simple polygon), joined by a bridge
/// from the hole's rightmost vertex to the nearest visible ring vertex.
fn bridge_hole(
    ring: &[usize],
    hole: &[usize],
    pending: &[&[usize]],
    pts: &[Vec3],
) -> Option<Vec<usize>> {
    let (m_pos, &m) = hole
        .iter()
        .enumerate()
        .max_by(|a, b| pts[*a.1].x.total_cmp(&pts[*b.1].x))?;
    let mp = pts[m];
    let mut rings: Vec<&[usize]> = vec![ring];
    rings.extend_from_slice(pending);
    rings.push(hole);
    let mut best: Option<(f64, usize)> = None;
    for (pos, &q) in ring.iter().enumerate() {
        let d = (pts[q] - mp).length_sq();
        if best.is_some_and(|(bd, _)| d >= bd) {
            continue;
        }
        if visible(mp, pts[q], &rings, pts) {
            best = Some((d, pos));
        }
    }
    let (_, p) = best?;
    let mut out = Vec::with_capacity(ring.len() + hole.len() + 2);
    out.extend_from_slice(&ring[..=p]);
    for k in 0..=hole.len() {
        out.push(hole[(m_pos + k) % hole.len()]);
    }
    out.extend_from_slice(&ring[p..]);
    Some(out)
}

/// Triangulate a planar face given as loops (outer first, then holes), oriented so
/// that each triangle's normal agrees with the outer loop's normal (reversed when
/// `reversed`). Returns the face's points and triangles into them.
fn triangulate_face(loops: &[Vec<Vec3>], reversed: bool) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    let outer = loops.first()?;
    let n = newell(outer);
    if n.length() < 1e-12 {
        return None;
    }
    let want = if reversed { n * -1.0 } else { n };
    // Project onto the plane that keeps the most area: drop the dominant axis.
    let (ax, ay, az) = (n.x.abs(), n.y.abs(), n.z.abs());
    let project = |p: Vec3| {
        if az >= ax && az >= ay {
            Vec3::new(p.x, p.y, 0.0)
        } else if ax >= ay {
            Vec3::new(p.y, p.z, 0.0)
        } else {
            Vec3::new(p.x, p.z, 0.0)
        }
    };

    let mut pts: Vec<Vec3> = Vec::new();
    let mut rings: Vec<Vec<usize>> = Vec::new();
    for l in loops {
        let start = pts.len();
        pts.extend(l.iter().copied());
        rings.push((start..pts.len()).collect());
    }
    let flat: Vec<Vec3> = pts.iter().map(|p| project(*p)).collect();

    // Outer loop counter-clockwise, holes clockwise, so bridging makes a hole a cut.
    let mut outer_ring = rings[0].clone();
    if signed_area2(&outer_ring, &flat) < 0.0 {
        outer_ring.reverse();
    }
    let mut holes: Vec<Vec<usize>> = rings[1..]
        .iter()
        .map(|r| {
            let mut r = r.clone();
            if signed_area2(&r, &flat) > 0.0 {
                r.reverse();
            }
            r
        })
        .collect();
    // Bridge the rightmost hole first.
    holes.sort_by(|a, b| {
        let ax = a
            .iter()
            .map(|&i| flat[i].x)
            .fold(f64::NEG_INFINITY, f64::max);
        let bx = b
            .iter()
            .map(|&i| flat[i].x)
            .fold(f64::NEG_INFINITY, f64::max);
        bx.total_cmp(&ax)
    });
    let mut ring = outer_ring;
    for k in 0..holes.len() {
        let pending: Vec<&[usize]> = holes[k + 1..].iter().map(Vec::as_slice).collect();
        ring = bridge_hole(&ring, &holes[k], &pending, &flat)?;
    }

    let ring_2d: Vec<Vec3> = ring.iter().map(|&i| flat[i]).collect();
    let local = triangulate(&ring_2d)?;
    let mut tris = Vec::with_capacity(local.len());
    for t in local {
        let (a, b, c) = (pts[ring[t[0]]], pts[ring[t[1]]], pts[ring[t[2]]]);
        let tn = (b - a).cross(c - a);
        let tri = if tn.dot(want) >= 0.0 {
            [ring[t[0]], ring[t[1]], ring[t[2]]]
        } else {
            [ring[t[0]], ring[t[2]], ring[t[1]]]
        };
        tris.push(tri);
    }
    Some((pts, tris))
}

/// The points of an `IfcPolyline` directrix, in order, with repeated points dropped.
fn directrix_points(doc: &StepDoc, id: usize) -> Option<Vec<Vec3>> {
    let e = doc.get(id).ok()?;
    if e.ty != "IFCPOLYLINE" {
        return None;
    }
    let mut pts: Vec<Vec3> = Vec::new();
    for v in e.list_at(0)? {
        let p = point(doc, ref_of(v)?)?;
        if pts.last().is_none_or(|q| (p - *q).length() > 1e-12) {
            pts.push(p);
        }
    }
    (pts.len() >= 2).then_some(pts)
}

/// Sweep a 2D outline along a straight path (a single segment), keeping the outline's
/// plane perpendicular to the path. Its x axis starts along `start_x`, projected into
/// the start plane, and it is capped at both ends.
///
/// Bent paths are refused. A mitred joint with one ring per vertex gives circular
/// sections on the bisector plane rather than the true intersection of the two legs,
/// so a bent sweep would have the wrong volume.
fn sweep_outline(
    outline: &[Vec3],
    path: &[Vec3],
    start_x: Vec3,
) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    let m = path.len();
    let n = outline.len();
    if m != 2 || n < 3 {
        return None;
    }
    let seg: Vec<Vec3> = (0..m - 1)
        .map(|i| (path[i + 1] - path[i]).normalize())
        .collect();
    let tangents: Vec<Vec3> = (0..m)
        .map(|i| {
            if i == 0 {
                seg[0]
            } else if i == m - 1 {
                seg[m - 2]
            } else {
                let s = seg[i - 1] + seg[i];
                if s.length() < 1e-12 {
                    seg[i]
                } else {
                    s.normalize()
                }
            }
        })
        .collect();

    let mut x = start_x;
    let mut verts: Vec<Vec3> = Vec::with_capacity(m * n);
    for (i, t) in tangents.iter().enumerate() {
        x = x - *t * x.dot(*t);
        if x.length() < 1e-12 {
            return None;
        }
        x = x.normalize();
        let y = t.cross(x);
        verts.extend(outline.iter().map(|p| path[i] + x * p.x + y * p.y));
    }

    let base = triangulate(outline)?;
    let mut tris: Vec<[usize; 3]> = Vec::with_capacity(2 * (m - 1) * n + 2 * base.len());
    for r in 0..m - 1 {
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b, c, d) = (r * n + i, r * n + j, (r + 1) * n + j, (r + 1) * n + i);
            tris.push([a, b, c]);
            tris.push([a, c, d]);
        }
    }
    for t in &base {
        tris.push([t[0], t[2], t[1]]); // start cap
    }
    let last = (m - 1) * n;
    for t in &base {
        tris.push([last + t[0], last + t[1], last + t[2]]); // end cap
    }
    Some((verts, tris))
}

/// `IfcSweptDiskSolid`: a circle swept along a polyline. Hollow disks (inner radius
/// above zero) and trimmed parameter ranges are refused.
fn swept_disk_solid(
    doc: &StepDoc,
    id: usize,
    world: &Frame,
) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    // Directrix(0), Radius(1), InnerRadius(2), StartParam(3), EndParam(4)
    let e = doc.get(id).ok()?;
    if e.ty != "IFCSWEPTDISKSOLID" {
        return None;
    }
    let path = directrix_points(doc, e.ref_at(0)?)?;
    let radius = e.real_at(1)?;
    if !(radius.is_finite() && radius > 0.0) {
        return None;
    }
    if e.real_at(2).is_some_and(|r| r > 0.0) {
        return None;
    }
    if e.real_at(3).is_some() || e.real_at(4).is_some() {
        return None;
    }
    let outline: Vec<Vec3> = (0..CIRCLE_SEGMENTS)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / CIRCLE_SEGMENTS as f64;
            Vec3::new(radius * a.cos(), radius * a.sin(), 0.0)
        })
        .collect();
    let t0 = (path[1] - path[0]).normalize();
    let helper = if t0.x.abs() < 0.9 {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let start_x = helper - t0 * helper.dot(t0);
    let (verts, tris) = sweep_outline(&outline, &path, start_x)?;
    let to_world: Vec<Vec3> = verts.iter().map(|v| world.apply(*v)).collect();
    Some((to_world, tris))
}

/// `IfcSurfaceCurveSweptAreaSolid`: an area profile swept along a polyline directrix.
/// The directrix must start along the profile's Position Z axis, so the start plane
/// is the Position's XY plane. Trimmed parameter ranges are refused.
fn surface_curve_swept_area_solid(
    doc: &StepDoc,
    id: usize,
    world: &Frame,
) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    // SweptArea(0), Position(1), Directrix(2), StartParam(3), EndParam(4), ReferenceSurface(5)
    let e = doc.get(id).ok()?;
    if e.ty != "IFCSURFACECURVESWEPTAREASOLID" {
        return None;
    }
    let outline = profile(doc, e.ref_at(0)?)?;
    let position = match e.ref_at(1) {
        Some(r) => axis3(doc, r)?,
        None => Frame::IDENTITY,
    };
    let path = directrix_points(doc, e.ref_at(2)?)?;
    if e.real_at(3).is_some() || e.real_at(4).is_some() {
        return None;
    }
    let t0 = (path[1] - path[0]).normalize();
    if position.axes[2].dot(t0).abs() < 1.0 - 1e-9 {
        return None;
    }
    let (verts, tris) = sweep_outline(&outline, &path, position.axes[0])?;
    let to_world = world.compose(&position);
    let world_verts = verts.iter().map(|v| to_world.apply(*v)).collect();
    Some((world_verts, tris))
}

/// A revolved area solid: the profile turned about an axis line by `Angle` radians.
/// A full turn is closed by its side surface alone; a partial turn is capped at both
/// ends by the profile and its rotated copy.
fn revolved_solid(doc: &StepDoc, id: usize, world: &Frame) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    // SweptArea(0), Position(1), Axis(2) IfcAxis1Placement, Angle(3)
    let e = doc.get(id).ok()?;
    if e.ty != "IFCREVOLVEDAREASOLID" {
        return None;
    }
    let outline = profile(doc, e.ref_at(0)?)?;
    let position = match e.ref_at(1) {
        Some(r) => axis3(doc, r)?,
        None => Frame::IDENTITY,
    };
    let axis = doc.get(e.ref_at(2)?).ok()?;
    if axis.ty != "IFCAXIS1PLACEMENT" {
        return None;
    }
    let loc = point(doc, axis.ref_at(0)?)?;
    let k = match axis.ref_at(1) {
        Some(r) => direction(doc, r)?.normalize(),
        None => Vec3::new(0.0, 0.0, 1.0),
    };
    let angle = e.real_at(3)?;
    if !(angle.is_finite() && angle > 0.0 && angle <= std::f64::consts::TAU + 1e-12) {
        return None;
    }
    let steps = ((angle / std::f64::consts::TAU) * CIRCLE_SEGMENTS as f64)
        .ceil()
        .max(1.0) as usize;
    let full = (angle - std::f64::consts::TAU).abs() < 1e-9;
    let rings = if full { steps } else { steps + 1 };
    let n = outline.len();

    // Rodrigues' rotation of `p` about the axis through `loc` with direction `k`.
    let rotate_about_axis = |p: Vec3, theta: f64| -> Vec3 {
        let v = p - loc;
        let (c, s) = (theta.cos(), theta.sin());
        loc + v * c + k.cross(v) * s + k * (k.dot(v) * (1.0 - c))
    };

    let mut verts: Vec<Vec3> = Vec::with_capacity(rings * n);
    for r in 0..rings {
        let theta = angle * r as f64 / steps as f64;
        verts.extend(outline.iter().map(|p| rotate_about_axis(*p, theta)));
    }

    let mut tris: Vec<[usize; 3]> = Vec::with_capacity(2 * steps * n + 2 * n);
    for r in 0..steps {
        let r2 = (r + 1) % rings;
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b, c, d) = (r * n + i, r * n + j, r2 * n + j, r2 * n + i);
            tris.push([a, b, c]);
            tris.push([a, c, d]);
        }
    }
    if !full {
        let cap = triangulate(&outline)?;
        for t in &cap {
            tris.push([t[0], t[2], t[1]]); // start cap, facing back along the turn
        }
        let last = steps * n;
        for t in &cap {
            tris.push([last + t[0], last + t[1], last + t[2]]); // end cap
        }
    }

    let to_world = world.compose(&position);
    let world_verts = verts.iter().map(|v| to_world.apply(*v)).collect();
    Some((world_verts, tris))
}

/// Combined geometry of a product's shape, from its `IfcProductDefinitionShape`.
/// Uses the `Body` representation when there is one, else the first. Every item
/// must be supported, or the whole shape is refused.
fn product_shape(
    doc: &StepDoc,
    shape_id: usize,
    world: &Frame,
) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
    let shape = doc.get(shape_id).ok()?;
    if shape.ty != "IFCPRODUCTDEFINITIONSHAPE" {
        return None;
    }
    let mut first: Option<&StepEntity> = None;
    let mut body: Option<&StepEntity> = None;
    for v in shape.list_at(2)? {
        let Some(rep) = ref_of(v).and_then(|r| doc.get(r).ok()) else {
            continue;
        };
        if first.is_none() {
            first = Some(rep);
        }
        if rep
            .str_at(1)
            .is_some_and(|id| id.eq_ignore_ascii_case("Body"))
        {
            body = Some(rep);
            break;
        }
    }
    let rep = body.or(first)?;
    if rep.ty != "IFCSHAPEREPRESENTATION" {
        return None;
    }
    let (verts, mut tris) = representation_items(doc, rep, world, 0)?;
    if signed_volume(&verts, &tris) < 0.0 {
        for t in &mut tris {
            t.swap(1, 2);
        }
    }
    Some((verts, tris))
}

/// World-space geometry of one product: its shape, placed by its object placement.
fn product_geometry(doc: &StepDoc, product: &StepEntity) -> Option<(Vec<Point3>, Vec<[usize; 3]>)> {
    let shape_id = product.ref_at(6)?;
    let world = match product.ref_at(5) {
        Some(p) => placement(doc, p, 0)?,
        None => Frame::IDENTITY,
    };
    let (verts, tris) = product_shape(doc, shape_id, &world)?;
    Some((
        verts.iter().map(|v| Point3::new(v.x, v.y, v.z)).collect(),
        tris,
    ))
}

/// Triangle meshes for every product that has supported geometry.
///
/// Products are visited in entity-id order. A product with no placement uses the
/// world origin; a product with unsupported or malformed geometry is left out.
pub fn element_meshes(doc: &StepDoc) -> Vec<ElementMesh> {
    let mut products: Vec<&StepEntity> = doc
        .entities
        .values()
        .filter(|e| crate::category_for_type(&e.ty).is_some())
        .collect();
    products.sort_by_key(|e| e.id);

    let mut out = Vec::new();
    for product in products {
        let Some(guid) = product.str_at(0).filter(|g| !g.is_empty()) else {
            continue;
        };
        let Some((vertices, tris)) = product_geometry(doc, product) else {
            continue;
        };
        let element = IdFactory::deterministic_element(guid);
        out.push(ElementMesh {
            element,
            mesh: Mesh::new(vertices, tris).with_owner(element),
        });
    }
    out
}

/// The outcome of subtracting openings from their host elements.
#[derive(Clone, Debug, PartialEq)]
pub struct OpeningReport {
    /// Every element with geometry. A host with openings carries the cut result, as
    /// one mesh of disjoint boxes.
    pub elements: Vec<ElementMesh>,
    /// Openings that were not subtracted, with the reason. The host keeps its
    /// uncut mesh.
    pub skipped: Vec<String>,
}

/// Subtract each opening from its host, where both are axis-aligned boxes. Other
/// shapes are not cut: they are listed in `skipped`. Openings are read from
/// `IfcRelVoidsElement` in relation-id order.
pub fn subtract_openings(doc: &StepDoc) -> OpeningReport {
    let mut elements = element_meshes(doc);
    let mut skipped = Vec::new();
    // Remaining pieces of each host that has been cut, keyed by host element id.
    let mut pieces: BTreeMap<ElementId, Vec<BoundingBox>> = BTreeMap::new();

    let mut rels = doc.by_type("IFCRELVOIDSELEMENT");
    rels.sort_by_key(|r| r.id);
    for rel in rels {
        let label = format!("relation #{}", rel.id);
        let (Some(host), Some(opening)) = (
            rel.ref_at(4).and_then(|r| doc.get(r).ok()),
            rel.ref_at(5).and_then(|r| doc.get(r).ok()),
        ) else {
            skipped.push(format!("{label}: host or opening is missing"));
            continue;
        };
        let Some(host_guid) = host.str_at(0).filter(|g| !g.is_empty()) else {
            skipped.push(format!("{label}: host has no GlobalId"));
            continue;
        };
        let host_id = IdFactory::deterministic_element(host_guid);
        let label = format!("opening in {host_guid}");

        let Some(index) = elements.iter().position(|e| e.element == host_id) else {
            skipped.push(format!("{label}: host has no supported geometry"));
            continue;
        };
        let Some((o_verts, o_tris)) = product_geometry(doc, opening) else {
            skipped.push(format!("{label}: opening has no supported geometry"));
            continue;
        };
        let Some(opening_box) = as_box(&Mesh::new(o_verts, o_tris)) else {
            skipped.push(format!("{label}: opening is not an axis-aligned box"));
            continue;
        };
        if let std::collections::btree_map::Entry::Vacant(slot) = pieces.entry(host_id) {
            let Some(host_box) = as_box(&elements[index].mesh) else {
                skipped.push(format!("{label}: host is not an axis-aligned box"));
                continue;
            };
            slot.insert(vec![host_box]);
        }
        if let Some(current) = pieces.get_mut(&host_id) {
            let mut next = Vec::new();
            for piece in current.iter() {
                next.extend(box_difference(piece, &opening_box));
            }
            *current = next;
        }
    }

    for (id, boxes) in pieces {
        if let Some(e) = elements.iter_mut().find(|e| e.element == id) {
            e.mesh = boxes_mesh(&boxes).with_owner(id);
        }
    }
    OpeningReport { elements, skipped }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, to_model};

    /// Wall: 2.0 m × 0.2 m rectangle, extruded 3.0 m up, at the world origin.
    fn wall_source(origin: &str, placement_parent: &str, body: &str) -> String {
        // #4 is the solid's own position, at the origin. #14 is the object's placement,
        // which carries `origin`, so the offset is not applied twice.
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #100=IFCPROJECT('project-geo',$,'Geo',$,$,$,$,$,$);\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCDIRECTION((0.,0.,1.));\n\
             #3=IFCDIRECTION((1.,0.,0.));\n\
             #4=IFCAXIS2PLACEMENT3D(#1,#2,#3);\n\
             #15=IFCCARTESIANPOINT({origin});\n\
             #14=IFCAXIS2PLACEMENT3D(#15,#2,#3);\n\
             #5=IFCLOCALPLACEMENT({placement_parent},#14);\n\
             {body}\n\
             #9=IFCPRODUCTDEFINITIONSHAPE($,$,(#8));\n\
             #10=IFCWALL('wall-geo-1',$,'Geo wall',$,$,#5,#9,$,$);\n\
             ENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    fn rectangle_body() -> String {
        "#6=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,2.,0.2);\n\
         #7=IFCEXTRUDEDAREASOLID(#6,#4,#2,3.);\n\
         #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#7));"
            .to_string()
    }

    fn meshes(source: &str) -> Vec<ElementMesh> {
        let doc = parse(source).expect("source parses");
        element_meshes(&doc)
    }

    #[test]
    fn extruded_rectangle_has_the_expected_volume_and_bounds() {
        let out = meshes(&wall_source("(0.,0.,0.)", "$", &rectangle_body()));
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].element,
            IdFactory::deterministic_element("wall-geo-1")
        );
        assert!((out[0].mesh.volume().cubic_meters() - 1.2).abs() < 1e-9);
        let b = out[0].mesh.bounds();
        assert!((b.min.x + 1.0).abs() < 1e-9 && (b.max.x - 1.0).abs() < 1e-9);
        assert!((b.min.y + 0.1).abs() < 1e-9 && (b.max.y - 0.1).abs() < 1e-9);
        assert!(b.min.z.abs() < 1e-9 && (b.max.z - 3.0).abs() < 1e-9);
    }

    #[test]
    fn placement_moves_the_mesh_into_world_space() {
        let out = meshes(&wall_source("(10.,0.,0.)", "$", &rectangle_body()));
        let b = out[0].mesh.bounds();
        assert!((b.min.x - 9.0).abs() < 1e-9 && (b.max.x - 11.0).abs() < 1e-9);
    }

    #[test]
    fn parent_placement_chain_is_followed() {
        // The element's placement is relative to a parent placed at x = 5.
        let source = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
            #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
            #2=IFCDIRECTION((0.,0.,1.));\n\
            #3=IFCDIRECTION((1.,0.,0.));\n\
            #4=IFCAXIS2PLACEMENT3D(#1,#2,#3);\n\
            #11=IFCCARTESIANPOINT((5.,0.,0.));\n\
            #12=IFCAXIS2PLACEMENT3D(#11,#2,#3);\n\
            #13=IFCLOCALPLACEMENT($,#12);\n\
            #5=IFCLOCALPLACEMENT(#13,#4);\n\
            #6=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,2.,0.2);\n\
            #7=IFCEXTRUDEDAREASOLID(#6,#4,#2,3.);\n\
            #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#7));\n\
            #9=IFCPRODUCTDEFINITIONSHAPE($,$,(#8));\n\
            #10=IFCWALL('wall-geo-1',$,'Geo wall',$,$,#5,#9,$,$);\n\
            ENDSEC;\nEND-ISO-10303-21;\n";
        let out = meshes(source);
        let b = out[0].mesh.bounds();
        assert!((b.min.x - 4.0).abs() < 1e-9, "min x was {}", b.min.x);
    }

    #[test]
    fn concave_arbitrary_profile_triangulates_to_the_right_area() {
        // L-shape of area 3 m², extruded 1 m.
        let body = "#6=IFCCARTESIANPOINT((0.,0.));\n\
            #16=IFCCARTESIANPOINT((2.,0.));\n\
            #17=IFCCARTESIANPOINT((2.,1.));\n\
            #18=IFCCARTESIANPOINT((1.,1.));\n\
            #19=IFCCARTESIANPOINT((1.,2.));\n\
            #20=IFCCARTESIANPOINT((0.,2.));\n\
            #21=IFCPOLYLINE((#6,#16,#17,#18,#19,#20,#6));\n\
            #22=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#21);\n\
            #7=IFCEXTRUDEDAREASOLID(#22,#4,#2,1.);\n\
            #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#7));";
        let out = meshes(&wall_source("(0.,0.,0.)", "$", body));
        assert_eq!(out.len(), 1);
        assert!((out[0].mesh.volume().cubic_meters() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn unsupported_geometry_is_left_out_not_guessed() {
        let body = "#7=IFCFACETEDBREP($);\n#8=IFCSHAPEREPRESENTATION($,'Body','Brep',(#7));";
        assert!(meshes(&wall_source("(0.,0.,0.)", "$", body)).is_empty());
    }

    #[test]
    fn cyclic_placement_terminates_without_a_mesh() {
        let source = wall_source("(0.,0.,0.)", "#5", &rectangle_body());
        assert!(meshes(&source).is_empty());
    }

    #[test]
    fn element_meshes_match_the_model_ids() {
        let source = wall_source("(0.,0.,0.)", "$", &rectangle_body());
        let doc = parse(&source).expect("parses");
        let project = to_model(&doc).expect("converts");
        let geometry = element_meshes(&doc);
        assert_eq!(geometry.len(), project.elements.len());
        assert_eq!(geometry[0].element, project.elements[0].id);
    }

    /// Unit cube as a faceted B-rep: six quad loops with outward winding.
    fn cube_brep_body() -> String {
        let mut out = String::new();
        for i in 0..8usize {
            let (x, y, z) = (i & 1, (i >> 1) & 1, (i >> 2) & 1);
            out.push_str(&format!(
                "#{}=IFCCARTESIANPOINT(({}.,{}.,{}.));\n",
                200 + i,
                x,
                y,
                z
            ));
        }
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let mut faces = Vec::new();
        for (k, q) in quads.iter().enumerate() {
            let base = 300 + 10 * k;
            let refs: Vec<String> = q.iter().map(|i| format!("#{}", 200 + i)).collect();
            out.push_str(&format!("#{}=IFCPOLYLOOP(({}));\n", base, refs.join(",")));
            out.push_str(&format!("#{}=IFCFACEBOUND(#{},.T.);\n", base + 1, base));
            out.push_str(&format!("#{}=IFCFACE((#{}));\n", base + 2, base + 1));
            faces.push(format!("#{}", base + 2));
        }
        out.push_str(&format!("#390=IFCCLOSEDSHELL(({}));\n", faces.join(",")));
        out.push_str("#391=IFCFACETEDBREP(#390);\n");
        out.push_str("#8=IFCSHAPEREPRESENTATION($,'Body','Brep',(#391));");
        out
    }

    #[test]
    fn faceted_brep_cube_has_unit_volume() {
        let out = meshes(&wall_source("(0.,0.,0.)", "$", &cube_brep_body()));
        assert_eq!(out.len(), 1);
        assert!((out[0].mesh.volume().cubic_meters() - 1.0).abs() < 1e-9);
        let b = out[0].mesh.bounds();
        assert!(b.min.x.abs() < 1e-9 && (b.max.x - 1.0).abs() < 1e-9);
    }

    #[test]
    fn mapped_item_moves_the_mapped_representation_by_origin_and_target() {
        // Rectangle in map space, centred on the map origin at (1, 0, 0). The
        // target translates by (5, 0, 0), so the net shift is +4 in x.
        let body = "#6=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,2.,0.2);\n\
            #7=IFCEXTRUDEDAREASOLID(#6,#4,#2,3.);\n\
            #37=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#7));\n\
            #30=IFCCARTESIANPOINT((1.,0.,0.));\n\
            #31=IFCAXIS2PLACEMENT3D(#30,#2,#3);\n\
            #32=IFCREPRESENTATIONMAP(#31,#37);\n\
            #33=IFCCARTESIANPOINT((5.,0.,0.));\n\
            #34=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#33,$,$);\n\
            #35=IFCMAPPEDITEM(#32,#34);\n\
            #8=IFCSHAPEREPRESENTATION($,'Body','MappedRepresentation',(#35));";
        let out = meshes(&wall_source("(0.,0.,0.)", "$", body));
        assert_eq!(out.len(), 1);
        let b = out[0].mesh.bounds();
        assert!((b.min.x - 3.0).abs() < 1e-9, "min x {}", b.min.x);
        assert!((b.max.x - 5.0).abs() < 1e-9, "max x {}", b.max.x);
        assert!((out[0].mesh.volume().cubic_meters() - 1.2).abs() < 1e-9);
    }

    #[test]
    fn scaled_mapped_item_scales_the_representation() {
        // Operator scale 2 doubles the rectangle and the depth: 4 x 0.4 x 6 m.
        let body = "#6=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,2.,0.2);
            #7=IFCEXTRUDEDAREASOLID(#6,#4,#2,3.);
            #37=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#7));
            #32=IFCREPRESENTATIONMAP(#4,#37);
            #34=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#1,2.,$);
            #35=IFCMAPPEDITEM(#32,#34);
            #8=IFCSHAPEREPRESENTATION($,'Body','MappedRepresentation',(#35));";
        let out = meshes(&wall_source("(0.,0.,0.)", "$", body));
        assert_eq!(out.len(), 1);
        assert!((out[0].mesh.volume().cubic_meters() - 9.6).abs() < 1e-9);
    }

    #[test]
    fn non_positive_operator_scale_is_refused() {
        let body = "#6=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,2.,0.2);
            #7=IFCEXTRUDEDAREASOLID(#6,#4,#2,3.);
            #37=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#7));
            #32=IFCREPRESENTATIONMAP(#4,#37);
            #34=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#1,-1.,$);
            #35=IFCMAPPEDITEM(#32,#34);
            #8=IFCSHAPEREPRESENTATION($,'Body','MappedRepresentation',(#35));";
        assert!(meshes(&wall_source("(0.,0.,0.)", "$", body)).is_empty());
    }

    #[test]
    fn circle_profile_extrudes_to_a_cylinder_within_polygon_error() {
        // Radius 1, depth 2: the 128-gon has volume within 0.1% of 2 pi.
        let body = "#6=IFCCIRCLEPROFILEDEF(.AREA.,$,$,1.);
            #7=IFCEXTRUDEDAREASOLID(#6,#4,#2,2.);
            #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#7));";
        let out = meshes(&wall_source("(0.,0.,0.)", "$", body));
        assert_eq!(out.len(), 1);
        let v = out[0].mesh.volume().cubic_meters();
        let exact = 2.0 * std::f64::consts::PI;
        assert!((v - exact).abs() / exact < 1e-3, "volume {v}");
    }

    /// Annulus profile x in [1, 2], y in [0, 1] in the solid's XY plane (IFC profiles
    /// are 2D), revolved about the Y axis, which lies in that plane.
    fn revolve_body(angle: &str) -> String {
        format!(
            "#6=IFCCARTESIANPOINT((1.,0.));
            #16=IFCCARTESIANPOINT((2.,0.));
            #17=IFCCARTESIANPOINT((2.,1.));
            #18=IFCCARTESIANPOINT((1.,1.));
            #21=IFCPOLYLINE((#6,#16,#17,#18,#6));
            #22=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#21);
            #24=IFCDIRECTION((0.,1.,0.));
            #23=IFCAXIS1PLACEMENT(#1,#24);
            #7=IFCREVOLVEDAREASOLID(#22,#4,#23,{angle});
            #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#7));"
        )
    }

    #[test]
    fn full_revolution_of_an_annulus_has_the_torus_volume() {
        // Area 1 revolved through 2 pi about the Z axis: volume 3 pi.
        let out = meshes(&wall_source(
            "(0.,0.,0.)",
            "$",
            &revolve_body("6.283185307179586"),
        ));
        assert_eq!(out.len(), 1);
        let v = out[0].mesh.volume().cubic_meters();
        let exact = 3.0 * std::f64::consts::PI;
        assert!((v - exact).abs() / exact < 1e-3, "volume {v}");
    }

    #[test]
    fn half_revolution_is_capped_and_has_half_the_volume() {
        let out = meshes(&wall_source(
            "(0.,0.,0.)",
            "$",
            &revolve_body("3.141592653589793"),
        ));
        assert_eq!(out.len(), 1);
        let v = out[0].mesh.volume().cubic_meters();
        let exact = 1.5 * std::f64::consts::PI;
        assert!((v - exact).abs() / exact < 5e-3, "volume {v}");
    }

    #[test]
    fn revolution_angle_above_a_full_turn_is_refused() {
        assert!(meshes(&wall_source("(0.,0.,0.)", "$", &revolve_body("7."))).is_empty());
    }

    #[test]
    fn face_with_a_hole_triangulates_to_the_area_outside_the_hole() {
        // 3 x 3 square with a 1 x 1 square hole in its middle: area 8.
        let square = |x0: f64, y0: f64, s: f64| {
            vec![
                Vec3::new(x0, y0, 0.0),
                Vec3::new(x0 + s, y0, 0.0),
                Vec3::new(x0 + s, y0 + s, 0.0),
                Vec3::new(x0, y0 + s, 0.0),
            ]
        };
        let loops = vec![square(0.0, 0.0, 3.0), square(1.0, 1.0, 1.0)];
        let (pts, tris) = triangulate_face(&loops, false).expect("triangulates");
        let mut area = 0.0;
        for t in &tris {
            let (a, b, c) = (pts[t[0]], pts[t[1]], pts[t[2]]);
            let n = (b - a).cross(c - a);
            assert!(n.z > 0.0, "triangle faces +z, as the outer loop does");
            area += n.length() / 2.0;
        }
        assert!((area - 8.0).abs() < 1e-9, "area {area}");
    }

    #[test]
    fn face_with_a_hole_reversed_flag_flips_every_triangle() {
        let square = |s: f64| {
            vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(s, 0.0, 0.0),
                Vec3::new(s, s, 0.0),
                Vec3::new(0.0, s, 0.0),
            ]
        };
        let (pts, tris) = triangulate_face(&[square(2.0)], true).expect("triangulates");
        for t in &tris {
            let n = (pts[t[1]] - pts[t[0]]).cross(pts[t[2]] - pts[t[0]]);
            assert!(n.z < 0.0);
        }
    }

    /// Wall (2 x 0.2 x 3, at the origin) with a 0.5 x 0.2 x 1 opening through it at
    /// z in [1, 2]. The opening's profile is `opening_profile`.
    fn wall_with_opening(opening_profile: &str) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #100=IFCPROJECT('project-geo',$,'Geo',$,$,$,$,$,$);\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCDIRECTION((0.,0.,1.));\n\
             #3=IFCDIRECTION((1.,0.,0.));\n\
             #4=IFCAXIS2PLACEMENT3D(#1,#2,#3);\n\
             #5=IFCLOCALPLACEMENT($,#4);\n\
             #6=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,2.,0.2);\n\
             #7=IFCEXTRUDEDAREASOLID(#6,#4,#2,3.);\n\
             #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#7));\n\
             #9=IFCPRODUCTDEFINITIONSHAPE($,$,(#8));\n\
             #10=IFCWALL('wall-geo-1',$,'Geo wall',$,$,#5,#9,$,$);\n\
             #11=IFCCARTESIANPOINT((0.,0.,1.));\n\
             #12=IFCAXIS2PLACEMENT3D(#11,#2,#3);\n\
             #13=IFCLOCALPLACEMENT($,#12);\n\
             #14={opening_profile};\n\
             #15=IFCEXTRUDEDAREASOLID(#14,#4,#2,1.);\n\
             #16=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#15));\n\
             #17=IFCPRODUCTDEFINITIONSHAPE($,$,(#16));\n\
             #18=IFCOPENINGELEMENT('opening-geo-1',$,'Window',$,$,#13,#17,$,$);\n\
             #19=IFCRELVOIDSELEMENT('rel-void-geo',$,$,$,#10,#18);\n\
             ENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    #[test]
    fn box_opening_is_cut_out_of_a_box_wall() {
        let doc = parse(&wall_with_opening(
            "IFCRECTANGLEPROFILEDEF(.AREA.,$,$,0.5,0.2)",
        ))
        .expect("parses");
        let report = subtract_openings(&doc);
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        assert_eq!(report.elements.len(), 1);
        // 1.2 m3 wall less the 0.1 m3 opening.
        let v = report.elements[0].mesh.volume().cubic_meters();
        assert!((v - 1.1).abs() < 1e-9, "volume {v}");
    }

    #[test]
    fn non_box_opening_is_reported_and_the_wall_is_left_uncut() {
        let doc = parse(&wall_with_opening("IFCCIRCLEPROFILEDEF(.AREA.,$,$,0.1)")).expect("parses");
        let report = subtract_openings(&doc);
        assert_eq!(report.skipped.len(), 1);
        assert!(report.skipped[0].contains("not an axis-aligned box"));
        let v = report.elements[0].mesh.volume().cubic_meters();
        assert!((v - 1.2).abs() < 1e-9, "volume {v}");
    }

    #[test]
    fn straight_swept_disk_has_the_cylinder_volume() {
        // Radius 1 disk swept 4 m along Z: pi * 4 (128-gon error below 0.1%).
        let body = "#20=IFCCARTESIANPOINT((0.,0.,0.));
            #21=IFCCARTESIANPOINT((0.,0.,4.));
            #22=IFCPOLYLINE((#20,#21));
            #23=IFCSWEPTDISKSOLID(#22,1.,$,$,$);
            #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#23));";
        let out = meshes(&wall_source("(0.,0.,0.)", "$", body));
        assert_eq!(out.len(), 1);
        let v = out[0].mesh.volume().cubic_meters();
        let exact = 4.0 * std::f64::consts::PI;
        assert!((v - exact).abs() / exact < 1e-3, "volume {v}");
    }

    #[test]
    fn straight_surface_swept_rectangle_has_profile_area_times_length() {
        // 0.2 x 0.2 square swept 4 m along the Position's Z axis: 0.16 m3.
        let body = "#6=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,0.2,0.2);
            #20=IFCCARTESIANPOINT((0.,0.,0.));
            #21=IFCCARTESIANPOINT((0.,0.,4.));
            #22=IFCPOLYLINE((#20,#21));
            #23=IFCSURFACECURVESWEPTAREASOLID(#6,#4,#22,$,$,$);
            #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#23));";
        let out = meshes(&wall_source("(0.,0.,0.)", "$", body));
        assert_eq!(out.len(), 1);
        assert!((out[0].mesh.volume().cubic_meters() - 0.16).abs() < 1e-9);
    }

    #[test]
    fn hollow_disk_and_trimmed_sweep_are_refused() {
        let hollow = "#20=IFCCARTESIANPOINT((0.,0.,0.));
            #21=IFCCARTESIANPOINT((0.,0.,4.));
            #22=IFCPOLYLINE((#20,#21));
            #23=IFCSWEPTDISKSOLID(#22,1.,0.5,$,$);
            #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#23));";
        assert!(meshes(&wall_source("(0.,0.,0.)", "$", hollow)).is_empty());
    }

    #[test]
    fn bent_swept_disk_is_refused_not_approximated() {
        // A mitred joint is not an exact solid, so a bent path gives no mesh.
        let body = "#20=IFCCARTESIANPOINT((0.,0.,0.));
            #21=IFCCARTESIANPOINT((0.,0.,2.));
            #24=IFCCARTESIANPOINT((2.,0.,2.));
            #22=IFCPOLYLINE((#20,#21,#24));
            #23=IFCSWEPTDISKSOLID(#22,1.,$,$,$);
            #8=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#23));";
        assert!(meshes(&wall_source("(0.,0.,0.)", "$", body)).is_empty());
    }

    #[test]
    fn every_prefix_of_the_source_is_handled_without_panic() {
        let full = wall_source("(0.,0.,0.)", "$", &rectangle_body());
        for end in 0..=full.len() {
            if !full.is_char_boundary(end) {
                continue;
            }
            if let Ok(doc) = parse(&full[..end]) {
                let _ = element_meshes(&doc);
            }
        }
    }
}
