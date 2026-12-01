// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! COLMAP text interchange.
//!
//! Export: [`colmap_cameras_txt`] and [`colmap_images_txt`] write a capture set in
//! the COLMAP text layout (one PINHOLE camera per frame). COLMAP uses OpenCV axes
//! (x right, y down, z forward) and world-to-camera poses, so this module converts
//! from ARKit camera-to-world poses first.
//!
//! Import: [`colmap_points3d_from_txt`] reads a `points3D.txt` produced by COLMAP or
//! a compatible SfM tool into a [`PointCloud`], keeping position and colour.

use tpt_c_pointcloud::{Point, PointCloud};

use crate::camera::Frame;
use crate::linalg::{mat3_mul, mat_to_quat, transpose};
use crate::CaptureError;

/// ARKit camera axes to OpenCV camera axes: flip y and z.
const ARKIT_TO_OPENCV: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]];

/// The `cameras.txt` body: one PINHOLE camera per frame, numbered from 1 in frame
/// order. Parameters are `fx fy cx cy`.
pub fn colmap_cameras_txt(frames: &[Frame]) -> String {
    let mut out = String::from(
        "# Camera list with one line of data per camera:\n\
         #   CAMERA_ID, MODEL, WIDTH, HEIGHT, PARAMS[]\n",
    );
    for (i, f) in frames.iter().enumerate() {
        let k = &f.intrinsics;
        out.push_str(&format!(
            "{} PINHOLE {} {} {} {} {} {}\n",
            i + 1,
            k.width,
            k.height,
            k.fx,
            k.fy,
            k.cx,
            k.cy
        ));
    }
    out
}

/// The `images.txt` body: each frame's world-to-camera pose as a quaternion
/// `QW QX QY QZ` and translation `TX TY TZ`, with its camera id and image name.
/// Each image is followed by an empty line, because this crate writes no 2D points.
pub fn colmap_images_txt(frames: &[Frame]) -> String {
    let mut out = String::from(
        "# Image list with two lines of data per image:\n\
         #   IMAGE_ID, QW, QX, QY, QZ, TX, TY, TZ, CAMERA_ID, NAME\n\
         #   POINTS2D[] as (X, Y, POINT3D_ID)\n",
    );
    for (i, f) in frames.iter().enumerate() {
        // R_c2w (ARKit) → R_c2w (OpenCV), then invert to world-to-camera.
        let c2w_cv = mat3_mul(&f.pose.rotation, &ARKIT_TO_OPENCV);
        let w2c = transpose(&c2w_cv);
        let c = f.pose.position;
        let rc = crate::linalg::mat3_mul_vec(&w2c, c);
        let t = [-rc[0], -rc[1], -rc[2]];
        let q = mat_to_quat(&w2c);
        let name = f.image.clone().unwrap_or_else(|| format!("{}.jpg", f.id));
        out.push_str(&format!(
            "{} {} {} {} {} {} {} {} {} {}\n\n",
            i + 1,
            q[0],
            q[1],
            q[2],
            q[3],
            t[0],
            t[1],
            t[2],
            i + 1,
            name
        ));
    }
    out
}

