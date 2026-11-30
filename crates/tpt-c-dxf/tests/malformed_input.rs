// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Malformed-input robustness for the DXF parser.
//!
//! DXF is a tagged, line-oriented format written by many tools, so files are
//! often truncated or damaged. Every prefix of a valid file, and every
//! single-character deletion or substitution, must produce `Ok` or `Err`, never
//! a panic.

use tpt_c_dxf::DxfDocument;

/// A small valid DXF: one line and one circle inside an ENTITIES section.
const SAMPLE: &str = "0
SECTION
2
ENTITIES
0
LINE
8
0
10
0.0
20
0.0
30
0.0
11
10.0
21
0.0
31
0.0
0
CIRCLE
8
0
10
5.0
20
5.0
40
2.0
0
ENDSEC
0
EOF
";

#[test]
fn valid_sample_parses() {
    let doc = DxfDocument::parse(SAMPLE).expect("sample parses");
    assert_eq!(doc.len(), 2);
}

#[test]
fn every_truncation_is_handled() {
    for end in 0..=SAMPLE.len() {
        if SAMPLE.is_char_boundary(end) {
            let doc = DxfDocument::parse(&SAMPLE[..end]);
            if let Ok(doc) = doc {
                let _ = doc.segments();
            }
        }
    }
}

#[test]
fn every_single_character_deletion_is_handled() {
    for (pos, ch) in SAMPLE.char_indices() {
        let mut damaged = String::with_capacity(SAMPLE.len());
        damaged.push_str(&SAMPLE[..pos]);
        damaged.push_str(&SAMPLE[pos + ch.len_utf8()..]);
        if let Ok(doc) = DxfDocument::parse(&damaged) {
            let _ = doc.segments();
        }
    }
}

#[test]
fn non_numeric_and_garbage_values_are_handled() {
    for sub in ["nan", "inf", "-", "1e999", "", "abc", "\u{0}"] {
        let damaged = SAMPLE.replacen("10.0", sub, 1);
        if let Ok(doc) = DxfDocument::parse(&damaged) {
            let _ = doc.segments();
        }
    }
}
