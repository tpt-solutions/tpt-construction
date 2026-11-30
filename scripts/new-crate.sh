#!/usr/bin/env bash
# Scaffold a new tpt-c-* library crate that follows the workspace conventions:
#
#   - SPDX header on line 1-2 of src/lib.rs (enforced by license.yml)
#   - Cargo.toml inheriting workspace metadata and lints
#   - README.md and CHANGELOG.md in the shape used by the other crates
#   - a #[cfg(test)] module for unit tests
#   - wiring in the root Cargo.toml: `members` and `workspace.dependencies`
#
# Usage:
#   scripts/new-crate.sh <name> "<one-line description>"
#
#   <name> is short kebab-case (e.g. procurement); the package is tpt-c-<name>.
#
# After running, `bash scripts/check-workspace-members.sh` should pass, and
# `cargo test -p tpt-c-<name>` should run the placeholder test.
set -euo pipefail
cd "$(dirname "$0")/.."

usage() {
    echo 'usage: scripts/new-crate.sh <name> "<one-line description>"' >&2
    exit 2
}

[[ $# -eq 2 ]] || usage
name=$1
desc=$2

if [[ ! "$name" =~ ^[a-z][a-z0-9]*(-[a-z0-9]+)*$ ]]; then
    echo "error: <name> must be kebab-case, e.g. 'procurement'" >&2
    exit 2
fi
if [[ "$desc" == *'"'* || -z "$desc" ]]; then
    echo "error: description must be non-empty and must not contain double quotes" >&2
    exit 2
fi

pkg="tpt-c-$name"
module="tpt_c_${name//-/_}"
dir="crates/$pkg"

if [[ -e "$dir" ]]; then
    echo "error: $dir already exists" >&2
    exit 1
fi
if grep -q "^$pkg = " Cargo.toml; then
    echo "error: $pkg is already in workspace.dependencies" >&2
    exit 1
fi

mkdir -p "$dir/src"

cat > "$dir/Cargo.toml" <<EOF
[package]
name = "$pkg"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true
authors.workspace = true
description = "$desc"
readme = "README.md"
categories = []
keywords = ["construction"]

[dependencies]
thiserror.workspace = true

[lints]
workspace = true
EOF

cat > "$dir/src/lib.rs" <<EOF
// Copyright (c) TPT Solutions
// SPDX-License-Identifier: MIT OR Apache-2.0

//! $desc
//!
//! Core crates are deterministic, serializable and platform-independent. Keep
//! file IO at the edges, and depend on \`tpt-c-model\` rather than on any file
//! format crate.

#[cfg(test)]
mod tests {
    #[test]
    fn scaffold_builds() {
        // Replace with real tests for the crate's behaviour.
    }
}
EOF

cat > "$dir/README.md" <<EOF
# $pkg

$desc

Part of the [tpt-construction](../../README.md) workspace.

## Features

- _To be written._

## Minimum supported Rust version

Stable Rust 1.82+ (workspace MSRV).

## License

Dual-licensed \`MIT OR Apache-2.0\` (see [LICENSE-MIT](../../LICENSE-MIT) / [LICENSE-APACHE](../../LICENSE-APACHE)).
EOF

cat > "$dir/CHANGELOG.md" <<EOF
# Changelog

All notable changes to this crate are documented here. Format based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning follows
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Crate scaffold.
EOF

# Wire into the root manifest. Insert after the last existing crates/ member,
# and after the last path-based workspace dependency.
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT

last_member=$(awk '/^members = \[/{m=1} m && /"crates\//{l=NR} m && /^[[:space:]]*\]/{m=0} END{print l}' Cargo.toml)
printf '    "crates/%s",\n' "$pkg" > "$tmp"
sed -i "${last_member}r $tmp" Cargo.toml

last_dep=$(grep -n '^tpt-c-.* = { path = "crates/' Cargo.toml | tail -1 | cut -d: -f1)
printf '%s = { path = "crates/%s", version = "0.1.0" }\n' "$pkg" "$pkg" > "$tmp"
sed -i "${last_dep}r $tmp" Cargo.toml

echo "created $dir and wired it into Cargo.toml (members + workspace.dependencies)"
echo "module name for code: $module"
echo "next: fill in categories and keywords in $dir/Cargo.toml and the README, then"
echo "      bash scripts/check-workspace-members.sh && cargo test -p $pkg"
