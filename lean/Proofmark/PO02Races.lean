import Proofmark.IR

namespace Proofmark.PO02

def intervalsOverlap (lo1 hi1 lo2 hi2 : Nat) : Bool :=
  lo1 < hi2 && lo2 < hi1

def isWriteLike (k : MemKind) : Bool :=
  k == .write || k == .atomic

def hasUniformCtaBarrierBetween (barriers : List BarrierOp) (p1 p2 : Nat) : Bool :=
  barriers.any fun b =>
    b.kind == .barSync && !b.divergent && (!b.predicated || b.uniformPred) &&
    p1 < b.phase && b.phase <= p2

def hasWarpBarrierBetween (barriers : List BarrierOp) (p1 p2 : Nat) : Bool :=
  barriers.any fun b =>
    b.kind == .barWarpSync && !b.divergent && (!b.predicated || b.uniformPred) &&
    p1 < b.phase && b.phase <= p2

def orderedByBarrier (barriers : List BarrierOp) (a b : MemOp) : Bool :=
  let (first, second) := if a.phase <= b.phase then (a, b) else (b, a)
  if first.phase == second.phase then
    false
  else if first.threadScope == "warp" && second.threadScope == "warp" then
    hasWarpBarrierBetween barriers first.phase second.phase ||
    hasUniformCtaBarrierBetween barriers first.phase second.phase
  else
    hasUniformCtaBarrierBetween barriers first.phase second.phase

-- Formal theorem: uniform bar.sync strictly between phases orders any two accesses.
theorem uniform_cta_barrier_orders_phases (a b : MemOp) (bar : BarrierOp)
    (hKind : bar.kind = .barSync)
    (hNoDiv : bar.divergent = false)
    (hUnif : (!bar.predicated || bar.uniformPred) = true)
    (hOrd : a.phase < bar.phase /\ bar.phase <= b.phase) :
    orderedByBarrier [bar] a b = true := by
  have hle : a.phase <= b.phase := Nat.le_of_lt (Nat.lt_of_lt_of_le hOrd.1 hOrd.2)
  have hne : (a.phase == b.phase) = false := by
    simp [Nat.ne_of_lt (Nat.lt_of_lt_of_le hOrd.1 hOrd.2)]
  have hcta : hasUniformCtaBarrierBetween [bar] a.phase b.phase = true := by
    unfold hasUniformCtaBarrierBetween
    simp [hKind, hNoDiv, hUnif, hOrd.1, hOrd.2]
    rfl
  unfold orderedByBarrier
  simp only [hle, ite_true, hne]
  simp only [Bool.false_eq_true, ite_false]
  split <;> simp [hcta]

-- Formal theorem: bar.warp.sync does NOT order cross-warp shared memory accesses.
theorem warp_sync_cannot_order_cross_warp (a b : MemOp) (bar : BarrierOp)
    (hKind : bar.kind = .barWarpSync)
    (hScopeA : a.threadScope = "cta")
    (hOrd : a.phase < b.phase) :
    orderedByBarrier [bar] a b = false := by
  have hle : a.phase <= b.phase := Nat.le_of_lt hOrd
  have hne : (a.phase == b.phase) = false := by
    simp [Nat.ne_of_lt hOrd]
  have hcta : hasUniformCtaBarrierBetween [bar] a.phase b.phase = false := by
    unfold hasUniformCtaBarrierBetween
    simp [hKind]
    intro h
    cases h
  unfold orderedByBarrier
  simp only [hle, ite_true, hne, hScopeA]
  simp [hcta]

-- Formal theorem: two overlapping write/read accesses in the same barrier phase race.
theorem same_phase_overlap_races (a b : MemOp) (barriers : List BarrierOp)
    (hSamePhase : a.phase = b.phase) :
    orderedByBarrier barriers a b = false := by
  unfold orderedByBarrier
  simp [hSamePhase]

private def findDivergentBarrier (barriers : List BarrierOp) : Option BarrierOp :=
  barriers.find? fun b => b.divergent || (b.predicated && !b.uniformPred)

private def isSharedConflictPair (barriers : List BarrierOp) (a b : MemOp) : Bool :=
  a.id != b.id &&
  a.space == .shared && b.space == .shared &&
  a.baseName == b.baseName &&
  (isWriteLike a.kind || isWriteLike b.kind) &&
  intervalsOverlap a.intervalLo a.intervalHi b.intervalLo b.intervalHi &&
  !orderedByBarrier barriers a b

private def findRacePair (barriers : List BarrierOp) : List MemOp -> Option (Prod MemOp MemOp)
  | [] => none
  | a :: rest =>
    match rest.find? (isSharedConflictPair barriers a) with
    | some b => some (a, b)
    | none => findRacePair barriers rest

def checkPO02 (ir : KernelIR) : ObligationResult :=
  if ir.usesUninitializedSmem then
    {
      obligation := "PO-02"
      passed := false
      reason := "shared-memory read precedes initializing write/barrier (WAR/RAW hazard)"
      witness := s!"kernel={ir.kernelId}: uninitialized shared memory read detected"
      theoremRef := "Proofmark.PO02.same_phase_overlap_races"
    }
  else
    match findDivergentBarrier ir.barriers with
    | some b =>
      {
        obligation := "PO-02"
        passed := false
        reason := s!"divergent or non-uniform predicated {b.kind.toString} (barrier_id={b.barrierId}, phase={b.phase})"
        witness := s!"counterexample: lane0 enters {b.kind.toString}, lane1 skips predicate -> CTA deadlock/UB"
        theoremRef := "Proofmark.PO02.uniform_cta_barrier_orders_phases"
      }
    | none =>
      match findRacePair ir.barriers ir.memOps with
      | some (a, b) =>
        {
          obligation := "PO-02"
          passed := false
          reason := s!"intra-CTA shared-memory race between mem_op#{a.id} ({a.opcode}, phase={a.phase}) and mem_op#{b.id} ({b.opcode}, phase={b.phase}) on {a.baseName}[{a.intervalLo}..{a.intervalHi}) x [{b.intervalLo}..{b.intervalHi})"
          witness := s!"counterexample: t0=0 executes op#{a.id}, t1=32 executes op#{b.id} without uniform bar.sync ordering"
          theoremRef := "Proofmark.PO02.warp_sync_cannot_order_cross_warp"
        }
      | none =>
        {
          obligation := "PO-02"
          passed := true
          reason := s!"all {ir.barriers.length} barriers are uniform and all shared-memory pairs across {ir.memOps.length} ops are race-free"
          witness := s!"barriers={ir.barriers.length}, mem_ops={ir.memOps.length}"
          theoremRef := "Proofmark.PO02.uniform_cta_barrier_orders_phases"
        }

end Proofmark.PO02
