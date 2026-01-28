use clap::{Parser, Subcommand};
use borsh::BorshSerialize;
use sha2::Digest;
use receipt_cli::{
    derive_nullifier_pda, derive_receipt_pda, derive_registry_pda, load_receipt, now_unix,
    parse_felt_hex_32, parse_hex_32, read_air_output, resolve_paths, sha256_file, verify_receipt,
    Receipt,
};
use solana_client::rpc_client::RpcClient;
use solana_program::pubkey::Pubkey;
use solana_sdk::{
    commitment_config::CommitmentConfig,
    instruction::{AccountMeta, Instruction},
    signer::keypair::read_keypair_file,
    signer::Signer,
    transaction::Transaction,
};
use solana_system_interface::program as system_program;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(author, version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    Generate(GenerateArgs),
    Verify(VerifyArgs),
    Payload(PayloadArgs),
    SyncAnchorArtifacts(SyncAnchorArgs),
    Submit(SubmitArgs),
    SetStateRoot(SetStateRootArgs),
}

#[derive(Debug, Parser)]
struct GenerateArgs {
    #[arg(long, default_value_t = 1)]
    execution_id: u64,
    #[arg(long, default_value_t = 1500)]
    balance: u64,
    #[arg(long, default_value_t = 42)]
    salt: u64,
    #[arg(long, default_value_t = 1000)]
    threshold: u64,
    #[arg(long)]
    out: Option<PathBuf>,
    #[arg(long)]
    created_at: Option<i64>,
}

#[derive(Debug, Parser)]
struct VerifyArgs {
    #[arg(long)]
    receipt: Option<PathBuf>,
    #[arg(long, default_value_t = 1)]
    execution_id: u64,
}

#[derive(Debug, Parser)]
struct PayloadArgs {
    #[arg(long)]
    receipt: Option<PathBuf>,
    #[arg(long)]
    program_id: Option<String>,
    #[arg(long)]
    authority: String,
    #[arg(long, default_value_t = 1)]
    execution_id: u64,
    #[arg(long)]
    out: Option<PathBuf>,
}

#[derive(Debug, Parser)]
struct SyncAnchorArgs {
    #[arg(long, default_value = "solana/receipt_program")]
    workspace_dir: PathBuf,
    #[arg(long, default_value = "receipt_program")]
    program_name: String,
}

#[derive(Debug, Parser)]
struct SubmitArgs {
    #[arg(long)]
    payload: Option<PathBuf>,
    #[arg(long)]
    receipt: Option<PathBuf>,
    #[arg(long, default_value_t = 1)]
    execution_id: u64,
    #[arg(long)]
    program_id: Option<String>,
    #[arg(long)]
    authority: Option<String>,
    #[arg(long)]
    keypair: Option<String>,
    #[arg(long)]
    rpc_url: Option<String>,
}

#[derive(Debug, Parser)]
struct SetStateRootArgs {
    #[arg(long)]
    state_root: String,
    #[arg(long)]
    program_id: Option<String>,
    #[arg(long)]
    authority: Option<String>,
    #[arg(long)]
    keypair: Option<String>,
    #[arg(long)]
    rpc_url: Option<String>,
}

fn main() -> Result<(), String> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Generate(args) => generate_receipt(args),
        Commands::Verify(args) => verify_receipt_cmd(args),
        Commands::Payload(args) => build_payload(args),
        Commands::SyncAnchorArtifacts(args) => sync_anchor_artifacts(args),
        Commands::Submit(args) => submit_receipt(args),
        Commands::SetStateRoot(args) => set_state_root(args),
    }
}

fn generate_receipt(args: GenerateArgs) -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let paths = resolve_paths(&root, args.execution_id);

    if !paths.proof_path.exists() {
        return Err(format!("missing proof at {:?}", paths.proof_path));
    }
    if !paths.program_path.exists() {
        return Err(format!("missing executable at {:?}", paths.program_path));
    }

    let proof_hash = sha256_file(&paths.proof_path)?;
    let program_hash = sha256_file(&paths.program_path)?;
    let outputs = read_air_output(&paths.exec_dir)?
        .ok_or_else(|| "missing execution output in air_public_input.json".to_string())?;
    if outputs.len() < 3 {
        return Err("execution output missing commitment/nullifier/root".to_string());
    }

    let created_at = args.created_at.unwrap_or_else(now_unix);

    let receipt = Receipt {
        schema_version: 1,
        program_hash,
        proof_hash,
        public_inputs: [args.threshold, 0, 0],
        commitment: outputs[0].clone(),
        nullifier: outputs[1].clone(),
        merkle_root: outputs[2].clone(),
        execution_id: args.execution_id,
        created_at,
    };

    let output_path = args
        .out
        .unwrap_or_else(|| paths.exec_dir.join("receipt.json"));
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create dir {:?}: {err}", parent))?;
    }
    let payload = serde_json::to_string_pretty(&receipt)
        .map_err(|err| format!("failed to serialize receipt: {err}"))?;
    fs::write(&output_path, format!("{payload}\n"))
        .map_err(|err| format!("failed to write receipt: {err}"))?;
    Ok(())
}

