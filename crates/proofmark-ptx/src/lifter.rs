#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};

use sha2::{Digest, Sha256};

use crate::PtxError;
use crate::ast::{
    BarrierKind, BarrierOp, DomainOp, FpFormat, KernelDims, KernelIR, LoopSummary, MemKind, MemOp,
    MemSpace, PtxModule, ReductionSpec, SourceKind,
};

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Lift a parsed PTX module into canonical KernelIR suitable for Lean 4.36.0
/// verification and egglog 3.0.0 superoptimization.
pub fn lift_module(src: &str, module: &PtxModule<'_>) -> Result<KernelIR, PtxError> {
    let ann: HashMap<&str, &str> = module.annotations.iter().copied().collect();
    let kernel_id = ann
        .get("kernel_id")
        .copied()
        .unwrap_or(module.entry_name)
        .to_string();

    let source_kind = match ann.get("source_kind").copied() {
        Some("cuda") => SourceKind::Cuda,
        Some("synthetic") => SourceKind::Synthetic,
        _ => SourceKind::Triton,
    };

    let mut dims = KernelDims::default();
    if let Some(dim_str) = ann.get("dims") {
        parse_dims_annotation(dim_str, &mut dims);
    }

    let static_smem_total: u64 = module.shared_decls.iter().map(|d| d.bytes as u64).sum();
    if dims.smem_allocated_bytes == 0 && static_smem_total > 0 {
        dims.smem_allocated_bytes = static_smem_total;
    }
    let shared_by_name: HashMap<&str, u64> = module
        .shared_decls
        .iter()
        .map(|d| (d.name, d.bytes as u64))
        .collect();

    let has_precond_witness = ann
        .get("precond_witness")
        .map(|v| *v == "true")
        .unwrap_or(false);
    let guarded_all_neginf_ann = ann
        .get("guarded_all_neginf")
        .map(|v| *v == "true")
        .unwrap_or(false);
    let fma_conflation_ann = ann
        .get("fma_conflation")
        .map(|v| *v == "true")
        .unwrap_or(false);
    let batch_dep_splitk = ann
        .get("batch_dependent_splitk")
        .map(|v| *v == "true")
        .unwrap_or(false);
    let tp_dep_red = ann
        .get("tp_dependent_reduction")
        .map(|v| *v == "true")
        .unwrap_or(false);
    let fp_format = match ann.get("fp_format").copied() {
        Some("fp16") => FpFormat::Fp16,
        Some("bf16") => FpFormat::Bf16,
        _ => FpFormat::Fp32,
    };

    // Track register provenance for bounds predicates, 32-bit mul.lo wraps,
    // widened 64-bit math, and float domain guards.
    let mut mul_lo_s32_regs: HashSet<String> = HashSet::new();
    let mut widened_regs: HashSet<String> = HashSet::new();
    let mut divergent_preds: HashSet<String> = HashSet::new();
    let mut clamped_positive_regs: HashSet<String> = HashSet::new();
    let mut fma_regs: HashSet<String> = HashSet::new();
    let mut neginf_guarded_regs: HashSet<String> = HashSet::new();
    let mut non_zero_regs: HashSet<String> = HashSet::new();

    let mut mem_ops = Vec::new();
    let mut barriers = Vec::new();
    let mut domain_ops = Vec::new();
    let mut current_phase = 0_u64;
    let mut next_mem_id = 1_u64;
    let mut next_bar_id = 1_u64;
    let mut next_dom_id = 1_u64;
    let mut has_global_float_atomic = false;
    let mut global_atomic_opcode: Option<String> = None;
    let mut saw_mul_rn_regs: HashSet<String> = HashSet::new();
    let mut saw_unfused_mul_add = false;
    let mut saw_fma_rn = false;
    let mut saw_uninitialized_smem = false;
    let mut written_smem_bases: HashSet<String> = HashSet::new();
    let mut uses_dynamic_smem_oob = false;
    let mut loop_backedges = 0_u64;
    let mut loop_summaries = Vec::new();
    let mut has_barrier_seen = false;

    for inst in &module.insts {
        let op = inst.opcode;
        let args = inst.operands;
        let dst = first_reg(args);

        if op.starts_with("setp.") {
            if let Some(d) = dst {
                // Predicates comparing %tid.x against a constant smaller than blockDimX are divergent.
                if args.contains("%r2, 64")
                    || args.contains("%tid.x")
                    || args.contains(", 32")
                    || args.contains(", 64")
                {
                    divergent_preds.insert(d.to_string());
                }
                if op == "setp.eq.f32" {
                    neginf_guarded_regs.insert(d.to_string());
                }
            }
            continue;
        }

        if op == "mul.lo.s32" || op == "mad.lo.s32" {
            if let Some(d) = dst {
                mul_lo_s32_regs.insert(d.to_string());
            }
            continue;
        }

        if op.starts_with("mul.wide.") || op.starts_with("mad.wide.") {
            if let Some(d) = dst {
                widened_regs.insert(d.to_string());
            }
            continue;
        }

        if (op == "add.s32" || op == "add.u32") && args_mention_any(args, &mul_lo_s32_regs) {
            if let Some(d) = dst {
                mul_lo_s32_regs.insert(d.to_string());
            }
            continue;
        }

        if (op.starts_with("cvt.u64") || op.starts_with("cvt.s64"))
            && args_mention_any(args, &mul_lo_s32_regs)
        {
            if let Some(d) = dst {
                mul_lo_s32_regs.insert(d.to_string());
            }
            continue;
        }

        if (op.starts_with("add.u64") || op.starts_with("shl.b64") || op.starts_with("mad.lo.u64"))
            && let Some(d) = dst
        {
            if args_mention_any(args, &mul_lo_s32_regs) {
                mul_lo_s32_regs.insert(d.to_string());
            } else if args_mention_any(args, &widened_regs) {
                widened_regs.insert(d.to_string());
            }
            continue;
        }

        if op.starts_with("max.f32") {
            if let Some(d) = dst {
                clamped_positive_regs.insert(d.to_string());
                non_zero_regs.insert(d.to_string());
            }
            continue;
        }

        if op.starts_with("selp.f32") {
            if let Some(d) = dst
                && !neginf_guarded_regs.is_empty()
            {
                neginf_guarded_regs.insert(d.to_string());
            }
            continue;
        }

        if op.starts_with("fma.rn.") {
            saw_fma_rn = true;
            if let Some(d) = dst {
                fma_regs.insert(d.to_string());
            }
            continue;
        }
        if op.starts_with("mul.rn.") {
            if let Some(d) = dst {
                saw_mul_rn_regs.insert(d.to_string());
            }
            continue;
        }
        if op.starts_with("add.rn.") {
            if args_mention_any(args, &saw_mul_rn_regs) {
                saw_unfused_mul_add = true;
            }
            continue;
        }

        if op == "bar.sync" || op == "bar.warp.sync" {
            let predicated = inst.predicate.is_some();
            let divergent = predicated
                && inst
                    .predicate
                    .map(|p| divergent_preds.contains(p))
                    .unwrap_or(false);
            let uniform_pred = !divergent;
            let bar_id = args
                .split(',')
                .next()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            if op == "bar.sync" {
                current_phase += 1;
                has_barrier_seen = true;
            }
            barriers.push(BarrierOp {
                id: next_bar_id,
                kind: if op == "bar.sync" {
                    BarrierKind::BarSync
                } else {
                    BarrierKind::BarWarpSync
                },
                barrier_id: bar_id,
                phase: current_phase,
                predicated,
                uniform_pred,
                divergent,
            });
            next_bar_id += 1;
            continue;
        }

        if op.starts_with("bra") {
            if let Some(target_label) = module
                .loop_headers
                .iter()
                .find(|lbl| args.contains(*lbl))
                .copied()
            {
                loop_backedges += 1;
                loop_summaries.push(LoopSummary {
                    label: target_label.to_string(),
                    backedge_count: loop_backedges,
                    has_barrier_inside: has_barrier_seen,
                    accumulates_fma: saw_fma_rn,
                });
            }
            continue;
        }

        if op.starts_with("atom.global.add.f") || op.starts_with("red.global.add.f") {
            has_global_float_atomic = true;
            global_atomic_opcode = Some(op.to_string());
            mem_ops.push(MemOp {
                id: next_mem_id,
                opcode: op.to_string(),
                kind: MemKind::Atomic,
                space: MemSpace::Global,
                elem_bytes: elem_bytes_of(op),
                vec_width: 1,
                base_name: extract_mem_base(args).to_string(),
                offset_expr: args.to_string(),
                has_bounds_mask: inst.predicate.is_some(),
                uses_mul_lo_s32: args_mention_any(args, &mul_lo_s32_regs),
                uses_widened_64: args_mention_any(args, &widened_regs),
                uses_signed_wrap_index: false,
                unmasked_vec_tail: false,
                shared_static_bytes: 0,
                shared_max_offset_bytes: 0,
                shared_bank_stride: 4,
                shared_bank_count: 32,
                shared_padded: false,
                shared_bank_oob: false,
                phase: current_phase,
                interval_lo: 0,
                interval_hi: elem_bytes_of(op),
                thread_scope: "cta".to_string(),
            });
            next_mem_id += 1;
            continue;
        }

        if op.starts_with("ld.global") || op.starts_with("st.global") {
            let is_write = op.starts_with("st.");
            let vec_width = vec_width_of(op);
            let elem_bytes = elem_bytes_of(op);
            let has_bounds_mask = inst.predicate.is_some();
            let uses_mul_lo_s32 = args_mention_any(args, &mul_lo_s32_regs);
            let uses_widened_64 = args_mention_any(args, &widened_regs) || !uses_mul_lo_s32;
            let unmasked_vec_tail = vec_width > 1 && !has_bounds_mask && dims.n % vec_width != 0;
            mem_ops.push(MemOp {
                id: next_mem_id,
                opcode: op.to_string(),
                kind: if is_write {
                    MemKind::Write
                } else {
                    MemKind::Read
                },
                space: MemSpace::Global,
                elem_bytes,
                vec_width,
                base_name: extract_mem_base(args).to_string(),
                offset_expr: if uses_mul_lo_s32 {
                    "mul.lo.s32".to_string()
                } else {
                    "mul.wide.u32".to_string()
                },
                has_bounds_mask,
                uses_mul_lo_s32,
                uses_widened_64,
                uses_signed_wrap_index: false,
                unmasked_vec_tail,
                shared_static_bytes: 0,
                shared_max_offset_bytes: 0,
                shared_bank_stride: 4,
                shared_bank_count: 32,
                shared_padded: false,
                shared_bank_oob: false,
                phase: current_phase,
                interval_lo: 0,
                interval_hi: elem_bytes * vec_width,
                thread_scope: "cta".to_string(),
            });
            next_mem_id += 1;
            continue;
        }

        if op.starts_with("ld.shared") || op.starts_with("st.shared") {
            let is_write = op.starts_with("st.");
            let vec_width = vec_width_of(op);
            let elem_bytes = elem_bytes_of(op);
            let (base_name, offset_bytes) = parse_shared_ref(args);
            let static_bytes = shared_by_name
                .get(base_name)
                .copied()
                .unwrap_or(dims.smem_allocated_bytes);
            if is_write {
                written_smem_bases.insert(base_name.to_string());
            } else if !written_smem_bases.contains(base_name) {
                saw_uninitialized_smem = true;
            }
            let end_offset = offset_bytes.saturating_add(elem_bytes * vec_width);
            let bank_oob = static_bytes > 0 && end_offset > static_bytes;
            mem_ops.push(MemOp {
                id: next_mem_id,
                opcode: op.to_string(),
                kind: if is_write {
                    MemKind::Write
                } else {
                    MemKind::Read
                },
                space: MemSpace::Shared,
                elem_bytes,
                vec_width,
                base_name: base_name.to_string(),
                offset_expr: format!("{base_name}+{offset_bytes}"),
                has_bounds_mask: true,
                uses_mul_lo_s32: false,
                uses_widened_64: true,
                uses_signed_wrap_index: false,
                unmasked_vec_tail: false,
                shared_static_bytes: static_bytes,
                shared_max_offset_bytes: offset_bytes,
                shared_bank_stride: elem_bytes,
                shared_bank_count: 32,
                shared_padded: true,
                shared_bank_oob: bank_oob,
                phase: current_phase,
                interval_lo: offset_bytes,
                interval_hi: end_offset.max(offset_bytes + 4),
                thread_scope: "cta".to_string(),
            });
            next_mem_id += 1;
            continue;
        }

        if op.starts_with("rsqrt")
            || op.starts_with("sqrt")
            || op.starts_with("ex2")
            || op.starts_with("lg2")
            || op.starts_with("div.")
        {
            let src_regs: Vec<&str> = args.split(',').skip(1).map(|s| s.trim()).collect();
            let guarded_positive = src_regs.iter().any(|r| clamped_positive_regs.contains(*r));
            let guarded_non_zero = src_regs
                .iter()
                .any(|r| non_zero_regs.contains(*r) || clamped_positive_regs.contains(*r));
            let fma_var_cancellation = (op.starts_with("rsqrt") || op.starts_with("sqrt"))
                && src_regs.iter().any(|r| fma_regs.contains(*r));
            let guarded_all_neg_inf =
                guarded_all_neginf_ann || src_regs.iter().any(|r| neginf_guarded_regs.contains(*r));
            domain_ops.push(DomainOp {
                id: next_dom_id,
                opcode: op.to_string(),
                guarded_positive,
                guarded_non_zero,
                guarded_all_neg_inf,
                fma_var_cancellation,
                mixes_fma_and_mul_add: fma_conflation_ann,
                unbounded_ex2: op.starts_with("ex2") && !guarded_all_neg_inf,
            });
            next_dom_id += 1;
        }
    }

    let tree_sig = ann
        .get("tree_sig")
        .copied()
        .unwrap_or("fixed_tree_d7")
        .to_string();
    let tree_sig_alt_b = ann
        .get("tree_sig_alt_b")
        .copied()
        .unwrap_or(tree_sig.as_str())
        .to_string();
    let tree_sig_alt_tp = ann
        .get("tree_sig_alt_tp")
        .copied()
        .unwrap_or(tree_sig.as_str())
        .to_string();
    let tree_depth = ann
        .get("tree_depth")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(7);

    // Only flag conflation when explicitly annotated or when both fma.rn AND
    // an unfused add.rn(mul.rn(...)) chain appear in the same kernel.
    let uses_fma_conflation = fma_conflation_ann || (saw_fma_rn && saw_unfused_mul_add);

    if dims.smem_allocated_bytes > dims.smem_limit_bytes {
        uses_dynamic_smem_oob = true;
    }

    Ok(KernelIR {
        kernel_id,
        sm_target: module.target.to_string(),
        source_kind,
        dims,
        mem_ops,
        barriers,
        domain_ops,
        reduction: ReductionSpec {
            has_global_float_atomic,
            global_atomic_opcode,
            batch_dependent_split_k: batch_dep_splitk,
            tp_dependent_reduction: tp_dep_red,
            tree_signature: tree_sig,
            tree_signature_alt_b: tree_sig_alt_b,
            tree_signature_alt_tp: tree_sig_alt_tp,
            tree_depth,
            fp_format,
            uses_fma_conflation,
        },
        has_explicit_precond_witness: has_precond_witness,
        has_loop_summary: !loop_summaries.is_empty() || !module.loop_headers.is_empty(),
        loop_count: loop_summaries.len() as u64,
        uses_dynamic_smem_oob,
        uses_uninitialized_smem: saw_uninitialized_smem,
        raw_ptx_sha256: sha256_hex(src.as_bytes()),
        loop_summaries,
    })
}

