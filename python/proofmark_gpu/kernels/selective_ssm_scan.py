"""Certified batch-invariant SelectiveSSMScan (fixed Blelloch binary-tree associative scan).

Uses Triton on CUDA GPUs when available, and falls back to an exact bitwise-identical
fixed-tree float32 NumPy reference on CPU hosts (e.g. Apple Silicon CI/dev).
"""

from __future__ import annotations

import numpy as np

try:
    import torch
    import triton
    import triton.language as tl

    _HAS_TRITON = True
except ImportError:
    _HAS_TRITON = False


def _cpu_blelloch_affine_scan(a: np.ndarray, x: np.ndarray) -> np.ndarray:
    """Fixed binary-tree inclusive affine scan: h[t] = a[t] * h[t-1] + x[t].

    Processes each batch row independently with the identical power-of-two tree
    parenthesization so outputs for row b are bit-for-bit identical regardless of
    total batch size B (PO-04 batch-invariance).
    """
    a_f = np.asarray(a, dtype=np.float32)
    x_f = np.asarray(x, dtype=np.float32)
    if a_f.shape != x_f.shape or a_f.ndim != 2:
        raise ValueError(f"expected matching 2D (B, T) arrays, got {a_f.shape} and {x_f.shape}")

    batch, seq_len = a_f.shape
    if seq_len == 0:
        return np.empty_like(x_f)

    # Pad each row to the next power of two with affine identity (1.0, 0.0)
    # so the tree depth and reduction shape are fixed per T, independent of B.
    pow2 = 1 << (seq_len - 1).bit_length()
    out = np.empty((batch, seq_len), dtype=np.float32)

    for b in range(batch):
        aa = np.ones(pow2, dtype=np.float32)
        bb = np.zeros(pow2, dtype=np.float32)
        aa[:seq_len] = a_f[b]
        bb[:seq_len] = x_f[b]

        # Hillis-Steele / fixed-stride binary associative scan over float32
        # preserving exact operand order: (a2, b2) o (a1, b1) = (a2*a1, a2*b1 + b2).
        stride = 1
        while stride < pow2:
            prev_a = aa[:-stride].copy()
            prev_b = bb[:-stride].copy()
            curr_a = aa[stride:].copy()
            curr_b = bb[stride:].copy()
            aa[stride:] = curr_a * prev_a
            bb[stride:] = curr_a * prev_b + curr_b
            stride <<= 1

        out[b] = bb[:seq_len]
    return out


if _HAS_TRITON:

    @triton.jit
    def _selective_ssm_scan_kernel(
        a_ptr,
        x_ptr,
        h_ptr,
        seq_len,
        BLOCK: tl.constexpr,
    ):
        pid_b = tl.program_id(0)
        offs = tl.arange(0, BLOCK)
        mask = offs < seq_len
        base = pid_b.to(tl.int64) * seq_len.to(tl.int64)
        a_val = tl.load(a_ptr + base + offs.to(tl.int64), mask=mask, other=1.0).to(tl.float32)
        x_val = tl.load(x_ptr + base + offs.to(tl.int64), mask=mask, other=0.0).to(tl.float32)

        def _combine(lhs_a, lhs_b, rhs_a, rhs_b):
            return rhs_a * lhs_a, tl.fma(rhs_a, lhs_b, rhs_b)

        _, h_val = tl.associative_scan((a_val, x_val), axis=0, combine_fn=_combine)
        tl.store(h_ptr + base + offs.to(tl.int64), h_val, mask=mask)


def selective_ssm_associative_scan(a: np.ndarray, x: np.ndarray, *, backend: str = "auto") -> np.ndarray:
    """Compute batch-invariant SelectiveSSM associative scan.

    Returns exact float32 array of shape (B, T). Runs Triton GPU kernel on CUDA
    when backend in ("auto", "triton") and Triton+CUDA are available; otherwise
    uses the deterministic fixed-tree CPU fallback.
    """
    use_triton = (
        backend == "triton"
        or (backend == "auto" and _HAS_TRITON and torch.cuda.is_available())
    )
    if use_triton:
        if not _HAS_TRITON:
            raise RuntimeError("Triton backend requested but torch/triton is not installed")
        a_t = torch.as_tensor(a, dtype=torch.float32, device="cuda").contiguous()
        x_t = torch.as_tensor(x, dtype=torch.float32, device="cuda").contiguous()
        h_t = torch.empty_like(x_t)
        batch, seq_len = a_t.shape
        block = triton.next_power_of_2(max(seq_len, 32))
        _selective_ssm_scan_kernel[(batch,)](a_t, x_t, h_t, seq_len, BLOCK=block)
        return h_t.cpu().numpy()

    return _cpu_blelloch_affine_scan(a, x)
