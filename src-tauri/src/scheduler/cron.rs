//! Cron helpers.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use chrono::{DateTime, Utc};
use cron::Schedule;
use std::{str::FromStr};
use thiserror::Error;

/// Cron parse/evaluation error.
#[derive(Debug, Error)]
pub enum CronError {
    /// Invalid expression.
    #[error("invalid cron expression: {0}")]
    Invalid(String),
}

/// Return next due time if schedule is due at or before `now`.
pub fn is_due(expr: &str, last_tick: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Result<Option<DateTime<Utc>>, CronError> {
    let expr = normalize_expr(expr);
    let schedule = Schedule::from_str(&expr).map_err(|e| CronError::Invalid(e.to_string()))?;

    let anchor = last_tick.unwrap_or_else(|| now - chrono::Duration::minutes(1));
    let mut it = schedule.after(&anchor);
    if let Some(next) = it.next() {
        let next_utc = DateTime::<Utc>::from(next);
        if next_utc <= now {
            return Ok(Some(next_utc));
        }
    }
    Ok(None)
}

/// Get the next scheduled time after a moment.
pub fn next_after(expr: &str, after: DateTime<Utc>) -> Result<DateTime<Utc>, CronError> {
    let expr = normalize_expr(expr);
    let schedule = Schedule::from_str(&expr).map_err(|e| CronError::Invalid(e.to_string()))?;
    let mut it = schedule.after(&after);
    it.next()
        .map(|dt| DateTime::<Utc>::from(dt))
        .ok_or_else(|| CronError::Invalid("no next occurrence".into()))
}

fn expand_nickname(s: &str) -> String {
    match s.trim() {
        "@hourly" => "0 * * * *".into(),
        "@daily" => "0 0 * * *".into(),
        "@weekly" => "0 0 * * 0".into(),
        "@monthly" => "0 0 1 * *".into(),
        other => other.to_string(),
    }
}

fn normalize_expr(expr: &str) -> String {
    let expanded = expand_nickname(expr);
    let parts: Vec<&str> = expanded.split_whitespace().collect();
    if parts.len() == 5 {
        format!("0 {}", expanded)
    } else {
        expanded
    }
}


