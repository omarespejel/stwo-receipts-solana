use anchor_lang::prelude::*;
use light_sdk::{
    account::LightAccount,
    address::v2::derive_address,
    constants::ADDRESS_TREE_V2,
    cpi::{v2::CpiAccounts, CpiSigner, InvokeLightSystemProgram, LightCpiInstruction},
    derive_light_cpi_signer,
    instruction::{CompressedProof, PackedAddressTreeInfo, ValidityProof},
    LightDiscriminator,
};
use light_sdk::PackedAddressTreeInfoExt;

declare_id!("Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkgMQi9Z6xCU");

const RECEIPT_SEED: &[u8] = b"receipt";
const NULLIFIER_SEED: &[u8] = b"nullifier";
const REGISTRY_SEED: &[u8] = b"registry";
const ACCESS_SEED: &[u8] = b"privacy_access";

pub const LIGHT_CPI_SIGNER: CpiSigner =
    derive_light_cpi_signer!("Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkgMQi9Z6xCU");

#[program]
pub mod receipt_program {
    use super::*;

    pub fn initialize_registry(
        ctx: Context<InitializeRegistry>,
        state_root: [u8; 32],
    ) -> Result<()> {
        require!(has_nonzero_byte(&state_root), ReceiptError::InvalidStateRoot);
        let registry = &mut ctx.accounts.registry;
        registry.authority = ctx.accounts.authority.key();
        registry.state_root = state_root;
        registry.updated_at = Clock::get()?.unix_timestamp;
        registry.bump = ctx.bumps.registry;

        emit!(StateRootUpdated {
            authority: registry.authority,
            state_root: registry.state_root,
            updated_at: registry.updated_at,
        });

        Ok(())
    }

    pub fn set_state_root(ctx: Context<UpdateRegistry>, state_root: [u8; 32]) -> Result<()> {
        require!(has_nonzero_byte(&state_root), ReceiptError::InvalidStateRoot);
        let registry = &mut ctx.accounts.registry;
        registry.state_root = state_root;
        registry.updated_at = Clock::get()?.unix_timestamp;

        emit!(StateRootUpdated {
            authority: registry.authority,
            state_root: registry.state_root,
            updated_at: registry.updated_at,
        });

        Ok(())
    }

    pub fn store_receipt(ctx: Context<StoreReceipt>, input: ReceiptInput) -> Result<()> {
        require!(
            input.schema_version == 1,
            ReceiptError::InvalidSchemaVersion
        );
        require!(input.created_at > 0, ReceiptError::InvalidTimestamp);
        require!(
            has_nonzero_byte(&input.program_hash),
            ReceiptError::InvalidProgramHash
        );
        require!(
            has_nonzero_byte(&input.proof_hash),
            ReceiptError::InvalidProofHash
        );
        require!(
            has_nonzero_byte(&input.commitment),
            ReceiptError::InvalidCommitment
        );
        require!(
            has_nonzero_byte(&input.nullifier),
            ReceiptError::InvalidNullifier
        );
        require!(
            has_nonzero_byte(&input.merkle_root),
            ReceiptError::InvalidStateRoot
        );
        require!(
            input.merkle_root == ctx.accounts.registry.state_root,
            ReceiptError::InvalidStateRoot
        );

        let receipt_key = ctx.accounts.receipt.key();
        let receipt = &mut ctx.accounts.receipt;
        receipt.schema_version = input.schema_version;
        receipt.program_hash = input.program_hash;
        receipt.proof_hash = input.proof_hash;
        receipt.public_inputs = input.public_inputs;
        receipt.commitment = input.commitment;
        receipt.nullifier = input.nullifier;
        receipt.merkle_root = input.merkle_root;
        receipt.execution_id = input.execution_id;
        receipt.created_at = input.created_at;
        receipt.authority = ctx.accounts.authority.key();
        receipt.bump = ctx.bumps.receipt;

        let nullifier = &mut ctx.accounts.nullifier;
        nullifier.nullifier = input.nullifier;
        nullifier.authority = receipt.authority;
        nullifier.receipt = receipt_key;
        nullifier.created_at = receipt.created_at;
        nullifier.bump = ctx.bumps.nullifier;

        emit!(ReceiptStored {
            authority: receipt.authority,
            schema_version: receipt.schema_version,
            program_hash: receipt.program_hash,
            proof_hash: receipt.proof_hash,
            public_inputs: receipt.public_inputs,
            commitment: receipt.commitment,
            nullifier: receipt.nullifier,
            merkle_root: receipt.merkle_root,
            execution_id: receipt.execution_id,
            created_at: receipt.created_at,
        });

        emit!(NullifierRegistered {
            authority: receipt.authority,
            nullifier: receipt.nullifier,
            receipt: ctx.accounts.receipt.key(),
        });

        Ok(())
    }

