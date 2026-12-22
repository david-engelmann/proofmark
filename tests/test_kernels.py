"""Tests for certified batch-invariant flagship kernels (CPU reference fallback)."""

from __future__ import annotations

import numpy as np
import pytest

from proofmark_gpu.kernels.rolling_lob_ofi import rolling_lob_ofi_imbalance
from proofmark_gpu.kernels.selective_ssm_scan import selective_ssm_associative_scan


def _naive_affine_scan_row(a: np.ndarray, x: np.ndarray) -> np.ndarray:
    h = np.zeros_like(x, dtype=np.float64)
    acc = 0.0
    for t in range(len(x)):
        acc = float(a[t]) * acc + float(x[t])
        h[t] = acc
    return h


def test_selective_ssm_matches_fp64_reference_on_non_divisible_shapes() -> None:
    rng = np.random.default_rng(42)
    a = rng.uniform(0.5, 0.99, size=(37, 129)).astype(np.float32)
    x = rng.normal(0.0, 1.0, size=(37, 129)).astype(np.float32)

    out = selective_ssm_associative_scan(a, x, backend="cpu")
    assert out.shape == (37, 129)
    assert out.dtype == np.float32
    assert np.all(np.isfinite(out))

    for row in (0, 13, 36):
        ref = _naive_affine_scan_row(a[row], x[row])
        np.testing.assert_allclose(out[row], ref, rtol=1e-4, atol=1e-4)


def test_selective_ssm_is_bitwise_batch_invariant() -> None:
    rng = np.random.default_rng(123)
    full_a = rng.uniform(0.4, 0.98, size=(128, 73)).astype(np.float32)
    full_x = rng.normal(0.0, 1.0, size=(128, 73)).astype(np.float32)

    ref_row0 = selective_ssm_associative_scan(full_a[:1], full_x[:1], backend="cpu")[0]
    for b in (2, 7, 37, 64, 128):
        out_b = selective_ssm_associative_scan(full_a[:b], full_x[:b], backend="cpu")
        assert np.array_equal(out_b[0].view(np.uint32), ref_row0.view(np.uint32))


def test_rolling_lob_ofi_matches_reference_and_is_batch_invariant() -> None:
    rng = np.random.default_rng(7)
    bid = rng.uniform(10.0, 500.0, size=(37, 29, 10)).astype(np.float32)
    ask = rng.uniform(10.0, 500.0, size=(37, 29, 10)).astype(np.float32)

    out_full = rolling_lob_ofi_imbalance(bid, ask, window=5, backend="cpu")
    out_single = rolling_lob_ofi_imbalance(bid[:1], ask[:1], window=5, backend="cpu")

    assert out_full.shape == (37, 29)
    assert np.all(np.isfinite(out_full))
    # Bitwise batch invariance across B=1 vs B=37 (PO-04).
    assert np.array_equal(out_full[0].view(np.uint32), out_single[0].view(np.uint32))

    # Numerical check against fp64 reference sum.
    for t in (0, 4, 17, 28):
        lo = max(0, t - 4)
        expected = float(np.sum(bid[0, lo : t + 1].astype(np.float64) - ask[0, lo : t + 1].astype(np.float64)))
        np.testing.assert_allclose(out_full[0, t], expected, rtol=1e-5, atol=1e-3)


def test_kernel_input_validation() -> None:
    with pytest.raises(ValueError, match="matching 2D"):
        selective_ssm_associative_scan(np.zeros((2, 3)), np.zeros((2, 4)), backend="cpu")
    with pytest.raises(ValueError, match="window"):
        rolling_lob_ofi_imbalance(np.zeros((1, 2, 3)), np.zeros((1, 2, 3)), window=0, backend="cpu")
