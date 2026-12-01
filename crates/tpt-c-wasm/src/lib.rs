// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! WASM bindings for TPT Construction engines.
//!
//! This crate re-exports the pure-Rust engines from sibling crates and provides
//! optional `wasm-bindgen` wrappers so they can be consumed from JavaScript.
//! The core functionality is always available; the WASM glue is gated behind
//! the `js` feature so native Rust consumers do not pull in `wasm-bindgen`.

use serde::{Deserialize, Serialize};

/// Re-export the neutral project model for WASM consumers.
pub use tpt_c_model::{Element, Project, PropertySet, PropertyValue, Quantity, QuantitySet};

/// Re-export IFC parsing results.
pub use tpt_c_ifc::{parse, to_model, IfcError};

/// Re-export quantity takeoff types.
pub use tpt_c_quantities::{TakeoffEngine, TakeoffResult};

/// Re-export schedule types.
pub use tpt_c_schedule::{Activity, Schedule};

/// Re-export geometry types.
pub use tpt_c_geometry::{BoundingBox, Mesh, Point3, Vec3};

/// Re-export glTF export.
pub use tpt_c_gltf::export;

/// A simplified result wrapper for WASM boundaries.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WasmResult<T> {
    /// Whether the operation succeeded.
    pub ok: bool,
    /// The result value, if successful.
    pub value: Option<T>,
    /// Error message, if failed.
    pub error: Option<String>,
}

impl<T> WasmResult<T> {
    /// Build a successful result.
    pub fn ok(value: T) -> Self {
        Self {
            ok: true,
            value: Some(value),
            error: None,
        }
    }

    /// Build a failed result.
    pub fn err(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            value: None,
            error: Some(error.into()),
        }
    }
}

/// Parse a neutral [`Project`] from its JSON serialization.
///
/// # Errors
///
/// Returns a message if the JSON does not describe a project.
pub fn parse_model_json(model_json: &str) -> Result<Project, String> {
    serde_json::from_str(model_json).map_err(|e| e.to_string())
}

/// Run quantity takeoff over a neutral model given as JSON.
///
/// Returns a JSON array with one object per element:
/// `{ element, name, category, quantities: [{ name, kind, net, gross, manual }] }`.
/// Quantities are in base units (metres, square metres, cubic metres, counts).
///
/// # Errors
///
/// Returns a message if `model_json` is not a valid project.
pub fn takeoff_summary(model_json: &str) -> Result<serde_json::Value, String> {
    let project = parse_model_json(model_json)?;
    let result = tpt_c_quantities::TakeoffEngine::new().run(&project);
    let items: Vec<serde_json::Value> = result
        .items
        .iter()
        .map(|item| {
            let quantities: Vec<serde_json::Value> = item
                .quantities
                .iter()
                .map(|q| {
                    serde_json::json!({
                        "name": q.name,
                        "kind": q.net.kind(),
                        "net": q.net.base_value(),
                        "gross": q.gross().base_value(),
                        "manual": q.manual,
                    })
                })
                .collect();
            serde_json::json!({
                "element": item.element_id,
                "name": item.name,
                "category": item.category,
                "quantities": quantities,
            })
        })
        .collect();
    Ok(serde_json::Value::Array(items))
}

/// Export a neutral model given as JSON to glTF 2.0 JSON text.
///
/// # Errors
///
/// Returns a message if the model is invalid or contains non-finite geometry.
pub fn gltf_json(model_json: &str) -> Result<String, String> {
    let project = parse_model_json(model_json)?;
    export(&project).to_json().map_err(|e| e.to_string())
}

