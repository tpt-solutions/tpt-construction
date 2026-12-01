// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Mobile photogrammetry and phone LiDAR capture: ingest and quality control.
//!
//! This crate covers what a phone capture needs before any reconstruction runs:
//!
//! - [`exif`]: a minimal JPEG EXIF reader (focal length, 35 mm equivalent, sensor
//!   width, orientation, timestamp, GPS).
//! - [`camera`]: pinhole intrinsics, camera poses, projection and unprojection, and
//!   frame records imported from ARKit or ARCore style JSON.
//! - [`depth`]: a phone depth map with per-pixel confidence, turned into a
//!   [`tpt_c_pointcloud::PointCloud`].
//! - [`qa`]: capture quality: blur, exposure, ground footprints, pairwise overlap,
//!   coverage gaps, ground sample distance, and tracking loss, each with a message.
//! - [`georef`]: a similarity transform (Umeyama, with a Horn quaternion solver)
//!   from ground-control points, with RMS residuals.
//! - [`manifest`]: COLMAP-style `cameras.txt` and `images.txt` export, and import
//!   of COLMAP `points3D.txt` results as a point cloud.
//!
//! Decoding JPEG pixels is out of scope. The QA functions take grayscale buffers
//! that the caller decodes with its own image library. The crate has no
//! dependencies beyond the workspace's serde, serde_json and thiserror, so it
//! compiles for `wasm32-unknown-unknown`.
//!
//! Conventions: camera coordinates follow ARKit (x right, y up, the optical axis
//! along -z). Poses are camera-to-world. Ground is the plane `z = ground_z`.

pub mod camera;
pub mod depth;
pub mod exif;
pub mod georef;
pub mod manifest;
pub mod qa;

use thiserror::Error;

pub use camera::{Frame, Intrinsics, Pose, Tracking};
pub use depth::{DepthConfig, DepthMap};
pub use exif::{ExifInfo, GpsPosition};
pub use georef::{GroundControlPoint, Similarity};
pub use qa::{QaConfig, QaReport};

