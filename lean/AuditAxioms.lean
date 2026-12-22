import Proofmark

#print axioms Proofmark.PO01.mul_lo_s32_wraps_signed
#print axioms Proofmark.PO01.mul_lo_s32_wraps_to_zero
#print axioms Proofmark.PO01.mul_wide_u32_no_overflow
#print axioms Proofmark.PO01.mul_wide_s32_nonneg_exact
#print axioms Proofmark.PO01.tail_mask_bounds_safe
#print axioms Proofmark.PO01.unmasked_vec4_tail_oob_257
#print axioms Proofmark.PO01.canonical_dims_tail_non_divisible
#print axioms Proofmark.PO01.shared_access_in_bounds

#print axioms Proofmark.PO02.uniform_cta_barrier_orders_phases
#print axioms Proofmark.PO02.warp_sync_cannot_order_cross_warp
#print axioms Proofmark.PO02.same_phase_overlap_races

#print axioms Proofmark.PO03.fma_distinct_from_mul_add
#print axioms Proofmark.PO03.fma_negative_variance_exact_rationals
#print axioms Proofmark.PO03.all_neginf_softmax_produces_nan
#print axioms Proofmark.PO03.guarded_all_neginf_softmax_no_nan

#print axioms Proofmark.PO04.add_not_associative
#print axioms Proofmark.PO04.fma_shape_distinct_from_mul_add
#print axioms Proofmark.PO04.identical_shape_implies_isomorphic

#print axioms Proofmark.PO05.bound_den_pos
#print axioms Proofmark.PO05.bound_ge_one
#print axioms Proofmark.PO05.bound_monotone_in_depth

#print axioms Proofmark.PO06.canonical_witness_non_vacuous
#print axioms Proofmark.PO06.allowed_axioms_pass_audit
#print axioms Proofmark.PO06.forbidden_axiom_rejected
#print axioms Proofmark.PO06.trust_compiler_rejected
#print axioms Proofmark.PO06.custom_axiom_rejected

#print axioms Proofmark.Flagship.rmsnorm_bi_certified
#print axioms Proofmark.Flagship.gemm_fixed_tree_certified
#print axioms Proofmark.Flagship.online_softmax_splitkv_certified
#print axioms Proofmark.Flagship.selective_ssm_scan_certified
#print axioms Proofmark.Flagship.rolling_lob_ofi_certified
#print axioms Proofmark.Flagship.fused_rotary_ce_lse_certified
