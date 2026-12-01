# Changelog

All notable changes to this example are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- `tpt mcp`: a stdio Model Context Protocol server with `takeoff`, `verify` and `estimate` tools. Newline-delimited JSON-RPC 2.0, protocol 2024-11-05. `estimate` returns totals and line items as text (each line with its cost code, quantity in SI units, rate and extension) and writes no file, so the server is read-only.
- `tpt schema model|pack|rules`: prints the JSON Schema for the model, takeoff pack and verify rule-set formats, generated from the parser types. Unknown keys are rejected by the schema as they are by the parser.
- `tpt doctor`: checks the tpt version, `curl` (needed for pack downloads), `core.autocrlf` inside a git repository, and the wasm32 target. Prints a fix for each warning. Exits 1 only when a check fails.
- `tpt rules install|list|remove|pin|unpin`: an installed store for verify rule sets (`~/.tpt/rules`, `TPT_RULES_DIR`, `--rules-dir`). Installs are self-tested and refused on failure.
- `tpt verify <MODEL.json> <RULES.json|ID[@VERSION]>`: accepts an installed id as well as a file.
- `tpt verify <MODEL.json> <RULES.json>`: check a model against a declarative rule set and print the report; exits 1 when a check fails.
- `tpt qto --surface <FILE> --design <FILE>`: elevation grids (JSON) for the earthworks rules EW-01 and EW-02.
- `tpt pack` (install, update, list, pin, unpin, remove, check) for takeoff packs.
- `tpt qto --pack <ID|FILE>` runs an installed pack; the default is the bundled generic pack. JSON output records the pack id, version and hash.

- `tpt qto <MODEL.json> [--openings FILE] [--format json|csv|po-csv|html] [--output FILE]`
  runs the model-level NZ takeoff rules and writes the lines.

### Changed

- `tpt --help`, `tpt help <command>` and `tpt <command> --help` document every command,
  its input formats, flags and endpoints. `--help` output goes to stdout and exits 0.
- `tpt serve` without the `serve` feature reports how to enable it.

## [0.1.0] - 2026-09-17

### Added

- `estimate` subcommand: neutral model JSON + CSV cost database to priced
  `.xlsx` estimate via the takeoff and estimating engines.
- `serve` subcommand (behind the `serve` feature): exposes takeoff, estimate,
  and CPM scheduling over a dependency-free HTTP interface with optional
  bearer-token auth.
