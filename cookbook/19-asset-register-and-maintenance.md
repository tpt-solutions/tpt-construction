# 19. Asset register and maintenance

> **Crates used:** `tpt-c-assets`, `tpt-c-maintenance`, `tpt-c-ids`

Once a building is handed over, the owner needs a register of what is
installed, when it is covered by warranty, what service it has had, and what
replaced what. `tpt-c-assets` keeps the asset record and its lifecycle.
`tpt-c-maintenance` keeps work orders and the service history for each asset.
This recipe registers a chiller, records a preventive service, and then
replaces the chiller and links the two records.

## Cargo.toml

```toml
[dependencies]
tpt-c-assets = "0.1"
tpt-c-ids = "0.1"
tpt-c-maintenance = "0.1"
```

## Code

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

use tpt_c_assets::{Asset, AssetStatus};
use tpt_c_ids::IdFactory;
use tpt_c_maintenance::{MaintenanceKind, MaintenanceStatus, ServiceEntry, WorkOrder};

fn main() {
    // Register a chiller as installed at handover. Dates are ISO 8601 strings,
    // which sort correctly as text, so warranty checks can compare them directly.
    let old_id = IdFactory::asset();
    let chiller = Asset::new(old_id, "Chiller-1")
        .with_serial("SN-4471")
        .with_install_date("2026-01-15")
        .with_warranty("2028-06-01");

    let today = "2026-12-01";
    println!(
        "{} active={} warranty valid={}",
        chiller.name,
        chiller.is_active(),
        chiller.warranty_expiry.as_deref().is_some_and(|d| d >= today),
    );

    // A preventive work order against the chiller: requested, scheduled, done.
    let mut work = WorkOrder::new(
        "WO-2026-014",
        old_id,
        MaintenanceKind::Preventive,
        "Annual compressor service",
    );
    work.transition(MaintenanceStatus::Scheduled);
    work.transition(MaintenanceStatus::InProgress);
    work.add_entry(
        ServiceEntry::new("2026-11-20", "R. Okafor").with_notes("Oil level topped up, filters changed"),
    );
    work.transition(MaintenanceStatus::Completed);
    println!("{} ({:?}): {:?}", work.id, work.kind, work.status);
    for entry in &work.history {
        println!(
            "  {} by {}: {}",
            entry.date,
            entry.performed_by,
            entry.notes.as_deref().unwrap_or("-"),
        );
    }

    // Replacement: a new unit is installed and the old record is closed out.
    // replace() sets the old asset's status to Replaced and links the new id.
    let new_id = IdFactory::asset();
    let retired = chiller.replace(new_id);
    let replacement = Asset::new(new_id, "Chiller-1B")
        .with_serial("SN-9902")
        .with_install_date("2026-11-28");

    println!(
        "{} status {:?}, replacement linked: {}",
        retired.name,
        retired.status,
        retired.replaced_by.is_some(),
    );
    println!(
        "{} status {:?}, active={}",
        replacement.name,
        replacement.status,
        replacement.is_active(),
    );
    assert_eq!(retired.status, AssetStatus::Replaced);
    assert!(!retired.is_active());
}
```

## Run it

```bash
cargo run
```

Output:

```text
Chiller-1 active=true warranty valid=true
WO-2026-014 (Preventive): Completed
  2026-11-20 by R. Okafor: Oil level topped up, filters changed
Chiller-1 status Replaced, replacement linked: true
Chiller-1B status Active, active=true
```

## How it works

1. `Asset::new` creates an active asset. The `with_*` methods add the serial
   number, install date and warranty expiry. Dates are strings in ISO 8601
   form, so comparing them as text gives the right order.
2. `is_active` is true for `Active` and `Standby`. Other statuses are not in
   service.
3. `WorkOrder::new` starts in `Requested`. `transition` moves the order on,
   and `add_entry` appends a `ServiceEntry` to the history. The history is
   kept in the order it was recorded.
4. `Asset::replace` sets the old asset's status to `Replaced` and stores the
   new asset's id in `replaced_by`. It does not create the new asset, so
   register that separately, as the recipe does.

Caveats:

- `WorkOrder::transition` accepts any status. It does not stop a move from
  `Completed` back to `Requested`, so enforce the workflow in your own code.
- The crate does not parse dates or compute a warranty status. The string
  comparison in the recipe is the whole check.
