//! ZeroTrace — Tauri v2 command handlers.
//!
//! These commands bridge the UI to the engine, scheduler, reports, and FS helpers.
//!
//! Events emitted to the frontend:
//! - `"job-progress"`: `JobProgress`
//! - `"job-finished"`: `JobFinished`
//! - `"job-error"`: `JobError`

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::error::ApiError;
use crate::deps;
use crate::fs::devices::{self, DeviceInfo};
use crate::logging::audit::audit as audit_row;
use crate::state::{app_state::AppState, db, models};
use crate::utils::time::now_utc_rfc3339;

use crate::engine::dispatcher::{run_software_pass_plan, DispatchOptions, JobContext};
use crate::engine::free_space::{wipe_free_space, FreeSpaceOptions};
use crate::engine::verify::{verify_targets, VerifyMode};

use crate::ipc::types::{
    ErasePlan, EraseTarget, JobError, JobFinished, JobProgress, PassPattern, ReportModel,
};

use tauri::{AppHandle, Emitter, Manager, State};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// List available storage devices with health/temperature if available.
#[tauri::command]
pub fn devices_list(app: AppHandle, _state: State<AppState>) -> Result<Vec<DeviceInfo>, ApiError> {
    // Try to use a bundled smartctl if present under resources/tools/smartctl(.exe)
    let hint = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .map(|base| {
            let cands = [
                base.join("resources").join("tools").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
                base.join("resources").join("tools").join("windows").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
                base.join("tools").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
            ];
            cands.into_iter().find(|p| p.is_file())
        })
        .flatten();
    // Also check dev-time repo path (compile-time CARGO_MANIFEST_DIR)
    let dev_cand = {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let a = root.join("../resources/tools").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" });
        let b = root.join("../resources/tools/windows").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" });
        if a.is_file() { Some(a) } else if b.is_file() { Some(b) } else { None }
    };
    let final_hint = hint.as_deref().or(dev_cand.as_deref());
    let devs = devices::enumerate_devices_with_hint(final_hint);
    Ok(devs)
}

/// Return smartctl detection status/path used by the backend.
#[tauri::command]
pub fn smartctl_status(_app: AppHandle) -> Result<serde_json::Value, ApiError> {
    let hint = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .map(|base| {
            let cands = [
                base.join("resources").join("tools").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
                base.join("resources").join("tools").join("windows").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
                base.join("tools").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" }),
            ];
            cands.into_iter().find(|p| p.is_file())
        })
        .flatten();
    let dev_cand = {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let a = root.join("../resources/tools").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" });
        let b = root.join("../resources/tools/windows").join(if cfg!(windows) { "smartctl.exe" } else { "smartctl" });
        if a.is_file() { Some(a) } else if b.is_file() { Some(b) } else { None }
    };
    // Use the same discovery as the device layer
    let _found = crate::fs::devices::enumerate_devices_with_hint(hint.as_deref().or(dev_cand.as_deref()));
    // If we enumerated via smartctl, locate path again for exact reporting
    let path = std::env::var("ZT_SMARTCTL").ok().or_else(|| {
        hint.as_ref().map(|p| p.to_string_lossy().to_string())
            .or_else(|| dev_cand.as_ref().map(|p| p.to_string_lossy().to_string()))
    });
    Ok(serde_json::json!({
        "found": path.as_deref().map(|p| std::path::Path::new(p).is_file()).unwrap_or(false),
        "path": path,
    }))
}

/// Override smartctl path at runtime (persists for this process; can be saved by UI separately).
#[tauri::command]
pub fn smartctl_set_path(path: String) -> Result<(), ApiError> {
    std::env::set_var("ZT_SMARTCTL", path);
    Ok(())
}

/* ----------------------------- Settings ---------------------------------- */

#[tauri::command]
pub fn settings_defaults() -> Result<serde_json::Value, ApiError> {
    Ok(serde_json::json!({
        "profiles": [],
        "complianceTargets": [],
        "ui": { "theme": "light", "compact": false },
        "safety": { "requireHoldToConfirm": true, "safeListPaths": [] }
    }))
}

/* ----------------------------- Plans & Schedules -------------------------- */

