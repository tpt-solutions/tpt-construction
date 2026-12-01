// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Export neutral construction models to glTF 2.0 for web/mesh consumption.
//!
//! The neutral [`tpt_c_model::Project`] carries no triangle soup, so this
//! exporter builds a glTF scene where each element becomes a node referencing a
//! shared unit-cube mesh, scaled to the element's dimensions (read from its
//! property sets when present) and annotated with its metadata in `extras`.
//! Output is standards-compliant glTF 2.0 JSON suitable for `<model-viewer>`,
//! three.js, and other web viewers.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::{json, Value};
use tpt_c_model::{Element, Project};

/// glTF component type: 5126 = FLOAT.
const CT_FLOAT: u32 = 5126;
/// glTF component type: 5123 = UNSIGNED_SHORT.
const CT_USHORT: u32 = 5123;
/// glTF `UNSIGNED_INT` component type, used for mesh indices.
const CT_UINT: u32 = 5125;
/// glTF buffer view target: ARRAY_BUFFER (vertices).
const TARGET_ARRAY: u32 = 34962;
/// glTF buffer view target: ELEMENT_ARRAY_BUFFER (indices).
const TARGET_ELEMENT: u32 = 34963;

/// A glTF 2.0 document.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GltfDocument {
    /// Asset header.
    pub asset: Asset,
    /// Index of the default scene.
    pub scene: usize,
    /// Scene definitions.
    pub scenes: Vec<Scene>,
    /// All nodes (one per element, plus the scene root).
    pub nodes: Vec<Node>,
    /// Shared cube mesh.
    pub meshes: Vec<Mesh>,
    /// Geometry accessors.
    pub accessors: Vec<Accessor>,
    /// Buffer views into the single buffer.
    pub buffer_views: Vec<BufferView>,
    /// The single geometry buffer (base64 data URI).
    pub buffers: Vec<Buffer>,
}

/// glTF asset metadata.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    /// glTF version.
    pub version: String,
    /// Generator name.
    pub generator: String,
}

/// A glTF scene.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    /// Root node indices.
    pub nodes: Vec<usize>,
}

/// A glTF node (one per model element).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    /// Node name (element name).
    pub name: String,
    /// Referenced mesh.
    pub mesh: usize,
    /// Per-axis scale from element dimensions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<[f64; 3]>,
    /// World translation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation: Option<[f64; 3]>,
    /// Element metadata mirrored from the model.
    pub extras: Value,
}

/// A glTF mesh.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mesh {
    /// Mesh primitives.
    pub primitives: Vec<Primitive>,
}

/// A glTF primitive.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Primitive {
    /// Vertex attribute accessors by semantic.
    pub attributes: HashMap<String, usize>,
    /// Index accessor.
    pub indices: usize,
    /// Primitive metadata.
    pub extras: Value,
}

/// A glTF accessor.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accessor {
    /// Owning buffer view.
    pub buffer_view: usize,
    /// Component type.
    pub component_type: u32,
    /// Element count.
    pub count: usize,
    /// Attribute type (`"VEC3"` / `"SCALAR"`).
    #[serde(rename = "type")]
    pub ty: String,
    /// Minimum values (POSITION only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<Vec<f64>>,
    /// Maximum values (POSITION only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<Vec<f64>>,
}

/// A glTF buffer view.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferView {
    /// Owning buffer.
    pub buffer: usize,
    /// Byte offset into the buffer.
    pub byte_offset: usize,
    /// Byte length.
    pub byte_length: usize,
    /// WebGL target.
    pub target: u32,
}

/// A glTF buffer.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Buffer {
    /// Total byte length.
    pub byte_length: usize,
    /// Embedded data URI.
    pub uri: String,
}

