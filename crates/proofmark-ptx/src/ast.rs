#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Triton,
    Cuda,
    Synthetic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemSpace {
    Global,
    Shared,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemKind {
    Read,
    Write,
    Atomic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarrierKind {
    #[serde(rename = "bar.sync")]
    BarSync,
    #[serde(rename = "bar.warp.sync")]
    BarWarpSync,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FpFormat {
    Fp32,
    Fp16,
    Bf16,
}

impl FpFormat {
    pub fn unit_roundoff_shift(self) -> u32 {
        match self {
            Self::Fp32 => 24,
            Self::Fp16 => 11,
            Self::Bf16 => 8,
        }
    }

    pub fn unit_roundoff_f64(self) -> f64 {
        2.0_f64.powi(-(self.unit_roundoff_shift() as i32))
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fp32 => "fp32",
            Self::Fp16 => "fp16",
            Self::Bf16 => "bf16",
        }
    }
}

/// Zero-copy parsed PTX statement borrowing directly from input source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawInst<'a> {
    pub line: usize,
    pub predicate: Option<&'a str>,
    pub negated_pred: bool,
    pub opcode: &'a str,
    pub operands: &'a str,
}

/// Zero-copy shared-memory declaration extracted from `.shared` directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedDecl<'a> {
    pub name: &'a str,
    pub bytes: usize,
    pub align: usize,
}

/// Zero-copy parsed PTX module.
#[derive(Debug, Clone)]
pub struct PtxModule<'a> {
    pub version: &'a str,
    pub target: &'a str,
    pub address_size: u32,
    pub entry_name: &'a str,
    pub shared_decls: Vec<SharedDecl<'a>>,
    pub params: Vec<&'a str>,
    pub annotations: Vec<(&'a str, &'a str)>,
    pub insts: Vec<RawInst<'a>>,
    pub loop_headers: Vec<&'a str>,
    pub ssa_defs: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelDims {
    pub b: u64,
    pub m: u64,
    pub n: u64,
    pub k: u64,
    pub tp_degree: u64,
    pub block_dim_x: u64,
    pub grid_dim_x: u64,
    pub smem_limit_bytes: u64,
    pub smem_allocated_bytes: u64,
    pub tile_size: u64,
}

impl Default for KernelDims {
    fn default() -> Self {
        Self {
            b: 37,
            m: 129,
            n: 257,
            k: 513,
            tp_degree: 2,
            block_dim_x: 128,
            grid_dim_x: 37,
            smem_limit_bytes: 233_472,
            smem_allocated_bytes: 0,
            tile_size: 128,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemOp {
    pub id: u64,
    pub opcode: String,
    pub kind: MemKind,
    pub space: MemSpace,
    pub elem_bytes: u64,
    pub vec_width: u64,
    pub base_name: String,
    pub offset_expr: String,
    pub has_bounds_mask: bool,
    pub uses_mul_lo_s32: bool,
    pub uses_widened_64: bool,
    pub uses_signed_wrap_index: bool,
    pub unmasked_vec_tail: bool,
    pub shared_static_bytes: u64,
    pub shared_max_offset_bytes: u64,
    pub shared_bank_stride: u64,
    pub shared_bank_count: u64,
    pub shared_padded: bool,
    pub shared_bank_oob: bool,
    pub phase: u64,
    pub interval_lo: u64,
    pub interval_hi: u64,
    pub thread_scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BarrierOp {
    pub id: u64,
    pub kind: BarrierKind,
    pub barrier_id: u64,
    pub phase: u64,
    pub predicated: bool,
    pub uniform_pred: bool,
    pub divergent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainOp {
    pub id: u64,
    pub opcode: String,
    pub guarded_positive: bool,
    pub guarded_non_zero: bool,
    pub guarded_all_neg_inf: bool,
    pub fma_var_cancellation: bool,
    pub mixes_fma_and_mul_add: bool,
    pub unbounded_ex2: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReductionSpec {
    pub has_global_float_atomic: bool,
    pub global_atomic_opcode: Option<String>,
    pub batch_dependent_split_k: bool,
    pub tp_dependent_reduction: bool,
    pub tree_signature: String,
    pub tree_signature_alt_b: String,
    pub tree_signature_alt_tp: String,
    pub tree_depth: u64,
    pub fp_format: FpFormat,
    pub uses_fma_conflation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopSummary {
    pub label: String,
    pub backedge_count: u64,
    pub has_barrier_inside: bool,
    pub accumulates_fma: bool,
}

/// Canonical KernelIR JSON consumed by Lean 4.36.0 `proofmark-verify` and egglog 3.0.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelIR {
    pub kernel_id: String,
    pub sm_target: String,
    pub source_kind: SourceKind,
    pub dims: KernelDims,
    pub mem_ops: Vec<MemOp>,
    pub barriers: Vec<BarrierOp>,
    pub domain_ops: Vec<DomainOp>,
    pub reduction: ReductionSpec,
    pub has_explicit_precond_witness: bool,
    pub has_loop_summary: bool,
    pub loop_count: u64,
    pub uses_dynamic_smem_oob: bool,
    pub uses_uninitialized_smem: bool,
    pub raw_ptx_sha256: String,
    pub loop_summaries: Vec<LoopSummary>,
}