fn verify_receipt_cmd(args: VerifyArgs) -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let paths = resolve_paths(&root, args.execution_id);
    let receipt_path = args
        .receipt
        .unwrap_or_else(|| paths.exec_dir.join("receipt.json"));

    if !receipt_path.exists() {
        return Err(format!("missing receipt at {:?}", receipt_path));
    }
    if !paths.proof_path.exists() {
        return Err(format!("missing proof at {:?}", paths.proof_path));
    }
    if !paths.program_path.exists() {
        return Err(format!("missing executable at {:?}", paths.program_path));
    }

    let receipt = load_receipt(&receipt_path)?;
    verify_receipt(&receipt, &paths.exec_dir, &paths.program_path, &paths.proof_path)?;

    Ok(())
}

fn build_payload(args: PayloadArgs) -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let paths = resolve_paths(&root, args.execution_id);
    let receipt_path = args
        .receipt
        .unwrap_or_else(|| paths.exec_dir.join("receipt.json"));
    let receipt = load_receipt(&receipt_path)?;

    let program_id = resolve_program_id(&root, args.program_id)?;
    let authority = args
        .authority
        .parse::<Pubkey>()
        .map_err(|err| format!("invalid authority pubkey: {err}"))?;
    let proof_hash = parse_hex_32(&receipt.proof_hash)?;

    let receipt_pda = derive_receipt_pda(&program_id, &authority, &proof_hash);
    let nullifier_bytes = parse_felt_hex_32(&receipt.nullifier)?;
    let nullifier_pda = derive_nullifier_pda(&program_id, &nullifier_bytes);
    let registry_pda = derive_registry_pda(&program_id);

    let payload = serde_json::json!({
        "program_id": program_id.to_string(),
        "authority": authority.to_string(),
        "receipt_pda": receipt_pda.to_string(),
        "nullifier_pda": nullifier_pda.to_string(),
        "registry_pda": registry_pda.to_string(),
        "input": {
            "schema_version": receipt.schema_version,
            "program_hash": receipt.program_hash,
            "proof_hash": receipt.proof_hash,
            "public_inputs": receipt.public_inputs,
            "commitment": receipt.commitment,
            "nullifier": receipt.nullifier,
            "merkle_root": receipt.merkle_root,
            "execution_id": receipt.execution_id,
            "created_at": receipt.created_at,
        }
    });

    let output_path = args
        .out
        .unwrap_or_else(|| paths.exec_dir.join("tx_payload.json"));
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create dir {:?}: {err}", parent))?;
    }
    fs::write(&output_path, format!("{}\n", payload))
        .map_err(|err| format!("failed to write payload: {err}"))?;

    Ok(())
}

fn sync_anchor_artifacts(args: SyncAnchorArgs) -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workspace = root.join(args.workspace_dir);
    let sbpf_path = workspace
        .join("target")
        .join("sbpf-solana-solana")
        .join("release")
        .join(format!("{}.so", args.program_name));
    let deploy_dir = workspace.join("target").join("deploy");
    let deploy_path = deploy_dir.join(format!("{}.so", args.program_name));

    if !sbpf_path.exists() {
        return Err(format!("missing sbpf artifact at {:?}", sbpf_path));
    }

    if let Some(parent) = deploy_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create deploy dir {:?}: {err}", parent))?;
    }
    fs::copy(&sbpf_path, &deploy_path)
        .map_err(|err| format!("failed to copy artifact: {err}"))?;

    Ok(())
}

#[derive(Debug, serde::Deserialize)]
struct PayloadInput {
    schema_version: u8,
    program_hash: String,
    proof_hash: String,
    public_inputs: [u64; 3],
    commitment: String,
    nullifier: String,
    merkle_root: String,
    execution_id: u64,
    created_at: i64,
}

#[derive(Debug, serde::Deserialize)]
struct PayloadJson {
    program_id: String,
    authority: String,
    receipt_pda: String,
    nullifier_pda: Option<String>,
    registry_pda: Option<String>,
    input: PayloadInput,
}

#[derive(BorshSerialize)]
struct ReceiptInputData {
    schema_version: u8,
    program_hash: [u8; 32],
    proof_hash: [u8; 32],
    public_inputs: [u64; 3],
    commitment: [u8; 32],
    nullifier: [u8; 32],
    merkle_root: [u8; 32],
    execution_id: u64,
    created_at: i64,
}

