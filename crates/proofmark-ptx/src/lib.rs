#![forbid(unsafe_code)]

pub mod ast;
pub mod lifter;
pub mod parser;

use thiserror::Error;

pub use ast::{
    BarrierKind, BarrierOp, DomainOp, FpFormat, KernelDims, KernelIR, LoopSummary, MemKind, MemOp,
    MemSpace, PtxModule, RawInst, ReductionSpec, SharedDecl, SourceKind,
};
pub use lifter::{lift_module, parse_and_lift, sha256_hex};
pub use parser::parse_ptx;

#[derive(Debug, Error)]
pub enum PtxError {
    #[error("PTX module contains no instructions")]
    EmptyModule,
    #[error("failed to serialize KernelIR: {0}")]
    Serialize(#[from] serde_json::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_zero_copy_triton_and_cuda_ptx() {
        let sample = "\
// @proofmark kernel_id=rmsnorm_inline
.version 8.5
.target sm_90a
.address_size 64
.visible .entry rmsnorm_bi(.param .u64 x_ptr, .param .u32 n_cols) {
    .shared .align 16 .b8 smem[4096];
    .reg .u32 %r<4>;
    .reg .u64 %rd<4>;
    .reg .f32 %f<4>;
    .reg .pred %p<2>;
    ld.param.u64 %rd1, [x_ptr];
    ld.param.u32 %r1, [n_cols];
    mov.u32 %r2, %tid.x;
    setp.lt.u32 %p1, %r2, %r1;
    mul.wide.u32 %rd2, %r2, 4;
    add.u64 %rd3, %rd1, %rd2;
    @%p1 ld.global.f32 %f1, [%rd3];
    st.shared.f32 [smem + 0], %f1;
    bar.sync 0;
    ld.shared.f32 %f2, [smem + 0];
    ret;
}";
        let module = parse_ptx(sample).expect("parse should succeed");
        assert_eq!(module.entry_name, "rmsnorm_bi");
        assert_eq!(module.target, "sm_90a");
        assert_eq!(module.address_size, 64);
        assert_eq!(module.shared_decls.len(), 1);
        assert_eq!(module.shared_decls[0].bytes, 4096);
        assert!(module.insts.len() >= 10);
    }

    #[test]
    fn lifts_canary_defects_accurately() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let canary_dir = manifest.join("../../fixtures/canary");
        if !canary_dir.exists() {
            return;
        }
        let read = |name: &str| std::fs::read_to_string(canary_dir.join(name)).expect("read");

        let ir1 = parse_and_lift(&read("c01_split_kv_tail_oob.ptx")).expect("lift c01");
        assert!(ir1.mem_ops.iter().any(|m| m.unmasked_vec_tail));

        let ir2 = parse_and_lift(&read("c02_mul_lo_s32_wrap.ptx")).expect("lift c02");
        assert!(ir2.mem_ops.iter().any(|m| m.uses_mul_lo_s32));

        let ir6 = parse_and_lift(&read("c06_divergent_bar_sync.ptx")).expect("lift c06");
        assert!(ir6.barriers.iter().any(|b| b.divergent));

        let ir7 = parse_and_lift(&read("c07_fma_neg_var_rsqrt_nan.ptx")).expect("lift c07");
        assert!(
            ir7.domain_ops
                .iter()
                .any(|d| d.fma_var_cancellation && !d.guarded_positive)
        );

        let ir10 = parse_and_lift(&read("c10_global_float_atomic.ptx")).expect("lift c10");
        assert!(ir10.reduction.has_global_float_atomic);

        let ir12 = parse_and_lift(&read("c12_shared_bank_oob.ptx")).expect("lift c12");
        assert!(ir12.mem_ops.iter().any(|m| m.shared_bank_oob));
    }

    #[test]
    fn rejects_empty_module() {
        assert!(matches!(
            parse_ptx("// empty\n"),
            Err(PtxError::EmptyModule)
        ));
    }
}
