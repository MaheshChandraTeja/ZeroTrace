//! Multi-drive sanitization orchestrator.
//!
//! Runs an algorithm plan **per drive** with bounded parallelism, aggregates
//! progress across drives, and writes structured audit rows.
//!
//! This module is UI/Tauri-agnostic; call it from your command handlers.
//!
//! # Design
//! - `AlgorithmPlan` wraps all supported algorithm entrypoints.
//! - `execute_multi` fans out per drive with `rayon` (bounded by `Options.concurrency`).
//! - Per-drive progress is coalesced into a global callback.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::engine::algorithms::{dod, gutmann, nist, ata_secure_erase as ata, crypto_erase as crypto, vendor_tools as vendor};
use crate::ipc::types::EraseTarget;
use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use rayon::ThreadPoolBuilder;
use serde::{Deserialize, Serialize};
use std::{sync::{Arc, atomic::{AtomicU64, Ordering}}};
use tracing::{info, error};
use crossbeam_channel as cb;

/// Polymorphic algorithm plan (software or firmware).
#[derive(Debug, Clone)]
pub enum AlgorithmPlan {
    /// DoD software wipe.
    DoD(dod::Options),
    /// Gutmann 35-pass.
    Gutmann(gutmann::Options),
    /// NIST method (ClearZero, ClearRandom, PurgeTrim).
    Nist(nist::Method, nist::Options),
    /// ATA/NVMe firmware erase.
    Ata(ata::Options),
    /// Cryptographic erase.
    Crypto(crypto::Options),
    /// Vendor tool command set.
    Vendor(Vec<vendor::CommandSpec>, vendor::Options),
}

/// Options controlling multi-drive execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Options {
    pub concurrency: usize,
    #[serde(skip_serializing, skip_deserializing)]
    pub db: Option<DbPool>,
}

impl Default for Options {
    fn default() -> Self {
        Self { concurrency: 2, db: None }
    }
}

/// A group of targets belonging to the same drive (or logical unit).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveGroup {
    /// Drive label/path for logs (e.g., `/dev/sda`).
    pub drive_id: String,
    /// Targets on that drive.
    pub targets: Vec<EraseTarget>,
}

/// Execute a plan over multiple drives with bounded parallelism.
///
/// The `progress` closure receives aggregate progress:
/// `(drive_idx, drives_total, pass_idx, passes_total, bytes_done_global, bytes_total_global)`.
pub fn execute_multi<TProg>(
    groups: &[DriveGroup],
    plan: AlgorithmPlan,
    opts: Options,
    mut progress: TProg,
) -> anyhow::Result<()>
where
    TProg: FnMut(usize, usize, u32, u32, u64, u64) + Send,
{
    if groups.is_empty() {
        return Ok(());
    }

    let total_bytes_global = sum_bytes(groups)?;
    let drives_total = groups.len();

    info!(drives_total, total_bytes_global, "cross_drive: begin");

    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "cross_drive_begin", Some(serde_json::json!({
            "drives_total": drives_total,
            "bytes_total": total_bytes_global,
            "plan": plan_name(&plan),
        })));
    }

    // Shared global counter for aggregated progress.
    let done_global = Arc::new(AtomicU64::new(0));

    // Channel for worker -> main thread progress events.
    #[derive(Debug, Clone)]
    struct ProgEv { i: usize, pass_idx: u32, passes_total: u32, gdone: u64 }
    let (tx, rx) = cb::unbounded::<ProgEv>();

    let pool = ThreadPoolBuilder::new().num_threads(opts.concurrency.max(1)).build()?;

    pool.scope(|scope| {
        for (i, grp) in groups.iter().cloned().enumerate() {
            let plan = plan.clone();
            let db = opts.db.clone();
            let tx = tx.clone();
            let done_global = Arc::clone(&done_global);

            scope.spawn(move |_| {
                // Define the per-drive callback INSIDE the spawned task.
                let mut prev_local: u64 = 0;
                let mut cb = |pass_idx: u32, passes_total: u32, bytes_done_local: u64, bytes_total_local: u64| {
                    // Convert cumulative local -> delta to avoid double-counting.
                    let delta = bytes_done_local.saturating_sub(prev_local);
                    prev_local = bytes_done_local;

                    let gdone = if delta == 0 {
                        done_global.load(Ordering::Relaxed)
                    } else {
                        done_global.fetch_add(delta, Ordering::Relaxed) + delta
                    };

                    // Ship an event; main thread will call `progress`.
                    let _ = tx.send(ProgEv { i, pass_idx, passes_total, gdone });

                    let _ = bytes_total_local; // reserved for future refinement
                };

                let res = run_plan_for_group(&grp, plan, &mut cb);
                match res {
                    Ok(()) => {
                        if let Some(db) = &db {
                            audit_row(db, "INFO", "cross_drive_group_done", Some(serde_json::json!({
                                "drive_id": grp.drive_id
                            })));
                        }
                    }
                    Err(e) => {
                        if let Some(db) = &db {
                            audit_row(db, "ERROR", "cross_drive_group_error", Some(serde_json::json!({
                                "drive_id": grp.drive_id, "error": e.to_string()
                            })));
                        }
                        error!(drive=%grp.drive_id, err=%e, "cross_drive: group failed");
                    }
                }
            });
        }
    });

    // Close the channel and drain all progress events serially.
    drop(tx);
    for ev in rx {
        progress(ev.i, drives_total, ev.pass_idx, ev.passes_total, ev.gdone, total_bytes_global);
    }

    info!("cross_drive: complete");
    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "cross_drive_complete", Some(serde_json::json!({})));
    }
    Ok(())
}

