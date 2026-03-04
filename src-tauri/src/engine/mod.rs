//! Engine entrypoint and public re-exports for ZeroTrace.
//!
//! This surface is UI-agnostic and callable from Tauri v2 commands.
//!
//! Modules:
//! - `dispatcher`: routes a plan to software passes or algorithm runners
//! - `verify`: sample/full verification helpers
//! - `free_space`: secure free-space wiping
//! - `cross_drive`, `dual_mode`, `profiles`, `snapshot`, `thermal_power`: orchestration/utilities

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod dispatcher;
pub mod verify;
pub mod free_space;
pub mod cross_drive;
pub mod dual_mode;
pub mod snapshot;
pub mod profiles;
pub mod thermal_power;
pub mod algorithms;

// Re-exports for convenience at `engine::*`.
// pub use dispatcher::{run_algorithm_for_groups, run_software_pass_plan, DispatchOptions, JobContext};
// pub use free_space::{wipe_free_space, FreeSpaceOptions, FreeSpaceReport};
// pub use verify::{verify_targets, VerifyMode, VerifyReport};
