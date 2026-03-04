//! Firmware-assisted ATA/NVMe secure erase helpers.
//!
//! **Dangerous / destructive** operations are gated by `allow_external`.
//! These wrappers shell out to vendor tools (`hdparm`, `nvme-cli`) with careful logging.
//!
//! - ATA/SATA: `hdparm --security-set-pass <pw> /dev/sdX` then `--security-erase <pw>`
//! - NVMe:     `nvme format /dev/nvmeXnY --ses=1` (or `--ses=2` for crypto-erase if supported)
//!
//! Requirements:
//! - Exclusive access to the device (not mounted, not in use).
//! - Root/admin privileges.
//!
//! Notes:
//! - We do not try to unfreeze drives automatically.
//! - Callers should preflight and confirm target paths.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use std::path::Path;
use std::process::Command;
use tracing::{error, info, warn};

/// Execution options for firmware erase.
#[derive(Debug, Clone)]
pub struct Options {
    /// Require explicit opt-in for destructive external commands.
    pub allow_external: bool,
    /// Dry-run prints commands but does not execute.
    pub dry_run: bool,
    /// Optional audit DB.
    pub db: Option<DbPool>,
}

impl Default for Options {
    fn default() -> Self {
        Self { allow_external: false, dry_run: true, db: None }
    }
}

/// Run ATA Secure Erase on `/dev/sdX` using `hdparm`.
///
/// `password` is a temporary passphrase; many drives clear it after erase.
pub fn ata_secure_erase<P: AsRef<Path>>(
    device: P,
    password: &str,
    opts: &Options,
) -> anyhow::Result<()> {
    let dev = device.as_ref();
    if !opts.allow_external {
        anyhow::bail!("allow_external=false; refusing to issue firmware erase");
    }
    let dev_s = dev.to_string_lossy().to_string();

    info!(device=%dev_s, "ata_secure_erase: begin");
    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "ata_secure_erase_begin", Some(serde_json::json!({ "device": dev_s })));
    }

    // 1) hdparm -I (visibility)
    run_cmd("hdparm", &["-I", &dev_s], opts, "hdparm_ident")?;

    // 2) Set a temporary password
    run_cmd("hdparm", &["--user-master", "u", "--security-set-pass", password, &dev_s], opts, "hdparm_set_pass")?;

    // 3) Secure erase
    run_cmd("hdparm", &["--user-master", "u", "--security-erase", password, &dev_s], opts, "hdparm_erase")?;

    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "ata_secure_erase_done", Some(serde_json::json!({ "device": dev_s })));
    }
    info!(device=%dev_s, "ata_secure_erase: done");
    Ok(())
}

/// Run NVMe secure erase / format (`ses=1` user data erase, `ses=2` crypto-erase).
pub fn nvme_secure_erase<P: AsRef<Path>>(
    device: P,
    ses: u8,
    opts: &Options,
) -> anyhow::Result<()> {
    let dev = device.as_ref();
    if !opts.allow_external {
        anyhow::bail!("allow_external=false; refusing to issue firmware erase");
    }
    if !(ses == 0 || ses == 1 || ses == 2) {
        anyhow::bail!("invalid ses value (0..=2)");
    }
    let dev_s = dev.to_string_lossy().to_string();

    info!(device=%dev_s, ses, "nvme_secure_erase: begin");
    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "nvme_secure_erase_begin", Some(serde_json::json!({ "device": dev_s, "ses": ses })));
    }

    // nvme format /dev/nvmeXnY --ses=<ses>
    run_cmd("nvme", &["format", &dev_s, &format!("--ses={}", ses)], opts, "nvme_format")?;

    if let Some(db) = &opts.db {
        audit_row(db, "INFO", "nvme_secure_erase_done", Some(serde_json::json!({ "device": dev_s, "ses": ses })));
    }
    info!(device=%dev_s, "nvme_secure_erase: done");
    Ok(())
}

/* ---------- internals ---------- */

fn run_cmd(bin: &str, args: &[impl AsRef<str>], opts: &Options, tag: &str) -> anyhow::Result<()> {
    let argv: Vec<String> = args.iter().map(|a| a.as_ref().to_string()).collect();

    if opts.dry_run {
        warn!(tool=%bin, args=?argv, tag=%tag, "firmware_erase: dry_run=true (skipping execution)");
        return Ok(());
    }

    info!(tool=%bin, args=?argv, tag=%tag, "firmware_erase: exec");
    let status = Command::new(bin).args(&argv).status()?;
    if !status.success() {
        error!(tool=%bin, code=?status.code(), tag=%tag, "firmware_erase: command failed");
        anyhow::bail!("command {} {:?} failed with {:?}", bin, argv, status.code());
    }
    Ok(())
}
