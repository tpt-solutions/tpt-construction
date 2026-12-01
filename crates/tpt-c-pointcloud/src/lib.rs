// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Neutral point-cloud type with readers and deterministic processing.
//!
//! A [`PointCloud`] stores coordinates as a column of `[x, y, z]` values, plus
//! optional attribute columns (colour, intensity, classification, GPS time).
//! Every column is either absent or exactly as long as the coordinate column, and
//! every coordinate is finite. Those invariants hold on construction, on
//! [`PointCloud::push`], and on deserialization.
//!
//! Readers live in [`io`] (XYZ text, ASCII and little-endian binary PLY, and an
//! adapter for [`tpt_c_las`] files), [`pcd`] (PCD ASCII and binary) and [`e57`]
//! (uncompressed E57 subset). Processing lives in [`ops`]: voxel
//! downsampling, crop and attribute filters, statistical outlier removal, a
//! uniform hash grid for radius queries, and seeded RANSAC plane fitting.
//!
//! Everything is deterministic and runs without threads or file access, so the
//! crate compiles for `wasm32-unknown-unknown`.

pub mod e57;
pub mod io;
pub mod ops;
pub mod pcd;
pub mod surface;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use e57::e57_from_bytes;
pub use io::{from_las, ply_from_bytes, xyz_from_str};
pub use ops::{HashGrid, PlaneFit};
pub use pcd::pcd_from_bytes;
pub use surface::{CutFill, Dem, Plane, Tin};

