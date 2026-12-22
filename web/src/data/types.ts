export interface RooflineRow {
  kernel_id: string;
  variant: string;
  batch_size: number;
  arithmetic_intensity: number;
  achieved_tflops: number;
  hbm_gbps: number;
  tree_depth: number;
  certified: boolean;
}

export interface PreconditionWitness {
  b: number;
  m: number;
  n: number;
  k: number;
  tp_degree: number;
  block_dim_x: number;
}

export interface CertificatePayload {
  schema: string;
  kernel_id: string;
  source_hash: string;
  ptx_sha256: string;
  sm_target: string;
  lean_theorem_digest: string;
  precondition_witness: PreconditionWitness;
  precondition_witness_hash: string;
  tree_signature: string;
  tree_depth: number;
  fp_format: string;
  error_bound_formula: string;
  obligations_passed: string[];
  axioms_used: string[];
}

export interface ProofCertificate {
  payload: CertificatePayload;
  payload_jcs_sha256: string;
  public_key_hex: string;
  signature_hex: string;
}

export interface WebBundle {
  schema: string;
  data_origin: string;
  axioms_audited: string[];
  certificates: ProofCertificate[];
  roofline: RooflineRow[];
}

export interface CanaryRow {
  file: string;
  obligation: string;
  defect: string;
  status: "CONVICTED";
}

export interface OptimizationRound {
  round: number;
  egraph_tuples: number;
  selected_schedule: string;
  selected_cost: number;
  lean_certified: boolean;
  failed_obligations: string[];
  banned_tag_added: string | null;
}

export interface OptimizationTrace {
  kernel_id: string;
  winning_schedule: {
    id: string;
    variant: string;
    cost: number;
    tile_size: number;
    vec_width: number;
    smem_bytes: number;
    tree_depth: number;
    tree_sig: string;
  };
  error_bound_formula: string;
  error_bound_fp32_upper: number;
  rounds: OptimizationRound[];
}

export const CANARY_SUITE: CanaryRow[] = [
  { file: "c01_split_kv_tail_oob.ptx", obligation: "PO-01", defect: "Unmasked vec4 Split-KV tail load OOB (N=257)", status: "CONVICTED" },
  { file: "c02_mul_lo_s32_wrap.ptx", obligation: "PO-01", defect: "32-bit mul.lo.s32 signed index wrap at M=46341", status: "CONVICTED" },
  { file: "c03_unmasked_tail_block.ptx", obligation: "PO-01", defect: "Unmasked tail block global load/store", status: "CONVICTED" },
  { file: "c04_raw_smem_race.ptx", obligation: "PO-02", defect: "Intra-CTA shared-memory RAW race (missing bar.sync)", status: "CONVICTED" },
  { file: "c05_warpsync_cross_warp_race.ptx", obligation: "PO-02", defect: "bar.warp.sync used for cross-warp shared memory", status: "CONVICTED" },
  { file: "c06_divergent_bar_sync.ptx", obligation: "PO-02", defect: "Predicated thread-divergent bar.sync deadlock", status: "CONVICTED" },
  { file: "c07_fma_neg_var_rsqrt_nan.ptx", obligation: "PO-03", defect: "Negative FMA variance cancellation into rsqrt -> NaN", status: "CONVICTED" },
  { file: "c08_softmax_all_neginf_nan.ptx", obligation: "PO-03", defect: "All-(-inf) leading-tile online softmax NaN", status: "CONVICTED" },
  { file: "c09_fma_mul_add_conflation.ptx", obligation: "PO-03", defect: "Illegal fma.rn vs mul.rn+add.rn conflation", status: "CONVICTED" },
  { file: "c10_global_float_atomic.ptx", obligation: "PO-04", defect: "Global float atomic breaks reduction determinism", status: "CONVICTED" },
  { file: "c11_batch_dependent_splitk.ptx", obligation: "PO-04", defect: "Batch-dependent Split-K tree divergence", status: "CONVICTED" },
  { file: "c12_shared_bank_oob.ptx", obligation: "PO-01", defect: "Shared-memory bank stride exceeds static smem[1024]", status: "CONVICTED" },
];
