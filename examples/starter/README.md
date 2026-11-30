# starter

A minimal, runnable project that runs the whole tpt-construction flow:
**model → takeoff → estimate → xlsx**. It is meant to be copied, renamed and
adapted, not run as a demo of one crate. The single-purpose examples in
`examples/` show each crate in isolation.

Part of the [tpt-construction](../../README.md) workspace.

## Run it

```bash
cargo run -p starter                          # built-in demo model -> starter-estimate.xlsx
cargo run -p starter -- model.ifc             # import an IFC file instead
cargo run -p starter -- model.ifc out.xlsx    # choose the output path
```

## What to replace when you adopt it

| In `src/main.rs`   | Replace with                                                   |
|--------------------|----------------------------------------------------------------|
| `demo_project()`   | your model source (database, authoring-tool export, API)       |
| `demo_rates()`     | `tpt_c_csv::read_cost_database(file)` on your cost database    |
| `DEFAULT_OUTPUT`   | your report location                                           |
| `import_ifc()`     | keep it if IFC input matters; otherwise delete it              |

## Crates used

- `tpt-c-model`, `tpt-c-ids`, `tpt-c-core`: the neutral model and identifiers.
- `tpt-c-classification`: MasterFormat codes that link elements to rates.
- `tpt-c-cost`, `tpt-c-estimating`: rates, the estimate builder (which runs the
  takeoff) and totals.
- `tpt-c-xlsx`: workbook export. `tpt-c-ifc`: optional IFC import.
- `tpt-c-units`: unit-aware quantities for the demo model.