/// Read a point cloud from LAS, PLY, PCD, E57 or XYZ-text bytes, detected from the
/// leading bytes.
///
/// # Errors
///
/// Returns a message if the format is recognised but malformed, or if the bytes
/// are neither a supported binary format nor UTF-8 XYZ text.
pub fn read_point_cloud(data: &[u8]) -> Result<tpt_c_pointcloud::PointCloud, String> {
    let err = |e: tpt_c_pointcloud::PointCloudError| e.to_string();
    if data.starts_with(b"LASF") {
        tpt_c_pointcloud::from_las(data).map_err(err)
    } else if data.starts_with(b"ply") {
        tpt_c_pointcloud::ply_from_bytes(data).map_err(err)
    } else if data.starts_with(b"ASTM-E57") {
        tpt_c_pointcloud::e57_from_bytes(data).map_err(err)
    } else if data.starts_with(b"# .PCD") || data.starts_with(b"VERSION") {
        tpt_c_pointcloud::pcd_from_bytes(data).map_err(err)
    } else {
        let text =
            std::str::from_utf8(data).map_err(|_| "unrecognised point-cloud bytes".to_string())?;
        tpt_c_pointcloud::xyz_from_str(text).map_err(err)
    }
}

/// Summary of a point cloud: point count, bounds, and which attributes it carries.
///
/// Returns a JSON object `{ point_count, bounds, has_rgb, has_intensity,
/// has_classification, has_gps_time }`, with `bounds` as `{ min, max }` or `null`.
///
/// # Errors
///
/// Returns a message if the bytes cannot be read as a point cloud.
pub fn point_cloud_summary_json(data: &[u8]) -> Result<String, String> {
    let cloud = read_point_cloud(data)?;
    let bounds = cloud
        .bounds()
        .map(|(min, max)| serde_json::json!({ "min": min, "max": max }));
    Ok(serde_json::json!({
        "point_count": cloud.len(),
        "bounds": bounds,
        "has_rgb": cloud.rgb().is_some(),
        "has_intensity": cloud.intensity().is_some(),
        "has_classification": cloud.classification().is_some(),
        "has_gps_time": cloud.gps_time().is_some(),
    })
    .to_string())
}

/// Voxel-downsample a point cloud read from any supported format, and return the
/// result as the cloud's JSON serialization.
///
/// # Errors
///
/// Returns a message for unreadable input or a cell that is not finite and positive.
pub fn point_cloud_downsample_json(data: &[u8], cell: f64) -> Result<String, String> {
    let cloud = read_point_cloud(data)?;
    let thinned =
        tpt_c_pointcloud::ops::voxel_downsample(&cloud, cell).map_err(|e| e.to_string())?;
    serde_json::to_string(&thinned).map_err(|e| e.to_string())
}

/// Capture QA over frame poses, from frame JSON (see `tpt_c_capture::camera`).
///
/// No images are supplied, so blur and exposure are not assessed. Footprints,
/// overlap, coverage, GSD and tracking are. Returns a JSON object with `passed`,
/// `coverage`, `frames` and `issues`.
///
/// # Errors
///
/// Returns a message for malformed frame JSON or invalid grid settings.
pub fn capture_qa_json(frames_json: &str, ground_z: f64, grid_cell: f64) -> Result<String, String> {
    use tpt_c_capture::camera::Tracking;
    use tpt_c_capture::qa::{assess, QaConfig, Severity};
    let frames = tpt_c_capture::camera::frames_from_json(frames_json).map_err(|e| e.to_string())?;
    let images: Vec<Option<tpt_c_capture::qa::GrayImage>> = frames.iter().map(|_| None).collect();
    let cfg = QaConfig {
        ground_z,
        grid_cell,
        ..QaConfig::default()
    };
    let report = assess(&frames, &images, &cfg).map_err(|e| e.to_string())?;
    let tracking = |t: Tracking| match t {
        Tracking::Normal => "normal",
        Tracking::Limited => "limited",
        Tracking::NotAvailable => "not_available",
    };
    let frames_out: Vec<serde_json::Value> = report
        .frames
        .iter()
        .map(|f| {
            serde_json::json!({
                "id": f.id,
                "gsd": f.gsd,
                "tracking": tracking(f.tracking),
                "best_neighbour_overlap": f.best_neighbour_overlap,
            })
        })
        .collect();
    let issues: Vec<serde_json::Value> = report
        .issues
        .iter()
        .map(|i| {
            let severity = match i.severity {
                Severity::Warning => "warning",
                Severity::Error => "error",
            };
            serde_json::json!({
                "severity": severity,
                "frame": i.frame,
                "code": i.code,
                "message": i.message,
            })
        })
        .collect();
    Ok(serde_json::json!({
        "passed": report.passed(),
        "coverage": {
            "covered_fraction": report.coverage.covered_fraction,
            "gap_cell_count": report.coverage.gap_cell_count,
        },
        "frames": frames_out,
        "issues": issues,
    })
    .to_string())
}

