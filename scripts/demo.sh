#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export RUSTUP_TOOLCHAIN=stable
export RUSTUP_NO_UPDATE_CHECK=1
export RUSTUP_SKIP_SELF_UPDATE=1

echo "==> Proof + receipt roundtrip"
cd "${ROOT_DIR}"
./scripts/roundtrip.sh

echo "==> Ensure authority keypair"
AUTH_KEYPAIR="${ROOT_DIR}/solana/receipt_program/authority.json"
if [ ! -f "${AUTH_KEYPAIR}" ]; then
  solana-keygen new --no-bip39-passphrase -o "${AUTH_KEYPAIR}" >/dev/null
fi
AUTH_PUBKEY=$(solana-keygen pubkey "${AUTH_KEYPAIR}")

echo "==> Generate tx payload"
cargo run -p receipt-cli -- payload --execution-id 1 --authority "${AUTH_PUBKEY}"

echo "==> Start verifier service"
cargo run -p receipt-service >/tmp/receipt-service.log 2>&1 &
SERVICE_PID=$!
trap 'kill ${SERVICE_PID} >/dev/null 2>&1 || true' EXIT
sleep 2
curl -s http://127.0.0.1:8080/health >/tmp/receipt-health.json

echo "==> Anchor tests (localnet)"
cd "${ROOT_DIR}/solana/receipt_program"
RUSTUP_TOOLCHAIN=stable \
  cargo run -p receipt-cli -- sync-anchor-artifacts --workspace-dir solana/receipt_program --program-name receipt_program
COPYFILE_DISABLE=1 COPY_EXTENDED_ATTRIBUTES_DISABLE=1 \
  anchor test --run tests/receipt_program.ts

echo "==> Generate demo report"
cd "${ROOT_DIR}"
python3 scripts/generate_demo_report.py \
  --receipt target/execute/receipt_prover/execution1/receipt.json \
  --payload target/execute/receipt_prover/execution1/tx_payload.json \
  --health /tmp/receipt-health.json \
  --out-md demo/report.md \
  --out-json demo/report.json

kill ${SERVICE_PID} >/dev/null 2>&1 || true
trap - EXIT

echo "Demo report written to demo/report.md"
