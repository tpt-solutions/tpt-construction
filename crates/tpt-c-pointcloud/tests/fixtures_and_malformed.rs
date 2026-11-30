// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fixture reads and malformed-input robustness for the point-cloud readers.
//!
//! Every prefix and every single-byte corruption of the committed PLY fixture must
//! return `Ok` or `Err`. A panic here would crash the host process.

#![allow(clippy::expect_used)] // integration test: a missing fixture should fail loudly

use std::path::PathBuf;

use tpt_c_pointcloud::{ops, ply_from_bytes, xyz_from_str};

fn fixture(relative: &str) -> Vec<u8> {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", "test-data"]
        .iter()
        .collect::<PathBuf>()
        .join(relative);
    std::fs::read(&path).expect("read committed fixture")
}

#[test]
fn cube_ply_reads_eight_vertices_with_colour_and_class() {
    let c = ply_from_bytes(&fixture("pointcloud/cube.ply")).expect("cube parses");
    assert_eq!(c.len(), 8);
    assert_eq!(c.bounds(), Some(([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])));
    let rgb = c.rgb().expect("colour present");
    assert_eq!(rgb[0], [255, 0, 0]);
    assert_eq!(rgb[7], [0, 0, 255]);
    assert_eq!(c.classification().expect("class present")[4], 6);
}

#[test]
fn cube_ply_downsample_is_idempotent() {
    let c = ply_from_bytes(&fixture("pointcloud/cube.ply")).expect("cube parses");
    let once = ops::voxel_downsample(&c, 0.5).expect("valid cell");
    let twice = ops::voxel_downsample(&once, 0.5).expect("valid cell");
    assert_eq!(once, twice);
    // A 0.5 m voxel grid over a unit cube has 8 occupied cells, one per corner.
    assert_eq!(once.len(), 8);
}

#[test]
fn every_prefix_of_the_ply_fixture_is_handled_without_panic() {
    let bytes = fixture("pointcloud/cube.ply");
    for end in 0..=bytes.len() {
        let _ = ply_from_bytes(&bytes[..end]);
    }
}

#[test]
fn every_single_byte_corruption_of_the_ply_fixture_is_handled() {
    let bytes = fixture("pointcloud/cube.ply");
    for at in 0..bytes.len() {
        for replacement in [b'x', b'-', b'9', b'\n', 0u8] {
            let mut damaged = bytes.clone();
            damaged[at] = replacement;
            let _ = ply_from_bytes(&damaged);
        }
    }
}

#[test]
fn every_prefix_of_an_xyz_text_is_handled_without_panic() {
    let text = "# sample\n1 2 3\n4.5,5.5,6.5\n7 8 9 extra\n";
    for end in 0..=text.len() {
        if text.is_char_boundary(end) {
            let _ = xyz_from_str(&text[..end]);
        }
    }
}

#[test]
fn binary_ply_with_a_truncated_body_is_an_error() {
    let mut data = b"ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nend_header\n".to_vec();
    data.extend_from_slice(&1.0f32.to_le_bytes()); // only 4 of 36 bytes
    assert!(ply_from_bytes(&data).is_err());
}

#[test]
fn las_fixture_converts_through_the_adapter() {
    let c = tpt_c_pointcloud::from_las(&fixture("las/three-points.las")).expect("las parses");
    assert_eq!(c.len(), 3);
}
