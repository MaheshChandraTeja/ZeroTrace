//! NIST SP 800-88 Rev.1 (2014) — Clear/Purge helpers.
//!
//! Methods implemented (software-centric):
//! - `Clear::Zero`  : overwrite with zeros + verify
//! - `Clear::Random`: overwrite with cryptographic random + verify
//! - `Purge::Trim`  : logical zero/TRIM (hole punching) where supported; otherwise zero
//! - `Purge::Crypto`: delegate to crypto erasure (separate module) or firmware tool
//!
//! Note: Hardware purge (e.g., sanitize, block erase, firmware secure erase) is often
//! preferred on SSD/NVMe and is handled via `ata_secure_erase` / `vendor_tools`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::fs::bad_sector::BadSectorBook;
use crate::fs::secure_io::{overwrite_fd, trim_or_zero, OverwriteOpts, Pattern};
use crate::ipc::types::EraseTarget;
use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use tracing::info;

/// NIST action selection.
#[derive(Debug, Clone)]
pub enum Method {
    /// Clear with zeros (verify).
    ClearZero,
    /// Clear with random (verify).
    ClearRandom,
    /// Purge via TRIM/punch-hole fallback to zeros.
    PurgeTrim,
}

#[derive(Debug, Clone)]
/// Execution options.
pub struct Options {
    /// Chunk size (bytes). Default 4 MiB if `None`.
    pub chunk_size: Option<usize>,
    /// Sector size hint.
    pub sector_size: u64,
    /// Max retries.
    pub max_retries: u32,
    /// Optional audit DB.
    pub db: Option<DbPool>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            chunk_size: None,
            sector_size: 4096,
            max_retries: 3,
            db: None,
        }
    }
}

/// Execute NIST method over targets.
///
/// `progress(pass_idx, total_passes, bytes_done, bytes_total)`.
pub fn execute<TProg>(
    method: Method,
    targets: &[EraseTarget],
    opts: Options,
    mut progress: TProg,
) -> anyhow::Result<()>
where
    TProg: FnMut(u32, u32, u64, u64) + Send,
{
    let total_bytes = compute_total_bytes(targets)?;
    let total_passes = 1u32; // these modes perform single logical pass
    let mut book = BadSectorBook::default();

    info!(bytes = total_bytes, method = ?method, "nist: begin");

    match method {
        Method::ClearZero | Method::ClearRandom => {
            let pat = if matches!(method, Method::ClearZero) { Pattern::Zero } else { Pattern::Random };
            let mut wopts = OverwriteOpts::default();
            if let Some(cs) = opts.chunk_size {
                wopts.chunk = cs;
            }
            wopts.verify = true;
            wopts.sector_size = opts.sector_size;
            wopts.max_retries = opts.max_retries;

            let mut written = 0u64;
            for t in targets {
                let mut tgt = open_target(t)?;
                overwrite_fd(&mut tgt.file, tgt.offset, tgt.len, pat, &wopts, &mut book)?;
                written = written.saturating_add(tgt.len);

                if let Some(db) = &opts.db {
                    audit_row(db, "INFO", "nist_clear_done", Some(serde_json::json!({
                        "path": t_path(t),
                        "len": tgt.len,
                        "pattern": if matches!(method, Method::ClearZero) { "ZERO" } else { "RANDOM" }
                    })));
                }
                progress(0, total_passes, written, total_bytes);
            }
        }
        Method::PurgeTrim => {
            // Try a trim/zero-range for files; falls back to zero overwrite.
            let mut processed = 0u64;
            for t in targets {
                let mut tgt = open_target(t)?;
                trim_or_zero(&mut tgt.file, tgt.offset, tgt.len)?;
                processed = processed.saturating_add(tgt.len);

                if let Some(db) = &opts.db {
                    audit_row(db, "INFO", "nist_purge_trim", Some(serde_json::json!({
                        "path": t_path(t),
                        "len": tgt.len
                    })));
                }
                progress(0, total_passes, processed, total_bytes);
            }
        }
    }

    info!("nist: complete");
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
