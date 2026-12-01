// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Phone LiDAR and ToF depth maps back-projected to a point cloud.
//!
//! A depth map holds one z-depth per pixel, in metres, measured along the
//! camera's optical axis (not the Euclidean range). Each pixel can carry a
//! confidence value. ARKit reports confidence as 0 (low), 1 (medium) and 2 (high).
//! Pixels below the configured minimum, non-finite depths, and depths outside the
//! configured range are dropped.

use tpt_c_pointcloud::{Point, PointCloud};

use crate::camera::{Intrinsics, Pose};
use crate::CaptureError;

/// A depth map with an optional per-pixel confidence.
#[derive(Clone, Debug, PartialEq)]
pub struct DepthMap {
    width: usize,
    height: usize,
    depth: Vec<f32>,
    confidence: Option<Vec<u8>>,
}

impl DepthMap {
    /// Build a depth map from row-major values.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureError::Invalid`] if the size is zero or a value array has the
    /// wrong length.
    pub fn new(
        width: usize,
        height: usize,
        depth: Vec<f32>,
        confidence: Option<Vec<u8>>,
    ) -> Result<Self, CaptureError> {
        if width == 0 || height == 0 {
            return Err(CaptureError::Invalid(
                "depth map size must be non-zero".into(),
            ));
        }
        let n = width
            .checked_mul(height)
            .ok_or_else(|| CaptureError::Invalid("depth map is too large".into()))?;
        if depth.len() != n {
            return Err(CaptureError::Invalid(format!(
                "depth has {} values for {width}×{height} pixels",
                depth.len()
            )));
        }
        if let Some(c) = &confidence {
            if c.len() != n {
                return Err(CaptureError::Invalid(format!(
                    "confidence has {} values for {width}×{height} pixels",
                    c.len()
                )));
            }
        }
        Ok(DepthMap {
            width,
            height,
            depth,
            confidence,
        })
    }

    /// Map width in pixels.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Map height in pixels.
    pub fn height(&self) -> usize {
        self.height
    }
}

/// Filters applied when back-projecting a depth map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthConfig {
    /// Smallest confidence kept, when the map carries confidence. The default is 2,
    /// which is ARKit's high confidence.
    pub min_confidence: u8,
    /// Nearest depth kept, in metres.
    pub min_depth: f32,
    /// Farthest depth kept, in metres.
    pub max_depth: f32,
}

impl Default for DepthConfig {
    fn default() -> Self {
        DepthConfig {
            min_confidence: 2,
            min_depth: 0.1,
            max_depth: 10.0,
        }
    }
}

/// Back-project a depth map into world coordinates.
///
/// The intrinsics are those of the colour image. If the depth map has a different
/// size, they are scaled to it. Each kept pixel `(u, v)` with depth `d` maps to the
/// camera point `((u - cx) d / fx, -(v - cy) d / fy, -d)`, which is then moved
/// into world coordinates by `pose`. Points carry no colour, intensity or
/// classification, because depth maps do not supply them.
///
/// # Errors
///
/// Returns [`CaptureError::Invalid`] for invalid intrinsics or a depth range where
/// `min_depth` is negative or not below `max_depth`.
pub fn depth_to_points(
    map: &DepthMap,
    intrinsics: &Intrinsics,
    pose: &Pose,
    cfg: &DepthConfig,
) -> Result<PointCloud, CaptureError> {
    intrinsics.validate()?;
    if !(cfg.min_depth.is_finite() && cfg.max_depth.is_finite())
        || cfg.min_depth < 0.0
        || cfg.min_depth >= cfg.max_depth
    {
        return Err(CaptureError::Invalid(
            "depth range must satisfy 0 <= min < max".into(),
        ));
    }
    let k = intrinsics.scaled_to(map.width as u32, map.height as u32);
    let mut cloud = PointCloud::new();
    for v in 0..map.height {
        for u in 0..map.width {
            let i = v * map.width + u;
            let d = map.depth[i];
            if !d.is_finite() || d < cfg.min_depth || d > cfg.max_depth {
                continue;
            }
            if let Some(conf) = &map.confidence {
                if conf[i] < cfg.min_confidence {
                    continue;
                }
            }
            let d = f64::from(d);
            let cam = [
                (u as f64 + 0.5 - k.cx) * d / k.fx,
                -(v as f64 + 0.5 - k.cy) * d / k.fy,
                -d,
            ];
            let xyz = pose.to_world(cam);
            // Coordinates derived from finite inputs stay finite, but push still
            // checks, so a bad pose surfaces as an error rather than a bad cloud.
            cloud
                .push(Point {
                    xyz,
                    ..Point::default()
                })
                .map_err(|e| CaptureError::Invalid(e.to_string()))?;
        }
    }
    Ok(cloud)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k() -> Intrinsics {
        Intrinsics {
            fx: 2.0,
            fy: 2.0,
            cx: 1.0,
            cy: 1.0,
            width: 2,
            height: 2,
        }
    }

    #[test]
    fn centre_pixel_back_projects_straight_down_the_axis() {
        // A 2×2 map, all depth 5 m, camera 3 m above the origin. The identity
        // rotation keeps the camera's -z axis on world -z, so it looks down.
        let pose = Pose {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            position: [0.0, 0.0, 3.0],
        };
        let map = DepthMap::new(2, 2, vec![5.0; 4], None).unwrap();
        let cloud = depth_to_points(&map, &k(), &pose, &DepthConfig::default()).unwrap();
        assert_eq!(cloud.len(), 4);
        // Pixel centres sit at (0.5, 0.5) etc., so the points are symmetric about
        // the optical axis: their mean is the axis point at depth 5, i.e. z = -2.
        let mean: [f64; 3] = cloud.xyz().iter().fold([0.0; 3], |mut a, p| {
            for k in 0..3 {
                a[k] += p[k] / 4.0;
            }
            a
        });
        assert!(mean[0].abs() < 1e-12 && mean[1].abs() < 1e-12, "{mean:?}");
        assert!((mean[2] - (3.0 - 5.0)).abs() < 1e-12, "{mean:?}");
    }

    #[test]
    fn confidence_depth_range_and_non_finite_values_filter_points() {
        let pose = Pose {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            position: [0.0; 3],
        };
        let map =
            DepthMap::new(2, 2, vec![1.0, f32::NAN, 50.0, 2.0], Some(vec![2, 2, 2, 1])).unwrap();
        let cloud = depth_to_points(&map, &k(), &pose, &DepthConfig::default()).unwrap();
        // NaN dropped, 50 m beyond max, and the last pixel fails confidence 2.
        assert_eq!(cloud.len(), 1);
    }

    #[test]
    fn mismatched_buffers_and_bad_ranges_are_rejected() {
        assert!(DepthMap::new(2, 2, vec![1.0; 3], None).is_err());
        assert!(DepthMap::new(2, 2, vec![1.0; 4], Some(vec![0; 3])).is_err());
        assert!(DepthMap::new(0, 2, vec![], None).is_err());
        let map = DepthMap::new(2, 2, vec![1.0; 4], None).unwrap();
        let pose = Pose {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            position: [0.0; 3],
        };
        let bad = DepthConfig {
            min_depth: 5.0,
            max_depth: 1.0,
            ..DepthConfig::default()
        };
        assert!(depth_to_points(&map, &k(), &pose, &bad).is_err());
    }
}
