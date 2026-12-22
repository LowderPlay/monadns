use crate::config::{Config, FailoverMode, InterfaceConfig};
use crate::health_check::InterfaceHealthRegistry;

pub fn dns_egress(
    config: &Config,
    matched: Option<&InterfaceConfig>,
    health: &InterfaceHealthRegistry,
) -> Option<InterfaceConfig> {
    use crate::config::DnsRoutingMode::*;
    match config.dns_routing_mode {
        System => None,
        FollowPolicyOrSystem => matched.cloned(),
        FollowPolicy if matched.is_some() => matched.cloned(),
        FollowPolicy | DefaultInterface => Some(resolve_effective_interface(config, None, health)),
    }
}

pub fn resolve_effective_interface(
    config: &Config,
    interface_name: Option<&str>,
    health_status: &InterfaceHealthRegistry,
) -> InterfaceConfig {
    resolve_effective_interface_at(
        config,
        interface_name,
        health_status,
        chrono::Utc::now().timestamp_millis(),
    )
}

fn resolve_effective_interface_at(
    config: &Config,
    interface_name: Option<&str>,
    health_status: &InterfaceHealthRegistry,
    now_ms: i64,
) -> InterfaceConfig {
    let desired = config.resolve_interface(interface_name);
    if is_interface_eligible(config, &desired.name, health_status, now_ms)
        || matches!(desired.failover_mode, FailoverMode::Disabled)
    {
        return desired.clone();
    }

    let failover_interfaces = match desired.failover_mode {
        FailoverMode::Global => &config.failover_interfaces,
        FailoverMode::Custom => &desired.failover_interfaces,
        FailoverMode::Disabled => unreachable!(),
    };

    let candidates = if failover_interfaces.is_empty()
        && matches!(desired.failover_mode, FailoverMode::Global)
    {
        config
            .interfaces
            .iter()
            .map(|interface| interface.name.as_str())
            .collect::<Vec<_>>()
    } else {
        failover_interfaces
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
    };

    candidates
        .into_iter()
        .filter_map(|name| {
            config
                .interfaces
                .iter()
                .find(|interface| interface.name == name)
        })
        .find(|interface| is_interface_eligible(config, &interface.name, health_status, now_ms))
        .cloned()
        .unwrap_or_else(|| desired.clone())
}

