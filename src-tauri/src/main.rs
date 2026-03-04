//! # Infinity Erasure (ZeroTrace)
//!
//! Tauri v2 entrypoint.
//! - Loads .env, builds `AppState`
//! - Initializes logging (stdout + JSON + SQLite audit)
//! - Starts scheduler (cron + task runner)
//! - Registers Tauri v2 commands and runs the app

#![forbid(unsafe_code)]

mod cmds;
mod deps;
mod error;
mod ipc;
mod logging;
mod state;
mod utils;
mod fs;
mod engine;
mod compliance;
mod scheduler;
mod reports;
mod metrics;

use crate::scheduler::{start_scheduler, SchedulerOptions};
use crate::state::{app_state::AppState, init_logging};
use tauri::Manager;
use tracing::info;
// Tauri v2 core plugins used by the frontend (permissions configured via capabilities)

fn main() {
    // 0) Load .env
    let _ = dotenvy::dotenv();

    // 1) Build shared AppState
    let state = AppState::init().expect("state init failed");

    // 2) Init logging
    init_logging(&state).expect("logging init failed");
    info!(
        db=%state.db_path.display(),
        logs=%state.log_dir.display(),
        build_hash=option_env!("GIT_HASH").unwrap_or("unknown"),
        build_time=option_env!("BUILD_TIME").unwrap_or(""),
        "ZeroTrace bootstrap"
    );
    
    // 3) Build Tauri app
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state.clone())
        .invoke_handler(tauri::generate_handler![
            // Core commands
            cmds::devices_list,
            cmds::job_start,
            cmds::report_export,
            cmds::report_fetch,
            cmds::logs_recent,
            cmds::logs_clear,
            cmds::jobs_recent,
            cmds::jobs_clear_history,
            // Reports & exports
            cmds::export_job_csv,
            cmds::export_job_json,
            cmds::generate_job_pdf,
            cmds::generate_cert_pdf,
            // Free-space wipe & verify helpers
            cmds::wipe_free_space_cmd,
            cmds::verify_sample_cmd,
            cmds::verify_full_cmd,
            // Plans & schedules
            cmds::plan_save,
            cmds::schedules_fetch,
            cmds::schedules_add,
            cmds::schedules_toggle,
            cmds::schedules_remove,
            // Scheduler control
            cmds::scheduler_enqueue_cmd,
            cmds::smartctl_status,
            cmds::smartctl_set_path,
            cmds::settings_defaults,
            // Optional dependencies helpers
            cmds::deps_status,
            cmds::deps_fetch,
        ])
        .setup(|app| {
            // 4) Start scheduler *here*, when `app` exists
            let sched = start_scheduler(
                app.handle().clone(),
                app.state::<AppState>(),
                SchedulerOptions::default(),
            );
            app.manage(sched);
            // Start telemetry publisher for Thermals & Power (periodic events)
            crate::engine::thermal_power::start_telemetry_publisher(app.handle().clone());
            info!(count = app.webview_windows().len(), "tauri setup complete");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Tauri v2 runtime error");
}



