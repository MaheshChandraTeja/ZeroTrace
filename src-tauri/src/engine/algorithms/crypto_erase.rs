//! Cryptographic erase helpers.
//!
//! Modes:
//! - App-keystore: securely shred and remove a key file you manage.
//! - LUKS: call `cryptsetup luksErase <device>` (gated).
//! - OPAL SED: call `sedutil-cli --sanitize <device>` (gated).
//!
//! All destructive external commands require `allow_external=true` and are
//! `dry_run` by default for safety.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::fs::secure_io::{overwrite_fd, OverwriteOpts, Pattern};
use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use std::fs::OpenOptions;
use std::path::Path;
use std::process::Command;
use tracing::warn;

/// Options for crypto erase operations.
#[derive(Debug, Clone)]
pub struct Options {
    /// Allow running external commands (`cryptsetup`, `sedutil-cli`).
    pub allow_external: bool,
    /// Print commands but skip execution.
    pub dry_run: bool,
    /// Optional audit DB.
    pub db: Option<DbPool>,
}

impl Default for Options {
    fn default() -> Self {
        Self { allow_external: false, dry_run: true, db: None }
    }
}

/// Securely overwrite (shred) a keystore file and unlink it.
pub fn shred_key_file<P: AsRef<Path>>(path: P) -> anyhow::Result<()> {
    let p = path.as_ref();
    let mut f = OpenOptions::new().read(true).write(true).open(p)?;
    let len = f.metadata()?.len();

    // Pass 1: random
    let mut o = OverwriteOpts::default();
    o.verify = false;
    overwrite_fd(&mut f, 0, len, Pattern::Random, &o, &mut crate::fs::bad_sector::BadSectorBook::default())?;

    // Pass 2: zeros + fsync
    overwrite_fd(&mut f, 0, len, Pattern::Zero, &o, &mut crate::fs::bad_sector::BadSectorBook::default())?;
    f.sync_all()?;

    // Remove file
    std::fs::remove_file(p)?;
    Ok(())
}

/// LUKS: remove encryption metadata/keys. *Destructive*.
pub fn luks_erase<P: AsRef<Path>>(device: P, opts: &Options) -> anyhow::Result<()> {
    if !opts.allow_external {
        anyhow::bail!("allow_external=false; refusing to run cryptsetup");
    }
    let dev = device.as_ref().to_string_lossy().to_string();
    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "luks_erase_begin", Some(serde_json::json!({ "device": dev })));
    }

    if opts.dry_run {
        warn!(device=%dev, "luks_erase: dry_run=true (skipping)");
        return Ok(());
    }

    let status = Command::new("cryptsetup").args(["luksErase", &dev]).status()?;
    if !status.success() {
        anyhow::bail!("cryptsetup luksErase failed: {:?}", status.code());
    }

    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "luks_erase_done", Some(serde_json::json!({ "device": dev })));
    }
    Ok(())
}

/// OPAL SED sanitize via `sedutil-cli`. *Destructive*.
pub fn sedutil_sanitize<P: AsRef<Path>>(device: P, password: &str, opts: &Options) -> anyhow::Result<()> {
    if !opts.allow_external {
        anyhow::bail!("allow_external=false; refusing to run sedutil-cli");
    }
    let dev = device.as_ref().to_string_lossy().to_string();

    if opts.dry_run {
        warn!(device=%dev, "sedutil_sanitize: dry_run=true (skipping)");
        return Ok(());
    }

    let status = Command::new("sedutil-cli")
        .args(["--sanitize", password, &dev])
        .status()?;
    if !status.success() {
        anyhow::bail!("sedutil-cli --sanitize failed: {:?}", status.code());
    }

    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "sedutil_sanitize_done", Some(serde_json::json!({ "device": dev })));
    }
    Ok(())
}
