//! Secure filesystem write/truncate/trim helpers for ZeroTrace.
//!
//! Capabilities:
//! - Chunked overwrite with patterns (zero, 0xFF, random).
//! - Optional read-back verification (per-chunk).
//! - TRIM / punch-hole (Unix) to release blocks to the device.
//! - Durable sync (`flush + sync_all`) and metadata preservation.
//!
//! Design:
//! - No `unsafe`.
//! - Platform-specific optimizations are `cfg`-gated but always have a safe fallback.
//! - Emits `tracing` events with offsets/lengths to audit trail.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::fs::bad_sector::{record_bad_sector, BadSectorBook, WriteDecision};
use crate::utils::{rand as ztrand};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;
use tracing::{info, instrument, trace, warn};

/// Default chunk size for streaming writes (4 MiB).
pub const DEFAULT_CHUNK: usize = 4 * 1024 * 1024;

/// Overwrite pattern selector.
#[derive(Debug, Clone, Copy)]
pub enum Pattern {
    /// Zeroes (0x00).
    Zero,
    /// Ones (0xFF).
    Ones,
    /// Cryptographically random bytes (per chunk).
    Random,
    /// Constant byte.
    Byte(u8),
}

impl Pattern {
    fn fill(&self, buf: &mut [u8]) {
        match self {
            Pattern::Zero => buf.fill(0),
            Pattern::Ones => buf.fill(0xFF),
            Pattern::Random => ztrand::overwrite_with_random(buf),
            Pattern::Byte(v) => buf.fill(*v),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Pattern::Zero => "ZERO",
            Pattern::Ones => "ONES",
            Pattern::Random => "RANDOM",
            Pattern::Byte(_) => "BYTE",
        }
    }
}

/// Options for secure overwrite behavior.
#[derive(Debug, Clone)]
pub struct OverwriteOpts {
    /// Chunk size for streaming.
    pub chunk: usize,
    /// Verify every chunk by reading back after write.
    pub verify: bool,
    /// Max retries per failing chunk.
    pub max_retries: u32,
    /// Sector size hint (alignment for skip windows).
    pub sector_size: u64,
}

impl Default for OverwriteOpts {
    fn default() -> Self {
        Self {
            chunk: DEFAULT_CHUNK,
            verify: true,
            max_retries: 3,
            sector_size: 4096,
        }
    }
}

/// Securely overwrite the entire file (or block device) with `pattern`.
///
/// Writes in chunks, optionally verifies each chunk, syncs to media, and
/// tolerates bad sectors by recording them into `book`.
#[instrument(skip_all, fields(path = %path.as_ref().display(), pattern = %pattern.name()))]
pub fn overwrite_path<P: AsRef<Path>>(
    path: P,
    pattern: Pattern,
    mut opts: OverwriteOpts,
    book: &mut BadSectorBook,
) -> anyhow::Result<()> {
    let path = path.as_ref();
    let mut f = OpenOptions::new().read(true).write(true).open(path)?;
    let len = f.metadata()?.len();

    if opts.chunk == 0 {
        opts.chunk = DEFAULT_CHUNK;
    }
    info!(len, "secure_io: overwrite start");

    overwrite_fd(&mut f, 0, len, pattern, &opts, book)?;

    // Flush & sync for durability
    f.flush()?;
    f.sync_all()?;
    info!("secure_io: overwrite complete");
    Ok(())
}