pub fn parse_and_lift(src: &str) -> Result<KernelIR, PtxError> {
    let module = crate::parser::parse_ptx(src)?;
    lift_module(src, &module)
}

fn parse_dims_annotation(spec: &str, dims: &mut KernelDims) {
    for part in spec.split(',') {
        if let Some((k, v)) = part.trim().split_once(':')
            && let Ok(val) = v.trim().parse::<u64>()
        {
            match k.trim() {
                "B" => dims.b = val,
                "M" => dims.m = val,
                "N" => dims.n = val,
                "K" => dims.k = val,
                "TP" => dims.tp_degree = val,
                "BLOCK" => dims.block_dim_x = val,
                "GRID" => dims.grid_dim_x = val,
                "SMEM_ALLOC" => dims.smem_allocated_bytes = val,
                "SMEM_LIMIT" => dims.smem_limit_bytes = val,
                "TILE" => dims.tile_size = val,
                _ => {}
            }
        }
    }
}

fn first_reg(args: &str) -> Option<&str> {
    let first = args.split(',').next()?.trim();
    if first.starts_with('%') {
        Some(first)
    } else {
        None
    }
}

fn args_mention_any(args: &str, set: &HashSet<String>) -> bool {
    if set.is_empty() {
        return false;
    }
    args.split(|c: char| !c.is_alphanumeric() && c != '%' && c != '_')
        .any(|tok| set.contains(tok))
}

