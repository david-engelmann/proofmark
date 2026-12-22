use proofmark_arrow::build_roofline_batch;
use proofmark_cert::{ProofCertificate, verify_certificate as verify_cert_rs};
use proofmark_egraph::{analytical_hopper_roofline_rows, superoptimize_kernel};
use proofmark_lean::verify_kernel_ir;
use proofmark_ptx::parse_and_lift;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3_arrow::PyRecordBatch;

#[pyfunction]
fn parse_ptx(src: &str) -> PyResult<String> {
    let ir = parse_and_lift(src).map_err(|e| PyValueError::new_err(e.to_string()))?;
    serde_json::to_string(&ir).map_err(|e| PyValueError::new_err(e.to_string()))
}

#[pyfunction]
fn verify_ptx(src: &str) -> PyResult<String> {
    let ir = parse_and_lift(src).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let verdict = verify_kernel_ir(&ir, None).map_err(|e| PyValueError::new_err(e.to_string()))?;
    serde_json::to_string(&verdict).map_err(|e| PyValueError::new_err(e.to_string()))
}

#[pyfunction]
#[pyo3(signature = (cert_json, ptx_src=None))]
fn verify_certificate(cert_json: &str, ptx_src: Option<&str>) -> PyResult<bool> {
    let cert: ProofCertificate =
        serde_json::from_str(cert_json).map_err(|e| PyValueError::new_err(e.to_string()))?;
    verify_cert_rs(&cert, ptx_src.map(str::as_bytes))
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok(true)
}

#[pyfunction]
fn optimize_kernel(kernel_id: &str) -> PyResult<String> {
    let res =
        superoptimize_kernel(kernel_id, None).map_err(|e| PyValueError::new_err(e.to_string()))?;
    serde_json::to_string(&res).map_err(|e| PyValueError::new_err(e.to_string()))
}

/// Export canonical `proofmark.roofline_cert.v1` as a zero-copy Arrow PyRecordBatch
/// supporting the Arrow PyCapsule interface (`__arrow_c_array__`).
#[pyfunction]
fn export_roofline_arrow() -> PyResult<PyRecordBatch> {
    let rows = analytical_hopper_roofline_rows();
    let batch = build_roofline_batch(
        &rows,
        "analytical_hopper_model_pending_databricks_validation",
    )
    .map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok(PyRecordBatch::new(batch))
}

#[pymodule]
fn _proofmark(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(parse_ptx, m)?)?;
    m.add_function(wrap_pyfunction!(verify_ptx, m)?)?;
    m.add_function(wrap_pyfunction!(verify_certificate, m)?)?;
    m.add_function(wrap_pyfunction!(optimize_kernel, m)?)?;
    m.add_function(wrap_pyfunction!(export_roofline_arrow, m)?)?;
    Ok(())
}