/// Exports a [`Project`] to a glTF scene.
pub fn export(project: &Project) -> GltfDocument {
    // Unit cube: 8 vertices, 12 triangles (36 indices).
    let positions: [f32; 24] = [
        0.0, 0.0, 0.0, // 0
        1.0, 0.0, 0.0, // 1
        1.0, 1.0, 0.0, // 2
        0.0, 1.0, 0.0, // 3
        0.0, 0.0, 1.0, // 4
        1.0, 0.0, 1.0, // 5
        1.0, 1.0, 1.0, // 6
        0.0, 1.0, 1.0, // 7
    ];
    let indices: [u16; 36] = [
        0, 1, 2, 0, 2, 3, // bottom
        4, 6, 5, 4, 7, 6, // top
        0, 4, 5, 0, 5, 1, // front
        1, 5, 6, 1, 6, 2, // right
        2, 6, 7, 2, 7, 3, // back
        3, 7, 4, 3, 4, 0, // left
    ];

    let mut bytes: Vec<u8> = Vec::new();
    for p in positions.iter() {
        bytes.extend_from_slice(&p.to_le_bytes());
    }
    let pos_len = bytes.len();
    for i in indices.iter() {
        bytes.extend_from_slice(&i.to_le_bytes());
    }

    let buffer_uri = format!(
        "data:application/octet-stream;base64,{}",
        base64_encode(&bytes)
    );

    let mut nodes = Vec::new();
    for (idx, element) in project.elements.iter().enumerate() {
        nodes.push(element_node(element, idx));
    }
    let root_index = nodes.len();
    nodes.push(Node {
        name: project.name.clone(),
        mesh: 0,
        scale: None,
        translation: None,
        extras: json!({ "type": "Project", "id": project.id.to_string() }),
    });

    GltfDocument {
        asset: Asset {
            version: "2.0".to_string(),
            generator: "tpt-c-gltf".to_string(),
        },
        scene: 0,
        scenes: vec![Scene {
            nodes: vec![root_index],
        }],
        nodes,
        meshes: vec![Mesh {
            primitives: vec![Primitive {
                attributes: {
                    let mut m = HashMap::new();
                    m.insert("POSITION".to_string(), 0);
                    m
                },
                indices: 1,
                extras: json!({ "kind": "unit-cube" }),
            }],
        }],
        accessors: vec![
            Accessor {
                buffer_view: 0,
                component_type: CT_FLOAT,
                count: 8,
                ty: "VEC3".to_string(),
                min: Some(vec![0.0, 0.0, 0.0]),
                max: Some(vec![1.0, 1.0, 1.0]),
            },
            Accessor {
                buffer_view: 1,
                component_type: CT_USHORT,
                count: indices.len(),
                ty: "SCALAR".to_string(),
                min: None,
                max: None,
            },
        ],
        buffer_views: vec![
            BufferView {
                buffer: 0,
                byte_offset: 0,
                byte_length: pos_len,
                target: TARGET_ARRAY,
            },
            BufferView {
                buffer: 0,
                byte_offset: pos_len,
                byte_length: bytes.len() - pos_len,
                target: TARGET_ELEMENT,
            },
        ],
        buffers: vec![Buffer {
            byte_length: bytes.len(),
            uri: buffer_uri,
        }],
    }
}

fn element_node(element: &Element, mesh: usize) -> Node {
    let scale = element_dimensions(element);
    let mut extras = json!({
        "category": element.category,
    });
    if let Some(s) = &element.storey_id {
        extras["storey"] = json!(s);
    }
    if let Some(ext) = &element.external_id {
        extras["external_id"] = json!(ext.value());
    }
    if let Some(c) = &element.classification {
        extras["classification"] = json!({ "system": format!("{:?}", c.system), "code": c.code });
    }
    Node {
        name: element.name.clone(),
        mesh,
        scale: Some(scale),
        translation: None,
        extras,
    }
}

/// Read element dimensions (Length/Width/Height) from its property sets,
/// defaulting to a unit cube when absent.
fn element_dimensions(element: &Element) -> [f64; 3] {
    let mut dims = [1.0_f64, 1.0, 1.0];
    let set = |slot: &mut f64, name: &str| {
        if let Some(v) = find_number(element, name) {
            // Non-finite values are kept so `to_json` reports them; `f64::max`
            // would silently replace NaN with the minimum.
            *slot = if v.is_finite() { v.abs().max(1e-3) } else { v };
        }
    };
    set(&mut dims[0], "Length");
    set(&mut dims[1], "Height");
    set(&mut dims[2], "Width");
    dims
}

