// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Capture quality control for a set of frames.
//!
//! [`assess`] checks each frame for blur (variance of the Laplacian), exposure
//! (mean luminance and clipped pixels), ground sample distance, and tracking state.
//! It also projects each frame's footprint onto the ground plane `z = ground_z`,
//! measures how much each frame overlaps its best neighbour, and finds coverage
//! gaps in an area of interest. Each finding becomes an [`Issue`] with a short
//! code and a message that says what to do.
//!
//! The ground plane is flat. Footprints of frames that look above the horizon, or
//! that sit below ground level, are reported and left out of the overlap and
//! coverage checks. Overlap is computed for every pair of frames (O(n²)). For
//! very large sets, split the capture into blocks first.

use crate::camera::{Frame, Tracking};
use crate::CaptureError;

/// Largest number of coverage cells the check will evaluate.
pub const MAX_COVERAGE_CELLS: usize = 4_000_000;

/// A grayscale image, row-major, one byte per pixel. The caller decodes JPEG or
/// another format and supplies the luminance.
#[derive(Clone, Debug, PartialEq)]
pub struct GrayImage {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl GrayImage {
    /// Wrap a buffer of `width × height` luminance values.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureError::Invalid`] if the size is zero or the buffer length is
    /// wrong.
    pub fn new(width: usize, height: usize, pixels: Vec<u8>) -> Result<Self, CaptureError> {
        if width == 0 || height == 0 {
            return Err(CaptureError::Invalid("image size must be non-zero".into()));
        }
        if width.checked_mul(height) != Some(pixels.len()) {
            return Err(CaptureError::Invalid(format!(
                "image has {} bytes for {width}×{height} pixels",
                pixels.len()
            )));
        }
        Ok(GrayImage {
            width,
            height,
            pixels,
        })
    }

    /// Variance of the 4-neighbour Laplacian over interior pixels. Sharp images have
    /// strong edges, so the variance is high. Blurred images have it low. Returns
    /// `None` for images smaller than 3×3.
    pub fn laplacian_variance(&self) -> Option<f64> {
        if self.width < 3 || self.height < 3 {
            return None;
        }
        let p = |x: usize, y: usize| f64::from(self.pixels[y * self.width + x]);
        let mut sum = 0.0;
        let mut sum_sq = 0.0;
        let mut n = 0.0;
        for y in 1..self.height - 1 {
            for x in 1..self.width - 1 {
                let l = 4.0 * p(x, y) - p(x - 1, y) - p(x + 1, y) - p(x, y - 1) - p(x, y + 1);
                sum += l;
                sum_sq += l * l;
                n += 1.0;
            }
        }
        let mean = sum / n;
        Some(sum_sq / n - mean * mean)
    }

    /// Mean luminance and the fraction of pixels at the extremes (5 or below, or
    /// 250 or above), which are treated as clipped.
    pub fn exposure(&self) -> (f64, f64) {
        let n = self.pixels.len() as f64;
        let mean = self.pixels.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
        let clipped = self.pixels.iter().filter(|&&v| v <= 5 || v >= 250).count() as f64 / n;
        (mean, clipped)
    }
}

/// Thresholds and grid settings for [`assess`].
#[derive(Clone, Debug, PartialEq)]
pub struct QaConfig {
    /// Height of the ground plane, `z` in world coordinates.
    pub ground_z: f64,
    /// Minimum Laplacian variance before a frame is called blurred. The default
    /// of 100 suits 8-bit luminance at phone resolution. Tune it on the device.
    pub min_blur_variance: f64,
    /// Mean luminance below which a frame is underexposed.
    pub min_mean_luma: f64,
    /// Mean luminance above which a frame is overexposed.
    pub max_mean_luma: f64,
    /// Clipped-pixel fraction above which exposure is flagged.
    pub max_clipped_fraction: f64,
    /// Smallest overlap, as a fraction of a frame's footprint, that its best
    /// neighbour must share.
    pub min_neighbour_overlap: f64,
    /// Largest acceptable GSD in metres per pixel, if a target is set.
    pub max_gsd: Option<f64>,
    /// Area of interest `[min, max]` in plan. If `None`, the bounding box of the
    /// footprints is used, which overstates coverage for irregular sites.
    pub area_of_interest: Option<[[f64; 2]; 2]>,
    /// Edge length of the coverage grid, in metres.
    pub grid_cell: f64,
    /// Largest fraction of the area that may be uncovered before an error is raised.
    pub max_gap_fraction: f64,
    /// Most gap cell centres to return. The count is always reported.
    pub max_gap_cells_reported: usize,
}

impl Default for QaConfig {
    fn default() -> Self {
        QaConfig {
            ground_z: 0.0,
            min_blur_variance: 100.0,
            min_mean_luma: 40.0,
            max_mean_luma: 215.0,
            max_clipped_fraction: 0.2,
            min_neighbour_overlap: 0.5,
            max_gsd: None,
            area_of_interest: None,
            grid_cell: 1.0,
            max_gap_fraction: 0.05,
            max_gap_cells_reported: 1000,
        }
    }
}

/// How serious an [`Issue`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Worth checking, but the capture can still be used.
    Warning,
    /// The capture is unlikely to reconstruct well as it stands.
    Error,
}

