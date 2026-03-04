//! Scheduler entrypoint.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::logging::audit::audit as audit_row;
use crate::state::{app_state::AppState, db, models};
use crate::scheduler::{tasks::{TaskRunner, TaskSpec}};
use chrono::{DateTime, Utc};
use rusqlite::params;
use tauri::{AppHandle};
use tokio::{sync::mpsc, time::{interval, Duration}};
use tracing::{debug, error, info, warn};

/// Cron helpers.
pub mod cron;
/// Background task runner.
pub mod tasks;

/// Scheduler options.
#[derive(Debug, Clone)]
pub struct SchedulerOptions {
    /// Poll interval seconds.
    pub tick_secs: u64,
    /// Max concurrent jobs.
    pub max_concurrency: usize,
}

impl Default for SchedulerOptions {
    fn default() -> Self {
        let tick = std::env::var("ZT_SCHED_TICK_SECS")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(60);
        Self { tick_secs: tick, max_concurrency: 2 }
    }
}

/// Scheduler handle.
#[derive(Clone)]
pub struct SchedulerHandle {
    tx: mpsc::Sender<Command>,
}

impl SchedulerHandle {
    /// Enqueue a job immediately.
    pub async fn enqueue_job(&self, job_id: String, schedule_id: Option<String>) -> anyhow::Result<()> {
        self.tx.send(Command::Enqueue(TaskSpec { job_id, schedule_id })).await.map_err(|e| anyhow::anyhow!(e.to_string()))
    }

    /// Request shutdown.
    pub async fn shutdown(&self) -> anyhow::Result<()> {
        self.tx.send(Command::Shutdown).await.map_err(|e| anyhow::anyhow!(e.to_string()))
    }
}

enum Command {
    Enqueue(TaskSpec),
    Shutdown,
}

/// Start scheduler services and return a handle.
pub fn start(app: AppHandle, state: AppState, opts: SchedulerOptions) -> SchedulerHandle {
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<Command>(256);
    let (task_tx, task_rx) = mpsc::channel::<TaskSpec>(1024);
    let runner = TaskRunner::new(app.clone(), state.clone(), opts.max_concurrency, task_rx);
    tauri::async_runtime::spawn(async move {
        if let Err(e) = runner.run().await {
            error!(err=%e, "scheduler: task runner exited with error");
        }
    });
    let cron_app = app.clone();
    let cron_state = state.clone();
    let cron_task_tx = task_tx.clone();
    tauri::async_runtime::spawn(async move {
        cron_loop(cron_app, cron_state, cron_task_tx, opts.tick_secs).await;
    });
    let ctl_task_tx = task_tx.clone();
    let ctl_state = state.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(cmd) = cmd_rx.recv().await {
            match cmd {
                Command::Enqueue(spec) => {
                    debug!(job_id=%spec.job_id, sched=?spec.schedule_id, "scheduler: manual enqueue");
                    let _ = ctl_task_tx.send(spec).await;
                }
                Command::Shutdown => {
                    info!("scheduler: shutdown requested");
                    break;
                }
            }
        }
        let _ = db::with_conn(&ctl_state.pool, |c| {
            c.execute("SELECT 1", [])?;
            Ok(())
        });
    });

    SchedulerHandle { tx: cmd_tx }
}

async fn cron_loop(_app: AppHandle, state: AppState, task_tx: mpsc::Sender<TaskSpec>, tick_secs: u64) {
    let mut iv = interval(Duration::from_secs(tick_secs));
    info!(tick_secs, "scheduler: cron loop started");

    loop {
        iv.tick().await;
        let schedules = match db::with_conn(&state.pool, |c| {
            let mut s = c.prepare(
                "SELECT id, cron, job_id, enabled, created_utc, last_tick_utc
                 FROM schedules WHERE enabled = 1",
            )?;
            let rows = s.query_map([], |r| {
                Ok(models::Schedule {
                    id: r.get(0)?,
                    cron: r.get(1)?,
                    job_id: r.get(2)?,
                    enabled: r.get::<_, i64>(3)? != 0,
                    created_utc: r.get(4)?,
                    last_tick_utc: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, anyhow::Error>(rows)
        }) {
            Ok(v) => v,
            Err(e) => {
                error!(err=%e, "scheduler: failed to load schedules");
                continue;
            }
        };

        let now = Utc::now();
        for sch in schedules {
            if let Some(once_at) = parse_once(&sch.cron) {
                if sch.last_tick_utc.is_none() && now >= once_at {
                    if let Err(e) = mark_tick_once(&state, &sch.id, now) {
                        warn!(schedule_id=%sch.id, err=%e, "scheduler: failed to update one-time schedule");
                    }
                    let _ = audit_row(&state.pool, "INFO", "schedule_enqueued",
                        Some(serde_json::json!({"schedule_id": sch.id, "job_id": sch.job_id, "due": once_at.to_rfc3339()})));
                    let _ = task_tx.send(TaskSpec { job_id: sch.job_id.clone(), schedule_id: Some(sch.id.clone()) }).await;
                }
                continue;
            }

            let last = sch.last_tick_utc.as_deref().and_then(parse_rfc3339);
            match cron::is_due(&sch.cron, last, now) {
                Ok(Some(next_due)) => {
                    if let Err(e) = mark_tick(&state, &sch.id, now) {
                        warn!(schedule_id=%sch.id, err=%e, "scheduler: failed to update last_tick_utc");
                    }
                    let _ = audit_row(&state.pool, "INFO", "schedule_enqueued",
                        Some(serde_json::json!({"schedule_id": sch.id, "job_id": sch.job_id, "due": next_due.to_rfc3339()})));
                    let _ = task_tx.send(TaskSpec { job_id: sch.job_id.clone(), schedule_id: Some(sch.id.clone()) }).await;
                }
                Ok(None) => {
                }
                Err(e) => {
                    warn!(schedule_id=%sch.id, cron=%sch.cron, err=%e, "scheduler: invalid cron");
                    let _ = audit_row(&state.pool, "ERROR", "schedule_cron_invalid",
                        Some(serde_json::json!({"schedule_id": sch.id, "cron": sch.cron, "error": e.to_string()})));
                }
            }
        }
    }
}

fn parse_rfc3339(s: &str) -> Option<DateTime<Utc>> {
    chrono::DateTime::parse_from_rfc3339(s).ok().map(|dt| dt.with_timezone(&Utc))
}

fn parse_once(expr: &str) -> Option<DateTime<Utc>> {
    expr.strip_prefix("once:").and_then(parse_rfc3339)
}

fn mark_tick(state: &AppState, schedule_id: &str, now: DateTime<Utc>) -> anyhow::Result<()> {
    db::with_conn(&state.pool, |c| {
        c.execute(
            "UPDATE schedules SET last_tick_utc=?2 WHERE id=?1",
            params![schedule_id, now.to_rfc3339()],
        )?;
        Ok(())
    })
}

fn mark_tick_once(state: &AppState, schedule_id: &str, now: DateTime<Utc>) -> anyhow::Result<()> {
    db::with_conn(&state.pool, |c| {
        c.execute(
            "UPDATE schedules SET last_tick_utc=?2, enabled=0 WHERE id=?1",
            params![schedule_id, now.to_rfc3339()],
        )?;
        Ok(())
    })
}

/// Start scheduler from Tauri state.
pub fn start_scheduler(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    opts: SchedulerOptions,
) -> SchedulerHandle {
    start(app, state.inner().clone(), opts)
}


