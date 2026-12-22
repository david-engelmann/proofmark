#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use arrow::array::{
    BooleanArray, Float32Array, RecordBatch, StringArray, UInt16Array, UInt32Array,
};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::{FileWriter, StreamWriter};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const ROOFLINE_SCHEMA_ID: &str = "proofmark.roofline_cert.v1";

#[derive(Debug, Error)]
pub enum ArrowExportError {
    #[error("Arrow error: {0}")]
    Arrow(#[from] arrow::error::ArrowError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// One row of the canonical `proofmark.roofline_cert.v1` contract shared with `panegrid`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RooflineRow {
    pub kernel_id: String,
    pub variant: String,
    pub batch_size: u32,
    pub arithmetic_intensity: f32,
    pub achieved_tflops: f32,
    pub hbm_gbps: f32,
    pub tree_depth: u16,
    pub certified: bool,
}

/// Canonical schema matching CROSS_REPO_CONTRACTS.md:
/// (kernel_id: Utf8, variant: Utf8, batch_size: UInt32,
///  arithmetic_intensity: Float32, achieved_tflops: Float32,
///  hbm_gbps: Float32, tree_depth: UInt16, certified: Boolean)
pub fn roofline_schema(data_origin: &str) -> Arc<Schema> {
    let mut meta = HashMap::new();
    meta.insert("schema_id".to_string(), ROOFLINE_SCHEMA_ID.to_string());
    meta.insert("data_origin".to_string(), data_origin.to_string());
    meta.insert(
        "gpu_hardware_status".to_string(),
        "pending_databricks_validation".to_string(),
    );
    Arc::new(Schema::new_with_metadata(
        vec![
            Field::new("kernel_id", DataType::Utf8, false),
            Field::new("variant", DataType::Utf8, false),
            Field::new("batch_size", DataType::UInt32, false),
            Field::new("arithmetic_intensity", DataType::Float32, false),
            Field::new("achieved_tflops", DataType::Float32, false),
            Field::new("hbm_gbps", DataType::Float32, false),
            Field::new("tree_depth", DataType::UInt16, false),
            Field::new("certified", DataType::Boolean, false),
        ],
        meta,
    ))
}

pub fn build_roofline_batch(
    rows: &[RooflineRow],
    data_origin: &str,
) -> Result<RecordBatch, ArrowExportError> {
    let schema = roofline_schema(data_origin);
    let kernel_id = StringArray::from(
        rows.iter()
            .map(|r| r.kernel_id.as_str())
            .collect::<Vec<_>>(),
    );
    let variant = StringArray::from(rows.iter().map(|r| r.variant.as_str()).collect::<Vec<_>>());
    let batch_size = UInt32Array::from(rows.iter().map(|r| r.batch_size).collect::<Vec<_>>());
    let arithmetic_intensity = Float32Array::from(
        rows.iter()
            .map(|r| r.arithmetic_intensity)
            .collect::<Vec<_>>(),
    );
    let achieved_tflops =
        Float32Array::from(rows.iter().map(|r| r.achieved_tflops).collect::<Vec<_>>());
    let hbm_gbps = Float32Array::from(rows.iter().map(|r| r.hbm_gbps).collect::<Vec<_>>());
    let tree_depth = UInt16Array::from(rows.iter().map(|r| r.tree_depth).collect::<Vec<_>>());
    let certified = BooleanArray::from(rows.iter().map(|r| r.certified).collect::<Vec<_>>());

    Ok(RecordBatch::try_new(
        schema,
        vec![
            Arc::new(kernel_id),
            Arc::new(variant),
            Arc::new(batch_size),
            Arc::new(arithmetic_intensity),
            Arc::new(achieved_tflops),
            Arc::new(hbm_gbps),
            Arc::new(tree_depth),
            Arc::new(certified),
        ],
    )?)
}

pub fn write_ipc_file(batch: &RecordBatch, path: &Path) -> Result<(), ArrowExportError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut writer = FileWriter::try_new(file, &batch.schema())?;
    writer.write(batch)?;
    writer.finish()?;
    Ok(())
}

pub fn write_ipc_stream_bytes(batch: &RecordBatch) -> Result<Vec<u8>, ArrowExportError> {
    let mut buf = Vec::new();
    {
        let mut writer = StreamWriter::try_new(&mut buf, &batch.schema())?;
        writer.write(batch)?;
        writer.finish()?;
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow::ipc::reader::FileReader;

    #[test]
    fn roundtrips_exact_cross_repo_schema() {
        let rows = vec![RooflineRow {
            kernel_id: "rmsnorm_bi".to_string(),
            variant: "proofmark_certified".to_string(),
            batch_size: 37,
            arithmetic_intensity: 2.0,
            achieved_tflops: 0.0,
            hbm_gbps: 0.0,
            tree_depth: 7,
            certified: true,
        }];
        let batch = build_roofline_batch(&rows, "analytical_model_pending_databricks_validation")
            .expect("batch");
        assert_eq!(batch.num_rows(), 1);
        assert_eq!(batch.num_columns(), 8);
        assert_eq!(batch.schema().field(0).name(), "kernel_id");
        assert_eq!(batch.schema().field(0).data_type(), &DataType::Utf8);
        assert_eq!(batch.schema().field(2).data_type(), &DataType::UInt32);
        assert_eq!(batch.schema().field(3).data_type(), &DataType::Float32);
        assert_eq!(batch.schema().field(6).data_type(), &DataType::UInt16);
        assert_eq!(batch.schema().field(7).data_type(), &DataType::Boolean);

        let dir = std::env::temp_dir().join("proofmark_arrow_test.arrow");
        write_ipc_file(&batch, &dir).expect("write ipc");
        let file = File::open(&dir).expect("open ipc");
        let reader = FileReader::try_new(file, None).expect("read ipc");
        let batches: Vec<_> = reader.collect::<Result<_, _>>().expect("collect");
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].num_rows(), 1);
        let _ = std::fs::remove_file(&dir);
    }
}