/// One finding, with a stable code for filtering and a message for people.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// How serious the finding is.
    pub severity: Severity,
    /// Frame the finding concerns, if it concerns one frame.
    pub frame: Option<String>,
    /// Stable code: `blur`, `underexposed`, `overexposed`, `clipped`, `gsd`,
    /// `tracking-limited`, `tracking-lost`, `no-ground`, `low-overlap`, `gap`,
    /// `too-few-frames`.
    pub code: &'static str,
    /// What was found and what to do about it.
    pub message: String,
}

/// QA values for one frame. Values that could not be computed are `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameQa {
    /// Frame identifier.
    pub id: String,
    /// Laplacian variance, if an image was supplied.
    pub blur_variance: Option<f64>,
    /// Mean luminance, if an image was supplied.
    pub mean_luma: Option<f64>,
    /// Fraction of clipped pixels, if an image was supplied.
    pub clipped_fraction: Option<f64>,
    /// Ground sample distance at the image centre, in metres per pixel.
    pub gsd: Option<f64>,
    /// Tracking state.
    pub tracking: Tracking,
    /// Ground footprint as convex polygon vertices in counter-clockwise order.
    pub footprint: Option<Vec<[f64; 2]>>,
    /// Largest fraction of this footprint shared with any other frame's footprint.
    pub best_neighbour_overlap: Option<f64>,
}

/// Coverage of the area of interest by footprints.
#[derive(Clone, Debug, PartialEq)]
pub struct Coverage {
    /// Area of interest `[min, max]` used for the check.
    pub area: Option<[[f64; 2]; 2]>,
    /// Fraction of grid cells covered by at least one footprint.
    pub covered_fraction: f64,
    /// Total number of grid cells that are not covered.
    pub gap_cell_count: usize,
    /// Centres of uncovered cells, up to the configured limit, in row order.
    pub gap_cells: Vec<[f64; 2]>,
}

/// The full QA result.
#[derive(Clone, Debug, PartialEq)]
pub struct QaReport {
    /// Per-frame values, in input order.
    pub frames: Vec<FrameQa>,
    /// Coverage of the area of interest.
    pub coverage: Coverage,
    /// Findings, most serious first and then in frame order.
    pub issues: Vec<Issue>,
}

impl QaReport {
    /// True when no finding is an [`Severity::Error`].
    pub fn passed(&self) -> bool {
        !self.issues.iter().any(|i| i.severity == Severity::Error)
    }
}