    pub fn issue_access(ctx: Context<IssueAccess>) -> Result<()> {
        let receipt = &ctx.accounts.receipt;
        require!(
            receipt.authority == ctx.accounts.authority.key(),
            ReceiptError::InvalidReceiptAuthority
        );

        let access = &mut ctx.accounts.access;
        access.authority = receipt.authority;
        access.receipt = receipt.key();
        access.commitment = receipt.commitment;
        access.nullifier = receipt.nullifier;
        access.merkle_root = receipt.merkle_root;
        access.threshold = receipt.public_inputs[0];
        access.issued_at = Clock::get()?.unix_timestamp;
        access.bump = ctx.bumps.access;

        emit!(PrivacyAccessIssued {
            authority: access.authority,
            receipt: access.receipt,
            commitment: access.commitment,
            nullifier: access.nullifier,
            merkle_root: access.merkle_root,
            threshold: access.threshold,
            issued_at: access.issued_at,
        });

        Ok(())
    }

    pub fn issue_access_compressed<'info>(
        ctx: Context<'_, '_, '_, 'info, IssueAccessCompressed<'info>>,
        proof: CompressedProofArgs,
        address_tree_info: PackedAddressTreeInfoArgs,
        output_state_tree_index: u8,
    ) -> Result<()> {
        let receipt = &ctx.accounts.receipt;
        require!(
            receipt.authority == ctx.accounts.authority.key(),
            ReceiptError::InvalidReceiptAuthority
        );

        let light_cpi_accounts = CpiAccounts::new(
            ctx.accounts.authority.as_ref(),
            ctx.remaining_accounts,
            crate::LIGHT_CPI_SIGNER,
        );

        let address_tree_info = PackedAddressTreeInfo::from(address_tree_info);
        let address_tree_pubkey = address_tree_info
            .get_tree_pubkey(&light_cpi_accounts)
            .map_err(|_| ReceiptError::LightAccountNotEnoughKeys)?;
        require!(
            address_tree_pubkey.to_bytes() == ADDRESS_TREE_V2,
            ReceiptError::InvalidLightAddressTree
        );

        let (address, address_seed) = derive_address(
            &[
                ACCESS_SEED,
                ctx.accounts.authority.key().as_ref(),
                receipt.key().as_ref(),
            ],
            &address_tree_pubkey,
            &crate::ID,
        );

        let mut compressed_access = LightAccount::<CompressedPrivacyAccess>::new_init(
            &crate::ID,
            Some(address),
            output_state_tree_index,
        );
        compressed_access.authority = receipt.authority;
        compressed_access.receipt = receipt.key();
        compressed_access.commitment = receipt.commitment;
        compressed_access.nullifier = receipt.nullifier;
        compressed_access.merkle_root = receipt.merkle_root;
        compressed_access.threshold = receipt.public_inputs[0];
        compressed_access.issued_at = Clock::get()?.unix_timestamp;

        let proof = ValidityProof::from(CompressedProof {
            a: proof.a,
            b: proof.b,
            c: proof.c,
        });
        light_sdk::cpi::v2::LightSystemProgramCpi::new_cpi(crate::LIGHT_CPI_SIGNER, proof)
            .with_light_account(compressed_access)?
            .with_new_addresses(&[address_tree_info.into_new_address_params_assigned_packed(
                address_seed,
                Some(0),
            )])
            .invoke(light_cpi_accounts)?;

        emit!(PrivacyAccessCompressed {
            authority: receipt.authority,
            receipt: receipt.key(),
            compressed_address: address,
        });

        Ok(())
    }
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone)]
pub struct ReceiptInput {
    pub schema_version: u8,
    pub program_hash: [u8; 32],
    pub proof_hash: [u8; 32],
    pub public_inputs: [u64; 3],
    pub commitment: [u8; 32],
    pub nullifier: [u8; 32],
    pub merkle_root: [u8; 32],
    pub execution_id: u64,
    pub created_at: i64,
}

