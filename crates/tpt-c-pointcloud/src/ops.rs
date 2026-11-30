// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Deterministic processing over a [`PointCloud`].
//!
//! Every operation returns a new cloud or a plain index list. Randomised steps
//! take an explicit seed, so repeated calls give identical results.

use std::collections::{HashMap, HashSet};

use crate::{PointCloud, PointCloudError};

/// Keep one point per occupied voxel of edge length `cell`.
///
/// The first point seen in each voxel is kept, in input order. Voxels are
/// `floor(coordinate / cell)` on each axis. The output therefore has no more
/// points than the input or than the number of occupied voxels. Running it twice
/// with the same `cell` gives the same result as running it once.
///
/// # Errors
///
/// Returns [`PointCloudError::InvalidParameter`] unless `cell` is finite and
/// positive.
pub fn voxel_downsample(cloud: &PointCloud, cell: f64) -> Result<PointCloud, PointCloudError> {
    if !(cell.is_finite() && cell > 0.0) {
        return Err(PointCloudError::InvalidParameter(
            "voxel size must be finite and positive",
        ));
    }
    let mut seen: HashSet<[i64; 3]> = HashSet::new();
    let mut keep = Vec::new();
    for (i, p) in cloud.xyz().iter().enumerate() {
        let key = [
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        ];
        if seen.insert(key) {
            keep.push(i);
        }
    }
    Ok(cloud.select(&keep))
}

/// Keep points inside the inclusive box `[min, max]` on every axis.
pub fn crop(cloud: &PointCloud, min: [f64; 3], max: [f64; 3]) -> PointCloud {
    let keep: Vec<usize> = cloud
        .xyz()
        .iter()
        .enumerate()
        .filter(|(_, p)| (0..3).all(|a| p[a] >= min[a] && p[a] <= max[a]))
        .map(|(i, _)| i)
        .collect();
    cloud.select(&keep)
}

/// Keep points whose classification is in `classes`.
///
/// # Errors
///
/// Returns [`PointCloudError::MissingColumn`] if the cloud has no classification.
pub fn filter_classes(cloud: &PointCloud, classes: &[u8]) -> Result<PointCloud, PointCloudError> {
    let column = cloud
        .classification()
        .ok_or(PointCloudError::MissingColumn("classification"))?;
    let keep: Vec<usize> = column
        .iter()
        .enumerate()
        .filter(|(_, c)| classes.contains(c))
        .map(|(i, _)| i)
        .collect();
    Ok(cloud.select(&keep))
}

/// Keep points whose intensity lies in the inclusive range `[min, max]`.
///
/// # Errors
///
/// Returns [`PointCloudError::MissingColumn`] if the cloud has no intensity.
pub fn filter_intensity(
    cloud: &PointCloud,
    min: u16,
    max: u16,
) -> Result<PointCloud, PointCloudError> {
    let column = cloud
        .intensity()
        .ok_or(PointCloudError::MissingColumn("intensity"))?;
    let keep: Vec<usize> = column
        .iter()
        .enumerate()
        .filter(|(_, v)| **v >= min && **v <= max)
        .map(|(i, _)| i)
        .collect();
    Ok(cloud.select(&keep))
}

