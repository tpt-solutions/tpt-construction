# tpt-c-qto-rules-nz

Versioned quantity takeoff rules for New Zealand projects. Each rule reads a
neutral `tpt_c_model::Project` (and, for earthworks, two elevation grids) and returns
lines that carry the source identifiers of the elements behind them.

Part of the [tpt-construction](../../README.md) workspace.

## Rules (set version 0.1.0)

| Id | Quantity | Unit |
|---|---|---|
| `EW-01` | Earthworks cut (`earthworks`) | m³ |
| `EW-02` | Earthworks fill (`earthworks`) | m³ |
| `CO-03` | Cast-in-situ concrete by grade (`concrete_by_grade`) | m³ |
| `CO-04` | Precast concrete by grade (`concrete_by_grade`) | m³ |
| `FW-05` | Soffit formwork by element type (`soffit_formwork`) | m² |
| `FW-06` | Side formwork by element type, for a set number of faces (`side_formwork`) | m² |
| `FI-07` | Floor finishes by storey (`floor_finishes`) | m² |
| `FI-08` | Wall finishes by storey, both faces (`wall_finishes`) | m² |
| `WV-09` | Net wall volume, openings deducted (`net_walls`) | m³ |
| `CV-10` | Net concrete volume, openings deducted (`net_walls`) | m³ |

`run_all` runs the whole set.

## Standard reference: not yet confirmed

Every line carries a `standard` note saying the reference is not yet confirmed. The
NZS 4102 edition named in the project plan has not been confirmed, so no rule cites
it. These rules are takeoff conventions, not statements of code compliance. Confirm
the standard and edition before any rule is used for a compliance claim.

## Design choices to confirm

- Cast-in-situ against precast is decided by the element category starting with
  `Precast`.
- Soffit formwork is `NetArea` of `Slab` elements. Side formwork is `NetSideArea`
  of concrete `Wall` and `Column` elements.
- Wall finishes count two faces. The side formwork face count is a parameter.
- Openings come in as an explicit list (`Opening { host, area }`), because the
  neutral model does not yet carry openings. Only openings above 1.0 m² are deducted.

## Example

```rust
use tpt_c_qto_rules_nz::{run_all, Opening};

let lines = run_all(&project, (&surface, &design), &openings, 2.0)?;
```

## Minimum supported Rust version

Stable Rust 1.82+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
