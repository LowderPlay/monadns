mod file;
mod upstream;
pub use upstream::*;
#[cfg(test)]
mod tests;
use hickory_proto::http::DEFAULT_DNS_QUERY_PATH;
use hickory_resolver::config::{NameServerConfig, ProtocolConfig, ResolverConfig, ResolverOpts};
use ipnet::{Ipv4Net, Ipv6Net};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;

fn deserialize_health_check_hosts<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Hosts {
        One(String),
        Many(Vec<String>),
    }

    match Hosts::deserialize(deserializer)? {
        Hosts::One(host) => Ok(vec![host]),
        Hosts::Many(hosts) => Ok(hosts),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum FailoverMode {
    #[default]
    Global,
    Disabled,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct InterfaceConfig {
    pub name: String,
    pub fwmark: u32,
    pub table_id: u8,
    pub tcp_mss_clamp: Option<u32>,
    #[schema(value_type = Option<String>)]
    pub ipv4_snat: Option<IpAddr>,
    #[schema(value_type = Option<String>)]
    pub ipv6_snat: Option<IpAddr>,
    pub health_check_enabled: bool,
    pub health_check_any_host: bool,
    #[serde(
        alias = "health_check_host",
        deserialize_with = "deserialize_health_check_hosts"
    )]
    pub health_check_hosts: Vec<String>,
    pub health_check_latency_threshold_ms: f64,
    pub health_check_packet_loss_threshold_percent: f64,
    pub failover_mode: FailoverMode,
    pub failover_interfaces: Vec<String>,
}

