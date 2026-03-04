//! Dispatcher: run a software pass plan (from `ErasePlan`) or a prebuilt algorithm plan.
//!
//! - Software plan: iterates `ErasePlan.passes` over `targets` using `secure_io`.
//! - Algorithm plan: delegates to `cross_drive` (DoD/NIST/Gutmann/Firmware/Vendor).
//!
//! Progress callback is `(pass_idx, total_passes, bytes_done, bytes_total)`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::engine::cross_drive::{self, AlgorithmPlan, DriveGroup, Options as CrossOpts};
use crate::engine::verify::{verify_targets, VerifyMode};
use crate::engine::thermal_power::{ThrottleConfig, ThrottleController};
use crate::fs::bad_sector::BadSectorBook;
use crate::fs::secure_io::{overwrite_fd, OverwriteOpts, Pattern};
use crate::ipc::types::{ErasePass, EraseTarget, PassPattern};
use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::path::Path;
use tracing::{debug, info};

/// Stable context for audit tagging.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobContext {
    /// Job id.
    pub job_id: String,
    /// Run id (per execution).
    pub run_id: String,
}

impl JobContext {
    /// Build a new job context.
    pub fn new(job_id: impl Into<String>, run_id: impl Into<String>) -> Self {
        Self { job_id: job_id.into(), run_id: run_id.into() }
    }
}

/// Dispatcher options for software-pass execution.
#[derive(Debug, Clone)]
pub struct DispatchOptions {
    /// Chunk size for writes (bytes). Default 4 MiB.
    pub chunk_size: Option<usize>,
    /// Sector size hint (bytes).
    pub sector_size: u64,
    /// Per-chunk verify override (pass.verify still respected if `None`).
    pub verify_default: Option<bool>,
    /// Max retries per failing chunk.
    pub max_retries: u32,
    /// Optional audit DB.
    pub db: Option<DbPool>,
    /// Optional thermal/power throttling.
    pub throttle: Option<ThrottleConfig>,
    /// Delete file targets after successful erase.
    pub delete_after: bool,
    /// Optional sample verification (count, sample_len) before delete.
    pub verify_sample: Option<(u32, usize)>,
}

impl Default for DispatchOptions {
    fn default() -> Self {
        Self {
            chunk_size: None,
            sector_size: 4096,
            verify_default: None,
            max_retries: 3,
            db: None,
            throttle: None,
            delete_after: false,
            verify_sample: None,
        }
    }
}

/// Execute a **software pass** plan derived from `ErasePlan`.
///
/// Calls `progress(pass_idx, total_passes, bytes_done, bytes_total)`.
pub fn run_software_pass_plan<TProg>(
    ctx: &JobContext,
    targets: &[EraseTarget],
    passes: &[ErasePass],
    opts: DispatchOptions,
    mut progress: TProg,
) -> anyhow::Result<()>
where
    TProg: FnMut(u32, u32, u64, u64) + Send,
{
    let total_bytes = compute_total_bytes(targets)?;
    let passes_total = passes.len() as u32;
    let mut book = BadSectorBook::default();
    let mut throttle = opts.throttle.clone().map(|cfg| ThrottleController::new(cfg));

    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "software_plan_begin", Some(serde_json::json!({
            "job_id": ctx.job_id, "run_id": ctx.run_id,
            "passes": passes.len(), "bytes_total": total_bytes
        })));
    }
    info!(job_id=%ctx.job_id, run_id=%ctx.run_id, passes=passes.len(), bytes=total_bytes, "dispatcher: software begin");

    let mut written_global: u64 = 0;

    for (pi, pass) in passes.iter().enumerate() {
        // derive write opts
        let mut wopts = OverwriteOpts::default();
        if let Some(cs) = opts.chunk_size { wopts.chunk = cs; }
        if let Some(dv) = opts.verify_default { wopts.verify = dv; } else { wopts.verify = pass.verify; }
        wopts.sector_size = opts.sector_size;
        wopts.max_retries = opts.max_retries;

        if let Some(ctrl) = throttle.as_mut() {
            let advice = ctrl.maybe_throttle(None, wopts.chunk);
            if let Some(s) = advice.sleep { std::thread::sleep(s); }
            wopts.chunk = advice.advised_chunk;
            debug!(pass=pi, advised_chunk=wopts.chunk, note=%advice.note, "dispatcher: throttle advice");
        }

        for t in targets {
            let mut tgt = open_target(t)?;
            overwrite_fd(&mut tgt.file, tgt.offset, tgt.len, map_pattern(&pass.pattern), &wopts, &mut book)?;
            written_global = written_global.saturating_add(tgt.len);

            if let Some(db) = &opts.db {
                audit_row(db, "INFO", "software_pass_target_done", Some(serde_json::json!({
                    "job_id": ctx.job_id, "run_id": ctx.run_id, "pass_index": pi,
                    "pattern": pass_name(&pass.pattern), "path": t_path(t), "len": tgt.len
                })));
            }

            progress(pi as u32, passes_total, written_global, total_bytes);
        }
    }

    if let Some((count, sample_len)) = opts.verify_sample {
        let expected = passes.last().map(|p| p.pattern.clone());
        let rep = verify_targets(
            targets,
            VerifyMode::Sample { count, sample_len },
            expected,
            opts.db.clone(),
        )?;
        if !rep.ok {
            return Err(anyhow::anyhow!(
                "verify failed: mismatched={} io_errors={}",
                rep.mismatched,
                rep.io_errors
            ));
        }
    }

    if opts.delete_after {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for t in targets {
            if let EraseTarget::File { path } = t {
                if !seen.insert(path.clone()) {
                    continue;
                }
                match std::fs::remove_file(path) {
                    Ok(()) => {
                        if let Some(db) = &opts.db {
                            audit_row(db, "INFO", "file_deleted", Some(serde_json::json!({
                                "job_id": ctx.job_id, "run_id": ctx.run_id, "path": path
                            })));
                        }
                    }
                    Err(e) => {
                        if let Some(db) = &opts.db {
                            audit_row(db, "ERROR", "file_delete_failed", Some(serde_json::json!({
                                "job_id": ctx.job_id, "run_id": ctx.run_id, "path": path, "error": e.to_string()
                            })));
                        }
                        return Err(anyhow::anyhow!("delete_after failed for {path}: {e}"));
                    }
                }
            }
        }
    }

    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "software_plan_complete", Some(serde_json::json!({
            "job_id": ctx.job_id, "run_id": ctx.run_id
        })));
    }
    info!(job_id=%ctx.job_id, run_id=%ctx.run_id, "dispatcher: software complete");

    Ok(())
}

