# 22. Phone capture: quality control and georeferencing

> **Crates used:** `tpt-c-capture`

A phone survey gives you frames with a pose each, from ARKit or ARCore. Before
reconstruction, check the frames for overlap, coverage and tracking, and where you
have decoded images, for blur and exposure. Then fit the capture to surveyed
ground-control points and export it in COLMAP's layout. This recipe builds its
frames inline, so it runs without files. In a project, replace the constant with
`std::fs::read_to_string("frames.json")?`.

This crate does not decode JPEG. Decode each image with your own library and pass
grayscale buffers. The recipe passes no images, so its QA covers poses only.

## Cargo.toml

```toml
[dependencies]
tpt-c-capture = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_capture::{
    camera::frames_from_json,
    georef::{georeference, GroundControlPoint},
    manifest::{colmap_cameras_txt, colmap_images_txt},
    qa::{assess, QaConfig, Severity},
};

/// Three nadir frames 30 m above a 10 m grid. The grid's far corner is not
/// covered, so the coverage check has something to report. Poses are ARKit
/// camera-to-world. The first uses a column-major transform, the others a quaternion.
const FRAMES: &str = r#"{"frames":[
  {"id":"IMG_0001","width":400,"height":300,"fx":500,"fy":500,"cx":200,"cy":150,
   "transform":[1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,30,1]},
  {"id":"IMG_0002","width":400,"height":300,"fx":500,"fy":500,"cx":200,"cy":150,
   "rotation":[0,0,0,1],"position":[10,0,30]},
  {"id":"IMG_0003","width":400,"height":300,"fx":500,"fy":500,"cx":200,"cy":150,
   "rotation":[0,0,0,1],"position":[0,10,30],"tracking":"limited"}
]}"#;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let frames = frames_from_json(FRAMES)?;

    // 1. Quality control. No images are supplied, so blur and exposure are skipped.
    let no_images = vec![None; frames.len()];
    let report = assess(&frames, &no_images, &QaConfig::default())?;
    for issue in &report.issues {
        let tag = match issue.severity {
            Severity::Error => "ERROR",
            Severity::Warning => "warn ",
        };
        let frame = issue.frame.as_deref().unwrap_or("-");
        println!("{tag} [{}] {frame}: {}", issue.code, issue.message);
    }
    println!(
        "covered {:.1}% of the survey area; passed: {}",
        report.coverage.covered_fraction * 100.0,
        report.passed()
    );

    // 2. Georeference. Four surveyed points fix the similarity transform from local
    //    metres to a projected CRS. Here: a 90° turn, a 1.5× scale and an offset.
    let to_crs = |p: [f64; 3]| {
        [-1.5 * p[1] + 1_750_000.0, 1.5 * p[0] + 5_900_000.0, 1.5 * p[2]]
    };
    let local_points = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0], [10.0, 10.0, 2.0]];
    let gcps: Vec<GroundControlPoint> = local_points
        .into_iter()
        .map(|local| GroundControlPoint {
            local,
            target: to_crs(local),
        })
        .collect();
    let fit = georeference(&gcps, true)?;
    println!(
        "georeference scale {:.4}, RMS residual {:.6} m",
        fit.scale, fit.rms_residual
    );
    println!("camera 1 in CRS: {:?}", fit.apply(frames[0].pose.position));

    // 3. Export to COLMAP's text layout for a reconstruction tool.
    println!("cameras.txt:\n{}", colmap_cameras_txt(&frames));
    let images = colmap_images_txt(&frames);
    println!(
        "images.txt (first lines):\n{}",
        images.lines().take(4).collect::<Vec<_>>().join("\n")
    );
    Ok(())
}
```

## What to expect

Three frames on a 10 m grid leave the far corner uncovered, about 10% of the
area. The report therefore has a `gap` error, and `passed` is `false`. The third
frame is marked `limited`, which gives a `tracking-limited` warning. It also shares
only 44% of its footprint with a neighbour, below the 50% default, so it gets a
`low-overlap` warning. The georeference recovers the synthetic
transform, so its RMS residual is near zero. The COLMAP export has one PINHOLE
camera per frame, and an images list with world-to-camera quaternions.

## Notes

- The ground plane is `z = 0` by default. Set `QaConfig::ground_z` for a site
  whose survey datum is elsewhere.
- With decoded images, pass `Some(GrayImage::new(width, height, pixels)?)` per frame.
  Blur uses the variance of the Laplacian, with a default threshold of 100.
- Read EXIF with `tpt_c_capture::exif::read_exif` from the raw JPEG bytes. It gives
  the focal length, sensor width and GPS, for cross-checking the frame intrinsics.
