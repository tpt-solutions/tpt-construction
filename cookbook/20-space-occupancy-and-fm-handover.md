# 20. Space occupancy and FM handover

> **Crates used:** `tpt-c-space`, `tpt-c-fm`, `tpt-c-ids`

At handover the owner needs three things that agree with each other: the
room schedule (spaces, areas and occupancy), the lease records for any
space let to a tenant, and the facility asset register that says what
equipment sits in which room. `tpt-c-space` holds the first two and
`tpt-c-fm` holds the asset register and COBie-style component rows. This
recipe builds a small inventory, checks each asset's room against it, and
produces the COBie rows.

## Cargo.toml

```toml
[dependencies]
tpt-c-fm = "0.1"
tpt-c-ids = "0.1"
tpt-c-space = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_fm::{CobieComponent, FacilityAsset};
use tpt_c_ids::IdFactory;
use tpt_c_space::{Lease, Space, SpaceInventory};

fn main() {
    // Step 1: the space inventory, taken from the architect's room schedule.
    let mut inventory = SpaceInventory::default();
    inventory.add_space(
        Space::new("S-101", "Open plan office", "office", 120.0)
            .with_gross_area(140.0)
            .with_floor("Level 1")
            .with_occupancy(48),
    );
    inventory.add_space(
        Space::new("S-102", "Plant room", "mechanical", 18.5)
            .with_floor("Level 1"),
    );
    inventory.add_space(
        Space::new("S-201", "Meeting room", "office", 24.0)
            .with_floor("Level 2")
            .with_occupancy(10),
    );
    inventory.add_lease(Lease::new(
        "L-01",
        "Acme Architecture",
        "2026-01-01",
        "2031-12-31",
        120.0,
    ));

    println!(
        "{} spaces, net area {:.1} m2, leased {:.1} m2",
        inventory.spaces.len(),
        inventory.total_net_area(),
        inventory.total_leased_area(),
    );

    // Step 2: the FM asset register at handover. Each asset names the room it
    // sits in, which must match a space name in the inventory above.
    let assets = vec![
        FacilityAsset::new(IdFactory::asset(), "AHU-1", "HVAC", "Open plan office")
            .with_manufacturer("Carrier", "30RB")
            .with_serial("SN-0001"),
        FacilityAsset::new(IdFactory::asset(), "Chiller-1", "HVAC", "Plant room")
            .with_manufacturer("Carrier", "30RB"),
        FacilityAsset::new(IdFactory::asset(), "Ceiling sensor", "Controls", "Meeting Room"),
    ];

    // Step 3: check each asset's space against the inventory. Names are free
    // text, so a case or spelling difference shows up here, not later.
    let mut unmatched = 0;
    for asset in &assets {
        let matched = inventory.spaces.iter().any(|s| s.name == asset.space);
        if !matched {
            unmatched += 1;
            println!("NEEDS FIX: {} is in unknown space {:?}", asset.name, asset.space);
        }
    }

    // Step 4: the COBie component rows for the handover spreadsheet.
    let components: Vec<CobieComponent> = assets
        .iter()
        .map(|a| {
            let mut row = CobieComponent::new(&a.name, format!("{} equipment", a.system), &a.space, &a.system);
            row.manufacturer = a.manufacturer.clone();
            row.model_number = a.model.clone();
            row
        })
        .collect();

    println!("{} asset(s), {} COBie component row(s), {} unmatched space(s)", assets.len(), components.len(), unmatched);
    for c in &components {
        println!(
            "  {} | {} | {} | {}",
            c.name,
            c.system,
            c.space,
            c.manufacturer.as_deref().unwrap_or("-"),
        );
    }
}
```

## Run it

```bash
cargo run
```

Output:

```text
3 spaces, net area 162.5 m2, leased 120.0 m2
NEEDS FIX: Ceiling sensor is in unknown space "Meeting Room"
3 asset(s), 3 COBie component row(s), 1 unmatched space(s)
  AHU-1 | HVAC | Open plan office | Carrier
  Chiller-1 | HVAC | Plant room | Carrier
  Ceiling sensor | Controls | Meeting Room | -
```

## How it works

1. `SpaceInventory` holds the spaces and leases for one project. The totals
   add up every space's `net_area` and every lease's `area`. The lease total
   does not check dates, so filter the leases for the reporting date yourself
   if you need the leased area at a given moment.
2. `FacilityAsset` records an asset's system, space, manufacturer, model and
   serial number. Its `space` is a `String`, not a link to a `Space`, so the
   names have to match exactly. Step 3 of the recipe is a check for that.
3. `CobieComponent` is the row shape for a COBie-style handover sheet. The
   crate does not write a spreadsheet, so write the rows to a file in your
   own code. [Recipe 04](04-export-estimate-xlsx.md) shows the Excel route for
   estimates, which is a different data shape.
4. Use the space name, not the id, as the join key until the asset model
   carries a space id. That keeps the check above simple.
