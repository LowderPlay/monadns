mod exports;
mod feeds;
mod geo;
mod leases;
mod list_schema;
mod lists;
mod matching;
mod policies;
mod rules;
mod statistics;
pub use statistics::PolicyCounts;
#[cfg(test)]
mod tests;
use crate::domain::*;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use log::{error, info};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous};
use sqlx::{FromRow, Row, SqlitePool};
use std::path::PathBuf;

use tokio::time::Instant;

use list_schema::SyncableList;

use feeds::download;

pub struct SqliteRepository {
    sync_lock: tokio::sync::Mutex<()>,
    pool: SqlitePool,
}

impl SqliteRepository {
    pub async fn new(db_path: PathBuf) -> anyhow::Result<Self> {
        if let Some(parent) = db_path.parent()
            && !parent.exists()
        {
            std::fs::create_dir_all(parent)?;
        }

        let options = SqliteConnectOptions::new()
            .filename(db_path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal);

        let pool = SqlitePool::connect_with(options).await?;

        // Initialize schema using migrations
        sqlx::migrate!("./migrations").run(&pool).await?;

        // Normalize pre-migration rules once, retaining conflicting originals for recovery.
        let mut tx = pool.begin().await?;
        let legacy: Vec<(i64, String)> =
            sqlx::query_as("SELECT id,subnet FROM ip_rules ORDER BY id DESC")
                .fetch_all(&mut *tx)
                .await?;
        for (id, raw) in legacy {
            if let Ok(canonical) = subnet_name(&raw)
                && canonical != raw
            {
                sqlx::query("UPDATE OR IGNORE ip_rules SET subnet=? WHERE id=?")
                    .bind(canonical)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tx.commit().await?;
        info!("SQLite repository initialized");
        Ok(Self {
            pool,
            sync_lock: Default::default(),
        })
    }
}
