import * as anchor from "@coral-xyz/anchor";
import { BN } from "bn.js";
import fs from "fs";
import path from "path";

type ReceiptJson = {
  schema_version: number;
  program_hash: string;
  proof_hash: string;
  public_inputs: number[];
  commitment: string;
  nullifier: string;
  merkle_root: string;
  execution_id: number;
  created_at: number;
};

type PayloadJson = {
  program_id: string;
  authority: string;
  receipt_pda: string;
  nullifier_pda?: string;
  registry_pda?: string;
  input: {
    schema_version: number;
    program_hash: string;
    proof_hash: string;
    public_inputs: number[];
    commitment: string;
    nullifier: string;
    merkle_root: string;
    execution_id: number;
    created_at: number;
  };
};

const toBytes = (hex: string): Buffer => Buffer.from(hex, "hex");
const toBytes32 = (hex: string): Buffer => {
  const raw = hex.startsWith("0x") ? hex.slice(2) : hex;
  const padded = raw.length % 2 === 1 ? `0${raw}` : raw;
  const buf = Buffer.from(padded, "hex");
  if (buf.length > 32) {
    throw new Error("expected <= 32 bytes");
  }
  if (buf.length === 32) {
    return buf;
  }
  const out = Buffer.alloc(32);
  buf.copy(out, 32 - buf.length);
  return out;
};

const main = async () => {
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);
  const program = anchor.workspace.ReceiptProgram as anchor.Program;

  const payloadPath =
    process.env.TX_PAYLOAD_PATH ??
    process.env.RECEIPT_PATH ??
    path.resolve(
      __dirname,
      "../../../target/execute/receipt_prover/execution1/receipt.json"
    );

  const raw = fs.readFileSync(payloadPath, "utf-8");
  const payload = JSON.parse(raw) as PayloadJson | ReceiptJson;

  const receipt =
    "input" in payload ? payload.input : (payload as ReceiptJson);

  const programHashBytes = toBytes(receipt.program_hash);
  const proofHashBytes = toBytes(receipt.proof_hash);

  if (programHashBytes.length !== 32 || proofHashBytes.length !== 32) {
    throw new Error("program_hash/proof_hash must be 32 bytes.");
  }

  const receiptPda =
    "receipt_pda" in payload
      ? new anchor.web3.PublicKey(payload.receipt_pda)
      : anchor.web3.PublicKey.findProgramAddressSync(
          [
            Buffer.from("receipt"),
            provider.wallet.publicKey.toBuffer(),
            proofHashBytes,
          ],
          program.programId
        )[0];

  const nullifierPda =
    "nullifier_pda" in payload && payload.nullifier_pda
      ? new anchor.web3.PublicKey(payload.nullifier_pda)
      : anchor.web3.PublicKey.findProgramAddressSync(
          [Buffer.from("nullifier"), toBytes32(receipt.nullifier)],
          program.programId
        )[0];

  const registryPda =
    "registry_pda" in payload && payload.registry_pda
      ? new anchor.web3.PublicKey(payload.registry_pda)
      : anchor.web3.PublicKey.findProgramAddressSync(
          [Buffer.from("registry")],
          program.programId
        )[0];

  const input = {
    schemaVersion: receipt.schema_version,
    programHash: Array.from(programHashBytes),
    proofHash: Array.from(proofHashBytes),
    publicInputs: receipt.public_inputs.map((value) => new BN(value)),
    commitment: Array.from(toBytes32(receipt.commitment)),
    nullifier: Array.from(toBytes32(receipt.nullifier)),
    merkleRoot: Array.from(toBytes32(receipt.merkle_root)),
    executionId: new BN(receipt.execution_id),
    createdAt: new BN(receipt.created_at),
  };

  const tx = await program.methods
    .storeReceipt(input)
    .accounts({
      receipt: receiptPda,
      registry: registryPda,
      nullifier: nullifierPda,
      authority: provider.wallet.publicKey,
      systemProgram: anchor.web3.SystemProgram.programId,
    })
    .rpc();

  console.log(`Submitted receipt: ${receiptPda.toBase58()}`);
  console.log(`Signature: ${tx}`);
};

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
