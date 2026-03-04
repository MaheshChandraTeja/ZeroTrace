//! Histograms and categorical counts for erase analytics.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::ipc::types::{ErasePass, PassPattern};
use serde::{Deserialize, Serialize};

/// Fixed-width numeric histogram.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Histogram {
    /// Lower bound (inclusive).
    pub min: f64,
    /// Upper bound (exclusive).
    pub max: f64,
    /// Bucket width.
    pub width: f64,
    /// Counts per bucket.
    pub buckets: Vec<u64>,
}

impl Histogram {
    /// Create a histogram from `min..max` with `n` buckets.
    pub fn new(min: f64, max: f64, buckets: usize) -> Self {
        let width = ((max - min) / buckets as f64).max(1e-9);
        Self { min, max, width, buckets: vec![0; buckets] }
    }

    /// Add a value to the appropriate bucket (clamped).
    pub fn add(&mut self, v: f64) {
        let idx = if v <= self.min {
            0
        } else if v >= self.max {
            self.buckets.len() - 1
        } else {
            ((v - self.min) / self.width).floor() as usize
        };
        self.buckets[idx] += 1;
    }

    /// Merge another histogram with identical layout.
    pub fn merge(&mut self, other: &Histogram) {
        assert_eq!(self.buckets.len(), other.buckets.len(), "incompatible histograms");
        for (a, b) in self.buckets.iter_mut().zip(other.buckets.iter()) { *a += *b; }
    }
}

/// Produce a **progress** histogram (0–100%) with 20 buckets (5% width).
pub fn progress_histogram(progress_samples: &[f64]) -> Histogram {
    let mut h = Histogram::new(0.0, 100.0, 20);
    for p in progress_samples { h.add(*p); }
    h
}

/// Count patterns in a pass list (for stacked bars or pies).
pub fn pattern_counts(passes: &[ErasePass]) -> Vec<(&'static str, u64)> {
    let mut z=0u64; let mut o=0u64; let mut r=0u64; let mut b=0u64;
    for p in passes {
        match p.pattern {
            PassPattern::Zero => z+=1,
            PassPattern::Ones => o+=1,
            PassPattern::Random => r+=1,
            PassPattern::Byte{..} => b+=1,
        }
    }
    vec![("ZERO",z),("ONES",o),("RANDOM",r),("BYTE",b)]
}