/// Errors raised by capture ingest, QA and georeferencing.
#[derive(Debug, Error, PartialEq)]
pub enum CaptureError {
    /// The bytes are not a readable JPEG with the EXIF data that was needed.
    #[error("EXIF: {0}")]
    Exif(String),
    /// A frame or intrinsics record is missing a value or has an invalid one.
    #[error("invalid capture data: {0}")]
    Invalid(String),
    /// The input is JSON that does not match the expected frame schema.
    #[error("frame JSON: {0}")]
    Json(String),
    /// The geometry is degenerate, for example collinear control points.
    #[error("degenerate geometry: {0}")]
    Degenerate(&'static str),
    /// A COLMAP text file is malformed.
    #[error("COLMAP text: {0}")]
    Colmap(String),
    /// A parameter is outside its valid range.
    #[error("invalid parameter: {0}")]
    InvalidParameter(&'static str),
}

/// Linear algebra used across the modules: small fixed-size matrices and a
/// cyclic Jacobi eigen-solver for symmetric matrices.
pub(crate) mod linalg {
    /// Matrix-vector product for a 3×3 matrix.
    pub(crate) fn mat3_mul_vec(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
        [
            m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
            m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
            m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
        ]
    }

    pub(crate) fn transpose(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
        [
            [m[0][0], m[1][0], m[2][0]],
            [m[0][1], m[1][1], m[2][1]],
            [m[0][2], m[1][2], m[2][2]],
        ]
    }

    pub(crate) fn mat3_mul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
        let mut out = [[0.0; 3]; 3];
        for (r, row) in out.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| a[r][k] * b[k][c]).sum();
            }
        }
        out
    }

    /// Eigenvalues and eigenvectors (as columns) of a symmetric N×N matrix, by
    /// cyclic Jacobi rotations. Eigenvalues are not sorted.
    pub(crate) fn jacobi_eigen<const N: usize>(mut a: [[f64; N]; N]) -> ([f64; N], [[f64; N]; N]) {
        let mut v = [[0.0f64; N]; N];
        for (i, row) in v.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        for _ in 0..100 {
            let mut off = 0.0;
            for (p, row) in a.iter().enumerate() {
                for &x in row.iter().skip(p + 1) {
                    off += x * x;
                }
            }
            if off < 1e-30 {
                break;
            }
            for p in 0..N {
                for q in (p + 1)..N {
                    if a[p][q] == 0.0 {
                        continue;
                    }
                    let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                    let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                    let c = 1.0 / (t * t + 1.0).sqrt();
                    let s = t * c;
                    for row in a.iter_mut() {
                        let (rp, rq) = (row[p], row[q]);
                        row[p] = c * rp - s * rq;
                        row[q] = s * rp + c * rq;
                    }
                    let (rp, rq) = (a[p], a[q]);
                    a[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
                    a[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
                    for row in v.iter_mut() {
                        let (vp, vq) = (row[p], row[q]);
                        row[p] = c * vp - s * vq;
                        row[q] = s * vp + c * vq;
                    }
                }
            }
        }
        let vals = std::array::from_fn(|i| a[i][i]);
        (vals, v)
    }

    /// Quaternion `[w, x, y, z]` (unit length) to a rotation matrix.
    pub(crate) fn quat_to_mat(q: [f64; 4]) -> [[f64; 3]; 3] {
        let [w, x, y, z] = q;
        [
            [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y - z * w),
                2.0 * (x * z + y * w),
            ],
            [
                2.0 * (x * y + z * w),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z - x * w),
            ],
            [
                2.0 * (x * z - y * w),
                2.0 * (y * z + x * w),
                1.0 - 2.0 * (x * x + y * y),
            ],
        ]
    }

    /// Rotation matrix to a unit quaternion `[w, x, y, z]` with `w >= 0`.
    pub(crate) fn mat_to_quat(m: &[[f64; 3]; 3]) -> [f64; 4] {
        let trace = m[0][0] + m[1][1] + m[2][2];
        let mut q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            [
                0.25 * s,
                (m[2][1] - m[1][2]) / s,
                (m[0][2] - m[2][0]) / s,
                (m[1][0] - m[0][1]) / s,
            ]
        } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
            let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
            [
                (m[2][1] - m[1][2]) / s,
                0.25 * s,
                (m[0][1] + m[1][0]) / s,
                (m[0][2] + m[2][0]) / s,
            ]
        } else if m[1][1] > m[2][2] {
            let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
            [
                (m[0][2] - m[2][0]) / s,
                (m[0][1] + m[1][0]) / s,
                0.25 * s,
                (m[1][2] + m[2][1]) / s,
            ]
        } else {
            let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
            [
                (m[1][0] - m[0][1]) / s,
                (m[0][2] + m[2][0]) / s,
                (m[1][2] + m[2][1]) / s,
                0.25 * s,
            ]
        };
        if q[0] < 0.0 {
            q = q.map(|c| -c);
        }
        let len = q.iter().map(|c| c * c).sum::<f64>().sqrt();
        q.map(|c| c / len)
    }
}

#[cfg(test)]
mod tests {
    use super::linalg::*;

    #[test]
    fn quaternion_round_trips_through_a_matrix() {
        let q = [0.9238795, 0.0, 0.3826834, 0.0];
        let m = quat_to_mat(q);
        let back = mat_to_quat(&m);
        for k in 0..4 {
            assert!((back[k] - q[k]).abs() < 1e-6, "{back:?}");
        }
    }

    #[test]
    fn jacobi_diagonalises_a_known_symmetric_matrix() {
        let (vals, vecs) = jacobi_eigen([[2.0, 1.0], [1.0, 2.0]]);
        let mut sorted = vals;
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        assert!((sorted[0] - 1.0).abs() < 1e-12);
        assert!((sorted[1] - 3.0).abs() < 1e-12);
        // Columns are orthonormal.
        let dot: f64 = (0..2).map(|k| vecs[k][0] * vecs[k][1]).sum();
        assert!(dot.abs() < 1e-12);
    }
}
