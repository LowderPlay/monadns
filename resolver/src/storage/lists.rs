use super::*;
use sqlx::AssertSqlSafe;

impl SqliteRepository {
    pub(super) async fn save_list<T: SyncableList>(
        &self,
        tx: &mut sqlx::SqliteConnection,
        list: T,
    ) -> anyhow::Result<(i64, bool)> {
        validate_source(
            list.url(),
            T::entry_column_name(),
            list.update_interval_seconds(),
        )?;
        // Only static identifiers from SyncableList enter the SQL. Bind all input values.
        let table = T::table_name();
        let include = list.include_subdomains();
        if let Some(id) = list.id() {
            let previous: String =
                sqlx::query_scalar(AssertSqlSafe(format!("SELECT url FROM {table} WHERE id=?")))
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            let changed = previous != list.url();
            if changed {
                sqlx::query(AssertSqlSafe(format!(
                    "DELETE FROM {} WHERE list_id=?",
                    T::entries_table_name()
                )))
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            let extra = if include.is_some() {
                ", include_subdomains=?"
            } else {
                ""
            };
            let sql = format!(
                "UPDATE {table} SET url=?, update_interval_seconds=?, interface=?,
                last_updated=CASE WHEN ? THEN NULL ELSE last_updated END {extra} WHERE id=?"
            );
            let mut query = sqlx::query(AssertSqlSafe(sql))
                .bind(list.url())
                .bind(list.update_interval_seconds())
                .bind(list.interface())
                .bind(changed);
            if let Some(value) = include {
                query = query.bind(value);
            }
            query.bind(id).execute(tx).await?;
            return Ok((id, changed));
        }
        let (column, param) = if include.is_some() {
            (", include_subdomains", ", ?")
        } else {
            ("", "")
        };
        let sql = format!(
            "INSERT INTO {table} (url, update_interval_seconds, interface, priority{column})
            VALUES (?, ?, ?, (SELECT coalesce(min(priority),1)-1 FROM {table}){param})"
        );
        let mut query = sqlx::query(AssertSqlSafe(sql))
            .bind(list.url())
            .bind(list.update_interval_seconds())
            .bind(list.interface());
        if let Some(value) = include {
            query = query.bind(value);
        }
        Ok((query.execute(tx).await?.last_insert_rowid(), true))
    }

    pub async fn remove_list<T: SyncableList>(&self, id: i64) -> anyhow::Result<()> {
        let result = sqlx::query(AssertSqlSafe(format!(
            "DELETE FROM {} WHERE id = ?",
            T::table_name()
        )))
        .bind(id)
        .execute(&self.pool)
        .await?;
        anyhow::ensure!(result.rows_affected() == 1, crate::error::RecordNotFound);
        Ok(())
    }

    pub async fn lists<T: SyncableList>(&self) -> anyhow::Result<Vec<T>> {
        let sql = format!(
            "SELECT * FROM {} ORDER BY priority DESC, id ASC",
            T::table_name()
        );
        Ok(sqlx::query_as(AssertSqlSafe(sql))
            .fetch_all(&self.pool)
            .await?)
    }

    pub async fn reorder_lists<T: SyncableList>(&self, ids: Vec<i64>) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        let mut existing: Vec<i64> =
            sqlx::query_scalar(AssertSqlSafe(format!("SELECT id FROM {}", T::table_name())))
                .fetch_all(&mut *tx)
                .await?;
        let mut supplied = ids.clone();
        existing.sort_unstable();
        supplied.sort_unstable();
        anyhow::ensure!(existing == supplied, "Reload before reordering lists");
        for (i, id) in ids.into_iter().enumerate() {
            sqlx::query(AssertSqlSafe(format!(
                "UPDATE {} SET priority = ? WHERE id = ?",
                T::table_name()
            )))
            .bind(-(i as i64)) // Earlier entries have higher priority.
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn sync_list<T: SyncableList>(&self, id: i64) -> anyhow::Result<()> {
        let query = format!("SELECT * FROM {} WHERE id = ?", T::table_name());
        let list = sqlx::query_as(AssertSqlSafe(query))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| {
                anyhow::anyhow!("List with ID {} not found in {}", id, T::table_name())
            })?;

        let client = reqwest::Client::new();
        self.refresh_list::<T>(&client, &list).await?;

        Ok(())
    }
}
