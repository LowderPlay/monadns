use super::*;

impl SqliteRepository {
    pub async fn add_geo_source(&self, source: GeoSource) -> anyhow::Result<i64> {
        validate_source(&source.url, "geo", source.update_interval_seconds)?;
        anyhow::ensure!(
            matches!(source.r#type.as_str(), "geosite" | "geoip"),
            "Invalid geo type"
        );
        let res = sqlx::query(
            "INSERT INTO geo_sources (url, type, update_interval_seconds) VALUES (?, ?, ?)",
        )
        .bind(&source.url)
        .bind(&source.r#type)
        .bind(source.update_interval_seconds)
        .execute(&self.pool)
        .await?;
        Ok(res.last_insert_rowid())
    }

    pub async fn remove_geo_source(&self, id: i64) -> anyhow::Result<()> {
        let result = sqlx::query("DELETE FROM geo_sources WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        anyhow::ensure!(result.rows_affected() == 1, crate::error::RecordNotFound);
        Ok(())
    }

    pub async fn list_geo_sources(&self) -> anyhow::Result<Vec<GeoSource>> {
        let sources = sqlx::query_as::<_, GeoSource>(
            "SELECT id, url, type, update_interval_seconds, last_updated FROM geo_sources",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(sources)
    }

    pub async fn sync_geo_source_by_id(&self, id: i64) -> anyhow::Result<()> {
        let source = sqlx::query_as::<_, GeoSource>("SELECT * FROM geo_sources WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Geo source with ID {} not found", id))?;

        let client = reqwest::Client::new();
        self.fetch_and_cache_geo(&client, &source).await?;

        Ok(())
    }

    pub(crate) async fn sync_geo_sources(&self) -> anyhow::Result<()> {
        let sources = self.list_geo_sources().await?;
        let client = reqwest::Client::new();

        for source in sources {
            let now = Utc::now();
            let should_update = match source.last_updated {
                None => true,
                Some(last) => (now - last).num_seconds() >= source.update_interval_seconds,
            };

            if should_update {
                match self.fetch_and_cache_geo(&client, &source).await {
                    Ok(_) => (),
                    Err(e) => {
                        error!("Failed to sync geo source {}: {}", source.url, e);
                    }
                }
            }
        }
        Ok(())
    }

    async fn fetch_and_cache_geo(
        &self,
        client: &reqwest::Client,
        source: &GeoSource,
    ) -> anyhow::Result<()> {
        let source_id = source.id.expect("Source must have an ID");
        info!("Syncing geo source {} ({})", source_id, source.url);
        let start = Instant::now();
        let _guard = self.sync_lock.lock().await;
        let response = download(client, &source.url).await?;
        anyhow::ensure!(
            matches!(source.r#type.as_str(), "geosite" | "geoip"),
            "Unknown geo source type"
        );

        let mut tx = self.pool.begin().await?;

        if source.r#type == "geosite" {
            let list = geosite_rs::decode_geosite(&response)?;
            sqlx::query("DELETE FROM geosite_data WHERE source_id = ?")
                .bind(source_id)
                .execute(&mut *tx)
                .await?;

            let mut all_entries = Vec::new();
            for entry in list.entry {
                for domain in entry.domain {
                    all_entries.push((
                        entry.country_code.clone(),
                        domain.value.to_ascii_lowercase(),
                        domain.r#type,
                    ));
                }
            }

            let mut count = 0;
            anyhow::ensure!(!all_entries.is_empty(), "Empty geo dataset");
            for chunk in all_entries.chunks(1000) {
                let mut qb = sqlx::QueryBuilder::new(
                    "INSERT INTO geosite_data (source_id, category, domain, type) ",
                );
                qb.push_values(chunk, |mut b, (category, domain, r#type)| {
                    b.push_bind(source_id)
                        .push_bind(category)
                        .push_bind(domain)
                        .push_bind(r#type);
                });
                qb.build().execute(&mut *tx).await?;
                count += chunk.len();
            }
            info!(
                "Successfully synced geosite source {} in {:?}: {} entries",
                source_id,
                start.elapsed(),
                count
            );
        } else if source.r#type == "geoip" {
            let list = geosite_rs::decode_geoip(&response)?;
            sqlx::query("DELETE FROM geoip_data WHERE source_id = ?")
                .bind(source_id)
                .execute(&mut *tx)
                .await?;

            let mut all_entries = Vec::new();
            for entry in list.entry {
                let mut networks = Vec::new();
                for cidr in entry.cidr {
                    let ip = if cidr.ip.len() == 4 {
                        std::net::Ipv4Addr::from([cidr.ip[0], cidr.ip[1], cidr.ip[2], cidr.ip[3]])
                            .to_string()
                    } else if cidr.ip.len() == 16 {
                        let mut arr = [0u8; 16];
                        arr.copy_from_slice(&cidr.ip);
                        std::net::Ipv6Addr::from(arr).to_string()
                    } else {
                        anyhow::bail!("Invalid GeoIP address length");
                    };
                    networks.push(
                        format!("{}/{}", ip, cidr.prefix)
                            .parse::<ipnet::IpNet>()?
                            .trunc(),
                    );
                }
                if entry.reverse_match {
                    networks = crate::domain::subnets::complement(networks);
                }
                for net in networks {
                    all_entries.push((entry.country_code.clone(), net.to_string()));
                }
            }

            let mut count = 0;
            anyhow::ensure!(!all_entries.is_empty(), "Empty geo dataset");
            for chunk in all_entries.chunks(1000) {
                let mut qb = sqlx::QueryBuilder::new(
                    "INSERT INTO geoip_data (source_id, category, subnet) ",
                );
                qb.push_values(chunk, |mut b, (category, subnet)| {
                    b.push_bind(source_id).push_bind(category).push_bind(subnet);
                });
                qb.build().execute(&mut *tx).await?;
                count += chunk.len();
            }
            info!(
                "Successfully synced geoip source {} in {:?}: {} entries",
                source_id,
                start.elapsed(),
                count
            );
        }

        sqlx::query("UPDATE geo_sources SET last_updated=? WHERE id=?")
            .bind(Utc::now())
            .bind(source_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn list_geosite_categories(&self) -> anyhow::Result<Vec<String>> {
        let rows = sqlx::query("SELECT DISTINCT category FROM geosite_data ORDER BY category ASC")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().map(|r| r.get(0)).collect())
    }

    pub async fn list_geoip_categories(&self) -> anyhow::Result<Vec<String>> {
        let rows = sqlx::query("SELECT DISTINCT category FROM geoip_data ORDER BY category ASC")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().map(|r| r.get(0)).collect())
    }
}
