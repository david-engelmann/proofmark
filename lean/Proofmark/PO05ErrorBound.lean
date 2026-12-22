import Proofmark.IR

namespace Proofmark.PO05

-- Exact rational representation of (1 + u)^depth where u = 2^(-p):
--   (1 + 2^(-p))^d = (2^p + 1)^d / (2^p)^d
-- Using exact Nat numerator/denominator avoids floating-point circularity in proofs.
def boundNum (fmt : FpFormat) (depth : Nat) : Nat :=
  (2 ^ fmt.unitRoundoffShift + 1) ^ depth

def boundDen (fmt : FpFormat) (depth : Nat) : Nat :=
  (2 ^ fmt.unitRoundoffShift) ^ depth

theorem bound_den_pos (fmt : FpFormat) (depth : Nat) :
    0 < boundDen fmt depth := by
  unfold boundDen
  exact Nat.pow_pos (Nat.pow_pos (by decide))

-- (1 + u)^depth >= 1 for every format and every tree depth.
theorem bound_ge_one (fmt : FpFormat) (depth : Nat) :
    boundDen fmt depth <= boundNum fmt depth := by
  unfold boundDen boundNum
  exact Nat.pow_le_pow_left (Nat.le_succ _) depth

-- Monotonicity in depth: shallower binary reduction trees have strictly tighter
-- (or equal) worst-case rounding factor (1 + u)^d1 <= (1 + u)^d2.
theorem bound_monotone_in_depth (fmt : FpFormat) (d1 d2 : Nat) (h : d1 <= d2) :
    boundNum fmt d1 * boundDen fmt d2 <= boundNum fmt d2 * boundDen fmt d1 := by
  unfold boundNum boundDen
  let base : Nat := 2 ^ fmt.unitRoundoffShift
  change (base + 1) ^ d1 * base ^ d2 <= (base + 1) ^ d2 * base ^ d1
  have hd : d2 = d1 + (d2 - d1) := (Nat.add_sub_cancel' h).symm
  rw [hd, Nat.pow_add, Nat.pow_add]
  have hstep : base ^ (d2 - d1) <= (base + 1) ^ (d2 - d1) :=
    Nat.pow_le_pow_left (Nat.le_succ base) (d2 - d1)
  have hmul := Nat.mul_le_mul_left ((base + 1) ^ d1 * base ^ d1) hstep
  have hlhs : (base + 1) ^ d1 * (base ^ d1 * base ^ (d2 - d1)) =
      (base + 1) ^ d1 * base ^ d1 * base ^ (d2 - d1) := by
    rw [Nat.mul_assoc]
  have hrhs : (base + 1) ^ d1 * (base + 1) ^ (d2 - d1) * base ^ d1 =
      (base + 1) ^ d1 * base ^ d1 * (base + 1) ^ (d2 - d1) := by
    rw [Nat.mul_assoc, Nat.mul_comm ((base + 1) ^ (d2 - d1)) (base ^ d1), <- Nat.mul_assoc]
  rw [hlhs, hrhs]
  exact hmul

def errorFormula (fmt : FpFormat) (depth : Nat) : String :=
  s!"(1 + 2^-{fmt.unitRoundoffShift})^{depth}"

def checkPO05 (ir : KernelIR) : ObligationResult :=
  let d := ir.reduction.treeDepth
  let fmt := ir.reduction.fpFormat
  if d == 0 then
    {
      obligation := "PO-05"
      passed := false
      reason := "reduction tree depth must be >= 1 for non-trivial error certificate"
      witness := "depth=0"
      theoremRef := "Proofmark.PO05.bound_ge_one"
    }
  else if d > 64 then
    {
      obligation := "PO-05"
      passed := false
      reason := s!"reduction tree depth {d} exceeds certified bound ceiling (64)"
      witness := s!"depth={d}, fmt={fmt.toString}"
      theoremRef := "Proofmark.PO05.bound_monotone_in_depth"
    }
  else
    {
      obligation := "PO-05"
      passed := true
      reason := s!"closed-form relative rounding factor {errorFormula fmt d} ({fmt.toString})"
      witness := s!"formula={errorFormula fmt d}, u=2^-{fmt.unitRoundoffShift}, depth={d}"
      theoremRef := "Proofmark.PO05.bound_monotone_in_depth"
    }

end Proofmark.PO05