/* ---------- internals ---------- */

fn plan_name(p: &AlgorithmPlan) -> &'static str {
    match p {
        AlgorithmPlan::DoD(_) => "DoD",
        AlgorithmPlan::Gutmann(_) => "Gutmann",
        AlgorithmPlan::Nist(_, _) => "NIST",
        AlgorithmPlan::Ata(_) => "ATA",
        AlgorithmPlan::Crypto(_) => "CRYPTO",
        AlgorithmPlan::Vendor(_, _) => "VENDOR",
    }
}

fn run_plan_for_group<TProg>(
    grp: &DriveGroup,
    plan: AlgorithmPlan,
    progress: &mut TProg,
) -> anyhow::Result<()>
where
    TProg: FnMut(u32, u32, u64, u64) + Send,
{
    match plan {
        AlgorithmPlan::DoD(o) => dod::execute(&grp.targets, o, progress),
        AlgorithmPlan::Gutmann(o) => gutmann::execute(&grp.targets, o, progress),
        AlgorithmPlan::Nist(m, o) => nist::execute(m, &grp.targets, o, progress),
        AlgorithmPlan::Ata(o) => {
            // Expect single device target per group for firmware ops.
            for t in &grp.targets {
                if let EraseTarget::Device { path, .. } = t {
                    ata::nvme_secure_erase(path, 1, &o).or_else(|_| ata::ata_secure_erase(path, "ZeroTraceTemp", &o))?;
                }
            }
            // Firmware ops are single logical pass
            progress(0, 1, group_len(&grp.targets), group_len(&grp.targets));
            Ok(())
        }
        AlgorithmPlan::Crypto(_o) => {
            for t in &grp.targets {
                if let EraseTarget::File { path } = t {
                    // shred key files or small secret blobs as files
                    crypto::shred_key_file(path)?;
                }
            }
            progress(0, 1, group_len(&grp.targets), group_len(&grp.targets));
            Ok(())
        }
        AlgorithmPlan::Vendor(cmds, o) => {
            for t in &grp.targets {
                if let EraseTarget::Device { path, .. } = t {
                    for (idx, spec) in cmds.iter().enumerate() {
                        spec.run(&o, "cross_drive")?;
                        progress(idx as u32, cmds.len() as u32, 0, 0);
                    }
                    let _ = path; // logged by vendor layer
                }
            }
            Ok(())
        }
    }
}

fn sum_bytes(groups: &[DriveGroup]) -> anyhow::Result<u64> {
    let mut total = 0u64;
    for g in groups {
        for t in &g.targets {
            match t {
                EraseTarget::File { path } => total = total.saturating_add(std::fs::metadata(path)?.len()),
                EraseTarget::Device { len, .. } => total = total.saturating_add(len.unwrap_or(0)),
            }
        }
    }
    Ok(total)
}

fn group_len(targets: &[EraseTarget]) -> u64 {
    let mut n = 0u64;
    for t in targets {
        match t {
            EraseTarget::File { path } => n = n.saturating_add(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)),
            EraseTarget::Device { len, .. } => n = n.saturating_add(len.unwrap_or(0)),
        }
    }
    n
}
