# Architecture

`proofmark` is organized as a multi-crate Rust `edition = "2024"` workspace paired with a zero-Mathlib Lean `v4.36.0` proof engine, a Python/Triton package (`proofmark-gpu`), and a React 19 Roofline & PTX Proof Explorer (`web/`).

## Component Map

| Path | Language / Pin | Unsafe Policy | Responsibility |
| :--- | :--- | :--- | :--- |
| `crates/proofmark-ptx` | Rust 2024 | `#![forbid(unsafe_code)]` | Zero-copy PTX ISA 8.x parser (`sm_80` / `sm_90a`) and SSA / register-provenance / loop-summary lifter emitting `KernelIR` JSON |
| `crates/proofmark-egraph` | Rust 2024 + `egglog = "3.0.0"` | `#![forbid(unsafe_code)]` | Non-associative `FloatTree` e-graph superoptimizer, closed-loop Lean counterexample ban injection, PTX synthesis, analytical Hopper roofline model |
| `crates/proofmark-lean` | Rust 2024 | `#![forbid(unsafe_code)]` | Fail-closed subprocess bridge to Lean `proofmark-verify` and `AuditAxioms.lean` `#print axioms` checker |
| `crates/proofmark-cert` | Rust 2024 + `ed25519-dalek = "2.1"` + `sha2 = "0.10"` | `#![forbid(unsafe_code)]` | RFC 8785 JCS canonicalization, SHA-256 binding, Ed25519 signing/verification, non-vacuity and axiom policy gates |
| `crates/proofmark-arrow` | Rust 2024 + `arrow = "60.2"` | `#![forbid(unsafe_code)]` | Canonical `proofmark.roofline_cert.v1` Arrow schema builder and IPC writer/reader for `panegrid` |
| `crates/proofmark-cli` | Rust 2024 | `#![forbid(unsafe_code)]` | `proofmark` CLI (`parse`, `verify`, `certify`, `optimize`, `canary`, `flagship`, `export-roofline`, `keygen`, `bench-cpu`) |
| `crates/proofmark-py` | Rust 2024 + `pyo3 = "0.30.1"` + `pyo3-arrow = "0.21.0"` | Safe PyO3 wrappers | Python native module `proofmark_gpu._proofmark` exporting zero-copy Arrow `PyRecordBatch` (PyCapsule) |
| `lean/` | Lean `v4.36.0` (0 Mathlib) | 0 `sorry`, 0 `native_decide` | Formal proofs for `PO-01`..`PO-06`, 6 flagship theorems, `proofmark-verify` executable, `AuditAxioms.lean` |
| `python/proofmark_gpu` | Python 3.11+ / Triton + NumPy | CPU fallback built in | Drop-in certified kernels (`selective_ssm_associative_scan`, `rolling_lob_ofi_imbalance`) for `chronicle-impact` + cert verifier |
| `web/` | React 19 + TypeScript 5.7 + Vite 6 | Strict TS | Static Roofline & PTX Proof Explorer deployed to GitHub Pages |

## Cross-Repository Contracts

- **`proofmark` -> `chronicle-impact`**: exports `selective_ssm_associative_scan` and `rolling_lob_ofi_imbalance` Python/Triton modules (with bitwise batch-invariant CPU fallback) plus signed `.proofmark.json` certificates in `artifacts/certs/`.
- **`proofmark` -> `panegrid`**: exports `proofmark.roofline_cert.v1` Arrow IPC files (`artifacts/roofline_analytical.arrow`) and zero-copy `PyRecordBatch` objects via `proofmark_gpu.export_roofline_arrow()`.
