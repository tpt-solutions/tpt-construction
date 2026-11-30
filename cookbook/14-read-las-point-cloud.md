# 14. Read a LAS point cloud

> **Crates used:** `tpt-c-las`

A LAS file is the ASPRS binary format laser scanners and photogrammetry
tools write. `tpt-c-las` parses the public header and the point records of
uncompressed point formats 0 to 3 (LAS 1.4 headers are not supported) and gives you real-world
coordinates and ASPRS classification codes. This recipe builds a tiny LAS
file in memory so it runs without a survey on disk. In a project, replace
`build_las` with `std::fs::read("survey.las")?`.

## Cargo.toml

```toml
[dependencies]
tpt-c-las = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_las::{approximate_volume, classification, read_las, LasError};

/// Size of the ASPRS LAS 1.2 public header block, in bytes.
const HEADER_SIZE: u32 = 227;

/// Build a LAS 1.2 file in memory: a public header followed by point records
/// (point data format 0, 20 bytes per record). A real survey would come from
/// a file on disk, read with std::fs::read.
fn build_las(points: &[(i32, i32, i32, u16, u8)]) -> Vec<u8> {
    let scale: f64 = 0.01; // 1 cm resolution
    let mut b = Vec::new();
    b.extend_from_slice(b"LASF");
    b.extend_from_slice(&[0u8; 2 + 2 + 16]); // source id, encoding, GUID
    b.extend_from_slice(&[1, 2]); // version 1.2
    b.extend_from_slice(&[0u8; 32 + 32 + 2 + 2]); // system, software, creation day and year
    b.extend_from_slice(&(HEADER_SIZE as u16).to_le_bytes()); // header size
    b.extend_from_slice(&HEADER_SIZE.to_le_bytes()); // offset to point data
    b.extend_from_slice(&0u32.to_le_bytes()); // number of VLRs
    b.push(0); // point data record format 0
    b.extend_from_slice(&20u16.to_le_bytes()); // record length
    b.extend_from_slice(&(points.len() as u32).to_le_bytes());
    b.extend_from_slice(&[0u8; 20]); // points by return (legacy)
    for _ in 0..3 {
        b.extend_from_slice(&scale.to_le_bytes()); // x/y/z scale
    }
    for _ in 0..3 {
        b.extend_from_slice(&0.0f64.to_le_bytes()); // x/y/z offset
    }
    // Bounds in ASPRS order: max X, min X, max Y, min Y, max Z, min Z.
    for v in [80.0, 0.0, 60.0, 0.0, 12.0, 0.0] {
        b.extend_from_slice(&f64::to_le_bytes(v));
    }
    assert_eq!(b.len(), HEADER_SIZE as usize);

    for &(xi, yi, zi, intensity, class) in points {
        b.extend_from_slice(&xi.to_le_bytes());
        b.extend_from_slice(&yi.to_le_bytes());
        b.extend_from_slice(&zi.to_le_bytes());
        b.extend_from_slice(&intensity.to_le_bytes());
        b.push(0x11); // return 1 of 1
        b.push(class); // ASPRS classification
        b.extend_from_slice(&[0u8; 4]); // scan angle, user data, point source id
    }
    b
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Integer coordinates are multiplied by the scale (0.01) to get metres.
    let file = build_las(&[
        (1000, 2000, 150, 800, classification::GROUND),
        (4500, 2500, 320, 640, classification::BUILDING),
        (7999, 5999, 1200, 90, classification::HIGH_VEGETATION),
        (3200, 1800, 40, 500, classification::ROAD_SURFACE),
    ]);

    let (header, points) = read_las(&file)?;
    println!(
        "LAS {}.{}, format {}, {} points, record length {}",
        header.version_major,
        header.version_minor,
        header.point_format,
        header.point_count,
        header.point_record_length,
    );
    println!(
        "bounds x {:.2}..{:.2}  y {:.2}..{:.2}  z {:.2}..{:.2}",
        header.min[0], header.max[0], header.min[1], header.max[1], header.min[2], header.max[2],
    );
    println!("header bounding-box volume: {:.1} m^3", approximate_volume(&header));

    // Count points per ASPRS class and find the highest point.
    let ground = points
        .iter()
        .filter(|p| p.classification == classification::GROUND)
        .count();
    let highest = points
        .iter()
        .max_by(|a, b| a.z.total_cmp(&b.z))
        .expect("at least one point");
    println!("{} ground point(s) of {}", ground, points.len());
    println!(
        "highest point: ({:.2}, {:.2}, {:.2}) class {} intensity {}",
        highest.x, highest.y, highest.z, highest.classification, highest.intensity,
    );

    // A truncated file is an error value, not a panic.
    let err = read_las(&file[..100]).unwrap_err();
    assert_eq!(err, LasError::Truncated);
    println!("truncated file: {err}");

    Ok(())
}
```

## Run it

```bash
cargo run
```

Output:

```text
LAS 1.2, format 0, 4 points, record length 20
bounds x 0.00..80.00  y 0.00..60.00  z 0.00..12.00
header bounding-box volume: 57600.0 m^3
1 ground point(s) of 4
highest point: (79.99, 59.99, 12.00) class 5 intensity 90
truncated file: truncated LAS data
```

## How it works

1. `read_las` checks the `LASF` signature, reads the header, and then decodes
   each point record. Coordinates are stored as scaled integers, so the
   reader multiplies by the header's scale and adds the offset. The
   `(x, y, z)` values it returns are already in metres.
2. Classification uses the ASPRS codes in `tpt_c_las::classification`
   (2 = ground, 6 = building, 5 = high vegetation, and so on). The reader
   masks off the flag bits, so only the class number is returned.
3. `approximate_volume` returns the volume of the header's bounding box. It
   is not a volume computed from the points, so use it only as a rough
   envelope.
4. Malformed input comes back as `LasError` (`BadSignature`, `Truncated`,
   `UnsupportedFormat`, and so on). It does not panic.

Not supported yet: LAZ (compressed) files, LAS 1.4 headers, and writing.
