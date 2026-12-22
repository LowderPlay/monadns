use super::*;
#[async_trait]
impl DomainMatcher for SqliteRepository {
    async fn preview_domain(&self, domain: &str) -> anyhow::Result<Option<Intercept>> {
        self.match_domain(domain, false).await
    }

    async fn should_intercept(&self, domain: &str) -> anyhow::Result<Option<Intercept>> {
        self.match_domain(domain, true).await
    }
}

impl SqliteRepository {
    pub async fn match_domain(
        &self,
        domain: &str,
        record_hit: bool,
    ) -> anyhow::Result<Option<Intercept>> {
        let domain = domain.trim_end_matches('.').to_ascii_lowercase();
        let check_domains: Vec<_> = suffixes(&domain).collect();

        // Explicit rules take precedence over lists. Prefer the longest matching suffix.
        let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
            "SELECT rowid AS id, domain, include_subdomains, interface
             FROM domain_rules
             WHERE enabled AND domain IN (",
        );
        let mut separated = qb.separated(", ");
        for &suffix in &check_domains {
            separated.push_bind(suffix);
        }
        separated.push_unseparated(") ORDER BY length(domain) DESC");

        {
            let rows = qb.build().fetch_all(&self.pool).await?;
            for row in rows {
                let rule_id: i64 = row.get(0);
                let rule_domain: String = row.get(1);
                let include_subdomains: bool = row.get(2);
                let interface: Option<String> = row.get(3);
                if MatchMode::rule(include_subdomains).matches(&domain, &rule_domain) {
                    let interface = interface.unwrap_or_else(|| "default".to_string());
                    if record_hit {
                        metrics::counter!("domain_hits",
                        "subdomain" => (rule_domain != domain).to_string(),
                        "domain" => rule_domain.clone(),
                        "interface" => interface.to_string())
                        .increment(1);
                    }
                    return Ok(Some(Intercept {
                        pattern: rule_domain,
                        interface,
                        policy_id: PolicyId::DomainRule(rule_id),
                    }));
                }
            }
        }
        // Ordinary lists and GeoSite categories compete in the same priority order.
        let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
            "SELECT list_id, domain, include_subdomains, interface, priority, hit_type, category FROM (
                SELECT
                    list_domains.list_id,
                    list_domains.domain,
                    domain_lists.include_subdomains,
                    domain_lists.interface,
                    domain_lists.priority,
                    -1 as hit_type,
                    '' as category,
                    domain_lists.id as sorting_id
                FROM list_domains
                JOIN domain_lists ON list_domains.list_id = domain_lists.id
                WHERE list_domains.domain IN ("
        );
        let mut separated = qb.separated(", ");
        for &suffix in &check_domains {
            separated.push_bind(suffix);
        }
        separated.push_unseparated(
            ")
                UNION ALL
                SELECT
                    domain_lists.id as list_id,
                    geosite_data.domain,
                    1 as include_subdomains,
                    domain_lists.interface,
                    domain_lists.priority,
                    geosite_data.type as hit_type,
                    geosite_data.category,
                    domain_lists.id as sorting_id
                FROM geosite_data
                JOIN domain_lists ON domain_lists.url = 'geosite://' || geosite_data.category COLLATE NOCASE
                WHERE geosite_data.domain IN (",
        );
        let mut separated = qb.separated(", ");
        for &suffix in &check_domains {
            separated.push_bind(suffix);
        }
        separated
            .push_unseparated(") OR (geosite_data.type=0 AND geosite_data.domain<>'' AND instr(");
        qb.push_bind(&domain);
        qb.push(
            ",geosite_data.domain)>0)
            ) ORDER BY priority DESC, length(domain) DESC, sorting_id ASC",
        );

        {
            let rows = qb.build().fetch_all(&self.pool).await?;
            for row in rows {
                let list_id: i64 = row.get(0);
                let hit_domain: String = row.get(1);
                let include_subdomains: bool = row.get(2);
                let interface: Option<String> = row.get(3);
                let _priority: i64 = row.get(4);
                let hit_type: i32 = row.get(5);
                let category: String = row.get(6);

                let mode = match hit_type {
                    -1 => MatchMode::rule(include_subdomains),
                    0 => MatchMode::Substring,
                    2 => MatchMode::Suffix,
                    3 => MatchMode::Exact,
                    _ => continue, // Unsupported GeoSite match type, including regex.
                };

                if mode.matches(&domain, &hit_domain) {
                    let interface = interface.unwrap_or_else(|| "default".to_string());
                    if record_hit && hit_type == -1 {
                        metrics::counter!("list_hits",
                            "list_id" => list_id.to_string(),
                            "subdomain" => (hit_domain != domain).to_string(),
                            "interface" => interface.to_string())
                        .increment(1);
                    } else if record_hit {
                        metrics::counter!("geosite_hits",
                            "list_id" => list_id.to_string(),
                            "category" => category,
                            "interface" => interface.to_string())
                        .increment(1);
                    }
                    return Ok(Some(Intercept {
                        pattern: hit_domain,
                        interface,
                        policy_id: PolicyId::DomainList(list_id),
                    }));
                }
            }
        }
        Ok(None)
    }
}

impl SqliteRepository {
    pub async fn match_ip(&self, address: std::net::IpAddr) -> anyhow::Result<Option<Intercept>> {
        // Use the same canonical networks and precedence as the nftables interval sweep.
        let winner = self
            .get_all_subnets()
            .await?
            .into_iter()
            .filter_map(|policy| {
                let net = policy.subnet.parse::<ipnet::IpNet>().ok()?;
                net.contains(&address).then_some((policy, net.prefix_len()))
            })
            .max_by_key(|(policy, prefix)| (policy.priority, *prefix));
        Ok(winner.map(|(policy, _)| Intercept {
            pattern: policy.subnet,
            interface: policy.interface.unwrap_or_else(|| "default".into()),
            policy_id: policy.id,
        }))
    }

    pub async fn policy_source(&self, policy: PolicyId) -> anyhow::Result<Option<String>> {
        let sql = match policy {
            PolicyId::DomainList(_) => "SELECT url FROM domain_lists WHERE id=?",
            PolicyId::IpList(_) => "SELECT url FROM ip_lists WHERE id=?",
            _ => return Ok(None),
        };
        Ok(sqlx::query_scalar(sql)
            .bind(policy.raw_id())
            .fetch_optional(&self.pool)
            .await?)
    }
}