/// Model-level takeoff lines (rules FW-05 to CV-10) as the validated JSON envelope.
/// Earthworks need elevation grids, so they are not included here, and openings are
/// not in the neutral model yet, so none are deducted.
///
/// # Errors
///
/// Returns a message if the model JSON is invalid or a wall has no thickness.
pub fn qto_lines_json(model_json: &str) -> Result<String, String> {
    let project = parse_model_json(model_json)?;
    let lines = tpt_c_qto_rules_nz::model_rules(&project, &[], 2.0).map_err(|e| e.to_string())?;
    tpt_c_qto_export::to_json(&lines).map_err(|e| e.to_string())
}

/// Check a model against a declarative rule set (JSON data, so it crosses the
/// boundary unchanged). Returns the compliance report as JSON.
///
/// # Errors
///
/// Returns a message if the model or rule set JSON is invalid, or the rule set
/// is not valid (duplicate ids, non-finite limits, missing metadata).
pub fn verify_json(model_json: &str, rules_json: &str) -> Result<String, String> {
    let project = parse_model_json(model_json)?;
    let set = tpt_c_verify::declarative::DeclarativeRuleSet::from_json(rules_json)
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    let report = tpt_c_verify::verify(&project, &set);
    serde_json::to_string(&report).map_err(|e| e.to_string())
}

#[cfg(feature = "js")]
mod js_bindings {
    use wasm_bindgen::prelude::*;

