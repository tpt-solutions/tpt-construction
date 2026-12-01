// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pinhole camera model, capture frames, and frame-JSON import.
//!
//! Camera coordinates follow ARKit: x right, y up, and the optical axis along -z,
//! so a point in front of the camera has negative z. Pixel `(0, 0)` is the top-left
//! corner of the image.
//!
//! The frame JSON accepted by [`frames_from_json`] is this crate's own schema,
//! which an app exports from ARKit or ARCore data:
//!
//! ```json
//! {"frames": [{
//!     "id": "IMG_0001",
//!     "image": "IMG_0001.jpg",
//!     "width": 4032, "height": 3024,
//!     "fx": 3200.0, "fy": 3200.0, "cx": 2016.0, "cy": 1512.0,
//!     "transform": [/* 16 numbers, column-major camera-to-world, ARKit */],
//!     "tracking": "normal"
//! }]}
//! ```
//!
//! ARCore style poses can be given as `"rotation": [x, y, z, w]` and
//! `"position": [x, y, z]` in place of `"transform"`. `"tracking"` is `normal`,
//! `limited` or `notAvailable` (`not_available` is also accepted), and it defaults
//! to `normal`.

use serde::Deserialize;

use crate::linalg::{mat3_mul_vec, quat_to_mat};
use crate::CaptureError;

/// Pinhole intrinsics in pixels, for an image of `width` × `height`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Intrinsics {
    /// Focal length along x, in pixels.
    pub fx: f64,
    /// Focal length along y, in pixels.
    pub fy: f64,
    /// Principal point x, in pixels.
    pub cx: f64,
    /// Principal point y, in pixels.
    pub cy: f64,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
}

impl Intrinsics {
    /// Check that the focal lengths are finite and positive, the size is non-zero,
    /// and the principal point is finite.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureError::Invalid`] describing the first failing check.
    pub fn validate(&self) -> Result<(), CaptureError> {
        if !(self.fx.is_finite() && self.fx > 0.0 && self.fy.is_finite() && self.fy > 0.0) {
            return Err(CaptureError::Invalid(
                "focal lengths must be finite and positive".into(),
            ));
        }
        if !(self.cx.is_finite() && self.cy.is_finite()) {
            return Err(CaptureError::Invalid(
                "principal point must be finite".into(),
            ));
        }
        if self.width == 0 || self.height == 0 {
            return Err(CaptureError::Invalid("image size must be non-zero".into()));
        }
        Ok(())
    }

    /// Intrinsics from EXIF: focal length in pixels from the physical focal length
    /// and sensor width, with the principal point at the image centre and square
    /// pixels. Falls back to the 35 mm equivalent over a 36 mm sensor width.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureError::Invalid`] if the image size or a focal length is
    /// missing.
    pub fn from_exif(exif: &crate::ExifInfo) -> Result<Self, CaptureError> {
        let width = exif
            .image_width
            .ok_or_else(|| CaptureError::Invalid("EXIF has no image width".into()))?;
        let height = exif
            .image_height
            .ok_or_else(|| CaptureError::Invalid("EXIF has no image height".into()))?;
        let f_px = if let (Some(f), Some(sensor)) = (exif.focal_length_mm, exif.sensor_width_mm) {
            f / sensor * f64::from(width)
        } else if let Some(f35) = exif.focal_length_35mm {
            f35 / 36.0 * f64::from(width)
        } else {
            return Err(CaptureError::Invalid(
                "EXIF has neither sensor width nor 35 mm equivalent focal length".into(),
            ));
        };
        let intrinsics = Intrinsics {
            fx: f_px,
            fy: f_px,
            cx: f64::from(width) / 2.0,
            cy: f64::from(height) / 2.0,
            width,
            height,
        };
        intrinsics.validate()?;
        Ok(intrinsics)
    }

