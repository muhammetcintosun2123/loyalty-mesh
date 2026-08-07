#!/usr/bin/env bash
# One-command judge demo for LoyaltyMesh.
#   1. Pure economic-logic tests (swap math, tiers, borsh) — host.
#   2. END-TO-END test in the real Solana runtime (BanksClient): registers two
#      merchants, issues points, runs a cross-merchant swap, and asserts the
#      resulting balances + tier. This runs the actual SBF program, so a PASS is
#      real proof the on-chain logic works.
#   3. Build the deployable program (.so).
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.local/share/solana/install/active_release/bin:$PATH"

echo "== 1. pure core tests (swap math, tiers, borsh) =="
cargo test --lib --quiet

echo
echo "== 2. end-to-end in the Solana runtime (init 2 merchants -> issue -> cross-merchant swap) =="
cargo test --test integration -- --nocapture 2>/dev/null | grep -E "test .*full_flow|test result" || \
  cargo test --test integration

echo
echo "== 3. build deployable program =="
cargo build-sbf >/dev/null 2>&1
ls -la target/deploy/loyalty_mesh.so | awk '{print "   built:", $NF, "("$5" bytes)"}'

echo
echo "LoyaltyMesh: cross-merchant loyalty swap, proven end-to-end. Deploy: solana program deploy target/deploy/loyalty_mesh.so"
