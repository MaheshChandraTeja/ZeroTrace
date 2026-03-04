//! Verification passes: sample/full.
//!
//! - **Sample**: random offsets within targets; verify expected pattern if deterministic
//!   (ZERO/ONES/BYTE). For RANDOM, we only check for readable data (no I/O faults).
//! - **Full**: stream entire target and check expected pattern (or simply read).
//!
//! Designed for post-erase validation or spot checks between passes.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::ipc::types::{EraseTarget, PassPattern};
use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use crate::utils::rand as ztrand;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use tracing::{info, warn};
use serde::{Serialize, Deserialize};


/// Verification mode.
#[derive(Debug, Clone, Copy)]
pub enum VerifyMode {
    /// Random samples: `count` samples of `sample_len` bytes each.
    Sample { count: u32, sample_len: usize },
    /// Full linear read of all targets.
    Full,
}

/// Verification result and counters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyReport {
    /// Bytes checked (read).
    pub bytes_checked: u64,
    /// Number of samples (for Sample mode).
    pub samples_run: u32,
    /// Mismatched bytes encountered (pattern mismatch).
    pub mismatched: u64,
    /// I/O errors while reading.
    pub io_errors: u32,
    /// True if no mismatches and no I/O errors.
    pub ok: bool,
}

impl VerifyReport {
    fn ok() -> Self {
        Self { bytes_checked: 0, samples_run: 0, mismatched: 0, io_errors: 0, ok: true }
    }
}

/// Verify a set of targets given a mode and an optional **expected pattern**.
/// - If `expected` is `Some(ZERO/ONES/BYTE)`, bytes are compared to that pattern.
/// - If `expected` is `Some(RANDOM)` or `None`, we only check that reads succeed.
// --- keep signature the same (owning `expected` is fine here)
pub fn verify_targets(
    targets: &[EraseTarget],
    mode: VerifyMode,
    expected: Option<PassPattern>,
    db: Option<DbPool>,
) -> anyhow::Result<VerifyReport> {
    let mut rep = VerifyReport::ok();

    if let Some(db) = &db {
        audit_row(db, "INFO", "verify_begin", Some(serde_json::json!({
            "mode": mode_name(&mode),
            "expected": expected.as_ref().map(pattern_name)
        })));
    }

    match mode {
        VerifyMode::Sample { count, sample_len } => {
            for t in targets {
                let mut tgt = open_target(t)?;
                for _ in 0..count {
                    let off = if tgt.len <= sample_len as u64 {
                        0
                    } else {
                        ztrand::gen_range(0u64, tgt.len - sample_len as u64)
                    };

                    // pass a BORROW of the pattern
                    if let Err(e) = run_check(&mut tgt, off, sample_len, expected.as_ref(), &mut rep) {
                        rep.io_errors += 1;
                        warn!(path=%tgt.path, off, len=sample_len, err=%e, "verify: sample read error");
                    } else {
                        rep.samples_run += 1;
                    }
                }
            }
        }

        VerifyMode::Full => {
            let buf_len = 1024 * 1024;
            let mut buf = vec![0u8; buf_len];
            for t in targets {
                let mut tgt = open_target(t)?;
                let mut read_off = 0u64;
                while read_off < tgt.len {
                    let to_read = ((tgt.len - read_off) as usize).min(buf_len);
                    if let Err(e) = tgt.file.seek(SeekFrom::Start(read_off)) {
                        rep.io_errors += 1;
                        warn!(path=%tgt.path, off=read_off, err=%e, "verify: seek failed");
                        break;
                    }
                    match tgt.file.read(&mut buf[..to_read]) {
                        Ok(n) if n == 0 => break,
                        Ok(n) => {
                            rep.bytes_checked += n as u64;
                            if let Some(p) = expected.as_ref() {
                                // pass a BORROW; no clone
                                rep.mismatched += count_mismatch(&buf[..n], p) as u64;
                            }
                            read_off += n as u64;
                        }
                        Err(e) => {
                            rep.io_errors += 1;
                            warn!(path=%tgt.path, off=read_off, err=%e, "verify: read failed");
                            break;
                        }
                    }
                }
            }
        }
    }

    rep.ok = rep.mismatched == 0 && rep.io_errors == 0;

    if let Some(db) = &db {
        audit_row(db, "INFO", "verify_complete", Some(serde_json::json!({
            "mode": mode_name(&mode),
            "bytes_checked": rep.bytes_checked,
            "samples_run": rep.samples_run,
            "mismatched": rep.mismatched,
            "io_errors": rep.io_errors,
            "ok": rep.ok
        })));
    }
    info!(bytes=rep.bytes_checked, mismatched=rep.mismatched, io_errors=rep.io_errors, ok=rep.ok, "verify: done");
    Ok(rep)
}


/* ---------- internals ---------- */

struct Opened {
    file: std::fs::File,
    len: u64,
    path: String,
}

fn open_target(t: &EraseTarget) -> anyhow::Result<Opened> {
    match t {
        EraseTarget::File { path } => {
            let p = Path::new(path);
            let file = OpenOptions::new().read(true).open(p)?;
            let len = file.metadata()?.len();
            Ok(Opened { file, len, path: path.clone() })
        }
        EraseTarget::Device { path, len, .. } => {
            let p = Path::new(path);
            let file = OpenOptions::new().read(true).open(p)?;
            let l = len.ok_or_else(|| anyhow::anyhow!("device length required for {path}"))?;
            Ok(Opened { file, len: l, path: path.clone() })
        }
    }
}

fn run_check(
    tgt: &mut Opened,
    off: u64,
    len: usize,
    expected: Option<&PassPattern>,
    rep: &mut VerifyReport
) -> anyhow::Result<()> {
    let mut buf = vec![0u8; len];
    tgt.file.seek(SeekFrom::Start(off))?;
    tgt.file.read_exact(&mut buf)?;
    rep.bytes_checked += len as u64;

    if let Some(p) = expected {
        rep.mismatched += count_mismatch(&buf, p) as u64; // no clone
    }
    Ok(())
}

fn count_mismatch(buf: &[u8], pat: &PassPattern) -> usize {
    match pat {
        PassPattern::Zero => buf.iter().filter(|&&b| b != 0x00).count(),
        PassPattern::Ones => buf.iter().filter(|&&b| b != 0xFF).count(),
        PassPattern::Byte { value } => buf.iter().filter(|&&b| b != *value).count(),
        PassPattern::Random => 0, // cannot check content deterministically
    }
}

fn pattern_name(p: &PassPattern) -> &'static str {
    match p {
        PassPattern::Zero => "ZERO",
        PassPattern::Ones => "ONES",
        PassPattern::Random => "RANDOM",
        PassPattern::Byte { .. } => "BYTE",
    }
}

fn mode_name(m: &VerifyMode) -> &'static str {
    match m {
        VerifyMode::Sample { .. } => "SAMPLE",
        VerifyMode::Full => "FULL",
    }
}
