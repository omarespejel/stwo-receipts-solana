import * as anchor from "@coral-xyz/anchor";
import BN from "bn.js";
import { assert } from "chai";

type ReceiptInput = {
  schemaVersion: number;
  programHash: number[];
  proofHash: number[];
  publicInputs: BN[];
  commitment: number[];
  nullifier: number[];
  merkleRoot: number[];
  executionId: BN;
  createdAt: BN;
};

describe("receipt_program", () => {
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);
  const program = anchor.workspace.ReceiptProgram as any;

  const programHash = Buffer.alloc(32, 2);
  const proofHash = Buffer.alloc(32, 3);
  const bytes = (value: number) => Array.from(Buffer.alloc(32, value));
  const toBytes32 = (value: number[]) => {
    if (value.length !== 32) {
      throw new Error("expected 32-byte array");
    }
    return Buffer.from(Uint8Array.from(value));
  };
  const publicInputs = [new BN(1000), new BN(0), new BN(0)];
  const commitment = bytes(7);
  const nullifier = bytes(8);
  const merkleRoot = bytes(9);
  const executionId = new BN(1);
  const createdAt = new BN(1_700_000_000);
  const dummyProof = {
    a: Array.from(Buffer.alloc(32, 0)),
    b: Array.from(Buffer.alloc(64, 0)),
    c: Array.from(Buffer.alloc(32, 0)),
  };
  const dummyAddressTreeInfo = {
    rootIndex: 0,
    addressMerkleTreePubkeyIndex: 0,
    addressQueuePubkeyIndex: 0,
  };
  const dummyOutputStateTreeIndex = 0;

  const buildInput = (overrides?: Partial<ReceiptInput>): ReceiptInput => ({
    schemaVersion: 1,
    programHash: Array.from(programHash),
    proofHash: Array.from(proofHash),
    publicInputs,
    commitment,
    nullifier,
    merkleRoot,
    executionId,
    createdAt,
    ...overrides,
  });

  const registryPda = anchor.web3.PublicKey.findProgramAddressSync(
    [Buffer.from("registry")],
    program.programId
  )[0];

  const deriveNullifierPda = (value: number[]) =>
    anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("nullifier"), toBytes32(value)],
      program.programId
    )[0];
  const deriveAccessPda = (receipt: anchor.web3.PublicKey) =>
    anchor.web3.PublicKey.findProgramAddressSync(
      [
        Buffer.from("privacy_access"),
        provider.wallet.publicKey.toBuffer(),
        receipt.toBuffer(),
      ],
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

  it("stores a receipt and emits account data", async () => {
    const [receiptPda, bump] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), proofHash],
      program.programId
    );
    const input = buildInput();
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

    const account = await program.account.receiptAccount.fetch(receiptPda);
    assert.equal(account.schemaVersion, 1);
    assert.deepEqual(account.programHash, Array.from(programHash));
    assert.deepEqual(account.proofHash, Array.from(proofHash));
    assert.deepEqual(account.commitment, commitment);
    assert.deepEqual(account.nullifier, nullifier);
    assert.deepEqual(account.merkleRoot, merkleRoot);
    assert.equal(account.executionId.toNumber(), executionId.toNumber());
    assert.equal(account.createdAt.toNumber(), createdAt.toNumber());
    assert.equal(account.authority.toBase58(), provider.wallet.publicKey.toBase58());
    assert.equal(account.bump, bump);

    const accessPda = deriveAccessPda(receiptPda);
    await program.methods
      .issueAccess()
      .accounts({
        access: accessPda,
        receipt: receiptPda,
        authority: provider.wallet.publicKey,
        systemProgram: anchor.web3.SystemProgram.programId,
      })
      .rpc();

    const access = await program.account.privacyAccessAccount.fetch(accessPda);
    assert.equal(access.authority.toBase58(), provider.wallet.publicKey.toBase58());
    assert.equal(access.receipt.toBase58(), receiptPda.toBase58());
    assert.deepEqual(access.commitment, commitment);
    assert.deepEqual(access.nullifier, nullifier);
    assert.deepEqual(access.merkleRoot, merkleRoot);
    assert.equal(access.threshold.toNumber(), publicInputs[0].toNumber());
  });

  it("rejects duplicate receipts", async () => {
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), proofHash],
      program.programId
    );
    const input = buildInput();
    const nullifierPda = deriveNullifierPda(input.nullifier);
    await ensureRegistry(input.merkleRoot);

    try {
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
      assert.fail("expected duplicate receipt to fail");
    } catch (err) {
      const message = String(err);
      assert.include(message, "already in use");
    }
  });

  it("rejects reused nullifier", async () => {
    const proof = Buffer.alloc(32, 7);
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), proof],
      program.programId
    );
    const input = buildInput({
      proofHash: Array.from(proof),
    });
    const nullifierPda = deriveNullifierPda(input.nullifier);
    await ensureRegistry(input.merkleRoot);

    try {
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
      assert.fail("expected reused nullifier to fail");
    } catch (err) {
      const message = String(err);
      assert.include(message, "already in use");
    }
  });

  it("rejects invalid schema version", async () => {
    const invalidProofHash = Buffer.alloc(32, 9);
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), invalidProofHash],
      program.programId
    );
    const input = buildInput({
      schemaVersion: 2,
      proofHash: Array.from(invalidProofHash),
      nullifier: bytes(10),
    });
    const nullifierPda = deriveNullifierPda(input.nullifier);
    await ensureRegistry(input.merkleRoot);

    try {
      await program.methods
        .storeReceipt(
          input
        )
        .accounts({
          receipt: receiptPda,
          registry: registryPda,
          nullifier: nullifierPda,
          authority: provider.wallet.publicKey,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .rpc();
      assert.fail("expected invalid schema version to fail");
    } catch (err) {
      const message = String(err);
      assert.include(message, "InvalidSchemaVersion");
    }
  });

  it("rejects invalid state root", async () => {
    const invalidRoot = bytes(1);
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), proofHash],
      program.programId
    );
    const input = buildInput({
      merkleRoot: invalidRoot,
      nullifier: bytes(11),
    });
    const nullifierPda = deriveNullifierPda(input.nullifier);
    await ensureRegistry(merkleRoot);

    try {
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
      assert.fail("expected invalid state root to fail");
    } catch (err) {
      const message = String(err);
      assert.include(message, "Simulation failed");
    }
  });

  it("rejects zero proof hash", async () => {
    const zeroProof = Buffer.alloc(32, 0);
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), zeroProof],
      program.programId
    );
    const input = buildInput({
      proofHash: Array.from(zeroProof),
      nullifier: bytes(12),
    });
    const nullifierPda = deriveNullifierPda(input.nullifier);
    await ensureRegistry(input.merkleRoot);

    try {
      await program.methods
        .storeReceipt(
          input
        )
        .accounts({
          receipt: receiptPda,
          registry: registryPda,
          nullifier: nullifierPda,
          authority: provider.wallet.publicKey,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .rpc();
      assert.fail("expected zero proof hash to fail");
    } catch (err) {
      const message = String(err);
      assert.include(message, "InvalidProofHash");
    }
  });

  it("rejects zero commitment", async () => {
    const proof = Buffer.alloc(32, 4);
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), proof],
      program.programId
    );
    const input = buildInput({
      proofHash: Array.from(proof),
      commitment: bytes(0),
      nullifier: bytes(13),
    });
    const nullifierPda = deriveNullifierPda(input.nullifier);
    await ensureRegistry(input.merkleRoot);

    try {
      await program.methods
        .storeReceipt(
          input
        )
        .accounts({
          receipt: receiptPda,
          registry: registryPda,
          nullifier: nullifierPda,
          authority: provider.wallet.publicKey,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .rpc();
      assert.fail("expected zero commitment to fail");
    } catch (err) {
      const message = String(err);
      assert.include(message, "InvalidCommitment");
    }
  });

  it("rejects zero nullifier", async () => {
    const proof = Buffer.alloc(32, 5);
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), proof],
      program.programId
    );
    const input = buildInput({
      proofHash: Array.from(proof),
      nullifier: bytes(0),
    });
    const nullifierPda = deriveNullifierPda(input.nullifier);
    await ensureRegistry(input.merkleRoot);

    try {
      await program.methods
        .storeReceipt(
          input
        )
        .accounts({
          receipt: receiptPda,
          registry: registryPda,
          nullifier: nullifierPda,
          authority: provider.wallet.publicKey,
          systemProgram: anchor.web3.SystemProgram.programId,
        })
        .rpc();
      assert.fail("expected zero nullifier to fail");
    } catch (err) {
      const message = String(err);
      assert.include(message, "InvalidNullifier");
    }
  });

  it("rejects compressed access with wrong authority", async () => {
    const proof = Buffer.alloc(32, 6);
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), proof],
      program.programId
    );
    const input = buildInput({
      proofHash: Array.from(proof),
      nullifier: bytes(14),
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

    const intruder = anchor.web3.Keypair.generate();
    const sig = await provider.connection.requestAirdrop(
      intruder.publicKey,
      anchor.web3.LAMPORTS_PER_SOL / 100
    );
    await provider.connection.confirmTransaction(sig);

    try {
      await program.methods
        .issueAccessCompressed(
          dummyProof,
          dummyAddressTreeInfo,
          dummyOutputStateTreeIndex
        )
        .accounts({
          receipt: receiptPda,
          authority: intruder.publicKey,
        })
        .signers([intruder])
        .rpc();
      assert.fail("expected invalid authority to fail");
    } catch (err) {
      const message = String(err);
      assert.include(message, "InvalidReceiptAuthority");
    }
  });

  it("rejects compressed access without Light accounts", async () => {
    const proof = Buffer.alloc(32, 8);
    const [receiptPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("receipt"), provider.wallet.publicKey.toBuffer(), proof],
      program.programId
    );
    const input = buildInput({
      proofHash: Array.from(proof),
      nullifier: bytes(15),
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

    try {
      await program.methods
        .issueAccessCompressed(
          dummyProof,
          dummyAddressTreeInfo,
          dummyOutputStateTreeIndex
        )
        .accounts({
          receipt: receiptPda,
          authority: provider.wallet.publicKey,
        })
        .rpc();
      assert.fail("expected missing Light accounts to fail");
    } catch (err) {
      const message = String(err);
      assert.include(message, "LightAccountNotEnoughKeys");
    }
  });
});
