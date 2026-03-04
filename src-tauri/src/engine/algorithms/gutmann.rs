//! Peter Gutmann 35-pass algorithm.
//!
//! Layout:
//!  - Passes 1–4: random
//!  - Passes 5–31: encoding-specific fixed patterns (bytes below)
//!  - Passes 32–35: random
//!
//! Reference: Gutmann, “Secure Deletion of Data from Magnetic and Solid-State Memory” (1996).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::fs::bad_sector::BadSectorBook;
use crate::fs::secure_io::{overwrite_fd, OverwriteOpts, Pattern};
use crate::ipc::types::EraseTarget;
use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use tracing::info;

/// Execution options.
#[derive(Debug, Clone)]
pub struct Options {
    /// Chunk size (bytes). Default 4 MiB if `None`.
    pub chunk_size: Option<usize>,
    /// Verify per chunk.
    pub verify: bool,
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
            verify: false, // Gutmann is long; default disable verify for throughput.
            sector_size: 4096,
            max_retries: 3,
            db: None,
        }
    }
}

/// Execute Gutmann 35-pass method over `targets`.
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
    const TOTAL: u32 = 35;
    let total_bytes = compute_total_bytes(targets)?;
    let mut book = BadSectorBook::default();

    let mut seq: Vec<Pattern> = Vec::with_capacity(TOTAL as usize);

    // Passes 1..=4 random
    for _ in 0..4 {
        seq.push(Pattern::Random);
    }
    // Passes 5..=31 fixed patterns
    for &b in FIXED_PASSES.iter() {
        seq.push(Pattern::Byte(b));
    }
    // Passes 32..=35 random
    for _ in 0..4 {
        seq.push(Pattern::Random);
    }

    info!(passes = TOTAL, bytes = total_bytes, "gutmann: begin");

    for (pi, pat) in seq.into_iter().enumerate() {
        let mut wopts = OverwriteOpts::default();
        if let Some(cs) = opts.chunk_size {
            wopts.chunk = cs;
        }
        wopts.verify = opts.verify;
        wopts.sector_size = opts.sector_size;
        wopts.max_retries = opts.max_retries;

        let mut written = 0u64;
        for t in targets {
            let mut tgt = open_target(t)?;
            overwrite_fd(&mut tgt.file, tgt.offset, tgt.len, pat, &wopts, &mut book)?;
            written = written.saturating_add(tgt.len);

            if let Some(db) = &opts.db {
                audit_row(db, "INFO", "gutmann_pass_target_done", Some(serde_json::json!({
                    "pass_index": pi,
                    "pattern": pat_name(pat),
                    "path": t_path(t),
                    "len": tgt.len
                })));
            }

            progress(pi as u32, TOTAL, written, total_bytes);
        }
    }

    info!("gutmann: complete");
    Ok(())
}

/// Fixed pattern bytes used in Gutmann passes 5..=31.
///
/// Order per widely cited sequence: 0x55, 0xAA, 0x92, 0x49, 0x24,
/// 0x00..0xFF stepping by 0x11 (0x00, 0x11, .., 0xFF),
/// then 0x92, 0x49, 0x24, and 0x6D, 0xB6, 0xDB.
const FIXED_PASSES: &[u8] = &[
    0x55, 0xAA,
    0x92, 0x49, 0x24,
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF,
    0x92, 0x49, 0x24,
    0x6D, 0xB6, 0xDB,
];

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