fn is_interface_eligible(
    config: &Config,
    interface_name: &str,
    health_status: &InterfaceHealthRegistry,
    now_ms: i64,
) -> bool {
    let Some(interface) = config.interfaces.iter().find(|i| i.name == interface_name) else {
        return false;
    };
    if !interface.health_check_enabled {
        return true;
    }
    let max_age = config.health_max_age_ms();
    let eligible = |host: &String| {
        health_status
            .get(&(interface.name.clone(), host.clone()))
            .is_some_and(|status| {
                status.enabled
                    && status.healthy
                    && now_ms.saturating_sub(status.updated_at_ms) <= max_age
                    && (status.last_unhealthy_at_ms.is_none()
                        || status.healthy_since_ms.is_some_and(|since| {
                            now_ms.saturating_sub(since)
                                >= config.failover_recovery_delay_seconds as i64 * 1000
                        }))
            })
    };
    if interface.health_check_any_host {
        interface.health_check_hosts.iter().any(eligible)
    } else {
        interface.health_check_hosts.iter().all(eligible)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FailoverMode;
    use crate::health_check::InterfaceHealthStatus;
    use std::sync::Arc;

    fn config() -> Config {
        Config {
            interfaces: vec![
                InterfaceConfig {
                    name: "warp1".to_string(),
                    fwmark: 1,
                    health_check_hosts: vec!["1.1.1.1".to_string()],
                    ..InterfaceConfig::default()
                },
                InterfaceConfig {
                    name: "warp0".to_string(),
                    fwmark: 2,
                    health_check_hosts: vec!["1.1.1.1".to_string()],
                    ..InterfaceConfig::default()
                },
                InterfaceConfig {
                    name: "eth0".to_string(),
                    fwmark: 3,
                    health_check_hosts: vec!["1.1.1.1".to_string()],
                    ..InterfaceConfig::default()
                },
            ],
            default_interface: "warp0".to_string(),
            failover_recovery_delay_seconds: 60,
            failover_interfaces: vec!["warp1".to_string(), "warp0".to_string(), "eth0".to_string()],
            ..Config::default()
        }
    }

    fn registry_with(statuses: &[(&str, bool)]) -> InterfaceHealthRegistry {
        let registry = Arc::new(dashmap::DashMap::new());
        for (interface, healthy) in statuses {
            registry.insert(
                ((*interface).to_string(), "1.1.1.1".to_string()),
                InterfaceHealthStatus {
                    interface: (*interface).to_string(),
                    host: "1.1.1.1".to_string(),
                    enabled: true,
                    healthy: *healthy,
                    latency_ms: Some(10.0),
                    packet_loss_percent: if *healthy { 0.0 } else { 100.0 },
                    healthy_since_ms: if *healthy { Some(1) } else { None },
                    last_unhealthy_at_ms: if *healthy { None } else { Some(1) },
                    updated_at_ms: chrono::Utc::now().timestamp_millis(),
                    error: None,
                },
            );
        }
        registry
    }

    #[test]
    fn dns_modes_use_the_effective_default_or_policy() {
        use crate::config::DnsRoutingMode;
        let mut config = config();
        let health = registry_with(&[("warp1", true), ("warp0", false), ("eth0", true)]);
        let matched = resolve_effective_interface(&config, Some("eth0"), &health);
        assert!(dns_egress(&config, Some(&matched), &health).is_none());
        config.dns_routing_mode = DnsRoutingMode::DefaultInterface;
        assert_eq!(
            dns_egress(&config, Some(&matched), &health).unwrap().name,
            "warp1"
        );
        config.dns_routing_mode = DnsRoutingMode::FollowPolicy;
        assert_eq!(dns_egress(&config, None, &health).unwrap().name, "warp1");
        assert_eq!(
            dns_egress(&config, Some(&matched), &health),
            Some(matched.clone())
        );
        config.dns_routing_mode = DnsRoutingMode::FollowPolicyOrSystem;
        assert!(dns_egress(&config, None, &health).is_none());
        assert_eq!(dns_egress(&config, Some(&matched), &health), Some(matched));
        let default = resolve_effective_interface(&config, Some("default"), &health);
        assert_eq!(
            dns_egress(&config, Some(&default), &health).unwrap().name,
            "warp1"
        );
    }

    #[test]
    fn global_failover_uses_preference_order() {
        let config = config();
        let registry = registry_with(&[("warp1", true), ("warp0", false), ("eth0", true)]);

        let effective = resolve_effective_interface(&config, Some("warp0"), &registry);

        assert_eq!(effective.name, "warp1");
        assert_eq!(effective.fwmark, 1);
    }

    #[test]
    fn custom_failover_overrides_global_order() {
        let mut config = config();
        config.interfaces[1].failover_mode = FailoverMode::Custom;
        config.interfaces[1].failover_interfaces = vec!["eth0".to_string()];
        let registry = registry_with(&[("warp1", true), ("warp0", false), ("eth0", true)]);

        let effective = resolve_effective_interface(&config, Some("warp0"), &registry);

        assert_eq!(effective.name, "eth0");
        assert_eq!(effective.fwmark, 3);
    }

    #[test]
    fn disabled_failover_keeps_unhealthy_selected_interface() {
        let mut config = config();
        config.interfaces[1].failover_mode = FailoverMode::Disabled;
        let registry = registry_with(&[("warp1", true), ("warp0", false), ("eth0", true)]);

        let effective = resolve_effective_interface(&config, Some("warp0"), &registry);

        assert_eq!(effective.name, "warp0");
        assert_eq!(effective.fwmark, 2);
    }

    #[test]
    fn recovered_interface_waits_for_recovery_delay() {
        let config = config();
        let registry = Arc::new(dashmap::DashMap::new());
        registry.insert(
            ("warp1".to_string(), "1.1.1.1".to_string()),
            InterfaceHealthStatus {
                interface: "warp1".to_string(),
                host: "1.1.1.1".to_string(),
                enabled: true,
                healthy: true,
                latency_ms: Some(10.0),
                packet_loss_percent: 0.0,
                healthy_since_ms: Some(1_000),
                last_unhealthy_at_ms: None,
                updated_at_ms: 61_000,
                error: None,
            },
        );
        registry.insert(
            ("warp0".to_string(), "1.1.1.1".to_string()),
            InterfaceHealthStatus {
                interface: "warp0".to_string(),
                host: "1.1.1.1".to_string(),
                enabled: true,
                healthy: true,
                latency_ms: Some(10.0),
                packet_loss_percent: 0.0,
                healthy_since_ms: Some(30_000),
                last_unhealthy_at_ms: Some(20_000),
                updated_at_ms: 61_000,
                error: None,
            },
        );

        let effective = resolve_effective_interface_at(&config, Some("warp0"), &registry, 61_000);

        assert_eq!(effective.name, "warp1");
    }

    #[test]
    fn recovered_interface_switches_back_after_recovery_delay() {
        let config = config();
        let registry = Arc::new(dashmap::DashMap::new());
        registry.insert(
            ("warp0".to_string(), "1.1.1.1".to_string()),
            InterfaceHealthStatus {
                interface: "warp0".to_string(),
                host: "1.1.1.1".to_string(),
                enabled: true,
                healthy: true,
                latency_ms: Some(10.0),
                packet_loss_percent: 0.0,
                healthy_since_ms: Some(30_000),
                last_unhealthy_at_ms: Some(20_000),
                updated_at_ms: 91_000,
                error: None,
            },
        );

        let effective = resolve_effective_interface_at(&config, Some("warp0"), &registry, 91_000);

        assert_eq!(effective.name, "warp0");
    }

    #[test]
    fn custom_empty_and_expired_probes_do_not_select_an_unwanted_backup() {
        let mut config = config();
        let registry = registry_with(&[("warp0", false), ("warp1", true)]);
        config.interfaces[1].failover_mode = FailoverMode::Custom;
        assert_eq!(
            resolve_effective_interface(&config, None, &registry).name,
            "warp0"
        );
        config.interfaces[1].failover_mode = FailoverMode::Global;
        assert_eq!(
            resolve_effective_interface_at(
                &config,
                None,
                &registry,
                chrono::Utc::now().timestamp_millis() + 90000
            )
            .name,
            "warp0"
        );
        config.interfaces[0].health_check_hosts.push("::1".into());
        assert_eq!(
            resolve_effective_interface(&config, None, &registry).name,
            "warp0"
        );
        config.interfaces[0].health_check_any_host = true;
        assert_eq!(
            resolve_effective_interface(&config, None, &registry).name,
            "warp1"
        );
    }
}
