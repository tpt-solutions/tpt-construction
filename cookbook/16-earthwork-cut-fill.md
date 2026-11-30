# 16. Earthwork cut and fill

> **Crates used:** `tpt-c-earthwork`, `tpt-c-units`

Cut/fill analysis tells you how much material a road or pad corridor digs out
and how much it needs back in. `tpt-c-earthwork` holds the station-by-station
cut and fill, converts bank volumes to loose (truck) and compacted volumes
with swell and shrink factors, and gives the corridor balance. This recipe
runs a short road corridor at 50 m stations.

## Cargo.toml

```toml
[dependencies]
tpt-c-earthwork = "0.1"
tpt-c-units = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_earthwork::{CutFillBalance, MassHaulDiagram, SwellShrink};
use tpt_c_units::Volume;

fn main() {
    // Cut and fill volumes in bank cubic metres for each 50 m station along a
    // road corridor. Cut is material dug out; fill is material placed back.
    let stations = [
        (0.0, 0.0, 420.0),
        (50.0, 0.0, 380.0),
        (100.0, 260.0, 90.0),
        (150.0, 540.0, 0.0),
        (200.0, 610.0, 0.0),
        (250.0, 120.0, 150.0),
        (300.0, 0.0, 310.0),
    ];

    // Clay-like material: 25% swell when excavated, 12% shrink when compacted.
    let mut diagram = MassHaulDiagram::new(SwellShrink {
        swell: 0.25,
        shrink: 0.12,
    });
    for &(station, cut, fill) in &stations {
        diagram.add_station(station, cut, fill);
    }

    // Totals at bank volume, then the cut/fill balance for the whole corridor.
    println!("total cut  {:.0} m3 (bank)", diagram.total_cut());
    println!("total fill {:.0} m3 (bank)", diagram.total_fill());
    println!("net cut    {:.0} m3 (bank)", diagram.net_cut());

    // Running balance along the alignment: a positive value means surplus
    // material is building up and must be hauled forward.
    let mut running = 0.0;
    println!("station   net    running");
    for s in &diagram.stations {
        running += s.net();
        println!("{:>7.0} {:>6.0} {:>9.0}", s.station, s.net(), running);
    }

    // Convert the cut to loose (truck) and compacted (in-place) volumes.
    let cut_bank = Volume::from_cubic_meters(diagram.total_cut());
    println!(
        "cut as loose volume     {:.0} m3",
        diagram.loose_volume(cut_bank).cubic_meters()
    );
    println!(
        "cut as compacted volume {:.0} m3",
        diagram.compacted_volume(cut_bank).cubic_meters()
    );

    // Balance check. haul_factor is stored with the result but not used in the
    // arithmetic, so it is a label for the haul assumption, not a multiplier.
    let balance = CutFillBalance::compute(diagram.total_cut(), diagram.total_fill(), 1.0);
    if balance.has_excess_cut() {
        println!("surplus to haul away: {:.0} m3", balance.excess_cut);
    } else if balance.has_deficit() {
        println!("borrow required: {:.0} m3", -balance.excess_cut);
    } else {
        println!("balanced");
    }
}
```

## Run it

```bash
cargo run
```

Output:

```text
total cut  1530 m3 (bank)
total fill 1350 m3 (bank)
net cut    180 m3 (bank)
station   net    running
      0   -420      -420
     50   -380      -800
    100    170      -630
    150    540       -90
    200    610       520
    250    -30       490
    300   -310       180
cut as loose volume     1912 m3
cut as compacted volume 1346 m3
surplus to haul away: 180 m3
```

## How it works

1. `MassHaulDiagram::new` takes a `SwellShrink`. The default is 25% swell and
   12% shrink, but you should use the factors from the geotechnical report for
   the actual material.
2. `add_station` records the cut and fill at each station. `net()` is cut
   minus fill, so a positive value is surplus.
3. `loose_volume` multiplies a bank volume by `1 + swell` (truck volume).
   `compacted_volume` multiplies by `1 - shrink` (in-place volume after
   compaction).
4. `CutFillBalance::compute` gives the corridor balance. `has_excess_cut` and
   `has_deficit` tell you which way material moves.

The running balance is a simple cumulative sum over `net()`, computed in the
recipe. The crate does not build the mass-haul curve for you.

Caveat: `CutFillBalance::compute` stores `haul_factor` but does not use it in
the balance (`crates/tpt-c-earthwork/src/lib.rs:117-123`). Apply any haul
distance cost yourself.
