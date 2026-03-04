//! Deterministic erase snapshots & receipts.
//!
//! Use this to produce a **deterministic fingerprint** of an erase plan and a
//! **pre/post manifest** for files. Store alongside certificates for audits.
//!
//! - Plan fingerprint: BLAKE3 over canonical JSON (stable fields only).
//! - Pre-manifest: per-file chunk digests + Merkle roots (from `utils/hash`).
//! - Post-manifest: optional (e.g., after verify pass or at job end).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::ipc::types::{ErasePlan, EraseTarget};
use crate::utils::{hash, time::now_utc_rfc3339};
use serde::{Deserialize, Serialize};
use std::{path::Path, fs};
use tracing::info;

/// Snapshot payload persisted as JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EraseSnapshot {
    /// Snapshot id (job_id + run_id are recommended externally).
    pub id: String,
    /// UTC timestamp (RFC3339).
    pub created_utc: String,
    /// Canonical plan JSON (trimmed).
    pub plan_json: serde_json::Value,
    /// BLAKE3 hex over `plan_json`.
    pub plan_fingerprint_b3: String,
    /// Optional pre-erase manifest (files only).
    pub pre_manifest: Option<hash::Manifest>,
    /// Optional post-erase manifest.
    pub post_manifest: Option<hash::Manifest>,
}

impl EraseSnapshot {
    /// Build a snapshot with **pre-manifest** for file targets.
    pub fn from_plan_with_pre(plan: &ErasePlan, id: impl Into<String>, chunk_size: usize) -> anyhow::Result<Self> {
        let canonical = canonicalize_plan(plan);
        let b3 = hash::hash_bytes(hash::Algo::Blake3, canonical.to_string().as_bytes()).to_hex();
        let pre = build_manifest_for_files(&plan.targets, chunk_size)?;

        Ok(Self {
            id: id.into(),
            created_utc: now_utc_rfc3339(),
            plan_json: canonical,
            plan_fingerprint_b3: b3,
            pre_manifest: Some(pre),
            post_manifest: None,
        })
    }

    /// Add a **post-manifest** (e.g., after erase/verify).
    pub fn with_post_manifest(mut self, plan: &ErasePlan, chunk_size: usize) -> anyhow::Result<Self> {
        let post = build_manifest_for_files(&plan.targets, chunk_size)?;
        self.post_manifest = Some(post);
        Ok(self)
    }

    /// Persist to `path` as pretty JSON.
    pub fn write_json<P: AsRef<Path>>(&self, path: P) -> anyhow::Result<()> {
        let s = serde_json::to_vec_pretty(self)?;
        if let Some(dir) = path.as_ref().parent() {
            let _ = fs::create_dir_all(dir);
        }
        fs::write(path, s)?;
        info!("snapshot: written");
        Ok(())
    }
}

/* ---------- internals ---------- */

fn canonicalize_plan(plan: &ErasePlan) -> serde_json::Value {
    // Keep only stable, auditable fields (names & sequences). Drop transient.
    let mut v = serde_json::to_value(plan).unwrap_or(serde_json::json!({}));
    if let Some(obj) = v.as_object_mut() {
        // normalize order-ish by pulling selected keys
        let keep = ["job_id","name","targets","passes","chunk_size"];
        obj.retain(|k, _| keep.contains(&k.as_str()));
    }
    v
}

fn build_manifest_for_files(targets: &[EraseTarget], chunk_size: usize) -> anyhow::Result<hash::Manifest> {
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    for t in targets {
        if let EraseTarget::File { path } = t {
            paths.push(std::path::PathBuf::from(path));
        }
    }
    Ok(hash::build_manifest(paths, chunk_size)?)
}
