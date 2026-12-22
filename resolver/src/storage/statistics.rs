use super::*;
use sqlx::AssertSqlSafe;

impl SqliteRepository {
    pub async fn revision(&self) -> anyhow::Result<i64> {
        Ok(sqlx::query_scalar("SELECT generation FROM changes")
            .fetch_one(&self.pool)
            .await?)
    }

    pub async fn update_metrics(&self) -> anyhow::Result<()> {
        let domain_rules: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM domain_rules")
            .fetch_one(&self.pool)
            .await?;
        let domain_lists: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM domain_lists")
            .fetch_one(&self.pool)
            .await?;
        let ip_rules: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM ip_rules")
            .fetch_one(&self.pool)
            .await?;
        let ip_lists: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM ip_lists")
            .fetch_one(&self.pool)
            .await?;
        let total_list_ips: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM list_ips")
            .fetch_one(&self.pool)
            .await?;
        let total_list_domains: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM list_domains")
            .fetch_one(&self.pool)
            .await?;
        let geosite_entries: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM geosite_data")
            .fetch_one(&self.pool)
            .await?;
        let geoip_entries: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM geoip_data")
            .fetch_one(&self.pool)
            .await?;

        for (table, metric) in [
            ("list_domains", "list_domain_count"),
            ("list_ips", "list_subnet_count"),
        ] {
            let counts: Vec<(i64, i64)> = sqlx::query_as(AssertSqlSafe(format!(
                "SELECT list_id,count(*) FROM {table} GROUP BY list_id"
            )))
            .fetch_all(&self.pool)
            .await?;
            for (id, count) in counts {
                metrics::gauge!(metric,"list_id"=>id.to_string()).set(count as f64);
            }
        }
        metrics::gauge!("total_domain_rules_count").set(domain_rules.0 as f64);
        metrics::gauge!("total_domain_lists_count").set(domain_lists.0 as f64);
        metrics::gauge!("total_ip_rules_count").set(ip_rules.0 as f64);
        metrics::gauge!("total_ip_lists_count").set(ip_lists.0 as f64);
        metrics::gauge!("total_list_ips_count").set(total_list_ips.0 as f64);
        metrics::gauge!("total_list_domains_count").set(total_list_domains.0 as f64);
        metrics::gauge!("total_geosite_entries_count").set(geosite_entries.0 as f64);
        metrics::gauge!("total_geoip_entries_count").set(geoip_entries.0 as f64);

        Ok(())
    }
}

#[derive(serde::Serialize, utoipa::ToSchema, FromRow)]
pub struct PolicyCounts {
    domain_rules: i64,
    ip_rules: i64,
    domain_lists: i64,
    ip_lists: i64,
    active_leases: i64,
}

impl SqliteRepository {
    pub async fn policy_counts(&self) -> anyhow::Result<PolicyCounts> {
        Ok(sqlx::query_as(
            "SELECT
            (SELECT count(*) FROM domain_rules WHERE enabled) AS domain_rules,
            (SELECT count(*) FROM ip_rules WHERE enabled) AS ip_rules,
            (SELECT count(*) FROM domain_lists) AS domain_lists,
            (SELECT count(*) FROM ip_lists) AS ip_lists,
            (SELECT count(*) FROM leases WHERE expires > unixepoch()) AS active_leases",
        )
        .fetch_one(&self.pool)
        .await?)
    }
}
