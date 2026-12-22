# Reproducibility Guide

## Local Offline Gate (`$0` Cloud Cost)

No NVIDIA GPU or cloud credits are required to verify all formal proofs, canary convictions, Rust/Python unit tests, and the React 19 web build.

### Prerequisites

- Rust `1.88+` via `rustup` (tested on `1.100.0`; ensure `$HOME/.cargo/bin` precedes Homebrew Rust if present)
- `cargo-deny` (optional, automatically invoked by `scripts/verify_gate.sh` when installed)
- Lean `v4.36.0` via `elan` (`lean/lean-toolchain` pins `leanprover/lean4:v4.36.0`)
- Python `3.11+` and `uv` (tested on CPython `3.12`)
- Node.js `20+` and `pnpm`

### Running the Full Gate

```bash
git clone https://github.com/david-engelmann/proofmark.git
cd proofmark
export PATH="$HOME/.cargo/bin:$HOME/.elan/bin:$PATH"
./scripts/verify_gate.sh
```

### Reproducing Individual Checks

```bash
# Lean 4 proof library + axiom audit + 6 flagship self-test
cd lean
lake build
lake env lean AuditAxioms.lean > /tmp/proofmark_axioms.txt
lake exe proofmark-verify --audit-axioms /tmp/proofmark_axioms.txt
lake exe proofmark-verify --self-test
cd ..

# Convict all 12 CanarySuite defective PTX kernels (each exits 2 under verify)
cargo run -p proofmark -- canary

# Run closed-loop egglog 3.0.0 + Lean v4.36.0 superoptimizer
cargo run -p proofmark -- optimize rmsnorm_bi

# Certify all 6 flagships, export Arrow IPC + web JSON bundle
cargo run -p proofmark -- flagship --web-json web/src/data/bundle.json

# Paranoid certificate + axiom re-verification (exits 0 on pass, 2 on failure)
cargo run -p proofmark -- verify fixtures/flagship/01_rmsnorm_bi.ptx \
  --cert artifacts/certs/rmsnorm_bi.proofmark.json --paranoid

# Local CPU latency benchmark (no GPU numbers fabricated)
cargo run --release -p proofmark -- bench-cpu --iters 50
```

## Hopper H100 (`sm_90a`) Validation

`workload.yaml` defines the H100 SXM5 Pareto benchmark suite. All Hopper TFLOP/s and HBM3 GB/s figures currently in the repository and web explorer are labeled **analytical model — pending Databricks validation**. Execute `workload.yaml` on an H100 node only when GPU budget is approved.
