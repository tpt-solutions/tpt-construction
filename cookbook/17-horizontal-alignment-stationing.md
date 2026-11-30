# 17. Horizontal alignment and stationing

> **Crates used:** `tpt-c-alignment`, `tpt-c-units`

Road and rail designs are described as a chain of plan-view elements: tangents
(straights), circular curves and spirals. Every point along the centreline has
a station, the distance from the datum written as `km+metres`. This recipe
builds a short centreline, walks it to find the station at each element
boundary, and reads the superelevation (cross-slope) ramp on the curve.

## Cargo.toml

```toml
[dependencies]
tpt-c-alignment = "0.1"
```

The crate uses `tpt-c-units` internally for lengths; you do not need to add
it yourself unless you want to name the `Length` type.

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_alignment::{HorizontalElement, Point2D, Station, Superelevation};

fn main() {
    // A road centreline in plan view: a tangent, a 100 m radius left-hand
    // curve turning through 90 degrees, then a second tangent.
    let alignment = vec![
        HorizontalElement::Tangent {
            start: Point2D::new(0.0, 0.0),
            end: Point2D::new(300.0, 0.0),
        },
        HorizontalElement::Circular {
            start: Point2D::new(300.0, 0.0),
            center: Point2D::new(300.0, 100.0),
            radius: 100.0,
            sweep: std::f64::consts::FRAC_PI_2,
        },
        HorizontalElement::Tangent {
            start: Point2D::new(400.0, 100.0),
            end: Point2D::new(400.0, 300.0),
        },
    ];

    // The alignment starts at station 10+000. Station keeps whole metres, so
    // each chainage is rounded when it is turned into a station.
    let datum: f64 = 10_000.0;
    let mut chainage = datum;
    println!("station   element");
    for (i, element) in alignment.iter().enumerate() {
        let start = Station::from_metres(chainage.round() as i64);
        chainage += element.length().meters();
        let kind = match element {
            HorizontalElement::Tangent { .. } => "tangent",
            HorizontalElement::Circular { .. } => "curve",
            HorizontalElement::Spiral { .. } => "spiral",
        };
        println!(
            "{:<9} {} starts, length {:.2} m",
            start.format(),
            kind,
            element.length().meters()
        );
        if i + 1 == alignment.len() {
            let end = Station::from_metres(chainage.round() as i64);
            println!("{:<9} alignment ends", end.format());
        }
    }
    println!("total length {:.2} m", chainage - datum);

    // Superelevation on the curve: the cross-slope ramps from a -2% crown to a
    // 6% bank over a 50 m runoff at the start of the curve.
    let runoff = Superelevation::new(0.06, 50.0, -0.02);
    for d in [0.0, 25.0, 50.0] {
        println!(
            "{} m into runoff: cross-slope {:+.1}%",
            d,
            runoff.rate_at(d) * 100.0
        );
    }

    // Stations order naturally, so a lookup is a comparison.
    let curve_start = Station::from_metres(10_300);
    let station = Station::from_metres(10_500);
    println!(
        "{} is {} the curve start at {}",
        station.format(),
        if station > curve_start { "after" } else { "before" },
        curve_start.format()
    );
}
```

## Run it

```bash
cargo run
```

Output:

```text
station   element
10+0.0    tangent starts, length 300.00 m
10+300.0  curve starts, length 157.08 m
10+457.0  tangent starts, length 200.00 m
10+657.0  alignment ends
total length 657.08 m
0 m into runoff: cross-slope -2.0%
25 m into runoff: cross-slope +2.0%
50 m into runoff: cross-slope +6.0%
10+500.0 is after the curve start at 10+300.0
```

## How it works

1. `HorizontalElement::length` gives each element's length. A tangent is the
   distance between its endpoints, a circular curve is `radius × |sweep|`, and
   a spiral is its stored length.
2. `Station::from_metres` takes a whole number of metres. Chainages in the
   recipe are `f64` while they accumulate, and they are rounded only when they
   become stations. Because of that rounding, sub-metre detail is lost in the
   station.
3. `Station::format` writes `km+metres`, for example `10+457.0`. The metres
   part is not zero-padded, so 10 000 m prints as `10+0.0`.
4. `Superelevation::rate_at` ramps linearly from the crown slope to the
   maximum rate over the runoff length. The cross-slope is negative on the
   crown and positive once banked to the curve.

Caveats:

- `VerticalElement::elevation_at` for `VerticalCurve` uses
  `(grade_out - grade_in) / length` where the parabola needs
  `(grade_out - grade_in) / (2 × length)`. The result is wrong by the factor
  of two on the curve term. For the case grade in 3%, grade out -2%, length
  100 m, the crate returns 98.000 at the end of the curve where the textbook
  parabola gives 100.500 (`crates/tpt-c-alignment/src/lib.rs:137-138`, with
  the crate's own test at line 246 asserting the same wrong formula). Do not
  rely on this for design levels until it is fixed.
- `Station::format` gives the wrong text for negative stations (for example
  `0+-50.0`), so keep chainages positive.
