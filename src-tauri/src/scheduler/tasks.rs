//! Scheduled job runner.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::engine::dispatcher::{run_software_pass_plan, DispatchOptions, JobContext};
use crate::ipc::types::{ErasePlan, JobError, JobFinished, JobProgress};
use crate::logging::audit::audit as audit_row;
use crate::state::{app_state::AppState, db};
use crate::utils::time::now_utc_rfc3339;
use tauri::{AppHandle, Emitter};
use tokio::{sync::{mpsc, Semaphore}, task};
use std::sync::Arc;
use tracing::{error, info};

const EVT_JOB_PROGRESS: &str = "job-progress";
const EVT_JOB_FINISHED: &str = "job-finished";
const EVT_JOB_ERROR: &str = "job-error";

/// Work item for the task runner.
#[derive(Debug, Clone)]
pub struct TaskSpec {
    /// Job id to execute.
    pub job_id: String,
    /// Optional schedule id.
    pub schedule_id: Option<String>,
}

/// Runner that executes queued jobs.
pub struct TaskRunner {
    app: AppHandle,
    state: AppState,
    max_concurrency: usize,
    rx: mpsc::Receiver<TaskSpec>,
}

impl TaskRunner {
    /// Create a runner with bounded concurrency.
    pub fn new(app: AppHandle, state: AppState, max_concurrency: usize, rx: mpsc::Receiver<TaskSpec>) -> Self {
        Self { app, state, max_concurrency, rx }
    }

    /// Run the worker loop.
    pub async fn run(mut self) -> anyhow::Result<()> {
        let sem = Arc::new(Semaphore::new(self.max_concurrency.max(1)));
        info!(concurrency=?self.max_concurrency, "tasks: runner started");

        while let Some(task_spec) = self.rx.recv().await {
            let permit = sem.clone().acquire_owned().await?;
            let app = self.app.clone();
            let state = self.state.clone();

            task::spawn(async move {
                let _permit = permit;
                if let Err(e) = run_one(app, state, task_spec).await {
                    error!(err=%e, "tasks: job execution failed");
                }
            });
        }

        info!("tasks: runner stopping");
        Ok(())
    }
}

/* ---------- worker ---------- */

async fn run_one(app: AppHandle, state: AppState, spec: TaskSpec) -> anyhow::Result<()> {
    let pool = state.pool.clone();
    let job_id = spec.job_id.clone();
    let run_id = uuid::Uuid::new_v4().to_string();
    let plan: ErasePlan = db::with_conn(&pool, |c| {
        let mut stmt = c.prepare("SELECT params_json FROM jobs WHERE id = ?1")?;
        let plan_json: String = stmt.query_row(rusqlite::params![&job_id], |r| r.get(0))?;
        let v: ErasePlan = serde_json::from_str(&plan_json)?;
        Ok::<_, anyhow::Error>(v)
    })?;
    db::with_conn(&pool, |c| {
        c.execute(
            "UPDATE jobs SET status='RUNNING', last_run_utc=?2 WHERE id=?1",
            rusqlite::params![&job_id, now_utc_rfc3339()],
        )?;
        Ok(())
    })?;

    audit_row(&pool, "INFO", "scheduled_job_begin",
        Some(serde_json::json!({"job_id": job_id, "run_id": run_id, "schedule_id": spec.schedule_id})));
    info!(job_id=%spec.job_id, run_id=%run_id, "tasks: job begin");
    let ctx = JobContext::new(&job_id, &run_id);
    let mut written_last = 0u64;

    let res = run_software_pass_plan(
        &ctx,
        &plan.targets,
        &plan.passes,
        DispatchOptions {
            chunk_size: plan.chunk_size.map(|v| v as usize),
            delete_after: plan.delete_after.unwrap_or(false),
            verify_sample: plan
                .verify_sample
                .as_ref()
                .map(|v| (v.count, v.sample_len as usize)),
            db: Some(pool.as_ref().clone()),
            ..Default::default()
        },
        |pass_idx, passes_total, bytes_done, bytes_total| {
            if bytes_done != written_last {
                let _ = app.emit(EVT_JOB_PROGRESS, JobProgress {
                    job_id: job_id.clone(),
                    run_id: run_id.clone(),
                    phase: "WRITE".into(),
                    percent: if bytes_total == 0 { 100.0 } else { (bytes_done as f64 / bytes_total as f64) * 100.0 },
                    bytes_done,
                    bytes_total,
                    pass_index: pass_idx,
                    message: format!("pass {}/{}", pass_idx + 1, passes_total),
                });
                written_last = bytes_done;
            }
        },
    );
    match res {
        Ok(()) => {
            db::with_conn(&pool, |c| {
                c.execute(
                    "UPDATE jobs SET status='SUCCESS', last_run_utc=?2, run_count = run_count + 1 WHERE id=?1",
                    rusqlite::params![&job_id, now_utc_rfc3339()],
                )?;
                Ok(())
            })?;
            audit_row(&pool, "INFO", "scheduled_job_done",
                Some(serde_json::json!({"job_id": job_id, "run_id": run_id})));
            let _ = app.emit(EVT_JOB_FINISHED, JobFinished { job_id: job_id.clone(), run_id: run_id.clone(), status: "SUCCESS".into() });
        }
        Err(e) => {
            db::with_conn(&pool, |c| {
                c.execute(
                    "UPDATE jobs SET status='FAILED', last_run_utc=?2 WHERE id=?1",
                    rusqlite::params![&job_id, now_utc_rfc3339()],
                )?;
                Ok(())
            })?;
            audit_row(&pool, "ERROR", "scheduled_job_error",
                Some(serde_json::json!({"job_id": job_id, "run_id": run_id, "error": e.to_string()})));
            let _ = app.emit(EVT_JOB_ERROR, JobError { job_id: job_id.clone(), run_id: Some(run_id.clone()), message: e.to_string() });
        }
    }

    info!(job_id=%spec.job_id, run_id=%run_id, "tasks: job end");
    Ok(())
}


