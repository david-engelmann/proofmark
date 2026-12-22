## Summary

<!-- Briefly describe the change and which proof obligation(s) or contract it touches. -->

## Checklist

- [ ] `./scripts/verify_gate.sh` passes locally
- [ ] ASCII-only source maintained for `.rs` / `.lean` files
- [ ] Zero `sorry` / `admit` / `sorryAx` / `native_decide` / custom axioms in Lean proofs
- [ ] `docs/INVARIANTS.md` updated if proof obligations or tests changed
- [ ] No fabricated GPU benchmark numbers added (analytical projections labeled pending hardware validation)
