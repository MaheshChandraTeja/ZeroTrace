//! Adaptive erase profiles.
//!
//! Provide high-level **profiles** that map to algorithm plans based on device
//! characteristics (bus type, capacity, SMART health) and compliance targets.
//!
//! Typical use in UI:
//!  1) Enumerate devices → choose a `ProfileId`.
//!  2) Call `resolve_plan(...)` to get an `AlgorithmPlan` + tuned options.
//!  3) Execute via `cross_drive::execute_multi(...)` or `dual_mode::run_dual_mode(...)`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::engine::algorithms::{dod, gutmann, nist, ata_secure_erase as ata};
use crate::engine::cross_drive::AlgorithmPlan;
use crate::fs::devices::{Bus, DeviceInfo};
use crate::state::db::DbPool;

/// Built-in profile identifiers.
#[derive(Debug, Clone, Copy)]
pub enum ProfileId {
    /// Fast purge on SSD/NVMe (firmware if allowed; else NIST Purge).
    SsdFastPurge,
    /// Deep wipe for HDD or unknown media (DoD 3-pass).
    HddDeepWipe,
    /// Compliance: NIST 800-88 Clear (single pass + verify).
    NistClear,
    /// Legacy Gutmann (35-pass) for special cases.
    LegacyGutmann,
    /// Auto choose between SSD purge and HDD wipe.
    Auto,
}

/// User-tunable knobs.
#[derive(Debug, Clone)]
pub struct Options {
    /// Allow firmware erase when possible.
    pub allow_firmware: bool,
    /// Use verify on software passes.
    pub verify: bool,
    /// Chunk size override (bytes).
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
            allow_firmware: false,
            verify: true,
            chunk_size: None,
            sector_size: 4096,
            max_retries: 3,
            db: None,
        }
    }
}

/// Map `(profile, device)` → `AlgorithmPlan` with tuned options.
pub fn resolve_plan(profile: ProfileId, dev: &DeviceInfo, opts: &Options) -> AlgorithmPlan {
    match profile {
        ProfileId::Auto => {
            match dev.bus {
                Bus::Nvme | Bus::Usb => {
                    if opts.allow_firmware {
                        AlgorithmPlan::Ata(ata::Options { allow_external: true, dry_run: true, db: opts.db.clone() })
                    } else {
                        AlgorithmPlan::Nist(nist::Method::PurgeTrim, nist::Options { chunk_size: opts.chunk_size, sector_size: opts.sector_size, max_retries: opts.max_retries, db: opts.db.clone() })
                    }
                }
                _ => {
                    AlgorithmPlan::DoD(dod::Options { variant: dod::DoDVariant::ThreePass, chunk_size: opts.chunk_size, verify: opts.verify, sector_size: opts.sector_size, max_retries: opts.max_retries, db: opts.db.clone() })
                }
            }
        }
        ProfileId::SsdFastPurge => {
            if opts.allow_firmware {
                AlgorithmPlan::Ata(ata::Options { allow_external: true, dry_run: true, db: opts.db.clone() })
            } else {
                AlgorithmPlan::Nist(nist::Method::PurgeTrim, nist::Options { chunk_size: opts.chunk_size, sector_size: opts.sector_size, max_retries: opts.max_retries, db: opts.db.clone() })
            }
        }
        ProfileId::HddDeepWipe => {
            AlgorithmPlan::DoD(dod::Options { variant: dod::DoDVariant::ThreePass, chunk_size: opts.chunk_size, verify: opts.verify, sector_size: opts.sector_size, max_retries: opts.max_retries, db: opts.db.clone() })
        }
        ProfileId::NistClear => {
            AlgorithmPlan::Nist(nist::Method::ClearZero, nist::Options { chunk_size: opts.chunk_size, sector_size: opts.sector_size, max_retries: opts.max_retries, db: opts.db.clone() })
        }
        ProfileId::LegacyGutmann => {
            AlgorithmPlan::Gutmann(gutmann::Options { chunk_size: opts.chunk_size, verify: false, sector_size: opts.sector_size, max_retries: opts.max_retries, db: opts.db.clone() })
        }
    }
}
