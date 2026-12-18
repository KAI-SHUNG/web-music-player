mod sessions;
mod settings;
mod state;
mod tracks;

use crate::error::AppError;
use crate::store::mapping::db_err;
use crate::store::traits::KvRepo;
use async_trait::async_trait;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct SqliteStore {
    pub(crate) pool: SqlitePool,
}

impl SqliteStore {
    pub async fn open(db_path: &Path, run_migrations: bool) -> Result<Self, AppError> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::Internal(format!("create db dir failed: {e}")))?;
        }
        let url = format!("sqlite://{}", db_path.to_string_lossy().replace('\\', "/"));
        let opts = SqliteConnectOptions::from_str(&url)
            .map_err(db_err)?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(opts)
            .await
            .map_err(db_err)?;

        let store = Self { pool };
        if run_migrations {
            store.migrate().await?;
        }
        Ok(store)
    }

    pub async fn migrate(&self) -> Result<(), AppError> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS _migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL)",
        )
        .execute(&self.pool)
        .await
        .map_err(db_err)?;

        const MIGRATIONS: &[(i64, &str)] = &[
            (1, include_str!("../../../migrations/0001_init.sql")),
            (2, include_str!("../../../migrations/0002_fts.sql")),
        ];

        for &(version, sql) in MIGRATIONS {
            let applied: Option<i64> =
                sqlx::query_scalar("SELECT version FROM _migrations WHERE version = ?")
                    .bind(version)
                    .fetch_optional(&self.pool)
                    .await
                    .map_err(db_err)?;
            if applied.is_some() {
                continue;
            }
            let mut tx = self.pool.begin().await.map_err(db_err)?;
            sqlx::raw_sql(sql)
                .execute(&mut *tx)
                .await
                .map_err(|e| AppError::Internal(format!("migration {version} failed: {e}")))?;
            sqlx::query("INSERT INTO _migrations(version, applied_at) VALUES (?, ?)")
                .bind(version)
                .bind(jiff::Timestamp::now().as_millisecond())
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
            tx.commit().await.map_err(db_err)?;
        }
        Ok(())
    }

    pub async fn ping(&self) -> Result<(), AppError> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

#[async_trait]
impl KvRepo for SqliteStore {
    async fn get_kv(&self, key: &str) -> Result<Option<String>, AppError> {
        let row = sqlx::query("SELECT value FROM kv WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.map(|r| r.try_get::<String, _>("value").map_err(db_err))
            .transpose()
    }

    async fn set_kv(&self, key: &str, value: &str) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO kv(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn password_epoch(&self) -> Result<i64, AppError> {
        let raw = self.get_kv("password_epoch").await?.unwrap_or_else(|| "1".into());
        raw.parse::<i64>()
            .map_err(|e| AppError::Internal(format!("invalid password_epoch: {e}")))
    }

    async fn bump_password_epoch(&self) -> Result<i64, AppError> {
        let row = sqlx::query(
            "UPDATE kv SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT) WHERE key = 'password_epoch' RETURNING value",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(db_err)?;
        let raw: String = row.try_get("value").map_err(db_err)?;
        raw.parse::<i64>()
            .map_err(|e| AppError::Internal(format!("invalid password_epoch: {e}")))
    }

    async fn library_meta(&self) -> Result<(String, u64), AppError> {
        let lib_id = self.get_kv("library_id").await?.unwrap_or_default();
        let rev_str = self.get_kv("library_rev").await?.unwrap_or_else(|| "0".into());
        let rev = rev_str.parse::<u64>().unwrap_or(0);
        Ok((lib_id, rev))
    }
}
