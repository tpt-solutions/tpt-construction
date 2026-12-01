// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Similarity-transform georeferencing from ground-control points.
//!
//! [`georeference`] finds the scale `s`, rotation `R` and translation `t` that best
//! map local (SfM or AR) coordinates onto surveyed target coordinates, minimising
//! the sum of squared residuals `|target_i - (s R local_i + t)|²`. This is the
//! Umeyama (1991) estimator. The rotation comes from Horn's (1987) closed-form
//! quaternion solution, which is the largest eigenvector of a 4×4 symmetric matrix.
//! The RMS residual is returned for each control point and overall.

use crate::linalg::{jacobi_eigen, mat3_mul_vec, quat_to_mat};
use crate::CaptureError;

/// A point known in both frames: `local` in the capture's coordinates, `target`
/// in the surveyed (georeferenced) coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundControlPoint {
    /// Position in the capture's local frame.
    pub local: [f64; 3],
    /// Position in the target frame, for example a projected CRS in metres.
    pub target: [f64; 3],
}

/// A fitted similarity transform `target ≈ scale · rotation · local + translation`.
#[derive(Clone, Debug, PartialEq)]
pub struct Similarity {
    /// Uniform scale. Exactly 1 when the fit does not estimate scale.
    pub scale: f64,
    /// Rotation matrix.
    pub rotation: [[f64; 3]; 3],
    /// Translation.
    pub translation: [f64; 3],
    /// Residual for each control point, in input order.
    pub residuals: Vec<f64>,
    /// Root-mean-square of the residuals.
    pub rms_residual: f64,
}

impl Similarity {
    /// Map a local point into the target frame.
    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let r = mat3_mul_vec(&self.rotation, p);
        [
            self.scale * r[0] + self.translation[0],
            self.scale * r[1] + self.translation[1],
            self.scale * r[2] + self.translation[2],
        ]
    }
}

