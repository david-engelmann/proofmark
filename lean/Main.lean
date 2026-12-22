import Lean.Data.Json
import Proofmark

open Lean Proofmark

def evaluateKernel (ir : KernelIR) : List ObligationResult := [
  PO01.checkPO01 ir,
  PO02.checkPO02 ir,
  PO03.checkPO03 ir,
  PO04.checkPO04 ir,
  PO05.checkPO05 ir,
  PO06.checkPO06 ir
]

def verdictToJson (ir : KernelIR) (results : List ObligationResult) : Json :=
  let allPassed := results.all (fun r => r.passed)
  let failures := results.filter (fun r => !r.passed)
  Json.mkObj [
    ("kernel_id", Json.str ir.kernelId),
    ("sm_target", Json.str ir.smTarget),
    ("certified", Json.bool allPassed),
    ("axioms_policy", Json.str "strict_standard_only"),
    ("axioms_allowed", Json.arr (PO06.allowedAxioms.toArray.map Json.str)),
    ("error_bound_formula", Json.str (PO05.errorFormula ir.reduction.fpFormat ir.reduction.treeDepth)),
    ("tree_signature", Json.str ir.reduction.treeSignature),
    ("tree_depth", Json.num ir.reduction.treeDepth),
    ("obligations", Json.arr (results.toArray.map ObligationResult.toJson)),
    ("failed_obligations", Json.arr (failures.toArray.map (fun r => Json.str r.obligation)))
  ]

def runSelfTest : IO UInt32 := do
  let checks : List (Prod String Bool) := [
    ("rmsnorm_bi", Flagship.allObligationsPass (Flagship.mkCertifiedSpec "rmsnorm_bi" "bfly_tree_d7_fma" 7 4096 true false)),
    ("gemm_fixed_tree", Flagship.allObligationsPass (Flagship.mkCertifiedSpec "gemm_fixed_tree" "fixed_k_tree_d9_fma" 9 32768 false false)),
    ("online_softmax_splitkv", Flagship.allObligationsPass (Flagship.mkCertifiedSpec "online_softmax_splitkv" "online_lse_tree_d8" 8 16384 true true)),
    ("selective_ssm_associative_scan", Flagship.allObligationsPass (Flagship.mkCertifiedSpec "selective_ssm_associative_scan" "blelloch_bin_scan_d7" 7 16384 false false)),
    ("rolling_lob_ofi_imbalance", Flagship.allObligationsPass (Flagship.mkCertifiedSpec "rolling_lob_ofi_imbalance" "fixed_window_tree_d5" 5 8192 false false)),
    ("fused_rotary_ce_lse", Flagship.allObligationsPass (Flagship.mkCertifiedSpec "fused_rotary_ce_lse" "rotary_lse_tree_d8" 8 16384 true true))
  ]
  let ok := checks.all (fun c => c.2)
  let out := Json.mkObj [
    ("self_test_passed", Json.bool ok),
    ("kernels_checked", Json.num checks.length),
    ("results", Json.arr (checks.toArray.map fun (k, p) =>
      Json.mkObj [("kernel_id", Json.str k), ("passed", Json.bool p)]))
  ]
  IO.println out.pretty
  pure (if ok then 0 else 2)

def runAuditAxioms (path : String) : IO UInt32 := do
  let contents <- IO.FS.readFile path
  let mut found : List String := []
  for line in contents.splitOn "\n" do
    let trimmed := line.trimAscii.toString
    if trimmed.startsWith "'" && trimmed.contains "depends on axioms:" then
      let parts := trimmed.splitOn "["
      if parts.length >= 2 then
        let rest := parts[1]!.splitOn "]"
        let inner := rest[0]!
        for ax in inner.splitOn "," do
          let name := ax.trimAscii.toString
          if !name.isEmpty && !found.contains name then
            found := found ++ [name]
  match PO06.auditAxiomList found with
  | .ok () =>
    let out := Json.mkObj [
      ("axiom_audit_passed", Json.bool true),
      ("axioms_seen", Json.arr (found.toArray.map Json.str))
    ]
    IO.println out.pretty
    pure 0
  | .error msg =>
    let out := Json.mkObj [
      ("axiom_audit_passed", Json.bool false),
      ("error", Json.str msg),
      ("axioms_seen", Json.arr (found.toArray.map Json.str))
    ]
    IO.println out.pretty
    pure 2

def main (args : List String) : IO UInt32 := do
  match args with
  | ["--self-test"] => runSelfTest
  | ["--audit-axioms", path] => runAuditAxioms path
  | ["--ir", path] =>
    let raw <- IO.FS.readFile path
    match Json.parse raw >>= parseKernelIR with
    | .error err =>
      IO.eprintln s!"FAIL: invalid KernelIR JSON: {err}"
      pure 2
    | .ok ir =>
      let results := evaluateKernel ir
      IO.println (verdictToJson ir results).pretty
      pure (if results.all (fun r => r.passed) then 0 else 2)
  | ["--stdin"] =>
    let stdin <- IO.getStdin
    let raw <- stdin.readToEnd
    match Json.parse raw >>= parseKernelIR with
    | .error err =>
      IO.eprintln s!"FAIL: invalid KernelIR JSON: {err}"
      pure 2
    | .ok ir =>
      let results := evaluateKernel ir
      IO.println (verdictToJson ir results).pretty
      pure (if results.all (fun r => r.passed) then 0 else 2)
  | _ =>
    IO.eprintln "usage: proofmark-verify (--ir <path.json> | --stdin | --self-test | --audit-axioms <file>)"
    pure 2