/// Save or update a plan into the `jobs` table without starting it.
/// Sets status to `PENDING` and updates params/stats fields.
#[tauri::command]
pub fn plan_save(state: State<AppState>, job_id: String, name: Option<String>, plan: ErasePlan) -> Result<(), ApiError> {
    let plan_json = serde_json::to_string(&plan)?;
    db::with_conn(&state.pool, |c| {
        // Upsert-like behavior
        let now = now_utc_rfc3339();
        let updated = c.execute(
            "UPDATE jobs SET name=?2, status='PENDING', params_json=?3, stats_json='{}' WHERE id=?1",
            rusqlite::params![&job_id, &name.as_deref().unwrap_or("FileErase"), &plan_json],
        )?;
        if updated == 0 {
            c.execute(
                "INSERT INTO jobs (id, name, status, created_utc, last_run_utc, run_count, params_json, stats_json)
                 VALUES (?1, ?2, 'PENDING', ?3, NULL, 0, ?4, '{}')",
                rusqlite::params![&job_id, &name.as_deref().unwrap_or("FileErase"), &now, &plan_json],
            )?;
        }
        Ok::<_, anyhow::Error>(())
    })?;
    Ok(())
}

/// Fetch all schedules.
#[tauri::command]
pub fn schedules_fetch(state: State<AppState>) -> Result<Vec<models::Schedule>, ApiError> {
    let rows = db::with_conn(&state.pool, |c| {
        let mut out = Vec::new();
        let mut stmt = c.prepare("SELECT id, cron, job_id, enabled, created_utc, last_tick_utc FROM schedules ORDER BY created_utc DESC")?;
        let mut it = stmt.query([])?;
        while let Some(row) = it.next()? {
            out.push(models::Schedule {
                id: row.get(0)?, cron: row.get(1)?, job_id: row.get(2)?, enabled: row.get::<_, i64>(3)? != 0,
                created_utc: row.get(4)?, last_tick_utc: row.get(5)?,
            });
        }
        Ok::<_, anyhow::Error>(out)
    })?;
    Ok(rows)
}

/// Add a new schedule.
#[tauri::command]
pub fn schedules_add(state: State<AppState>, item: serde_json::Value) -> Result<models::Schedule, ApiError> {
    let cron = item.get("cron").and_then(|v| v.as_str()).ok_or_else(|| ApiError::invalid_input("missing cron"))?.to_string();
    let job_id = item.get("job_id").and_then(|v| v.as_str()).ok_or_else(|| ApiError::invalid_input("missing job_id"))?.to_string();
    let enabled = item.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_utc_rfc3339();

    // Optional sanity check: parse cron (allow one-time schedules as `once:<rfc3339>`)
    if let Some(ts) = cron.strip_prefix("once:") {
        let when = chrono::DateTime::parse_from_rfc3339(ts)
            .map_err(|e| ApiError::invalid_input(&format!("invalid once timestamp: {e}")))?;
        if when.with_timezone(&chrono::Utc) <= chrono::Utc::now() {
            return Err(ApiError::invalid_input("once schedule is in the past"));
        }
    } else {
        let _ = crate::scheduler::cron::next_after(&cron, chrono::Utc::now()).map_err(|e| ApiError::invalid_input(&format!("invalid cron: {e}")))?;
    }

    db::with_conn(&state.pool, |c| {
        c.execute(
            "INSERT INTO schedules (id, cron, job_id, enabled, created_utc, last_tick_utc) VALUES (?1, ?2, ?3, ?4, ?5, NULL)",
            rusqlite::params![&id, &cron, &job_id, if enabled {1} else {0}, &now],
        )?;
        Ok::<_, anyhow::Error>(())
    })?;

    Ok(models::Schedule { id, cron, job_id, enabled, created_utc: now, last_tick_utc: None })
}

/// Toggle a schedule enabled flag.
#[tauri::command]
pub fn schedules_toggle(state: State<AppState>, id: String, enabled: bool) -> Result<(), ApiError> {
    db::with_conn(&state.pool, |c| {
        c.execute("UPDATE schedules SET enabled=?2 WHERE id=?1", rusqlite::params![&id, if enabled {1} else {0}])?;
        Ok::<_, anyhow::Error>(())
    })?;
    Ok(())
}

/// Remove a schedule.
#[tauri::command]
pub fn schedules_remove(state: State<AppState>, id: String) -> Result<(), ApiError> {
    db::with_conn(&state.pool, |c| {
        c.execute("DELETE FROM schedules WHERE id=?1", rusqlite::params![&id])?;
        Ok::<_, anyhow::Error>(())
    })?;
    Ok(())
}

