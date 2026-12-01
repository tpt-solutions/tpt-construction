// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Export an IFC file's element geometry, with openings cut out, to a glTF file for the
//! static viewer in `web/index.html`.
//!
//! ```text
//! cargo run -p gltf-viewer -- [INPUT.ifc] [OUTPUT.gltf]
//! ```
//!
//! Without arguments it reads `test-data/ifc/extruded-walls-openings.ifc` and writes
//! `examples/gltf-viewer/web/model.gltf`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tpt_c_gltf::{export_meshes, MeshItem};
use tpt_c_ifc::{parse, subtract_openings, to_model};

/// One element's data, owned so that the glTF items can borrow it.
struct Owned {
    name: String,
    category: String,
    positions: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let input = args.first().map(PathBuf::from).unwrap_or_else(|| {
        root.join("..")
            .join("..")
            .join("test-data")
            .join("ifc")
            .join("extruded-walls-openings.ifc")
    });
    let output = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("web").join("model.gltf"));
    match run(&input, &output) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Read, cut, export and write. Returns a one-line summary.
fn run(input: &Path, output: &Path) -> Result<String, String> {
    let text =
        std::fs::read_to_string(input).map_err(|e| format!("read {}: {e}", input.display()))?;
    let doc = parse(&text).map_err(|e| format!("parse {}: {e}", input.display()))?;
    let project = to_model(&doc).map_err(|e| format!("convert {}: {e}", input.display()))?;
    let names: HashMap<_, _> = project
        .elements
        .iter()
        .map(|e| (e.id, (e.name.clone(), e.category.clone())))
        .collect();

    let report = subtract_openings(&doc);
    let mut owned = Vec::with_capacity(report.elements.len());
    for element in &report.elements {
        let (name, category) = names
            .get(&element.element)
            .cloned()
            .unwrap_or_else(|| ("element".to_string(), "Unknown".to_string()));
        let positions = element
            .mesh
            .vertices
            .iter()
            .map(|p| [p.x, p.y, p.z])
            .collect();
        let mut triangles = Vec::with_capacity(element.mesh.triangles.len());
        for t in &element.mesh.triangles {
            let mut tri = [0u32; 3];
            for (k, &i) in t.iter().enumerate() {
                tri[k] = u32::try_from(i).map_err(|_| "triangle index exceeds u32".to_string())?;
            }
            triangles.push(tri);
        }
        owned.push(Owned {
            name,
            category,
            positions,
            triangles,
        });
    }

    let items: Vec<MeshItem<'_>> = owned
        .iter()
        .map(|o| MeshItem {
            name: &o.name,
            category: &o.category,
            positions: &o.positions,
            triangles: &o.triangles,
        })
        .collect();
    let gltf = export_meshes(&items).map_err(|e| e.to_string())?;
    gltf.validate().map_err(|e| e.to_string())?;
    let json = gltf.to_json().map_err(|e| e.to_string())?;
    if let Some(dir) = output.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    std::fs::write(output, json).map_err(|e| format!("write {}: {e}", output.display()))?;

    let mut summary = format!("wrote {} element(s) to {}", owned.len(), output.display());
    for skipped in &report.skipped {
        summary.push_str(&format!("\nskipped: {skipped}"));
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixture_exports_two_walls_with_their_openings_cut() {
        let input = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("test-data")
            .join("ifc")
            .join("extruded-walls-openings.ifc");
        let output =
            std::env::temp_dir().join(format!("gltf-viewer-test-{}.gltf", std::process::id()));
        let message = run(&input, &output).expect("runs");
        assert!(message.starts_with("wrote 2 element(s)"), "{message}");
        assert!(!message.contains("skipped"), "{message}");
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&output).expect("written"))
                .expect("valid JSON");
        assert_eq!(json["asset"]["version"], "2.0");
        assert_eq!(json["nodes"].as_array().map(Vec::len), Some(2));
        let _ = std::fs::remove_file(&output);
    }
}