/// Remove statistical outliers.
///
/// For each point, the mean distance to its `k` nearest neighbours is computed.
/// Points whose mean distance exceeds the global mean plus `std_ratio` standard
/// deviations are removed. The neighbour search is brute force, so the cost is
/// O(n²) in the number of points. Use it on modest clouds, or downsample first.
/// If there are no more than `k` points, the cloud is returned unchanged.
///
/// # Errors
///
/// Returns [`PointCloudError::InvalidParameter`] if `k` is zero or `std_ratio` is
/// not finite and non-negative.
pub fn statistical_outlier_removal(
    cloud: &PointCloud,
    k: usize,
    std_ratio: f64,
) -> Result<PointCloud, PointCloudError> {
    if k == 0 {
        return Err(PointCloudError::InvalidParameter("k must be at least 1"));
    }
    if !(std_ratio.is_finite() && std_ratio >= 0.0) {
        return Err(PointCloudError::InvalidParameter(
            "std_ratio must be finite and non-negative",
        ));
    }
    let pts = cloud.xyz();
    let n = pts.len();
    if n <= k {
        return Ok(cloud.clone());
    }
    let mut mean_dist = Vec::with_capacity(n);
    let mut dists = Vec::with_capacity(n);
    for (i, p) in pts.iter().enumerate() {
        dists.clear();
        for (j, q) in pts.iter().enumerate() {
            if i != j {
                dists.push(distance(*p, *q));
            }
        }
        dists.select_nth_unstable_by(k - 1, |a, b| a.total_cmp(b));
        let mean = dists[..k].iter().sum::<f64>() / k as f64;
        mean_dist.push(mean);
    }
    let mu = mean_dist.iter().sum::<f64>() / n as f64;
    let var = mean_dist.iter().map(|d| (d - mu) * (d - mu)).sum::<f64>() / n as f64;
    let limit = mu + std_ratio * var.sqrt();
    let keep: Vec<usize> = (0..n).filter(|&i| mean_dist[i] <= limit).collect();
    Ok(cloud.select(&keep))
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// A uniform hash grid over point positions, for radius queries.
///
/// Points are bucketed by `floor(coordinate / cell)`. A query visits only the
/// buckets that can hold a match, so it is fast for clouds that are spread out.
#[derive(Clone, Debug)]
pub struct HashGrid {
    cell: f64,
    points: Vec<[f64; 3]>,
    buckets: HashMap<[i64; 3], Vec<usize>>,
}

impl HashGrid {
    /// Index `cloud` with buckets of edge length `cell`.
    ///
    /// # Errors
    ///
    /// Returns [`PointCloudError::InvalidParameter`] unless `cell` is finite and
    /// positive.
    pub fn new(cloud: &PointCloud, cell: f64) -> Result<Self, PointCloudError> {
        if !(cell.is_finite() && cell > 0.0) {
            return Err(PointCloudError::InvalidParameter(
                "grid cell must be finite and positive",
            ));
        }
        let points = cloud.xyz().to_vec();
        let mut buckets: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        for (i, p) in points.iter().enumerate() {
            buckets.entry(bucket(*p, cell)).or_default().push(i);
        }
        Ok(HashGrid {
            cell,
            points,
            buckets,
        })
    }

    /// Indices of every point within `radius` of `center`, sorted ascending.
    /// A negative or non-finite radius matches nothing.
    pub fn radius_query(&self, center: [f64; 3], radius: f64) -> Vec<usize> {
        if !(radius.is_finite() && radius >= 0.0) {
            return Vec::new();
        }
        let lo = bucket(
            [center[0] - radius, center[1] - radius, center[2] - radius],
            self.cell,
        );
        let hi = bucket(
            [center[0] + radius, center[1] + radius, center[2] + radius],
            self.cell,
        );
        let mut out = Vec::new();
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    if let Some(ids) = self.buckets.get(&[x, y, z]) {
                        for &i in ids {
                            if distance(self.points[i], center) <= radius {
                                out.push(i);
                            }
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }
}

fn bucket(p: [f64; 3], cell: f64) -> [i64; 3] {
    [
        (p[0] / cell).floor() as i64,
        (p[1] / cell).floor() as i64,
        (p[2] / cell).floor() as i64,
    ]
}

/// A plane `n · p + d = 0` with a unit normal and the points that fit it.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaneFit {
    /// Unit normal, with a non-negative z component.
    pub normal: [f64; 3],
    /// Offset `d` in `n · p + d = 0`.
    pub offset: f64,
    /// Indices of inlier points within the threshold, sorted ascending.
    pub inliers: Vec<usize>,
}

/// Fit a plane with RANSAC, deterministically.
///
/// Each iteration samples three distinct points with a generator seeded by
/// `seed`, builds the plane through them, and counts inliers (points within
/// `threshold` of the plane). The plane with the most inliers wins. Ties go to
/// the earliest sample. Returns `None` when there are fewer than three points,
/// `iterations` is zero, or no non-degenerate sample was found.
///
/// # Errors
///
/// Returns [`PointCloudError::InvalidParameter`] unless `threshold` is finite and
/// positive.
pub fn ransac_plane(
    cloud: &PointCloud,
    iterations: usize,
    threshold: f64,
    seed: u64,
) -> Result<Option<PlaneFit>, PointCloudError> {
    if !(threshold.is_finite() && threshold > 0.0) {
        return Err(PointCloudError::InvalidParameter(
            "threshold must be finite and positive",
        ));
    }
    let pts = cloud.xyz();
    let n = pts.len();
    if n < 3 || iterations == 0 {
        return Ok(None);
    }
    let mut rng = Lcg::new(seed);
    let mut best: Option<PlaneFit> = None;
    for _ in 0..iterations {
        let a = rng.below(n);
        let b = rng.below(n);
        let c = rng.below(n);
        if a == b || b == c || a == c {
            continue;
        }
        let Some((normal, offset)) = plane_through(pts[a], pts[b], pts[c]) else {
            continue;
        };
        let inliers: Vec<usize> = (0..n)
            .filter(|&i| (dot(normal, pts[i]) + offset).abs() <= threshold)
            .collect();
        let better = match &best {
            Some(current) => inliers.len() > current.inliers.len(),
            None => true,
        };
        if better {
            best = Some(PlaneFit {
                normal,
                offset,
                inliers,
            });
        }
    }
    Ok(best)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The plane through three points, or `None` when they are (nearly) collinear.
fn plane_through(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Option<([f64; 3], f64)> {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let len = dot(cross, cross).sqrt();
    if !(len.is_finite() && len > 1e-12) {
        return None;
    }
    let mut normal = [cross[0] / len, cross[1] / len, cross[2] / len];
    if normal[2] < 0.0 {
        normal = [-normal[0], -normal[1], -normal[2]];
    }
    Some((normal, -dot(normal, a)))
}

/// A small linear congruential generator. Its output is fully determined by the
/// seed, which is what makes RANSAC reproducible.
struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Lcg(seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407))
    }

    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    /// A value in `0..n` for `n > 0`.
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cloud(points: Vec<[f64; 3]>) -> PointCloud {
        PointCloud::from_xyz(points).unwrap()
    }

    #[test]
    fn voxel_downsample_keeps_one_point_per_voxel() {
        let c = cloud(vec![[0.1, 0.1, 0.1], [0.2, 0.2, 0.2], [1.5, 0.1, 0.1]]);
        let d = voxel_downsample(&c, 1.0).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d.xyz()[0], [0.1, 0.1, 0.1]);
    }

    #[test]
    fn voxel_downsample_is_idempotent_and_bounded() {
        let pts: Vec<[f64; 3]> = (0..200)
            .map(|i| {
                let f = f64::from(i);
                [(f * 0.37) % 10.0, (f * 0.91) % 7.0, (f * 0.53) % 5.0]
            })
            .collect();
        let c = cloud(pts);
        let once = voxel_downsample(&c, 0.8).unwrap();
        let twice = voxel_downsample(&once, 0.8).unwrap();
        assert_eq!(once, twice, "downsampling twice must equal once");
        assert!(once.len() <= c.len());
        let occupied: HashSet<[i64; 3]> = c.xyz().iter().map(|p| bucket(*p, 0.8)).collect();
        assert!(once.len() <= occupied.len());
    }

    #[test]
    fn voxel_downsample_rejects_bad_cells() {
        let c = cloud(vec![[0.0, 0.0, 0.0]]);
        assert!(voxel_downsample(&c, 0.0).is_err());
        assert!(voxel_downsample(&c, f64::NAN).is_err());
    }

    #[test]
    fn crop_is_inclusive_and_carries_attributes() {
        let mut c = PointCloud::new();
        for (x, class) in [(0.0, 2u8), (5.0, 6), (10.0, 9)] {
            c.push(crate::Point {
                xyz: [x, 0.0, 0.0],
                classification: Some(class),
                ..crate::Point::default()
            })
            .unwrap();
        }
        let out = crop(&c, [0.0, -1.0, -1.0], [5.0, 1.0, 1.0]);
        assert_eq!(out.len(), 2);
        assert_eq!(out.classification(), Some(&[2u8, 6][..]));
    }

    #[test]
    fn class_and_intensity_filters_need_their_columns() {
        let c = cloud(vec![[0.0, 0.0, 0.0]]);
        assert_eq!(
            filter_classes(&c, &[2]),
            Err(PointCloudError::MissingColumn("classification"))
        );
        assert_eq!(
            filter_intensity(&c, 0, 10),
            Err(PointCloudError::MissingColumn("intensity"))
        );
    }

    #[test]
    fn outlier_removal_drops_a_far_point_and_keeps_the_cluster() {
        let mut pts: Vec<[f64; 3]> = Vec::new();
        for i in 0..5 {
            for j in 0..5 {
                pts.push([f64::from(i) * 0.1, f64::from(j) * 0.1, 0.0]);
            }
        }
        pts.push([100.0, 100.0, 100.0]);
        let c = cloud(pts);
        let out = statistical_outlier_removal(&c, 4, 1.0).unwrap();
        assert_eq!(out.len(), 25);
        assert!(out.xyz().iter().all(|p| p[0] < 1.0));
    }

    #[test]
    fn hash_grid_matches_brute_force() {
        let pts: Vec<[f64; 3]> = (0..120)
            .map(|i| {
                let f = f64::from(i);
                [(f * 1.7) % 9.0, (f * 2.3) % 9.0, (f * 0.9) % 4.0]
            })
            .collect();
        let c = cloud(pts.clone());
        let grid = HashGrid::new(&c, 1.5).unwrap();
        for center in [[4.0, 4.0, 2.0], [0.0, 0.0, 0.0], [8.5, 1.0, 3.0]] {
            for radius in [0.5, 2.0, 6.0] {
                let mut brute: Vec<usize> = (0..pts.len())
                    .filter(|&i| distance(pts[i], center) <= radius)
                    .collect();
                brute.sort_unstable();
                assert_eq!(grid.radius_query(center, radius), brute);
            }
        }
    }

    #[test]
    fn ransac_recovers_a_known_plane_despite_outliers() {
        // The plane z = 2x - y + 1 with unit-ish normal from points on it.
        let mut pts = Vec::new();
        for i in 0..20 {
            for j in 0..10 {
                let (x, y) = (f64::from(i) * 0.5, f64::from(j) * 0.5);
                pts.push([x, y, 2.0 * x - y + 1.0]);
            }
        }
        // A few gross outliers well off the plane.
        pts.push([1.0, 1.0, 50.0]);
        pts.push([3.0, 2.0, -40.0]);
        pts.push([0.0, 4.0, 30.0]);
        let c = cloud(pts);
        let fit = ransac_plane(&c, 300, 0.01, 42)
            .unwrap()
            .expect("a plane is found");
        let n_len = dot(fit.normal, fit.normal).sqrt();
        assert!((n_len - 1.0).abs() < 1e-9);
        // Normal is proportional to (2, -1, -1) up to sign; z is non-negative.
        let expected = [2.0, -1.0, -1.0];
        let e_len = dot(expected, expected).sqrt();
        let unit_expected = [
            expected[0] / e_len,
            expected[1] / e_len,
            expected[2] / e_len,
        ];
        let ok = (0..3).all(|a| (fit.normal[a] - unit_expected[a]).abs() < 1e-6)
            || (0..3).all(|a| (fit.normal[a] + unit_expected[a]).abs() < 1e-6);
        assert!(ok, "normal {:?}", fit.normal);
        assert_eq!(fit.inliers.len(), 200);
    }

    #[test]
    fn ransac_is_deterministic_for_a_seed() {
        let c = cloud(
            (0..30)
                .map(|i| [f64::from(i), f64::from(i % 5), 0.0])
                .collect(),
        );
        let a = ransac_plane(&c, 50, 0.1, 7).unwrap();
        let b = ransac_plane(&c, 50, 0.1, 7).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn ransac_handles_too_few_points() {
        let c = cloud(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]);
        assert_eq!(ransac_plane(&c, 10, 0.1, 1).unwrap(), None);
    }
}