impl Default for InterfaceConfig {
    fn default() -> Self {
        Self {
            name: "wg0".to_string(),
            fwmark: 1,
            table_id: 100,
            tcp_mss_clamp: None,
            ipv4_snat: None,
            ipv6_snat: None,
            health_check_enabled: true,
            health_check_any_host: false,
            health_check_hosts: vec!["1.1.1.1".to_string(), "2606:4700:4700::1111".to_string()],
            health_check_latency_threshold_ms: 500.0,
            health_check_packet_loss_threshold_percent: 50.0,
            failover_mode: FailoverMode::Global,
            failover_interfaces: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct Config {
    pub interfaces: Vec<InterfaceConfig>,
    pub default_interface: String,
    #[schema(value_type = String)]
    pub ipv4_subnet: Ipv4Net,
    #[schema(value_type = String)]
    pub ipv6_subnet: Ipv6Net,
    pub dns_routing_mode: DnsRoutingMode,
    pub upstream_resolver: UpstreamResolverConfig,
    pub export_enabled: bool,
    pub health_check_interval_seconds: u64,
    pub health_check_timeout_seconds: u64,
    pub health_check_ping_count: u32,
    pub failover_recovery_delay_seconds: u64,
    pub failover_interfaces: Vec<String>,

    // Backwards compatibility fields
    #[serde(skip_serializing, default)]
    pub table_id: Option<u8>,
    #[serde(skip_serializing, default)]
    pub iface: Option<String>,
    #[serde(skip_serializing, default)]
    pub tcp_mss_clamp: Option<u32>,
    #[serde(skip_serializing, default)]
    pub ipv4_snat: Option<IpAddr>,
    #[serde(skip_serializing, default)]
    pub ipv6_snat: Option<IpAddr>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interfaces: vec![InterfaceConfig {
                tcp_mss_clamp: Some(1280),
                ipv4_snat: None,
                ..InterfaceConfig::default()
            }],
            default_interface: "wg0".to_string(),
            ipv4_subnet: Ipv4Net::from_str("198.18.0.0/15").unwrap(),
            ipv6_subnet: Ipv6Net::from_str("fd32:bfcc:fba0:1337::/64").unwrap(),
            dns_routing_mode: DnsRoutingMode::System,
            upstream_resolver: UpstreamResolverConfig::Quad9Https,
            export_enabled: false,
            health_check_interval_seconds: 15,
            health_check_timeout_seconds: 12,
            health_check_ping_count: 5,
            failover_recovery_delay_seconds: 60,
            failover_interfaces: vec!["wg0".to_string()],
            table_id: None,
            iface: None,
            tcp_mss_clamp: None,
            ipv4_snat: None,
            ipv6_snat: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default, utoipa::ToSchema)]
pub struct PatchConfig {
    pub interfaces: Option<Vec<InterfaceConfig>>,
    pub default_interface: Option<String>,
    #[schema(value_type = Option<String>)]
    pub ipv4_subnet: Option<Ipv4Net>,
    #[schema(value_type = Option<String>)]
    pub ipv6_subnet: Option<Ipv6Net>,
    pub dns_routing_mode: Option<DnsRoutingMode>,
    pub upstream_resolver: Option<UpstreamResolverConfig>,
    pub export_enabled: Option<bool>,
    pub health_check_interval_seconds: Option<u64>,
    pub health_check_timeout_seconds: Option<u64>,
    pub health_check_ping_count: Option<u32>,
    pub failover_recovery_delay_seconds: Option<u64>,
    pub failover_interfaces: Option<Vec<String>>,
}

impl Config {
    pub fn has_interface(&self, name: &str) -> bool {
        name == "default" || self.interfaces.iter().any(|i| i.name == name)
    }

    pub fn health_max_age_ms(&self) -> i64 {
        // Allow two missed checks plus one timeout and scheduling slack.
        (2 * self.health_check_interval_seconds + self.health_check_timeout_seconds + 2) as i64
            * 1000
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        use anyhow::ensure;
        use std::collections::HashSet;
        let names: HashSet<_> = self.interfaces.iter().map(|i| i.name.as_str()).collect();
        ensure!(
            names.len() == self.interfaces.len() && names.contains(self.default_interface.as_str()),
            "Provide unique interfaces and a valid default"
        );
        let mut marks = HashSet::new();
        for i in &self.interfaces {
            ensure!(
                !i.name.is_empty()
                    && i.name.len() <= 15
                    && !matches!(i.name.as_str(), "default" | "." | "..")
                    && i.name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)),
                "Invalid interface name {}",
                i.name
            );
            ensure!(
                i.fwmark != 0 && marks.insert(i.fwmark) && i.table_id != 0,
                "Invalid or duplicate mark or zero table for {}",
                i.name
            );
            ensure!(
                i.tcp_mss_clamp.is_none_or(|v| (1..=65535).contains(&v))
                    && i.ipv4_snat.is_none_or(|ip| ip.is_ipv4())
                    && i.ipv6_snat.is_none_or(|ip| ip.is_ipv6()),
                "Invalid MSS or SNAT family for {}",
                i.name
            );
            ensure!(
                i.health_check_latency_threshold_ms.is_finite()
                    && i.health_check_latency_threshold_ms >= 0.
                    && (0.0..=100.).contains(&i.health_check_packet_loss_threshold_percent),
                "Invalid health thresholds"
            );
            ensure!(
                (!i.health_check_enabled || !i.health_check_hosts.is_empty())
                    && i.health_check_hosts.iter().all(|h| !h.is_empty()
                        && !h.starts_with('-')
                        && !h.contains(char::is_whitespace))
                    && i.health_check_hosts.iter().collect::<HashSet<_>>().len()
                        == i.health_check_hosts.len(),
                "Invalid or duplicate probe host"
            );
            ensure!(
                i.failover_interfaces
                    .iter()
                    .all(|n| names.contains(n.as_str())),
                "Unknown fallback interface"
            );
        }
        ensure!(
            self.failover_interfaces
                .iter()
                .all(|n| names.contains(n.as_str())),
            "Unknown global fallback"
        );
        ensure!(
            (1..=86400).contains(&self.health_check_interval_seconds)
                && (1..=86400).contains(&self.health_check_timeout_seconds)
                && (1..=65535).contains(&self.health_check_ping_count)
                && self.failover_recovery_delay_seconds <= i64::MAX as u64 / 1000,
            "Invalid health timing"
        );
        ensure!(
            self.ipv4_subnet.prefix_len() <= 30 && self.ipv6_subnet.prefix_len() <= 127,
            "Fake address pool has no usable hosts"
        );
        if let UpstreamResolverConfig::Custom { nameservers } = &self.upstream_resolver {
            ensure!(!nameservers.is_empty(), "No upstream nameservers");
            for ns in nameservers {
                ensure!(
                    ns.addr.parse::<IpAddr>().is_ok()
                        || ns.addr.parse::<SocketAddr>().is_ok_and(|s| s.port() != 0),
                    "Invalid nameserver address"
                );
                if ns.protocol != ResolverProtocol::Plain {
                    ensure!(
                        ns.tls_dns_name.as_ref().is_some_and(|n| !n.is_empty()
                            && n != "."
                            && hickory_proto::rr::Name::from_ascii(n).is_ok()),
                        "Invalid TLS hostname"
                    );
                }
            }
        }
        Ok(())
    }