/* ----------------------------- Deps helpers ------------------------------- */

/// Report presence of optional external tools.
#[tauri::command]
pub fn deps_status() -> Result<serde_json::Value, ApiError> {
    let smartctl = deps::resolve_smartctl_path().map(|p| p.to_string_lossy().to_string());
    let wkhtml = deps::resolve_wkhtmltopdf_path().map(|p| p.to_string_lossy().to_string());
    let weasy = deps::resolve_weasyprint_path().map(|p| p.to_string_lossy().to_string());
    Ok(serde_json::json!({
        "smartctl": { "present": smartctl.as_deref().map(|p| std::path::Path::new(p).is_file()).unwrap_or(false), "path": smartctl },
        "wkhtmltopdf": { "present": wkhtml.as_deref().map(|p| std::path::Path::new(p).is_file()).unwrap_or(false), "path": wkhtml },
        "weasyprint": { "present": weasy.as_deref().map(|p| std::path::Path::new(p).is_file()).unwrap_or(false), "path": weasy },
    }))
}

/// Best-effort download of a named dependency into the tools directory.
/// `name` in { "smartctl", "wkhtmltopdf", "weasyprint" }.
/// Optional `url` overrides env-configured URLs.
#[tauri::command]
pub fn deps_fetch(name: String, url: Option<String>) -> Result<serde_json::Value, ApiError> {
    let out = match name.as_str() {
        "smartctl" => deps::maybe_fetch_smartctl(url.as_deref()),
        "wkhtmltopdf" => deps::maybe_fetch_wkhtmltopdf(url.as_deref()),
        "weasyprint" => deps::maybe_fetch_weasyprint(url.as_deref()),
        _ => None,
    };
    Ok(serde_json::json!({
        "name": name,
        "downloaded": out.is_some(),
        "path": out.map(|p| p.to_string_lossy().to_string()),
        "dir": deps::tools_dir().to_string_lossy().to_string(),
    }))
}