#[derive(BorshSerialize)]
struct StateRootInput {
    state_root: [u8; 32],
}

fn submit_receipt(args: SubmitArgs) -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let paths = resolve_paths(&root, args.execution_id);

    let payload_path = args.payload;
    let receipt_path = args
        .receipt
        .unwrap_or_else(|| paths.exec_dir.join("receipt.json"));

    let (program_id, authority, receipt_pda, nullifier_pda, registry_pda, input) = if let Some(path) = payload_path {
        let raw = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read payload: {err}"))?;
        let payload: PayloadJson =
            serde_json::from_str(&raw).map_err(|err| format!("invalid payload: {err}"))?;
        let program_id = payload
            .program_id
            .parse::<Pubkey>()
            .map_err(|err| format!("invalid program id: {err}"))?;
        let authority = payload
            .authority
            .parse::<Pubkey>()
            .map_err(|err| format!("invalid authority: {err}"))?;
        let receipt_pda = payload
            .receipt_pda
            .parse::<Pubkey>()
            .map_err(|err| format!("invalid receipt pda: {err}"))?;
        let nullifier_pda = if let Some(nullifier_pda) = payload.nullifier_pda {
            nullifier_pda
                .parse::<Pubkey>()
                .map_err(|err| format!("invalid nullifier pda: {err}"))?
        } else {
            let nullifier_bytes = parse_felt_hex_32(&payload.input.nullifier)?;
            derive_nullifier_pda(&program_id, &nullifier_bytes)
        };
        let registry_pda = if let Some(registry_pda) = payload.registry_pda {
            registry_pda
                .parse::<Pubkey>()
                .map_err(|err| format!("invalid registry pda: {err}"))?
        } else {
            derive_registry_pda(&program_id)
        };
        (
            program_id,
            authority,
            receipt_pda,
            nullifier_pda,
            registry_pda,
            payload.input,
        )
    } else {
        let receipt = load_receipt(&receipt_path)?;
        verify_receipt(&receipt, &paths.exec_dir, &paths.program_path, &paths.proof_path)?;

        let program_id = resolve_program_id(&root, args.program_id)?;

        let authority = args
            .authority
            .ok_or_else(|| "authority pubkey required".to_string())?;
        let authority = authority
            .parse::<Pubkey>()
            .map_err(|err| format!("invalid authority: {err}"))?;

        let proof_hash = parse_hex_32(&receipt.proof_hash)?;
        let receipt_pda = derive_receipt_pda(&program_id, &authority, &proof_hash);
        let nullifier_bytes = parse_felt_hex_32(&receipt.nullifier)?;
        let nullifier_pda = derive_nullifier_pda(&program_id, &nullifier_bytes);
        let registry_pda = derive_registry_pda(&program_id);

        (
            program_id,
            authority,
            receipt_pda,
            nullifier_pda,
            registry_pda,
            PayloadInput {
                schema_version: receipt.schema_version,
                program_hash: receipt.program_hash,
                proof_hash: receipt.proof_hash,
                public_inputs: receipt.public_inputs,
                commitment: receipt.commitment,
                nullifier: receipt.nullifier,
                merkle_root: receipt.merkle_root,
                execution_id: receipt.execution_id,
                created_at: receipt.created_at,
            },
        )
    };

    let rpc_url = args
        .rpc_url
        .or_else(|| std::env::var("SOLANA_RPC_URL").ok())
        .unwrap_or_else(|| "http://127.0.0.1:8899".to_string());

    let keypair_path = args
        .keypair
        .map(expand_home)
        .unwrap_or_else(|| {
            let local_keypair = root.join("solana/receipt_program/authority.json");
            if local_keypair.exists() {
                local_keypair
            } else {
                expand_home("~/.config/solana/id.json")
            }
        });

    let keypair = read_keypair_file(&keypair_path)
        .map_err(|err| format!("failed to read keypair {:?}: {err}", keypair_path))?;
    if keypair.pubkey() != authority {
        return Err("authority pubkey does not match keypair".to_string());
    }

    let input_data = ReceiptInputData {
        schema_version: input.schema_version,
        program_hash: parse_hex_32(&input.program_hash)?,
        proof_hash: parse_hex_32(&input.proof_hash)?,
        public_inputs: input.public_inputs,
        commitment: parse_felt_hex_32(&input.commitment)?,
        nullifier: parse_felt_hex_32(&input.nullifier)?,
        merkle_root: parse_felt_hex_32(&input.merkle_root)?,
        execution_id: input.execution_id,
        created_at: input.created_at,
    };

    let mut data = anchor_discriminator("store_receipt");
    data.extend(
        borsh::to_vec(&input_data)
            .map_err(|err| format!("failed to serialize input: {err}"))?,
    );

    let accounts = vec![
        AccountMeta::new(receipt_pda, false),
        AccountMeta::new_readonly(registry_pda, false),
        AccountMeta::new(nullifier_pda, false),
        AccountMeta::new(authority, true),
        AccountMeta::new_readonly(system_program::ID, false),
    ];

    let instruction = Instruction {
        program_id,
        accounts,
        data,
    };

    let client = RpcClient::new_with_commitment(rpc_url, CommitmentConfig::confirmed());
    let blockhash = client
        .get_latest_blockhash()
        .map_err(|err| format!("failed to get blockhash: {err}"))?;
    let tx = Transaction::new_signed_with_payer(
        &[instruction],
        Some(&authority),
        &[&keypair],
        blockhash,
    );
    let signature = client
        .send_and_confirm_transaction(&tx)
        .map_err(|err| format!("transaction failed: {err}"))?;

    println!("{signature}");
    Ok(())
}