/// Run a **prebuilt algorithm plan** across groups (multi-drive orchestration).
///
/// `progress(drive_idx, drives_total, pass_idx, passes_total, bytes_done, bytes_total)` is bridged
/// to a simplified `(pass_idx, passes_total, bytes_done, bytes_total)` for UI reuse.
pub fn run_algorithm_for_groups<TProg>(
    ctx: &JobContext,
    groups: &[DriveGroup],
    plan: AlgorithmPlan,
    mut xopts: CrossOpts,
    mut progress: TProg,
) -> anyhow::Result<()>
where
    TProg: FnMut(u32, u32, u64, u64) + Send,
{
    // Attach DB if not set.
    if xopts.db.is_none() {
        xopts.db = None;
    }
    if let Some(db) = &xopts.db {
        audit_row(db, "INFO", "algorithm_plan_begin", Some(serde_json::json!({
            "job_id": ctx.job_id, "run_id": ctx.run_id, "drives": groups.len(),
            "plan": plan_name(&plan)
        })));
    }
    info!(job_id=%ctx.job_id, run_id=%ctx.run_id, drives=groups.len(), plan=%plan_name(&plan), "dispatcher: algorithm begin");

    cross_drive::execute_multi(groups, plan, xopts, |_di, _dt, pass_idx, passes_total, bytes_done, bytes_total| {
        progress(pass_idx, passes_total, bytes_done, bytes_total);
    })?;

    info!(job_id=%ctx.job_id, run_id=%ctx.run_id, "dispatcher: algorithm complete");
    Ok(())
}

/* ---------- helpers ---------- */

fn open_target(t: &EraseTarget) -> anyhow::Result<OpenedTarget> {
    match t {
        EraseTarget::File { path } => {
            let p = Path::new(path);
            let file = OpenOptions::new().read(true).write(true).open(p)?;
            let len = file.metadata()?.len();
            Ok(OpenedTarget { file, offset: 0, len })
        }
        EraseTarget::Device { path, offset, len } => {
            let p = Path::new(path);
            let file = OpenOptions::new().read(true).write(true).open(p)?;
            let l = len.ok_or_else(|| anyhow::anyhow!("device length required for {path}"))?;
            Ok(OpenedTarget { file, offset: *offset, len: l })
        }
    }
}

struct OpenedTarget {
    file: std::fs::File,
    offset: u64,
    len: u64,
}

fn map_pattern(p: &PassPattern) -> Pattern {
    match p {
        PassPattern::Zero => Pattern::Zero,
        PassPattern::Ones => Pattern::Ones,
        PassPattern::Random => Pattern::Random,
        PassPattern::Byte { value } => Pattern::Byte(*value),
    }
}

fn pass_name(p: &PassPattern) -> &'static str {
    match p {
        PassPattern::Zero => "ZERO",
        PassPattern::Ones => "ONES",
        PassPattern::Random => "RANDOM",
        PassPattern::Byte { .. } => "BYTE",
    }
}

fn t_path(t: &EraseTarget) -> String {
    match t {
        EraseTarget::File { path } => path.clone(),
        EraseTarget::Device { path, .. } => path.clone(),
    }
}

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