fn find_number(element: &Element, name: &str) -> Option<f64> {
    for ps in &element.property_sets {
        for p in &ps.properties {
            if p.name.eq_ignore_ascii_case(name) {
                if let tpt_c_model::PropertyValue::Number(v) = p.value {
                    return Some(v);
                }
            }
        }
    }
    None
}

/// Encode bytes as standard base64 (no external crate needed).
fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | (b[2] as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Errors produced while serializing a glTF document.
#[derive(Debug, thiserror::Error)]
pub enum GltfError {
    /// A floating-point value that glTF cannot represent (NaN or infinity).
    #[error("non-finite value in glTF field `{field}`")]
    NonFinite {
        /// Name of the offending document field.
        field: &'static str,
    },
    /// The document could not be serialized to JSON.
    #[error("glTF JSON serialization failed: {0}")]
    Json(#[from] serde_json::Error),
    /// A triangle index points past the mesh's positions.
    #[error("triangle index out of range in mesh `{mesh}`")]
    IndexOutOfRange {
        /// Name of the mesh item.
        mesh: String,
    },
}

fn ensure_finite(values: &[f64], field: &'static str) -> Result<(), GltfError> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(GltfError::NonFinite { field })
    }
}

impl GltfDocument {
    /// Check that every floating-point field is finite.
    ///
    /// # Errors
    ///
    /// Returns [`GltfError::NonFinite`] naming the first offending field.
    pub fn validate(&self) -> Result<(), GltfError> {
        for node in &self.nodes {
            if let Some(scale) = &node.scale {
                ensure_finite(scale, "nodes[].scale")?;
            }
            if let Some(t) = &node.translation {
                ensure_finite(t, "nodes[].translation")?;
            }
        }
        for accessor in &self.accessors {
            if let Some(min) = &accessor.min {
                ensure_finite(min, "accessors[].min")?;
            }
            if let Some(max) = &accessor.max {
                ensure_finite(max, "accessors[].max")?;
            }
        }
        Ok(())
    }

    /// Serialize the document to pretty-printed glTF 2.0 JSON.
    ///
    /// # Errors
    ///
    /// Returns [`GltfError::NonFinite`] if any float field is NaN or infinite,
    /// or [`GltfError::Json`] if serialization fails.
    pub fn to_json(&self) -> Result<String, GltfError> {
        self.validate()?;
        Ok(serde_json::to_string_pretty(self)?)
    }
}

/// One element's triangle mesh, for [`export_meshes`].
#[derive(Clone, Copy, Debug)]
pub struct MeshItem<'a> {
    /// Node name (for example the element name).
    pub name: &'a str,
    /// Element category, written to the node's `extras`.
    pub category: &'a str,
    /// Vertex positions in metres.
    pub positions: &'a [[f64; 3]],
    /// Triangles, each three indices into `positions`.
    pub triangles: &'a [[u32; 3]],
}

