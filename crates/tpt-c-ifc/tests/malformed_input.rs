// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Malformed-input robustness for the IFC (STEP) parser.
//!
//! Exported IFC files are often truncated or damaged. Every prefix of a valid
//! file, and every single-character deletion or substitution, must produce
//! `Ok` or `Err`. A panic here would crash the host process.

#![allow(clippy::expect_used)] // integration test: a missing fixture should fail loudly

use std::path::PathBuf;

fn sample() -> String {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "test-data",
        "ifc",
        "sample.ifc",
    ]
    .iter()
    .collect();
    std::fs::read_to_string(&path).expect("read test-data/ifc/sample.ifc")
}

/// Parse and convert, discarding results. The assertion is that nothing panics.
fn exercise(source: &str) {
    if let Ok(doc) = tpt_c_ifc::parse(source) {
        let _ = tpt_c_ifc::to_model(&doc);
    }
}

#[test]
fn valid_sample_parses_and_converts() {
    let doc = tpt_c_ifc::parse(&sample()).expect("sample parses");
    tpt_c_ifc::to_model(&doc).expect("sample converts");
}

#[test]
fn every_truncation_is_handled() {
    let src = sample();
    for end in (0..src.len()).filter(|&i| src.is_char_boundary(i)) {
        exercise(&src[..end]);
    }
}

#[test]
fn every_single_character_deletion_is_handled() {
    let src = sample();
    for (pos, ch) in src.char_indices() {
        let mut damaged = String::with_capacity(src.len());
        damaged.push_str(&src[..pos]);
        damaged.push_str(&src[pos + ch.len_utf8()..]);
        exercise(&damaged);
    }
}

#[test]
fn stray_punctuation_substitution_is_handled() {
    let src = sample();
    const SUBSTITUTES: [char; 7] = ['(', ')', '\'', '#', ';', '=', '\u{0}'];
    for (pos, ch) in src.char_indices() {
        for sub in SUBSTITUTES {
            if sub == ch {
                continue;
            }
            let mut damaged = String::with_capacity(src.len());
            damaged.push_str(&src[..pos]);
            damaged.push(sub);
            damaged.push_str(&src[pos + ch.len_utf8()..]);
            exercise(&damaged);
        }
    }
}

#[test]
fn empty_and_whitespace_inputs_are_errors_not_panics() {
    for input in ["", " ", "\n\n", "ISO-10303-21;", "DATA;", "#1=;"] {
        exercise(input);
    }
}
