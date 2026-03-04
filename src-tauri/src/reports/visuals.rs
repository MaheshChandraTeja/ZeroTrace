//! Data shaping helpers for frontend charts (throughput, pass mix, error rates).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::ipc::types::{ErasePass, PassPattern};
use serde::{Deserialize, Serialize};

/// A simple x/y point for charts (time/value or category/value).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Point {
    /// X value (timestamp RFC3339 or category key).
    pub x: String,
    /// Y numeric value.
    pub y: f64,
}

/// A series container with label.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Series {
    /// Series name.
    pub name: String,
    /// Data points.
    pub data: Vec<Point>,
}

/// Transform `(ts_utc, bytes_done)` samples into **MB/s** series using
/// delta-based rates; `window` smooths via simple moving average (samples).
pub fn shape_throughput_series(samples: &[(String, u64)], window: usize, name: &str) -> Series {
    let mut pts: Vec<Point> = Vec::new();
    let mut prev: Option<(&str, u64)> = None;
    for (ts, bytes) in samples {
        if let Some((_pts_ts, prev_bytes)) = prev {
            // naive delta; assumes roughly uniform sample frequency
            let delta = bytes.saturating_sub(prev_bytes);
            let mbps = (delta as f64) / (1024f64 * 1024f64); // per-sample MB, caller can normalize by sample period on UI
            pts.push(Point { x: ts.clone(), y: mbps });
        }
        prev = Some((ts, *bytes));
    }
    // moving average
    if window > 1 && !pts.is_empty() {
        let mut smooth = Vec::with_capacity(pts.len());
        let mut acc = 0f64;
        for i in 0..pts.len() {
            acc += pts[i].y;
            if i >= window { acc -= pts[i - window].y; }
            let denom = if i + 1 < window { (i + 1) as f64 } else { window as f64 };
            smooth.push(Point { x: pts[i].x.clone(), y: acc / denom });
        }
        return Series { name: name.into(), data: smooth };
    }
    Series { name: name.into(), data: pts }
}

/// Bar data: count per pass pattern from an `ErasePlan`.
pub fn shape_pass_mix(passes: &[ErasePass]) -> Series {
    let mut zero = 0u64;
    let mut ones = 0u64;
    let mut rnd = 0u64;
    let mut byte_other = 0u64;
    for p in passes {
        match p.pattern {
            PassPattern::Zero => zero += 1,
            PassPattern::Ones => ones += 1,
            PassPattern::Random => rnd += 1,
            PassPattern::Byte { .. } => byte_other += 1,
        }
    }
    Series {
        name: "Pass Mix".into(),
        data: vec![
            Point { x: "ZERO".into(), y: zero as f64 },
            Point { x: "ONES".into(), y: ones as f64 },
            Point { x: "RANDOM".into(), y: rnd as f64 },
            Point { x: "BYTE".into(), y: byte_other as f64 },
        ],
    }
}

/// Generic categorical counts to series.
pub fn shape_counts<K: ToString>(name: &str, counts: &[(K, u64)]) -> Series {
    Series {
        name: name.into(),
        data: counts.iter().map(|(k, v)| Point { x: k.to_string(), y: *v as f64 }).collect(),
    }
}
