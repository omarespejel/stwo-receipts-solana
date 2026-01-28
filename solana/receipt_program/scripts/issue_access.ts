import * as anchor from "@coral-xyz/anchor";
import fs from "fs";
import path from "path";

type PayloadJson = {
  program_id: string;
  authority: string;
  receipt_pda: string;
  input: {
    proof_hash: string;
  };
};

const toBytes = (hex: string): Buffer =>
  Buffer.from(hex.startsWith("0x") ? hex.slice(2) : hex, "hex");

const main = async () => {
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);
  const program = anchor.workspace.ReceiptProgram as anchor.Program;

  const payloadPath =
    process.env.TX_PAYLOAD_PATH ??
    process.env.RECEIPT_PATH ??
    path.resolve(
      __dirname,
      "../../../target/execute/receipt_prover/execution1/tx_payload.json"
    );

  const raw = fs.readFileSync(payloadPath, "utf-8");
  const payload = JSON.parse(raw) as PayloadJson;

  const receiptPda = payload.receipt_pda
    ? new anchor.web3.PublicKey(payload.receipt_pda)
    : anchor.web3.PublicKey.findProgramAddressSync(
        [
          Buffer.from("receipt"),
          provider.wallet.publicKey.toBuffer(),
          toBytes(payload.input.proof_hash),
        ],
        program.programId
      )[0];

  const accessPda = anchor.web3.PublicKey.findProgramAddressSync(
    [
      Buffer.from("privacy_access"),
      provider.wallet.publicKey.toBuffer(),
      receiptPda.toBuffer(),
    ],
    program.programId
  )[0];

  const tx = await program.methods
    .issueAccess()
    .accounts({
      access: accessPda,
      receipt: receiptPda,
      authority: provider.wallet.publicKey,
      systemProgram: anchor.web3.SystemProgram.programId,
    })
    .rpc();

  console.log(`Issued access: ${accessPda.toBase58()}`);
  console.log(`Signature: ${tx}`);
};

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
