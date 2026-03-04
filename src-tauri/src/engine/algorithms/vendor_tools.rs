//! Wrappers for common OEM / platform secure-erase tools.
//!
//! These helpers check tool availability, build commands, and (optionally) run them.
//! All commands are **destructive** and require `allow_external=true`.
//!
//! Tools covered (best-effort):
//! - `hdparm` (ATA Secure Erase)
//! - `nvme` (nvme-cli: format / sanitize)
//! - `sg_format` (SCSI format unit)
//! - `sedutil-cli` (TCG OPAL SED sanitize)

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::logging::audit::audit as audit_row;
use crate::state::db::DbPool;
use std::process::Command;
use tracing::{info, warn};

/// Control how commands are executed.
#[derive(Debug, Clone)]
pub struct Options {
    /// Require explicit opt-in for destructive commands.
    pub allow_external: bool,
    /// Do not execute, only log.
    pub dry_run: bool,
    /// Optional audit DB.
    pub db: Option<DbPool>,
}

impl Default for Options {
    fn default() -> Self {
        Self { allow_external: false, dry_run: true, db: None }
    }
}

/// A simple spec for a command to run.
#[derive(Debug, Clone)]
pub struct CommandSpec {
    /// Executable name.
    pub program: String,
    /// Args vector.
    pub args: Vec<String>,
}

impl CommandSpec {
    /// Run the command (respecting `opts`).
    pub fn run(&self, opts: &Options, tag: &str) -> anyhow::Result<()> {
        if !opts.allow_external {
            anyhow::bail!("allow_external=false; refusing to execute {}", self.program);
        }
        if let Some(db) = &opts.db {
            audit_row(db, "INFO", "vendor_cmd", Some(serde_json::json!({
                "program": self.program,
                "args": self.args,
                "tag": tag
            })));
        }
        if opts.dry_run {
            warn!(tool=%self.program, args=?self.args, tag=%tag, "vendor_tools: dry_run=true (skipping)");
            return Ok(());
        }
        info!(tool=%self.program, args=?self.args, tag=%tag, "vendor_tools: exec");
        let status = Command::new(&self.program).args(&self.args).status()?;
        if !status.success() {
            anyhow::bail!("{} {:?} failed with {:?}", self.program, self.args, status.code());
        }
        Ok(())
    }
}

/// Build an `hdparm` secure erase command set.
pub fn hdparm_secure_erase(device: &str, password: &str) -> Vec<CommandSpec> {
    vec![
        CommandSpec { program: "hdparm".into(), args: vec!["-I".into(), device.into()] },
        CommandSpec {
            program: "hdparm".into(),
            args: vec!["--user-master".into(), "u".into(), "--security-set-pass".into(), password.into(), device.into()],
        },
        CommandSpec {
            program: "hdparm".into(),
            args: vec!["--user-master".into(), "u".into(), "--security-erase".into(), password.into(), device.into()],
        },
    ]
}

/// Build an `nvme` format (secure erase) command.
pub fn nvme_format(device: &str, ses: u8) -> CommandSpec {
    CommandSpec { program: "nvme".into(), args: vec!["format".into(), device.into(), format!("--ses={ses}")] }
}

/// Build a `sg_format` unit format (SCSI).
pub fn sg_format(device: &str) -> CommandSpec {
    CommandSpec { program: "sg_format".into(), args: vec!["--format".into(), device.into()] }
}

/// Build a `sedutil-cli` sanitize command (TCG OPAL SED).
pub fn sedutil_sanitize(device: &str, password: &str) -> CommandSpec {
    CommandSpec { program: "sedutil-cli".into(), args: vec!["--sanitize".into(), password.into(), device.into()] }
}
