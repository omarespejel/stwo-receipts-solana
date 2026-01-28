# Receipt Prover (Cross-Ecosystem Privacy Bridge)

Cross-ecosystem privacy bridge: generate Cairo/S-two proofs locally and anchor
receipts on Solana to gate access without exposing private inputs.

## Narrative (Option 3)
We bridge Starknet-grade proofs into Solana by anchoring compact receipts. The
receipt proves a private statement (e.g. balance ≥ threshold) and lets Solana
apps consume the proof result without seeing the private balance or salt.

One-page use-case: `docs/bridge-use-case.md`

## Quick start

```
./scripts/roundtrip.sh
```

## Codespaces setup

For GitHub Codespaces, run the automated setup script once:

```
./scripts/setup_codespaces.sh
```

This installs Rust, Node, Solana CLI (2.3.11), Anchor, Light CLI, and Scarb, then
installs JS deps for the Anchor program. Follow the next steps printed at the end
of the script to build and run Light CPI tests.

Outputs:
- Proof: `target/execute/receipt_prover/execution1/proof/proof.json`
- Receipt: `target/execute/receipt_prover/execution1/receipt.json`
  - `created_at` is a Unix timestamp (UTC).

## Receipt verification

```
./scripts/roundtrip.sh
```

Or invoke the CLI directly:

```
cargo run -p receipt-cli -- generate --execution-id 1 \
  --balance 1500 --salt 42 --threshold 1000
cargo run -p receipt-cli -- verify --execution-id 1
cargo run -p receipt-cli -- payload --execution-id 1 --authority <PUBKEY>
cargo run -p receipt-cli -- set-state-root --state-root <MERKLE_ROOT_HEX> --authority <PUBKEY>
cargo run -p receipt-cli -- submit --execution-id 1 --authority <PUBKEY>
```

Receipt fields are interpreted as:
- `public_inputs[0]` = threshold
- `public_inputs[1]` = 0
- `public_inputs[2]` = 0
- `commitment` = Poseidon(balance, salt)
- `nullifier` = Poseidon(balance, salt + 1)
- `merkle_root` = Poseidon-based Merkle root for `commitment`

Merkle demo note:
The Cairo circuit enforces that `commitment` is included under a 2-level
Poseidon Merkle path. The siblings + path bits are private inputs in the demo
(`scripts/roundtrip.sh`). Replace the fixed path with a full Merkle path to
make this production-grade.

Privacy note:
The on-chain receipt stores `threshold`, a Poseidon commitment, and a Merkle
root. The private inputs (`balance`, `salt`, path) never appear on-chain. S-two
proofs are not zero-knowledge yet, but this still removes private data from
Solana state.

Submit using a payload:

```
cargo run -p receipt-cli -- submit --payload target/execute/receipt_prover/execution1/tx_payload.json --keypair solana/receipt_program/authority.json
```

Payloads now include `nullifier_pda` to prevent replay.
Merkle roots must be registered before submitting receipts.
Use `jq -r .merkle_root target/execute/receipt_prover/execution1/receipt.json`
as the `--state-root` value.

## Solana integration

The Anchor program scaffold lives in `solana/receipt_program`. It stores a
receipt on-chain and can mint a `privacy_access` PDA to gate downstream access.

```
cd solana/receipt_program
anchor build
COPYFILE_DISABLE=1 COPY_EXTENDED_ATTRIBUTES_DISABLE=1 anchor test
```

If `anchor test` reports a missing `.so`, sync artifacts:

```
cargo run -p receipt-cli -- sync-anchor-artifacts --workspace-dir solana/receipt_program --program-name receipt_program
```

### Light Protocol compression

Two sponsor-aligned paths are available:

1) **On-chain CPI compression** (compressed access account stored via Light)

```
npm install -g @lightprotocol/zk-compression-cli@beta
light test-validator
cd solana/receipt_program
npm run issue:access:compressed
```

2) **Client-side compression** (mint a compressed token after issuing a PDA)

```
npm install -g @lightprotocol/zk-compression-cli@beta
light test-validator
cd solana/receipt_program
npm run issue:access
npm run compress:access
```

## Verifier service

```
cargo run -p receipt-service
curl -X POST http://127.0.0.1:8080/verify \
  -H "content-type: application/json" \
  -d '{"execution_id":1,"verify_proof":false}'
```

Override workspace root:

```
RECEIPT_ROOT=/path/to/repo cargo run -p receipt-service
```

Health check:

```
curl http://127.0.0.1:8080/health
```

## Full test run

```
./scripts/full_test.sh
```

## Hackathon demo run

```
./scripts/demo.sh
```

The report is written to `demo/report.md` and `demo/report.json`.

Demo checklist:
- Run `./scripts/demo.sh` and confirm `demo/report.json` exists
- Start the UI: `./scripts/serve_demo.sh` then open `http://127.0.0.1:8000/ui/index.html`
- Verify receipt fields (threshold, merkle_root, commitment, nullifier)
- Confirm Solana payload has a PDA and authority set
- (Optional) Run Light CPI compression and confirm `compressed_access_cpi.json`
- (Optional) Run Light compression and confirm `compressed_access.json`
- Run Anchor tests if localnet is available

Launch the UI:

```
./scripts/serve_demo.sh
open http://127.0.0.1:8000/ui/index.html
```
```
