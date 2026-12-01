# tpt-c-capture

Mobile photogrammetry and phone LiDAR capture: ingest and quality control before
any reconstruction runs. The crate reads capture metadata, checks the frames, and
georeferences them. It does not run structure-from-motion or multi-view stereo.

Part of the [tpt-construction](../../README.md) workspace.

## What it does

- `exif`: a minimal JPEG EXIF reader. It returns image size, focal length, 35 mm
  equivalent, sensor width (derived from the focal-plane resolution tags),
  orientation, capture time, and GPS. Every read is bounds-checked.
- `camera`: pinhole `Intrinsics` (projection, unprojection, scaling), `Pose`
  (camera-to-world, from an ARKit column-major transform or an ARCore quaternion),
  `Tracking` states, and `frames_from_json` for the frame schema documented in
  the module.
- `depth`: `DepthMap` (depth in metres along the optical axis, with optional
  confidence) back-projected to a `tpt_c_pointcloud::PointCloud`, filtered by
  confidence and depth range.
- `qa`: `assess` checks each frame for blur (variance of the Laplacian), exposure,
  ground sample distance, and tracking state. It projects each footprint onto the
  ground plane, measures overlap with each frame's best neighbour, and reports
  coverage gaps in an area of interest. Findings are `Issue`s with stable codes
  and actionable messages.
- `georef`: `georeference` fits a similarity transform (Umeyama scale and
  translation, Horn quaternion rotation) to ground-control points, with per-point
  and RMS residuals. It refuses fewer than three points and collinear sets.
- `manifest`: COLMAP `cameras.txt` and `images.txt` export (ARKit poses converted
  to OpenCV world-to-camera), and `points3D.txt` import as a point cloud.

## Limits

- JPEG pixels are not decoded. The QA functions take `GrayImage` buffers, which
  the caller decodes with its own library.
- The ground is a flat plane `z = ground_z`. Footprints of frames looking above
  the horizon are reported and left out of overlap and coverage.
- Overlap is computed for every pair of frames (O(n²)).
- Coverage uses the bounding box of the footprints unless an `area_of_interest`
  is given. The bounding box overstates coverage for irregular sites.
- EXIF principal point is assumed to be the image centre, with square pixels.
- Depth values are taken as z-depth. ARKit's depth convention is assumed, not
  verified against a device capture.

## Example

```rust
use tpt_c_capture::{camera::frames_from_json, qa::{assess, QaConfig}};

let frames = frames_from_json(&std::fs::read_to_string("frames.json")?)?;
let images = vec![None; frames.len()]; // or Some(GrayImage) per frame
let report = assess(&frames, &images, &QaConfig::default())?;
for issue in &report.issues {
    println!("{:?} {} {}", issue.severity, issue.code, issue.message);
}
```

## Minimum supported Rust version

Stable Rust 1.86+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
