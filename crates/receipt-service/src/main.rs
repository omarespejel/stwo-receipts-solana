use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use receipt_cli::{load_receipt, resolve_paths, verify_receipt};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

#[derive(Clone)]
struct AppState {
    root: PathBuf,
}

#[derive(Debug, Deserialize)]
struct VerifyRequest {
    execution_id: u64,
    verify_proof: Option<bool>,
}

#[derive(Debug, Serialize)]
struct VerifyResponse {
    ok: bool,
    execution_id: u64,
    proof_verified: bool,
}

#[tokio::main]
async fn main() {
    let root = std::env::var("RECEIPT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let state = Arc::new(AppState { root });

    let app = Router::new()
        .route("/health", get(health_handler))
        .route("/verify", post(verify_handler))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080")
        .await
        .expect("failed to bind server");

    axum::serve(listener, app).await.expect("server error");
}

async fn health_handler() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "ok": true }))
}

pub(crate) async fn verify_handler(
    State(state): State<Arc<AppState>>,
    Json(request): Json<VerifyRequest>,
) -> Result<Json<VerifyResponse>, (StatusCode, String)> {
    let paths = resolve_paths(&state.root, request.execution_id);
    let receipt_path = paths.exec_dir.join("receipt.json");
    if !receipt_path.exists() {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("missing receipt at {:?}", receipt_path),
        ));
    }

    let receipt = load_receipt(&receipt_path).map_err(|err| {
        (StatusCode::BAD_REQUEST, err)
    })?;

    verify_receipt(&receipt, &paths.exec_dir, &paths.program_path, &paths.proof_path)
        .map_err(|err| (StatusCode::BAD_REQUEST, err))?;

    let verify_proof = request.verify_proof.unwrap_or(false);
    let proof_verified = if verify_proof {
        run_scarb_verify(&paths.exec_dir, request.execution_id).map_err(|err| {
            (StatusCode::BAD_REQUEST, err)
        })?;
        true
    } else {
        false
    };

    Ok(Json(VerifyResponse {
        ok: true,
        execution_id: request.execution_id,
        proof_verified,
    }))
}

pub(crate) fn run_scarb_verify(exec_dir: &PathBuf, execution_id: u64) -> Result<(), String> {
    if !exec_dir.exists() {
        return Err(format!("missing execution dir {:?}", exec_dir));
    }
    let status = Command::new("scarb")
        .current_dir(exec_dir.parent().and_then(|p| p.parent()).unwrap_or(exec_dir))
        .args(["verify", "--execution-id", &execution_id.to_string()])
        .status()
        .map_err(|err| format!("failed to execute scarb: {err}"))?;

    if !status.success() {
        return Err("scarb verify failed".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::util::ServiceExt;

    fn test_state(root: PathBuf) -> Arc<AppState> {
        Arc::new(AppState { root })
    }

    #[tokio::test]
    async fn verify_handler_rejects_missing_receipt() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let app = Router::new()
            .route("/health", get(health_handler))
            .route("/verify", post(verify_handler))
            .with_state(test_state(root));

        let payload = serde_json::json!({
            "execution_id": 99999,
            "verify_proof": false
        });

        let response = app
            .oneshot(
                Request::post("/verify")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn health_endpoint_ok() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let app = Router::new()
            .route("/health", get(health_handler))
            .with_state(test_state(root));

        let response = app
            .oneshot(Request::get("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[test]
    fn run_scarb_verify_rejects_missing_dir() {
        let exec_dir = PathBuf::from("/tmp/nonexistent-exec-dir");
        let err = run_scarb_verify(&exec_dir, 1).unwrap_err();
        assert!(err.contains("missing execution dir"));
    }

    #[tokio::test]
    async fn verify_handler_accepts_valid_receipt() {
        let root = create_fixture_root();
        write_fixture(&root, 1);

        let app = Router::new()
            .route("/verify", post(verify_handler))
            .with_state(test_state(root.clone()));

        let payload = serde_json::json!({
            "execution_id": 1,
            "verify_proof": false
        });

        let response = app
            .oneshot(
                Request::post("/verify")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    fn create_fixture_root() -> PathBuf {
        let mut dir = std::env::temp_dir();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        dir.push(format!("receipt_service_fixture-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_fixture(root: &PathBuf, execution_id: u64) {
        let exec_dir = root
            .join("target")
            .join("execute")
            .join("receipt_prover")
            .join(format!("execution{execution_id}"));
        let proof_dir = exec_dir.join("proof");
        std::fs::create_dir_all(&proof_dir).unwrap();
        std::fs::write(proof_dir.join("proof.json"), b"proof").unwrap();

        let program_path = root
            .join("target")
            .join("dev")
            .join("receipt_prover.executable.json");
        std::fs::create_dir_all(program_path.parent().unwrap()).unwrap();
        std::fs::write(&program_path, b"program").unwrap();

        let receipt = receipt_cli::Receipt {
            schema_version: 1,
            program_hash: receipt_cli::sha256_file(&program_path).unwrap(),
            proof_hash: receipt_cli::sha256_file(&proof_dir.join("proof.json")).unwrap(),
            public_inputs: [1000, 0, 0],
            commitment: receipt_cli::to_felt_hex(1973135866542),
            nullifier: receipt_cli::to_felt_hex(1973135866543),
            merkle_root: receipt_cli::to_felt_hex(7373608746065574),
            execution_id,
            created_at: 1,
        };

        let receipt_path = exec_dir.join("receipt.json");
        let payload = serde_json::to_string(&receipt).unwrap();
        std::fs::write(receipt_path, payload).unwrap();
    }
}
