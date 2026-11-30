# 13. Read DXF geometry

> **Crates used:** `tpt-c-dxf`

DXF is the ASCII drawing exchange format most CAD tools can export. It is a
flat list of group-code/value pairs. `tpt-c-dxf` parses the ENTITIES section
into typed entities (lines, polylines, circles, points, text) and flattens
the line-like ones into 3D segments that takeoff and clash checks can use.

## Cargo.toml

```toml
[dependencies]
tpt-c-dxf = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_dxf::{DxfDocument, DxfEntity};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A small ASCII DXF drawing: a grid line, a closed plan outline, a column
    // circle and a label. Real drawings are the same group-code/value pairs,
    // one code and one value per line.
    let dxf = "0\nSECTION\n2\nENTITIES\n\
               0\nLINE\n8\nGRID\n10\n0.0\n20\n0.0\n30\n0.0\n11\n12000.0\n21\n0.0\n31\n0.0\n\
               0\nLWPOLYLINE\n8\nSLAB\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n8000.0\n20\n0.0\n\
               10\n8000.0\n20\n6000.0\n10\n0.0\n20\n6000.0\n\
               0\nCIRCLE\n8\nCOLUMNS\n10\n4000.0\n20\n3000.0\n30\n0.0\n40\n300.0\n\
               0\nTEXT\n8\nLABELS\n10\n100.0\n20\n5800.0\n40\n250.0\n1\nLEVEL 00\n\
               0\nENDSEC\n0\nEOF\n";

    // Parse once. A document with no ENTITIES section is an error; unknown
    // entity types are kept as DxfEntity::Other instead of failing.
    let doc = DxfDocument::parse(dxf)?;
    println!("{} entities", doc.len());

    for entity in &doc.entities {
        match entity {
            DxfEntity::Line { start, end } => {
                println!("line from {:?} to {:?}", start, end);
            }
            DxfEntity::LwPolyline { points, closed } => {
                // Closed polylines: the segment list below adds the closing edge.
                println!("polyline with {} vertices, closed={}", points.len(), closed);
            }
            DxfEntity::Circle { center, radius } => {
                println!("circle at {:?} radius {}", center, radius);
            }
            DxfEntity::Text { p, text } => {
                println!("text {:?} at {:?}", text, p);
            }
            other => println!("other entity: {:?}", other),
        }
    }

    // Flatten everything line-like into 3D segments for takeoff or clash
    // checks. Circles are approximated by 24 chords.
    let segments = doc.segments();
    let total_length: f64 = segments
        .iter()
        .map(|(a, b)| {
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .sum();
    println!("{} segments, total length {:.1} drawing units", segments.len(), total_length);

    // A file without an ENTITIES section is rejected.
    let err = DxfDocument::parse("0\nSECTION\n2\nHEADER\n0\nENDSEC\n0\nEOF\n");
    println!("no ENTITIES section: {:?}", err.err());

    Ok(())
}
```

## Run it

```bash
cargo run
```

Output:

```text
4 entities
line from [0.0, 0.0, 0.0] to [12000.0, 0.0, 0.0]
polyline with 4 vertices, closed=true
circle at [4000.0, 3000.0] radius 300
text "LEVEL 00" at [100.0, 5800.0, 0.0]
29 segments, total length 41879.6 drawing units
no ENTITIES section: Some(NoEntities)
```

## How it works

1. `DxfDocument::parse` tokenizes the file into code/value pairs, then reads
   the entities between `SECTION` / `ENTITIES` and `ENDSEC`. A document with
   no ENTITIES section returns `DxfError::NoEntities`.
2. Unrecognised entity types are not errors. They come back as
   `DxfEntity::Other` with the entity name.
3. `segments()` returns `([x, y, z], [x, y, z])` pairs. A polyline gives one
   segment per edge (plus the closing edge when it is closed), and a circle
   becomes 24 chords. Z defaults to 0 for planar entities.
4. Coordinates are in the drawing's units. DXF does not carry units in the
   entities, so check the `$INSUNITS` header variable before you convert.

Known limitation: the tokenizer skips blank lines, so a group whose value is
an empty string (for example an empty TEXT) makes parsing fail with
`DxfError::BadGroupCode`. Clean such values out of the file first.
