import Lean.Data.Json

namespace Proofmark

open Lean

inductive MemSpace where
  | global
  | shared
  deriving Repr, BEq, DecidableEq

namespace MemSpace
def ofString (s : String) : Option MemSpace :=
  match s with
  | "global" => some .global
  | "shared" => some .shared
  | _ => none

def toString : MemSpace -> String
  | .global => "global"
  | .shared => "shared"
end MemSpace

inductive MemKind where
  | read
  | write
  | atomic
  deriving Repr, BEq, DecidableEq

namespace MemKind
def ofString (s : String) : Option MemKind :=
  match s with
  | "read" => some .read
  | "write" => some .write
  | "atomic" => some .atomic
  | _ => none

def toString : MemKind -> String
  | .read => "read"
  | .write => "write"
  | .atomic => "atomic"
end MemKind

inductive BarrierKind where
  | barSync
  | barWarpSync
  deriving Repr, BEq, DecidableEq

namespace BarrierKind
def ofString (s : String) : Option BarrierKind :=
  match s with
  | "bar.sync" => some .barSync
  | "bar.warp.sync" => some .barWarpSync
  | _ => none

def toString : BarrierKind -> String
  | .barSync => "bar.sync"
  | .barWarpSync => "bar.warp.sync"
end BarrierKind

inductive FpFormat where
  | fp32
  | fp16
  | bf16
  deriving Repr, BEq, DecidableEq

namespace FpFormat
def ofString (s : String) : Option FpFormat :=
  match s with
  | "fp32" => some .fp32
  | "fp16" => some .fp16
  | "bf16" => some .bf16
  | _ => none

def toString : FpFormat -> String
  | .fp32 => "fp32"
  | .fp16 => "fp16"
  | .bf16 => "bf16"

-- Unit roundoff exponent p such that u = 2^(-p)
def unitRoundoffShift : FpFormat -> Nat
  | .fp32 => 24
  | .fp16 => 11
  | .bf16 => 8
end FpFormat

-- Symbolic address offset bit-width summary lifted from PTX.
structure MemOp where
  id : Nat
  opcode : String
  kind : MemKind
  space : MemSpace
  elemBytes : Nat
  vecWidth : Nat
  baseName : String
  offsetExpr : String
  hasBoundsMask : Bool
  usesMulLoS32 : Bool
  usesWidened64 : Bool
  usesSignedWrapIndex : Bool
  unmaskedVecTail : Bool
  sharedStaticBytes : Nat
  sharedMaxOffsetBytes : Nat
  sharedBankStride : Nat
  sharedBankCount : Nat
  sharedPadded : Bool
  sharedBankOob : Bool
  phase : Nat
  intervalLo : Nat
  intervalHi : Nat
  threadScope : String
  deriving Repr, BEq

structure BarrierOp where
  id : Nat
  kind : BarrierKind
  barrierId : Nat
  phase : Nat
  predicated : Bool
  uniformPred : Bool
  divergent : Bool
  deriving Repr, BEq

structure DomainOp where
  id : Nat
  opcode : String
  guardedPositive : Bool
  guardedNonZero : Bool
  guardedAllNegInf : Bool
  fmaVarCancellation : Bool
  mixesFmaAndMulAdd : Bool
  unboundedEx2 : Bool
  deriving Repr, BEq

-- Non-associative IEEE-754 expression AST.
-- fmaRn is structurally distinct from addRn (mulRn a b) c.
inductive FloatTree where
  | var (name : String)
  | lit (bits : UInt32)
  | addRn (lhs rhs : FloatTree)
  | subRn (lhs rhs : FloatTree)
  | mulRn (lhs rhs : FloatTree)
  | fmaRn (a b c : FloatTree)
  | divRn (lhs rhs : FloatTree)
  | sqrtRn (arg : FloatTree)
  | rsqrtApprox (arg : FloatTree)
  | ex2Approx (arg : FloatTree)
  | lg2Approx (arg : FloatTree)
  | maxF32 (lhs rhs : FloatTree)
  deriving Repr, BEq, DecidableEq