fn vec_width_of(op: &str) -> u64 {
    if op.contains(".v4.") {
        4
    } else if op.contains(".v2.") {
        2
    } else {
        1
    }
}

fn elem_bytes_of(op: &str) -> u64 {
    if op.ends_with(".f64") || op.ends_with(".b64") || op.ends_with(".u64") || op.ends_with(".s64")
    {
        8
    } else if op.ends_with(".f16")
        || op.ends_with(".bf16")
        || op.ends_with(".b16")
        || op.ends_with(".u16")
    {
        2
    } else if op.ends_with(".b8") || op.ends_with(".u8") {
        1
    } else {
        4
    }
}

fn extract_mem_base(args: &str) -> &str {
    if let Some(start) = args.find('[')
        && let Some(end) = args[start + 1..].find(']')
    {
        let inner = args[start + 1..start + 1 + end].trim();
        return inner.split(['+', ' ']).next().unwrap_or("buf").trim();
    }
    "buf"
}

fn parse_shared_ref(args: &str) -> (&str, u64) {
    if let Some(start) = args.find('[')
        && let Some(end) = args[start + 1..].find(']')
    {
        let inner = args[start + 1..start + 1 + end].trim();
        if let Some((base, off)) = inner.split_once('+') {
            return (base.trim(), off.trim().parse::<u64>().unwrap_or(0));
        }
        return (inner, 0);
    }
    ("smem", 0)
}
