# Contributing to tpt-construction

Thanks for helping build the construction layer of the TPT ecosystem. This
document covers the commands, conventions, and checks that keep the
workspace green.

## How to contribute

Contributions are accepted as **issues only**. Please report bugs, request
features, and raise questions by opening an issue. Pull requests are not
accepted, so please don't send code changes or patches; describe the change
you'd like in the issue instead.

The commands and conventions below describe how the workspace is built and
checked. They are useful for understanding the project and for reproducing
issues you report.

## Development commands

Stable Rust, edition 2021, MSRV **1.86** (see `clippy.toml`). CI sets
`RUSTFLAGS="-D warnings"`; do the same locally:

```bash
cargo fmt --all --check
RUSTFLAGS="-D warnings" cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo deny check            # licenses, bans, sources
cargo doc --workspace --no-deps   # CI fails on rustdoc warnings
bash scripts/check-workspace-members.sh   # every crates/* dir must be a member
```

Order when fixing CI: **fmt → clippy → test → deny**.

### Windows / newline gotcha

There is no `.gitattributes`, and `rustfmt.toml` sets
`newline_style = "Unix"`. If your checkout was created with
`core.autocrlf=true`, `cargo fmt --all --check` fails on every file. Fix with
`git config core.autocrlf input` and re-checkout, or run `cargo fmt --all`
once to normalize the tree.

## Workspace layout

- `crates/` — `tpt-c-*` libraries (package names kebab-case, import names
  snake_case: `tpt-c-cost` → `tpt_c_cost`).
- `examples/` — runnable end-to-end programs and the `tpt` CLI; every
  example is a workspace member with its own README.
- `cookbook/` — minimal, heavily-commented copy-paste recipes (docs, not
  workspace members).
- `test-data/` — fixtures: `ifc/`, `bcf/`, and `golden/` (model JSON, CSV
  rates, XLSX output).

## Architecture conventions

1. **Neutral model first.** File formats parse into `tpt-c-model`; domain
   engines consume `tpt-c-model` and never depend on file-format crates.
2. **Pure core crates.** Crates are deterministic, serializable, and
   platform-independent. IO stays at the edges (CLI, examples). Everything
   must compile for `wasm32-unknown-unknown`.
3. **Event-first auditability.** Important state changes should be
   representable as domain events (`tpt-c-events`).
4. **License hygiene.** Prefer `MIT OR Apache-2.0` dependencies. Apache-only
   dependencies require review and, when unavoidable, isolation behind an
   optional feature. Copyleft is banned outright (`deny.toml` enforces
   this).
5. **No unwrap/panic in library code.** Errors use `thiserror`; fallible
   operations return `Result`. `.unwrap()` and `.expect()` are acceptable only
   inside `#[cfg(test)]` modules. This is enforced mechanically:
   `workspace.lints.clippy` sets `unwrap_used` and `expect_used` to `warn`, and
   CI runs clippy with `-D warnings`. `clippy.toml` allows both in tests.
   Operator-trait impls (`Add`/`Sub`) cannot return `Result`; they carry a
   local `#[allow(clippy::expect_used)]` and a `# Panics` section, and the
   checked method is documented as the alternative. Example binaries and
   integration-test files opt out with a crate-level `allow`, since they are
   demo or test code rather than library code.
6. **Money is not `f64`.** `tpt-c-cost::Money` stores exact integer micro-units.
   Clippy cannot ban the `f64` primitive, so this rule is enforced in review,
   not by a lint. `tpt-c-earned-value::Amount` still uses `f64` and is a known
   exception to migrate.

## Source file headers

Every `.rs` file under `crates/` and `examples/` starts with (see
[docs/source-file-header.txt](docs/source-file-header.txt)):

```rust
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0
```

The SPDX check is **not** part of `ci.yml`. It runs in the separate
`.github/workflows/license.yml` workflow, which fails if the header is missing
from line 1–2 of any `.rs` file under `crates/` or `examples/`.

## Adding a crate

1. `cargo new crates/tpt-c-<name> --lib` and wire
   `version.workspace = true`, `edition.workspace = true`,
   `license.workspace = true`, `repository.workspace = true`,
   `authors.workspace = true`, plus `[lints] workspace = true`.
2. Add the crate to the root `Cargo.toml` `[workspace] members` list **and**
   to `[workspace.dependencies]` — the membership check script and CI fail
   otherwise.
3. Add the SPDX header, rustdoc crate docs (`//!`), and unit tests in
   `#[cfg(test)]` modules; integration tests go in `tests/*.rs`.
4. Every crate carries a `README.md`, `CHANGELOG.md` (Keep a Changelog
   format), and `readme`/`categories`/`keywords` manifest fields — copy the
   shape from an existing crate.

## Testing patterns

- Unit tests live inside `src/*.rs` under `#[cfg(test)] mod tests`.
- Integration tests live in `<crate>/tests/*.rs` (see
  `crates/tpt-c-estimating/tests/e2e.rs`).
- Golden fixtures live in `test-data/golden/`.
- Single crate: `cargo test -p tpt-c-estimating`; single test:
  `cargo test -p tpt-c-estimating <filter>`.

## Documentation expectations

- Public items need rustdoc comments; CI denies rustdoc warnings.
- User-facing behavior changes update the affected crate's `CHANGELOG.md`
  under `[Unreleased]`, and the root `CHANGELOG.md` for workspace-level
  changes.
- New user-facing workflows deserve a cookbook recipe or example.

## License

The project is dual-licensed **MIT OR Apache-2.0**. Because contributions are
accepted as issues only, no code is contributed by submitting a patch; any
ideas or text you post in an issue are not licensed under those terms unless
stated otherwise (see the contribution license text in `spec.txt` §27).
