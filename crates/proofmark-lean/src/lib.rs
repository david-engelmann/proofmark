#![forbid(unsafe_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use proofmark_ptx::KernelIR;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LeanError {
    #[error("failed to locate Lean lake binary or proofmark-verify executable: {0}")]
    BinaryNotFound(String),
    #[error("I/O error invoking Lean verifier: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid JSON from Lean verifier: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Lean verifier returned unexpected output: {0}")]
    Protocol(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObligationVerdict {
    pub obligation: String,
    pub passed: bool,
    pub reason: String,
    pub witness: String,
    pub theorem_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeanVerdict {
    pub kernel_id: String,
    pub sm_target: String,
    pub certified: bool,
    pub axioms_policy: String,
    pub axioms_allowed: Vec<String>,
    pub error_bound_formula: String,
    pub tree_signature: String,
    pub tree_depth: u64,
    pub obligations: Vec<ObligationVerdict>,
    pub failed_obligations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxiomAuditResult {
    pub axiom_audit_passed: bool,
    pub axioms_seen: Vec<String>,
    pub error: Option<String>,
}

/// Resolve the Lean workspace directory containing lakefile.toml.
pub fn find_lean_dir(start: Option<&Path>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(p) = start {
        candidates.push(p.to_path_buf());
    }
    if let Ok(env_dir) = std::env::var("PROOFMARK_LEAN_DIR") {
        candidates.push(PathBuf::from(env_dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("lean"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("lean"));
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(root) = manifest_dir.parent().and_then(Path::parent) {
        candidates.push(root.join("lean"));
    }
    candidates
        .into_iter()
        .find(|p| p.join("lakefile.toml").exists())
}

fn find_lake_binary() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        let elan_lake = PathBuf::from(home).join(".elan/bin/lake");
        if elan_lake.exists() {
            return elan_lake;
        }
    }
    PathBuf::from("lake")
}

fn find_verifier_binary(lean_dir: &Path) -> Option<PathBuf> {
    let built = lean_dir.join(".lake/build/bin/proofmark-verify");
    if built.exists() { Some(built) } else { None }
}

/// Invoke the compiled Lean v4.36.0 `proofmark-verify` executable on a KernelIR.
/// Fails closed if the binary is absent, crashes, or emits invalid JSON.
pub fn verify_kernel_ir(ir: &KernelIR, lean_dir: Option<&Path>) -> Result<LeanVerdict, LeanError> {
    let dir = find_lean_dir(lean_dir)
        .ok_or_else(|| LeanError::BinaryNotFound("lean/lakefile.toml not found".to_string()))?;
    let ir_json = serde_json::to_string(ir)?;

    let output = if let Some(bin) = find_verifier_binary(&dir) {
        let mut child = Command::new(bin)
            .arg("--stdin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(ir_json.as_bytes())?;
        }
        child.wait_with_output()?
    } else {
        let lake = find_lake_binary();
        let mut child = Command::new(lake)
            .current_dir(&dir)
            .args(["exe", "proofmark-verify", "--stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(ir_json.as_bytes())?;
        }
        child.wait_with_output()?
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stdout.trim().is_empty() {
        return Err(LeanError::Protocol(format!(
            "empty stdout (status={}, stderr={})",
            output.status,
            stderr.trim()
        )));
    }
    let verdict: LeanVerdict = serde_json::from_str(&stdout)?;
    // Fail closed if exit code disagrees with certified flag.
    if verdict.certified && !output.status.success() {
        return Err(LeanError::Protocol(format!(
            "Lean reported certified=true with non-zero status {}",
            output.status
        )));
    }
    Ok(verdict)
}

/// Run Lean `AuditAxioms.lean` through `lake env lean` and validate output via
/// `proofmark-verify --audit-axioms` so zero sorryAx/trustCompiler/custom axioms exist.
pub fn run_axiom_audit(lean_dir: Option<&Path>) -> Result<AxiomAuditResult, LeanError> {
    let dir = find_lean_dir(lean_dir)
        .ok_or_else(|| LeanError::BinaryNotFound("lean/lakefile.toml not found".to_string()))?;
    let lake = find_lake_binary();
    let lean_out = Command::new(&lake)
        .current_dir(&dir)
        .args(["env", "lean", "AuditAxioms.lean"])
        .output()?;
    if !lean_out.status.success() {
        return Err(LeanError::Protocol(format!(
            "lake env lean AuditAxioms.lean failed: {}",
            String::from_utf8_lossy(&lean_out.stderr)
        )));
    }

    let mut tmp = tempfile::NamedTempFile::new()?;
    tmp.write_all(&lean_out.stdout)?;
    tmp.flush()?;

    let check_out = if let Some(bin) = find_verifier_binary(&dir) {
        Command::new(bin)
            .arg("--audit-axioms")
            .arg(tmp.path())
            .output()?
    } else {
        Command::new(&lake)
            .current_dir(&dir)
            .args(["exe", "proofmark-verify", "--audit-axioms"])
            .arg(tmp.path())
            .output()?
    };

    let stdout = String::from_utf8_lossy(&check_out.stdout);
    let result: AxiomAuditResult = serde_json::from_str(&stdout)?;
    Ok(result)
}