    /// Project a camera-frame point to pixel coordinates. Returns `None` if the point
    /// is not in front of the camera (`z >= 0`).
    pub fn project(&self, p: [f64; 3]) -> Option<[f64; 2]> {
        if p[2] >= 0.0 {
            return None;
        }
        let d = -p[2];
        Some([self.cx + self.fx * p[0] / d, self.cy - self.fy * p[1] / d])
    }

    /// Unit ray direction in the camera frame through pixel `(u, v)`.
    pub fn unproject_direction(&self, u: f64, v: f64) -> [f64; 3] {
        let x = (u - self.cx) / self.fx;
        let y = -(v - self.cy) / self.fy;
        let len = (x * x + y * y + 1.0).sqrt();
        [x / len, y / len, -1.0 / len]
    }

    /// Scale intrinsics to a different image size with the same field of view.
    pub fn scaled_to(&self, width: u32, height: u32) -> Intrinsics {
        let sx = f64::from(width) / f64::from(self.width);
        let sy = f64::from(height) / f64::from(self.height);
        Intrinsics {
            fx: self.fx * sx,
            fy: self.fy * sy,
            cx: self.cx * sx,
            cy: self.cy * sy,
            width,
            height,
        }
    }
}

/// Camera-to-world pose: the camera's axes in world coordinates, and its centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Rotation whose columns are the camera's x, y and z axes in world frame.
    pub rotation: [[f64; 3]; 3],
    /// Camera centre in world coordinates.
    pub position: [f64; 3],
}

impl Pose {
    /// Build a pose from an ARKit-style column-major 4×4 transform.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureError::Invalid`] if any element is not finite.
    pub fn from_column_major(m: &[f64; 16]) -> Result<Self, CaptureError> {
        if !m.iter().all(|v| v.is_finite()) {
            return Err(CaptureError::Invalid(
                "transform has a non-finite value".into(),
            ));
        }
        let rotation = std::array::from_fn(|r| std::array::from_fn(|c| m[c * 4 + r]));
        Ok(Pose {
            rotation,
            position: [m[12], m[13], m[14]],
        })
    }

    /// Build a pose from an ARCore-style unit quaternion `[x, y, z, w]` and position.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureError::Invalid`] for a zero or non-finite quaternion.
    pub fn from_quaternion(q: [f64; 4], position: [f64; 3]) -> Result<Self, CaptureError> {
        let len = q.iter().map(|c| c * c).sum::<f64>().sqrt();
        if !(len.is_finite() && len > 0.0) || !position.iter().all(|v| v.is_finite()) {
            return Err(CaptureError::Invalid(
                "quaternion or position is invalid".into(),
            ));
        }
        let [x, y, z, w] = q.map(|c| c / len);
        Ok(Pose {
            rotation: quat_to_mat([w, x, y, z]),
            position,
        })
    }

    /// Camera-frame point to world coordinates.
    pub fn to_world(&self, p: [f64; 3]) -> [f64; 3] {
        let r = mat3_mul_vec(&self.rotation, p);
        [
            r[0] + self.position[0],
            r[1] + self.position[1],
            r[2] + self.position[2],
        ]
    }

    /// Camera-frame direction to world coordinates (rotation only).
    pub fn direction_to_world(&self, d: [f64; 3]) -> [f64; 3] {
        mat3_mul_vec(&self.rotation, d)
    }

    /// World direction to the camera frame.
    pub fn direction_to_camera(&self, d: [f64; 3]) -> [f64; 3] {
        let rt = crate::linalg::transpose(&self.rotation);
        mat3_mul_vec(&rt, d)
    }

    /// The camera's optical axis in world coordinates (its -z axis).
    pub fn optical_axis(&self) -> [f64; 3] {
        let z = [
            self.rotation[0][2],
            self.rotation[1][2],
            self.rotation[2][2],
        ];
        [-z[0], -z[1], -z[2]]
    }
}

