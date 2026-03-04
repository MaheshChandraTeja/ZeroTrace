//! Export utilities (CSV/JSON) for jobs and audit logs.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::state::{db, models};
use crate::utils::time::now_utc_rfc3339;
use csv::WriterBuilder;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::info;

/// Compact job summary included in exports.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobSummary {
    /// Job id.
    pub id: String,
    /// Name/label.
    pub name: String,
    /// Status (RUNNING/SUCCESS/FAILED/etc).
    pub status: String,
    /// Created time (UTC).
    pub created_utc: String,
    /// Last run time (UTC or empty).
    pub last_run_utc: Option<String>,
    /// Number of runs.
    pub run_count: u32,
}

/// Export a job's audit logs to **CSV** (`ts_utc,level,message,ctx_json`).
pub fn export_job_logs_csv<P: AsRef<Path>>(pool: &db::DbPool, job_id: &str, out: P) -> anyhow::Result<PathBuf> {
    let rows: Vec<(String, String, String, String)> = db::with_conn(pool, |c| {
        let mut s = c.prepare(
            "SELECT ts_utc, level, message, ctx_json
             FROM audit_logs WHERE job_id = ?1 ORDER BY id ASC",
        )?;
        let v = s.query_map([job_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
        Ok::<_, anyhow::Error>(v)
    })?;

    let outp = out.as_ref().to_path_buf();
    if let Some(dir) = outp.parent() { fs::create_dir_all(dir)?; }
    let mut wtr = WriterBuilder::new().has_headers(true).from_path(&outp)?;
    wtr.write_record(["ts_utc", "level", "message", "ctx_json"])?;
    for (ts, lvl, msg, ctx) in rows {
        wtr.write_record([ts, lvl, msg, ctx])?;
    }
    wtr.flush()?;
    info!(path=%outp.display(), "reports: CSV export written");
    Ok(outp)
}

/// Export a job (row + logs) to **JSON** with a tiny computed summary.
pub fn export_job_json<P: AsRef<Path>>(pool: &db::DbPool, job_id: &str, out: P) -> anyhow::Result<PathBuf> {
    let (job, logs): (JobSummary, Vec<models::AuditLog>) = db::with_conn(pool, |c| {
        // job row (assuming columns from earlier models)
        let job = {
            let mut s = c.prepare(
                "SELECT id, name, status, created_utc, last_run_utc, run_count FROM jobs WHERE id=?1",
            )?;
            s.query_row([job_id], |r| {
                Ok(JobSummary {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    status: r.get(2)?,
                    created_utc: r.get(3)?,
                    last_run_utc: r.get(4)?,
                    run_count: r.get::<_, i64>(5)? as u32,
                })
            })?
        };
        // logs
        let mut s = c.prepare(
            "SELECT id, ts_utc, level, message, ctx_json, job_id, run_id, target, file, line, span
             FROM audit_logs WHERE job_id = ?1 ORDER BY id ASC",
        )?;
        let logs = s
            .query_map([job_id], |row| {
                Ok(models::AuditLog {
                    id: row.get(0)?,
                    ts_utc: row.get(1)?,
                    level: row.get(2)?,
                    message: row.get(3)?,
                    ctx_json: row.get(4)?,
                    job_id: row.get(5)?,
                    run_id: row.get(6)?,
                    target: row.get(7)?,
                    file: row.get(8)?,
                    line: row.get::<_, Option<i64>>(9)?.map(|v| v as u32),
                    span: row.get(10)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok::<_, anyhow::Error>((job, logs))
    })?;

    // Summary
    let first_ts = logs.first().map(|l| l.ts_utc.clone());
    let last_ts = logs.last().map(|l| l.ts_utc.clone());
    let payload = json!({
        "exported_utc": now_utc_rfc3339(),
        "job": job,
        "summary": {
            "log_rows": logs.len(),
            "first_ts": first_ts,
            "last_ts": last_ts
        },
        "logs": logs
    });

    let outp = out.as_ref().to_path_buf();
    if let Some(dir) = outp.parent() { fs::create_dir_all(dir)?; }
    fs::write(&outp, serde_json::to_vec_pretty(&payload)?)?;
    info!(path=%outp.display(), "reports: JSON export written");
    Ok(outp)
}

/// Export all jobs to **CSV** for fleet-level reporting.
pub fn export_jobs_csv<P: AsRef<Path>>(pool: &db::DbPool, out: P) -> anyhow::Result<PathBuf> {
    let rows: Vec<JobSummary> = db::with_conn(pool, |c| {
        let mut s = c.prepare(
            "SELECT id, name, status, created_utc, last_run_utc, run_count FROM jobs ORDER BY created_utc ASC",
        )?;
        let rows = s
            .query_map([], |r| {
                Ok(JobSummary {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    status: r.get(2)?,
                    created_utc: r.get(3)?,
                    last_run_utc: r.get(4)?,
                    run_count: r.get::<_, i64>(5)? as u32,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok::<_, anyhow::Error>(rows)
    })?;

    let outp = out.as_ref().to_path_buf();
    if let Some(dir) = outp.parent() { fs::create_dir_all(dir)?; }
    let mut wtr = WriterBuilder::new().has_headers(true).from_path(&outp)?;
    wtr.write_record(["id","name","status","created_utc","last_run_utc","run_count"])?;
    for j in rows {
        wtr.write_record([
            j.id, j.name, j.status, j.created_utc, j.last_run_utc.unwrap_or_default(), j.run_count.to_string()
        ])?;
    }
    wtr.flush()?;
    info!(path=%outp.display(), "reports: jobs CSV export written");
    Ok(outp)
}