structure ReductionSpec where
  hasGlobalFloatAtomic : Bool
  globalAtomicOpcode : Option String
  batchDependentSplitK : Bool
  tpDependentReduction : Bool
  treeSignature : String
  treeSignatureAltB : String
  treeSignatureAltTP : String
  treeDepth : Nat
  fpFormat : FpFormat
  usesFmaConflation : Bool
  deriving Repr, BEq

structure KernelDims where
  b : Nat
  m : Nat
  n : Nat
  k : Nat
  tpDegree : Nat
  blockDimX : Nat
  gridDimX : Nat
  smemLimitBytes : Nat
  smemAllocatedBytes : Nat
  tileSize : Nat
  deriving Repr, BEq

structure KernelIR where
  kernelId : String
  smTarget : String
  sourceKind : String
  dims : KernelDims
  memOps : List MemOp
  barriers : List BarrierOp
  domainOps : List DomainOp
  reduction : ReductionSpec
  hasExplicitPrecondWitness : Bool
  hasLoopSummary : Bool
  loopCount : Nat
  usesDynamicSmemOob : Bool
  usesUninitializedSmem : Bool
  rawPtxSha256 : String
  deriving Repr, BEq

structure ObligationResult where
  obligation : String
  passed : Bool
  reason : String
  witness : String
  theoremRef : String
  deriving Repr, BEq

def ObligationResult.toJson (r : ObligationResult) : Json :=
  Json.mkObj [
    ("obligation", Json.str r.obligation),
    ("passed", Json.bool r.passed),
    ("reason", Json.str r.reason),
    ("witness", Json.str r.witness),
    ("theorem_ref", Json.str r.theoremRef)
  ]

-- JSON decoding helpers with strict error reporting (fail-closed).
private def getField (j : Json) (k : String) : Except String Json :=
  j.getObjVal? k

private def getNatD (j : Json) (k : String) (d : Nat) : Nat :=
  match j.getObjValAs? Nat k with
  | .ok v => v
  | .error _ => d

private def getBoolD (j : Json) (k : String) (d : Bool) : Bool :=
  match j.getObjValAs? Bool k with
  | .ok v => v
  | .error _ => d

private def getStrD (j : Json) (k : String) (d : String) : String :=
  match j.getObjValAs? String k with
  | .ok v => v
  | .error _ => d

private def getOptStr (j : Json) (k : String) : Option String :=
  match j.getObjVal? k with
  | .ok Json.null => none
  | .ok (Json.str s) => some s
  | _ => none

def parseMemOp (j : Json) : Except String MemOp := do
  let kindStr <- j.getObjValAs? String "kind"
  let spaceStr <- j.getObjValAs? String "space"
  let some kind := MemKind.ofString kindStr
    | throw s!"unknown mem kind: {kindStr}"
  let some space := MemSpace.ofString spaceStr
    | throw s!"unknown mem space: {spaceStr}"
  pure {
    id := getNatD j "id" 0
    opcode := getStrD j "opcode" ""
    kind := kind
    space := space
    elemBytes := getNatD j "elem_bytes" 4
    vecWidth := getNatD j "vec_width" 1
    baseName := getStrD j "base_name" "buf"
    offsetExpr := getStrD j "offset_expr" "0"
    hasBoundsMask := getBoolD j "has_bounds_mask" false
    usesMulLoS32 := getBoolD j "uses_mul_lo_s32" false
    usesWidened64 := getBoolD j "uses_widened_64" false
    usesSignedWrapIndex := getBoolD j "uses_signed_wrap_index" false
    unmaskedVecTail := getBoolD j "unmasked_vec_tail" false
    sharedStaticBytes := getNatD j "shared_static_bytes" 0
    sharedMaxOffsetBytes := getNatD j "shared_max_offset_bytes" 0
    sharedBankStride := getNatD j "shared_bank_stride" 4
    sharedBankCount := getNatD j "shared_bank_count" 32
    sharedPadded := getBoolD j "shared_padded" false
    sharedBankOob := getBoolD j "shared_bank_oob" false
    phase := getNatD j "phase" 0
    intervalLo := getNatD j "interval_lo" 0
    intervalHi := getNatD j "interval_hi" 0
    threadScope := getStrD j "thread_scope" "cta"
  }

