# Engineering & Formal Proof Contract — `proofmark`

License: Apache-2.0

## Hard Proof Obligations (Lean `v4.36.0` + Rust `egglog 3.0.0`)
1. **PO-01 (64-Bit Symbolic Bounds & Int32 Wrap Conviction):** Every `ld.global`, `st.global`, `ld.shared`, and `st.shared` byte offset is proven in-bounds across all symbolic dimensions satisfying `KernelPrecond`, explicitly modeling 32-bit vs. 64-bit register wrap (`BitVec 32` / `BitVec 64`) and non-divisible tail blocks.
2. **PO-02 (Intra-CTA Happens-Before Race & Divergence Freedom):** Any two distinct threads accessing overlapping shared-memory byte ranges with at least one write/atomic are ordered by `bar.sync` or `bar.warp.sync`, and no `bar.sync` occurs under thread-divergent predicates.
3. **PO-03 (Distinct `fma.rn` vs. `mul.rn + add.rn` Float Semantics & Domain Safety):** `fma.rn` is never conflated with `add.rn(mul.rn(a, b), c)`. Every `sqrt`, `rsqrt`, `div`, `ex2`, and `lg2` operand is proven domain-valid (including negative FMA variance cancellation and all-`-inf` leading softmax tiles).
4. **PO-04 (Batch-Size & Tensor-Parallel Reduction-Tree Isomorphism):** Global floating-point atomics (`atom.global.add`, `red.global.add`) are rejected in invariant mode, and the symbolic IEEE-754 expression DAG for output `(b, o)` is proven syntactically isomorphic across all valid runtime batch sizes `B >= b + 1` and TP degrees.
5. **PO-05 (Symbolic Round-Off Error Certificate):** Emits a closed-form `(1 + u)^depth` relative error bound tied to reduction-tree depth, sealed in an Ed25519 + SHA-256 RFC 8785 certificate.
6. **PO-06 (Zero-Sorry & Non-Vacuity Witness Gate):** Verification fails closed (`exit 2`) if `#print axioms` reports `sorryAx` or user `axiom`s, OR if `KernelPrecond` lacks a constructive `PreconditionWitness` on non-divisible shapes `(B=37, M=129, N=257, K=513)`.