#[account]
pub struct ReceiptAccount {
    pub schema_version: u8,
    pub program_hash: [u8; 32],
    pub proof_hash: [u8; 32],
    pub public_inputs: [u64; 3],
    pub commitment: [u8; 32],
    pub nullifier: [u8; 32],
    pub merkle_root: [u8; 32],
    pub execution_id: u64,
    pub created_at: i64,
    pub authority: Pubkey,
    pub bump: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug)]
pub struct CompressedProofArgs {
    pub a: [u8; 32],
    pub b: [u8; 64],
    pub c: [u8; 32],
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, Default)]
pub struct PackedAddressTreeInfoArgs {
    pub address_merkle_tree_pubkey_index: u8,
    pub address_queue_pubkey_index: u8,
    pub root_index: u16,
}

impl From<PackedAddressTreeInfoArgs> for PackedAddressTreeInfo {
    fn from(value: PackedAddressTreeInfoArgs) -> Self {
        PackedAddressTreeInfo {
            address_merkle_tree_pubkey_index: value.address_merkle_tree_pubkey_index,
            address_queue_pubkey_index: value.address_queue_pubkey_index,
            root_index: value.root_index,
        }
    }
}

impl ReceiptAccount {
    pub const SIZE: usize = 8  // discriminator
        + 1                    // schema_version
        + 32                   // program_hash
        + 32                   // proof_hash
        + (8 * 3)              // public_inputs
        + 32                   // commitment
        + 32                   // nullifier
        + 32                   // merkle_root
        + 8                    // execution_id
        + 8                    // created_at
        + 32                   // authority
        + 1;                   // bump
}

#[account]
pub struct StateRootRegistry {
    pub authority: Pubkey,
    pub state_root: [u8; 32],
    pub updated_at: i64,
    pub bump: u8,
}

impl StateRootRegistry {
    pub const SIZE: usize = 8  // discriminator
        + 32                   // authority
        + 32                   // state_root
        + 8                    // updated_at
        + 1;                   // bump
}

#[account]
pub struct NullifierAccount {
    pub nullifier: [u8; 32],
    pub authority: Pubkey,
    pub receipt: Pubkey,
    pub created_at: i64,
    pub bump: u8,
}

impl NullifierAccount {
    pub const SIZE: usize = 8  // discriminator
        + 32                   // nullifier
        + 32                   // authority
        + 32                   // receipt
        + 8                    // created_at
        + 1;                   // bump
}

#[account]
pub struct PrivacyAccessAccount {
    pub authority: Pubkey,
    pub receipt: Pubkey,
    pub commitment: [u8; 32],
    pub nullifier: [u8; 32],
    pub merkle_root: [u8; 32],
    pub threshold: u64,
    pub issued_at: i64,
    pub bump: u8,
}

impl PrivacyAccessAccount {
    pub const SIZE: usize = 8  // discriminator
        + 32                   // authority
        + 32                   // receipt
        + 32                   // commitment
        + 32                   // nullifier
        + 32                   // merkle_root
        + 8                    // threshold
        + 8                    // issued_at
        + 1;                   // bump
}

// declared as event so the type is included in the IDL for decoding.
#[event]
#[derive(Clone, Debug, Default, LightDiscriminator)]
pub struct CompressedPrivacyAccess {
    pub authority: Pubkey,
    pub receipt: Pubkey,
    pub commitment: [u8; 32],
    pub nullifier: [u8; 32],
    pub merkle_root: [u8; 32],
    pub threshold: u64,
    pub issued_at: i64,
}

