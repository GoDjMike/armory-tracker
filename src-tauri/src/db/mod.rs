pub mod migrations;
pub mod seed;

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use r2d2::{CustomizeConnection, Pool, PooledConnection};
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppResult;

pub type DbPool = Pool<SqliteConnectionManager>;
pub type DbConn = PooledConnection<SqliteConnectionManager>;

#[derive(Debug, Clone, Copy)]
struct SqlitePragmaCustomizer {
    wal_mode: bool,
}

impl CustomizeConnection<Connection, rusqlite::Error> for SqlitePragmaCustomizer {
    fn on_acquire(&self, conn: &mut Connection) -> Result<(), rusqlite::Error> {
        let mut pragmas = String::from(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA cache_size = -16000;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;",
        );
        if self.wal_mode {
            pragmas.insert_str(0, "PRAGMA journal_mode = WAL;\n");
        }
        conn.execute_batch(&pragmas)?;
        Ok(())
    }
}

pub fn default_db_path() -> PathBuf {
    if let Some(proj) = directories::ProjectDirs::from("gov", "missouri", "ArmoryAssetTracker") {
        let dir = proj.data_local_dir().to_path_buf();
        let _ = std::fs::create_dir_all(&dir);
        return dir.join("armory_tracker.db");
    }
    let dir = PathBuf::from("data");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("armory_tracker.db")
}

pub fn init_pool(db_path: &Path) -> AppResult<DbPool> {
    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let manager = SqliteConnectionManager::file(db_path);
    let pool = Pool::builder()
        .max_size(6)
        .min_idle(Some(1))
        .connection_timeout(Duration::from_secs(10))
        .connection_customizer(Box::new(SqlitePragmaCustomizer { wal_mode: true }))
        .build(manager)?;

    {
        let conn = pool.get()?;
        migrations::run_migrations(&conn)?;
        seed::seed_reference_catalogs(&conn)?;
    }

    Ok(pool)
}

pub fn init_temp_pool(db_path: &Path) -> AppResult<DbPool> {
    init_pool(db_path)
}

pub fn get_config(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    let val = conn
        .query_row(
            "SELECT value FROM system_config WHERE key = ?1",
            params![key],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    Ok(val)
}

pub fn set_config(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO system_config (key, value, updated_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, now],
    )?;
    Ok(())
}

pub fn begin_immediate(conn: &mut Connection) -> AppResult<rusqlite::Transaction<'_>> {
    Ok(conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?)
}
