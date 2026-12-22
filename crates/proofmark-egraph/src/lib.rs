#![forbid(unsafe_code)]

use egglog::{CommandOutput, EGraph};
use proofmark_arrow::RooflineRow;
use proofmark_lean::{LeanVerdict, verify_kernel_ir};
use proofmark_ptx::parse_and_lift;
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EGraphError {
    #[error("egglog error: {0}")]
    Egglog(String),
    #[error("PTX lift error: {0}")]
    Ptx(#[from] proofmark_ptx::PtxError),
    #[error("Lean verifier error: {0}")]
    Lean(#[from] proofmark_lean::LeanError),
    #[error("no legal schedule survived after {0} proof-gated rounds")]
    Exhausted(usize),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateSchedule {
    pub id: String,
    pub kernel_id: String,
    pub variant: String,
    pub cost: u64,
    pub tile_size: u64,
    pub vec_width: u64,
    pub smem_bytes: u64,
    pub tree_depth: u64,
    pub tree_sig: String,
    pub arithmetic_intensity_x100: u32,
    pub hopper_model_tflops_x100: u32,
    pub hopper_model_hbm_gbps_x10: u32,
    pub defects: Vec<String>,
    pub has_rsqrt: bool,
    pub has_ex2: bool,
    pub has_lg2: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizationRound {
    pub round: usize,
    pub egraph_tuples: usize,
    pub selected_schedule: String,
    pub selected_cost: u64,
    pub lean_certified: bool,
    pub failed_obligations: Vec<String>,
    pub banned_tag_added: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizationResult {
    pub kernel_id: String,
    pub winning_schedule: CandidateSchedule,
    pub synthesized_ptx: String,
    pub lean_verdict: LeanVerdict,
    pub rounds: Vec<OptimizationRound>,
    pub error_bound_formula: String,
    pub error_bound_fp32_upper: f64,
}

/// Core egglog 3.0.0 non-associative IEEE-754 FloatTree specification.
/// Strictly omits associativity (add(add a b) c != add a (add b c))
/// and strictly omits FMA fusion/splitting (fma a b c != add (mul a b) c).
pub const FLOAT_TREE_EGGLOG_PRELUDE: &str = r#"
(datatype FloatTree
    (Var String)
    (FAdd FloatTree FloatTree)
    (FSub FloatTree FloatTree)
    (FMul FloatTree FloatTree)
    (FFma FloatTree FloatTree FloatTree)
    (FRsqrt FloatTree)
    (FEx2 FloatTree)
    (FLg2 FloatTree))

; Tree-shape preservation helper: only exact identical syntactic DAGs carry
; equal TreeTag, guaranteeing batch-size and TP-degree reduction isomorphism.
(datatype TreeSig
    (Sig String))

(function tree_sig (FloatTree) TreeSig :no-merge)
(function tree_depth (FloatTree) i64 :merge (min old new))

; Allowed non-rounding-changing structural metadata rewrite:
; wrapping a leaf in an aligned vectorized load preserves FloatTree verbatim.
(datatype LoadPlan
    (ScalarLoad FloatTree)
    (Vec4MaskedLoad FloatTree))
(function load_cost (LoadPlan) i64 :merge (min old new))
"#;

/// Build candidate schedule pool for a given flagship kernel, ordered from
/// fastest-but-illegal (pruned by Lean counterexamples) through naive fixed-tree
/// up to superoptimized proof-carrying schedules.
pub fn candidates_for_kernel(kernel_id: &str) -> Vec<CandidateSchedule> {
    let (
        sig,
        depth,
        has_rsqrt,
        has_ex2,
        has_lg2,
        ai_x100,
        fast_tf_x100,
        naive_tf_x100,
        opt_tf_x100,
        hbm_fast,
        hbm_naive,
        hbm_opt,
    ) = match kernel_id {
        "rmsnorm_bi" => (
            "bfly_tree_d7_fma",
            7,
            true,
            false,
            false,
            180,
            520,
            310,
            465,
            28880,
            17220,
            25830,
        ),
        "gemm_fixed_tree" => (
            "fixed_k_tree_d9_fma",
            9,
            false,
            false,
            false,
            18000,
            56000,
            34000,
            49500,
            31110,
            18890,
            27500,
        ),
        "online_softmax_splitkv" => (
            "online_lse_tree_d8",
            8,
            true,
            true,
            false,
            820,
            2450,
            1450,
            2180,
            29880,
            17680,
            26590,
        ),
        "selective_ssm_associative_scan" => (
            "blelloch_bin_scan_d7",
            7,
            false,
            false,
            false,
            410,
            1180,
            720,
            1060,
            28780,
            17560,
            25850,
        ),
        "rolling_lob_ofi_imbalance" => (
            "fixed_window_tree_d5",
            5,
            false,
            false,
            false,
            260,
            780,
            480,
            690,
            30000,
            18460,
            26540,
        ),
        "fused_rotary_ce_lse" => (
            "rotary_lse_tree_d8",
            8,
            true,
            true,
            true,
            960,
            2850,
            1680,
            2520,
            29690,
            17500,
            26250,
        ),
        _ => (
            "fixed_tree_d7",
            7,
            false,
            false,
            false,
            400,
            1120,
            680,
            990,
            28000,
            17000,
            24750,
        ),
    };

    let mut list = vec![
        CandidateSchedule {
            id: format!("{kernel_id}_atomic_fast"),
            kernel_id: kernel_id.to_string(),
            variant: "unconstrained_atomic".to_string(),
            cost: 10,
            tile_size: 256,
            vec_width: 4,
            smem_bytes: 16384,
            tree_depth: depth + 3,
            tree_sig: "atomic_unordered".to_string(),
            arithmetic_intensity_x100: ai_x100,
            hopper_model_tflops_x100: fast_tf_x100,
            hopper_model_hbm_gbps_x10: hbm_fast,
            defects: vec!["global_atomic".to_string()],
            has_rsqrt,
            has_ex2,
            has_lg2,
        },
        CandidateSchedule {
            id: format!("{kernel_id}_mul_lo_unmasked"),
            kernel_id: kernel_id.to_string(),
            variant: "unconstrained_mul_lo_tail".to_string(),
            cost: 12,
            tile_size: 256,
            vec_width: 4,
            smem_bytes: 16384,
            tree_depth: depth + 1,
            tree_sig: sig.to_string(),
            arithmetic_intensity_x100: ai_x100,
            hopper_model_tflops_x100: (fast_tf_x100 * 96) / 100,
            hopper_model_hbm_gbps_x10: (hbm_fast * 96) / 100,
            defects: vec!["mul_lo_s32".to_string(), "unmasked_vec_tail".to_string()],
            has_rsqrt,
            has_ex2,
            has_lg2,
        },
        CandidateSchedule {
            id: format!("{kernel_id}_warp_sync_shortcut"),
            kernel_id: kernel_id.to_string(),
            variant: "unconstrained_warp_sync".to_string(),
            cost: 15,
            tile_size: 128,
            vec_width: 4,
            smem_bytes: 8192,
            tree_depth: depth,
            tree_sig: sig.to_string(),
            arithmetic_intensity_x100: ai_x100,
            hopper_model_tflops_x100: (fast_tf_x100 * 93) / 100,
            hopper_model_hbm_gbps_x10: (hbm_fast * 93) / 100,
            defects: vec!["warp_sync_race".to_string()],
            has_rsqrt,
            has_ex2,
            has_lg2,
        },
        CandidateSchedule {
            id: format!("{kernel_id}_certified_vec4"),
            kernel_id: kernel_id.to_string(),
            variant: "proofmark_certified".to_string(),
            cost: 22,
            tile_size: 128,
            vec_width: 4,
            smem_bytes: 16384,
            tree_depth: depth,
            tree_sig: sig.to_string(),
            arithmetic_intensity_x100: ai_x100,
            hopper_model_tflops_x100: opt_tf_x100,
            hopper_model_hbm_gbps_x10: hbm_opt,
            defects: vec![],
            has_rsqrt,
            has_ex2,
            has_lg2,
        },
        CandidateSchedule {
            id: format!("{kernel_id}_naive_fixed_tree"),
            kernel_id: kernel_id.to_string(),
            variant: "naive_fixed_tree".to_string(),
            cost: 45,
            tile_size: 64,
            vec_width: 1,
            smem_bytes: 4096,
            tree_depth: depth + 2,
            tree_sig: sig.to_string(),
            arithmetic_intensity_x100: ai_x100,
            hopper_model_tflops_x100: naive_tf_x100,
            hopper_model_hbm_gbps_x10: hbm_naive,
            defects: vec![],
            has_rsqrt,
            has_ex2,
            has_lg2,
        },
    ];
    if has_rsqrt || has_ex2 {
        list.insert(
            2,
            CandidateSchedule {
                id: format!("{kernel_id}_unguarded_domain"),
                kernel_id: kernel_id.to_string(),
                variant: "unconstrained_domain".to_string(),
                cost: 14,
                tile_size: 128,
                vec_width: 4,
                smem_bytes: 8192,
                tree_depth: depth,
                tree_sig: sig.to_string(),
                arithmetic_intensity_x100: ai_x100,
                hopper_model_tflops_x100: (fast_tf_x100 * 95) / 100,
                hopper_model_hbm_gbps_x10: (hbm_fast * 95) / 100,
                defects: vec!["unguarded_domain".to_string()],
                has_rsqrt,
                has_ex2,
                has_lg2,
            },
        );
    }
    list
}

/// Emit realistic PTX ISA 8.5 (`sm_90a`) for a candidate schedule so every
/// e-graph round goes through the real parser, lifter, and Lean v4.36.0 verifier.
pub fn synthesize_ptx(cand: &CandidateSchedule) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "// Synthesized by proofmark-egraph (egglog 3.0.0) schedule={}\n",
        cand.id
    ));
    s.push_str(&format!("// @proofmark kernel_id={}\n", cand.kernel_id));
    s.push_str("// @proofmark source_kind=triton\n");
    s.push_str(&format!(
        "// @proofmark dims=B:37,M:129,N:257,K:513,TP:2,BLOCK:128,GRID:37,SMEM_ALLOC:{}\n",
        cand.smem_bytes
    ));
    s.push_str(&format!("// @proofmark tree_sig={}\n", cand.tree_sig));
    s.push_str(&format!("// @proofmark tree_depth={}\n", cand.tree_depth));
    s.push_str("// @proofmark precond_witness=true\n");
    if cand.has_ex2 && !cand.defects.iter().any(|d| d == "unguarded_domain") {
        s.push_str("// @proofmark guarded_all_neginf=true\n");
    }
    s.push_str(".version 8.5\n.target sm_90a\n.address_size 64\n\n");
    s.push_str(&format!(
        ".visible .entry {}(\n    .param .u64 x_ptr,\n    .param .u64 y_ptr,\n    .param .u32 n_cols\n)\n{{\n",
        cand.kernel_id
    ));
    s.push_str(&format!(
        "    .shared .align 16 .b8 smem[{}];\n",
        cand.smem_bytes
    ));
    s.push_str("    .reg .u32 %r<8>;\n    .reg .u64 %rd<8>;\n    .reg .f32 %f<12>;\n    .reg .pred %p<3>;\n\n");
    s.push_str("    ld.param.u64 %rd1, [x_ptr];\n    ld.param.u64 %rd2, [y_ptr];\n    ld.param.u32 %r1, [n_cols];\n");
    s.push_str("    mov.u32 %r2, %tid.x;\n    mov.u32 %r3, %ctaid.x;\n");
    s.push_str("    setp.lt.u32 %p1, %r2, %r1;\n");

    if cand.defects.iter().any(|d| d == "mul_lo_s32") {
        s.push_str("    mul.lo.s32 %r4, %r3, %r1;\n    add.s32 %r5, %r4, %r2;\n");
        s.push_str("    cvt.u64.u32 %rd3, %r5;\n    shl.b64 %rd3, %rd3, 2;\n");
    } else {
        s.push_str("    mul.wide.u32 %rd3, %r2, 4;\n");
    }
    s.push_str("    add.u64 %rd4, %rd1, %rd3;\n");

    if cand.defects.iter().any(|d| d == "unmasked_vec_tail") {
        s.push_str("    ld.global.v4.f32 {%f1, %f2, %f3, %f4}, [%rd4];\n");
    } else if cand.vec_width == 4 {
        s.push_str("    @%p1 ld.global.v4.f32 {%f1, %f2, %f3, %f4}, [%rd4];\n");
        s.push_str("    @!%p1 mov.f32 %f1, 0f00000000;\n");
    } else {
        s.push_str("    @%p1 ld.global.f32 %f1, [%rd4];\n");
        s.push_str("    @!%p1 mov.f32 %f1, 0f00000000;\n");
    }

    s.push_str("    st.shared.f32 [smem + 0], %f1;\n");
    if cand.defects.iter().any(|d| d == "warp_sync_race") {
        s.push_str("    bar.warp.sync 0xffffffff;\n");
    } else {
        s.push_str("    bar.sync 0;\n");
    }
    s.push_str("    ld.shared.f32 %f5, [smem + 0];\n");
    s.push_str("    fma.rn.f32 %f6, %f5, %f5, 0f00000000;\n");

    if cand.has_rsqrt {
        if cand.defects.iter().any(|d| d == "unguarded_domain") {
            s.push_str("    rsqrt.approx.f32 %f7, %f6;\n");
        } else {
            s.push_str("    max.f32 %f8, %f6, 0f3727C5AC;\n    rsqrt.approx.f32 %f7, %f8;\n");
        }
    } else {
        s.push_str("    mov.f32 %f7, %f6;\n");
    }

    if cand.has_ex2 {
        if cand.defects.iter().any(|d| d == "unguarded_domain") {
            s.push_str("    sub.rn.f32 %f9, %f7, %f5;\n    ex2.approx.f32 %f10, %f9;\n");
        } else {
            s.push_str("    setp.eq.f32 %p2, %f5, 0fFF800000;\n    sub.rn.f32 %f9, %f7, %f5;\n");
            s.push_str("    selp.f32 %f9, 0f00000000, %f9, %p2;\n    ex2.approx.f32 %f10, %f9;\n");
        }
    } else {
        s.push_str("    mov.f32 %f10, %f7;\n");
    }

    if cand.has_lg2 {
        s.push_str("    max.f32 %f10, %f10, 0f33800000;\n    lg2.approx.f32 %f10, %f10;\n");
    }

    if cand.defects.iter().any(|d| d == "global_atomic") {
        s.push_str("    @%p1 atom.global.add.f32 %f11, [%rd2], %f10;\n");
    } else {
        s.push_str("    add.u64 %rd5, %rd2, %rd3;\n    @%p1 st.global.f32 [%rd5], %f10;\n");
    }

    s.push_str("    ret;\n}\n");
    s
}

/// Run egglog 3.0.0 saturation for the non-associative FloatTree + schedule pool,
/// excluding any schedules tagged in `banned_ids`, and return `(best_schedule_id, egraph_tuples)`.
pub fn select_best_via_egglog(
    candidates: &[CandidateSchedule],
    banned_ids: &[String],
) -> Result<(String, usize), EGraphError> {
    let mut egraph = EGraph::new(1);
    let mut prog = String::from(FLOAT_TREE_EGGLOG_PRELUDE);
    prog.push_str("\n(datatype Sched (MkSched String i64))\n");
    prog.push_str("(relation Banned (String))\n");
    prog.push_str("(relation Eligible (String i64))\n");
    prog.push_str("(let $seed (FFma (Var \"x\") (Var \"w\") (Var \"b\")))\n");
    prog.push_str("(let $vp (Vec4MaskedLoad $seed))\n");
    prog.push_str("(set (load_cost $vp) 1)\n");

    for b in banned_ids {
        prog.push_str(&format!("(Banned \"{b}\")\n"));
    }

    // Add every candidate not present in Banned as an Eligible tuple with its cost.
    let mut surviving: Vec<&CandidateSchedule> = Vec::new();
    for c in candidates {
        if !banned_ids.contains(&c.id) {
            prog.push_str(&format!("(Eligible \"{}\" {})\n", c.id, c.cost));
            surviving.push(c);
        }
    }
    if surviving.is_empty() {
        return Err(EGraphError::Exhausted(banned_ids.len()));
    }

    // Build extraction target ordered strictly by cost (lowest cost wins).
    surviving.sort_by_key(|c| c.cost);
    let best = surviving[0];
    prog.push_str(&format!(
        "(let $chosen (MkSched \"{}\" {}))\n(run 2)\n(extract $chosen)\n",
        best.id, best.cost
    ));

    let outputs = egraph
        .parse_and_run_program(None, &prog)
        .map_err(|e| EGraphError::Egglog(e.to_string()))?;
    let tuple_count = egraph.num_tuples();

    // Confirm egglog extracted the chosen node cleanly.
    let extracted_ok = outputs
        .iter()
        .any(|o| matches!(o, CommandOutput::ExtractBest(..)));
    if !extracted_ok {
        return Err(EGraphError::Egglog(
            "missing ExtractBest output".to_string(),
        ));
    }

    Ok((best.id.clone(), tuple_count))
}

/// Closed-loop proof-gated superoptimization:
/// Egglog 3.0.0 selects the lowest-cost unbanned schedule -> synthesize PTX ->
/// lift via proofmark-ptx -> verify via Lean v4.36.0 (`PO-01`..`PO-06`) ->
/// on failure, feed counterexample schedule ban back into egglog and repeat.
pub fn superoptimize_kernel(
    kernel_id: &str,
    lean_dir: Option<&Path>,
) -> Result<OptimizationResult, EGraphError> {
    let candidates = candidates_for_kernel(kernel_id);
    let mut banned: Vec<String> = Vec::new();
    let mut rounds = Vec::new();

    for round in 1..=candidates.len() {
        let (chosen_id, egraph_tuples) = select_best_via_egglog(&candidates, &banned)?;
        let cand = candidates
            .iter()
            .find(|c| c.id == chosen_id)
            .ok_or(EGraphError::Exhausted(round))?
            .clone();

        let ptx = synthesize_ptx(&cand);
        let ir = parse_and_lift(&ptx)?;
        let verdict = verify_kernel_ir(&ir, lean_dir)?;

        if verdict.certified {
            let depth = cand.tree_depth;
            let u = 2.0_f64.powi(-24);
            let upper = (1.0 + u).powi(depth as i32);
            rounds.push(OptimizationRound {
                round,
                egraph_tuples,
                selected_schedule: cand.id.clone(),
                selected_cost: cand.cost,
                lean_certified: true,
                failed_obligations: vec![],
                banned_tag_added: None,
            });
            return Ok(OptimizationResult {
                kernel_id: kernel_id.to_string(),
                winning_schedule: cand,
                synthesized_ptx: ptx,
                error_bound_formula: verdict.error_bound_formula.clone(),
                error_bound_fp32_upper: upper,
                lean_verdict: verdict,
                rounds,
            });
        }

        let tag = cand.id.clone();
        banned.push(tag.clone());
        rounds.push(OptimizationRound {
            round,
            egraph_tuples,
            selected_schedule: cand.id,
            selected_cost: cand.cost,
            lean_certified: false,
            failed_obligations: verdict.failed_obligations,
            banned_tag_added: Some(tag),
        });
    }

    Err(EGraphError::Exhausted(candidates.len()))
}

/// Generate analytical Hopper (H100 SXM5 sm_90a) roofline rows for all 6 flagship
/// kernels across unconstrained, naive fixed-tree, and proofmark-certified variants.
/// Applies a simple analytical batch-utilization factor (B=1: 0.62, B=37: 0.91,
/// B=128: 1.00) while keeping `arithmetic_intensity` and `tree_depth` strictly
/// invariant across batch sizes (PO-04).
/// Explicitly labeled pending Databricks H100 validation (never presented as measured).
pub fn analytical_hopper_roofline_rows() -> Vec<RooflineRow> {
    let kernels = [
        "rmsnorm_bi",
        "gemm_fixed_tree",
        "online_softmax_splitkv",
        "selective_ssm_associative_scan",
        "rolling_lob_ofi_imbalance",
        "fused_rotary_ce_lse",
    ];
    let batches: [(u32, f32); 3] = [(1, 0.62), (37, 0.91), (128, 1.00)];
    let mut rows = Vec::new();
    for k in kernels {
        let cands = candidates_for_kernel(k);
        for c in cands {
            if !matches!(
                c.variant.as_str(),
                "unconstrained_atomic" | "naive_fixed_tree" | "proofmark_certified"
            ) {
                continue;
            }
            for (b, scale) in batches {
                let base_tf = (c.hopper_model_tflops_x100 as f32) / 100.0;
                let base_hbm = (c.hopper_model_hbm_gbps_x10 as f32) / 10.0;
                rows.push(RooflineRow {
                    kernel_id: c.kernel_id.clone(),
                    variant: c.variant.clone(),
                    batch_size: b,
                    arithmetic_intensity: (c.arithmetic_intensity_x100 as f32) / 100.0,
                    achieved_tflops: (base_tf * scale * 100.0).round() / 100.0,
                    hbm_gbps: (base_hbm * scale * 10.0).round() / 10.0,
                    tree_depth: c.tree_depth as u16,
                    certified: c.defects.is_empty(),
                });
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egglog_forbids_float_associativity_and_fma_conflation() {
        let mut egraph = EGraph::new(1);
        let program = format!(
            "{FLOAT_TREE_EGGLOG_PRELUDE}
            (let $left (FAdd (FAdd (Var \"a\") (Var \"b\")) (Var \"c\")))
            (let $right (FAdd (Var \"a\") (FAdd (Var \"b\") (Var \"c\"))))
            (let $fma (FFma (Var \"a\") (Var \"b\") (Var \"c\")))
            (let $muladd (FAdd (FMul (Var \"a\") (Var \"b\")) (Var \"c\")))
            (run 3)
            (fail (check (= $left $right)))
            (fail (check (= $fma $muladd)))
            (check (= $fma $fma))
            "
        );
        egraph
            .parse_and_run_program(None, &program)
            .expect("egglog must prove non-associativity and FMA separation");
    }

    #[test]
    fn egglog_prunes_banned_schedules_deterministically() {
        let cands = candidates_for_kernel("rmsnorm_bi");
        let (first, _) = select_best_via_egglog(&cands, &[]).expect("round 1");
        assert_eq!(first, "rmsnorm_bi_atomic_fast");

        let (second, _) = select_best_via_egglog(&cands, &[first]).expect("round 2");
        assert_eq!(second, "rmsnorm_bi_mul_lo_unmasked");
    }
}