/// Read a COLMAP `points3D.txt` body into a point cloud.
///
/// Each data line is `POINT3D_ID X Y Z R G B ERROR TRACK...`. Colour is scaled from
/// 8-bit to 16-bit. Lines starting with `#` and blank lines are skipped.
///
/// # Errors
///
/// Returns [`CaptureError::Colmap`] for a line with too few fields or a value that
/// does not parse, and [`CaptureError::Invalid`] for a non-finite coordinate.
pub fn colmap_points3d_from_txt(text: &str) -> Result<PointCloud, CaptureError> {
    let mut cloud = PointCloud::new();
    for (no, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 7 {
            return Err(CaptureError::Colmap(format!(
                "line {}: expected at least 7 fields, found {}",
                no + 1,
                f.len()
            )));
        }
        let num = |i: usize| -> Result<f64, CaptureError> {
            f[i].parse::<f64>().map_err(|_| {
                CaptureError::Colmap(format!("line {}: `{}` is not a number", no + 1, f[i]))
            })
        };
        let xyz = [num(1)?, num(2)?, num(3)?];
        let rgb8 = [num(4)?, num(5)?, num(6)?];
        let rgb = rgb8.map(|c| (c.clamp(0.0, 255.0).round() as u16) * 257);
        cloud
            .push(Point {
                xyz,
                rgb: Some(rgb),
                ..Point::default()
            })
            .map_err(|e| CaptureError::Invalid(e.to_string()))?;
    }
    Ok(cloud)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{Intrinsics, Pose, Tracking};

    fn frame(pos: [f64; 3], rotation: [[f64; 3]; 3]) -> Frame {
        Frame {
            id: "f1".into(),
            image: None,
            intrinsics: Intrinsics {
                fx: 100.0,
                fy: 100.0,
                cx: 50.0,
                cy: 40.0,
                width: 100,
                height: 80,
            },
            pose: Pose {
                rotation,
                position: pos,
            },
            tracking: Tracking::Normal,
        }
    }

    /// Read the camera centre back out of an images.txt line: C = -Rᵀ t.
    fn centre_from_images_txt(text: &str) -> [f64; 3] {
        let line = text
            .lines()
            .find(|l| !l.starts_with('#') && !l.trim().is_empty())
            .unwrap();
        let v: Vec<f64> = line
            .split_whitespace()
            .skip(1)
            .take(7)
            .map(|s| s.parse().unwrap())
            .collect();
        let q = [v[0], v[1], v[2], v[3]];
        let t = [v[4], v[5], v[6]];
        let r = crate::linalg::quat_to_mat(q);
        let rt = transpose(&r);
        let c = crate::linalg::mat3_mul_vec(&rt, t);
        [-c[0], -c[1], -c[2]]
    }

    #[test]
    fn images_txt_round_trips_the_camera_centre() {
        // A camera with a yawed ARKit rotation, 12 m above the origin.
        let yaw = 0.3f64;
        let rot = [
            [yaw.cos(), -yaw.sin(), 0.0],
            [yaw.sin(), yaw.cos(), 0.0],
            [0.0, 0.0, 1.0],
        ];
        let f = frame([3.0, -2.0, 12.0], rot);
        let c = centre_from_images_txt(&colmap_images_txt(&[f]));
        for k in 0..3 {
            assert!((c[k] - [3.0, -2.0, 12.0][k]).abs() < 1e-9, "{c:?}");
        }
    }

    #[test]
    fn nadir_camera_points_along_positive_z_in_colmap() {
        // ARKit identity looks down (-z). In OpenCV the same camera looks down too,
        // so the world-to-camera rotation must map world -z onto camera +z.
        let f = frame(
            [0.0, 0.0, 10.0],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        );
        let text = colmap_images_txt(&[f]);
        let line = text
            .lines()
            .find(|l| !l.starts_with('#') && !l.trim().is_empty())
            .unwrap();
        let v: Vec<f64> = line
            .split_whitespace()
            .skip(1)
            .take(4)
            .map(|s| s.parse().unwrap())
            .collect();
        let r = crate::linalg::quat_to_mat([v[0], v[1], v[2], v[3]]);
        let world_down = [0.0, 0.0, -1.0];
        let cam = crate::linalg::mat3_mul_vec(&r, world_down);
        assert!((cam[2] - 1.0).abs() < 1e-9, "{cam:?}");
    }

    #[test]
    fn cameras_txt_lists_pinhole_parameters() {
        let f = frame(
            [0.0; 3],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        );
        let text = colmap_cameras_txt(&[f]);
        assert!(text.contains("1 PINHOLE 100 80 100 100 50 40"), "{text}");
    }

    #[test]
    fn points3d_import_keeps_position_and_scales_colour() {
        let text = "# POINT3D_ID X Y Z R G B ERROR TRACK[] (IMAGE_ID, POINT2D_IDX)\n\
                    1 1.5 2.5 3.5 255 0 128 0.1 2 (1, 0) (2, 3)\n\n\
                    2 -1 0 4 10 20 30 0.2 1 (1, 1)\n";
        let cloud = colmap_points3d_from_txt(text).unwrap();
        assert_eq!(cloud.xyz(), &[[1.5, 2.5, 3.5], [-1.0, 0.0, 4.0]]);
        assert_eq!(cloud.rgb().unwrap()[0], [65535, 0, 128 * 257]);
        assert!(matches!(
            colmap_points3d_from_txt("1 2 3\n"),
            Err(CaptureError::Colmap(_))
        ));
        assert!(matches!(
            colmap_points3d_from_txt("1 x 2 3 0 0 0 0 0\n"),
            Err(CaptureError::Colmap(_))
        ));
    }
}
