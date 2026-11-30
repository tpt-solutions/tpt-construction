# 15. Export glTF for a web viewer

> **Crates used:** `tpt-c-gltf`, `tpt-c-model`, `tpt-c-ids`, `tpt-c-core`

glTF 2.0 is the standard for 3D on the web. `tpt-c-gltf` turns a neutral
`Project` into a glTF scene. Each element becomes a node that points at one
shared unit-cube mesh, scaled to the element's `Length`, `Height` and
`Width` properties. The element's name, category and classification go into
`extras`. The result is a single JSON file, with the geometry embedded as a
base64 data URI, that `<model-viewer>` or three.js can load directly.

The neutral model carries no triangle soup, so this is a bounding-box
preview, not a full mesh export.

## Cargo.toml

```toml
[dependencies]
tpt-c-core = "0.1"
tpt-c-gltf = "0.1"
tpt-c-ids = "0.1"
tpt-c-model = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_core::ProjectId;
use tpt_c_gltf::export;
use tpt_c_ids::IdFactory;
use tpt_c_model::{Element, Project, PropertySet, PropertyValue};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Two walls. Length, Height and Width come from a property set; the
    // exporter scales the shared unit-cube mesh to those dimensions.
    let mut project = Project::new(ProjectId::nil(), "Riverside Outbuilding");
    for (name, length, height) in [("W-01", 10.0, 3.0), ("W-02", 6.5, 3.0)] {
        project.add_element(
            Element::new(IdFactory::deterministic_element(name), name, "Wall")
                .with_property_set(
                    PropertySet::new("Dimensions")
                        .with("Length", PropertyValue::Number(length))
                        .with("Height", PropertyValue::Number(height))
                        .with("Width", PropertyValue::Number(0.3)),
                ),
        );
    }

    // Build the glTF document, check it, and serialise to pretty JSON.
    // to_json also runs validate(), so NaN or infinite dimensions are
    // reported as GltfError::NonFinite instead of written out.
    let doc = export(&project);
    let json = doc.to_json()?;

    // A self-contained .gltf file: the geometry buffer is a base64 data URI,
    // so no sidecar .bin is needed. Open it in any glTF viewer, or load it
    // into <model-viewer> or three.js.
    std::fs::write("riverside.gltf", &json)?;

    println!("glTF {} from generator {:?}", doc.asset.version, doc.asset.generator);
    println!("{} nodes ({} elements + scene root)", doc.nodes.len(), doc.nodes.len() - 1);
    for node in &doc.nodes {
        if let Some(scale) = node.scale {
            println!(
                "  {:<5} scale [{}, {}, {}]",
                node.name, scale[0], scale[1], scale[2]
            );
        }
    }
    println!("wrote riverside.gltf ({} bytes)", json.len());

    Ok(())
}
```

## Run it

```bash
cargo run
```

Output:

```text
glTF 2.0 from generator "tpt-c-gltf"
3 nodes (2 elements + scene root)
  W-01  scale [10, 3, 0.3]
  W-02  scale [6.5, 3, 0.3]
wrote riverside.gltf (1845 bytes)
```

The program also writes `riverside.gltf` to the current directory. Open it
in any glTF viewer, or point a web viewer such as `<model-viewer>` or three.js
at the file.

## How it works

1. `export` builds the document. Each element gets a node. The node's
   `scale` comes from its dimensions, and an element with no dimensions
   falls back to a 1 × 1 × 1 cube.
2. `to_json` calls `validate` first. Any NaN or infinite value in a scale,
   translation or bounds field returns `GltfError::NonFinite { field }`.
   Serialisation failures return `GltfError::Json`.
3. The `scene` root node is the last entry in `nodes`, after the elements.
4. Dimensions are read by name from the element's property sets
   (case-insensitive). `Length` maps to X, `Height` to Y and `Width` to Z,
   so the output is in the same units as the model.
