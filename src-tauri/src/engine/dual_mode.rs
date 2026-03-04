//! Dual-mode engine: switch between **Disk Erase** and **File Shredder** flows.
//!
//! Use this to run a mixed plan: raw devices go through a drive algorithm,
//! regular files go through a file algorithm (typically NIST Clear).
//!
//! The module is UI-agnostic and reports progress through a closure.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::engine::algorithms::{dod, gutmann, nist};
use crate::engine::cross_drive::{AlgorithmPlan, DriveGroup, Options as CrossOpts, execute_multi};
use crate::ipc::types::EraseTarget;
use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use tracing::info;

/// Choice for file-side algorithm.
#[derive(Debug, Clone)]
pub enum FileAlgo {
    /// NIST ClearZero
    NistZero(nist::Options),
    /// NIST ClearRandom
    NistRandom(nist::Options),
}

/// Choice for device-side algorithm.
#[derive(Debug, Clone)]
pub enum DeviceAlgo {
    /// DoD
    DoD(dod::Options),
    /// Gutmann
    Gutmann(gutmann::Options),
    /// NIST Purge (TRIM/zero-range as software purge)
    NistPurge(nist::Options),
    /// Delegate to an `AlgorithmPlan` (ATA/Vendor/etc.).
    Plan(AlgorithmPlan),
}

/// Execution options for dual-mode.
#[derive(Debug, Clone)]
pub struct Options {
    /// Cross-drive options (concurrency, db).
    pub cross: CrossOpts,
    /// Optional audit DB.
    pub db: Option<DbPool>,
}

impl Default for Options {
    fn default() -> Self {
        Self { cross: CrossOpts::default(), db: None }
    }
}

/// Run a mixed plan: route files to `file_algo`, devices to `device_algo`.
///
/// `progress(drive_progress || file_progress)` is called with aggregate ticks.
pub fn run_dual_mode<TProg>(
    targets: &[EraseTarget],
    file_algo: FileAlgo,
    device_algo: DeviceAlgo,
    opts: Options,
    mut progress: TProg,
) -> anyhow::Result<()>
where
    TProg: FnMut(u32, u32, u64, u64) + Send,
{
    let (files, devices) = split_targets(targets);

    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "dual_mode_begin", Some(serde_json::json!({
            "file_count": files.len(), "device_count": devices.len()
        })));
    }

    // 1) Run devices (possibly in parallel across drives)
    if !devices.is_empty() {
        // group devices by drive path
        let groups = group_by_drive(&devices);
        let plan = match device_algo {
            DeviceAlgo::DoD(o) => AlgorithmPlan::DoD(o),
            DeviceAlgo::Gutmann(o) => AlgorithmPlan::Gutmann(o),
            DeviceAlgo::NistPurge(o) => AlgorithmPlan::Nist(nist::Method::PurgeTrim, o),
            DeviceAlgo::Plan(p) => p,
        };
        execute_multi(&groups, plan, opts.cross.clone(), |_a,_b,c,d,e,f| progress(c,d,e,f))?;
    }

    // 2) Run files (single logical group with NIST Clear)
    if !files.is_empty() {
        let total = compute_total(&files)?;
        let mut written = 0u64;

        match file_algo {
            FileAlgo::NistZero(o) => {
                nist::execute(nist::Method::ClearZero, &files, o, |pi, pt, bd, _bt| {
                    written = bd;
                    progress(pi, pt, written, total);
                })?;
            }
            FileAlgo::NistRandom(o) => {
                nist::execute(nist::Method::ClearRandom, &files, o, |pi, pt, bd, _bt| {
                    written = bd;
                    progress(pi, pt, written, total);
                })?;
            }
        }
    }

    info!("dual_mode: complete");
    Ok(())
}

/* ---------- internals ---------- */

fn split_targets(t: &[EraseTarget]) -> (Vec<EraseTarget>, Vec<EraseTarget>) {
    let mut files = Vec::new();
    let mut devs = Vec::new();
    for x in t {
        match x {
            EraseTarget::File { .. } => files.push(x.clone()),
            EraseTarget::Device { .. } => devs.push(x.clone()),
        }
    }
    (files, devs)
}

fn group_by_drive(devs: &[EraseTarget]) -> Vec<DriveGroup> {
    let mut map: std::collections::BTreeMap<String, Vec<EraseTarget>> = std::collections::BTreeMap::new();
    for d in devs.iter().cloned() {
        if let EraseTarget::Device { path, .. } = &d {
            map.entry(path.clone()).or_default().push(d);
        }
    }
    map.into_iter().map(|(k, v)| DriveGroup { drive_id: k, targets: v }).collect()
}

fn compute_total(ts: &[EraseTarget]) -> anyhow::Result<u64> {
    let mut n = 0u64;
    for t in ts {
        match t {
            EraseTarget::File { path } => n = n.saturating_add(std::fs::metadata(path)?.len()),
            EraseTarget::Device { len, .. } => n = n.saturating_add(len.unwrap_or(0)),
        }
    }
    Ok(n)
}
