//! ZeroTrace — log formatting utilities (no layers here).
use std::path::Path;

use tracing_appender::{non_blocking::{NonBlocking, WorkerGuard},rolling::Rotation,};
use tracing_subscriber::{fmt, registry::Registry, EnvFilter, Layer};

#[allow(dead_code)]
/// Build a human-readable stdout layer (compact, with target/level/time).
pub fn stdout_layer() -> impl Layer<Registry> {
    fmt::layer()
        .compact()
        .with_target(true)
        .with_level(true)
        .with_thread_ids(false)
        .with_thread_names(false)
        // Simple, portable timer (avoids extra `time` feature)
        .with_timer(tracing_subscriber::fmt::time::SystemTime)
}

#[allow(dead_code)]
/// Build a **daily-rotating JSON** file layer in `log_dir/zerotrace.log`.
/// Returns the non-blocking writer guard (must be kept alive) and the layer.
pub fn rolling_json_file_layer<P: AsRef<Path>>(
    log_dir: P,
) -> (tracing_appender::non_blocking::WorkerGuard, impl Layer<Registry>) {
    let appender = tracing_appender::rolling::RollingFileAppender::new(
        Rotation::DAILY,
        log_dir,
        "zerotrace.log",
    );
    let (nb_writer, guard) = tracing_appender::non_blocking(appender);
    let layer = fmt::layer()
        .json()
        .flatten_event(true)
        .with_current_span(true)
        .with_span_list(true)
        .with_target(true)
        .with_level(true)
        .with_timer(tracing_subscriber::fmt::time::SystemTime)
        .with_writer(nb_writer);
    (guard, layer)
}

/// Build an EnvFilter from ZT_LOG or fallback to "info".
pub fn env_filter() -> EnvFilter {
    if let Ok(spec) = std::env::var("ZT_LOG") {
        spec.parse::<EnvFilter>().unwrap_or_else(|_| EnvFilter::new("info"))
    } else {
        EnvFilter::new("info")
    }
}

/// Create a daily-rotating file appender wrapped in a non-blocking writer.
/// Keep the returned `WorkerGuard` alive for the process lifetime.
pub fn make_daily_file_writer<P: AsRef<Path>>(log_dir: P) -> (WorkerGuard, NonBlocking) {
    let appender = tracing_appender::rolling::daily(log_dir, "zerotrace.log");
    let (nb, guard) = tracing_appender::non_blocking(appender);
    (guard, nb)
}