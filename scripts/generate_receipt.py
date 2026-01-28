#!/usr/bin/env python3
import argparse
import datetime as dt
import hashlib
import json
from pathlib import Path
from typing import Optional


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
        raise ValueError("felt value exceeds 32 bytes")
    return f"0x{raw.zfill(64)}"


def read_execution_output(exec_dir: Path) -> Optional[tuple[str, str, str]]:
    public_input_path = exec_dir / "air_public_input.json"
    if not public_input_path.exists():
        return None

    data = json.loads(public_input_path.read_text())
    segments = data.get("memory_segments", {})
    output_segment = segments.get("output", {})
    begin_addr = output_segment.get("begin_addr")
    stop_ptr = output_segment.get("stop_ptr")
    if begin_addr is None or stop_ptr is None:
        return None

    memory_entries = data.get("public_memory", [])
    memory_map = {}
    for entry in memory_entries:
        address = entry.get("address")
        value = entry.get("value")
        if address is None or value is None:
            continue
        memory_map[int(address)] = normalize_felt(value)

    if stop_ptr - begin_addr < 3:
        return None

    if (
        begin_addr not in memory_map
        or (begin_addr + 1) not in memory_map
        or (begin_addr + 2) not in memory_map
    ):
        return None

    return (
        memory_map[begin_addr],
        memory_map[begin_addr + 1],
        memory_map[begin_addr + 2],
    )


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate a proof receipt JSON.")
    parser.add_argument("--execution-id", type=int, default=1)
    parser.add_argument("--balance", type=int, default=1500)
    parser.add_argument("--salt", type=int, default=42)
    parser.add_argument("--threshold", type=int, default=1000)
    parser.add_argument("--out", type=str, default="")
    parser.add_argument("--created-at", type=int, default=0)
    args = parser.parse_args()

    root = Path(__file__).resolve().parents[1]
    exec_dir = root / "target" / "execute" / "receipt_prover" / f"execution{args.execution_id}"
    proof_path = exec_dir / "proof" / "proof.json"
    program_path = root / "target" / "dev" / "receipt_prover.executable.json"

    if not proof_path.exists():
        raise FileNotFoundError(f"Missing proof at {proof_path}")
    if not program_path.exists():
        raise FileNotFoundError(f"Missing executable at {program_path}")

    proof_hash = sha256_file(proof_path)
    program_hash = sha256_file(program_path)
    outputs = read_execution_output(exec_dir)
    if outputs is None:
        raise ValueError("Missing execution output in air_public_input.json")
    commitment, nullifier, merkle_root = outputs

    created_at = args.created_at
    if not created_at:
        created_at = int(dt.datetime.now(dt.timezone.utc).timestamp())

    receipt = {
        "schema_version": 1,
        "program_hash": program_hash,
        "proof_hash": proof_hash,
        "public_inputs": [args.threshold, 0, 0],
        "commitment": commitment,
        "nullifier": nullifier,
        "merkle_root": merkle_root,
        "execution_id": args.execution_id,
        "created_at": created_at,
    }

    output_path = Path(args.out) if args.out else exec_dir / "receipt.json"
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(json.dumps(receipt, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
