// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Capture QA on synthetic nadir surveys: a complete grid passes, a missing
//! corner is reported as a coverage gap, and a flat image is flagged as blurred.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use tpt_c_capture::camera::{Frame, Intrinsics, Pose, Tracking};
use tpt_c_capture::qa::{assess, GrayImage, QaConfig, Severity};

/// A straight-down camera at `(x, y, h)`, 400 × 300 px, focal length 500 px. Its
/// footprint is 24 m × 18 m at 30 m height.
fn nadir(id: &str, x: f64, y: f64, h: f64) -> Frame {
    Frame {
        id: id.into(),
        image: None,
        intrinsics: Intrinsics {
            fx: 500.0,
            fy: 500.0,
            cx: 200.0,
            cy: 150.0,
            width: 400,
            height: 300,
        },
        pose: Pose {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            position: [x, y, h],
        },
        tracking: Tracking::Normal,
    }
}

fn checker(w: usize, h: usize) -> GrayImage {
    let px = (0..w * h)
        .map(|i| if (i % w + i / w) % 2 == 0 { 30 } else { 220 })
        .collect();
    GrayImage::new(w, h, px).unwrap()
}

fn flat(w: usize, h: usize) -> GrayImage {
    GrayImage::new(w, h, vec![120; w * h]).unwrap()
}

#[test]
fn complete_grid_has_full_coverage_and_passes() {
    let frames = vec![
        nadir("a", 0.0, 0.0, 30.0),
        nadir("b", 10.0, 0.0, 30.0),
        nadir("c", 0.0, 10.0, 30.0),
        nadir("d", 10.0, 10.0, 30.0),
    ];
    let images: Vec<Option<GrayImage>> = frames.iter().map(|_| Some(checker(40, 30))).collect();
    let report = assess(&frames, &images, &QaConfig::default()).unwrap();
    assert!(report.passed(), "{:?}", report.issues);
    assert!(
        report.coverage.covered_fraction > 0.999,
        "{}",
        report.coverage.covered_fraction
    );
    assert!(report
        .frames
        .iter()
        .all(|f| f.best_neighbour_overlap.unwrap_or(0.0) >= 0.5));
    // GSD at 30 m with 500 px focal length is 0.06 m per pixel.
    assert!((report.frames[0].gsd.unwrap() - 0.06).abs() < 1e-12);
}

#[test]
fn a_missing_corner_is_reported_as_a_gap_error() {
    // Three of four positions: the (10, 10) corner is uncovered.
    let frames = vec![
        nadir("a", 0.0, 0.0, 30.0),
        nadir("b", 10.0, 0.0, 30.0),
        nadir("c", 0.0, 10.0, 30.0),
    ];
    let report = assess(&frames, &[None, None, None], &QaConfig::default()).unwrap();
    let gap = report
        .issues
        .iter()
        .find(|i| i.code == "gap")
        .expect("a gap issue");
    assert_eq!(gap.severity, Severity::Error);
    assert!(!report.passed());
    // The uncovered block is x in (12, 22] by y in (9, 19]: 10 × 10 one-metre cells.
    assert_eq!(report.coverage.gap_cell_count, 100);
    assert_eq!(report.coverage.gap_cells.len(), 100);
}

#[test]
fn a_flat_image_is_flagged_as_blurred_and_names_the_frame() {
    let frames = vec![
        nadir("sharp", 0.0, 0.0, 30.0),
        nadir("smudged", 10.0, 0.0, 30.0),
    ];
    let images = vec![Some(checker(40, 30)), Some(flat(40, 30))];
    let report = assess(&frames, &images, &QaConfig::default()).unwrap();
    let blur: Vec<_> = report.issues.iter().filter(|i| i.code == "blur").collect();
    assert_eq!(blur.len(), 1, "{:?}", report.issues);
    assert_eq!(blur[0].frame.as_deref(), Some("smudged"));
    assert_eq!(blur[0].severity, Severity::Warning);
    assert!(report.frames[1].blur_variance.unwrap() < 1e-9);
}

#[test]
fn lost_tracking_is_an_error_and_limited_tracking_a_warning() {
    let mut frames = vec![nadir("a", 0.0, 0.0, 30.0), nadir("b", 10.0, 0.0, 30.0)];
    frames[0].tracking = Tracking::NotAvailable;
    frames[1].tracking = Tracking::Limited;
    let report = assess(&frames, &[None, None], &QaConfig::default()).unwrap();
    let lost = report
        .issues
        .iter()
        .find(|i| i.code == "tracking-lost")
        .unwrap();
    assert_eq!(
        (lost.severity, lost.frame.as_deref()),
        (Severity::Error, Some("a"))
    );
    let limited = report
        .issues
        .iter()
        .find(|i| i.code == "tracking-limited")
        .unwrap();
    assert_eq!(limited.severity, Severity::Warning);
}

#[test]
fn frames_too_far_apart_fail_the_overlap_check() {
    // 40 m spacing against an 24 m footprint: no shared ground at all.
    let frames = vec![nadir("a", 0.0, 0.0, 30.0), nadir("b", 40.0, 0.0, 30.0)];
    let report = assess(&frames, &[None, None], &QaConfig::default()).unwrap();
    assert_eq!(
        report
            .issues
            .iter()
            .filter(|i| i.code == "low-overlap")
            .count(),
        2
    );
}
