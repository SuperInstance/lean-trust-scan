#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== cargo test --release (all tests) =="
cargo test --release --offline

EV="${1:-}"
if [ -z "$EV" ]; then
  EV="../../flash-scratch"
fi

if [ -f "$EV/Challenge.lean" ]; then
  echo "== build release and scan evidence files =="
  cargo build --release --offline >/dev/null
  ./target/release/lean-trust-scan scan "$EV/Challenge.lean" "$EV/Results-Main.lean" "$EV/Results-All.lean" --format json --timing > target/golden-scan.json
  echo "wrote target/golden-scan.json (golden numeric assertions are in tests/golden.rs)"
else
  echo "evidence files not found at $EV; golden test will skip cleanly"
fi