/// Fit a similarity transform to control points.
///
/// With `with_scale = false` the scale is fixed at 1, which suits a capture whose
/// local units are already metres. Use `true` for an SfM model whose scale is
/// arbitrary.
///
/// # Errors
///
/// Returns [`CaptureError::Degenerate`] for fewer than three points, or for points
/// that are collinear or coincident, which fix no rotation. Returns
/// [`CaptureError::Invalid`] for a non-finite coordinate.
pub fn georeference(
    gcps: &[GroundControlPoint],
    with_scale: bool,
) -> Result<Similarity, CaptureError> {
    if gcps.len() < 3 {
        return Err(CaptureError::Degenerate(
            "need at least three control points",
        ));
    }
    if !gcps
        .iter()
        .all(|g| g.local.iter().chain(&g.target).all(|v| v.is_finite()))
    {
        return Err(CaptureError::Invalid(
            "control points must be finite".into(),
        ));
    }
    let n = gcps.len() as f64;
    let mut mu_l = [0.0f64; 3];
    let mut mu_t = [0.0f64; 3];
    for g in gcps {
        for k in 0..3 {
            mu_l[k] += g.local[k] / n;
            mu_t[k] += g.target[k] / n;
        }
    }

    // Cross-covariance S = Σ p qᵀ and the local covariance, both about the centroids.
    let mut s = [[0.0f64; 3]; 3];
    let mut cov_l = [[0.0f64; 3]; 3];
    let mut src_sq = 0.0;
    for g in gcps {
        let p: [f64; 3] = std::array::from_fn(|k| g.local[k] - mu_l[k]);
        let q: [f64; 3] = std::array::from_fn(|k| g.target[k] - mu_t[k]);
        for a in 0..3 {
            for b in 0..3 {
                s[a][b] += p[a] * q[b];
                cov_l[a][b] += p[a] * p[b];
            }
        }
        src_sq += p.iter().map(|v| v * v).sum::<f64>();
    }
    if src_sq <= 1e-18 {
        return Err(CaptureError::Degenerate("control points are coincident"));
    }
    let (vals, _) = jacobi_eigen(cov_l);
    let mut sorted = vals;
    sorted.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    if sorted[1] <= 1e-9 * sorted[0] {
        return Err(CaptureError::Degenerate("control points are collinear"));
    }

    // Horn's 4×4 matrix. Its largest eigenvector is the rotation quaternion [w, x, y, z].
    let (sxx, sxy, sxz) = (s[0][0], s[0][1], s[0][2]);
    let (syx, syy, syz) = (s[1][0], s[1][1], s[1][2]);
    let (szx, szy, szz) = (s[2][0], s[2][1], s[2][2]);
    let nmat = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let (evals, evecs) = jacobi_eigen(nmat);
    let best = (0..4)
        .max_by(|&a, &b| {
            evals[a]
                .partial_cmp(&evals[b])
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(0);
    let q: [f64; 4] = std::array::from_fn(|k| evecs[k][best]);
    let rotation = quat_to_mat(q);

    let scale = if with_scale {
        let num: f64 = gcps
            .iter()
            .map(|g| {
                let p: [f64; 3] = std::array::from_fn(|k| g.local[k] - mu_l[k]);
                let q: [f64; 3] = std::array::from_fn(|k| g.target[k] - mu_t[k]);
                let rp = mat3_mul_vec(&rotation, p);
                q[0] * rp[0] + q[1] * rp[1] + q[2] * rp[2]
            })
            .sum();
        num / src_sq
    } else {
        1.0
    };

    let rm = mat3_mul_vec(&rotation, mu_l);
    let translation = std::array::from_fn(|k| mu_t[k] - scale * rm[k]);
    let fitted = Similarity {
        scale,
        rotation,
        translation,
        residuals: Vec::new(),
        rms_residual: 0.0,
    };
    let residuals: Vec<f64> = gcps
        .iter()
        .map(|g| {
            let f = fitted.apply(g.local);
            ((f[0] - g.target[0]).powi(2)
                + (f[1] - g.target[1]).powi(2)
                + (f[2] - g.target[2]).powi(2))
            .sqrt()
        })
        .collect();
    let rms = (residuals.iter().map(|r| r * r).sum::<f64>() / n).sqrt();
    Ok(Similarity {
        residuals,
        rms_residual: rms,
        ..fitted
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known_transform(p: [f64; 3]) -> [f64; 3] {
        // 90° about z, scale 2.5, then translate.
        let s = 2.5;
        [s * -p[1] + 100.0, s * p[0] + 200.0, s * p[2] + 5.0]
    }

    fn sample_points() -> Vec<[f64; 3]> {
        vec![
            [0.0, 0.0, 0.0],
            [4.0, 1.0, 0.5],
            [-2.0, 3.0, 1.0],
            [1.0, -4.0, 2.0],
            [3.0, 3.0, -1.0],
        ]
    }

    #[test]
    fn recovers_a_known_similarity_exactly() {
        let gcps: Vec<GroundControlPoint> = sample_points()
            .into_iter()
            .map(|l| GroundControlPoint {
                local: l,
                target: known_transform(l),
            })
            .collect();
        let fit = georeference(&gcps, true).unwrap();
        assert!((fit.scale - 2.5).abs() < 1e-9, "scale {}", fit.scale);
        assert!(fit.rms_residual < 1e-9, "rms {}", fit.rms_residual);
        let probe = [0.7, -0.3, 0.2];
        let want = known_transform(probe);
        let got = fit.apply(probe);
        for k in 0..3 {
            assert!((got[k] - want[k]).abs() < 1e-9, "{got:?} vs {want:?}");
        }
    }

    #[test]
    fn rigid_fit_keeps_unit_scale_and_reports_noise() {
        // Pure rotation plus translation, with one control point nudged 1 cm.
        let rigid = |p: [f64; 3]| [-p[1] + 10.0, p[0] - 20.0, p[2] + 1.0];
        let mut gcps: Vec<GroundControlPoint> = sample_points()
            .into_iter()
            .map(|l| GroundControlPoint {
                local: l,
                target: rigid(l),
            })
            .collect();
        gcps[3].target[0] += 0.01;
        let fit = georeference(&gcps, false).unwrap();
        assert_eq!(fit.scale, 1.0);
        assert!(
            fit.rms_residual > 0.0 && fit.rms_residual < 0.01,
            "{}",
            fit.rms_residual
        );
        assert_eq!(fit.residuals.len(), gcps.len());
        let worst = fit.residuals.iter().cloned().fold(0.0f64, f64::max);
        assert!((worst - fit.residuals[3]).abs() < 1e-9);
    }

    #[test]
    fn degenerate_control_sets_are_refused() {
        let line: Vec<GroundControlPoint> = (0..4)
            .map(|i| GroundControlPoint {
                local: [i as f64, 0.0, 0.0],
                target: [i as f64, 0.0, 0.0],
            })
            .collect();
        assert!(matches!(
            georeference(&line, true),
            Err(CaptureError::Degenerate(_))
        ));
        assert!(matches!(
            georeference(&line[..2], true),
            Err(CaptureError::Degenerate(_))
        ));
    }
}
