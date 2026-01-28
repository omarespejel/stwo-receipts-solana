#!/usr/bin/env python3
import argparse
import hashlib
import json
from pathlib import Path


def sha256_file(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(8192), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def normalize_felt(value: str) -> str:
    raw = value[2:] if value.startswith("0x") else value
    if len(raw) % 2 == 1:
        raw = f"0{raw}"
    if len(raw) > 64:
        raise ValueError("felt exceeds 32 bytes")
    return f"0x{raw.zfill(64)}"




def main() -> int:
    parser = argparse.ArgumentParser(description="Verify a proof receipt JSON.")
    parser.add_argument("--receipt", type=str, default="")
    parser.add_argument("--execution-id", type=int, default=1)
    args = parser.parse_args()

    root = Path(__file__).resolve().parents[1]
    exec_dir = root / "target" / "execute" / "receipt_prover" / f"execution{args.execution_id}"
    receipt_path = Path(args.receipt) if args.receipt else exec_dir / "receipt.json"
    proof_path = exec_dir / "proof" / "proof.json"
    program_path = root / "target" / "dev" / "receipt_prover.executable.json"

    if not receipt_path.exists():
        raise FileNotFoundError(f"Missing receipt at {receipt_path}")
    if not proof_path.exists():
        raise FileNotFoundError(f"Missing proof at {proof_path}")
    if not program_path.exists():
        raise FileNotFoundError(f"Missing executable at {program_path}")

    receipt = json.loads(receipt_path.read_text())

    expected_program_hash = sha256_file(program_path)
    expected_proof_hash = sha256_file(proof_path)
    inputs = receipt.get("public_inputs", [])
    if len(inputs) != 3:
        raise ValueError("Receipt must include exactly 3 public inputs.")
    if receipt.get("program_hash") != expected_program_hash:
        raise ValueError("program_hash mismatch.")
    if receipt.get("proof_hash") != expected_proof_hash:
        raise ValueError("proof_hash mismatch.")
    commitment = normalize_felt(receipt.get("commitment", "0x0"))
    nullifier = normalize_felt(receipt.get("nullifier", "0x0"))
    merkle_root = normalize_felt(receipt.get("merkle_root", "0x0"))
    if commitment == "0x" + "00" * 32:
        raise ValueError("commitment invalid.")
    if nullifier == "0x" + "00" * 32:
        raise ValueError("nullifier invalid.")
    if merkle_root == "0x" + "00" * 32:
        raise ValueError("merkle_root invalid.")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
