// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! PCD and E57 reader tests. The E57 files are built in-test to the E57 page and
//! packet layout. They are not exported by another tool.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use tpt_c_pointcloud::{e57_from_bytes, pcd_from_bytes, PointCloudError};

const PAGE: usize = 1024;
const PAYLOAD: usize = 1020;

fn pcd_binary(points: &[(f32, f32, f32, u32, f32)]) -> Vec<u8> {
    let header = format!(
        "# .PCD v0.7 - Point Cloud Data file format\nVERSION 0.7\n\
         FIELDS x y z rgb intensity\nSIZE 4 4 4 4 4\nTYPE F F F U F\nCOUNT 1 1 1 1 1\n\
         WIDTH {n}\nHEIGHT 1\nVIEWPOINT 0 0 0 1 0 0 0\nPOINTS {n}\nDATA binary\n",
        n = points.len()
    );
    let mut out = header.into_bytes();
    for &(x, y, z, rgb, i) in points {
        out.extend_from_slice(&x.to_le_bytes());
        out.extend_from_slice(&y.to_le_bytes());
        out.extend_from_slice(&z.to_le_bytes());
        out.extend_from_slice(&rgb.to_le_bytes());
        out.extend_from_slice(&i.to_le_bytes());
    }
    out
}

#[test]
fn pcd_ascii_reads_coordinates_colour_and_intensity() {
    let text = "VERSION .7\nFIELDS x y z rgb intensity\nSIZE 4 4 4 4 4\nTYPE F F F U F\n\
                COUNT 1 1 1 1 1\nWIDTH 2\nHEIGHT 1\nPOINTS 2\nDATA ascii\n\
                1.0 2.0 3.0 16711680 40.6\n4 5 6 255 7\n";
    let cloud = pcd_from_bytes(text.as_bytes()).unwrap();
    assert_eq!(cloud.xyz(), &[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    // 0xFF0000 is pure red; the channel is scaled to 16 bits.
    assert_eq!(cloud.rgb().unwrap()[0], [65535, 0, 0]);
    assert_eq!(cloud.rgb().unwrap()[1], [0, 0, 65535]);
    assert_eq!(cloud.intensity().unwrap(), &[41, 7]);
}

#[test]
fn pcd_binary_reads_packed_rgb_stored_as_float_bits() {
    // A float whose bit pattern is 0x00_00_FF_00 (pure green) as PCL writes it.
    let green = f32::from_bits(0x0000_ff00);
    let cloud = pcd_from_bytes(&pcd_binary(&[(1.0, 2.0, 3.0, green.to_bits(), 9.0)])).unwrap();
    assert_eq!(cloud.xyz(), &[[1.0, 2.0, 3.0]]);
    assert_eq!(cloud.rgb().unwrap(), &[[0, 65535, 0]]);
    assert_eq!(cloud.intensity().unwrap(), &[9]);
}

#[test]
fn pcd_rejects_compressed_and_mismatched_bodies() {
    let mut compressed = pcd_binary(&[(0.0, 0.0, 0.0, 0, 0.0)]);
    let text =
        String::from_utf8_lossy(&compressed).replace("DATA binary", "DATA binary_compressed");
    compressed = text.into_bytes();
    assert!(matches!(
        pcd_from_bytes(&compressed),
        Err(PointCloudError::Unsupported(_))
    ));

    let mut short = pcd_binary(&[(0.0, 0.0, 0.0, 0, 0.0), (1.0, 1.0, 1.0, 0, 0.0)]);
    short.truncate(short.len() - 3);
    assert!(matches!(
        pcd_from_bytes(&short),
        Err(PointCloudError::Pcd(_))
    ));

    let wrong_count = String::from_utf8_lossy(&pcd_binary(&[(0.0, 0.0, 0.0, 0, 0.0)]))
        .replace("POINTS 1", "POINTS 5")
        .into_bytes();
    assert!(matches!(
        pcd_from_bytes(&wrong_count),
        Err(PointCloudError::Pcd(_))
    ));
}

#[test]
fn pcd_non_finite_coordinates_are_rejected() {
    let cloud = pcd_from_bytes(&pcd_binary(&[(f32::NAN, 0.0, 0.0, 0, 0.0)]));
    assert!(matches!(cloud, Err(PointCloudError::NonFinite { .. })));
}

#[test]
fn every_prefix_and_corruption_of_a_pcd_file_is_handled_without_panic() {
    let bytes = pcd_binary(&[(1.0, 2.0, 3.0, 0xff00, 5.0), (4.0, 5.0, 6.0, 0, 6.0)]);
    for n in 0..bytes.len() {
        let _ = pcd_from_bytes(&bytes[..n]);
    }
    for i in 0..bytes.len() {
        let mut b = bytes.clone();
        b[i] ^= 0xa5;
        let _ = pcd_from_bytes(&b);
    }
}

/// Options for building an E57 test file.
struct E57Spec<'a> {
    /// Attribute string for the three cartesian fields' XML element type.
    x_type: &'a str,
    /// Bytes per coordinate in the binary section (8 for double, 4 for single).
    coord_size: usize,
    /// Extra prototype element inserted before the coordinates.
    extra_prototype: &'a str,
    codecs: &'a str,
}

impl Default for E57Spec<'_> {
    fn default() -> Self {
        E57Spec {
            x_type: r#"type="Float" precision="double""#,
            coord_size: 8,
            extra_prototype: "",
            codecs: "",
        }
    }
}

