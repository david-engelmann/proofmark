#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root should resolve")
}

fn proofmark_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_proofmark"))
}

#[test]
fn parse_command_emits_kernel_ir_json() {
    let root = repo_root();
    let ptx = root.join("fixtures/flagship/01_rmsnorm_bi.ptx");
    let out = Command::new(proofmark_bin())
        .arg("parse")
        .arg(&ptx)
        .output()
        .expect("proofmark parse should run");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("parse output should be valid JSON");
    assert_eq!(parsed["kernel_id"], "rmsnorm_bi");
}

#[test]
fn export_roofline_command_writes_54_rows_and_cleans_up() {
    let pid = std::process::id();
    let arrow_path = std::env::temp_dir().join(format!("proofmark_test_roofline_{pid}.arrow"));
    let json_path = std::env::temp_dir().join(format!("proofmark_test_roofline_{pid}.json"));

    let out = Command::new(proofmark_bin())
        .args(["export-roofline", "--out"])
        .arg(&arrow_path)
        .arg("--json")
        .arg(&json_path)
        .output()
        .expect("proofmark export-roofline should run");

    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();

    let json_bytes = fs::read(&json_path).ok();
    let arrow_exists = arrow_path.exists();
    let _ = fs::remove_file(&arrow_path);
    let _ = fs::remove_file(&json_path);

    assert!(out.status.success(), "stderr: {stderr}");
    assert!(
        stdout.contains("exported 54 roofline rows"),
        "unexpected stdout: {stdout}"
    );
    assert!(arrow_exists, "arrow IPC output file missing");
    let rows: Vec<serde_json::Value> =
        serde_json::from_slice(&json_bytes.expect("json output file missing"))
            .expect("json output should be valid array");
    assert_eq!(rows.len(), 54);
}

#[test]
fn keygen_command_emits_hex_keypair() {
    let out = Command::new(proofmark_bin())
        .arg("keygen")
        .output()
        .expect("proofmark keygen should run");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let sk = stdout
        .lines()
        .find_map(|l| l.strip_prefix("secret_key_hex="))
        .expect("secret_key_hex line missing");
    let pk = stdout
        .lines()
        .find_map(|l| l.strip_prefix("public_key_hex="))
        .expect("public_key_hex line missing");
    assert_eq!(sk.len(), 64);
    assert_eq!(pk.len(), 64);
    assert!(sk.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(pk.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn verify_command_exit_codes_when_lean_built() {
    let root = repo_root();
    let lean_bin = root.join("lean/.lake/build/bin/proofmark-verify");
    if !lean_bin.exists() {
        return;
    }

    let c07 = root.join("fixtures/canary/c07_fma_neg_var_rsqrt_nan.ptx");
    let c07_out = Command::new(proofmark_bin())
        .current_dir(&root)
        .args(["verify"])
        .arg(&c07)
        .output()
        .expect("verify on c07 should run");
    assert_eq!(c07_out.status.code(), Some(2));

    let rms = root.join("fixtures/flagship/01_rmsnorm_bi.ptx");
    let cert = root.join("artifacts/certs/rmsnorm_bi.proofmark.json");
    let ok_out = Command::new(proofmark_bin())
        .current_dir(&root)
        .args(["verify"])
        .arg(&rms)
        .arg("--cert")
        .arg(&cert)
        .output()
        .expect("verify on flagship rmsnorm should run");
    assert_eq!(
        ok_out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&ok_out.stderr)
    );

    let mut tampered: serde_json::Value =
        serde_json::from_slice(&fs::read(&cert).expect("read cert")).expect("parse cert");
    let cur_depth = tampered["payload"]["tree_depth"]
        .as_u64()
        .expect("tree_depth u64");
    tampered["payload"]["tree_depth"] = serde_json::json!(cur_depth + 1);
    let tampered_path =
        std::env::temp_dir().join(format!("proofmark_tampered_{}.json", std::process::id()));
    fs::write(
        &tampered_path,
        serde_json::to_vec(&tampered).expect("serialize tampered"),
    )
    .expect("write tampered cert");

    let tamper_out = Command::new(proofmark_bin())
        .current_dir(&root)
        .args(["verify"])
        .arg(&rms)
        .arg("--cert")
        .arg(&tampered_path)
        .output()
        .expect("verify on tampered cert should run");
    let _ = fs::remove_file(&tampered_path);
    assert_eq!(tamper_out.status.code(), Some(2));
}

#[test]
fn verify_works_from_temp_dir_with_env_verifier_binary() {
    let root = repo_root();
    let lean_bin = root.join("lean/.lake/build/bin/proofmark-verify");
    if !lean_bin.exists() {
        return;
    }

    let rms = root.join("fixtures/flagship/01_rmsnorm_bi.ptx");
    let cert = root.join("artifacts/certs/rmsnorm_bi.proofmark.json");
    let out = Command::new(proofmark_bin())
        .current_dir(std::env::temp_dir())
        .env("PROOFMARK_VERIFY_BIN", &lean_bin)
        .args(["verify"])
        .arg(&rms)
        .arg("--cert")
        .arg(&cert)
        .output()
        .expect("standalone verify with PROOFMARK_VERIFY_BIN should run");
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