/// ARKit `trackingState` or the ARCore equivalent, reduced to three values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tracking {
    /// Full tracking.
    Normal,
    /// Tracking with reduced accuracy (for example during fast motion).
    Limited,
    /// No valid pose. The frame cannot be georeferenced.
    NotAvailable,
}

/// One captured image with its intrinsics, pose and tracking state.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Frame identifier, unique within a capture set.
    pub id: String,
    /// Image file name, if the record gives one.
    pub image: Option<String>,
    /// Pinhole intrinsics for the image.
    pub intrinsics: Intrinsics,
    /// Camera-to-world pose.
    pub pose: Pose,
    /// Tracking state reported with the pose.
    pub tracking: Tracking,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FrameJson {
    id: String,
    #[serde(default)]
    image: Option<String>,
    width: u32,
    height: u32,
    fx: f64,
    fy: f64,
    cx: f64,
    cy: f64,
    #[serde(default)]
    transform: Option<Vec<f64>>,
    #[serde(default)]
    rotation: Option<[f64; 4]>,
    #[serde(default)]
    position: Option<[f64; 3]>,
    #[serde(default)]
    tracking: Option<String>,
}

#[derive(Deserialize)]
struct FrameSet {
    frames: Vec<FrameJson>,
}

fn parse_tracking(s: Option<&str>) -> Result<Tracking, CaptureError> {
    match s.map(str::to_ascii_lowercase).as_deref() {
        None | Some("normal") => Ok(Tracking::Normal),
        Some("limited") => Ok(Tracking::Limited),
        Some("notavailable") | Some("not_available") => Ok(Tracking::NotAvailable),
        Some(other) => Err(CaptureError::Invalid(format!(
            "unknown tracking state `{other}`"
        ))),
    }
}

