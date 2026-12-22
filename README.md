# proofmark

**Proof-Gated Non-Associative E-Graph GPU Kernel Superoptimization**

[![CI](https://github.com/david-engelmann/proofmark/actions/workflows/ci.yml/badge.svg)](https://github.com/david-engelmann/proofmark/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/proofmark.svg)](https://crates.io/crates/proofmark)
[![docs.rs](https://docs.rs/proofmark-ptx/badge.svg)](https://docs.rs/proofmark-ptx)
[![Explorer](https://img.shields.io/badge/explorer-GitHub%20Pages-0ea5e9.svg)](https://david-engelmann.github.io/proofmark/)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Lean 4.36.0](https://img.shields.io/badge/Lean-v4.36.0-8b5cf6.svg)](lean/lean-toolchain)

`proofmark` couples non-associative IEEE-754 equality saturation (`egglog 3.0.0`) with zero-Mathlib Lean `v4.36.0` formal verification (`PO-01`..`PO-06`), fail-closed RFC 8785 + SHA-256 + Ed25519 proof certificates, and Apache Arrow `60.2` roofline export.

> **Interactive Explorer:** [Roofline & PTX Proof Explorer](https://david-engelmann.github.io/proofmark/)

## Why `proofmark` Breaks New Ground

Post-hoc PTX verifiers such as **TensorLean** (`arXiv:2612.05654`) audit hand-written GPU kernels only *after* the schedule has been chosen. Batch-invariant libraries such as **TBIK** (`arXiv:2511.17826`) hand-author fixed reduction trees at a steep engineering and throughput cost. Meanwhile, LLM kernel search optimizes blindly for wall-clock speed and routinely emits data races, 32-bit wrap bugs, unmasked tails, or non-deterministic float reductions.

`proofmark` closes the loop:

1. **Non-Associative IEEE-754 E-Graph (`egglog 3.0.0`):** `FloatTree` strictly forbids `(a + b) + c = a + (b + c)` and distinguishes `fma.rn(a, b, c)` from `add.rn(mul.rn(a, b), c)`. Structural schedule rewrites (tile size, masked `ld.global.v4`, 64-bit widened addressing, padded shared memory) are explored *only* when they preserve reduction-tree isomorphism across batch size `B` and tensor-parallel degree `TP`.
2. **Proof-Gated Counterexample Pruning (Lean `v4.36.0`):** Every candidate schedule is lowered to PTX, lifted into canonical `KernelIR`, and checked against `PO-01`..`PO-06` in Lean (`bv_decide`, exact integer witnesses, zero `sorry`, zero `native_decide`). Failures are injected back into `egglog` as schedule bans.
3. **Fail-Closed `--paranoid` Certificates:** Emits RFC 8785 JCS + SHA-256 + Ed25519 `.proofmark.json` bundles binding `(source_hash, ptx_sha256, sm_target, lean_theorem_digest, precondition_witness_hash)` with a constructive `PreconditionWitness` on non-divisible `(B=37, M=129, N=257, K=513)` (addressing vacuous-precondition hazards highlighted in `arXiv:2611.37492`) and a strict `#print axioms` allowlist (`propext`, `Classical.choice`, `Quot.sound`).

## Architecture

```mermaid
flowchart TD
    PTX["Triton / nvcc PTX ISA 8.x"] --> Parser["proofmark-ptx (zero-copy lifter)"]
    Parser --> IR["KernelIR (SSA + loop summaries)"]
    EGraph["proofmark-egraph (egglog 3.0.0 non-assoc FloatTree)"] -->|"candidate PTX"| Parser
    IR --> Lean["Lean v4.36.0 proofmark-verify (PO-01..PO-06)"]
    Lean -->|"FAIL: counterexample ban"| EGraph
    Lean -->|"PASS + AuditAxioms"| Cert["proofmark-cert (RFC 8785 + SHA-256 + Ed25519)"]
    Cert --> Bundle[".proofmark.json + chronicle-impact kernels"]
    EGraph --> Arrow["proofmark-arrow (proofmark.roofline_cert.v1)"]
    Arrow --> Web["web/ (React 19 Roofline & Proof Explorer)"]
    Arrow --> Py["proofmark-py (PyO3 0.30.1 + pyo3-arrow 0.21.0)"]
```

## Quickstart (Fresh Clone, `$0` Offline)

> **CLI Install:** You can also install the published Rust CLI directly with `cargo install proofmark` (requires Lean `v4.36.0` on `PATH` for `--paranoid` verification).

```bash
git clone https://github.com/david-engelmann/proofmark.git
cd proofmark
export PATH="$HOME/.cargo/bin:$HOME/.elan/bin:$PATH"

# 1. Build Lean 4.36.0 verifier (zero Mathlib) & audit axioms
cd lean && lake build && lake exe proofmark-verify --self-test && cd ..

# 2. Convict all 12 CanarySuite defective PTX kernels (each fails closed with exit 2)
cargo run -p proofmark -- canary

# 3. Closed-loop proof-gated superoptimization (egglog 3.0.0 + Lean v4.36.0)
cargo run -p proofmark -- optimize rmsnorm_bi

# 4. Certify all 6 flagships, export Arrow IPC + web explorer bundle
cargo run -p proofmark -- flagship --web-json web/src/data/bundle.json

# 5. Paranoid re-verification (signature + PTX hash + Lean + axiom audit)
cargo run -p proofmark -- verify fixtures/flagship/01_rmsnorm_bi.ptx \
  --cert artifacts/certs/rmsnorm_bi.proofmark.json --paranoid

# 6. Run the full offline gate (Rust + Lean + Python + React 19)
./scripts/verify_gate.sh
```

## Feature & Status Matrix

| Component | Status | Notes |
| :--- | :--- | :--- |
| Zero-copy PTX ISA 8.x parser & lifter (`proofmark-ptx`) | Implemented & tested | Triton & `nvcc --ptx`, `#![forbid(unsafe_code)]` |
| Non-associative `egglog 3.0.0` superoptimizer (`proofmark-egraph`) | Implemented & tested | Forbids float assoc & FMA conflation; closed-loop ban feedback |
| Lean `v4.36.0` proofs `PO-01`..`PO-06` (`lean/`) | Implemented & audited | Zero Mathlib, zero `sorry`, zero `native_decide`; 32 theorems audited |
| `CanarySuite` (12/12 defective PTX kernels) | Implemented & passing | `c01_split_kv_tail_oob.ptx` .. `c12_shared_bank_oob.ptx` convicted |
| 6 clean flagship PTX kernels + signed certs | Implemented & passing | RMSNorm, GEMM, Online Softmax, SelectiveSSMScan, RollingLOB, Rotary+CE |
| RFC 8785 + SHA-256 + Ed25519 certificates (`proofmark-cert`) | Implemented & tested | Fail-closed `--paranoid` exit code `2` on tamper/axiom/vacuity failure |
| `proofmark.roofline_cert.v1` Arrow IPC (`proofmark-arrow` + `proofmark-py`) | Implemented & tested | Zero-copy `PyRecordBatch` PyCapsule via `pyo3 0.30.1` + `pyo3-arrow 0.21.0` |
| Drop-in Python/Triton kernels for `chronicle-impact` | Implemented (CPU verified) | Bitwise batch-invariant CPU fallback tested; CUDA run pending GPU |
| React 19 Roofline & PTX Proof Explorer (`web/`) | Implemented & built | Static app deployed via GitHub Pages |
| Hopper H100 (`sm_90a`) TFLOP/s & HBM3 GB/s Pareto sweep | **Pending Databricks validation** | `workload.yaml` ready; analytical model only (no fabricated measurements) |

## Benchmarks (Measured Locally — Apple Silicon CPU, No NVIDIA GPU)

> All rows below reflect real local CPU measurements captured on Apple Silicon (`aarch64-apple-darwin`, no CUDA GPU). Hopper H100 (`sm_90a`) throughput/bandwidth numbers are **pending Databricks validation**.

| Workload | Metric | Value | Hardware / Status |
| :--- | :--- | :--- | :--- |
| PTX parse & lift (`01_rmsnorm_bi.ptx`) | Mean latency (50 iters, debug CLI) | **259.82 us** | Apple Silicon arm64 CPU |
| `egglog 3.0.0` schedule selection | Mean latency (20 iters, `opt-level=3`) | **1.72 ms** | Apple Silicon arm64 CPU |
| Lean `v4.36.0` `proofmark-verify` (single kernel) | Wall time | **54.52 ms** | Apple Silicon arm64 CPU |
| H100 SXM5 `sm_90a` Pareto frontier (`workload.yaml`) | TFLOP/s & GB/s | **Pending Databricks validation** | NVIDIA H100 SXM5 80GB |

## Explorer Preview

![proofmark Roofline and PTX Proof Explorer](docs/web-explorer.png)

## Documentation

- [`CONTRACT.md`](CONTRACT.md) — Hard proof obligations `PO-01`..`PO-06`
- [`docs/INVARIANTS.md`](docs/INVARIANTS.md) — Contract-to-theorem/test/canary traceability matrix
- [`docs/THEORY.md`](docs/THEORY.md) — Non-associative e-graphs, exact FMA witness, `(1+u)^depth`, axiom audit
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Multi-crate Rust/Lean/Python/React layout and cross-repo contracts
- [`docs/REPRODUCIBILITY.md`](docs/REPRODUCIBILITY.md) — Exact offline reproduction commands
- [`docs/DEVIATIONS.md`](docs/DEVIATIONS.md) — PyPI/npm naming (`proofmark-gpu`, `@david-engelmann/proofmark`) and verified pins

## License

Apache-2.0. See [`LICENSE`](LICENSE).
