use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use hex;
use solana_program::pubkey::Pubkey;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize)]
pub struct Receipt {
    pub schema_version: u8,
    pub program_hash: String,
    pub proof_hash: String,
    pub public_inputs: [u64; 3],
    pub commitment: String,
    pub nullifier: String,
    pub merkle_root: String,
    pub execution_id: u64,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub exec_dir: PathBuf,
    pub proof_path: PathBuf,
    pub program_path: PathBuf,
}

pub fn resolve_paths(root: &Path, execution_id: u64) -> Paths {
    let exec_dir = root
        .join("target")
        .join("execute")
        .join("receipt_prover")
        .join(format!("execution{execution_id}"));
    let proof_path = exec_dir.join("proof").join("proof.json");
    let program_path = root
        .join("target")
        .join("dev")
        .join("receipt_prover.executable.json");
    Paths {
        root: root.to_path_buf(),
        exec_dir,
        proof_path,
        program_path,
    }
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let data = fs::read(path).map_err(|err| format!("failed to read {path:?}: {err}"))?;
    let mut hasher = Sha256::new();
    hasher.update(data);
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn to_felt_hex(value: u64) -> String {
    format!("0x{value:064x}")
}

pub fn now_unix() -> i64 {
    Utc::now().timestamp()
}

pub fn read_air_output(exec_dir: &Path) -> Result<Option<Vec<String>>, String> {
    let public_input_path = exec_dir.join("air_public_input.json");
    if !public_input_path.exists() {
        return Ok(None);
    }

    let raw = fs::read_to_string(&public_input_path)
        .map_err(|err| format!("failed to read air_public_input.json: {err}"))?;
    let data: Value =
        serde_json::from_str(&raw).map_err(|err| format!("invalid json: {err}"))?;

    let begin_addr = data
        .get("memory_segments")
        .and_then(|segments| segments.get("output"))
        .and_then(|output| output.get("begin_addr"))
        .and_then(Value::as_u64);
    let stop_ptr = data
        .get("memory_segments")
        .and_then(|segments| segments.get("output"))
        .and_then(|output| output.get("stop_ptr"))
        .and_then(Value::as_u64);

    let (begin_addr, stop_ptr) = match (begin_addr, stop_ptr) {
        (Some(begin), Some(stop)) => (begin, stop),
        _ => return Ok(None),
    };

    let public_memory = data
        .get("public_memory")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing public_memory".to_string())?;

    if stop_ptr <= begin_addr {
        return Ok(None);
    }

    let mut memory_map = std::collections::HashMap::new();
    for entry in public_memory {
        let address = entry.get("address").and_then(Value::as_u64);
        if let Some(address) = address {
            if address < begin_addr || address >= stop_ptr {
                continue;
            }
            let value = entry
                .get("value")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing public_memory value".to_string())?;
            memory_map.insert(address, normalize_felt_hex(value)?);
        }
    }

    let mut outputs = Vec::new();
    for addr in begin_addr..stop_ptr {
        if let Some(value) = memory_map.get(&addr) {
            outputs.push(value.clone());
        } else {
            return Ok(None);
        }
    }

    Ok(Some(outputs))
}

pub fn parse_hex_u64(hex_value: &str) -> Result<u64, String> {
    let trimmed = hex_value.trim_start_matches("0x");
    let parsed = u128::from_str_radix(trimmed, 16)
        .map_err(|err| format!("invalid hex value {hex_value}: {err}"))?;
    if parsed > u64::MAX as u128 {
        return Err(format!("value {hex_value} exceeds u64"));
    }
    Ok(parsed as u64)
}

pub fn parse_hex_32(hex_value: &str) -> Result<[u8; 32], String> {
    let trimmed = hex_value.trim_start_matches("0x");
    let bytes = hex::decode(trimmed).map_err(|err| format!("invalid hex: {err}"))?;
    if bytes.len() != 32 {
        return Err(format!("expected 32 bytes, got {}", bytes.len()));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

pub fn parse_felt_hex_32(hex_value: &str) -> Result<[u8; 32], String> {
    let trimmed = hex_value.trim_start_matches("0x");
    let trimmed = if trimmed.len() % 2 == 1 {
        format!("0{trimmed}")
    } else {
        trimmed.to_string()
    };
    let bytes = hex::decode(trimmed).map_err(|err| format!("invalid hex: {err}"))?;
    if bytes.len() > 32 {
        return Err(format!("expected <= 32 bytes, got {}", bytes.len()));
    }
    let mut out = [0u8; 32];
    out[32 - bytes.len()..].copy_from_slice(&bytes);
    Ok(out)
}

pub fn normalize_felt_hex(hex_value: &str) -> Result<String, String> {
    let bytes = parse_felt_hex_32(hex_value)?;
    Ok(format!("0x{}", hex::encode(bytes)))
}

#[cfg(test)]
mod receipt_tests {
    use super::*;

    #[test]
    fn parse_hex_32_requires_exact_length() {
        let err = parse_hex_32("0x01").unwrap_err();
        assert!(err.contains("expected 32 bytes"));
    }
}

pub fn load_receipt(path: &Path) -> Result<Receipt, String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("failed to read receipt {path:?}: {err}"))?;
    serde_json::from_str(&raw).map_err(|err| format!("invalid receipt: {err}"))
}

pub fn verify_receipt(
    receipt: &Receipt,
    exec_dir: &Path,
    program_path: &Path,
    proof_path: &Path,
) -> Result<(), String> {
    let expected_program_hash = sha256_file(program_path)?;
    let expected_proof_hash = sha256_file(proof_path)?;

    if receipt.program_hash != expected_program_hash {
        return Err("program_hash mismatch".to_string());
    }
    if receipt.proof_hash != expected_proof_hash {
        return Err("proof_hash mismatch".to_string());
    }

    if let Some(exec_output) = read_air_output(exec_dir)? {
        if exec_output.len() < 3 {
            return Err("execution output missing commitment/nullifier/root".to_string());
        }
        let commitment = normalize_felt_hex(&receipt.commitment)?;
        let nullifier = normalize_felt_hex(&receipt.nullifier)?;
        let merkle_root = normalize_felt_hex(&receipt.merkle_root)?;
        if exec_output[0] != commitment {
            return Err("commitment mismatch".to_string());
        }
        if exec_output[1] != nullifier {
            return Err("nullifier mismatch".to_string());
        }
        if exec_output[2] != merkle_root {
            return Err("merkle_root mismatch".to_string());
        }
    }

    Ok(())
}

pub fn derive_receipt_pda(
    program_id: &Pubkey,
    authority: &Pubkey,
    proof_hash: &[u8; 32],
) -> Pubkey {
    let seed = b"receipt";
    Pubkey::find_program_address(&[seed, authority.as_ref(), proof_hash], program_id).0
}

pub fn derive_nullifier_pda(program_id: &Pubkey, nullifier: &[u8; 32]) -> Pubkey {
    let seed = b"nullifier";
    Pubkey::find_program_address(&[seed, nullifier], program_id).0
}

pub fn derive_registry_pda(program_id: &Pubkey) -> Pubkey {
    let seed = b"registry";
    Pubkey::find_program_address(&[seed], program_id).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn compute_output_matches_reference() {
        assert_eq!(
            to_felt_hex(1),
            "0x0000000000000000000000000000000000000000000000000000000000000001"
        );
        assert_eq!(
            to_felt_hex(255),
            "0x00000000000000000000000000000000000000000000000000000000000000ff"
        );
    }

    #[test]
    fn parse_hex_u64_handles_prefix() {
        assert_eq!(parse_hex_u64("0x702f").unwrap(), 28719);
    }

    #[test]
    fn parse_hex_u64_rejects_overflow() {
        let err = parse_hex_u64("0x10000000000000000").unwrap_err();
        assert!(err.contains("exceeds"));
    }

    #[test]
    fn parse_hex_32_accepts_exact_length() {
        let value = "00000000000000000000000000000000000000000000000000000000000000ff";
        let parsed = parse_hex_32(value).unwrap();
        assert_eq!(parsed[31], 0xff);
    }

    #[test]
    fn verify_receipt_accepts_valid_fixture() {
        let root = create_temp_root("receipt_cli_verify");
        let exec_dir = root
            .join("target")
            .join("execute")
            .join("receipt_prover")
            .join("execution1");
        let proof_dir = exec_dir.join("proof");
        fs::create_dir_all(&proof_dir).unwrap();
        fs::write(proof_dir.join("proof.json"), b"proof").unwrap();

        let program_path = root
            .join("target")
            .join("dev")
            .join("receipt_prover.executable.json");
        fs::create_dir_all(program_path.parent().unwrap()).unwrap();
        fs::write(&program_path, b"program").unwrap();

        let receipt = Receipt {
            schema_version: 1,
            program_hash: sha256_file(&program_path).unwrap(),
            proof_hash: sha256_file(&proof_dir.join("proof.json")).unwrap(),
            public_inputs: [1000, 0, 0],
            commitment: to_felt_hex(1973135866542),
            nullifier: to_felt_hex(1973135866543),
            merkle_root: to_felt_hex(7373608746065574),
            execution_id: 1,
            created_at: 1,
        };

        verify_receipt(&receipt, &exec_dir, &program_path, &proof_dir.join("proof.json")).unwrap();
    }

    fn create_temp_root(prefix: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        dir.push(format!("{prefix}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }
}
