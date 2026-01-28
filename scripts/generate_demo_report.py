#!/usr/bin/env python3
import argparse
import json
from pathlib import Path


def read_json(path: Path) -> dict:
    return json.loads(path.read_text())


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate hackathon demo report.")
    parser.add_argument("--receipt", required=True)
    parser.add_argument("--payload", required=True)
    parser.add_argument("--health", required=True)
    parser.add_argument("--compressed", default="")
    parser.add_argument("--out", default="")
    parser.add_argument("--out-md", default="")
    parser.add_argument("--out-json", default="")
    args = parser.parse_args()

    receipt = read_json(Path(args.receipt))
    payload = read_json(Path(args.payload))
    health = read_json(Path(args.health))
    compressed = None
    compressed_path = Path(args.compressed) if args.compressed else None
    if not compressed_path:
        candidate = Path(args.payload).with_name("compressed_access.json")
        if candidate.exists():
            compressed_path = candidate
    if compressed_path and compressed_path.exists():
        compressed = read_json(compressed_path)

    lines = [
        "# Hackathon Demo Report",
        "",
        "## Narrative",
        "- Cross-ecosystem privacy bridge: Starknet-grade proofs anchored on Solana receipts.",
        "- Private inputs stay off-chain; Solana sees threshold + commitment + merkle root.",
        "",
        "## Receipt Summary",
        f"- execution_id: {receipt.get('execution_id')}",
        f"- program_hash: {receipt.get('program_hash')}",
        f"- proof_hash: {receipt.get('proof_hash')}",
        f"- public_inputs: {receipt.get('public_inputs')}",
        f"- commitment: {receipt.get('commitment')}",
        f"- nullifier: {receipt.get('nullifier')}",
        f"- merkle_root: {receipt.get('merkle_root')}",
        f"- created_at: {receipt.get('created_at')}",
        "",
        "## Solana Payload",
        f"- program_id: {payload.get('program_id')}",
        f"- authority: {payload.get('authority')}",
        f"- receipt_pda: {payload.get('receipt_pda')}",
        f"- nullifier_pda: {payload.get('nullifier_pda')}",
        "",
        "## Light Compression",
        f"- compressed_mint: {(compressed or {}).get('mint')}",
        f"- compressed_access: {(compressed or {}).get('access_pda')}",
        f"- mint_to_tx: {(compressed or {}).get('mint_to_tx')}",
        "",
        "## Verifier Service",
        f"- health: {health}",
        "",
        "## Next Steps",
        "- Submit the payload with `npm run submit:receipt` in `solana/receipt_program`.",
        "- Share this report with your hackathon demo.",
        "",
    ]

    out_md = args.out_md or args.out
    out_json = args.out_json
    if not out_md and not out_json:
        raise SystemExit("Provide --out, --out-md, or --out-json")

    if out_md:
        out_path = Path(out_md)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text("\n".join(lines))

    if out_json:
        out_path = Path(out_json)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_payload = {
            "receipt": receipt,
            "payload": payload,
            "health": health,
            "compressed_access": compressed,
        }
        out_path.write_text(json.dumps(out_payload, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
