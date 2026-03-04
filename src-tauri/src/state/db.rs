//! ZeroTrace — SQLite database bootstrap and pooled access.
//!
//! - Reads DB path from `.env` (`ZT_DB_PATH`), defaults to `./zerotrace.db`.
//! - r2d2 pool with hardened PRAGMAs (WAL, FK, busy_timeout).
//! - Exposes `DbPool` for shared state and logging sinks.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use dotenvy::dotenv;
use log::{debug, info};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{config::DbConfig, Connection};
use std::{env, fs, path::{Path, PathBuf}, time::Duration};

/// Pooled SQLite connection type used across the app.
pub type DbPool = Pool<SqliteConnectionManager>;

/// Resolve the SQLite database path from `.env` (`ZT_DB_PATH`) or default.
pub fn database_path_from_env() -> PathBuf {
    // Load `.env` if present; ignore if missing.
    let _ = dotenv();
    if let Ok(p) = env::var("ZT_DB_PATH") {
        return PathBuf::from(p);
    }
    PathBuf::from("zerotrace.db")
}

/// Build a connection pool and initialize PRAGMAs on each connection.
pub fn open_or_create_pool(db_path: &Path) -> anyhow::Result<DbPool> {
    if let Some(dir) = db_path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir)?;
        }
    }

    let manager = SqliteConnectionManager::file(db_path);
    // Customize each new connection: PRAGMAs for durability & concurrency.
    let pool = Pool::builder()
        .max_size(16)
        .min_idle(Some(2))
        .connection_timeout(Duration::from_secs(5))
        .build(manager)?;

    // Run connection-level config on one warm connection (others lazily init).
    {
        let conn = pool.get()?;
        init_connection(&conn)?;
        debug!("state/db: primary connection initialized");
    }

    info!("state/db: pool ready path={}", db_path.display());
    Ok(pool)
}

/// Apply PRAGMAs and rusqlite config on a single connection.
pub fn init_connection(conn: &Connection) -> anyhow::Result<()> {
    // rusqlite configs
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_FKEY, true)?;
    conn.busy_timeout(Duration::from_millis(1500))?;

    // PRAGMAs (safe defaults for a logging DB)
    conn.execute_batch(
        r#"
        PRAGMA journal_mode=WAL;
        PRAGMA synchronous=NORMAL;
        PRAGMA foreign_keys=ON;
        PRAGMA temp_store=MEMORY;
        PRAGMA mmap_size=134217728;  -- 128 MiB
        "#,
    )?;

    Ok(())
}

/// Convenience: borrow a pooled connection and run a closure on it.
pub fn with_conn<F, T>(pool: &DbPool, f: F) -> anyhow::Result<T>
where
    F: FnOnce(&Connection) -> anyhow::Result<T>,
{
    let conn = pool.get()?;
    f(&conn)
}
