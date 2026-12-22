#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::{Parser, Subcommand};
use proofmark_arrow::{build_roofline_batch, write_ipc_file};
use proofmark_cert::{
    CertificatePayload, PreconditionWitness, ProofCertificate, SCHEMA_VERSION,
    deterministic_dev_signing_key, generate_signing_key_hex, parse_signing_key_hex, sha256_hex,
    sign_certificate, verify_certificate,
};
use proofmark_egraph::{analytical_hopper_roofline_rows, superoptimize_kernel};
use proofmark_lean::{run_axiom_audit, verify_kernel_ir};
use proofmark_ptx::parse_and_lift;
use serde::Deserialize;

#[derive(Parser)]
#[command(
    name = "proofmark",
    version = "0.1.0",
    about = "Proof-gated non-associative e-graph GPU kernel superoptimizer"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Parse and lift a PTX file into canonical KernelIR JSON
    Parse { ptx: PathBuf },
    /// Verify a PTX kernel (and optional .proofmark.json certificate) against PO-01..PO-06
    Verify {
        ptx: PathBuf,
        #[arg(long)]
        cert: Option<PathBuf>,
        #[arg(long)]
        paranoid: bool,
        #[arg(long)]
        json: bool,
    },
    /// Run Lean verification and emit a signed RFC 8785 Ed25519 .proofmark.json certificate
    Certify {
        ptx: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        key_hex: Option<String>,
        #[arg(long, default_value = "sm_90a")]
        sm: String,
    },
    /// Run closed-loop egglog 3.0.0 + Lean v4.36.0 superoptimization for a flagship kernel
    Optimize {
        kernel_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Convict all 12 CanarySuite defective PTX kernels
    Canary {
        #[arg(long, default_value = "fixtures/canary")]
        dir: PathBuf,
    },
    /// Certify all 6 flagship PTX kernels and export certificates + Arrow roofline bundle
    Flagship {
        #[arg(long, default_value = "fixtures/flagship")]
        dir: PathBuf,
        #[arg(long, default_value = "artifacts/certs")]
        cert_dir: PathBuf,
        #[arg(long, default_value = "artifacts/roofline_analytical.arrow")]
        arrow_out: PathBuf,
        #[arg(long)]
        web_json: Option<PathBuf>,
    },
    /// Export proofmark.roofline_cert.v1 Arrow IPC table (analytical Hopper estimates)
    ExportRoofline {
        #[arg(long, default_value = "artifacts/roofline_analytical.arrow")]
        out: PathBuf,
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// Generate a fresh Ed25519 keypair (hex-encoded; do not commit private key)
    Keygen,
    /// Measure real local CPU latencies for parsing, e-graph saturation, and Lean verification
    BenchCpu {
        #[arg(long, default_value_t = 50)]
        iters: usize,
    },
}

#[derive(Deserialize)]
struct CanaryManifest {
    canaries: Vec<CanaryEntry>,
}

#[derive(Deserialize)]
struct CanaryEntry {
    file: String,
    expected_obligation: String,
    defect: String,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("FAIL: {err}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match cli.cmd {
        Command::Parse { ptx } => {
            let src = fs::read_to_string(&ptx)?;
            let ir = parse_and_lift(&src)?;
            println!("{}", serde_json::to_string_pretty(&ir)?);
            Ok(ExitCode::SUCCESS)
        }
        Command::Verify {
            ptx,
            cert,
            paranoid,
            json,
        } => {
            let src = fs::read_to_string(&ptx)?;
            let ir = parse_and_lift(&src)?;
            let verdict = verify_kernel_ir(&ir, None)?;
            if let Some(cert_path) = cert {
                let raw = fs::read_to_string(&cert_path)?;
                let bundle: ProofCertificate = serde_json::from_str(&raw)?;
                verify_certificate(&bundle, Some(src.as_bytes()))?;
            }
            if paranoid {
                let audit = run_axiom_audit(None)?;
                if !audit.axiom_audit_passed {
                    eprintln!("FAIL: axiom audit failed: {:?}", audit.error);
                    return Ok(ExitCode::from(2));
                }
                let witness = PreconditionWitness::canonical_non_divisible();
                if !witness.is_valid_non_vacuous() {
                    eprintln!("FAIL: canonical precondition witness check failed");
                    return Ok(ExitCode::from(2));
                }
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&verdict)?);
            } else {
                println!(
                    "kernel={} certified={} error_bound={} tree_sig={}",
                    verdict.kernel_id,
                    verdict.certified,
                    verdict.error_bound_formula,
                    verdict.tree_signature
                );
                for ob in &verdict.obligations {
                    println!(
                        "  [{}] {} - {}",
                        if ob.passed { "PASS" } else { "FAIL" },
                        ob.obligation,
                        ob.reason
                    );
                }
            }
            Ok(if verdict.certified {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            })
        }
        Command::Certify {
            ptx,
            out,
            key_hex,
            sm,
        } => {
            let src = fs::read_to_string(&ptx)?;
            let audit = run_axiom_audit(None)?;
            if !audit.axiom_audit_passed {
                return Err(format!("axiom audit failed: {:?}", audit.error).into());
            }
            let cert = build_and_sign_cert(&src, &sm, key_hex.as_deref(), &audit.axioms_seen)?;
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&out, serde_json::to_string_pretty(&cert)?)?;
            println!(
                "certified {} -> {} (jcs_sha256={})",
                cert.payload.kernel_id,
                out.display(),
                cert.payload_jcs_sha256
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Optimize { kernel_id, json } => {
            let res = superoptimize_kernel(&kernel_id, None)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "optimized {} -> {} (cost={}, rounds={}, bound={})",
                    res.kernel_id,
                    res.winning_schedule.id,
                    res.winning_schedule.cost,
                    res.rounds.len(),
                    res.error_bound_formula
                );
                for r in &res.rounds {
                    println!(
                        "  round {}: selected={} cost={} tuples={} certified={} failed={:?}",
                        r.round,
                        r.selected_schedule,
                        r.selected_cost,
                        r.egraph_tuples,
                        r.lean_certified,
                        r.failed_obligations
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Canary { dir } => {
            let manifest_raw = fs::read_to_string(dir.join("manifest.json"))?;
            let manifest: CanaryManifest = serde_json::from_str(&manifest_raw)?;
            let mut convicted = 0_usize;
            for c in &manifest.canaries {
                let ptx = fs::read_to_string(dir.join(&c.file))?;
                let ir = parse_and_lift(&ptx)?;
                let verdict = verify_kernel_ir(&ir, None)?;
                if verdict.certified {
                    eprintln!("FAIL: canary {} unexpectedly passed!", c.file);
                    return Ok(ExitCode::from(2));
                }
                if !verdict.failed_obligations.contains(&c.expected_obligation) {
                    eprintln!(
                        "FAIL: canary {} expected {} conviction, got {:?}",
                        c.file, c.expected_obligation, verdict.failed_obligations
                    );
                    return Ok(ExitCode::from(2));
                }
                convicted += 1;
                println!(
                    "[CONVICTED {}/{}] {} -> {} ({})",
                    convicted,
                    manifest.canaries.len(),
                    c.file,
                    c.expected_obligation,
                    c.defect
                );
            }
            println!(
                "CanarySuite PASSED: {}/{} defective kernels convicted",
                convicted,
                manifest.canaries.len()
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Flagship {
            dir,
            cert_dir,
            arrow_out,
            web_json,
        } => {
            let files = [
                "01_rmsnorm_bi.ptx",
                "02_gemm_fixed_tree.ptx",
                "03_online_softmax_splitkv.ptx",
                "04_selective_ssm_associative_scan.ptx",
                "05_rolling_lob_ofi_imbalance.ptx",
                "06_fused_rotary_ce_lse.ptx",
            ];
            fs::create_dir_all(&cert_dir)?;
            let audit = run_axiom_audit(None)?;
            if !audit.axiom_audit_passed {
                return Err(format!("axiom audit failed: {:?}", audit.error).into());
            }
            let mut certs = Vec::new();
            for f in files {
                let ptx_path = dir.join(f);
                let src = fs::read_to_string(&ptx_path)?;
                let cert = build_and_sign_cert(&src, "sm_90a", None, &audit.axioms_seen)?;
                let out_path = cert_dir.join(format!("{}.proofmark.json", cert.payload.kernel_id));
                fs::write(&out_path, serde_json::to_string_pretty(&cert)?)?;
                verify_certificate(&cert, Some(src.as_bytes()))?;
                println!(
                    "[CERTIFIED] {} -> {} (sig={}...)",
                    cert.payload.kernel_id,
                    out_path.display(),
                    &cert.signature_hex[..16]
                );
                certs.push(cert);
            }
            let rows = analytical_hopper_roofline_rows();
            let batch = build_roofline_batch(
                &rows,
                "analytical_hopper_model_pending_databricks_validation",
            )?;
            write_ipc_file(&batch, &arrow_out)?;
            if let Some(web_path) = web_json {
                export_web_bundle(&web_path, &certs, &rows, &audit.axioms_seen)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::ExportRoofline { out, json } => {
            let rows = analytical_hopper_roofline_rows();
            let batch = build_roofline_batch(
                &rows,
                "analytical_hopper_model_pending_databricks_validation",
            )?;
            write_ipc_file(&batch, &out)?;
            if let Some(json_path) = json {
                if let Some(parent) = json_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&json_path, serde_json::to_string_pretty(&rows)?)?;
            }
            println!("exported {} roofline rows -> {}", rows.len(), out.display());
            Ok(ExitCode::SUCCESS)
        }
        Command::Keygen => {
            let (sk, pk) = generate_signing_key_hex()?;
            println!("secret_key_hex={sk}");
            println!("public_key_hex={pk}");
            Ok(ExitCode::SUCCESS)
        }
        Command::BenchCpu { iters } => {
            let ptx = fs::read_to_string(Path::new("fixtures/flagship/01_rmsnorm_bi.ptx"))?;
            let t0 = Instant::now();
            for _ in 0..iters {
                let _ = parse_and_lift(&ptx)?;
            }
            let parse_us = t0.elapsed().as_micros() as f64 / iters as f64;

            let cands = proofmark_egraph::candidates_for_kernel("rmsnorm_bi");
            let t1 = Instant::now();
            for _ in 0..iters.min(20) {
                let _ = proofmark_egraph::select_best_via_egglog(&cands, &[])?;
            }
            let egg_ms = t1.elapsed().as_secs_f64() * 1000.0 / iters.min(20) as f64;

            let ir = parse_and_lift(&ptx)?;
            let t2 = Instant::now();
            let verdict = verify_kernel_ir(&ir, None)?;
            let lean_ms = t2.elapsed().as_secs_f64() * 1000.0;

            println!("measured_on=local_cpu_no_nvidia_gpu");
            println!("ptx_parse_lift_us={parse_us:.2}");
            println!("egglog_select_ms={egg_ms:.2}");
            println!("lean_verify_single_ms={lean_ms:.2}");
            println!("lean_certified={}", verdict.certified);
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn build_and_sign_cert(
    ptx_src: &str,
    sm_target: &str,
    key_hex: Option<&str>,
    axioms_used: &[String],
) -> Result<ProofCertificate, Box<dyn std::error::Error>> {
    let ir = parse_and_lift(ptx_src)?;
    let verdict = verify_kernel_ir(&ir, None)?;
    if !verdict.certified {
        return Err(format!(
            "cannot certify {}: failed {:?}",
            verdict.kernel_id, verdict.failed_obligations
        )
        .into());
    }
    let witness = PreconditionWitness {
        b: ir.dims.b,
        m: ir.dims.m,
        n: ir.dims.n,
        k: ir.dims.k,
        tp_degree: ir.dims.tp_degree,
        block_dim_x: ir.dims.block_dim_x,
    };
    let witness_hash = witness.digest_hex()?;
    let theorem_digest = sha256_hex(serde_json::to_string(&verdict)?.as_bytes());
    let payload = CertificatePayload {
        schema: SCHEMA_VERSION.to_string(),
        kernel_id: verdict.kernel_id,
        source_hash: sha256_hex(ptx_src.as_bytes()),
        ptx_sha256: sha256_hex(ptx_src.as_bytes()),
        sm_target: sm_target.to_string(),
        lean_theorem_digest: theorem_digest,
        precondition_witness: witness,
        precondition_witness_hash: witness_hash,
        tree_signature: verdict.tree_signature,
        tree_depth: verdict.tree_depth,
        fp_format: ir.reduction.fp_format.as_str().to_string(),
        error_bound_formula: verdict.error_bound_formula,
        obligations_passed: verdict
            .obligations
            .iter()
            .filter(|o| o.passed)
            .map(|o| o.obligation.clone())
            .collect(),
        axioms_used: axioms_used.to_vec(),
    };
    let sk = match key_hex {
        Some(h) => parse_signing_key_hex(h)?,
        None => deterministic_dev_signing_key("proofmark-v0.1.0-release-key"),
    };
    Ok(sign_certificate(payload, &sk)?)
}

fn export_web_bundle(
    path: &Path,
    certs: &[ProofCertificate],
    roofline: &[proofmark_arrow::RooflineRow],
    axioms: &[String],
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bundle = serde_json::json!({
        "schema": "proofmark.web_bundle.v1",
        "data_origin": "analytical_hopper_model_pending_databricks_validation",
        "axioms_audited": axioms,
        "certificates": certs,
        "roofline": roofline,
    });
    fs::write(path, serde_json::to_string_pretty(&bundle)?)?;
    Ok(())
}