    /// Parse IFC text into a neutral project model (WASM boundary).
    #[wasm_bindgen]
    pub fn parse_ifc(source: &str) -> Result<JsValue, JsValue> {
        let doc = super::parse(source).map_err(|e| e.to_string())?;
        let project = super::to_model(&doc).map_err(|e| e.to_string())?;
        serde_wasm_bindgen::to_value(&project).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Quantity takeoff over a neutral model JSON string (WASM boundary).
    #[wasm_bindgen]
    pub fn takeoff_json(model_json: &str) -> Result<JsValue, JsValue> {
        let summary = super::takeoff_summary(model_json).map_err(|e| JsValue::from_str(&e))?;
        serde_wasm_bindgen::to_value(&summary).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// glTF 2.0 JSON for a neutral model JSON string (WASM boundary).
    #[wasm_bindgen]
    pub fn export_gltf_json(model_json: &str) -> Result<String, JsValue> {
        super::gltf_json(model_json).map_err(|e| JsValue::from_str(&e))
    }

    /// Summary JSON for LAS, PLY, PCD, E57 or XYZ bytes (WASM boundary).
    #[wasm_bindgen]
    pub fn las_summary_json(data: &[u8]) -> Result<String, JsValue> {
        super::point_cloud_summary_json(data).map_err(|e| JsValue::from_str(&e))
    }

    /// Voxel-downsampled cloud JSON for point-cloud bytes (WASM boundary).
    #[wasm_bindgen]
    pub fn pointcloud_downsample(data: &[u8], cell: f64) -> Result<String, JsValue> {
        super::point_cloud_downsample_json(data, cell).map_err(|e| JsValue::from_str(&e))
    }

    /// Takeoff lines (model-level rules) as validated JSON (WASM boundary).
    #[wasm_bindgen]
    pub fn qto_lines_json_js(model_json: &str) -> Result<String, JsValue> {
        super::qto_lines_json(model_json).map_err(|e| JsValue::from_str(&e))
    }

    /// Declarative rule-set compliance report over model and rules JSON (WASM boundary).
    #[wasm_bindgen]
    pub fn verify_json_js(model_json: &str, rules_json: &str) -> Result<String, JsValue> {
        super::verify_json(model_json, rules_json).map_err(|e| JsValue::from_str(&e))
    }

    /// Capture QA over frame-pose JSON (WASM boundary).
    #[wasm_bindgen]
    pub fn capture_qa_json(
        frames_json: &str,
        ground_z: f64,
        grid_cell: f64,
    ) -> Result<String, JsValue> {
        super::capture_qa_json(frames_json, ground_z, grid_cell).map_err(|e| JsValue::from_str(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_result_ok() {
        let r: WasmResult<i32> = WasmResult::ok(42);
        assert!(r.ok);
        assert_eq!(r.value, Some(42));
        assert!(r.error.is_none());
    }

    fn sample_model_json() -> String {
        use tpt_c_core::ProjectId;
        use tpt_c_ids::IdFactory;
        let mut p = Project::new(ProjectId::nil(), "Demo");
        p.add_element(
            Element::new(IdFactory::element(), "W1", "Wall").with_property_set(
                PropertySet::new("Dims")
                    .with("Length", PropertyValue::Number(10.0))
                    .with("Height", PropertyValue::Number(3.0))
                    .with("Width", PropertyValue::Number(0.3)),
            ),
        );
        serde_json::to_string(&p).expect("serialize model")
    }

    #[test]
    fn las_fixture_summary_reports_points_and_bounds() {
        let bytes = include_bytes!("../../../test-data/las/three-points.las");
        let json: serde_json::Value =
            serde_json::from_str(&point_cloud_summary_json(bytes).unwrap()).unwrap();
        assert_eq!(json["point_count"], 3);
        assert!(json["bounds"]["min"].is_array());
    }

    #[test]
    fn point_cloud_formats_are_detected_from_their_bytes() {
        let pcd = include_bytes!("../../../test-data/pointcloud/cube.pcd");
        assert_eq!(read_point_cloud(pcd).unwrap().len(), 8);
        let ply = include_bytes!("../../../test-data/pointcloud/cube.ply");
        assert_eq!(read_point_cloud(ply).unwrap().len(), 8);
        let thinned: serde_json::Value =
            serde_json::from_str(&point_cloud_downsample_json(pcd, 0.5).unwrap()).unwrap();
        assert!(thinned["xyz"].as_array().unwrap().len() <= 8);
        assert!(read_point_cloud(&[0xff, 0xfe, 0x00]).is_err());
    }

    #[test]
    fn qto_lines_are_a_valid_envelope_for_a_model_without_quantities() {
        let json = sample_model_json();
        let out = qto_lines_json(&json).unwrap();
        tpt_c_qto_export::validate_json(&out).unwrap();
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["schema"], "tpt-qto-lines");
    }

    #[test]
    fn capture_qa_reports_a_missing_corner_gap() {
        let frame = |id: &str, x: f64, y: f64| {
            format!(
                r#"{{"id":"{id}","width":400,"height":300,"fx":500,"fy":500,"cx":200,"cy":150,
                   "rotation":[0,0,0,1],"position":[{x},{y},30]}}"#
            )
        };
        let json = format!(
            r#"{{"frames":[{},{},{}]}}"#,
            frame("a", 0.0, 0.0),
            frame("b", 10.0, 0.0),
            frame("c", 0.0, 10.0)
        );
        let out: serde_json::Value =
            serde_json::from_str(&capture_qa_json(&json, 0.0, 1.0).unwrap()).unwrap();
        assert_eq!(out["passed"], false);
        assert!(out["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["code"] == "gap"));
    }

    #[test]
    fn takeoff_summary_lists_each_element() {
        let summary = takeoff_summary(&sample_model_json()).expect("takeoff");
        let items = summary.as_array().expect("array");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["name"], "W1");
        assert!(items[0]["quantities"].is_array());
    }

    #[test]
    fn gltf_json_exports_a_scene() {
        let json = gltf_json(&sample_model_json()).expect("gltf");
        let value: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(value["asset"]["version"], "2.0");
    }

    #[test]
    fn invalid_model_json_is_an_error_not_a_panic() {
        assert!(takeoff_summary("{not json").is_err());
        assert!(gltf_json("[]").is_err());
    }

    #[test]
    fn wasm_result_err() {
        let r: WasmResult<i32> = WasmResult::err("boom");
        assert!(!r.ok);
        assert!(r.value.is_none());
        assert_eq!(r.error, Some("boom".to_string()));
    }
}
