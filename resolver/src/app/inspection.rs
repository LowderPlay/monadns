use super::*;
use crate::{domain::domain_name, handler::activity::Traffic, storage::PolicyCounts};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct Dashboard {
    traffic: Traffic,
    policies: PolicyCounts,
    default_interface: String,
    effective_interface: String,
    default_dns_egress: String,
    interfaces: Vec<InterfaceSummary>,
}

#[derive(Serialize, ToSchema)]
struct InterfaceSummary {
    name: String,
    enabled: bool,
    any_host: bool,
    hosts: Vec<String>,
    probes: Vec<InterfaceHealthStatus>,
}

#[derive(Serialize, ToSchema)]
pub struct Decision {
    policy: String,
    pattern: String,
    source: Option<String>,
    configured: String,
    preferred: String,
    effective: String,
    dns_egress: Option<String>,
    fwmark: u32,
    table_id: u8,
}

impl App {
    fn dns_egress(
        &self,
        config: &Config,
        matched: Option<&crate::config::InterfaceConfig>,
    ) -> String {
        failover::dns_egress(config, matched, &self.health_status)
            .map_or_else(|| "system".to_owned(), |iface| iface.name)
    }

    pub async fn dashboard(&self) -> anyhow::Result<Dashboard> {
        let policies = self.repository.policy_counts().await?;
        let config = self.current_config();
        let probes = self.interface_health_statuses();
        let interfaces = config
            .interfaces
            .iter()
            .map(|iface| InterfaceSummary {
                name: iface.name.clone(),
                enabled: iface.health_check_enabled,
                any_host: iface.health_check_any_host,
                hosts: iface.health_check_hosts.clone(),
                probes: probes
                    .iter()
                    .filter(|s| s.interface == iface.name)
                    .cloned()
                    .collect(),
            })
            .collect();
        Ok(Dashboard {
            traffic: self.handler.activity.snapshot(),
            policies,
            default_interface: config.default_interface.clone(),
            effective_interface: self.effective_interface(None).name,
            default_dns_egress: self.dns_egress(&config, None),
            interfaces,
        })
    }

    pub async fn test_rule(&self, value: &str) -> anyhow::Result<Option<Decision>> {
        let value = value.trim();
        let ip = value.parse::<std::net::IpAddr>();
        let hit = match ip {
            Ok(ip) => self.repository.match_ip(ip).await?,
            Err(_) => {
                self.repository
                    .match_domain(&domain_name(value)?, false)
                    .await?
            }
        };
        let Some(hit) = hit else { return Ok(None) };
        let config = self.current_config();
        let preferred = config.resolve_interface(Some(&hit.interface));
        let effective = failover::resolve_effective_interface(
            &config,
            Some(&hit.interface),
            &self.health_status,
        );
        Ok(Some(Decision {
            policy: hit.policy_id.to_string(),
            pattern: hit.pattern,
            source: self.repository.policy_source(hit.policy_id).await?,
            configured: hit.interface,
            preferred: preferred.name.clone(),
            dns_egress: ip
                .is_err()
                .then(|| self.dns_egress(&config, Some(&effective))),
            effective: effective.name,
            fwmark: effective.fwmark,
            table_id: effective.table_id,
        }))
    }
}
