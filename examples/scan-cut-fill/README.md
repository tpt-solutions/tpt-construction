# scan-cut-fill

Runs the scan-to-earthwork workflow on a synthetic site, so it needs no input
files.

1. Builds a design floor (a 20 m × 20 m mesh at z = 0) and an as-built point cloud
   on a 0.5 m grid. The as-built surface has a 0.15 m mound and a 0.30 m pit, plus
   a small ripple.
2. Compares the points with the design mesh using `tpt-c-scan`. It reports the
   share within a 20 mm tolerance, the largest deviation, and a signed heat-map.
3. Builds a 1 m DEM of the as-built cloud with `tpt-c-pointcloud`, then computes
   cut and fill against the design grade with `tpt-c-earthwork`, plus a
   station-by-station mass haul and the haul cost.

Run it with:

```sh
cargo run -p scan-cut-fill
```

The point cloud and DEM never leave memory, and the example writes nothing to disk.
