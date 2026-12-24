"""proofmark-gpu: proof-gated non-associative e-graph GPU kernel superoptimization.

Provides drop-in certified batch-invariant kernels (with deterministic CPU
reference fallbacks when Triton/CUDA hardware is unavailable) and fail-closed
RFC 8785 + SHA-256 + Ed25519 certificate verification backed by Rust and Lean 4.
"""

from __future__ import annotations

__version__ = "0.1.0"

from proofmark_gpu.certs import verify_certificate_file, verify_kernel_certificate
from proofmark_gpu.kernels.rolling_lob_ofi import rolling_lob_ofi_imbalance
from proofmark_gpu.kernels.selective_ssm_scan import selective_ssm_associative_scan

try:
    from proofmark_gpu._proofmark import (
        export_roofline_arrow,
        optimize_kernel,
        parse_ptx,
        verify_certificate,
        verify_ptx,
    )
    HAS_NATIVE_EXT = True
except ImportError:
    HAS_NATIVE_EXT = False

    def parse_ptx(*args, **kwargs):  # type: ignore[no-untyped-def]
        raise RuntimeError("proofmark_gpu._proofmark native extension is not built")

    def verify_ptx(*args, **kwargs):  # type: ignore[no-untyped-def]
        raise RuntimeError("proofmark_gpu._proofmark native extension is not built")

    def verify_certificate(*args, **kwargs):  # type: ignore[no-untyped-def]
        raise RuntimeError("proofmark_gpu._proofmark native extension is not built")

    def optimize_kernel(*args, **kwargs):  # type: ignore[no-untyped-def]
        raise RuntimeError("proofmark_gpu._proofmark native extension is not built")

    def export_roofline_arrow(*args, **kwargs):  # type: ignore[no-untyped-def]
        raise RuntimeError("proofmark_gpu._proofmark native extension is not built")

__all__ = [
    "__version__",
    "HAS_NATIVE_EXT",
    "parse_ptx",
    "verify_ptx",
    "verify_certificate",
    "verify_certificate_file",
    "verify_kernel_certificate",
    "optimize_kernel",
    "export_roofline_arrow",
    "selective_ssm_associative_scan",
    "rolling_lob_ofi_imbalance",
]
