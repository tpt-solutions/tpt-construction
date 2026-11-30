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
