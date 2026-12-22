# Security Policy

## Reporting a Vulnerability

If you discover a soundness bug in the Lean proofs, a bypass in the PTX lifter or certificate verifier, a signature/digest flaw in `proofmark-cert`, or a dependency vulnerability, please **do not** open a public issue.

Instead, report it privately via GitHub Security Advisories at:
https://github.com/david-engelmann/proofmark/security/advisories/new

Include:
- Affected component and commit hash
- Minimal reproducing `.ptx` input, `.proofmark.json` certificate, or Lean file
- Expected vs. actual verification verdict and exit code

## Security Guarantees & Threat Model

- `proofmark verify --paranoid` fails closed (exit code `2`) on missing executables, malformed JSON, digest/signature mismatches, forbidden Lean axioms, or vacuous preconditions.
- `proofmark-ptx`, `proofmark-egraph`, `proofmark-lean`, `proofmark-cert`, `proofmark-arrow`, and `proofmark-cli` compile with `#![forbid(unsafe_code)]`.
- Private Ed25519 signing keys are never committed to the repository (`*.pem` is gitignored).