/// Start an erase job **in the background** using a provided `ErasePlan`.
///
/// Returns a fresh `run_id`. Progress and completion are emitted via events.
#[tauri::command]
pub async fn job_start(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    plan: ErasePlan
) -> Result<String, ApiError> {
    // Persist/refresh the plan on the job row and mark RUNNING.
    let plan_json = serde_json::to_string(&plan)?;
    db::with_conn(&state.pool, |c| {
        let updated = c.execute(
            "UPDATE jobs SET params_json=?2, stats_json='{}', status='RUNNING', last_run_utc=?3 WHERE id=?1",
            rusqlite::params![&job_id, &plan_json, now_utc_rfc3339()],
        )?;
        if updated == 0 {
            c.execute(
                "INSERT INTO jobs (id, name, status, params_json, stats_json, created_utc, last_run_utc, run_count)
                 VALUES (?1, ?2, 'RUNNING', ?3, '{}', ?4, ?4, 0)",
                rusqlite::params![&job_id, &job_id, &plan_json, now_utc_rfc3339()],
            )?;
        }
        Ok::<_, anyhow::Error>(())
    })?;

    let run_id = uuid::Uuid::new_v4().to_string();

    // 🚫 Don’t move the Strings into JSON: borrow or clone
    audit_row(
        &state.pool,
        "INFO",
        "job_begin",
        Some(serde_json::json!({
            "job_id": job_id.as_str(),   // or job_id.clone()
            "run_id": run_id.as_str()    // or run_id.clone()
        }))
    );

    // Build an owned context now and move it into the closure.
    let ctx = JobContext::new(job_id.clone(), run_id.clone());

    // Spawn the blocking engine on a worker thread.
    let app_cl = app.clone();
    let pool = state.pool.clone();
    let plan_for_thread = plan; // move plan as needed
    tauri::async_runtime::spawn_blocking(move || {
        let mut last = 0u64;

        let pool_handle = pool.as_ref().clone();
        let res = run_software_pass_plan(
            &ctx,
            &plan_for_thread.targets,
            &plan_for_thread.passes,
            DispatchOptions {
                chunk_size: plan_for_thread.chunk_size.map(|x| x as usize),
                delete_after: plan_for_thread.delete_after.unwrap_or(false),
                verify_sample: plan_for_thread
                    .verify_sample
                    .as_ref()
                    .map(|v| (v.count, v.sample_len as usize)),
                db: Some(pool_handle),
                ..Default::default()
            },
            |pass_idx, passes_total, bytes_done, bytes_total| {
                if bytes_done != last {
                    let _ = app_cl.emit(
                        "job-progress",
                        JobProgress {
                            job_id: ctx.job_id.clone(),
                            run_id: ctx.run_id.clone(),
                            phase: "WRITE".into(),
                            percent: if bytes_total == 0 {
                                100.0
                            } else {
                                (bytes_done as f64 / bytes_total as f64) * 100.0
                            },
                            bytes_done,
                            bytes_total,
                            pass_index: pass_idx,
                            message: format!("pass {}/{}", pass_idx + 1, passes_total),
                        },
                    );
                    last = bytes_done;
                }
            },
        );

        match res {
            Ok(()) => {
                let _ = db::with_conn(&pool, |c| {
                    c.execute(
                        "UPDATE jobs SET status='SUCCESS', last_run_utc=?2, run_count = run_count + 1 WHERE id=?1",
                        rusqlite::params![&ctx.job_id, now_utc_rfc3339()],
                    )?;
                    Ok::<_, anyhow::Error>(())
                });
                audit_row(
                    &pool,
                    "INFO",
                    "job_done",
                    Some(serde_json::json!({ "job_id": ctx.job_id, "run_id": ctx.run_id }))
                );
                let _ = app_cl.emit(
                    "job-finished",
                    JobFinished {
                        job_id: ctx.job_id.clone(),
                        run_id: ctx.run_id.clone(),
                        status: "SUCCESS".into(),
                    },
                );
            }
            Err(e) => {
                let msg = e.to_string();
                let _ = db::with_conn(&pool, |c| {
                    c.execute(
                        "UPDATE jobs SET status='FAILED', last_run_utc=?2 WHERE id=?1",
                        rusqlite::params![&ctx.job_id, now_utc_rfc3339()],
                    )?;
                    Ok::<_, anyhow::Error>(())
                });
                audit_row(
                    &pool,
                    "ERROR",
                    "job_error",
                    Some(serde_json::json!({
                        "job_id": ctx.job_id,
                        "run_id": ctx.run_id,
                        "error": msg
                    }))
                );
                let _ = app_cl.emit(
                    "job-error",
                    JobError {
                        job_id: ctx.job_id.clone(),
                        run_id: Some(ctx.run_id.clone()),
                        message: msg,
                    },
                );
            }
        }
    });

    // Still own it here
    Ok(run_id)
}


/// Export selector (CSV or JSON) for a job’s logs.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ExportKind {
    /// CSV logs export.
    Csv,
    /// JSON job + logs export.
    Json,
}

/// Export a job report (CSV/JSON) to disk.
#[tauri::command]
pub fn report_export(state: State<AppState>, job_id: String, kind: ExportKind, out_path: String) -> Result<String, ApiError> {
    let out_path = resolve_export_path(&state.log_dir, &job_id, match kind { ExportKind::Csv => "csv", ExportKind::Json => "json" }, out_path)?;
    match kind {
        ExportKind::Csv => {
            let p = crate::reports::export::export_job_logs_csv(&state.pool, &job_id, &out_path)?;
            Ok(p.to_string_lossy().into())
        }
        ExportKind::Json => {
            let p = crate::reports::export::export_job_json(&state.pool, &job_id, &out_path)?;
            Ok(p.to_string_lossy().into())
        }
    }
}

/// Fetch the most recent audit logs. If `job_id` is `None`, returns global recent logs.
#[tauri::command]
pub fn logs_recent(state: State<AppState>, job_id: Option<String>, limit: Option<u32>) -> Result<Vec<models::AuditLog>, ApiError> {
    let lim = limit.unwrap_or(200).min(5000);
    let rows = db::with_conn(&state.pool, |c| {
        if let Some(jid) = job_id.as_deref() {
            let mut s = c.prepare(
                "SELECT id, ts_utc, level, message, ctx_json, job_id, run_id, target, file, line, span
                 FROM audit_logs WHERE job_id = ?1 ORDER BY id DESC LIMIT ?2",
            )?;
            let rows = s
                .query_map(rusqlite::params![jid, lim as i64], row_to_audit)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, anyhow::Error>(rows)
        } else {
            let mut s = c.prepare(
                "SELECT id, ts_utc, level, message, ctx_json, job_id, run_id, target, file, line, span
                 FROM audit_logs ORDER BY id DESC LIMIT ?1",
            )?;
            let rows = s
                .query_map(rusqlite::params![lim as i64], row_to_audit)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, anyhow::Error>(rows)
        }
    })?;
    Ok(rows)
}

