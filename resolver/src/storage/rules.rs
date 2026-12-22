use super::*;

impl SqliteRepository {
    pub async fn add_rule(
        &self,
        tx: &mut sqlx::SqliteConnection,
        domain: &str,
        include_subdomains: bool,
        interface: Option<String>,
        enabled: Option<bool>,
    ) -> anyhow::Result<i64> {
        let domain = domain_name(domain)?;
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO domain_rules (domain, include_subdomains, interface, enabled) VALUES (?, ?, ?, coalesce(?, 1))
             ON CONFLICT(domain) DO UPDATE SET
                include_subdomains = excluded.include_subdomains,
                interface = excluded.interface, enabled = coalesce(?, enabled) RETURNING id",
        )
        .bind(domain)
        .bind(include_subdomains)
        .bind(interface).bind(enabled).bind(enabled)
        .fetch_one(&mut *tx)
        .await?;
        Ok(id)
    }

    pub async fn remove_rule(&self, domain: &str) -> anyhow::Result<()> {
        let domain = domain.trim().trim_end_matches('.');
        let result = sqlx::query("DELETE FROM domain_rules WHERE domain = ?")
            .bind(domain)
            .execute(&self.pool)
            .await?;
        anyhow::ensure!(result.rows_affected() == 1, crate::error::RecordNotFound);
        Ok(())
    }

    pub async fn list_rules(&self) -> anyhow::Result<Vec<DomainRule>> {
        let rules = sqlx::query_as::<_, DomainRule>(
            "SELECT rowid AS id, domain, include_subdomains, interface, enabled FROM domain_rules",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rules)
    }

    pub async fn add_ip_rule(
        &self,
        tx: &mut sqlx::SqliteConnection,
        subnet: &str,
        interface: Option<String>,
        enabled: Option<bool>,
    ) -> anyhow::Result<i64> {
        let subnet = subnet_name(subnet)?;
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO ip_rules (subnet, interface, enabled) VALUES (?, ?, coalesce(?, 1))
             ON CONFLICT(subnet) DO UPDATE SET
                interface = excluded.interface, enabled = coalesce(?, enabled) RETURNING id",
        )
        .bind(subnet)
        .bind(interface)
        .bind(enabled)
        .bind(enabled)
        .fetch_one(&mut *tx)
        .await?;
        Ok(id)
    }

    pub async fn remove_ip_rule(&self, subnet: &str) -> anyhow::Result<()> {
        let original = subnet;
        let subnet = subnet_name(subnet).unwrap_or_else(|_| original.into());
        let result = sqlx::query("DELETE FROM ip_rules WHERE subnet = CASE WHEN EXISTS(SELECT 1 FROM ip_rules WHERE subnet=?) THEN ? ELSE ? END").bind(original).bind(original).bind(subnet)
            .execute(&self.pool)
            .await?;
        anyhow::ensure!(result.rows_affected() == 1, crate::error::RecordNotFound);
        Ok(())
    }

    pub async fn list_ip_rules(&self) -> anyhow::Result<Vec<IpRule>> {
        let rules = sqlx::query_as::<_, IpRule>(
            "SELECT rowid AS id, subnet, interface, enabled FROM ip_rules",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rules)
    }
}
