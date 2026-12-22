"""Integration tests for the native PyO3 0.30.1 + pyo3-arrow 0.21.0 extension."""

from __future__ import annotations

import json
from pathlib import Path

import pyarrow as pa
import pytest

import proofmark_gpu

REPO_ROOT = Path(__file__).resolve().parent.parent
FLAGSHIP_RMSNORM = REPO_ROOT / "fixtures" / "flagship" / "01_rmsnorm_bi.ptx"
CERT_RMSNORM = REPO_ROOT / "artifacts" / "certs" / "rmsnorm_bi.proofmark.json"
LEAN_VERIFIER = REPO_ROOT / "lean" / ".lake" / "build" / "bin" / "proofmark-verify"

pytestmark = pytest.mark.skipif(
    not proofmark_gpu.HAS_NATIVE_EXT,
    reason="proofmark_gpu._proofmark native extension is not built",
)


def test_native_parse_ptx_and_verify_certificate() -> None:
    ptx_src = FLAGSHIP_RMSNORM.read_text(encoding="utf-8")
    ir = json.loads(proofmark_gpu.parse_ptx(ptx_src))
    assert ir["kernel_id"] == "rmsnorm_bi"

    cert_json = CERT_RMSNORM.read_text(encoding="utf-8")
    assert proofmark_gpu.verify_certificate(cert_json, ptx_src) is True

    tampered = json.loads(cert_json)
    tampered["payload"]["tree_depth"] = tampered["payload"]["tree_depth"] + 1
    with pytest.raises(ValueError):
        proofmark_gpu.verify_certificate(json.dumps(tampered), ptx_src)


def test_native_export_roofline_arrow_pycapsule_schema() -> None:
    batch = pa.record_batch(proofmark_gpu.export_roofline_arrow())
    assert batch.num_rows == 54
    expected_fields = [
        ("kernel_id", pa.utf8()),
        ("variant", pa.utf8()),
        ("batch_size", pa.uint32()),
        ("arithmetic_intensity", pa.float32()),
        ("achieved_tflops", pa.float32()),
        ("hbm_gbps", pa.float32()),
        ("tree_depth", pa.uint16()),
        ("certified", pa.bool_()),
    ]
    actual_fields = [(field.name, field.type) for field in batch.schema]
    assert actual_fields == expected_fields

    metadata = batch.schema.metadata or {}
    combined_meta = " ".join(
        f"{k.decode('utf-8', 'ignore')}={v.decode('utf-8', 'ignore')}"
        for k, v in metadata.items()
    )
    assert "pending_databricks_validation" in combined_meta


@pytest.mark.skipif(
    not LEAN_VERIFIER.exists(),
    reason="Lean proofmark-verify binary is not built",
)
def test_native_verify_ptx_and_optimize_kernel(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.chdir(REPO_ROOT)
    ptx_src = FLAGSHIP_RMSNORM.read_text(encoding="utf-8")
    verdict = json.loads(proofmark_gpu.verify_ptx(ptx_src))
    assert verdict["certified"] is True
    assert verdict["kernel_id"] == "rmsnorm_bi"

    opt = json.loads(proofmark_gpu.optimize_kernel("rmsnorm_bi"))
    assert opt["winning_schedule"]["id"] == "rmsnorm_bi_certified_vec4"
    assert len(opt["rounds"]) == 5
    assert opt["rounds"][-1]["lean_certified"] is True