fn row_to_audit(r: &rusqlite::Row<'_>) -> rusqlite::Result<models::AuditLog> {
    Ok(models::AuditLog {
        id: r.get(0)?,
        ts_utc: r.get(1)?,
        level: r.get(2)?,
        message: r.get(3)?,
        ctx_json: r.get(4)?,
        job_id: r.get(5)?,
        run_id: r.get(6)?,
        target: r.get(7)?,
        file: r.get(8)?,
        line: r.get::<_, Option<i64>>(9)?.map(|v| v as u32),
        span: r.get(10)?,
    })
}

/* ------------------------ Reports (direct helpers) ------------------------- */

/// Export a job's logs to CSV. Returns the written path.
#[tauri::command]
pub fn export_job_csv(state: State<AppState>, job_id: String, out_path: String) -> Result<String, ApiError> {
    let out_path = resolve_export_path(&state.log_dir, &job_id, "csv", out_path)?;
    let p = crate::reports::export::export_job_logs_csv(&state.pool, &job_id, &out_path)?;
    Ok(p.to_string_lossy().into())
}

/// Clear all audit logs from the database.
#[tauri::command]
pub fn logs_clear(state: State<AppState>) -> Result<serde_json::Value, ApiError> {
    let deleted = db::with_conn(&state.pool, |c| {
        let n = c.execute("DELETE FROM audit_logs", [])?;
        Ok::<_, anyhow::Error>(n as u64)
    })?;
    let mut deleted_files = 0u64;
    if let Ok(entries) = std::fs::read_dir(&state.log_dir) {
        for ent in entries.flatten() {
            let path = ent.path();
            if !path.is_file() { continue; }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.starts_with("zerotrace.log") {
                    if std::fs::remove_file(&path).is_ok() {
                        deleted_files += 1;
                    }
                }
            }
        }
    }
    Ok(serde_json::json!({ "deleted": deleted, "deleted_files": deleted_files }))
}

/// Export a job row + logs to JSON. Returns the written path.
#[tauri::command]
pub fn export_job_json(state: State<AppState>, job_id: String, out_path: String) -> Result<String, ApiError> {
    let out_path = resolve_export_path(&state.log_dir, &job_id, "json", out_path)?;
    let p = crate::reports::export::export_job_json(&state.pool, &job_id, &out_path)?;
    Ok(p.to_string_lossy().into())
}

/// Generate a human-readable Job PDF report (unsigned).
#[tauri::command]
pub fn generate_job_pdf(
    state: State<AppState>,
    job_id: String,
    out_path: String,
) -> Result<String, ApiError> {
    // Optionally pre-fetch HTML->PDF converters so the report path can find them.
    try_prefetch_pdf_tools();
    let out_path = resolve_export_path(&state.log_dir, &job_id, "pdf", out_path)?;
    let p = std::path::Path::new(&out_path);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    crate::reports::pdf::generate_job_report_pdf_templated(&state.pool, &job_id, p)?;
    Ok(out_path)
}

/// Fetch recent jobs (history list).
#[tauri::command]
pub fn jobs_recent(state: State<AppState>, limit: Option<u32>) -> Result<Vec<models::Job>, ApiError> {
    let lim = limit.unwrap_or(100).min(1000);
    let rows = db::with_conn(&state.pool, |c| {
        let mut out = Vec::new();
        let mut stmt = c.prepare(
            "SELECT id, name, status, created_utc, last_run_utc, run_count, params_json, stats_json
             FROM jobs ORDER BY created_utc DESC LIMIT ?1",
        )?;
        let mut it = stmt.query([lim])?;
        while let Some(row) = it.next()? {
            out.push(models::Job {
                id: row.get(0)?,
                name: row.get(1)?,
                status: row.get(2)?,
                created_utc: row.get(3)?,
                last_run_utc: row.get(4)?,
                run_count: row.get(5)?,
                params_json: row.get(6)?,
                stats_json: row.get(7)?,
            });
        }
        Ok::<_, anyhow::Error>(out)
    })?;
    Ok(rows)
}

