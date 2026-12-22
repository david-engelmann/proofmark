# Changelog

All notable changes to `proofmark` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-22

### Added
- Zero-copy PTX ISA 8.x (`sm_80` / `sm_90a`) parser and SSA/loop-summary lifter (`proofmark-ptx`) supporting Triton and `nvcc --ptx` inputs.
- Non-associative IEEE-754 `FloatTree` e-graph superoptimizer built on `egglog = "3.0.0"` (`proofmark-egraph`) with closed-loop Lean counterexample ban injection and analytical Hopper roofline modeling.
- Zero-Mathlib Lean `v4.36.0` verification library (`lean/`) formally discharging `PO-01` through `PO-06`, 6 flagship theorems, `proofmark-verify` CLI, and `AuditAxioms.lean` strict standard-axiom audit (banning `sorryAx`, `Lean.ofReduceBool`, `Lean.trustCompiler`, and custom axioms).
- Fail-closed RFC 8785 JCS + SHA-256 + Ed25519 certificate emitter and verifier (`proofmark-cert`) binding source hash, PTX SHA-256, SM target, Lean theorem digest, `(1 + u)^depth` error bound, and non-divisible `PreconditionWitness` `(B=37, M=129, N=257, K=513)`.
- Canonical `proofmark.roofline_cert.v1` Apache Arrow (`60.2`) IPC exporter (`proofmark-arrow`) and PyO3 `0.30.1` + `pyo3-arrow 0.21.0` zero-copy bindings (`proofmark-py`, distributed as `proofmark-gpu`).
- `proofmark` CLI (`parse`, `verify`, `certify`, `optimize`, `canary`, `flagship`, `export-roofline`, `keygen`, `bench-cpu`).
- 12-kernel `CanarySuite` defective PTX corpus (`c01_split_kv_tail_oob.ptx` through `c12_shared_bank_oob.ptx`) and 6 clean flagship PTX kernels (`rmsnorm_bi`, `gemm_fixed_tree`, `online_softmax_splitkv`, `selective_ssm_associative_scan`, `rolling_lob_ofi_imbalance`, `fused_rotary_ce_lse`).
- Drop-in Python/Triton kernels (`selective_ssm_associative_scan`, `rolling_lob_ofi_imbalance`) with bitwise batch-invariant CPU fallbacks.
- React 19 + TypeScript 5.7 Roofline & PTX Proof Explorer (`web/`) configured for static GitHub Pages deployment.
- H100 SXM5 `workload.yaml` benchmark specification (marked pending Databricks validation).
