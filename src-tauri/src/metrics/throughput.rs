//! Throughput tracking and computation utilities.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// A throughput sample.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sample {
    /// Timestamp (UTC).
    pub ts_utc: String,
    /// Bytes completed at this time (cumulative).
    pub bytes_done: u64,
}

/// Computed rate at a point (MB/s).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RatePoint {
    /// Timestamp (from the second sample in a delta).
    pub ts_utc: String,
    /// MB/s over the interval.
    pub mb_per_sec: f64,
}

/// Sliding-window tracker for real-time jobs.
#[derive(Debug, Clone)]
pub struct ThroughputTracker {
    window: usize,
    samples: Vec<Sample>,
}

impl ThroughputTracker {
    /// Create with a given smoothing window (number of deltas).
    pub fn new(window: usize) -> Self { Self { window: window.max(1), samples: Vec::new() } }

    /// Record a sample (now).
    pub fn record_now(&mut self, bytes_done: u64) {
        self.samples.push(Sample { ts_utc: Utc::now().to_rfc3339(), bytes_done });
        if self.samples.len() > 4096 { self.samples.drain(0..self.samples.len().saturating_sub(4096)); }
    }

    /// Compute smoothed MB/s series (per-sample delta divided by elapsed seconds).
    pub fn rates(&self) -> Vec<RatePoint> {
        compute_rates(&self.samples, self.window)
    }

    /// Expose samples for persistence/UI.
    pub fn samples(&self) -> &[Sample] { &self.samples }
}

/// Compute MB/s from samples, smoothed by a window (simple moving average).
pub fn compute_rates(samples: &[Sample], window: usize) -> Vec<RatePoint> {
    if samples.len() < 2 { return Vec::new(); }
    // raw delta rates
    let mut raw: Vec<RatePoint> = Vec::with_capacity(samples.len() - 1);
    for w in samples.windows(2) {
        let a = &w[0];
        let b = &w[1];
        let ta = DateTime::parse_from_rfc3339(&a.ts_utc).ok().map(|d| d.with_timezone(&Utc));
        let tb = DateTime::parse_from_rfc3339(&b.ts_utc).ok().map(|d| d.with_timezone(&Utc));
        if let (Some(ta), Some(tb)) = (ta, tb) {
            let secs = (tb - ta).num_milliseconds().max(1) as f64 / 1000.0;
            let delta = b.bytes_done.saturating_sub(a.bytes_done) as f64;
            raw.push(RatePoint { ts_utc: b.ts_utc.clone(), mb_per_sec: (delta / secs) / (1024.0 * 1024.0) });
        }
    }
    if window <= 1 || raw.is_empty() { return raw; }
    // smooth
    let mut out = Vec::with_capacity(raw.len());
    let mut acc = 0f64;
    for i in 0..raw.len() {
        acc += raw[i].mb_per_sec;
        if i >= window { acc -= raw[i - window].mb_per_sec; }
        let denom = if i + 1 < window { (i + 1) as f64 } else { window as f64 };
        out.push(RatePoint { ts_utc: raw[i].ts_utc.clone(), mb_per_sec: acc / denom });
    }
    out
}
