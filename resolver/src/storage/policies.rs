use super::*;

pub struct PendingPolicy {
    tx: sqlx::Transaction<'static, sqlx::Sqlite>,
    pub id: PolicyId,
    pub needs_sync: bool,
}

impl PendingPolicy {
    pub async fn commit(self) -> anyhow::Result<()> {
        self.tx.commit().await?;
        Ok(())
    }
}

impl SqliteRepository {
    pub async fn stage_policy(&self, policy: Policy) -> anyhow::Result<PendingPolicy> {
        let mut tx = self.pool.begin().await?;
        let (id, needs_sync) = match policy {
            Policy::DomainRule(rule) => {
                let id = self
                    .add_rule(
                        &mut tx,
                        &rule.domain,
                        rule.include_subdomains,
                        rule.interface,
                        rule.enabled,
                    )
                    .await?;
                (PolicyId::DomainRule(id), false)
            }
            Policy::IpRule(rule) => {
                let id = self
                    .add_ip_rule(&mut tx, &rule.subnet, rule.interface, rule.enabled)
                    .await?;
                (PolicyId::IpRule(id), false)
            }
            Policy::DomainList(list) => {
                let (id, changed) = self.save_list(&mut tx, list).await?;
                (PolicyId::DomainList(id), changed)
            }
            Policy::IpList(list) => {
                let (id, changed) = self.save_list(&mut tx, list).await?;
                (PolicyId::IpList(id), changed)
            }
        };
        Ok(PendingPolicy { tx, id, needs_sync })
    }
}
impl SqliteRepository {
    pub async fn referenced_interfaces(&self) -> anyhow::Result<Vec<Option<String>>> {
        let referenced: Vec<Option<String>> = sqlx::query_scalar(
            "SELECT interface FROM domain_rules
 UNION SELECT interface FROM domain_lists
 UNION SELECT interface FROM ip_rules
 UNION SELECT interface FROM ip_lists",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(referenced)
    }

    pub async fn active_policy_keys(&self) -> anyhow::Result<std::collections::HashSet<u32>> {
        use std::collections::HashSet;
        sqlx::query("DELETE FROM leases WHERE expires<=unixepoch()")
            .execute(&self.pool)
            .await?;
        let active: HashSet<u32> = sqlx::query_scalar(
            "SELECT id+(1<<24) FROM domain_rules
 UNION ALL SELECT id+(2<<24) FROM domain_lists
 UNION ALL SELECT id+(3<<24) FROM ip_rules
 UNION ALL SELECT id+(4<<24) FROM ip_lists
 UNION ALL SELECT DISTINCT policy FROM leases",
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .collect();
        Ok(active)
    }
}
