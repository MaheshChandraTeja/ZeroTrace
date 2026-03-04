//! Bad sector detection, recording, and resilient write policy.
//!
//! Purpose:
//! - Centralize how we *recognize* I/O errors that map to "bad media".
//! - Record them with offsets/lengths for reporting & later avoidance.
//! - Provide a small policy engine to skip known-bad regions on subsequent passes.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use serde::{Deserialize, Serialize};
use std::cmp::{max, min};
use std::io;
use std::ops::Range;
use tracing::{warn, trace};

/// A detected bad region in bytes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BadSector {
    /// Inclusive start offset (bytes from beginning).
    pub offset: u64,
    /// Length in bytes (covers at least one sector).
    pub len: u64,
    /// Platform error code if known (`raw_os_error`).
    pub os_code: Option<i32>,
    /// Human tag (write_failed, verify_mismatch, etc.).
    pub reason: String,
}

/// In-memory book of bad regions (merged and sorted).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BadSectorBook {
    regions: Vec<Range<u64>>, // [start, end)
}

impl BadSectorBook {
    /// Insert a region and merge overlaps.
    pub fn insert(&mut self, start: u64, len: u64) {
        let mut r = Range { start, end: start.saturating_add(len) };
        // Merge with existing
        let mut out = Vec::with_capacity(self.regions.len() + 1);
        let mut inserted = false;
        for it in self.regions.drain(..) {
            if r.end < it.start {
                if !inserted {
                    out.push(r.clone());
                    inserted = true;
                }
                out.push(it);
            } else if it.end < r.start {
                out.push(it);
            } else {
                // overlap → merge
                r.start = min(r.start, it.start);
                r.end = max(r.end, it.end);
            }
        }
        if !inserted {
            out.push(r);
        }
        out.sort_by_key(|x| x.start);
        self.regions = out;
        trace!("bad_sector: regions={:?}", self.regions);
    }

    /// Ask the policy if we should attempt a write or skip to next good offset.
    pub fn decide(&self, offset: u64, len: u64, sector_size: u64) -> WriteDecision {
        let end = offset.saturating_add(len);
        for r in &self.regions {
            if end <= r.start || offset >= r.end {
                continue;
            }
            // Overlap found → skip to end aligned
            let skip_to = align_up(r.end, sector_size);
            return WriteDecision::Skip(skip_to);
        }
        WriteDecision::Try
    }

    /// Return a copy of the consolidated regions.
    pub fn regions(&self) -> Vec<Range<u64>> {
        self.regions.clone()
    }
}

/// What to do with a proposed write operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteDecision {
    /// Attempt the write.
    Try,
    /// Skip to the provided offset (next plausible good boundary).
    Skip(u64),
}

/// Record a bad sector into the book with sector-aligned padding.
pub fn record_bad_sector(
    book: &mut BadSectorBook,
    offset: u64,
    len: u64,
    os_code: Option<i32>,
    reason: &str,
) {
    let sector = 4096u64;
    let start = offset / sector * sector;
    let end = ((offset + len + sector - 1) / sector) * sector;
    let adj_len = end.saturating_sub(start);

    warn!(off = offset, len, os_code, reason, "bad_sector: recorded");
    book.insert(start, adj_len);
}

/// Heuristic: is this IO error likely to be "media" rather than transient?
pub fn is_media_error(e: &io::Error) -> bool {
    match e.kind() {
        io::ErrorKind::Other | io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => true,
        io::ErrorKind::TimedOut | io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock => false,
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied | io::ErrorKind::AlreadyExists => false,
        _ => {
            if let Some(code) = e.raw_os_error() {
                // Common platform codes
                // Linux: EIO(5), EREMOTEIO(121)
                // Windows: ERROR_CRC(23), ERROR_IO_DEVICE(1117)
                // macOS: EIO(5)
                matches!(code, 5 | 121 | 23 | 1117)
            } else {
                false
            }
        }
    }
}

/// Align value up to multiple of `align`.
fn align_up(v: u64, align: u64) -> u64 {
    if align == 0 {
        return v;
    }
    ((v + align - 1) / align) * align
}