/// Import frames from the JSON schema in the module docs.
///
/// # Errors
///
/// Returns [`CaptureError::Json`] for malformed JSON or a missing field, and
/// [`CaptureError::Invalid`] for an invalid value, such as a non-finite
/// intrinsic, an unknown tracking state, or a frame with neither a transform nor
/// a quaternion.
pub fn frames_from_json(text: &str) -> Result<Vec<Frame>, CaptureError> {
    let set: FrameSet =
        serde_json::from_str(text).map_err(|e| CaptureError::Json(e.to_string()))?;
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::with_capacity(set.frames.len());
    for f in set.frames {
        if !seen.insert(f.id.clone()) {
            return Err(CaptureError::Invalid(format!(
                "duplicate frame id `{}`",
                f.id
            )));
        }
        let intrinsics = Intrinsics {
            fx: f.fx,
            fy: f.fy,
            cx: f.cx,
            cy: f.cy,
            width: f.width,
            height: f.height,
        };
        intrinsics.validate()?;
        let pose = match (f.transform, f.rotation, f.position) {
            (Some(t), _, _) => {
                let arr: [f64; 16] = t.try_into().map_err(|v: Vec<f64>| {
                    CaptureError::Invalid(format!("transform needs 16 numbers, found {}", v.len()))
                })?;
                Pose::from_column_major(&arr)?
            }
            (None, Some(q), Some(p)) => Pose::from_quaternion(q, p)?,
            _ => {
                return Err(CaptureError::Invalid(format!(
                    "frame `{}` needs `transform` or `rotation` with `position`",
                    f.id
                )))
            }
        };
        out.push(Frame {
            id: f.id,
            image: f.image,
            intrinsics,
            pose,
            tracking: parse_tracking(f.tracking.as_deref())?,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity_transform_with(pos: [f64; 3]) -> [f64; 16] {
        [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            pos[0], pos[1], pos[2], 1.0,
        ]
    }

    #[test]
    fn projection_and_unprojection_are_inverse() {
        let k = Intrinsics {
            fx: 1000.0,
            fy: 1000.0,
            cx: 500.0,
            cy: 400.0,
            width: 1000,
            height: 800,
        };
        let p = [0.3, -0.2, -5.0];
        let uv = k.project(p).unwrap();
        let d = k.unproject_direction(uv[0], uv[1]);
        // Same ray: p / |p_z| matches d / |d_z|.
        for i in 0..3 {
            assert!((p[i] / -p[2] - d[i] / -d[2]).abs() < 1e-12);
        }
        assert!(k.project([0.0, 0.0, 1.0]).is_none());
    }

    #[test]
    fn arkit_transform_places_the_camera_and_its_axis() {
        // Camera 10 m up with identity rotation: its -z axis is world -z, so it
        // looks straight down.
        let pose = Pose::from_column_major(&[
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 10.0, 1.0,
        ])
        .unwrap();
        assert_eq!(pose.position, [0.0, 0.0, 10.0]);
        let axis = pose.optical_axis();
        assert!((axis[2] + 1.0).abs() < 1e-12);
    }

    #[test]
    fn json_accepts_arkit_and_arcore_poses_and_tracking_states() {
        let json = format!(
            r#"{{"frames":[
              {{"id":"a","width":100,"height":80,"fx":50,"fy":50,"cx":50,"cy":40,
                "transform":{:?},"tracking":"limited"}},
              {{"id":"b","image":"b.jpg","width":100,"height":80,"fx":50,"fy":50,"cx":50,"cy":40,
                "rotation":[0,0,0,1],"position":[1,2,3]}}
            ]}}"#,
            identity_transform_with([4.0, 5.0, 6.0]).to_vec()
        );
        let frames = frames_from_json(&json).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].tracking, Tracking::Limited);
        assert_eq!(frames[0].pose.position, [4.0, 5.0, 6.0]);
        assert_eq!(frames[1].tracking, Tracking::Normal);
        assert_eq!(frames[1].image.as_deref(), Some("b.jpg"));
        assert_eq!(frames[1].pose.position, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn json_rejects_duplicates_bad_states_and_missing_poses() {
        let base = r#"{"id":"a","width":100,"height":80,"fx":50,"fy":50,"cx":50,"cy":40"#;
        let dup = format!(
            r#"{{"frames":[{base},"rotation":[0,0,0,1],"position":[0,0,0]}},{base},"rotation":[0,0,0,1],"position":[0,0,0]}}]}}"#
        );
        assert!(matches!(
            frames_from_json(&dup),
            Err(CaptureError::Invalid(_))
        ));
        let bad_state = format!(
            r#"{{"frames":[{base},"rotation":[0,0,0,1],"position":[0,0,0],"tracking":"wobbly"}}]}}"#
        );
        assert!(matches!(
            frames_from_json(&bad_state),
            Err(CaptureError::Invalid(_))
        ));
        let no_pose = format!(r#"{{"frames":[{base}}}]}}"#);
        assert!(matches!(
            frames_from_json(&no_pose),
            Err(CaptureError::Invalid(_))
        ));
        assert!(matches!(frames_from_json("{"), Err(CaptureError::Json(_))));
    }

    #[test]
    fn intrinsics_from_exif_use_sensor_width_or_35mm_equivalent() {
        let exif = crate::ExifInfo {
            image_width: Some(4000),
            image_height: Some(3000),
            focal_length_mm: Some(4.0),
            sensor_width_mm: Some(8.0),
            ..Default::default()
        };
        let k = Intrinsics::from_exif(&exif).unwrap();
        assert!((k.fx - 2000.0).abs() < 1e-9);
        assert_eq!((k.cx, k.cy), (2000.0, 1500.0));
        let exif35 = crate::ExifInfo {
            focal_length_35mm: Some(36.0),
            ..exif
        };
        let k = Intrinsics::from_exif(&crate::ExifInfo {
            sensor_width_mm: None,
            ..exif35
        })
        .unwrap();
        assert!((k.fx - 4000.0).abs() < 1e-9);
    }
}
