import fs from "fs";
import path from "path";
import { Keypair, PublicKey } from "@solana/web3.js";
import stateless from "@lightprotocol/stateless.js";
import { createMint, mintTo } from "@lightprotocol/compressed-token";

type PayloadJson = {
  authority?: string;
  program_id?: string;
  receipt_pda?: string;
};

const { confirmTx, createRpc } = stateless as any;

const readJson = (filePath: string) =>
  JSON.parse(fs.readFileSync(filePath, "utf8"));

const loadKeypair = (filePath: string) => {
  const data = JSON.parse(fs.readFileSync(filePath, "utf8"));
  return Keypair.fromSecretKey(Uint8Array.from(data));
};

const argValue = (flag: string, fallback?: string) => {
  const idx = process.argv.indexOf(flag);
  if (idx === -1) return fallback;
  return process.argv[idx + 1] ?? fallback;
};

const argNumber = (flag: string, fallback: number) => {
  const raw = argValue(flag);
  if (!raw) return fallback;
  const parsed = Number(raw);
  return Number.isNaN(parsed) ? fallback : parsed;
};

const resolveDefaultPayload = () =>
  path.resolve(
    process.cwd(),
    "..",
    "..",
    "target",
    "execute",
    "receipt_prover",
    "execution1",
    "tx_payload.json"
  );

const main = async () => {
  const payloadPath = path.resolve(
    argValue("--payload", resolveDefaultPayload())
  );
  const outPath = path.resolve(
    argValue(
      "--out",
      path.join(path.dirname(payloadPath), "compressed_access.json")
    )
  );
  const keypairPath = path.resolve(
    argValue("--keypair", "authority.json")
  );

  const payload = readJson(payloadPath) as PayloadJson;
  const programId = new PublicKey(
    argValue("--program-id", payload.program_id)
  );
  const receiptPda = new PublicKey(
    argValue("--receipt-pda", payload.receipt_pda)
  );
  const authority = new PublicKey(
    argValue("--authority", payload.authority)
  );

  const rpcEndpoint =
    argValue("--rpc") ?? process.env.LIGHT_RPC ?? "http://127.0.0.1:8899";
  const photonEndpoint =
    argValue("--photon") ??
    process.env.LIGHT_PHOTON ??
    "http://127.0.0.1:8784";
  const proverEndpoint =
    argValue("--prover") ??
    process.env.LIGHT_PROVER ??
    "http://127.0.0.1:3001";

  const payer = loadKeypair(keypairPath);
  const connection = createRpc(rpcEndpoint, photonEndpoint, proverEndpoint);

  const accessPda =
    argValue("--access-pda") ??
    PublicKey.findProgramAddressSync(
      [
        Buffer.from("privacy_access"),
        authority.toBuffer(),
        receiptPda.toBuffer(),
      ],
      programId
    )[0].toBase58();

  const accessAccount = await connection.getAccountInfo(
    new PublicKey(accessPda)
  );
  if (!accessAccount) {
    throw new Error(`privacy_access PDA missing: ${accessPda}`);
  }

  const decimals = argNumber("--decimals", 0);
  const amount = argNumber("--amount", 1);

  let mint = argValue("--mint");
  let mintTx = "";
  if (!mint) {
    const mintResult = await createMint(
      connection,
      payer,
      payer.publicKey,
      decimals
    );
    mint = mintResult.mint.toBase58();
    mintTx = mintResult.transactionSignature ?? "";
    if (mintTx) {
      await confirmTx(connection, mintTx);
    }
  }

  const mintToTx = await mintTo(
    connection,
    payer,
    new PublicKey(mint),
    payer.publicKey,
    payer,
    amount
  );
  await confirmTx(connection, mintToTx);

  const output = {
    rpc: rpcEndpoint,
    photon: photonEndpoint,
    prover: proverEndpoint,
    program_id: programId.toBase58(),
    authority: authority.toBase58(),
    receipt_pda: receiptPda.toBase58(),
    access_pda: accessPda,
    mint,
    mint_tx: mintTx || null,
    mint_to_tx: mintToTx,
    amount,
    decimals,
  };

  fs.writeFileSync(outPath, JSON.stringify(output, null, 2));
  console.log(`Compressed access minted to ${payer.publicKey.toBase58()}`);
  console.log(`Output written to ${outPath}`);
};

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
