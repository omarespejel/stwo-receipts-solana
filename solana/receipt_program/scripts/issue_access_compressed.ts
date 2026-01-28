import * as anchor from "@coral-xyz/anchor";
import fs from "fs";
import path from "path";
import stateless from "@lightprotocol/stateless.js";
import type { Rpc } from "@lightprotocol/stateless.js";

type PayloadJson = {
  program_id?: string;
  authority?: string;
  receipt_pda?: string;
  input?: {
    proof_hash?: string;
  };
};

const toBytes = (hex: string): Buffer =>
  Buffer.from(hex.startsWith("0x") ? hex.slice(2) : hex, "hex");

const argValue = (flag: string, fallback?: string) => {
  const idx = process.argv.indexOf(flag);
  if (idx === -1) return fallback;
  return process.argv[idx + 1] ?? fallback;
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

const {
  bn,
  createRpc,
  deriveAddressSeedV2,
  deriveAddressV2,
  PackedAccounts,
  selectStateTreeInfo,
  SystemAccountMetaConfig,
} = stateless as any;

const configureLightV2 = () => {
  const lightAny = stateless as any;
  if (lightAny?.featureFlags && lightAny?.VERSION?.V2) {
    lightAny.featureFlags.version = lightAny.VERSION.V2;
  }
};

const loadPayload = (filePath: string): PayloadJson =>
  JSON.parse(fs.readFileSync(filePath, "utf-8"));

const getReceiptPda = (
  programId: anchor.web3.PublicKey,
  authority: anchor.web3.PublicKey,
  payload: PayloadJson
) => {
  if (payload.receipt_pda) {
    return new anchor.web3.PublicKey(payload.receipt_pda);
  }
  const proofHash = payload.input?.proof_hash;
  if (!proofHash) {
    throw new Error("Missing proof_hash in payload; cannot derive receipt PDA.");
  }
  return anchor.web3.PublicKey.findProgramAddressSync(
    [Buffer.from("receipt"), authority.toBuffer(), toBytes(proofHash)],
    programId
  )[0];
};

const buildCompressedAccessTx = async (
  rpc: Rpc,
  program: anchor.Program,
  receiptPda: anchor.web3.PublicKey,
  authority: anchor.web3.PublicKey
) => {
  const stateTreeInfos = await rpc.getStateTreeInfos();
  const stateTreeInfo = selectStateTreeInfo(stateTreeInfos);
  const addressTreeInfo = await rpc.getAddressTreeInfoV2();

  const seed = deriveAddressSeedV2([
    Buffer.from("privacy_access"),
    authority.toBytes(),
    receiptPda.toBytes(),
  ]);
  const compressedAddress = deriveAddressV2(
    seed,
    addressTreeInfo.tree,
    program.programId
  );

  const proofRpcResult = await rpc.getValidityProofV0(
    [],
    [
      {
        tree: addressTreeInfo.tree,
        queue: addressTreeInfo.queue,
        address: bn(compressedAddress.toBytes()),
      },
    ]
  );
  if (!proofRpcResult.compressedProof) {
    throw new Error("Missing validity proof from Light RPC.");
  }

  const systemAccountConfig = new SystemAccountMetaConfig(program.programId);
  const remainingAccounts = new PackedAccounts();
  remainingAccounts.addSystemAccountsV2(systemAccountConfig);

  const addressMerkleTreePubkeyIndex = remainingAccounts.insertOrGet(
    addressTreeInfo.tree
  );
  const addressQueuePubkeyIndex = remainingAccounts.insertOrGet(
    addressTreeInfo.queue
  );
  const packedAddressTreeInfo = {
    rootIndex: proofRpcResult.rootIndices[0],
    addressMerkleTreePubkeyIndex,
    addressQueuePubkeyIndex,
  };
  const outputStateTreeIndex = remainingAccounts.insertOrGet(stateTreeInfo.queue);

  const proof = proofRpcResult.compressedProof;

  const computeBudgetIx = anchor.web3.ComputeBudgetProgram.setComputeUnitLimit({
    units: 1_000_000,
  });

  const tx = await program.methods
    .issueAccessCompressed(proof, packedAddressTreeInfo, outputStateTreeIndex)
    .accounts({
      receipt: receiptPda,
      authority,
    })
    .preInstructions([computeBudgetIx])
    .remainingAccounts(remainingAccounts.toAccountMetas().remainingAccounts)
    .transaction();

  return { tx, compressedAddress };
};

const main = async () => {
  configureLightV2();

  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);
  const program = anchor.workspace.ReceiptProgram as anchor.Program;

  const payloadPath = path.resolve(
    argValue("--payload", resolveDefaultPayload())
  );
  const outPath = path.resolve(
    argValue(
      "--out",
      path.join(path.dirname(payloadPath), "compressed_access_cpi.json")
    )
  );

  const payload = loadPayload(payloadPath);
  const programId = new anchor.web3.PublicKey(
    argValue("--program-id", payload.program_id ?? program.programId.toBase58())
  );
  if (!program.programId.equals(programId)) {
    throw new Error(
      `Program ID mismatch. Anchor workspace=${program.programId.toBase58()} payload=${programId.toBase58()}`
    );
  }

  const authority = new anchor.web3.PublicKey(
    argValue("--authority", payload.authority ?? provider.wallet.publicKey.toBase58())
  );
  if (!authority.equals(provider.wallet.publicKey)) {
    throw new Error(
      `Authority must match wallet. authority=${authority.toBase58()} wallet=${provider.wallet.publicKey.toBase58()}`
    );
  }
  const receiptPda = getReceiptPda(programId, authority, payload);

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

  const rpc = createRpc(rpcEndpoint, photonEndpoint, proverEndpoint, {
    commitment: "confirmed",
  });

  const { tx, compressedAddress } = await buildCompressedAccessTx(
    rpc,
    program,
    receiptPda,
    authority
  );

  tx.recentBlockhash = (await rpc.getRecentBlockhash()).blockhash;
  tx.feePayer = provider.wallet.publicKey;

  const signature = await provider.sendAndConfirm(tx, []);
  const slot = await rpc.getSlot();
  await rpc.confirmTransactionIndexed(slot);

  const output = {
    rpc: rpcEndpoint,
    photon: photonEndpoint,
    prover: proverEndpoint,
    program_id: programId.toBase58(),
    authority: authority.toBase58(),
    receipt_pda: receiptPda.toBase58(),
    compressed_address: compressedAddress.toBase58(),
    signature,
  };

  fs.writeFileSync(outPath, JSON.stringify(output, null, 2));
  console.log(`Compressed access created: ${compressedAddress.toBase58()}`);
  console.log(`Signature: ${signature}`);
  console.log(`Output written to ${outPath}`);
};

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
