use super::*;

impl SqliteRepository {
    pub async fn get_all_subnets(&self) -> anyhow::Result<Vec<SubnetPolicy>> {
        let mut subnets = Vec::new();
        let mut seen = std::collections::HashSet::new();

        // Process explicit rules first so a list cannot replace the same network.
        let rules = self.list_ip_rules().await?;
        for rule in rules.into_iter().filter(|r| r.enabled != Some(false)) {
            let Ok(subnet) = subnet_name(&rule.subnet) else {
                continue;
            };
            if seen.insert(subnet.clone()) {
                let id = rule
                    .id
                    .ok_or_else(|| anyhow::anyhow!("IP rule {} is missing an id", rule.subnet))?;
                subnets.push(SubnetPolicy {
                    subnet,
                    interface: rule.interface,
                    priority: SubnetPolicy::RULE_PRIORITY,
                    id: PolicyId::IpRule(id),
                });
            }
        }

        // 2. IP Lists and GeoIP (Combined and ordered by priority)
        let rows = sqlx::query(
            "SELECT subnet, interface, priority, id FROM (
                SELECT list_ips.subnet, ip_lists.interface, ip_lists.priority, ip_lists.id
                FROM list_ips
                JOIN ip_lists ON list_ips.list_id = ip_lists.id

                UNION ALL

                SELECT geoip_data.subnet, ip_lists.interface, ip_lists.priority, ip_lists.id
                FROM geoip_data
                JOIN ip_lists ON ip_lists.url = 'geoip://' || geoip_data.category COLLATE NOCASE
            )
            ORDER BY priority DESC, id ASC",
        )
        .fetch_all(&self.pool)
        .await?;

        for row in rows {
            let Ok(subnet) = subnet_name(row.get::<&str, _>(0)) else {
                continue;
            };
            let interface: Option<String> = row.get(1);
            let priority: i64 = row.get(2);
            let list_id: i64 = row.get(3);
            if seen.insert(subnet.clone()) {
                subnets.push(SubnetPolicy {
                    subnet,
                    interface,
                    priority,
                    id: PolicyId::IpList(list_id),
                });
            }
        }

        Ok(subnets)
    }

    pub async fn get_all_domains(&self) -> anyhow::Result<Vec<String>> {
        let mut domains = Vec::new();
        let mut seen = std::collections::HashSet::new();

        let rules = self.list_rules().await?;
        for rule in rules.into_iter().filter(|r| r.enabled != Some(false)) {
            if seen.insert(rule.domain.clone()) {
                domains.push(rule.domain);
            }
        }

        let rows = sqlx::query(
            "SELECT domain FROM (
                SELECT list_domains.domain, domain_lists.priority, domain_lists.id
                FROM list_domains
                JOIN domain_lists ON list_domains.list_id = domain_lists.id

                UNION ALL

                SELECT geosite_data.domain, domain_lists.priority, domain_lists.id
                FROM geosite_data
                JOIN domain_lists ON domain_lists.url = 'geosite://' || geosite_data.category COLLATE NOCASE
                WHERE geosite_data.type IN (2, 3)
            )
            ORDER BY priority DESC, id ASC",
        )
        .fetch_all(&self.pool)
        .await?;

        for row in rows {
            let domain: String = row.get(0);
            if seen.insert(domain.clone()) {
                domains.push(domain);
            }
        }

        Ok(domains)
    }
}