/// Errors raised while building, reading or processing point clouds.
#[derive(Debug, Error, PartialEq)]
pub enum PointCloudError {
    /// A coordinate was NaN or infinite.
    #[error("point {index} has a non-finite coordinate")]
    NonFinite {
        /// Zero-based index of the offending point.
        index: usize,
    },
    /// An attribute column does not match the number of points.
    #[error("column `{column}` has {found} values for {expected} points")]
    ColumnLength {
        /// Name of the column.
        column: &'static str,
        /// Number of points.
        expected: usize,
        /// Number of values supplied.
        found: usize,
    },
    /// A point was pushed without a value for a column the cloud already has,
    /// or with a value for a column the cloud does not have.
    #[error("column `{0}` is not consistent with the points already in the cloud")]
    ColumnMismatch(&'static str),
    /// A filter needs an attribute column the cloud does not carry.
    #[error("the cloud has no `{0}` column")]
    MissingColumn(&'static str),
    /// A PLY file uses a format this crate does not read.
    #[error("unsupported PLY format: {0}")]
    UnsupportedPly(String),
    /// A PLY header is malformed.
    #[error("malformed PLY header: {0}")]
    PlyHeader(String),
    /// PLY body data is truncated or malformed.
    #[error("malformed PLY data: {0}")]
    PlyData(String),
    /// An XYZ text line is malformed.
    #[error("malformed XYZ line {line}: {reason}")]
    Xyz {
        /// One-based line number.
        line: usize,
        /// What was wrong with the line.
        reason: String,
    },
    /// A LAS file could not be read.
    #[error("LAS input: {0}")]
    Las(#[from] tpt_c_las::LasError),
    /// A PCD file is malformed or truncated.
    #[error("malformed PCD: {0}")]
    Pcd(String),
    /// An E57 file is malformed or truncated.
    #[error("malformed E57: {0}")]
    E57(String),
    /// A file uses a feature this crate does not read. The message names it.
    #[error("unsupported feature: {0}")]
    Unsupported(String),
    /// A processing parameter is out of range.
    #[error("invalid parameter: {0}")]
    InvalidParameter(&'static str),
}

/// One point with its optional attributes, used by [`PointCloud::push`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Position `[x, y, z]`; must be finite.
    pub xyz: [f64; 3],
    /// 16-bit RGB colour.
    pub rgb: Option<[u16; 3]>,
    /// Return intensity.
    pub intensity: Option<u16>,
    /// Classification code.
    pub classification: Option<u8>,
    /// GPS time.
    pub gps_time: Option<f64>,
}

/// A point cloud in structure-of-arrays form.
///
/// Columns are private so the length and finiteness invariants cannot be broken.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawPointCloud")]
pub struct PointCloud {
    /// Coordinate reference system tag, if known (for example `EPSG:27700`).
    pub crs: Option<String>,
    xyz: Vec<[f64; 3]>,
    rgb: Option<Vec<[u16; 3]>>,
    intensity: Option<Vec<u16>>,
    classification: Option<Vec<u8>>,
    gps_time: Option<Vec<f64>>,
}

/// Unvalidated shape of a [`PointCloud`], used for deserialization.
#[derive(Deserialize, Serialize)]
struct RawPointCloud {
    crs: Option<String>,
    xyz: Vec<[f64; 3]>,
    rgb: Option<Vec<[u16; 3]>>,
    intensity: Option<Vec<u16>>,
    classification: Option<Vec<u8>>,
    gps_time: Option<Vec<f64>>,
}

impl TryFrom<RawPointCloud> for PointCloud {
    type Error = PointCloudError;

    fn try_from(raw: RawPointCloud) -> Result<Self, Self::Error> {
        let n = raw.xyz.len();
        check_len("rgb", raw.rgb.as_ref().map(Vec::len), n)?;
        check_len("intensity", raw.intensity.as_ref().map(Vec::len), n)?;
        check_len(
            "classification",
            raw.classification.as_ref().map(Vec::len),
            n,
        )?;
        check_len("gps_time", raw.gps_time.as_ref().map(Vec::len), n)?;
        for (index, p) in raw.xyz.iter().enumerate() {
            if !p.iter().all(|v| v.is_finite()) {
                return Err(PointCloudError::NonFinite { index });
            }
        }
        Ok(PointCloud {
            crs: raw.crs,
            xyz: raw.xyz,
            rgb: raw.rgb,
            intensity: raw.intensity,
            classification: raw.classification,
            gps_time: raw.gps_time,
        })
    }
}

fn check_len(
    column: &'static str,
    len: Option<usize>,
    expected: usize,
) -> Result<(), PointCloudError> {
    match len {
        Some(found) if found != expected => Err(PointCloudError::ColumnLength {
            column,
            expected,
            found,
        }),
        _ => Ok(()),
    }
}

impl PointCloud {
    /// An empty cloud with no attribute columns.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a cloud from coordinates alone.
    ///
    /// # Errors
    ///
    /// Returns [`PointCloudError::NonFinite`] if any coordinate is NaN or infinite.
    pub fn from_xyz(points: Vec<[f64; 3]>) -> Result<Self, PointCloudError> {
        let raw = RawPointCloud {
            crs: None,
            xyz: points,
            rgb: None,
            intensity: None,
            classification: None,
            gps_time: None,
        };
        PointCloud::try_from(raw)
    }

    /// Append one point.
    ///
    /// The first point fixes which attribute columns the cloud carries. Later
    /// points must supply exactly those columns.
    ///
    /// # Errors
    ///
    /// Returns [`PointCloudError::NonFinite`] for a non-finite coordinate or GPS
    /// time, and [`PointCloudError::ColumnMismatch`] when the attribute set
    /// differs from the cloud's existing columns.
    pub fn push(&mut self, p: Point) -> Result<(), PointCloudError> {
        let index = self.xyz.len();
        if !p.xyz.iter().all(|v| v.is_finite()) || p.gps_time.is_some_and(|t| !t.is_finite()) {
            return Err(PointCloudError::NonFinite { index });
        }
        if index == 0 {
            self.rgb = p.rgb.map(|v| vec![v]);
            self.intensity = p.intensity.map(|v| vec![v]);
            self.classification = p.classification.map(|v| vec![v]);
            self.gps_time = p.gps_time.map(|v| vec![v]);
        } else {
            push_column(&mut self.rgb, "rgb", p.rgb)?;
            push_column(&mut self.intensity, "intensity", p.intensity)?;
            push_column(&mut self.classification, "classification", p.classification)?;
            push_column(&mut self.gps_time, "gps_time", p.gps_time)?;
        }
        self.xyz.push(p.xyz);
        Ok(())
    }

    /// Number of points.
    pub fn len(&self) -> usize {
        self.xyz.len()
    }

    /// True when the cloud has no points.
    pub fn is_empty(&self) -> bool {
        self.xyz.is_empty()
    }

    /// Coordinates `[x, y, z]` of every point, in order.
    pub fn xyz(&self) -> &[[f64; 3]] {
        &self.xyz
    }

    /// RGB colours, when the cloud carries them.
    pub fn rgb(&self) -> Option<&[[u16; 3]]> {
        self.rgb.as_deref()
    }

    /// Intensities, when the cloud carries them.
    pub fn intensity(&self) -> Option<&[u16]> {
        self.intensity.as_deref()
    }

    /// Classification codes, when the cloud carries them.
    pub fn classification(&self) -> Option<&[u8]> {
        self.classification.as_deref()
    }

    /// GPS times, when the cloud carries them.
    pub fn gps_time(&self) -> Option<&[f64]> {
        self.gps_time.as_deref()
    }

    /// Axis-aligned bounds `(min, max)`, or `None` for an empty cloud.
    pub fn bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        let first = *self.xyz.first()?;
        let mut min = first;
        let mut max = first;
        for p in &self.xyz {
            for axis in 0..3 {
                min[axis] = min[axis].min(p[axis]);
                max[axis] = max[axis].max(p[axis]);
            }
        }
        Some((min, max))
    }

    /// A new cloud holding the points at `indices`, in the order given, with
    /// every attribute column carried across. Indices past the end are skipped.
    pub fn select(&self, indices: &[usize]) -> PointCloud {
        let mut out = PointCloud {
            crs: self.crs.clone(),
            rgb: self.rgb.as_ref().map(|_| Vec::new()),
            intensity: self.intensity.as_ref().map(|_| Vec::new()),
            classification: self.classification.as_ref().map(|_| Vec::new()),
            gps_time: self.gps_time.as_ref().map(|_| Vec::new()),
            ..PointCloud::default()
        };
        for &i in indices {
            let Some(&p) = self.xyz.get(i) else { continue };
            out.xyz.push(p);
            if let (Some(dst), Some(src)) = (out.rgb.as_mut(), self.rgb.as_ref()) {
                dst.push(src[i]);
            }
            if let (Some(dst), Some(src)) = (out.intensity.as_mut(), self.intensity.as_ref()) {
                dst.push(src[i]);
            }
            if let (Some(dst), Some(src)) =
                (out.classification.as_mut(), self.classification.as_ref())
            {
                dst.push(src[i]);
            }
            if let (Some(dst), Some(src)) = (out.gps_time.as_mut(), self.gps_time.as_ref()) {
                dst.push(src[i]);
            }
        }
        out
    }
}

fn push_column<T>(
    column: &mut Option<Vec<T>>,
    name: &'static str,
    value: Option<T>,
) -> Result<(), PointCloudError> {
    match (column.as_mut(), value) {
        (Some(col), Some(v)) => col.push(v),
        (None, None) => {}
        _ => return Err(PointCloudError::ColumnMismatch(name)),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64) -> Point {
        Point {
            xyz: [x, 0.0, 0.0],
            ..Point::default()
        }
    }

    #[test]
    fn from_xyz_rejects_non_finite_coordinates() {
        assert_eq!(
            PointCloud::from_xyz(vec![[0.0, 0.0, 0.0], [f64::NAN, 0.0, 0.0]]),
            Err(PointCloudError::NonFinite { index: 1 })
        );
    }

    #[test]
    fn push_fixes_the_attribute_set_on_the_first_point() {
        let mut c = PointCloud::new();
        c.push(Point {
            intensity: Some(5),
            ..point(0.0)
        })
        .unwrap();
        assert_eq!(
            c.push(point(1.0)),
            Err(PointCloudError::ColumnMismatch("intensity"))
        );
        c.push(Point {
            intensity: Some(6),
            ..point(1.0)
        })
        .unwrap();
        assert_eq!(c.intensity(), Some(&[5u16, 6][..]));
        assert_eq!(c.rgb(), None);
    }

    #[test]
    fn bounds_cover_every_point() {
        let c = PointCloud::from_xyz(vec![[1.0, -2.0, 3.0], [-4.0, 5.0, 0.0]]).unwrap();
        assert_eq!(c.bounds(), Some(([-4.0, -2.0, 0.0], [1.0, 5.0, 3.0])));
        assert_eq!(PointCloud::new().bounds(), None);
    }

    #[test]
    fn deserialize_enforces_column_lengths() {
        let bad = r#"{"crs":null,"xyz":[[0,0,0],[1,1,1]],"rgb":[[1,2,3]],"intensity":null,
            "classification":null,"gps_time":null}"#;
        assert!(serde_json::from_str::<PointCloud>(bad).is_err());
        let good = r#"{"crs":"EPSG:27700","xyz":[[0,0,0]],"rgb":[[1,2,3]],"intensity":null,
            "classification":null,"gps_time":null}"#;
        let c: PointCloud = serde_json::from_str(good).unwrap();
        assert_eq!(c.crs.as_deref(), Some("EPSG:27700"));
        assert_eq!(c.rgb(), Some(&[[1u16, 2, 3]][..]));
    }

    #[test]
    fn serde_round_trip_preserves_the_cloud() {
        let mut c = PointCloud::new();
        c.push(Point {
            xyz: [1.5, 2.5, 3.5],
            rgb: Some([1, 2, 3]),
            classification: Some(2),
            ..Point::default()
        })
        .unwrap();
        let back: PointCloud = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
    }
}
