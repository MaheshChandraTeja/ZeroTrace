//! ZeroTrace — shared application state.
//!
//! Holds the SQLite pool and derived paths for logs. Construct once and clone
//! cheaply across commands/handlers.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use crate::state::{db, models};
use log::info;
use std::path::{PathBuf};
use std::sync::Arc;
use r2d2::{Pool};
use r2d2_sqlite::SqliteConnectionManager;
use directories;

/// Shared application state (cheap to clone).
#[derive(Clone)]
pub struct AppState {
    #[allow(dead_code)]
    pub db: Arc<Pool<SqliteConnectionManager>>,
    /// SQLite pool for all DB access.
    pub pool: Arc<db::DbPool>,
    /// Absolute DB path (for visibility/diagnostics).
    pub db_path: PathBuf,
    /// Directory for rolling file logs.
    pub log_dir: PathBuf,
}

impl AppState {
    pub fn init() -> anyhow::Result<Self> {
        let db_path = std::env::var("ZT_DB_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| app_data_root().join("zerotrace.db"));

        // Open pool (this is db::DbPool = r2d2::Pool<SqliteConnectionManager>)
        let pool: db::DbPool = db::open_or_create_pool(&db_path)?;
        {
            let conn = pool.get()?;
            models::apply_migrations(&conn, &models::migrations())?;
        }

        let log_dir = std::env::var("ZT_LOG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| app_data_root().join("logs"));
        std::fs::create_dir_all(&log_dir).ok();

        // One Arc shared by both fields
        let pool_arc: Arc<db::DbPool> = Arc::new(pool);

        info!(
            "state/app_state: ready db={} logs_dir={}",
            db_path.display(),
            log_dir.display()
        );

        Ok(Self {
            // `db` and `pool` point to the same underlying Pool
            db: Arc::clone(&pool_arc),
            pool: pool_arc,
            db_path,
            log_dir,
        })
    }
}


/// Resolve log directory from `.env` (ZT_LOG_DIR) or default `./logs`.
fn resolve_log_dir() -> PathBuf {
    let _ = dotenvy::dotenv();
    if let Ok(p) = std::env::var("ZT_LOG_DIR") {
        let d = PathBuf::from(p);
        let _ = std::fs::create_dir_all(&d);
        return d;
    }
    let d = PathBuf::from("logs");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn app_data_root() -> PathBuf {
    if let Some(base) = directories::BaseDirs::new() {
        base.data_dir().join("ZeroTrace")
    } else {
        // Fallback for weird envs
        PathBuf::from("./.run")
    }
}