// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Malformed-input robustness for the BCF markup parser.
//!
//! BCF archives come from many authoring tools, so markup is often truncated or
//! damaged. Every prefix of a valid file, and every single-character deletion or
//! substitution, must produce `Ok` or `Err`, never a panic.

#![allow(clippy::expect_used)] // integration test: a missing fixture should fail loudly

use std::path::PathBuf;

use tpt_c_bcf::BcfMarkup;

fn sample() -> String {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "test-data",
        "bcf",
        "markup.bcf",
    ]
    .iter()
    .collect();
    std::fs::read_to_string(&path).expect("read test-data/bcf/markup.bcf")
}

#[test]
fn valid_sample_parses() {
    BcfMarkup::from_xml(&sample()).expect("sample markup parses");
}

#[test]
fn every_truncation_is_handled() {
    let src = sample();
    for end in (0..src.len()).filter(|&i| src.is_char_boundary(i)) {
        let _ = BcfMarkup::from_xml(&src[..end]);
    }
}

#[test]
fn every_single_character_deletion_is_handled() {
    let src = sample();
    for (pos, ch) in src.char_indices() {
        let mut damaged = String::with_capacity(src.len());
        damaged.push_str(&src[..pos]);
        damaged.push_str(&src[pos + ch.len_utf8()..]);
        let _ = BcfMarkup::from_xml(&damaged);
    }
}

#[test]
fn quote_and_markup_substitution_is_handled() {
    let src = sample();
    const SUBSTITUTES: [char; 5] = ['"', '\'', '<', '>', '&'];
    for (pos, ch) in src.char_indices() {
        for sub in SUBSTITUTES {
            if sub == ch {
                continue;
            }
            let mut damaged = String::with_capacity(src.len());
            damaged.push_str(&src[..pos]);
            damaged.push(sub);
            damaged.push_str(&src[pos + ch.len_utf8()..]);
            let _ = BcfMarkup::from_xml(&damaged);
        }
    }
}

#[test]
fn degenerate_inputs_are_errors_not_panics() {
    for input in [
        "",
        "<",
        "<Markup",
        "<Markup attr=",
        "<a b='",
        "</Markup>",
        "&#x;",
    ] {
        let _ = BcfMarkup::from_xml(input);
    }
}

#[test]
fn truncated_inside_an_element_is_an_error() {
    // Regression: end of input inside element content used to loop forever.
    assert!(BcfMarkup::from_xml("<Markup><Topic>abc").is_err());
    assert!(BcfMarkup::from_xml("<Markup>").is_err());
}