/// Exports real triangle meshes to a glTF scene, one node per item, with a shared
/// embedded buffer. Unlike [`export`], which places unit-cube placeholders, this writes
/// the geometry itself. Positions are written as `f32`, which is what glTF stores.
///
/// # Errors
///
/// Returns [`GltfError::NonFinite`] for a NaN or infinite position, and
/// [`GltfError::IndexOutOfRange`] for a triangle index past the item's positions.
pub fn export_meshes(items: &[MeshItem<'_>]) -> Result<GltfDocument, GltfError> {
    let mut bytes: Vec<u8> = Vec::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();

    for item in items {
        for p in item.positions {
            ensure_finite(p, "positions")?;
        }
        if item
            .triangles
            .iter()
            .flatten()
            .any(|&i| i as usize >= item.positions.len())
        {
            return Err(GltfError::IndexOutOfRange {
                mesh: item.name.to_string(),
            });
        }

        let pos_offset = bytes.len();
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for p in item.positions {
            for k in 0..3 {
                let v = p[k] as f32;
                bytes.extend_from_slice(&v.to_le_bytes());
                min[k] = min[k].min(f64::from(v));
                max[k] = max[k].max(f64::from(v));
            }
        }
        let pos_len = bytes.len() - pos_offset;

        let idx_offset = bytes.len();
        for t in item.triangles {
            for i in t {
                bytes.extend_from_slice(&i.to_le_bytes());
            }
        }
        let idx_len = bytes.len() - idx_offset;

        let pos_view = buffer_views.len();
        buffer_views.push(BufferView {
            buffer: 0,
            byte_offset: pos_offset,
            byte_length: pos_len,
            target: TARGET_ARRAY,
        });
        let idx_view = buffer_views.len();
        buffer_views.push(BufferView {
            buffer: 0,
            byte_offset: idx_offset,
            byte_length: idx_len,
            target: TARGET_ELEMENT,
        });

        let pos_acc = accessors.len();
        // An empty mesh has no bounds to report, so its accessor omits them.
        let has_bounds = !item.positions.is_empty();
        accessors.push(Accessor {
            buffer_view: pos_view,
            component_type: CT_FLOAT,
            count: item.positions.len(),
            ty: "VEC3".to_string(),
            min: has_bounds.then(|| min.to_vec()),
            max: has_bounds.then(|| max.to_vec()),
        });
        let idx_acc = accessors.len();
        accessors.push(Accessor {
            buffer_view: idx_view,
            component_type: CT_UINT,
            count: item.triangles.len() * 3,
            ty: "SCALAR".to_string(),
            min: None,
            max: None,
        });

        let mesh_index = meshes.len();
        meshes.push(Mesh {
            primitives: vec![Primitive {
                attributes: {
                    let mut m = HashMap::new();
                    m.insert("POSITION".to_string(), pos_acc);
                    m
                },
                indices: idx_acc,
                extras: json!({ "kind": "triangles" }),
            }],
        });
        nodes.push(Node {
            name: item.name.to_string(),
            mesh: mesh_index,
            scale: None,
            translation: None,
            extras: json!({ "category": item.category }),
        });
    }

    let buffer_uri = format!(
        "data:application/octet-stream;base64,{}",
        base64_encode(&bytes)
    );
    let node_ids: Vec<usize> = (0..nodes.len()).collect();
    Ok(GltfDocument {
        asset: Asset {
            version: "2.0".to_string(),
            generator: "tpt-c-gltf".to_string(),
        },
        scene: 0,
        scenes: vec![Scene { nodes: node_ids }],
        nodes,
        meshes,
        accessors,
        buffer_views,
        buffers: vec![Buffer {
            byte_length: bytes.len(),
            uri: buffer_uri,
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpt_c_core::ProjectId;
    use tpt_c_ids::IdFactory;
    use tpt_c_model::{PropertySet, PropertyValue, Quantity, QuantitySet};

    #[test]
    fn export_produces_valid_json() {
        let mut p = Project::new(ProjectId::nil(), "Demo");
        let e = tpt_c_model::Element::new(IdFactory::element(), "W1", "Wall")
            .with_property_set(
                PropertySet::new("Dims")
                    .with("Length", PropertyValue::Number(10.0))
                    .with("Height", PropertyValue::Number(3.0))
                    .with("Width", PropertyValue::Number(0.3)),
            )
            .with_quantity_set(QuantitySet::new("Q").with(
                "Length",
                Quantity::Length(tpt_c_units::Length::from_meters(10.0)),
            ));
        p.add_element(e);

        let doc = export(&p);
        let json = doc.to_json().expect("finite document serializes");
        let value: Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(value["asset"]["version"], "2.0");
        // One element node + one project root node.
        assert_eq!(value["nodes"].as_array().unwrap().len(), 2);
        let wall = &value["nodes"][0];
        assert_eq!(wall["name"], "W1");
        assert_eq!(wall["scale"][0], 10.0);
        assert_eq!(wall["scale"][1], 3.0);
        assert_eq!(wall["scale"][2], 0.3);
        assert_eq!(wall["extras"]["category"], "Wall");
    }

    #[test]
    fn non_finite_dimension_is_an_error_not_a_panic() {
        let mut p = Project::new(ProjectId::nil(), "Demo");
        let e = tpt_c_model::Element::new(IdFactory::element(), "W2", "Wall").with_property_set(
            PropertySet::new("Dims").with("Length", PropertyValue::Number(f64::INFINITY)),
        );
        p.add_element(e);

        let doc = export(&p);
        match doc.to_json() {
            Err(GltfError::NonFinite { field }) => assert_eq!(field, "nodes[].scale"),
            other => panic!("expected NonFinite error, got {other:?}"),
        }
    }

    #[test]
    fn nan_dimension_is_reported_not_clamped() {
        let mut p = Project::new(ProjectId::nil(), "Demo");
        p.add_element(
            tpt_c_model::Element::new(IdFactory::element(), "W3", "Wall").with_property_set(
                PropertySet::new("Dims").with("Length", PropertyValue::Number(f64::NAN)),
            ),
        );
        assert!(matches!(
            export(&p).to_json(),
            Err(GltfError::NonFinite { .. })
        ));
    }

    #[test]
    fn base64_smoke() {
        // "Man" -> TWFu
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert_eq!(base64_encode(b"M"), "TQ==");
    }
}

#[cfg(test)]
mod mesh_export_tests {
    use super::*;

    const CUBE: [[f64; 3]; 8] = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 3.0],
        [2.0, 0.0, 3.0],
        [2.0, 1.0, 3.0],
        [0.0, 1.0, 3.0],
    ];
    const CUBE_TRIS: [[u32; 3]; 12] = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];

    fn item(positions: &'static [[f64; 3]], triangles: &'static [[u32; 3]]) -> MeshItem<'static> {
        MeshItem {
            name: "box",
            category: "Wall",
            positions,
            triangles,
        }
    }

    #[test]
    fn a_box_exports_with_its_bounds_and_a_consistent_buffer() {
        let doc = export_meshes(&[item(&CUBE, &CUBE_TRIS)]).expect("exports");
        assert_eq!(doc.nodes.len(), 1);
        assert_eq!(doc.meshes.len(), 1);
        let pos = &doc.accessors[0];
        assert_eq!(pos.count, 8);
        assert_eq!(pos.min.as_deref(), Some(&[0.0, 0.0, 0.0][..]));
        assert_eq!(pos.max.as_deref(), Some(&[2.0, 1.0, 3.0][..]));
        let idx = &doc.accessors[1];
        assert_eq!(idx.count, 36);
        assert_eq!(idx.component_type, CT_UINT);
        // The buffer holds exactly the two views: 8 * 12 bytes of positions, 36 * 4 of indices.
        assert_eq!(doc.buffers[0].byte_length, 8 * 12 + 36 * 4);
        assert!(doc.validate().is_ok());
    }

    #[test]
    fn the_json_parses_and_names_the_node() {
        let doc = export_meshes(&[item(&CUBE, &CUBE_TRIS)]).expect("exports");
        let v: serde_json::Value =
            serde_json::from_str(&doc.to_json().expect("serializes")).expect("valid JSON");
        assert_eq!(v["asset"]["version"], "2.0");
        assert_eq!(v["nodes"][0]["name"], "box");
        assert_eq!(v["nodes"][0]["extras"]["category"], "Wall");
    }

    #[test]
    fn an_index_past_the_positions_is_refused() {
        const BAD: [[u32; 3]; 1] = [[0, 1, 8]];
        assert!(matches!(
            export_meshes(&[item(&CUBE, &BAD)]),
            Err(GltfError::IndexOutOfRange { .. })
        ));
    }

    #[test]
    fn a_non_finite_position_is_refused() {
        const BAD: [[f64; 3]; 3] = [[0.0, 0.0, 0.0], [f64::NAN, 0.0, 0.0], [0.0, 1.0, 0.0]];
        assert!(matches!(
            export_meshes(&[item(&BAD, &[[0, 1, 2]])]),
            Err(GltfError::NonFinite { .. })
        ));
    }

    #[test]
    fn no_items_gives_an_empty_scene() {
        let doc = export_meshes(&[]).expect("exports");
        assert!(doc.nodes.is_empty());
        assert!(doc.scenes[0].nodes.is_empty());
    }
}
