//! DoD 5220.22-M erasure algorithms.
//!
//! Implements common 3-pass and 7-pass variants.
//! - 3-pass (popular): 0x00 → 0xFF → RANDOM (+ verify)
//! - 7-pass (historical): 0x00 → 0xFF → RANDOM → 0x00 → 0xFF → RANDOM → RANDOM (+ verify)
//!
//! Notes:
//! - DoD 5220.22-M is legacy; modern guidance often prefers NIST 800-88. We still
//!   implement it for policy/compat reasons.
//! - Verification is per-chunk using `secure_io` when `opts.verify` is true.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::fs::bad_sector::BadSectorBook;
use crate::fs::secure_io::{overwrite_fd, OverwriteOpts, Pattern};
use crate::ipc::types::EraseTarget;
use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use tracing::{info};

/// DoD variants supported.
#[derive(Debug, Clone, Copy)]
pub enum DoDVariant {
    /// 3-pass: ZERO, ONES, RANDOM
    ThreePass,
    /// 7-pass legacy sequence.
    SevenPass,
}

/// Execution options shared across passes.
#[derive(Debug, Clone)]
pub struct Options {
    /// Variant selection.
    pub variant: DoDVariant,
    /// Chunk size (bytes). Default 4 MiB if `None`.
    pub chunk_size: Option<usize>,
    /// Verify read-back per chunk.
    pub verify: bool,
    /// Sector size hint (alignment for bad-sector skips).
    pub sector_size: u64,
    /// Max retries per failing chunk.
    pub max_retries: u32,
    /// Optional DB to write audit rows (structured).
    pub db: Option<DbPool>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            variant: DoDVariant::ThreePass,
            chunk_size: None,
            verify: true,
            sector_size: 4096,
            max_retries: 3,
            db: None,
        }
    }
}

/// Execute DoD erasure over `targets`, reporting progress via callback.
///
/// `progress(pass_idx, total_passes, bytes_done, bytes_total)`.
pub fn execute<TProg>(
    targets: &[EraseTarget],
    opts: Options,
    mut progress: TProg,
) -> anyhow::Result<()>
where
    TProg: FnMut(u32, u32, u64, u64) + Send,
{
    let total_bytes = compute_total_bytes(targets)?;
    let total_passes = match opts.variant {
        DoDVariant::ThreePass => 3,
        DoDVariant::SevenPass => 7,
    };

    let mut book = BadSectorBook::default();

    let seq = match opts.variant {
        DoDVariant::ThreePass => vec![Pattern::Zero, Pattern::Ones, Pattern::Random],
        DoDVariant::SevenPass => vec![
            Pattern::Zero,
            Pattern::Ones,
            Pattern::Random,
            Pattern::Zero,
            Pattern::Ones,
            Pattern::Random,
            Pattern::Random,
        ],
    };

    info!(passes = total_passes, bytes = total_bytes, "dod: begin");

    for (pi, pat) in seq.into_iter().enumerate() {
        // pass-local overwrite opts
        let mut wopts = OverwriteOpts::default();
        if let Some(cs) = opts.chunk_size {
            wopts.chunk = cs;
        }
        wopts.verify = opts.verify;
        wopts.sector_size = opts.sector_size;
        wopts.max_retries = opts.max_retries;

        let mut written: u64 = 0;

        for t in targets {
            let mut tgt = open_target(t)?;
            overwrite_fd(&mut tgt.file, tgt.offset, tgt.len, pat, &wopts, &mut book)?;
            written = written.saturating_add(tgt.len);

            // audit per-target completion
            if let Some(db) = &opts.db {
                audit_row(db, "INFO", "dod_pass_target_done", Some(serde_json::json!({
                    "pass_index": pi,
                    "pattern": pat_name(pat),
                    "path": t_path(t),
                    "len": tgt.len
                })));
            }

            progress(pi as u32, total_passes as u32, written, total_bytes);
        }

        if let Some(db) = &opts.db {
            audit_row(db, "INFO", "dod_pass_complete", Some(serde_json::json!({
                "pass_index": pi,
                "pattern": pat_name(pat)
            })));
        }
    }

    info!("dod: complete");
    Ok(())
}

/* ---------- internals ---------- */

fn t_path(t: &EraseTarget) -> String {
    match t {
        EraseTarget::File { path } => path.clone(),
        EraseTarget::Device { path, .. } => path.clone(),
    }
}

struct Opened {
    file: std::fs::File,
    offset: u64,
    len: u64,
}

fn open_target(t: &EraseTarget) -> anyhow::Result<Opened> {
    use std::fs::OpenOptions;
    use std::path::Path;
    match t {
        EraseTarget::File { path } => {
            let p = Path::new(path);
            let file = OpenOptions::new().read(true).write(true).open(p)?;
            let len = file.metadata()?.len();
            Ok(Opened { file, offset: 0, len })
        }
        EraseTarget::Device { path, offset, len } => {
            let p = Path::new(path);
            let file = OpenOptions::new().read(true).write(true).open(p)?;
            let l = len.ok_or_else(|| anyhow::anyhow!("device length required for {path}"))?;
            Ok(Opened { file, offset: *offset, len: l })
        }
    }
}

fn compute_total_bytes(targets: &[EraseTarget]) -> anyhow::Result<u64> {
    let mut total = 0u64;
    for t in targets {
        match t {
            EraseTarget::File { path } => total = total.saturating_add(std::fs::metadata(path)?.len()),
            EraseTarget::Device { len, .. } => {
                total = total.saturating_add(len.ok_or_else(|| anyhow::anyhow!("device length required"))?)
            }
        }
    }
    Ok(total)
}

fn pat_name(p: Pattern) -> &'static str {
    match p {
        Pattern::Zero => "ZERO",
        Pattern::Ones => "ONES",
        Pattern::Random => "RANDOM",
        Pattern::Byte(_) => "BYTE",
    }
}