/// Assess a capture set.
///
/// `images[i]` is the luminance for `frames[i]`, or `None` if that image is not
/// available. Blur and exposure are skipped for those frames.
///
/// # Errors
///
/// Returns [`CaptureError::Invalid`] if `images` and `frames` differ in length,
/// [`CaptureError::InvalidParameter`] for a non-positive grid or a threshold out of
/// range, and [`CaptureError::Invalid`] if the coverage grid would exceed
/// [`MAX_COVERAGE_CELLS`].
pub fn assess(
    frames: &[Frame],
    images: &[Option<GrayImage>],
    cfg: &QaConfig,
) -> Result<QaReport, CaptureError> {
    if frames.len() != images.len() {
        return Err(CaptureError::Invalid(format!(
            "{} frames but {} images",
            frames.len(),
            images.len()
        )));
    }
    if !(cfg.grid_cell.is_finite() && cfg.grid_cell > 0.0) {
        return Err(CaptureError::InvalidParameter(
            "grid cell must be finite and positive",
        ));
    }
    if !(0.0..=1.0).contains(&cfg.min_neighbour_overlap)
        || !(0.0..=1.0).contains(&cfg.max_gap_fraction)
    {
        return Err(CaptureError::InvalidParameter(
            "fractions must be between 0 and 1",
        ));
    }

    let mut issues = Vec::new();
    if frames.len() < 2 {
        issues.push(Issue {
            severity: Severity::Warning,
            frame: None,
            code: "too-few-frames",
            message: format!(
                "only {} frame(s); photogrammetry needs overlapping pairs",
                frames.len()
            ),
        });
    }

    let mut out: Vec<FrameQa> = Vec::with_capacity(frames.len());
    for (frame, image) in frames.iter().zip(images) {
        let (blur, mean, clipped) = match image {
            Some(img) => {
                let (mean, clipped) = img.exposure();
                (img.laplacian_variance(), Some(mean), Some(clipped))
            }
            None => (None, None, None),
        };
        if let Some(v) = blur {
            if v < cfg.min_blur_variance {
                issues.push(issue(
                    Severity::Warning,
                    frame,
                    "blur",
                    format!(
                    "blur score {v:.1} is below {:.1}; retake with steadier hands or more light",
                    cfg.min_blur_variance
                ),
                ));
            }
        }
        if let (Some(m), Some(c)) = (mean, clipped) {
            if m < cfg.min_mean_luma {
                issues.push(issue(
                    Severity::Warning,
                    frame,
                    "underexposed",
                    format!(
                        "mean luminance {m:.0} is below {:.0}; raise exposure or add light",
                        cfg.min_mean_luma
                    ),
                ));
            } else if m > cfg.max_mean_luma {
                issues.push(issue(
                    Severity::Warning,
                    frame,
                    "overexposed",
                    format!(
                        "mean luminance {m:.0} is above {:.0}; lower exposure",
                        cfg.max_mean_luma
                    ),
                ));
            }
            if c > cfg.max_clipped_fraction {
                issues.push(issue(
                    Severity::Warning,
                    frame,
                    "clipped",
                    format!("{:.0}% of pixels are clipped to black or white", c * 100.0),
                ));
            }
        }

        let height = frame.pose.position[2] - cfg.ground_z;
        let footprint = if height > 0.0 {
            footprint(frame, cfg.ground_z)
        } else {
            None
        };
        if footprint.is_none() {
            issues.push(issue(Severity::Warning, frame, "no-ground", if height > 0.0 {
                "the frame looks above the horizon, so it has no ground footprint; tilt the camera down or exclude it".into()
            } else {
                format!(
                    "camera is at or below the ground plane (z = {}); check the georeference or ground_z",
                    cfg.ground_z
                )
            }));
        }
        let gsd = gsd_at_centre(frame, cfg.ground_z);
        if let (Some(max), Some(g)) = (cfg.max_gsd, gsd) {
            if g > max {
                issues.push(issue(Severity::Warning, frame, "gsd", format!(
                    "ground sample distance {g:.4} m/px exceeds the {max:.4} m/px target; fly lower or zoom in"
                )));
            }
        }
        match frame.tracking {
            Tracking::Normal => {}
            Tracking::Limited => issues.push(issue(Severity::Warning, frame, "tracking-limited", "AR tracking was limited, so the pose may have drifted; check alignment".into())),
            Tracking::NotAvailable => issues.push(issue(Severity::Error, frame, "tracking-lost", "no AR pose for this frame; it cannot be georeferenced and should be dropped or retaken".into())),
        }

        out.push(FrameQa {
            id: frame.id.clone(),
            blur_variance: blur,
            mean_luma: mean,
            clipped_fraction: clipped,
            gsd,
            tracking: frame.tracking,
            footprint,
            best_neighbour_overlap: None,
        });
    }

    // Pairwise overlap, as a share of each frame's own footprint.
    let areas: Vec<Option<f64>> = out
        .iter()
        .map(|f| f.footprint.as_ref().map(|p| polygon_area(p)))
        .collect();
    for i in 0..out.len() {
        let Some(fi) = out[i].footprint.clone() else {
            continue;
        };
        let ai = areas[i].unwrap_or(0.0);
        if ai <= 0.0 {
            continue;
        }
        let mut best = 0.0f64;
        for (j, other) in out.iter().enumerate() {
            if i == j {
                continue;
            }
            let Some(fj) = other.footprint.as_ref() else {
                continue;
            };
            let shared = polygon_area(&clip_convex(&fi, fj));
            best = best.max(shared / ai);
        }
        out[i].best_neighbour_overlap = Some(best);
        if out.len() > 1 && best < cfg.min_neighbour_overlap {
            issues.push(issue(Severity::Warning, &frames[i], "low-overlap", format!(
                "the best overlap with another frame is {:.0}%, below {:.0}%; capture intermediate frames",
                best * 100.0,
                cfg.min_neighbour_overlap * 100.0
            )));
        }
    }

    let coverage = coverage(&out, cfg)?;
    if coverage.area.is_some() && coverage.covered_fraction < 1.0 - cfg.max_gap_fraction {
        let gap = 1.0 - coverage.covered_fraction;
        let first = coverage
            .gap_cells
            .first()
            .map(|c| format!(" (first uncovered cell centre at {:.1}, {:.1})", c[0], c[1]))
            .unwrap_or_default();
        issues.push(Issue {
            severity: Severity::Error,
            frame: None,
            code: "gap",
            message: format!(
                "{:.1}% of the area of interest has no image coverage{first}; add a pass over the gap",
                gap * 100.0
            ),
        });
    }

    let rank = |s: Severity| match s {
        Severity::Error => 0,
        Severity::Warning => 1,
    };
    issues.sort_by_key(|i| rank(i.severity));
    Ok(QaReport {
        frames: out,
        coverage,
        issues,
    })
}