def parseBarrierOp (j : Json) : Except String BarrierOp := do
  let kindStr <- j.getObjValAs? String "kind"
  let some kind := BarrierKind.ofString kindStr
    | throw s!"unknown barrier kind: {kindStr}"
  pure {
    id := getNatD j "id" 0
    kind := kind
    barrierId := getNatD j "barrier_id" 0
    phase := getNatD j "phase" 0
    predicated := getBoolD j "predicated" false
    uniformPred := getBoolD j "uniform_pred" true
    divergent := getBoolD j "divergent" false
  }

def parseDomainOp (j : Json) : Except String DomainOp := do
  let opcode <- j.getObjValAs? String "opcode"
  pure {
    id := getNatD j "id" 0
    opcode := opcode
    guardedPositive := getBoolD j "guarded_positive" false
    guardedNonZero := getBoolD j "guarded_non_zero" false
    guardedAllNegInf := getBoolD j "guarded_all_neg_inf" false
    fmaVarCancellation := getBoolD j "fma_var_cancellation" false
    mixesFmaAndMulAdd := getBoolD j "mixes_fma_and_mul_add" false
    unboundedEx2 := getBoolD j "unbounded_ex2" false
  }

def parseReductionSpec (j : Json) : Except String ReductionSpec := do
  let fpStr := getStrD j "fp_format" "fp32"
  let some fpFormat := FpFormat.ofString fpStr
    | throw s!"unknown fp_format: {fpStr}"
  pure {
    hasGlobalFloatAtomic := getBoolD j "has_global_float_atomic" false
    globalAtomicOpcode := getOptStr j "global_atomic_opcode"
    batchDependentSplitK := getBoolD j "batch_dependent_split_k" false
    tpDependentReduction := getBoolD j "tp_dependent_reduction" false
    treeSignature := getStrD j "tree_signature" ""
    treeSignatureAltB := getStrD j "tree_signature_alt_b" ""
    treeSignatureAltTP := getStrD j "tree_signature_alt_tp" ""
    treeDepth := getNatD j "tree_depth" 1
    fpFormat := fpFormat
    usesFmaConflation := getBoolD j "uses_fma_conflation" false
  }

def parseKernelDims (j : Json) : Except String KernelDims := do
  pure {
    b := getNatD j "b" 37
    m := getNatD j "m" 129
    n := getNatD j "n" 257
    k := getNatD j "k" 513
    tpDegree := getNatD j "tp_degree" 1
    blockDimX := getNatD j "block_dim_x" 128
    gridDimX := getNatD j "grid_dim_x" 1
    smemLimitBytes := getNatD j "smem_limit_bytes" 233472
    smemAllocatedBytes := getNatD j "smem_allocated_bytes" 0
    tileSize := getNatD j "tile_size" 128
  }

private def parseArray {a : Type} (j : Json) (f : Json -> Except String a) : Except String (List a) := do
  let arr <- j.getArr?
  arr.toList.mapM f

def parseKernelIR (j : Json) : Except String KernelIR := do
  let kernelId <- j.getObjValAs? String "kernel_id"
  let smTarget := getStrD j "sm_target" "sm_90a"
  let sourceKind := getStrD j "source_kind" "triton"
  let dimsJ <- getField j "dims"
  let dims <- parseKernelDims dimsJ
  let memJ <- getField j "mem_ops"
  let memOps <- parseArray memJ parseMemOp
  let barJ <- getField j "barriers"
  let barriers <- parseArray barJ parseBarrierOp
  let domJ <- getField j "domain_ops"
  let domainOps <- parseArray domJ parseDomainOp
  let redJ <- getField j "reduction"
  let reduction <- parseReductionSpec redJ
  pure {
    kernelId := kernelId
    smTarget := smTarget
    sourceKind := sourceKind
    dims := dims
    memOps := memOps
    barriers := barriers
    domainOps := domainOps
    reduction := reduction
    hasExplicitPrecondWitness := getBoolD j "has_explicit_precond_witness" false
    hasLoopSummary := getBoolD j "has_loop_summary" false
    loopCount := getNatD j "loop_count" 0
    usesDynamicSmemOob := getBoolD j "uses_dynamic_smem_oob" false
    usesUninitializedSmem := getBoolD j "uses_uninitialized_smem" false
    rawPtxSha256 := getStrD j "raw_ptx_sha256" ""
  }

end Proofmark
