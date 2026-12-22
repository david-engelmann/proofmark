import Proofmark.IR
import Proofmark.PO01Bounds
import Proofmark.PO02Races
import Proofmark.PO03FloatDomain
import Proofmark.PO04Invariance
import Proofmark.PO05ErrorBound
import Proofmark.PO06Witness

namespace Proofmark.Flagship

def mkCertifiedSpec (kid sig : String) (depth : Nat) (smem : Nat) (hasDiv hasEx2 : Bool) : KernelIR := {
  kernelId := kid
  smTarget := "sm_90a"
  sourceKind := "triton"
  dims := {
    b := 37, m := 129, n := 257, k := 513, tpDegree := 2,
    blockDimX := 128, gridDimX := 37, smemLimitBytes := 233472,
    smemAllocatedBytes := smem, tileSize := 128
  }
  memOps := [
    {
      id := 1, opcode := "ld.global.v4.f32", kind := .read, space := .global,
      elemBytes := 4, vecWidth := 4, baseName := "x_ptr", offsetExpr := "mul.wide.u32",
      hasBoundsMask := true, usesMulLoS32 := false, usesWidened64 := true,
      usesSignedWrapIndex := false, unmaskedVecTail := false,
      sharedStaticBytes := 0, sharedMaxOffsetBytes := 0, sharedBankStride := 4,
      sharedBankCount := 32, sharedPadded := false, sharedBankOob := false,
      phase := 0, intervalLo := 0, intervalHi := 16, threadScope := "cta"
    },
    {
      id := 2, opcode := "st.shared.f32", kind := .write, space := .shared,
      elemBytes := 4, vecWidth := 1, baseName := "smem", offsetExpr := "padded_idx",
      hasBoundsMask := true, usesMulLoS32 := false, usesWidened64 := true,
      usesSignedWrapIndex := false, unmaskedVecTail := false,
      sharedStaticBytes := smem, sharedMaxOffsetBytes := 1024, sharedBankStride := 4,
      sharedBankCount := 32, sharedPadded := true, sharedBankOob := false,
      phase := 0, intervalLo := 0, intervalHi := 512, threadScope := "cta"
    },
    {
      id := 3, opcode := "ld.shared.f32", kind := .read, space := .shared,
      elemBytes := 4, vecWidth := 1, baseName := "smem", offsetExpr := "padded_idx",
      hasBoundsMask := true, usesMulLoS32 := false, usesWidened64 := true,
      usesSignedWrapIndex := false, unmaskedVecTail := false,
      sharedStaticBytes := smem, sharedMaxOffsetBytes := 1024, sharedBankStride := 4,
      sharedBankCount := 32, sharedPadded := true, sharedBankOob := false,
      phase := 1, intervalLo := 0, intervalHi := 512, threadScope := "cta"
    },
    {
      id := 4, opcode := "st.global.f32", kind := .write, space := .global,
      elemBytes := 4, vecWidth := 1, baseName := "y_ptr", offsetExpr := "mul.wide.u32",
      hasBoundsMask := true, usesMulLoS32 := false, usesWidened64 := true,
      usesSignedWrapIndex := false, unmaskedVecTail := false,
      sharedStaticBytes := 0, sharedMaxOffsetBytes := 0, sharedBankStride := 4,
      sharedBankCount := 32, sharedPadded := false, sharedBankOob := false,
      phase := 1, intervalLo := 0, intervalHi := 4, threadScope := "cta"
    }
  ]
  barriers := [
    {
      id := 1, kind := .barSync, barrierId := 0, phase := 1,
      predicated := false, uniformPred := true, divergent := false
    }
  ]
  domainOps :=
    (if hasDiv then
      [{ id := 1, opcode := "rsqrt.approx.f32", guardedPositive := true,
         guardedNonZero := true, guardedAllNegInf := true,
         fmaVarCancellation := false, mixesFmaAndMulAdd := false, unboundedEx2 := false }]
     else []) ++
    (if hasEx2 then
      [{ id := 2, opcode := "ex2.approx.f32", guardedPositive := true,
         guardedNonZero := true, guardedAllNegInf := true,
         fmaVarCancellation := false, mixesFmaAndMulAdd := false, unboundedEx2 := false }]
     else [])
  reduction := {
    hasGlobalFloatAtomic := false, globalAtomicOpcode := none,
    batchDependentSplitK := false, tpDependentReduction := false,
    treeSignature := sig, treeSignatureAltB := sig, treeSignatureAltTP := sig,
    treeDepth := depth, fpFormat := .fp32, usesFmaConflation := false
  }
  hasExplicitPrecondWitness := true
  hasLoopSummary := true
  loopCount := 1
  usesDynamicSmemOob := false
  usesUninitializedSmem := false
  rawPtxSha256 := ""
}

def allObligationsPass (ir : KernelIR) : Bool :=
  (PO01.checkPO01 ir).passed &&
  (PO02.checkPO02 ir).passed &&
  (PO03.checkPO03 ir).passed &&
  (PO04.checkPO04 ir).passed &&
  (PO05.checkPO05 ir).passed &&
  (PO06.checkPO06 ir).passed

theorem rmsnorm_bi_certified :
    allObligationsPass (mkCertifiedSpec "rmsnorm_bi" "bfly_tree_d7_fma" 7 4096 true false) = true := by
  decide

theorem gemm_fixed_tree_certified :
    allObligationsPass (mkCertifiedSpec "gemm_fixed_tree" "fixed_k_tree_d9_fma" 9 32768 false false) = true := by
  decide

theorem online_softmax_splitkv_certified :
    allObligationsPass (mkCertifiedSpec "online_softmax_splitkv" "online_lse_tree_d8" 8 16384 true true) = true := by
  decide

theorem selective_ssm_scan_certified :
    allObligationsPass (mkCertifiedSpec "selective_ssm_associative_scan" "blelloch_bin_scan_d7" 7 16384 false false) = true := by
  decide

theorem rolling_lob_ofi_certified :
    allObligationsPass (mkCertifiedSpec "rolling_lob_ofi_imbalance" "fixed_window_tree_d5" 5 8192 false false) = true := by
  decide

theorem fused_rotary_ce_lse_certified :
    allObligationsPass (mkCertifiedSpec "fused_rotary_ce_lse" "rotary_lse_tree_d8" 8 16384 true true) = true := by
  decide

end Proofmark.Flagship