fn issue(severity: Severity, frame: &Frame, code: &'static str, message: String) -> Issue {
    Issue {
        severity,
        frame: Some(frame.id.clone()),
        code,
        message,
    }
}

/// Ground footprint of a frame, from its four image corners intersected with the
/// plane `z = ground_z`. `None` if any corner ray does not hit the plane.
fn footprint(frame: &Frame, ground_z: f64) -> Option<Vec<[f64; 2]>> {
    let k = &frame.intrinsics;
    let (w, h) = (f64::from(k.width), f64::from(k.height));
    let corners = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    let origin = frame.pose.position;
    let mut pts = Vec::with_capacity(4);
    for [u, v] in corners {
        let dir_cam = k.unproject_direction(u, v);
        let dir = frame.pose.direction_to_world(dir_cam);
        if dir[2] >= -1e-12 {
            return None;
        }
        let t = (ground_z - origin[2]) / dir[2];
        if t <= 0.0 {
            return None;
        }
        pts.push([origin[0] + t * dir[0], origin[1] + t * dir[1]]);
    }
    if polygon_signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    Some(pts)
}

/// Ground sample distance at the image centre, in metres per pixel, for a
/// downward-looking camera. `None` when the optical axis does not point down.
fn gsd_at_centre(frame: &Frame, ground_z: f64) -> Option<f64> {
    let axis = frame.pose.optical_axis();
    if axis[2] >= -1e-9 {
        return None;
    }
    let depth = (frame.pose.position[2] - ground_z) / -axis[2];
    Some(depth / frame.intrinsics.fx)
}

