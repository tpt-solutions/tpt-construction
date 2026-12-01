#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Run every quality gate from AGENTS.md in the documented order, with the same
# flags CI uses. Stops at the first failing gate.
#
#   bash scripts/check.sh            # all gates (needs the wasm32 target, see below)
#   bash scripts/check.sh --quick    # fmt, clippy and tests only
#
# Order: membership -> fmt -> clippy -> test -> doc -> deny -> wasm -> golden.

set -euo pipefail
cd "$(dirname "$0")/.."

export RUSTFLAGS="-D warnings"
export RUSTDOCFLAGS="-D warnings"

quick=0
case "${1:-}" in
  --quick) quick=1 ;;
  "") ;;
  *) echo "usage: bash scripts/check.sh [--quick]" >&2; exit 2 ;;
esac

step() {
  echo
  echo "==> $*"
  "$@"
}

step bash scripts/check-workspace-members.sh
step cargo fmt --all --check
step cargo clippy --all-targets --all-features -- -D warnings
step cargo test --workspace --all-features

if [ "$quick" -eq 1 ]; then
  echo
  echo "Quick gates passed (doc, deny, wasm and golden skipped)."
  exit 0
fi

step cargo doc --workspace --no-deps

if ! command -v cargo-deny >/dev/null 2>&1; then
  step cargo install cargo-deny --locked
fi
step cargo deny check

if rustup target list --installed 2>/dev/null | grep -qx "wasm32-unknown-unknown"; then
  step cargo build -p tpt-c-wasm --target wasm32-unknown-unknown
  step cargo build -p tpt-c-wasm --target wasm32-unknown-unknown --no-default-features
else
  echo
  echo "Skipping wasm builds: run 'rustup target add wasm32-unknown-unknown' to enable them."
fi

golden_out="${TMPDIR:-/tmp}/tpt-golden-estimate.xlsx"
step cargo run -q -p tpt -- estimate test-data/golden/sample-model.json \
  --cost-db test-data/golden/rates.csv --output "$golden_out"

echo
echo "All gates passed."
