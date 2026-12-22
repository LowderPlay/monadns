use super::*;

/// Selects the network path to the configured upstream nameservers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DnsRoutingMode {
    #[default]
    System,
    DefaultInterface,
    FollowPolicy,
    FollowPolicyOrSystem,
}

impl DnsRoutingMode {
    pub fn follows_policy(self) -> bool {
        matches!(self, Self::FollowPolicy | Self::FollowPolicyOrSystem)
    }

    pub fn uses_system_route(self) -> bool {
        matches!(self, Self::System | Self::FollowPolicyOrSystem)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub enum ResolverProtocol {
    Plain,
    Tls,
    Https,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CustomNameserverConfig {
    pub addr: String,
    pub protocol: ResolverProtocol,
    pub tls_dns_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "type")]
#[derive(Default)]
pub enum UpstreamResolverConfig {
    #[default]
    Quad9Https,
    CloudflareHttps,
    GoogleHttps,
    Custom {
        nameservers: Vec<CustomNameserverConfig>,
    },
}

impl UpstreamResolverConfig {
    pub fn to_resolver_parts(&self) -> (ResolverConfig, ResolverOpts) {
        match self {
            UpstreamResolverConfig::Quad9Https => {
                (ResolverConfig::https(&QUAD9), ResolverOpts::default())
            }
            UpstreamResolverConfig::CloudflareHttps => {
                (ResolverConfig::https(&CLOUDFLARE), ResolverOpts::default())
            }
            UpstreamResolverConfig::GoogleHttps => {
                (ResolverConfig::https(&GOOGLE), ResolverOpts::default())
            }
            UpstreamResolverConfig::Custom { nameservers } => {
                let mut config = ResolverConfig::from_parts(None, vec![], vec![]);
                for ns in nameservers {
                    let socket_addr = if let Ok(addr) = SocketAddr::from_str(&ns.addr) {
                        addr
                    } else if let Ok(ip) = IpAddr::from_str(&ns.addr) {
                        let port = match ns.protocol {
                            ResolverProtocol::Plain => 53,
                            ResolverProtocol::Tls => 853,
                            ResolverProtocol::Https => 443,
                        };
                        SocketAddr::new(ip, port)
                    } else {
                        warn!("Invalid nameserver address: {}", ns.addr);
                        continue;
                    };

                    let ip = socket_addr.ip();
                    let tls_name = || ns.tls_dns_name.as_deref().unwrap_or_default().into();
                    let mut server = match ns.protocol {
                        ResolverProtocol::Plain => NameServerConfig::udp_and_tcp(ip),
                        ResolverProtocol::Tls => NameServerConfig::tls(ip, tls_name()),
                        ResolverProtocol::Https => NameServerConfig::https(ip, tls_name(), None),
                    };
                    server.trust_negative_responses = false;
                    for connection in &mut server.connections {
                        connection.port = socket_addr.port();
                    }
                    config.add_name_server(server);
                }
                (config, ResolverOpts::default())
            }
        }
    }
}
