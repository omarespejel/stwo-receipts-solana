#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
EXEC_DIR="${ROOT_DIR}/target/execute/receipt_prover"
export RUSTUP_TOOLCHAIN=stable
export RUSTUP_NO_UPDATE_CHECK=1
export RUSTUP_SKIP_SELF_UPDATE=1

if [[ -d "${EXEC_DIR}" ]]; then
  rm -rf "${EXEC_DIR}"
fi

cd "${ROOT_DIR}"
scarb build
scarb execute --arguments "1500,42,1000,1234,5678,0,1"
scarb prove --execution-id 1
scarb verify --execution-id 1
cargo run -p receipt-cli -- generate --execution-id 1 --balance 1500 --salt 42 --threshold 1000
cargo run -p receipt-cli -- verify --execution-id 1