/// Overwrite byte range `[offset, offset+len)` with `pattern`.
///
/// On errors, records bad sectors and skips forward by sector windows.
#[instrument(skip_all)]
pub fn overwrite_fd(
    f: &mut File,
    mut offset: u64,
    len: u64,
    pattern: Pattern,
    opts: &OverwriteOpts,
    book: &mut BadSectorBook,
) -> anyhow::Result<()> {
    let end = offset.saturating_add(len);
    let mut buf = vec![0u8; opts.chunk];

    while offset < end {
        let remain = (end - offset) as usize;
        let take = remain.min(buf.len());
        let slice = &mut buf[..take];

        pattern.fill(slice);

        // Decide whether we can attempt this write (may be in a known-bad zone)
        match book.decide(offset, take as u64, opts.sector_size) {
            WriteDecision::Skip(skip_to) => {
                warn!(off = offset, skip_to, "secure_io: skipping known-bad region");
                offset = skip_to;
                continue;
            }
            WriteDecision::Try => {}
        }

        if let Err(e) = f.seek(SeekFrom::Start(offset)) {
            record_bad_sector(book, offset, take as u64, e.raw_os_error(), "seek_failed");
            offset = align_up(offset + opts.sector_size, opts.sector_size);
            continue;
        }

        let mut attempts = 0u32;
        loop {
            attempts += 1;
            match f.write_all(slice) {
                Ok(()) => {
                    trace!(off = offset, n = take, "secure_io: wrote chunk");
                    break;
                }
                Err(e) => {
                    warn!(off = offset, n = take, attempts, err = %e, "secure_io: write error");
                    record_bad_sector(book, offset, take as u64, e.raw_os_error(), "write_failed");
                    if attempts > opts.max_retries {
                        // advance to next aligned window
                        offset = align_up(offset + opts.sector_size, opts.sector_size);
                        break;
                    } else {
                        std::thread::sleep(Duration::from_millis(25 * attempts as u64));
                        continue;
                    }
                }
            }
        }

        // Optional verify
        if opts.verify {
            if let Err(e) = f.seek(SeekFrom::Start(offset)) {
                record_bad_sector(book, offset, take as u64, e.raw_os_error(), "seek_for_verify_failed");
            } else {
                let mut verify = vec![0u8; take];
                if let Err(e) = f.read_exact(&mut verify) {
                    record_bad_sector(book, offset, take as u64, e.raw_os_error(), "read_verify_failed");
                } else if verify != slice {
                    warn!(off = offset, n = take, "secure_io: verify mismatch");
                    record_bad_sector(book, offset, take as u64, None, "verify_mismatch");
                }
            }
        }

        offset = offset.saturating_add(take as u64);
    }

    Ok(())
}

/// Securely truncate a file to `new_len` and sync metadata.#[instrument(skip_all, fields(path = %path.as_ref().display(), new_len))]
pub fn truncate_sync<P: AsRef<Path>>(path: P, new_len: u64) -> anyhow::Result<()> {
    let path = path.as_ref();
    let f = OpenOptions::new().read(true).write(true).open(path)?;
    f.set_len(new_len)?;
    f.sync_data()?; // metadata + data
    info!("secure_io: truncated");
    Ok(())
}

/// Attempt to punch a hole/TRIM in `[offset, len)` to release storage.
///
/// On Unix, uses `fallocate` flags where supported. Else, falls back to
/// zero-writing the range (still safe).
#[instrument(skip_all)]
pub fn trim_or_zero(f: &mut File, offset: u64, len: u64) -> anyhow::Result<()> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use nix::fcntl::{fallocate, FallocateFlags};
        use std::os::fd::AsRawFd;
        // Try ZERO_RANGE first for fast logical zeroing, then PUNCH_HOLE.
        let fd = f.as_raw_fd();
        let res = fallocate(fd, FallocateFlags::FALLOC_FL_ZERO_RANGE, offset as i64, len as i64);
        if res.is_ok() {
            info!(off = offset, len, "secure_io: zero_range");
            return Ok(());
        }
        let res = fallocate(
            fd,
            FallocateFlags::FALLOC_FL_PUNCH_HOLE | FallocateFlags::FALLOC_FL_KEEP_SIZE,
            offset as i64,
            len as i64,
        );
        if res.is_ok() {
            info!(off = offset, len, "secure_io: punch_hole");
            return Ok(());
        }
        warn!(off = offset, len, "secure_io: fallocate not supported — falling back to zeros");
    }
    // Fallback: write zeros (durable, but slower)
    let mut opts = OverwriteOpts::default();
    opts.verify = false;
    overwrite_fd(f, offset, len, Pattern::Zero, &opts, &mut BadSectorBook::default())?;
    Ok(())
}

/// Align value up to the next multiple of `align` (must be > 0).
fn align_up(v: u64, align: u64) -> u64 {
    if align == 0 {
        return v;
    }
    ((v + align - 1) / align) * align
}