fn compute_total_bytes(targets: &[EraseTarget]) -> anyhow::Result<u64> {
    let mut total = 0u64;
    for t in targets {
        match t {
            EraseTarget::File { path } => total = total.saturating_add(std::fs::metadata(path)?.len()),
            EraseTarget::Device { len, .. } => total = total.saturating_add(len.ok_or_else(|| anyhow::anyhow!("device length required"))?),
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::types::{ErasePass, PassPattern, EraseTarget};
    use tempfile::tempdir;
    use std::fs;
    use std::path::Path;

    fn write_bytes(path: &Path, byte: u8, len: usize) {
        let data = vec![byte; len];
        fs::write(path, data).expect("write test file");
    }

    fn read_bytes(path: &Path) -> Vec<u8> {
        fs::read(path).expect("read test file")
    }

    #[test]
    fn file_erase_zero_pass_overwrites_contents() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("erase_zero.bin");
        let size = 32 * 1024; // 32 KiB
        write_bytes(&path, 0xAB, size);

        let targets = vec![EraseTarget::File { path: path.to_string_lossy().to_string() }];
        let passes = vec![ErasePass { pattern: PassPattern::Zero, verify: true }];
        let ctx = JobContext::new("test_job", "run_1");
        let mut last = (0u32, 0u32, 0u64, 0u64);

        run_software_pass_plan(
            &ctx,
            &targets,
            &passes,
            DispatchOptions { chunk_size: Some(1024), verify_default: Some(true), ..Default::default() },
            |pi, total, done, total_bytes| { last = (pi, total, done, total_bytes); },
        ).expect("run plan");

        let out = read_bytes(&path);
        assert_eq!(out.len(), size);
        assert!(out.iter().all(|b| *b == 0x00), "file should be all zeros");
        assert_eq!(last.1, passes.len() as u32);
        assert_eq!(last.3, size as u64);
        assert!(last.2 >= size as u64);
    }

    #[test]
    fn file_erase_multi_pass_final_pattern_wins() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("erase_multi.bin");
        let size = 16 * 1024; // 16 KiB
        write_bytes(&path, 0x11, size);

        let targets = vec![EraseTarget::File { path: path.to_string_lossy().to_string() }];
        let passes = vec![
            ErasePass { pattern: PassPattern::Ones, verify: true },
            ErasePass { pattern: PassPattern::Zero, verify: true },
        ];
        let ctx = JobContext::new("test_job", "run_2");

        run_software_pass_plan(
            &ctx,
            &targets,
            &passes,
            DispatchOptions { chunk_size: Some(2048), verify_default: Some(true), ..Default::default() },
            |_pi, _total, _done, _total_bytes| {},
        ).expect("run plan");

        let out = read_bytes(&path);
        assert_eq!(out.len(), size);
        assert!(out.iter().all(|b| *b == 0x00), "final pass should be zeros");
    }

    #[test]
    fn file_erase_byte_pattern_exact() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("erase_byte.bin");
        let size = 8 * 1024; // 8 KiB
        write_bytes(&path, 0x00, size);

        let targets = vec![EraseTarget::File { path: path.to_string_lossy().to_string() }];
        let passes = vec![ErasePass { pattern: PassPattern::Byte { value: 0x5A }, verify: true }];
        let ctx = JobContext::new("test_job", "run_3");

        run_software_pass_plan(
            &ctx,
            &targets,
            &passes,
            DispatchOptions { chunk_size: Some(512), verify_default: Some(true), ..Default::default() },
            |_pi, _total, _done, _total_bytes| {},
        ).expect("run plan");

        let out = read_bytes(&path);
        assert_eq!(out.len(), size);
        assert!(out.iter().all(|b| *b == 0x5A), "file should match BYTE pattern");
    }

    #[test]
    fn file_erase_delete_after_removes_file() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("erase_delete.bin");
        let size = 4 * 1024; // 4 KiB
        write_bytes(&path, 0xCC, size);

        let targets = vec![EraseTarget::File { path: path.to_string_lossy().to_string() }];
        let passes = vec![ErasePass { pattern: PassPattern::Zero, verify: true }];
        let ctx = JobContext::new("test_job", "run_4");

        run_software_pass_plan(
            &ctx,
            &targets,
            &passes,
            DispatchOptions { chunk_size: Some(1024), verify_default: Some(true), delete_after: true, ..Default::default() },
            |_pi, _total, _done, _total_bytes| {},
        ).expect("run plan");

        assert!(!path.exists(), "file should be deleted after erase");
    }

    #[test]
    fn file_erase_delete_after_with_verify_sample() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("erase_delete_verify.bin");
        let size = 4 * 1024; // 4 KiB
        write_bytes(&path, 0xAA, size);

        let targets = vec![EraseTarget::File { path: path.to_string_lossy().to_string() }];
        let passes = vec![ErasePass { pattern: PassPattern::Zero, verify: true }];
        let ctx = JobContext::new("test_job", "run_5");

        run_software_pass_plan(
            &ctx,
            &targets,
            &passes,
            DispatchOptions {
                chunk_size: Some(1024),
                verify_default: Some(true),
                delete_after: true,
                verify_sample: Some((4, 256)),
                ..Default::default()
            },
            |_pi, _total, _done, _total_bytes| {},
        ).expect("run plan");

        assert!(!path.exists(), "file should be deleted after erase+verify");
    }
}