#[event]
pub struct ReceiptStored {
    pub authority: Pubkey,
    pub schema_version: u8,
    pub program_hash: [u8; 32],
    pub proof_hash: [u8; 32],
    pub public_inputs: [u64; 3],
    pub commitment: [u8; 32],
    pub nullifier: [u8; 32],
    pub merkle_root: [u8; 32],
    pub execution_id: u64,
    pub created_at: i64,
}

#[event]
pub struct NullifierRegistered {
    pub authority: Pubkey,
    pub nullifier: [u8; 32],
    pub receipt: Pubkey,
}

#[event]
pub struct StateRootUpdated {
    pub authority: Pubkey,
    pub state_root: [u8; 32],
    pub updated_at: i64,
}

#[event]
pub struct PrivacyAccessIssued {
    pub authority: Pubkey,
    pub receipt: Pubkey,
    pub commitment: [u8; 32],
    pub nullifier: [u8; 32],
    pub merkle_root: [u8; 32],
    pub threshold: u64,
    pub issued_at: i64,
}

#[event]
pub struct PrivacyAccessCompressed {
    pub authority: Pubkey,
    pub receipt: Pubkey,
    pub compressed_address: [u8; 32],
}

#[derive(Accounts)]
pub struct InitializeRegistry<'info> {
    #[account(
        init,
        payer = authority,
        space = StateRootRegistry::SIZE,
        seeds = [REGISTRY_SEED],
        bump
    )]
    pub registry: Account<'info, StateRootRegistry>,
    #[account(mut)]
    pub authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct UpdateRegistry<'info> {
    #[account(
        mut,
        seeds = [REGISTRY_SEED],
        bump,
        has_one = authority
    )]
    pub registry: Account<'info, StateRootRegistry>,
    pub authority: Signer<'info>,
}

#[derive(Accounts)]
#[instruction(input: ReceiptInput)]
pub struct StoreReceipt<'info> {
    #[account(
        init,
        payer = authority,
        space = ReceiptAccount::SIZE,
        seeds = [RECEIPT_SEED, authority.key().as_ref(), input.proof_hash.as_ref()],
        bump
    )]
    pub receipt: Account<'info, ReceiptAccount>,
    #[account(
        seeds = [REGISTRY_SEED],
        bump
    )]
    pub registry: Account<'info, StateRootRegistry>,
    #[account(
        init,
        payer = authority,
        space = NullifierAccount::SIZE,
        seeds = [NULLIFIER_SEED, input.nullifier.as_ref()],
        bump
    )]
    pub nullifier: Account<'info, NullifierAccount>,
    #[account(mut)]
    pub authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct IssueAccess<'info> {
    #[account(
        init,
        payer = authority,
        space = PrivacyAccessAccount::SIZE,
        seeds = [ACCESS_SEED, authority.key().as_ref(), receipt.key().as_ref()],
        bump
    )]
    pub access: Account<'info, PrivacyAccessAccount>,
    pub receipt: Account<'info, ReceiptAccount>,
    #[account(mut)]
    pub authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct IssueAccessCompressed<'info> {
    pub receipt: Account<'info, ReceiptAccount>,
    #[account(mut)]
    pub authority: Signer<'info>,
}

fn has_nonzero_byte(bytes: &[u8; 32]) -> bool {
    bytes.iter().any(|byte| *byte != 0)
}

#[error_code]
pub enum ReceiptError {
    #[msg("Unsupported schema version.")]
    InvalidSchemaVersion,
    #[msg("Invalid created_at timestamp.")]
    InvalidTimestamp,
    #[msg("program_hash cannot be all zeros.")]
    InvalidProgramHash,
    #[msg("proof_hash cannot be all zeros.")]
    InvalidProofHash,
    #[msg("commitment must be non-zero.")]
    InvalidCommitment,
    #[msg("nullifier must be non-zero.")]
    InvalidNullifier,
    #[msg("state_root is invalid or not registered.")]
    InvalidStateRoot,
    #[msg("receipt authority does not match signer.")]
    InvalidReceiptAuthority,
    #[msg("Light CPI accounts missing or malformed.")]
    LightAccountNotEnoughKeys,
    #[msg("Invalid Light address tree.")]
    InvalidLightAddressTree,
}
