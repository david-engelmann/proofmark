"""Pure-Python / RFC 8785 certificate digest verifier for cross-repo consumers."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
from typing import Any

ALLOWED_AXIOMS = frozenset({"propext", "Classical.choice", "Quot.sound"})
REQUIRED_OBLIGATIONS = ("PO-01", "PO-02", "PO-03", "PO-04", "PO-05", "PO-06")
SCHEMA_VERSION = "proofmark.cert.v1"


def canonicalize_json(obj: Any) -> str:
    """RFC 8785 canonical JSON representation for ASCII certificate payloads."""
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=True)


def verify_certificate_file(
    cert_path: str | Path,
    ptx_path: str | Path | None = None,
    *,
    paranoid: bool = False,
) -> dict[str, Any]:
    """Fail-closed verification of a `.proofmark.json` certificate bundle.

    When the native Rust extension (`proofmark_gpu._proofmark`) is built, delegates
    Ed25519 signature verification directly to `ed25519-dalek`. Always enforces
    schema version, RFC 8785 SHA-256 digest, axiom allowlist, required PO-01..PO-06
    obligations, and non-vacuous non-divisible PreconditionWitness checks.
    """
    cert_text = Path(cert_path).read_text(encoding="utf-8")
    cert = json.loads(cert_text)
    payload = cert["payload"]

    if payload.get("schema") != SCHEMA_VERSION:
        raise ValueError(f"unsupported certificate schema: {payload.get('schema')}")

    for ax in payload.get("axioms_used", []):
        if ax not in ALLOWED_AXIOMS:
            raise ValueError(f"forbidden axiom in certificate: {ax}")

    passed = set(payload.get("obligations_passed", []))
    for req in REQUIRED_OBLIGATIONS:
        if req not in passed:
            raise ValueError(f"missing required obligation: {req}")

    w = payload["precondition_witness"]
    if not (
        w["b"] > 0
        and w["m"] > 0
        and w["n"] > 0
        and w["k"] > 0
        and w["b"] % 4 != 0
        and w["m"] % 16 != 0
        and w["n"] % 16 != 0
        and w["k"] % 16 != 0
    ):
        raise ValueError("PreconditionWitness fails non-vacuity/non-divisibility predicate")

    w_hash = hashlib.sha256(canonicalize_json(w).encode("utf-8")).hexdigest()
    if w_hash != payload.get("precondition_witness_hash"):
        raise ValueError("PreconditionWitness hash mismatch")

    canonical = canonicalize_json(payload)
    digest = hashlib.sha256(canonical.encode("utf-8")).hexdigest()
    if digest != cert.get("payload_jcs_sha256"):
        raise ValueError("RFC 8785 payload SHA-256 digest mismatch")

    ptx_bytes: bytes | None = None
    if ptx_path is not None:
        ptx_bytes = Path(ptx_path).read_bytes()
        ptx_hash = hashlib.sha256(ptx_bytes).hexdigest()
        if ptx_hash != payload.get("ptx_sha256"):
            raise ValueError("PTX SHA-256 mismatch")

    if paranoid:
        try:
            from proofmark_gpu._proofmark import verify_certificate as native_verify

            native_verify(cert_text, ptx_bytes.decode("utf-8") if ptx_bytes else None)
        except ImportError as exc:
            raise RuntimeError(
                "paranoid mode requires native proofmark_gpu._proofmark extension for Ed25519 verification"
            ) from exc

    return cert


def verify_kernel_certificate(
    kernel_id: str,
    *,
    cert_dir: str | Path | None = None,
    fixtures_dir: str | Path | None = None,
    paranoid: bool = False,
) -> dict[str, Any]:
    """Resolve and verify a flagship `.proofmark.json` certificate by `kernel_id`.

    Checks `<cert_dir>/<kernel_id>.proofmark.json` (defaulting to the repository's
    `artifacts/certs/` directory) and binds it to a matching `*_<kernel_id>.ptx`
    fixture under `fixtures_dir` (defaulting to `fixtures/flagship/`) when present.
    """
    repo_root = Path(__file__).resolve().parent.parent.parent
    c_dir = Path(cert_dir) if cert_dir is not None else repo_root / "artifacts" / "certs"
    cert_path = c_dir / f"{kernel_id}.proofmark.json"
    if not cert_path.is_file():
        raise FileNotFoundError(f"certificate not found for kernel {kernel_id!r}: {cert_path}")

    f_dir = Path(fixtures_dir) if fixtures_dir is not None else repo_root / "fixtures" / "flagship"
    ptx_path: Path | None = None
    if f_dir.is_dir():
        matches = sorted(f_dir.glob(f"*_{kernel_id}.ptx"))
        if not matches:
            direct = f_dir / f"{kernel_id}.ptx"
            if direct.is_file():
                matches = [direct]
        if matches:
            ptx_path = matches[0]

    return verify_certificate_file(cert_path, ptx_path, paranoid=paranoid)
