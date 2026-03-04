//! Secure free-space wiping for filesystems.
//!
//! Strategy:
//! - For each directory/volume root, create large temp files and write in chunks
//!   (`ZERO`, `ONES`, or `RANDOM`) until ENOSPC.
//! - `fsync` data + metadata, then unlink files to return space.
//! - Emits detailed audit rows for traceability.
//!
//! Notes:
//! - Leaves a small **reserve** to avoid impacting the system (configurable).
//! - Honors throttling by allowing callers to adapt `chunk_size` between loops.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::fs::bad_sector::BadSectorBook;
use crate::fs::secure_io::{overwrite_fd, OverwriteOpts, Pattern};
use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use fs2::free_space as fs_free_space;
use std::fs::{OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use tracing::{debug, info, warn};

/// Options for free space wiping.
#[derive(Debug, Clone)]
pub struct FreeSpaceOptions {
    /// Directories/volume roots to wipe free space on.
    pub roots: Vec<PathBuf>,
    /// Pattern to write into filler files.
    pub pattern: Pattern,
    /// Chunk size (bytes).
    pub chunk_size: usize,
    /// Keep at least this many bytes free (per root).
    pub reserve_bytes: u64,
    /// Max number of temp files to cycle per root.
    pub max_files_per_root: u32,
    /// Optional audit DB.
    pub db: Option<DbPool>,
}

impl Default for FreeSpaceOptions {
    fn default() -> Self {
        Self {
            roots: vec![PathBuf::from(".")],
            pattern: Pattern::Random,
            chunk_size: 4 * 1024 * 1024,
            reserve_bytes: 128 * 1024 * 1024, // leave 128 MiB
            max_files_per_root: 3,
            db: None,
        }
    }
}

/// Summary of a free-space wipe run.
#[derive(Debug, Clone)]
pub struct FreeSpaceReport {
    /// Per-root bytes written.
    pub bytes_written: Vec<(PathBuf, u64)>,
    /// Total bytes written.
    pub total_written: u64,
}

impl FreeSpaceReport {
    fn new() -> Self {
        Self { bytes_written: Vec::new(), total_written: 0 }
    }
}

/// Wipe free space across configured roots by filling temp files and removing them.
///
/// Returns a report containing per-root and total bytes written.
pub fn wipe_free_space(opts: &FreeSpaceOptions) -> anyhow::Result<FreeSpaceReport> {
    let mut report = FreeSpaceReport::new();

    for root in &opts.roots {
        let written = wipe_root(root, opts)?;
        report.total_written = report.total_written.saturating_add(written);
        report.bytes_written.push((root.clone(), written));
    }

    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "free_space_complete", Some(serde_json::json!({
            "total_written": report.total_written
        })));
    }
    info!(total_written=report.total_written, "free_space: complete");
    Ok(report)
}

/* ---------- internals ---------- */

fn wipe_root(root: &Path, opts: &FreeSpaceOptions) -> anyhow::Result<u64> {
    std::fs::create_dir_all(root)?;
    let mut written_total: u64 = 0;
    let mut book = BadSectorBook::default();

    for idx in 0..opts.max_files_per_root {
        // reserve check
        let free = fs_free_space(root)?;
        if free <= opts.reserve_bytes {
            debug!(root=%root.display(), free, reserve=opts.reserve_bytes, "free_space: reserve hit");
            break;
        }
        let target_bytes = free.saturating_sub(opts.reserve_bytes);

        let tmp_path = root.join(format!(".zerotrace-wipe-{}.bin", idx));
        if let Some(db) = &opts.db {
            audit_row(db, "INFO", "free_space_file_begin", Some(serde_json::json!({
                "root": root.display().to_string(), "path": tmp_path.display().to_string(),
                "target_bytes": target_bytes
            })));
        }

        let mut f = OpenOptions::new().create(true).read(true).write(true).open(&tmp_path)?;
        // ensure we actually allocate by writing payload (no sparse)
        let mut offset = 0u64;
        let mut wopts = OverwriteOpts::default();
        wopts.chunk = opts.chunk_size;
        wopts.verify = false;

        loop {
            let left = target_bytes.saturating_sub(offset);
            if left == 0 { break; }
            let len = (left as usize).min(opts.chunk_size) as u64;

            // Write a single chunk (reuse secure_io overwrite on the fly)
            // We use overwrite_fd on each chunk range to inherit bad-sector handling and logging.
            // For a single-chunk write, we set opts appropriately.
            match overwrite_fd(&mut f, offset, len, opts.pattern, &wopts, &mut book) {
                Ok(()) => {
                    offset = offset.saturating_add(len);
                }
                Err(e) => {
                    // If ENOSPC: stop this file, sync and continue to next.
                    if is_enospc(&e) {
                        warn!(path=%tmp_path.display(), off=offset, "free_space: ENOSPC");
                        break;
                    } else {
                        // Record & continue; disk may have odd regions; try advancing.
                        warn!(path=%tmp_path.display(), off=offset, err=%e, "free_space: write error");
                        offset = offset.saturating_add(len);
                    }
                }
            }
        }

        // Sync and remove
        let _ = f.sync_all();
        let size = f.metadata().map(|m| m.len()).unwrap_or(offset);
        drop(f);
        let _ = std::fs::remove_file(&tmp_path);

        written_total = written_total.saturating_add(size);

        if let Some(db) = &opts.db {
            audit_row(db, "INFO", "free_space_file_done", Some(serde_json::json!({
                "path": tmp_path.display().to_string(),
                "bytes": size
            })));
        }

        // Re-check reserve before another file
        let free_now = fs_free_space(root)?;
        if free_now <= opts.reserve_bytes {
            debug!(root=%root.display(), free=free_now, "free_space: reserve reached");
            break;
        }
    }

    info!(root=%root.display(), written=written_total, "free_space: root complete");
    Ok(written_total)
}

fn is_enospc(e: &anyhow::Error) -> bool {
    // Try IO error downcast and check kind/code.
    if let Some(ioe) = e.downcast_ref::<io::Error>() {
        return ioe.kind() == ErrorKind::Other || ioe.kind() == ErrorKind::WriteZero || ioe.kind() == ErrorKind::OutOfMemory
            || ioe.raw_os_error() == Some(28); // ENOSPC on Unix
    }
    false
}
