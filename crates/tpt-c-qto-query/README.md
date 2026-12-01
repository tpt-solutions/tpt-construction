# tpt-c-qto-query

A small in-house columnar query engine for quantity takeoff. It has typed columns,
`SUM`, `COUNT`, `GROUP BY`, equality filters, and inner hash joins, with lazy
columns that build on first read.

Part of the [tpt-construction](../../README.md) workspace.

## What it does

- `Table` and `Column` (`F64`, `Int`, `Text`), with `add_column` and
  `add_lazy_column`. A lazy column is built once, on first read.
- `sum_f64` (compensated, via `tpt-c-units::KahanSum`), `count`, `where_eq`.
- `group_sum` and `group_sum_traced`. The traced form returns the source ids
  (for example IFC GUIDs) of every row behind each total.
- `hash_join` for inner joins on one integer or text key.
- `project_tables` turns a `tpt_c_model::Project` into `elements`, `quantities`
  (long format) and a pre-flattened `containment` join table.
- `net_wall_area` deducts openings above 1.0 m² from walls. Openings are
  aggregated per host wall before the left join, so a wall is never counted twice.
  It refuses a wall with no material.

## Limits

- Tables are not `Sync`, because lazy columns cache in a `OnceCell`. Use one table
  per thread.
- The engine has no SQL parser, no query planner, and no indexes beyond the hash
  built for each join.
- Materials and openings are not in the neutral model yet. Callers supply the
  openings table until `IfcOpeningElement` and `IfcRelVoidsElement` are modelled.

## Performance

A 100,000-row `GROUP BY` takes about 1.4 ms in release mode. Run the benchmark with:

```sh
cargo test -p tpt-c-qto-query --release -- --ignored --nocapture
```

## Minimum supported Rust version

Stable Rust 1.82+ (workspace MSRV).

## License

Dual-licensed `MIT OR Apache-2.0` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
