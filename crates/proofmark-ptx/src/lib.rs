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
        let ptx = include_str!("../../../fixtures/flagship/01_rmsnorm_bi.ptx");
        let module = parse_ptx(ptx).expect("parse should succeed");
        assert_eq!(module.entry_name, "rmsnorm_bi");
        assert_eq!(module.target, "sm_90a");
        assert_eq!(module.address_size, 64);
        assert_eq!(module.shared_decls.len(), 1);
        assert_eq!(module.shared_decls[0].bytes, 4096);
        assert!(module.insts.len() > 10);
    }

    #[test]
    fn lifts_canary_defects_accurately() {
        let c01 = include_str!("../../../fixtures/canary/c01_split_kv_tail_oob.ptx");
        let ir1 = parse_and_lift(c01).expect("lift c01");
        assert!(ir1.mem_ops.iter().any(|m| m.unmasked_vec_tail));

        let c02 = include_str!("../../../fixtures/canary/c02_mul_lo_s32_wrap.ptx");
        let ir2 = parse_and_lift(c02).expect("lift c02");
        assert!(ir2.mem_ops.iter().any(|m| m.uses_mul_lo_s32));

        let c06 = include_str!("../../../fixtures/canary/c06_divergent_bar_sync.ptx");
        let ir6 = parse_and_lift(c06).expect("lift c06");
        assert!(ir6.barriers.iter().any(|b| b.divergent));

        let c07 = include_str!("../../../fixtures/canary/c07_fma_neg_var_rsqrt_nan.ptx");
        let ir7 = parse_and_lift(c07).expect("lift c07");
        assert!(
            ir7.domain_ops
                .iter()
                .any(|d| d.fma_var_cancellation && !d.guarded_positive)
        );

        let c10 = include_str!("../../../fixtures/canary/c10_global_float_atomic.ptx");
        let ir10 = parse_and_lift(c10).expect("lift c10");
        assert!(ir10.reduction.has_global_float_atomic);

        let c12 = include_str!("../../../fixtures/canary/c12_shared_bank_oob.ptx");
        let ir12 = parse_and_lift(c12).expect("lift c12");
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
