//! Attestation payload builder.
//!
//! Produces a deterministic, signed-ready attestation bundle that captures:
//! - Job/Run metadata
//! - Plan fingerprint (from `engine::snapshot` canonical JSON)
//! - Targets (paths/sizes) and algorithm profile
//! - Audit summary (counts, time range, hash of concatenated rows)
//! - Compliance citations resolved from features
//!
//! The output is stable canonical JSON suitable for signing or embedding inside
//! the PDF certificate.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::compliance::mappings::{Citation, ComplianceStore};
use crate::ipc::types::{ErasePass, EraseTarget, ErasePlan, PassPattern};
use crate::state::db;
use crate::utils::{hash, time::now_utc_rfc3339};
use serde::{Serialize, Deserialize};
use tracing::info;

/// Attestation payload (canonicalizable).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Attestation {
    /// Job id (stable across reruns).
    pub job_id: String,
    /// Run id (unique per execution).
    pub run_id: String,
    /// Created timestamp (UTC RFC3339).
    pub created_utc: String,
    /// Plan fingerprint (BLAKE3 hex over canonical plan JSON).
    pub plan_fingerprint_b3: String,
    /// Optional plan canonical JSON (trimmed).
    pub plan_canonical: serde_json::Value,
    /// Targets summary.
    pub targets: Vec<TargetSummary>,
    /// Pass sequence (names only).
    pub passes: Vec<String>,
    /// Algorithm label or profile chosen (free-form).
    pub algorithm: String,
    /// Audit summary (counts + hash).
    pub audit: AuditSummary,
    /// Compliance citations (mapped from features).
    pub compliance: Vec<Citation>,
}

/// Target brief.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetSummary {
    /// Kind (FILE/DEVICE).
    pub kind: String,
    /// Path.
    pub path: String,
    /// Length in bytes (if known).
    pub len: Option<u64>,
}

/// Audit summary included in the attestation.
/// Hash is BLAKE3 over `ts|level|message|ctx_json` per row, concatenated.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditSummary {
    /// Count of rows for `{job_id}`.
    pub row_count: u64,
    /// First timestamp (UTC).
    pub first_ts: Option<String>,
    /// Last timestamp (UTC).
    pub last_ts: Option<String>,
    /// BLAKE3 hex over concatenated rows (stable sort by id ASC).
    pub digest_b3: String,
}

/// Build an `Attestation` using the DB logs, plan, and derived features.
///
/// `algorithm_label` is a short human label ("NIST Clear", "DoD 3-pass", "ATA Secure Erase").
/// `features` are compliance features to map (e.g., ["NIST_CLEAR","VERIFY_PER_CHUNK"]).
pub fn build_attestation(
    store: &ComplianceStore,
    pool: &db::DbPool,
    job_id: &str,
    run_id: &str,
    plan: &ErasePlan,
    plan_fingerprint_b3: &str,
    plan_canonical: serde_json::Value,
    algorithm_label: &str,
    features: &[&str],
) -> anyhow::Result<Attestation> {
    // Targets + passes
    let targets = summarize_targets(&plan.targets);
    let passes = plan.passes.iter().map(pass_name).collect::<Vec<_>>();

    // Audit digest + counts/time range
    let audit = digest_audit_for_job(pool, job_id)?;

    // Compliance citations
    let compliance = store.map_features(features.iter().copied());

    let att = Attestation {
        job_id: job_id.to_string(),
        run_id: run_id.to_string(),
        created_utc: now_utc_rfc3339(),
        plan_fingerprint_b3: plan_fingerprint_b3.to_string(),
        plan_canonical,
        targets,
        passes,
        algorithm: algorithm_label.to_string(),
        audit,
        compliance,
    };

    info!(job_id, run_id, "attest: built");
    Ok(att)
}

/// Canonical JSON for signing (stable field ordering implied by serde_json Value).
pub fn canonical_json(att: &Attestation) -> serde_json::Value {
    serde_json::to_value(att).unwrap_or(serde_json::json!({}))
}

/* ---------- internals ---------- */

fn summarize_targets(ts: &[EraseTarget]) -> Vec<TargetSummary> {
    ts.iter()
        .map(|t| match t {
            EraseTarget::File { path } => TargetSummary { kind: "FILE".into(), path: path.clone(), len: std::fs::metadata(path).ok().map(|m| m.len()) },
            EraseTarget::Device { path, len, .. } => TargetSummary { kind: "DEVICE".into(), path: path.clone(), len: *len },
        })
        .collect()
}

fn pass_name(p: &ErasePass) -> String {
    match p.pattern {
        PassPattern::Zero => "ZERO".into(),
        PassPattern::Ones => "ONES".into(),
        PassPattern::Random => "RANDOM".into(),
        PassPattern::Byte { value } => format!("BYTE({:02X})", value),
    }
}

fn digest_audit_for_job(pool: &db::DbPool, job_id: &str) -> anyhow::Result<AuditSummary> {
    let (rows, first_ts, last_ts) = db::with_conn(pool, |c| {
        let mut stmt = c.prepare(
            "SELECT id, ts_utc, level, message, ctx_json FROM audit_logs WHERE job_id = ?1 ORDER BY id ASC",
        )?;
        let mut rows = Vec::<(i64, String, String, String, String)>::new();
        let mut first: Option<String> = None;
        let mut last: Option<String> = None;

        let mut iter = stmt.query([job_id])?;
        while let Some(row) = iter.next()? {
            let id: i64 = row.get(0)?;
            let ts: String = row.get(1)?;
            let level: String = row.get(2)?;
            let message: String = row.get(3)?;
            let ctx: String = row.get(4)?;
            first.get_or_insert(ts.clone());
            last = Some(ts.clone());
            rows.push((id, ts, level, message, ctx));
        }
        Ok::<_, anyhow::Error>((rows, first, last))
    })?;

    // Concatenate "ts|level|message|ctx_json\n"
    let mut cat = Vec::<u8>::new();
    for (_id, ts, level, message, ctx) in &rows {
        cat.extend_from_slice(ts.as_bytes());
        cat.push(b'|');
        cat.extend_from_slice(level.as_bytes());
        cat.push(b'|');
        cat.extend_from_slice(message.as_bytes());
        cat.push(b'|');
        cat.extend_from_slice(ctx.as_bytes());
        cat.push(b'\n');
    }
    let digest = hash::hash_bytes(hash::Algo::Blake3, &cat).to_hex();

    Ok(AuditSummary {
        row_count: rows.len() as u64,
        first_ts,
        last_ts,
        digest_b3: digest,
    })
}
