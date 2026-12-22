use super::*;
use crate::{fake_ip::LeaseStore, route_controller::Mapping};
use std::net::IpAddr;

#[async_trait]
impl LeaseStore for SqliteRepository {
    async fn active_leases(&self) -> anyhow::Result<Vec<(Mapping, i64)>> {
        sqlx::query("DELETE FROM leases WHERE expires<=?")
            .bind(Utc::now().timestamp())
            .execute(&self.pool)
            .await?;
        let rows: Vec<(String, String, u32, u32, i64)> =
            sqlx::query_as("SELECT fake,real,policy,mark,expires FROM leases")
                .fetch_all(&self.pool)
                .await?;
        let mut entries = Vec::new();
        for (fake, real, key, mark, until) in rows {
            let fake: IpAddr = fake.parse()?;

            let mapping = Mapping {
                fake,
                real: real.parse()?,
                policy: PolicyId::from_key(key)?,
                mark,
                replace: false,
            };
            entries.push((mapping, until));
        }
        Ok(entries)
    }

    async fn persist(&self, entries: &[Mapping], until: i64) -> anyhow::Result<()> {
        let mut tx = self.pool.begin().await?;
        for m in entries {
            sqlx::query("INSERT OR REPLACE INTO leases VALUES(?,?,?,?,?)")
                .bind(m.fake.to_string())
                .bind(m.real.to_string())
                .bind(m.policy.nft_key()?)
                .bind(m.mark)
                .bind(until)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
