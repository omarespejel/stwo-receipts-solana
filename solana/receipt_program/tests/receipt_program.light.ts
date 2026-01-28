import * as anchor from "@coral-xyz/anchor";
import BN from "bn.js";
import { assert } from "chai";
import stateless from "@lightprotocol/stateless.js";
import type { Rpc } from "@lightprotocol/stateless.js";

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

const describeLight = process.env.LIGHT_TEST_VALIDATOR ? describe : describe.skip;

describeLight("receipt_program light", () => {
  configureLightV2();

  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);
  const program = anchor.workspace.ReceiptProgram as anchor.Program;
  const coder = new anchor.BorshCoder(program.idl);

  const bytes = (value: number) => Array.from(Buffer.alloc(32, value));
  const toBytes32 = (value: number[]) => {
    if (value.length !== 32) {
      throw new Error("expected 32-byte array");
    }
    return Buffer.from(Uint8Array.from(value));
  };
  const publicInputs = [new BN(1000), new BN(0), new BN(0)];
  const commitment = bytes(7);
  const merkleRoot = bytes(9);
  const executionId = new BN(1);
  const createdAt = new BN(1_700_000_000);

  const registryPda = anchor.web3.PublicKey.findProgramAddressSync(
    [Buffer.from("registry")],
    program.programId
  )[0];

  const deriveNullifierPda = (value: number[]) =>
    anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("nullifier"), toBytes32(value)],
      program.programId
    )[0];

  const ensureRegistry = async (stateRoot: number[]) => {
    try {
      const current = await program.account.stateRootRegistry.fetch(registryPda);
      const currentRoot = Buffer.from(current.stateRoot);
      if (currentRoot.equals(Buffer.from(stateRoot))) {
        return;
      }
      await program.methods
        .setStateRoot(stateRoot)
        .accounts({
          registry: registryPda,
          authority: provider.wallet.publicKey,
        })
        .rpc();
    } catch {
      await program.methods
        .initializeRegistry(stateRoot)
        .accounts({
          registry: registryPda,
          authority: provider.wallet.publicKey,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .rpc();
    }
  };

  const buildInput = (overrides?: {
    proofHash?: number[];
    nullifier?: number[];
  }) => ({
    schemaVersion: 1,
    programHash: Array.from(Buffer.alloc(32, 2)),
    proofHash: overrides?.proofHash ?? Array.from(Buffer.alloc(32, 3)),
    publicInputs,
    commitment,
    nullifier: overrides?.nullifier ?? bytes(8),
    merkleRoot,
    executionId,
    createdAt,
  });

  const buildCompressedAccessTx = async (
    rpc: Rpc,
    receiptPda: anchor.web3.PublicKey
  ) => {
    const stateTreeInfos = await rpc.getStateTreeInfos();
    const stateTreeInfo = selectStateTreeInfo(stateTreeInfos);
    const addressTreeInfo = await rpc.getAddressTreeInfoV2();

    const seed = deriveAddressSeedV2([
      Buffer.from("privacy_access"),
      provider.wallet.publicKey.toBytes(),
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
    const outputStateTreeIndex = remainingAccounts.insertOrGet(
      stateTreeInfo.queue
    );

    const proof = proofRpcResult.compressedProof;

    const tx = await program.methods
      .issueAccessCompressed(proof, packedAddressTreeInfo, outputStateTreeIndex)
      .accounts({
        receipt: receiptPda,
        authority: provider.wallet.publicKey,
      })
      .preInstructions([
        anchor.web3.ComputeBudgetProgram.setComputeUnitLimit({
          units: 1_000_000,
        }),
      ])
      .remainingAccounts(remainingAccounts.toAccountMetas().remainingAccounts)
      .rpc();

    return { tx, compressedAddress };
  };

  it("creates compressed access via Light CPI", async () => {
    const proofHash = anchor.web3.Keypair.generate().publicKey.toBuffer();
    const nullifier = bytes(12);
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), proofHash],
      program.programId
    );

    const input = buildInput({
      proofHash: Array.from(proofHash),
      nullifier,
    });
    const nullifierPda = deriveNullifierPda(input.nullifier);
    await ensureRegistry(input.merkleRoot);

    await program.methods
      .storeReceipt(input)
      .accounts({
        receipt: receiptPda,
        registry: registryPda,
        nullifier: nullifierPda,
        authority: provider.wallet.publicKey,
        systemProgram: anchor.web3.SystemProgram.programId,
      })
      .rpc();

    const rpc = createRpc(
      process.env.LIGHT_RPC ?? "http://127.0.0.1:8899",
      process.env.LIGHT_PHOTON ?? "http://127.0.0.1:8784",
      process.env.LIGHT_PROVER ?? "http://127.0.0.1:3001",
      { commitment: "confirmed" }
    );

    const { tx, compressedAddress } = await buildCompressedAccessTx(
      rpc,
      receiptPda
    );

    const slot = await rpc.getSlot();
    await rpc.confirmTransactionIndexed(slot);

    const compressedAccount = await rpc.getCompressedAccount(
      bn(compressedAddress.toBytes())
    );
    if (!compressedAccount) {
      throw new Error("compressed account missing");
    }

    const decoded = coder.types.decode(
      "CompressedPrivacyAccess",
      compressedAccount.data.data
    );

    assert.equal(
      decoded.authority.toBase58(),
      provider.wallet.publicKey.toBase58()
    );
    assert.equal(decoded.receipt.toBase58(), receiptPda.toBase58());
    assert.deepEqual(decoded.commitment, commitment);
    assert.deepEqual(decoded.nullifier, nullifier);
    assert.deepEqual(decoded.merkleRoot, merkleRoot);
    assert.equal(decoded.threshold.toNumber(), publicInputs[0].toNumber());

    assert.ok(tx, "transaction signature missing");
  });
});
