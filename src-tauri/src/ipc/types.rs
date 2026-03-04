//! ZeroTrace — IPC types mirrored in TypeScript.
//!
//! All types are `serde`-serializable and stable for the UI contract.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A single pass configuration in an `ErasePlan`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErasePass {
    /// Pattern to write (ZERO/ONES/RANDOM/BYTE).
    pub pattern: PassPattern,
    /// Verify each chunk by read-back.
    pub verify: bool,
}

/// Byte patterns supported.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "UPPERCASE")]
pub enum PassPattern {
    /// Write 0x00.
    Zero,
    /// Write 0xFF.
    Ones,
    /// Write secure random bytes.
    Random,
    /// Write a constant byte value.
    Byte { value: u8 },
}

/// A target for erasure: a file or a raw device range.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "UPPERCASE")]
pub enum EraseTarget {
    /// Regular file at `path` (entire file).
    File { path: String },
    /// Raw device path with offset/length.
    Device { path: String, offset: u64, len: Option<u64> },
}

/// End-to-end plan sent by UI to start a job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErasePlan {
    /// Optional job id; generated if empty.
    pub job_id: String,
    /// Human-friendly label.
    pub name: String,
    /// Targets to erase.
    pub targets: Vec<EraseTarget>,
    /// Pass sequence (at least one).
    pub passes: Vec<ErasePass>,
    /// Optional chunk size in bytes (default 4 MiB).
    pub chunk_size: Option<u64>,
    /// If true, delete file targets after a successful erase.
    pub delete_after: Option<bool>,
    /// Optional sample verification before delete.
    pub verify_sample: Option<VerifySample>,
}

/// Sample verification config.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifySample {
    /// Number of samples.
    pub count: u32,
    /// Sample length in bytes.
    pub sample_len: u32,
}

/// Ack returned immediately when a job starts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobStartAck {
    /// The stable job id for subsequent queries.
    pub job_id: String,
}

/// Progress event payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobProgress {
    /// Job id.
    pub job_id: String,
    /// Run id (per execution).
    pub run_id: String,
    /// Phase label (INIT/WRITE/VERIFY/COMPLETE/etc).
    pub phase: String,
    /// Percent complete (0..=100).
    pub percent: f64,
    /// Bytes processed so far.
    pub bytes_done: u64,
    /// Total bytes planned.
    pub bytes_total: u64,
    /// Current pass index (0-based).
    pub pass_index: u32,
    /// Free-form message.
    pub message: String,
}

/// Final success event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobFinished {
    /// Job id.
    pub job_id: String,
    /// Run id.
    pub run_id: String,
    /// Terminal status (SUCCESS/FAILED/CANCELLED).
    pub status: String,
}

/// Error event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobError {
    /// Job id.
    pub job_id: String,
    /// Run id, if known.
    pub run_id: Option<String>,
    /// User-readable message.
    pub message: String,
}

/// Device info returned to the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    /// OS path (e.g., `/dev/sda`, `\\.\PhysicalDrive0`).
    pub path: String,
    /// Optional model.
    pub model: Option<String>,
    /// Optional serial (redact in UI if desired).
    pub serial: Option<String>,
    /// Size in bytes, if known.
    pub size_bytes: Option<u128>,
    /// Sector size in bytes, if known.
    pub sector_size: Option<u64>,
    /// Bus name (NVME/ATA/SCSI/USB/UNKNOWN).
    pub bus: String,
    /// Removable hint.
    pub removable: Option<bool>,
    /// Health snippet.
    pub health: Option<DeviceHealth>,
}

/// Health snippet for UI dashboards.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceHealth {
    /// `PASSED`/`FAILED`/`OK` etc.
    pub overall: String,
    /// Temperature in Celsius.
    pub temp_c: Option<f32>,
    /// Power-on hours, if known.
    pub power_on_hours: Option<u64>,
    /// Wearout / percent used.
    pub percent_used: Option<u64>,
}

/// Client log row (trimmed) for quick inspection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientLogRow {
    /// Timestamp (UTC RFC3339).
    pub ts_utc: String,
    /// Level (TRACE/DEBUG/INFO/WARN/ERROR).
    pub level: String,
    /// Primary message.
    pub message: String,
    /// Structured JSON string of fields.
    pub ctx_json: String,
}

/// Acknowledgement for a report export.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportExportAck {
    /// Absolute or canonical path to the exported JSON.
    pub path: String,
}

/// Report model returned to the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportModel {
    /// Plan or job id.
    pub plan_id: String,
    /// Summary payload (matrix, counts, etc).
    pub summary: Value,
}
