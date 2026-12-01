# 21. Read, thin and classify a point cloud

> **Crates used:** `tpt-c-pointcloud`

`tpt-c-pointcloud` reads PLY, PCD, E57, XYZ text and LAS into one neutral
`PointCloud`. Then it thins the cloud, separates ground, and fits a DEM. This
recipe builds a small ASCII PCD in memory, so it runs without a scan on disk. In a
project, replace the in-memory text with `std::fs::read("scan.pcd")?`, or use
`e57_from_bytes` for `.e57` files.

## Cargo.toml

```toml
[dependencies]
tpt-c-pointcloud = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_pointcloud::{ops, pcd_from_bytes, surface, surface::Dem};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A 4 m × 4 m patch of ground at 0.5 m spacing: a 9 × 9 grid, 81 points, with
    // a gentle ripple. The header's POINTS must match the number of body lines.
    let mut text = String::from(
        "# .PCD v0.7\nVERSION 0.7\nFIELDS x y z intensity\nSIZE 4 4 4 4\n\
         TYPE F F F U\nCOUNT 1 1 1 1\nWIDTH 81\nHEIGHT 1\nPOINTS 81\nDATA ascii\n",
    );
    for i in 0..9 {
        for j in 0..9 {
            let (x, y) = (i as f64 * 0.5, j as f64 * 0.5);
            let z = 0.02 * (x * 0.8).sin();
            text.push_str(&format!("{x} {y} {z} 120\n"));
        }
    }
    let cloud = pcd_from_bytes(text.as_bytes())?;
    println!("read {} points, bounds {:?}", cloud.len(), cloud.bounds());

    // Thin to one point per 1 m voxel. Applying it twice changes nothing more.
    let thinned = ops::voxel_downsample(&cloud, 1.0)?;
    println!("after 1.0 m voxel downsample: {} points", thinned.len());

    // Ground: points within 5 cm of the lowest point in their 1 m cell.
    let is_ground = surface::classify_ground_grid_min(&thinned, 1.0, 0.05)?;
    let keep: Vec<usize> = is_ground
        .iter()
        .enumerate()
        .filter_map(|(i, &g)| g.then_some(i))
        .collect();
    let ground = thinned.select(&keep);
    println!("ground points: {}", ground.len());

    // Surface normals from a 1.5 m neighbourhood. On a 1 m grid the search radius
    // must reach the diagonal neighbours (√2 m away), or edge points have too few
    // neighbours and come back as None. On ground the normals point up.
    let normals = surface::estimate_normals(&ground, 1.5)?;
    let up = normals.iter().flatten().filter(|n| n[2] > 0.9).count();
    println!("normals pointing up: {up} of {}", normals.len());

    // A 1 m DEM of the ground, sampled at one point.
    let dem = Dem::from_points(ground.xyz(), 1.0)?;
    println!(
        "DEM {}×{} cells, sample at (2, 2): {:?}",
        dem.cols(),
        dem.rows(),
        dem.sample(2.0, 2.0)
    );
    Ok(())
}
```

## What to expect

The thinned cloud keeps one point per 1 m voxel, so the 81 points fall to 25.
With 0.5 m voxels over 0.5 m spacing nothing would merge. The ground pass keeps
every point, because the ripple is under 5 cm within each 1 m cell. Normals come
back as `None` for points with fewer than three neighbours in range, which is
why the search radius is 1.5 m rather than 1 m. The normals on this flat patch
point up. The DEM holds the mean ground height per 1 m
cell, which gives a 5 × 5 grid.

## Notes

- `pcd_from_bytes` reads `DATA ascii` and `DATA binary`. It refuses
  `binary_compressed` with an explicit unsupported error.
- `e57_from_bytes` reads the uncompressed E57 subset. It refuses scaled-integer
  coordinates by name. It has been tested only on files built to the E57 layout.
- Ground classification is a simple grid-minimum rule. It does not handle steep
  slopes well.
