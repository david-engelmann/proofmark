"""Tests for RFC 8785 certificate verification and tamper rejection."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

import pytest

from proofmark_gpu.certs import (
    canonicalize_json,
    verify_certificate_file,
    verify_kernel_certificate,
)

REPO_ROOT = Path(__file__).resolve().parent.parent


def _make_sample_cert(tmp_path: Path, ptx_bytes: bytes = b"// sample ptx\n") -> tuple[Path, Path]:
    witness = {
        "b": 37,
        "m": 129,
        "n": 257,
        "k": 513,
        "tp_degree": 2,
        "block_dim_x": 128,
    }
    witness_hash = hashlib.sha256(canonicalize_json(witness).encode("utf-8")).hexdigest()
    payload = {
        "schema": "proofmark.cert.v1",
        "kernel_id": "rmsnorm_bi",
        "source_hash": hashlib.sha256(ptx_bytes).hexdigest(),
        "ptx_sha256": hashlib.sha256(ptx_bytes).hexdigest(),
        "sm_target": "sm_90a",
        "lean_theorem_digest": "0" * 64,
        "precondition_witness": witness,
        "precondition_witness_hash": witness_hash,
        "tree_signature": "bfly_tree_d7_fma",
        "tree_depth": 7,
        "fp_format": "fp32",
        "error_bound_formula": "(1 + 2^-24)^7",
        "obligations_passed": ["PO-01", "PO-02", "PO-03", "PO-04", "PO-05", "PO-06"],
        "axioms_used": ["propext", "Classical.choice", "Quot.sound"],
    }
    jcs_sha = hashlib.sha256(canonicalize_json(payload).encode("utf-8")).hexdigest()
    cert = {
        "payload": payload,
        "payload_jcs_sha256": jcs_sha,
        "public_key_hex": "0" * 64,
        "signature_hex": "0" * 128,
    }
    ptx_path = tmp_path / "k.ptx"
    cert_path = tmp_path / "k.proofmark.json"
    ptx_path.write_bytes(ptx_bytes)
    cert_path.write_text(json.dumps(cert), encoding="utf-8")
    return cert_path, ptx_path


def test_accepts_valid_digest_bundle(tmp_path: Path) -> None:
    cert_path, ptx_path = _make_sample_cert(tmp_path)
    loaded = verify_certificate_file(cert_path, ptx_path)
    assert loaded["payload"]["kernel_id"] == "rmsnorm_bi"


def test_rejects_sorry_axiom(tmp_path: Path) -> None:
    cert_path, ptx_path = _make_sample_cert(tmp_path)
    data = json.loads(cert_path.read_text(encoding="utf-8"))
    data["payload"]["axioms_used"].append("sorryAx")
    data["payload_jcs_sha256"] = hashlib.sha256(
        canonicalize_json(data["payload"]).encode("utf-8")
    ).hexdigest()
    cert_path.write_text(json.dumps(data), encoding="utf-8")
    with pytest.raises(ValueError, match="forbidden axiom"):
        verify_certificate_file(cert_path, ptx_path)


def test_rejects_tampered_ptx_bytes(tmp_path: Path) -> None:
    cert_path, ptx_path = _make_sample_cert(tmp_path)
    ptx_path.write_bytes(b"// mutated ptx\n")
    with pytest.raises(ValueError, match="PTX SHA-256 mismatch"):
        verify_certificate_file(cert_path, ptx_path)


def test_rejects_divisible_vacuous_witness(tmp_path: Path) -> None:
    cert_path, ptx_path = _make_sample_cert(tmp_path)
    data = json.loads(cert_path.read_text(encoding="utf-8"))
    data["payload"]["precondition_witness"]["m"] = 128
    data["payload"]["precondition_witness_hash"] = hashlib.sha256(
        canonicalize_json(data["payload"]["precondition_witness"]).encode("utf-8")
    ).hexdigest()
    data["payload_jcs_sha256"] = hashlib.sha256(
        canonicalize_json(data["payload"]).encode("utf-8")
    ).hexdigest()
    cert_path.write_text(json.dumps(data), encoding="utf-8")
    with pytest.raises(ValueError, match="non-vacuity"):
        verify_certificate_file(cert_path, ptx_path)


def test_verifies_exported_release_certificates_if_present() -> None:
    cert_dir = REPO_ROOT / "artifacts" / "certs"
    if not cert_dir.exists():
        pytest.skip("release certs not exported yet")
    certs = sorted(cert_dir.glob("*.proofmark.json"))
    assert len(certs) >= 6
    for cert_file in certs:
        loaded = verify_certificate_file(cert_file)
        assert loaded["payload"]["schema"] == "proofmark.cert.v1"


def test_verify_kernel_certificate_helper() -> None:
    cert_dir = REPO_ROOT / "artifacts" / "certs"
    if not cert_dir.exists():
        pytest.skip("release certs not exported yet")
    for kernel_id in ("selective_ssm_associative_scan", "rolling_lob_ofi_imbalance"):
        loaded = verify_kernel_certificate(kernel_id)
        assert loaded["payload"]["kernel_id"] == kernel_id
        assert loaded["payload"]["schema"] == "proofmark.cert.v1"
    with pytest.raises(FileNotFoundError):
        verify_kernel_certificate("nonexistent_kernel")
