# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `exif::read_exif`: minimal JPEG EXIF reader (image size, focal length, 35 mm
  equivalent, sensor width from focal-plane resolution, orientation, capture time,
  GPS). Bounds-checked throughout.
- `camera`: `Intrinsics` (projection, unprojection, EXIF and scaled constructors),
  `Pose` (ARKit column-major transform and ARCore quaternion), `Tracking`, `Frame`,
  and `frames_from_json`.
- `depth`: `DepthMap` with confidence and `depth_to_points`, producing a
  `PointCloud` from z-depth values.
- `qa::assess`: blur, exposure, GSD, tracking, ground footprints, pairwise overlap,
  and coverage gaps, returned as a `QaReport` of `Issue`s with stable codes.
- `georef::georeference`: Umeyama similarity transform with a Horn quaternion
  rotation, and RMS residuals.
- `manifest`: COLMAP `cameras.txt` and `images.txt` export, and `points3D.txt`
  import into a point cloud.