/// Clear all jobs and their related audit logs.
#[tauri::command]
pub fn jobs_clear_history(state: State<AppState>) -> Result<serde_json::Value, ApiError> {
    let (deleted_logs, deleted_jobs) = db::with_conn(&state.pool, |c| {
        let logs = c.execute("DELETE FROM audit_logs WHERE job_id IN (SELECT id FROM jobs)", [])? as u64;
        let jobs = c.execute("DELETE FROM jobs", [])? as u64;
        Ok::<_, anyhow::Error>((logs, jobs))
    })?;
    Ok(serde_json::json!({ "deleted_logs": deleted_logs, "deleted_jobs": deleted_jobs }))
}

/// Generate a **signed** certificate PDF for a finished run.
#[tauri::command]
pub fn generate_cert_pdf(state: State<AppState>, job_id: String, run_id: String, out_path: String) -> Result<String, ApiError> {
    let run_id = if run_id.trim().is_empty() || run_id == "run-latest" {
        resolve_latest_run_id(&state.pool, &job_id)?
    } else {
        run_id
    };
    // Build attestation (as before)
    let store = crate::compliance::mappings::ComplianceStore::load()?;
    let plan: crate::ipc::types::ErasePlan = crate::state::db::with_conn(&state.pool, |c| {
        let mut s = c.prepare("SELECT params_json FROM jobs WHERE id=?1")?;
        let js: String = s.query_row(rusqlite::params![&job_id], |r| r.get(0))?;
        Ok::<_, anyhow::Error>(serde_json::from_str(&js)?)
    })?;
    let canonical = serde_json::to_value(&plan)?;
    let fp = crate::utils::hash::hash_bytes(crate::utils::hash::Algo::Blake3, canonical.to_string().as_bytes()).to_hex();
    let att = crate::compliance::attest::build_attestation(
        &store, &state.pool, &job_id, &run_id, &plan, &fp, canonical, "Custom Plan",
        &["NIST_CLEAR","VERIFY_PER_CHUNK"]
    )?;

    let out_path = if out_path.trim().is_empty() {
        let fname = format!("cert_{}_{}.pdf", job_id, run_id);
        state.log_dir.join("certs").join(fname).to_string_lossy().to_string()
    } else { out_path };
    let p = std::path::Path::new(&out_path);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    // Optionally pre-fetch HTML->PDF converters so the report path can find them.
    try_prefetch_pdf_tools();
    if let Err(e) = crate::reports::pdf::generate_signed_certificate_with_template(&state.pool, &att, p, None) {
        tracing::warn!(error=%e, "templated cert failed; falling back to minimal signer+PDF");
        // Fallback to previous module that signs + prints a minimal PDF
        crate::compliance::certificate::generate_pdf_certificate(&state.pool, &att, p, None)?;
    }
    Ok(out_path)
}

fn resolve_latest_run_id(pool: &db::DbPool, job_id: &str) -> Result<String, ApiError> {
    use rusqlite::OptionalExtension;
    let run_id = db::with_conn(pool, |c| {
        let mut s = c.prepare(
            "SELECT run_id FROM audit_logs WHERE job_id=?1 AND run_id IS NOT NULL ORDER BY id DESC LIMIT 1",
        )?;
        let out: Option<String> = s.query_row([job_id], |r| r.get(0)).optional()?;
        Ok::<_, anyhow::Error>(out)
    })?;
    run_id.ok_or_else(|| ApiError::invalid_input("missing run_id"))
}

fn default_export_path(log_dir: &Path, job_id: &str, ext: &str) -> String {
    let stamp = now_utc_rfc3339().replace(':', "-");
    let fname = format!("job_{}_{}_report.{}", job_id, stamp, ext);
    PathBuf::from(log_dir).join("exports").join(fname).to_string_lossy().to_string()
}

fn resolve_export_path(_log_dir: &Path, job_id: &str, ext: &str, out_path: String) -> Result<String, ApiError> {
    if out_path.trim().is_empty() {
        return Err(ApiError::invalid_input("missing out_path"));
    }
    let p = Path::new(&out_path);
    if p.extension().is_some() {
        return Ok(out_path);
    }
    let stamp = now_utc_rfc3339().replace(':', "-");
    let fname = format!("job_{}_{}_report.{}", job_id, stamp, ext);
    Ok(p.join(fname).to_string_lossy().to_string())
}

/* ------------------------ Free-space wipe & Verify ------------------------ */

