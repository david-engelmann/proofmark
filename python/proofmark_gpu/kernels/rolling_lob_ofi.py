"""Certified batch-invariant RollingLOBImbalance (fixed-tree L3 OFI feature kernel).

Computes exact fixed-depth binary-tree reduction over L1..L10 bid/ask depth deltas
for each (batch, event) independently so row outputs are invariant to batch size B.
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


def _fixed_binary_sum_f32(values: np.ndarray) -> np.float32:
    """Pairwise fixed binary-tree float32 sum (non-associative, depth ceil(log2(N)))."""
    arr = np.asarray(values, dtype=np.float32).reshape(-1)
    if arr.size == 0:
        return np.float32(0.0)
    pow2 = 1 << (arr.size - 1).bit_length()
    buf = np.zeros(pow2, dtype=np.float32)
    buf[: arr.size] = arr
    width = pow2
    while width > 1:
        half = width // 2
        next_buf = np.empty(half, dtype=np.float32)
        for i in range(half):
            next_buf[i] = np.float32(buf[2 * i] + buf[2 * i + 1])
        buf = next_buf
        width = half
    return np.float32(buf[0])


def _cpu_rolling_lob_ofi(
    bid_depths: np.ndarray,
    ask_depths: np.ndarray,
    window: int,
) -> np.ndarray:
    """Fixed-tree rolling Order-Flow Imbalance across (B, T, L) depth snapshots."""
    bid = np.asarray(bid_depths, dtype=np.float32)
    ask = np.asarray(ask_depths, dtype=np.float32)
    if bid.shape != ask.shape or bid.ndim != 3:
        raise ValueError(f"expected matching 3D (B, T, L) arrays, got {bid.shape} and {ask.shape}")
    if window < 1:
        raise ValueError("window must be >= 1")

    batch, steps, _levels = bid.shape
    out = np.zeros((batch, steps), dtype=np.float32)
    for b in range(batch):
        level_ofi = np.empty(steps, dtype=np.float32)
        for t in range(steps):
            delta = (bid[b, t] - ask[b, t]).astype(np.float32)
            level_ofi[t] = _fixed_binary_sum_f32(delta)
        for t in range(steps):
            lo = max(0, t - window + 1)
            out[b, t] = _fixed_binary_sum_f32(level_ofi[lo : t + 1])
    return out


if _HAS_TRITON:

    @triton.jit
    def _rolling_lob_ofi_kernel(
        bid_ptr,
        ask_ptr,
        out_ptr,
        steps,
        levels,
        BLOCK: tl.constexpr,
    ):
        pid_b = tl.program_id(0)
        pid_t = tl.program_id(1)
        offs = tl.arange(0, BLOCK)
        mask = offs < levels
        base = (pid_b.to(tl.int64) * steps.to(tl.int64) + pid_t.to(tl.int64)) * levels.to(tl.int64)
        b_val = tl.load(bid_ptr + base + offs.to(tl.int64), mask=mask, other=0.0).to(tl.float32)
        a_val = tl.load(ask_ptr + base + offs.to(tl.int64), mask=mask, other=0.0).to(tl.float32)
        diff = b_val - a_val
        ofi = tl.sum(diff, axis=0)
        tl.store(out_ptr + pid_b.to(tl.int64) * steps.to(tl.int64) + pid_t.to(tl.int64), ofi)

    @triton.jit
    def _rolling_lob_ofi_window_kernel(
        level_ofi_ptr,
        out_ptr,
        steps,
        window,
        BLOCK: tl.constexpr,
    ):
        pid_b = tl.program_id(0)
        pid_t = tl.program_id(1)
        offs = tl.arange(0, BLOCK)
        win_len = tl.minimum(pid_t + 1, window)
        start = pid_t + 1 - win_len
        idx = start + offs
        mask = offs < win_len
        base = pid_b.to(tl.int64) * steps.to(tl.int64)
        vals = tl.load(level_ofi_ptr + base + idx.to(tl.int64), mask=mask, other=0.0).to(
            tl.float32
        )
        total = tl.sum(vals, axis=0)
        tl.store(out_ptr + base + pid_t.to(tl.int64), total)


def rolling_lob_ofi_imbalance(
    bid_depths: np.ndarray,
    ask_depths: np.ndarray,
    *,
    window: int = 4,
    backend: str = "auto",
) -> np.ndarray:
    """Compute batch-invariant rolling L3 Order-Flow Imbalance.

    Uses Triton on CUDA GPUs when available, otherwise falls back to the exact
    fixed binary-tree CPU float32 implementation.
    """
    use_triton = (
        backend == "triton"
        or (backend == "auto" and _HAS_TRITON and torch.cuda.is_available())
    )
    if use_triton:
        if not _HAS_TRITON:
            raise RuntimeError("Triton backend requested but torch/triton is not installed")
        if window < 1:
            raise ValueError("window must be >= 1")
        bid_t = torch.as_tensor(bid_depths, dtype=torch.float32, device="cuda").contiguous()
        ask_t = torch.as_tensor(ask_depths, dtype=torch.float32, device="cuda").contiguous()
        if bid_t.shape != ask_t.shape or bid_t.ndim != 3:
            raise ValueError(
                f"expected matching 3D (B, T, L) arrays, got {tuple(bid_t.shape)} and {tuple(ask_t.shape)}"
            )
        batch, steps, levels = bid_t.shape
        level_ofi_t = torch.empty((batch, steps), dtype=torch.float32, device="cuda")
        block = triton.next_power_of_2(max(levels, 32))
        _rolling_lob_ofi_kernel[(batch, steps)](bid_t, ask_t, level_ofi_t, steps, levels, BLOCK=block)
        if window == 1:
            return level_ofi_t.cpu().numpy()
        out_t = torch.empty((batch, steps), dtype=torch.float32, device="cuda")
        win_block = triton.next_power_of_2(max(window, 32))
        _rolling_lob_ofi_window_kernel[(batch, steps)](
            level_ofi_t, out_t, steps, window, BLOCK=win_block
        )
        return out_t.cpu().numpy()

    return _cpu_rolling_lob_ofi(bid_depths, ask_depths, window)