    pub fn patch(&self, patch: PatchConfig) -> Self {
        Self {
            interfaces: patch.interfaces.unwrap_or_else(|| self.interfaces.clone()),
            default_interface: patch
                .default_interface
                .unwrap_or_else(|| self.default_interface.clone()),
            ipv4_subnet: patch.ipv4_subnet.unwrap_or(self.ipv4_subnet),
            ipv6_subnet: patch.ipv6_subnet.unwrap_or(self.ipv6_subnet),
            dns_routing_mode: patch.dns_routing_mode.unwrap_or(self.dns_routing_mode),
            upstream_resolver: patch
                .upstream_resolver
                .unwrap_or_else(|| self.upstream_resolver.clone()),
            export_enabled: patch.export_enabled.unwrap_or(self.export_enabled),
            health_check_interval_seconds: patch
                .health_check_interval_seconds
                .unwrap_or(self.health_check_interval_seconds),
            health_check_timeout_seconds: patch
                .health_check_timeout_seconds
                .unwrap_or(self.health_check_timeout_seconds),
            health_check_ping_count: patch
                .health_check_ping_count
                .unwrap_or(self.health_check_ping_count),
            failover_recovery_delay_seconds: patch
                .failover_recovery_delay_seconds
                .unwrap_or(self.failover_recovery_delay_seconds),
            failover_interfaces: patch
                .failover_interfaces
                .unwrap_or_else(|| self.failover_interfaces.clone()),
            table_id: None,
            iface: None,
            tcp_mss_clamp: None,
            ipv4_snat: None,
            ipv6_snat: None,
        }
    }

    pub fn resolve_interface(&self, interface_name: Option<&str>) -> &InterfaceConfig {
        let name = match interface_name {
            Some("default") | None => &self.default_interface,
            Some(name) => name,
        };

        self.interfaces
            .iter()
            .find(|i| i.name == *name)
            .or_else(|| {
                self.interfaces
                    .iter()
                    .find(|i| i.name == self.default_interface)
            })
            .unwrap_or_else(|| {
                if !self.interfaces.is_empty() {
                    &self.interfaces[0]
                } else {
                    panic!("No interfaces configured")
                }
            })
    }
}

#[cfg(test)]
mod routing_tests {
    use super::*;

    #[test]
    fn legacy_config_and_partial_updates_preserve_dns_routing() {
        let legacy: Config = toml::from_str("default_interface = 'wg0'").unwrap();
        assert_eq!(legacy.dns_routing_mode, DnsRoutingMode::System);
        let patch = serde_json::from_str(r#"{"dns_routing_mode":"follow_policy"}"#).unwrap();
        let updated = legacy.patch(patch).patch(PatchConfig::default());
        let saved = toml::to_string(&updated).unwrap();
        let restored: Config = toml::from_str(&saved).unwrap();
        assert_eq!(restored.dns_routing_mode, DnsRoutingMode::FollowPolicy);
    }
}