fn set_state_root(args: SetStateRootArgs) -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let program_id = resolve_program_id(&root, args.program_id)?;
    let registry_pda = derive_registry_pda(&program_id);

    let rpc_url = args
        .rpc_url
        .or_else(|| std::env::var("SOLANA_RPC_URL").ok())
        .unwrap_or_else(|| "http://127.0.0.1:8899".to_string());

    let keypair_path = args
        .keypair
        .map(expand_home)
        .unwrap_or_else(|| {
            let local_keypair = root.join("solana/receipt_program/authority.json");
            if local_keypair.exists() {
                local_keypair
            } else {
                expand_home("~/.config/solana/id.json")
            }
        });
    let keypair = read_keypair_file(&keypair_path)
        .map_err(|err| format!("failed to read keypair {:?}: {err}", keypair_path))?;

    let authority = args
        .authority
        .map(|value| {
            value
                .parse::<Pubkey>()
                .map_err(|err| format!("invalid authority: {err}"))
        })
        .transpose()?
        .unwrap_or_else(|| keypair.pubkey());

    if keypair.pubkey() != authority {
        return Err("authority pubkey does not match keypair".to_string());
    }

    let client = RpcClient::new_with_commitment(rpc_url, CommitmentConfig::confirmed());
    let registry_exists = client.get_account(&registry_pda).is_ok();

    let input = StateRootInput {
        state_root: parse_felt_hex_32(&args.state_root)?,
    };
    let instruction_name = if registry_exists {
        "set_state_root"
    } else {
        "initialize_registry"
    };
    let mut data = anchor_discriminator(instruction_name);
    data.extend(
        borsh::to_vec(&input).map_err(|err| format!("failed to serialize input: {err}"))?,
    );

    let mut accounts = vec![
        AccountMeta::new(registry_pda, false),
        AccountMeta::new(authority, true),
    ];
    if !registry_exists {
        accounts.push(AccountMeta::new_readonly(system_program::ID, false));
    }

    let instruction = Instruction {
        program_id,
        accounts,
        data,
    };

    let blockhash = client
        .get_latest_blockhash()
        .map_err(|err| format!("failed to get blockhash: {err}"))?;
    let tx = Transaction::new_signed_with_payer(
        &[instruction],
        Some(&authority),
        &[&keypair],
        blockhash,
    );
    let signature = client
        .send_and_confirm_transaction(&tx)
        .map_err(|err| format!("transaction failed: {err}"))?;

    println!("{signature}");
    Ok(())
}

fn anchor_discriminator(name: &str) -> Vec<u8> {
    let mut hasher = sha2::Sha256::new();
    hasher.update(format!("global:{name}").as_bytes());
    let hash = hasher.finalize();
    hash[..8].to_vec()
}

fn expand_home(path: impl AsRef<str>) -> PathBuf {
    PathBuf::from(shellexpand::tilde(path.as_ref()).to_string())
}

fn resolve_program_id(root: &PathBuf, explicit: Option<String>) -> Result<Pubkey, String> {
    if let Some(program_id) = explicit {
        return program_id
            .parse::<Pubkey>()
            .map_err(|err| format!("invalid program id: {err}"));
    }

    let keypair_path = root
        .join("solana")
        .join("receipt_program")
        .join("target")
        .join("deploy")
        .join("receipt_program-keypair.json");
    if keypair_path.exists() {
        let keypair = read_keypair_file(&keypair_path)
            .map_err(|err| format!("failed to read program keypair: {err}"))?;
        return Ok(keypair.pubkey());
    }

    "Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkgMQi9Z6xCU"
        .parse::<Pubkey>()
        .map_err(|err| format!("invalid fallback program id: {err}"))
}
