#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export RUSTUP_TOOLCHAIN=stable
export RUSTUP_NO_UPDATE_CHECK=1
export RUSTUP_SKIP_SELF_UPDATE=1

echo "==> Cairo proof roundtrip"
cd "${ROOT_DIR}"
./scripts/roundtrip.sh

echo "==> Receipt CLI tests"
cargo test -p receipt-cli

echo "==> Receipt service tests"
cargo test -p receipt-service

echo "==> Solana program tests"
cd "${ROOT_DIR}/solana/receipt_program"
npm install
echo "==> Sync Anchor artifacts"
cd "${ROOT_DIR}"
cargo run -p receipt-cli -- sync-anchor-artifacts --workspace-dir solana/receipt_program --program-name receipt_program
cd "${ROOT_DIR}/solana/receipt_program"
COPYFILE_DISABLE=1 COPY_EXTENDED_ATTRIBUTES_DISABLE=1 \
  anchor test --run tests/receipt_program.ts