/// Build an uncompressed E57 file with one data3D section. Points are packed as
/// data packets of up to 30 records, one packet per page, with a 4-byte CRC after
/// each 1020-byte payload.
fn build_e57(points: &[[f64; 3]], intensity: &[f32], spec: &E57Spec<'_>) -> Vec<u8> {
    // XML is placed first, then the binary section. Both are paged.
    let xml_probe = |bin_off: usize| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<e57Root type="Structure" xmlns="http://www.astm.org/COMMIT/E57/2010-e57-v1.0">
<formatName type="String"><![CDATA[E57 Format]]></formatName>
<data3D type="Vector" allowHeterogeneousChildren="1">
<vectorChild type="Structure">
<points type="CompressedVector" fileOffset="{bin_off:010}" recordCount="{n:010}">
<prototype type="Structure">
{extra}<cartesianX {xt}/>
<cartesianY {xt}/>
<cartesianZ {xt}/>
<intensity type="Float" precision="single"/>
</prototype>
{codecs}
</points>
</vectorChild>
</data3D>
</e57Root>"#,
            n = points.len(),
            extra = spec.extra_prototype,
            xt = spec.x_type,
            codecs = spec.codecs,
        )
    };
    let xml_len = xml_probe(0).len();
    assert_eq!(
        xml_len,
        xml_probe(9_999_999_999).len(),
        "fixed-width offsets"
    );
    let xml_pages = xml_len.div_ceil(PAYLOAD);
    let bin_off = PAGE * (1 + xml_pages);
    let xml = xml_probe(bin_off);
    assert_eq!(xml.len(), xml_len);

    let mut file = vec![0u8; PAGE];
    file[..8].copy_from_slice(b"ASTM-E57");
    file[8..12].copy_from_slice(&1u32.to_le_bytes());
    file[12..16].copy_from_slice(&0u32.to_le_bytes());
    file[24..32].copy_from_slice(&(PAGE as u64).to_le_bytes());
    file[32..40].copy_from_slice(&(xml.len() as u64).to_le_bytes());
    file[40..48].copy_from_slice(&(PAGE as u64).to_le_bytes());

    for chunk in xml.as_bytes().chunks(PAYLOAD) {
        let mut page = vec![0u8; PAGE];
        page[..chunk.len()].copy_from_slice(chunk);
        file.extend_from_slice(&page);
    }

    for (chunk_i, chunk) in points.chunks(30).enumerate() {
        let n = chunk.len();
        let streams = 4u16;
        let c = spec.coord_size;
        let lengths = [n * c, n * c, n * c, n * 4];
        let mut packet = vec![1u8, 0];
        packet.extend_from_slice(&((n - 1) as u16).to_le_bytes());
        packet.extend_from_slice(&streams.to_le_bytes());
        for l in lengths {
            packet.extend_from_slice(&(l as u16).to_le_bytes());
        }
        for axis in 0..3 {
            for p in chunk {
                if c == 4 {
                    packet.extend_from_slice(&(p[axis] as f32).to_le_bytes());
                } else {
                    packet.extend_from_slice(&p[axis].to_le_bytes());
                }
            }
        }
        for k in 0..n {
            let i = intensity[chunk_i * 30 + k];
            packet.extend_from_slice(&i.to_le_bytes());
        }
        while packet.len() % 4 != 0 {
            packet.push(0);
        }
        assert!(packet.len() <= PAYLOAD, "test packet must fit in a page");
        let mut page = vec![0u8; PAGE];
        page[..packet.len()].copy_from_slice(&packet);
        file.extend_from_slice(&page);
    }
    let total = file.len() as u64;
    file[16..24].copy_from_slice(&total.to_le_bytes());
    file
}

fn sample_points(n: usize) -> (Vec<[f64; 3]>, Vec<f32>) {
    let pts = (0..n)
        .map(|i| {
            let f = i as f64;
            [f * 0.25, -f * 1.5, 10.0 + f]
        })
        .collect();
    let intensity = (0..n).map(|i| (i % 200) as f32).collect();
    (pts, intensity)
}