/// Request payload for free-space wiping.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FreeSpaceReq {
    /// Paths (roots) where to wipe free space.
    pub roots: Vec<String>,
    /// Pattern: "ZERO" | "ONES" | "RANDOM".
    pub pattern: String,
    /// Chunk size bytes.
    pub chunk: Option<usize>,
    /// Reserve bytes to keep free.
    pub reserve_bytes: Option<u64>,
}

/// Securely wipe free space for given roots. Returns a short textual summary.
#[tauri::command]
pub fn wipe_free_space_cmd(state: State<AppState>, req: FreeSpaceReq) -> Result<String, ApiError> {
    use crate::fs::secure_io::Pattern;
    let pattern = match req.pattern.as_str() {
        "ZERO" => Pattern::Zero,
        "ONES" => Pattern::Ones,
        _ => Pattern::Random,
    };
    let mut opts = FreeSpaceOptions::default();
    opts.roots = req.roots.iter().map(std::path::PathBuf::from).collect();
    opts.pattern = pattern;
    if let Some(c) = req.chunk {
        opts.chunk_size = c;
    }
    if let Some(r) = req.reserve_bytes {
        opts.reserve_bytes = r;
    }
    opts.db = Some(state.pool.as_ref().clone());

    let rep = wipe_free_space(&opts)?;
    Ok(format!("total_written_bytes={}", rep.total_written))
}

/// Run a **sample** verification over targets.
#[tauri::command]
pub fn verify_sample_cmd(
    state: State<AppState>,
    targets: Vec<EraseTarget>,
    count: u32,
    sample_len: u32,
) -> Result<crate::engine::verify::VerifyReport, ApiError> {
    let mode = VerifyMode::Sample {
        count,
        sample_len: sample_len as usize,
    };
    let rep = verify_targets(&targets, mode, None, Some(state.pool.as_ref().clone()))?;
    Ok(rep)
}

/// Run a **full** verification over targets, optionally with an expected pattern.
#[tauri::command]
pub fn verify_full_cmd(
    state: State<AppState>,
    targets: Vec<EraseTarget>,
    expect: Option<PassPattern>,
) -> Result<crate::engine::verify::VerifyReport, ApiError> {
    let rep = verify_targets(&targets, VerifyMode::Full, expect, Some(state.pool.as_ref().clone()))?;
    Ok(rep)
}

/* ----------------------------- Scheduler ---------------------------------- */

/// Manually enqueue a job for background execution by the scheduler.
#[tauri::command]
pub async fn scheduler_enqueue_cmd(app: AppHandle, job_id: String) -> Result<(), ApiError> {
    if let Some(h) = app.try_state::<crate::scheduler::SchedulerHandle>() {
        h.enqueue_job(job_id, None).await?;
        Ok(())
    } else {
        Err(ApiError::invalid_input("scheduler handle not available"))
    }
}

/* ----------------------------- Internals ---------------------------------- */

fn try_prefetch_pdf_tools() {
    let auto = std::env::var("ZT_AUTO_FETCH_DEPS").ok().as_deref() == Some("1");
    let have_wk = which::which(if cfg!(windows) { "wkhtmltopdf.exe" } else { "wkhtmltopdf" }).is_ok();
    let have_ws = which::which(if cfg!(windows) { "weasyprint.exe" } else { "weasyprint" }).is_ok();

    if (auto || std::env::var("ZT_WKHTMLTOPDF_URL").is_ok()) && !have_wk {
        if let Some(bin) = deps::maybe_fetch_wkhtmltopdf(None) {
            std::env::set_var("ZT_WKHTMLTOPDF_PATH", &bin);
            // Also prepend its dir to PATH for any sub-processes that might look it up
            if let Some(dir) = bin.parent() {
                prepend_to_path(dir);
            }
        }
    }

    if (auto || std::env::var("ZT_WEASYPRINT_URL").is_ok()) && !have_ws {
        if let Some(bin) = deps::maybe_fetch_weasyprint(None) {
            if let Some(dir) = bin.parent() { prepend_to_path(dir); }
        }
    }
}

