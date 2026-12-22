# Contributing to `proofmark`

Thank you for contributing! All code in this repository is licensed under `Apache-2.0`.

## Development Setup

1. Install Rust `1.88+` via `rustup`, Lean `v4.36.0` via `elan`, Python `3.11+` (`uv`), and Node.js `20+` (`pnpm`).
2. Enable the repository git hooks (do not bypass with `--no-verify`):

```bash
git config core.hooksPath .githooks
```

3. Run the complete offline verification gate before opening a PR:

```bash
./scripts/verify_gate.sh
```

## Engineering Rules

- **ASCII-only source:** Keep `.rs`, `.lean`, `.ml`, and `.mli` files strictly ASCII.
- **No proof shortcuts:** Never introduce `sorry`, `admit`, `sorryAx`, `native_decide`, or custom `axiom` declarations in Lean proofs.
- **No `unsafe` in compiler/lifter/verifier crates:** Preserve `#![forbid(unsafe_code)]`.
- **Honest benchmarks:** Label analytical GPU projections clearly as pending hardware validation; never commit projected figures as measurements.
- **Conventional commits:** Use `feat:`, `fix:`, `docs:`, `test:`, `chore:`, or `ci:`.