#[test]
fn e57_round_trip_reads_every_record_across_pages() {
    // 75 records fill three data packets (30, 30 and 15).
    let (pts, intensity) = sample_points(75);
    let file = build_e57(&pts, &intensity, &E57Spec::default());
    let cloud = e57_from_bytes(&file).unwrap();
    assert_eq!(cloud.xyz(), pts.as_slice());
    let got: Vec<u16> = cloud.intensity().unwrap().to_vec();
    let want: Vec<u16> = intensity.iter().map(|&v| v as u16).collect();
    assert_eq!(got, want);
}

#[test]
fn e57_reads_single_precision_coordinates() {
    let spec = E57Spec {
        x_type: r#"type="Float" precision="single""#,
        coord_size: 4,
        ..E57Spec::default()
    };
    // Values chosen to be exact in f32.
    let pts = vec![[1.5, 2.25, -3.0], [0.5, 0.0, 8.0]];
    let file = build_e57(&pts, &[1.0, 2.0], &spec);
    assert_eq!(e57_from_bytes(&file).unwrap().xyz(), pts.as_slice());
}

#[test]
fn e57_scaled_integer_coordinates_are_unsupported() {
    let spec = E57Spec {
        x_type: r#"type="ScaledInteger" minimum="0" maximum="1000" scale="0.001""#,
        ..E57Spec::default()
    };
    let (pts, intensity) = sample_points(3);
    let file = build_e57(&pts, &intensity, &spec);
    match e57_from_bytes(&file) {
        Err(PointCloudError::Unsupported(msg)) => assert!(msg.contains("cartesianX"), "{msg}"),
        other => panic!("expected Unsupported, got {other:?}"),
    }
}

#[test]
fn e57_invalid_state_field_is_refused() {
    let spec = E57Spec {
        extra_prototype: r#"<cartesianInvalidState type="Integer" minimum="0" maximum="2"/>"#,
        ..E57Spec::default()
    };
    let (pts, intensity) = sample_points(2);
    let file = build_e57(&pts, &intensity, &spec);
    assert!(matches!(
        e57_from_bytes(&file),
        Err(PointCloudError::Unsupported(_))
    ));
}

#[test]
fn e57_other_codecs_are_unsupported() {
    let spec = E57Spec {
        codecs: r#"<codecs><vectorChild type="CompressedVectorNode"><zlibCodec/></vectorChild></codecs>"#,
        ..E57Spec::default()
    };
    let (pts, intensity) = sample_points(2);
    let file = build_e57(&pts, &intensity, &spec);
    assert!(matches!(
        e57_from_bytes(&file),
        Err(PointCloudError::Unsupported(_))
    ));
}

#[test]
fn e57_rejects_bad_signature_and_wrong_page_size() {
    let (pts, intensity) = sample_points(2);
    let mut file = build_e57(&pts, &intensity, &E57Spec::default());
    file[0] = b'X';
    assert!(matches!(
        e57_from_bytes(&file),
        Err(PointCloudError::E57(_))
    ));

    let mut file = build_e57(&pts, &intensity, &E57Spec::default());
    file[40..48].copy_from_slice(&512u64.to_le_bytes());
    assert!(matches!(
        e57_from_bytes(&file),
        Err(PointCloudError::E57(_))
    ));
}

#[test]
fn every_prefix_and_corruption_of_an_e57_file_is_handled_without_panic() {
    let (pts, intensity) = sample_points(4);
    let file = build_e57(&pts, &intensity, &E57Spec::default());
    // Truncations at every byte would be quadratic in the file size, so step through
    // the header, the XML page and the first packet densely and sample the rest.
    let mut cut = 0usize;
    while cut < file.len() {
        let _ = e57_from_bytes(&file[..cut]);
        cut += if cut < 2 * PAGE + 200 { 1 } else { 97 };
    }
    for i in (0..file.len()).step_by(7) {
        let mut b = file.clone();
        b[i] ^= 0x5a;
        let _ = e57_from_bytes(&b);
    }
}

#[test]
fn committed_pcd_fixture_reads_the_unit_cube() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../test-data/pointcloud/cube.pcd"
    );
    let bytes = std::fs::read(path).unwrap();
    let cloud = pcd_from_bytes(&bytes).unwrap();
    assert_eq!(cloud.len(), 8);
    assert_eq!(cloud.bounds(), Some(([0.0; 3], [1.0; 3])));
    assert_eq!(cloud.rgb().unwrap()[0], [65535, 0, 0]);
    assert_eq!(cloud.rgb().unwrap()[4], [0, 0, 65535]);
    assert_eq!(cloud.intensity().unwrap()[7], 8);
}
