//! ZeroTrace — DB schema models and migrations.
//!
//! - Defines record structs for `jobs`, `audit_logs`, `certs`, `schedules`.
//! - Versioned migrations with `schema_migrations` guard.
//! - Stable column names; indexes provided for hotspots.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use log::{debug, info};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

/// A schema migration step (id must be strictly increasing).
#[derive(Debug, Clone)]
pub struct Migration {
    /// Monotonic migration id (e.g., yyyymmddNN).
    pub id: i64,
    /// SQL to apply (must be idempotent guarded by `schema_migrations`).
    pub up_sql: &'static str,
}

/// Apply all migrations in order, skipping those already applied.
pub fn apply_migrations(conn: &Connection, migs: &[Migration]) -> anyhow::Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS schema_migrations (
            id INTEGER PRIMARY KEY
        );
        "#,
    )?;

    let mut stmt = conn.prepare("SELECT COALESCE(MAX(id), 0) FROM schema_migrations")?;
    let last: i64 = stmt.query_row([], |r| r.get(0))?;

    for m in migs {
        if m.id <= last {
            continue;
        }
        debug!("models/migrate: applying id={}", m.id);
        conn.execute_batch(m.up_sql)?;
        conn.execute("INSERT INTO schema_migrations (id) VALUES (?1)", params![m.id])?;
        info!("models/migrate: applied id={}", m.id);
    }
    Ok(())
}

/// Job execution record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    /// Logical job id (uuid or ksuid).
    pub id: String,
    /// Human label.
    pub name: String,
    /// Job status: PENDING/RUNNING/SUCCESS/FAILED/CANCELLED.
    pub status: String,
    /// Created time (UTC, RFC3339).
    pub created_utc: String,
    /// Last run (UTC) if any.
    pub last_run_utc: Option<String>,
    /// Times this job has run.
    pub run_count: i64,
    /// Arbitrary parameters (JSON).
    pub params_json: String,
    /// Summary stats (JSON).
    pub stats_json: String,
}

/// Structured audit log row.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLog {
    /// Monotonic id.
    pub id: i64,
    /// Timestamp (UTC RFC3339).
    pub ts_utc: String,
    /// Level TRACE/DEBUG/INFO/WARN/ERROR.
    pub level: String,
    /// Message (primary message).
    pub message: String,
    /// Structured fields (JSON).
    pub ctx_json: String,
    /// Job id (optional).
    pub job_id: Option<String>,
    /// Run id (optional).
    pub run_id: Option<String>,
    /// Target (module path).
    pub target: String,
    /// File (if available).
    pub file: Option<String>,
    /// Line number (if available).
    pub line: Option<u32>,
    /// Span context (if recorded).
    pub span: Option<String>,
}

/// Certificate entry for completed wipes (exportable).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cert {
    /// Certificate id (uuid/ksuid).
    pub id: String,
    /// Job this cert belongs to.
    pub job_id: String,
    /// Created UTC timestamp (RFC3339).
    pub created_utc: String,
    /// PEM-encoded certificate.
    pub cert_pem: String,
    /// Optional chain or extra meta.
    pub chain_pem: Option<String>,
    /// JSON metadata (machine, media serials, pass spec, etc).
    pub meta_json: String,
}

/// Schedule definition (cron-like).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schedule {
    /// Schedule id (uuid/ksuid).
    pub id: String,
    /// Cron expression.
    pub cron: String,
    /// Associated job id.
    pub job_id: String,
    /// Enabled flag.
    pub enabled: bool,
    /// Created UTC timestamp.
    pub created_utc: String,
    /// Last tick UTC (if any).
    pub last_tick_utc: Option<String>,
}

/// All schema migrations in order.
pub fn migrations() -> Vec<Migration> {
    vec![
        Migration {
            id: 2025090301,
            up_sql: r#"
            -- jobs
            CREATE TABLE IF NOT EXISTS jobs (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                status TEXT NOT NULL,
                created_utc TEXT NOT NULL,
                last_run_utc TEXT,
                run_count INTEGER NOT NULL DEFAULT 0,
                params_json TEXT NOT NULL,
                stats_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_jobs_status ON jobs(status);
            CREATE INDEX IF NOT EXISTS idx_jobs_last_run ON jobs(last_run_utc);

            -- audit logs
            CREATE TABLE IF NOT EXISTS audit_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts_utc TEXT NOT NULL,
                level TEXT NOT NULL,
                message TEXT NOT NULL,
                ctx_json TEXT NOT NULL,
                job_id TEXT,
                run_id TEXT,
                target TEXT NOT NULL,
                file TEXT,
                line INTEGER,
                span TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_audit_ts ON audit_logs(ts_utc);
            CREATE INDEX IF NOT EXISTS idx_audit_level ON audit_logs(level);
            CREATE INDEX IF NOT EXISTS idx_audit_job ON audit_logs(job_id);

            -- certs
            CREATE TABLE IF NOT EXISTS certs (
                id TEXT PRIMARY KEY,
                job_id TEXT NOT NULL,
                created_utc TEXT NOT NULL,
                cert_pem TEXT NOT NULL,
                chain_pem TEXT,
                meta_json TEXT NOT NULL,
                FOREIGN KEY(job_id) REFERENCES jobs(id) ON DELETE CASCADE
            );
            CREATE INDEX IF NOT EXISTS idx_certs_job ON certs(job_id);

            -- schedules
            CREATE TABLE IF NOT EXISTS schedules (
                id TEXT PRIMARY KEY,
                cron TEXT NOT NULL,
                job_id TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                created_utc TEXT NOT NULL,
                last_tick_utc TEXT,
                FOREIGN KEY(job_id) REFERENCES jobs(id) ON DELETE CASCADE
            );
            CREATE INDEX IF NOT EXISTS idx_sched_job ON schedules(job_id);
            "#,
        },
    ]
}
