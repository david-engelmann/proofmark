# Theory & Formal Foundations

## Positioning Against Prior Work

- **TensorLean** (`arXiv:2612.05654`): formally verifies production GPU kernels (such as FlashAttention, DeepGEMM, and Liger Kernel) post-hoc at the PTX level using Lean 4, after the kernel schedule has already been written.
- **TBIK** (`arXiv:2511.17826`): introduces Tree-Based Invariant Kernels to achieve bitwise reproducibility across tensor-parallel sizes by hand-authoring fixed reduction trees.
- **Vacuity & Dependency Audits** (`arXiv:2611.37492`): highlights how trivially true or vacuous preconditions can undermine kernel-checked Lean proofs if non-vacuity witnesses and axiom dependencies are not explicitly audited.

`proofmark` closes the loop between **synthesis** and **formal proof**: instead of verifying hand-written PTX only after the fact, it runs equality saturation in `egglog 3.0.0` over non-associative IEEE-754 expression trees and prunes unsafe candidate schedules using Lean `v4.36.0` counterexamples.

## 1. Non-Associative IEEE-754 E-Graph Sorts

Standard compiler e-graphs treat floating-point `+` as associative and freely fuse `a * b + c` into `fma(a, b, c)`. In IEEE-754 binary32 arithmetic, both rewrites change rounding behavior and break bitwise batch/TP invariance.

`proofmark-egraph` declares `FloatTree` with strictly distinct constructors (`FAdd`, `FSub`, `FMul`, `FFma`, `FRsqrt`, `FEx2`, `FLg2`) and **omits** associativity and FMA fusion rules. Egglog's own `(fail (check (= ...)))` assertions prove during tests that:

- `(FAdd (FAdd a b) c) ≠ (FAdd a (FAdd b c))`
- `(FFma a b c) ≠ (FAdd (FMul a b) c)`

Structural optimizations (masked `ld.global.v4` loads, widened 64-bit addressing, shared-memory padding, tile sizing) are explored only while preserving the `TreeSig` reduction-tree signature across arbitrary batch sizes `B` and TP shard degrees.

## 2. Exact FMA vs. `mul.rn + add.rn` Sign-Flip Witness (PO-03)

In `Proofmark.PO03.fma_negative_variance_exact_rationals`, we prove with exact integer arithmetic (zero `native_decide`, zero floating-point circularity) that for:

- `a = 1 + 2^-13 = 8193 / 8192`
- `b = 1 - 2^-13 = 8191 / 8192`
- `c = -1.0`

The exact product is `1 - 2^-26`. The two nearest IEEE-754 binary32 numbers are `1 - 2^-24` (distance `3 * 2^-26`) and `1.0` (distance `2^-26`). Thus:

- `add.rn(mul.rn(a, b), c) = add.rn(1.0, -1.0) = +0.0` (non-negative)
- `fma.rn(a, b, c) = -2^-26 < 0` (strictly negative, yielding `NaN` from `rsqrt` unless clamped via `max(v, eps)`)

## 3. Exact Rational `(1 + u)^depth` Error Bound (PO-05)

For unit roundoff `u = 2^-p` (`p = 24` for FP32, `p = 11` for FP16, `p = 8` for BF16), `Proofmark.PO05` represents `(1 + u)^depth` as the exact `Nat` rational `(2^p + 1)^d / (2^p)^d` and proves:

- Denominator positivity (`bound_den_pos`)
- Lower bound `>= 1` (`bound_ge_one`)
- Monotonicity in reduction-tree depth (`bound_monotone_in_depth`)

## 4. Non-Vacuity & Standard-Axiom Audit (PO-06)

Every certificate embeds a constructive `PreconditionWitness` evaluated on non-divisible shapes `(B=37, M=129, N=257, K=513)` where `B % 4 != 0`, `M % 16 != 0`, `N % 16 != 0`, and `K % 16 != 0`, ensuring tail-masking and 64-bit addressing invariants are genuinely exercised.

`AuditAxioms.lean` runs `#print axioms` on every Lean theorem. `proofmark-verify --audit-axioms` enforces a strict allowlist of `["propext", "Classical.choice", "Quot.sound"]`, explicitly rejecting `sorryAx`, `Lean.ofReduceBool`, `Lean.trustCompiler`, and any user-defined `axiom`.