fn polygon_signed_area(p: &[[f64; 2]]) -> f64 {
    let n = p.len();
    0.5 * (0..n)
        .map(|i| {
            let a = p[i];
            let b = p[(i + 1) % n];
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
}

fn polygon_area(p: &[[f64; 2]]) -> f64 {
    polygon_signed_area(p).abs()
}

/// Intersection of two convex polygons, both counter-clockwise, by
/// Sutherland–Hodgman clipping of `subject` against each edge of `clip`.
fn clip_convex(subject: &[[f64; 2]], clip: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = subject.to_vec();
    let n = clip.len();
    for i in 0..n {
        if out.is_empty() {
            break;
        }
        let a = clip[i];
        let b = clip[(i + 1) % n];
        let inside =
            |p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0.0;
        let input = std::mem::take(&mut out);
        let m = input.len();
        for j in 0..m {
            let cur = input[j];
            let prev = input[(j + m - 1) % m];
            let (cur_in, prev_in) = (inside(cur), inside(prev));
            if cur_in {
                if !prev_in {
                    out.push(intersect(prev, cur, a, b));
                }
                out.push(cur);
            } else if prev_in {
                out.push(intersect(prev, cur, a, b));
            }
        }
    }
    out
}

/// Point where segment `p→q` crosses the line `a→b`.
fn intersect(p: [f64; 2], q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let d1 = [q[0] - p[0], q[1] - p[1]];
    let d2 = [b[0] - a[0], b[1] - a[1]];
    let denom = d1[0] * d2[1] - d1[1] * d2[0];
    if denom.abs() < 1e-300 {
        return p;
    }
    let t = ((a[0] - p[0]) * d2[1] - (a[1] - p[1]) * d2[0]) / denom;
    [p[0] + t * d1[0], p[1] + t * d1[1]]
}

fn point_in_convex(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    (0..n).all(|i| {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0.0
    })
}

fn coverage(frames: &[FrameQa], cfg: &QaConfig) -> Result<Coverage, CaptureError> {
    let footprints: Vec<&Vec<[f64; 2]>> =
        frames.iter().filter_map(|f| f.footprint.as_ref()).collect();
    let area = match cfg.area_of_interest {
        Some(a) => Some(a),
        None => bounding_box(&footprints),
    };
    let Some(area) = area else {
        return Ok(Coverage {
            area: None,
            covered_fraction: 0.0,
            gap_cell_count: 0,
            gap_cells: Vec::new(),
        });
    };
    let nx = ((area[1][0] - area[0][0]) / cfg.grid_cell).ceil().max(1.0) as usize;
    let ny = ((area[1][1] - area[0][1]) / cfg.grid_cell).ceil().max(1.0) as usize;
    let total = nx
        .checked_mul(ny)
        .filter(|&t| t <= MAX_COVERAGE_CELLS)
        .ok_or(CaptureError::Invalid(
            "coverage grid is too fine for this area; increase grid_cell".into(),
        ))?;
    let mut covered = 0usize;
    let mut gap_cells = Vec::new();
    let mut gap_count = 0usize;
    for iy in 0..ny {
        for ix in 0..nx {
            let c = [
                area[0][0] + (ix as f64 + 0.5) * cfg.grid_cell,
                area[0][1] + (iy as f64 + 0.5) * cfg.grid_cell,
            ];
            if footprints.iter().any(|f| point_in_convex(c, f)) {
                covered += 1;
            } else {
                gap_count += 1;
                if gap_cells.len() < cfg.max_gap_cells_reported {
                    gap_cells.push(c);
                }
            }
        }
    }
    Ok(Coverage {
        area: Some(area),
        covered_fraction: covered as f64 / total as f64,
        gap_cell_count: gap_count,
        gap_cells,
    })
}

fn bounding_box(polys: &[&Vec<[f64; 2]>]) -> Option<[[f64; 2]; 2]> {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for p in polys {
        for v in p.iter() {
            for k in 0..2 {
                min[k] = min[k].min(v[k]);
                max[k] = max[k].max(v[k]);
            }
        }
    }
    if min[0].is_finite() {
        Some([min, max])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_geometry_is_right() {
        let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        let shifted = [[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]];
        assert!((polygon_area(&clip_convex(&square, &shifted)) - 1.0).abs() < 1e-12);
        assert!(point_in_convex([1.0, 1.0], &square));
        assert!(!point_in_convex([2.5, 1.0], &square));
    }

    #[test]
    fn sharp_pattern_scores_higher_than_a_flat_image() {
        let w = 16;
        let checker: Vec<u8> = (0..w * w)
            .map(|i| if (i % w + i / w) % 2 == 0 { 0 } else { 255 })
            .collect();
        let sharp = GrayImage::new(w, w, checker).unwrap();
        let flat = GrayImage::new(w, w, vec![128; w * w]).unwrap();
        assert!(sharp.laplacian_variance().unwrap() > 1000.0);
        assert!(flat.laplacian_variance().unwrap() < 1e-9);
    }

    #[test]
    fn grayimage_validates_its_buffer() {
        assert!(GrayImage::new(0, 4, vec![]).is_err());
        assert!(GrayImage::new(2, 2, vec![0; 3]).is_err());
    }
}
