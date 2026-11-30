// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reads the committed LAS fixture `test-data/las/three-points.las`.
//!
//! The file is a LAS 1.2, point format 0 file with three points, generated
//! from known values so the expected coordinates are exact.

#![allow(clippy::expect_used)] // integration test: a missing fixture should fail loudly

use std::path::PathBuf;

use tpt_c_las::{approximate_volume, classification, read_las};

fn fixture() -> Vec<u8> {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "test-data",
        "las",
        "three-points.las",
    ]
    .iter()
    .collect();
    std::fs::read(&path).expect("read test-data/las/three-points.las")
}

#[test]
fn fixture_header_matches_known_values() {
    let (h, _) = read_las(&fixture()).expect("fixture parses");
    assert_eq!((h.version_major, h.version_minor), (1, 2));
    assert_eq!(h.point_format, 0);
    assert_eq!(h.point_count, 3);
    assert_eq!(h.scale, [0.01; 3]);
    assert_eq!(h.min, [1.0, 1.0, 3.0]);
    assert_eq!(h.max, [3.0, 3.0, 5.0]);
    assert!((approximate_volume(&h) - 8.0).abs() < 1e-9);
}

#[test]
fn fixture_points_are_scaled_and_classified() {
    let (_, pts) = read_las(&fixture()).expect("fixture parses");
    assert_eq!(pts.len(), 3);
    assert!((pts[0].x - 1.0).abs() < 1e-9 && (pts[0].y - 2.0).abs() < 1e-9);
    assert!((pts[0].z - 3.0).abs() < 1e-9);
    assert_eq!(pts[0].intensity, 500);
    assert_eq!(pts[0].classification, classification::GROUND);
    assert_eq!(pts[1].classification, classification::BUILDING);
    assert_eq!(pts[2].classification, classification::WATER);
}
