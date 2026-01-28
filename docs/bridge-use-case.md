# Cross-Ecosystem Privacy Bridge (One-Page)

## Problem
Solana apps need to gate access based on private facts (for example, "balance >= threshold")
without leaking sensitive inputs or replicating heavy proof verification on-chain.

## Approach
Users run a Cairo program locally, generate an S-two proof, and emit a receipt that includes:
- program + proof hashes
- public inputs (threshold)
- commitment + nullifier derived from private inputs

The receipt is anchored on Solana as a PDA. A verifier service checks the proof off-chain, and
Solana apps consume the receipt to gate access.

## What the demo proves
- The private balance satisfies `balance >= threshold`
- The commitment is included in a Poseidon Merkle root (2-level demo path)
- The nullifier is derived from the same private input and registered on Solana
- The merkle root is registered on Solana to prevent stale proofs

## Trust + privacy boundaries
- Private inputs (`balance`, `salt`, Merkle siblings/path) never touch Solana state
- Solana stores only compact receipt data and can gate access by PDA lookup
- The demo uses a toy hash; production uses Poseidon/Pedersen and a full Merkle path

## Flow
1. Client runs Cairo and generates proof
2. Receipt JSON is generated and verified
3. CLI builds a transaction payload and submits to Solana
4. Solana program stores the receipt PDA
5. Solana app reads the receipt to gate features

## Example use cases
- Private eligibility checks (airdrops, credit, KYC)
- Cross-ecosystem access control without revealing private balances
- Privacy-preserving on-chain receipts for off-chain computation

## Next upgrades
- Replace fixed Merkle path with a full path
- Optional on-chain light verification or proof aggregation
