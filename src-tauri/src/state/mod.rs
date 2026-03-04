#![forbid(unsafe_code)]
#![deny(missing_docs)]

use once_cell::sync::OnceCell;
use tracing_log::LogTracer;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{fmt, prelude::*};
pub mod db;
pub mod models;
pub mod app_state;

pub use app_state::AppState;

use crate::logging::audit::SqliteAuditLayer;
use crate::logging::fmt as ztfmt;

static INIT: OnceCell<()> = OnceCell::new();
static FILE_GUARD: OnceCell<WorkerGuard> = OnceCell::new();

pub fn init_logging(state: &AppState) -> anyhow::Result<()> {
    // Bridge `log` -> `tracing` (ignore if already set)
    let _ = LogTracer::init();

    INIT.get_or_init(|| {
        // 1) filter
        let filter = ztfmt::env_filter();

        // 2) stdout layer
        let stdout_layer = fmt::layer()
            .compact()
            .with_target(true)
            .with_level(true)
            .with_thread_ids(false)
            .with_thread_names(false)
            .with_timer(tracing_subscriber::fmt::time::SystemTime);

        // 3) rolling JSON file layer
        let (guard, nb_writer) = ztfmt::make_daily_file_writer(&state.log_dir);
        let _ = FILE_GUARD.set(guard);
        let file_layer = fmt::layer()
            .json()
            .flatten_event(true)
            .with_current_span(true)
            .with_span_list(true)
            .with_target(true)
            .with_level(true)
            .with_timer(tracing_subscriber::fmt::time::SystemTime)
            .with_writer(nb_writer);

        // 4) sqlite audit layer
        let sqlite_layer = SqliteAuditLayer::new((*state.pool).clone());

        // 5) compose subscriber and set it *without panicking*
        let subscriber = tracing_subscriber::registry()
            .with(filter)
            .with(stdout_layer)
            .with(file_layer)
            .with(sqlite_layer);

        let _ = tracing::subscriber::set_global_default(subscriber);
    });

    Ok(())
}
