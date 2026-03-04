//! ZeroTrace — SQLite audit layer and helpers.
//!
//! Captures all `tracing` events into `audit_logs` with structured context.
//! Also exposes a lightweight `audit()` helper for direct programmatic writes.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use chrono::{SecondsFormat, Utc};
use log::debug;
use rusqlite::params;
use serde_json::{json, Map as JsonMap, Value as JsonValue};
use std::fmt;
use tracing::{Event, Subscriber};
use tracing_subscriber::{layer::Context, Layer};

use crate::state::db::DbPool;

/// A `tracing` layer that writes events into SQLite `audit_logs`.
#[derive(Clone)]
pub struct SqliteAuditLayer {
    pool: DbPool,
}

impl SqliteAuditLayer {
    /// Create a new layer backed by the provided pool.
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

impl<S> Layer<S> for SqliteAuditLayer
where
    S: Subscriber,
{
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        // Collect event fields into a JSON map.
        let mut visitor = JsonVisitor::default();
        event.record(&mut visitor);
        let mut fields = visitor.finish();

        // Split out a few well-known keys.
        let message = pop_string(&mut fields, "message").unwrap_or_default();
        let job_id = pop_string(&mut fields, "job_id");
        let run_id = pop_string(&mut fields, "run_id");
        let span = pop_string(&mut fields, "span");

        let meta = event.metadata();
        let level = meta.level().to_string();
        let target = meta.target().to_string();
        let file = meta.file().map(|s| s.to_string());
        let line = meta.line();

        let ts = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);

        let ctx_json = JsonValue::Object(fields);
        let ctx_str = ctx_json.to_string();

        if let Ok(conn) = self.pool.get() {
            let _ = conn.execute(
                r#"
                INSERT INTO audit_logs
                    (ts_utc, level, message, ctx_json, job_id, run_id, target, file, line, span)
                VALUES
                    (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                "#,
                params![ ts, level, message, ctx_str, job_id, run_id, target, file, line.map(|v| v as i64), span ],
            );
        }
    }
}

/// Programmatic audit helper for business-level events.
///
/// `ctx` is any JSON value (use `serde_json::json!({ ... })`).
pub fn audit(pool: &DbPool, level: &str, message: &str, ctx: Option<JsonValue>) {
    let ts = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let mut ctx_val = ctx.unwrap_or_else(|| json!({}));
    let mut job_id: Option<String> = None;
    let mut run_id: Option<String> = None;
    if let JsonValue::Object(map) = &mut ctx_val {
        if let Some(v) = map.get("job_id").and_then(|v| v.as_str()) {
            job_id = Some(v.to_string());
        }
        if let Some(v) = map.get("run_id").and_then(|v| v.as_str()) {
            run_id = Some(v.to_string());
        }
    }
    let ctx_str = ctx_val.to_string();

    if let Ok(conn) = pool.get() {
        // Best-effort insert; ignore errors here.
        let _ = conn.execute(
            r#"
            INSERT INTO audit_logs
                (ts_utc, level, message, ctx_json, job_id, run_id, target, file, line, span)
            VALUES
                (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, NULL, NULL)
            "#,
            rusqlite::params![
                ts,
                level,
                message,
                ctx_str,                     // JSON as String
                job_id,                      // job_id
                run_id,                      // run_id
                "zerotrace.audit",           // target
            ],
        );
    }

    debug!("audit: level={} message={}", level, message);
}

/// A field visitor that captures all event fields into a JSON map.
#[derive(Default)]
struct JsonVisitor {
    map: JsonMap<String, JsonValue>,
}

impl tracing::field::Visit for JsonVisitor {
    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        self.map.insert(field.name().to_string(), JsonValue::from(value));
    }
    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        self.map.insert(field.name().to_string(), JsonValue::from(value));
    }
    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        self.map.insert(field.name().to_string(), JsonValue::from(value));
    }
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.map.insert(field.name().to_string(), JsonValue::from(value));
    }
    fn record_error(
        &mut self,
        field: &tracing::field::Field,
        value: &(dyn std::error::Error + 'static),
    ) {
        self.map.insert(field.name().to_string(), JsonValue::from(value.to_string()));
    }
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
        self.map.insert(field.name().to_string(), JsonValue::from(format!("{value:?}")));
    }
}

impl JsonVisitor {
    fn finish(self) -> JsonMap<String, JsonValue> {
        self.map
    }
}

fn pop_string(map: &mut JsonMap<String, JsonValue>, key: &str) -> Option<String> {
    map.remove(key).and_then(|v| v.as_str().map(|s| s.to_string()))
}
