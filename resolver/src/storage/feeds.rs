use super::*;
use sqlx::AssertSqlSafe;

impl SqliteRepository {
    pub(crate) async fn sync_lists<T: SyncableList>(&self) -> anyhow::Result<()> {
        let lists = self.lists::<T>().await?;
        let client = reqwest::Client::new();

        for list in lists {
            let now = Utc::now();
            let should_update = match list.last_updated() {
                None => true,
                Some(last) => (now - last).num_seconds() >= list.update_interval_seconds(),
            };

            if should_update {
                match self.refresh_list::<T>(&client, &list).await {
                    Ok(_) => (),
                    Err(e) => {
                        error!("Failed to sync list {}: {}", list.url(), e);
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) async fn refresh_list<T: SyncableList>(
        &self,
        client: &reqwest::Client,
        list: &T,
    ) -> anyhow::Result<()> {
        let list_id = list.id().expect("List must have an ID");
        let url = list.url();

        if url.starts_with("geosite://") || url.starts_with("geoip://") {
            let (entries, column, prefix) = if T::table_name() == "domain_lists" {
                ("geosite_data", "category", "geosite://")
            } else {
                ("geoip_data", "category", "geoip://")
            };
            let exists: bool = sqlx::query_scalar(AssertSqlSafe(format!(
                "SELECT EXISTS(SELECT 1 FROM {entries} WHERE {column}=? COLLATE NOCASE)"
            )))
            .bind(url.trim_start_matches(prefix))
            .fetch_one(&self.pool)
            .await?;
            anyhow::ensure!(exists, "Unknown geo category");
            sqlx::query(AssertSqlSafe(format!(
                "UPDATE {} SET last_updated=? WHERE id=? AND url=?",
                T::table_name()
            )))
            .bind(Utc::now())
            .bind(list_id)
            .bind(url)
            .execute(&self.pool)
            .await?;
            return Ok(());
        }

        info!("Syncing {} list {}", T::entry_column_name(), list_id);
        let start = Instant::now();
        let _guard = self.sync_lock.lock().await;
        let response = String::from_utf8(download(client, url).await?)?;
        let lines = response
            .lines()
            .map(T::process_line)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|v| {
                if T::entry_column_name() == "domain" {
                    domain_name(&v)
                } else {
                    subnet_name(&v)
                }
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        anyhow::ensure!(!lines.is_empty(), "No valid entries");

        let mut tx = self.pool.begin().await?;
        let active: Option<(String,)> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT url FROM {} WHERE id=?",
            T::table_name()
        )))
        .bind(list_id)
        .fetch_optional(&mut *tx)
        .await?;
        anyhow::ensure!(
            active.as_ref().is_some_and(|(current,)| current == url),
            "Source changed during sync"
        );
        let delete_query = format!("DELETE FROM {} WHERE list_id = ?", T::entries_table_name());
        sqlx::query(AssertSqlSafe(delete_query))
            .bind(list_id)
            .execute(&mut *tx)
            .await?;

        let mut count = 0;
        for chunk in lines.chunks(1000) {
            let mut query_builder: sqlx::QueryBuilder<sqlx::Sqlite> =
                sqlx::QueryBuilder::new(format!(
                    "INSERT INTO {} ({}, list_id) ",
                    T::entries_table_name(),
                    T::entry_column_name()
                ));
            query_builder.push_values(chunk, |mut b, entry| {
                b.push_bind(entry).push_bind(list_id);
            });
            query_builder.build().execute(&mut *tx).await?;
            count += chunk.len();
        }

        sqlx::query(AssertSqlSafe(format!(
            "UPDATE {} SET last_updated=? WHERE id=?",
            T::table_name()
        )))
        .bind(Utc::now())
        .bind(list_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        info!(
            "Successfully synced {} list {} in {:?}: {} entries",
            T::entry_column_name(),
            list_id,
            start.elapsed(),
            count
        );
        let metric_name = format!("list_{}_count", T::entry_column_name());
        metrics::gauge!(metric_name, "list_id" => list_id.to_string()).set(count as f64);
        Ok(())
    }
}

pub(super) async fn download(client: &reqwest::Client, url: &str) -> anyhow::Result<Vec<u8>> {
    const LIMIT: usize = 64 * 1024 * 1024;
    let mut response = client
        .get(url)
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await?
        .error_for_status()?;
    anyhow::ensure!(
        response.status() == reqwest::StatusCode::OK,
        "Expected a complete HTTP 200 response"
    );
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(data.len() + chunk.len() <= LIMIT, "Feed exceeds 64 MiB");
        data.extend_from_slice(&chunk);
    }
    anyhow::ensure!(!data.is_empty(), "Empty feed");
    Ok(data)
}