/// Fetch a report summary for a job id.
#[tauri::command]
pub fn report_fetch(state: State<AppState>, plan_id: String) -> Result<ReportModel, ApiError> {
    use rusqlite::OptionalExtension;
    let row = db::with_conn(&state.pool, |c| {
        let mut s = c.prepare("SELECT params_json, stats_json, status FROM jobs WHERE id=?1")?;
        let out: Option<(String, String, String)> = s
            .query_row([&plan_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        Ok::<_, anyhow::Error>(out)
    })?;

    let (params_json, stats_json, status) = match row {
        Some(v) => v,
        None => return Err(ApiError::not_found(format!("job not found: {plan_id}"))),
    };

    let mut summary = serde_json::from_str::<serde_json::Value>(&stats_json)
        .unwrap_or_else(|_| serde_json::json!({}));

    if let Ok(plan) = serde_json::from_str::<ErasePlan>(&params_json) {
        let targets: Vec<String> = plan.targets.iter().map(|t| match t {
            EraseTarget::File { path } => path.clone(),
            EraseTarget::Device { path, .. } => path.clone(),
        }).collect();
        let pass_count = plan.passes.len();
        let pass_labels: Vec<String> = plan.passes.iter().map(|p| {
            let base = match p.pattern {
                PassPattern::Zero => "ZERO".to_string(),
                PassPattern::Ones => "ONES".to_string(),
                PassPattern::Random => "RANDOM".to_string(),
                PassPattern::Byte { value } => format!("BYTE(0x{:02X})", value),
            };
            if p.verify { format!("{base} +V") } else { base }
        }).collect();

        let logs: Vec<(String, String, String)> = db::with_conn(&state.pool, |c| {
            let mut s = c.prepare(
                "SELECT level, message, ctx_json FROM audit_logs WHERE job_id=?1 OR ctx_json LIKE ?2 ORDER BY id ASC",
            )?;
            let like = format!("%\\\"job_id\\\":\\\"{}\\\"%", plan_id);
            let rows = s.query_map(rusqlite::params![&plan_id, like], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, anyhow::Error>(rows)
        })?;

        let mut ok: HashSet<(String, u64)> = HashSet::new();
        let mut fail: HashSet<(String, u64)> = HashSet::new();
        for (level, message, ctx_json) in logs {
            if message != "software_pass_target_done"
                && message != "dod_pass_target_done"
                && message != "gutmann_pass_target_done"
                && message != "nist_clear_done"
            {
                continue;
            }
            if let Ok(ctx) = serde_json::from_str::<serde_json::Value>(&ctx_json) {
                let path = ctx.get("path").and_then(|v| v.as_str()).map(|s| s.to_string());
                let pass_index = ctx.get("pass_index").and_then(|v| v.as_u64());
                if let (Some(p), Some(pi)) = (path, pass_index) {
                    if level == "ERROR" {
                        fail.insert((p, pi));
                    } else {
                        ok.insert((p, pi));
                    }
                }
            }
        }

        let mut matrix: Vec<Vec<String>> = Vec::new();
        let mut counts = std::collections::HashMap::from([
            ("OK", 0u64),
            ("FAIL", 0u64),
            ("SKIP", 0u64),
            ("UNKNOWN", 0u64),
        ]);
        for t in &targets {
            let mut row = vec![String::from("SKIP"); pass_count];
            for pi in 0..pass_count {
                let key = (t.clone(), pi as u64);
                if fail.contains(&key) {
                    row[pi] = String::from("FAIL");
                } else if ok.contains(&key) {
                    row[pi] = String::from("OK");
                }
            }
            for cell in &row {
                let k = match cell.as_str() {
                    "OK" => "OK",
                    "FAIL" => "FAIL",
                    "SKIP" => "SKIP",
                    _ => "UNKNOWN",
                };
                if let Some(v) = counts.get_mut(k) { *v += 1; }
            }
            matrix.push(row);
        }

        summary["matrix"] = serde_json::json!(matrix);
        summary["targets"] = serde_json::json!(targets);
        summary["passes"] = serde_json::json!(pass_count);
        summary["pass_labels"] = serde_json::json!(pass_labels);
        summary["matrix_counts"] = serde_json::json!(counts);
        summary["status"] = serde_json::json!(status);
    }

    Ok(ReportModel { plan_id, summary })
}

fn prepend_to_path(dir: &std::path::Path) {
    let mut new_path = dir.to_string_lossy().to_string();
    if let Ok(old) = std::env::var("PATH") {
        new_path.push(if cfg!(windows) { ';' } else { ':' });
        new_path.push_str(&old);
    }
    std::env::set_var("PATH", new_path);
}
