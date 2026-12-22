use super::*;

#[test]
fn loads_legacy_single_health_check_host() {
    let config: Config = toml::from_str(
        r#"
default_interface = "wg0"
ipv4_subnet = "198.18.0.0/15"
ipv6_subnet = "fd32:bfcc:fba0:1337::/64"

[[interfaces]]
name = "wg0"
fwmark = 1
table_id = 100
health_check_host = "1.1.1.1"

[upstream_resolver]
type = "Quad9Https"
"#,
    )
    .unwrap();

    assert_eq!(config.interfaces[0].health_check_hosts, ["1.1.1.1"]);
    assert_eq!(config.health_check_interval_seconds, 15);
    assert_eq!(config.health_check_timeout_seconds, 12);
    assert_eq!(config.health_check_ping_count, 5);
}

#[test]
fn loads_multiple_health_check_hosts() {
    let config: Config = toml::from_str(
        r#"
default_interface = "wg0"
ipv4_subnet = "198.18.0.0/15"
ipv6_subnet = "fd32:bfcc:fba0:1337::/64"
health_check_interval_seconds = 30
health_check_timeout_seconds = 8
health_check_ping_count = 3

[[interfaces]]
name = "wg0"
fwmark = 1
table_id = 100
health_check_hosts = ["1.1.1.1", "2606:4700:4700::1111"]

[upstream_resolver]
type = "Quad9Https"
"#,
    )
    .unwrap();

    assert_eq!(
        config.interfaces[0].health_check_hosts,
        ["1.1.1.1", "2606:4700:4700::1111"]
    );
    assert_eq!(config.health_check_interval_seconds, 30);
    assert_eq!(config.health_check_timeout_seconds, 8);
    assert_eq!(config.health_check_ping_count, 3);
}

#[test]
fn preserves_empty_optional_interface_fields_after_toml_round_trip() {
    let mut config = Config::default();
    config.interfaces[0].tcp_mss_clamp = None;
    config.interfaces[0].ipv4_snat = None;
    config.interfaces[0].ipv6_snat = None;

    let serialized = toml::to_string_pretty(&config).unwrap();
    let loaded: Config = toml::from_str(&serialized).unwrap();

    assert_eq!(loaded.interfaces[0].tcp_mss_clamp, None);
    assert_eq!(loaded.interfaces[0].ipv4_snat, None);
    assert_eq!(loaded.interfaces[0].ipv6_snat, None);
}

#[test]
fn rejects_broken_routing_and_resolver_settings() {
    let base = Config::default();
    assert!(base.validate().is_ok());
    for config in [
        Config {
            interfaces: vec![],
            ..base.clone()
        },
        Config {
            interfaces: vec![InterfaceConfig::default(); 2],
            ..base.clone()
        },
        Config {
            ipv4_subnet: "198.18.0.0/31".parse().unwrap(),
            ..base.clone()
        },
        Config {
            ipv6_subnet: "fd00::/128".parse().unwrap(),
            ..base.clone()
        },
        Config {
            upstream_resolver: UpstreamResolverConfig::Custom {
                nameservers: vec![],
            },
            ..base.clone()
        },
        Config {
            interfaces: vec![InterfaceConfig {
                ipv6_snat: Some("192.0.2.1".parse().unwrap()),
                ..Default::default()
            }],
            ..base.clone()
        },
        Config {
            interfaces: vec![InterfaceConfig {
                fwmark: 0,
                ..Default::default()
            }],
            ..base.clone()
        },
        Config {
            failover_interfaces: vec!["missing".into()],
            ..base.clone()
        },
    ] {
        assert!(config.validate().is_err(), "{config:?}");
    }
}
