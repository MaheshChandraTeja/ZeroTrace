//! Time helpers: UTC stamps for logs/receipts and small measurement tools.
//!
//! - Stable UTC (RFC3339) outputs.
//! - Monotonic stopwatch for profiling.
//! - No global state, no `unsafe`.

#![forbid(unsafe_code)]

use chrono::{DateTime, SecondsFormat, Utc};
use log::trace;
use std::time::{Duration, Instant, SystemTime};

/// Current UTC time as RFC3339 (second precision, Z suffix).
///
/// Example: `2025-09-03T16:20:00Z`
#[inline]
pub fn now_utc_rfc3339() -> String {
    let s = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    trace!("time::now_utc_rfc3339 -> {}", s);
    s
}

/// Current UTC time as a `chrono::DateTime`.
#[inline]
pub fn now_utc() -> DateTime<Utc> {
    let t = Utc::now();
    trace!("time::now_utc -> {}", t.to_rfc3339_opts(SecondsFormat::Secs, true));
    t
}

/// Unix epoch milliseconds (UTC).
#[inline]
pub fn unix_epoch_ms() -> i128 {
    let now = SystemTime::now();
    let ms = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| i128::from(d.as_millis() as i64))
        .unwrap_or_else(|e| {
            // System clock before epoch — extremely unlikely on modern systems.
            let d = e.duration();
            -(i128::from(d.as_millis() as i64))
        });
    trace!("time::unix_epoch_ms -> {}", ms);
    ms
}

/// A light stopwatch using the monotonic `Instant`.
///
/// Use it to measure hashing passes, I/O, etc, without touching wall-clock.
#[derive(Clone, Debug)]
pub struct Stopwatch {
    start: Instant,
    last: Instant,
}

impl Stopwatch {
    /// Start a new stopwatch (both `start` and `last` set to `now`).
    #[inline]
    pub fn start_new() -> Self {
        let now = Instant::now();
        Self { start: now, last: now }
    }

    /// Total elapsed since `start`.
    #[inline]
    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    /// Milliseconds since `start`.
    #[inline]
    pub fn elapsed_ms(&self) -> u128 {
        self.elapsed().as_millis()
    }

    /// Lap elapsed since the last `lap()` (or start if first call); resets lap origin.
    #[inline]
    pub fn lap(&mut self) -> Duration {
        let now = Instant::now();
        let d = now.duration_since(self.last);
        self.last = now;
        d
    }

    /// Format a human-readable brief, e.g., `123ms`, `2.3s`.
    #[inline]
    pub fn fmt_brief(d: Duration) -> String {
        if d.as_secs() == 0 {
            format!("{}ms", d.as_millis())
        } else {
            let secs = d.as_secs_f64();
            format!("{:.1}s", secs)
        }
    }
}

/// Sleep the current thread for at least `dur`.
///
/// For async contexts prefer `tokio::time::sleep(dur).await`.
#[inline]
pub fn sleep(dur: Duration) {
    std::thread::sleep(dur);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_brief() {
        assert_eq!(Stopwatch::fmt_brief(Duration::from_millis(42)), "42ms");
        let s = Stopwatch::fmt_brief(Duration::from_secs_f64(2.25));
        assert!(s.ends_with('s'));
    }

    #[test]
    fn test_stopwatch_lap() {
        let mut sw = Stopwatch::start_new();
        std::thread::sleep(Duration::from_millis(5));
        let first = sw.lap();
        assert!(first >= Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(5));
        let second = sw.lap();
        assert!(second >= Duration::from_millis(1));
        assert!(sw.elapsed() >= first + second);
    }
}
