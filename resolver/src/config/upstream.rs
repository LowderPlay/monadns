use super::*;
use hickory_resolver::{TokioResolver, name_server::TokioConnectionProvider};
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
                (ResolverConfig::quad9_https(), ResolverOpts::default())
            }
            UpstreamResolverConfig::CloudflareHttps => {
                (ResolverConfig::cloudflare_https(), ResolverOpts::default())
            }
            UpstreamResolverConfig::GoogleHttps => {
                (ResolverConfig::google_https(), ResolverOpts::default())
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

                    let server = NameServerConfig {
                        socket_addr,
                        protocol: match ns.protocol {
                            ResolverProtocol::Plain => ProtocolConfig::Udp,
                            ResolverProtocol::Tls => ProtocolConfig::Tls {
                                server_name: ns
                                    .tls_dns_name
                                    .clone()
                                    .unwrap_or_else(|| "".to_string())
                                    .into(),
                            },
                            ResolverProtocol::Https => ProtocolConfig::Https {
                                server_name: ns
                                    .tls_dns_name
                                    .clone()
                                    .unwrap_or_else(|| "".to_string())
                                    .into(),
                                path: Arc::from(DEFAULT_DNS_QUERY_PATH),
                            },
                        },
                        trust_negative_responses: false,
                        bind_addr: None,
                    };
                    config.add_name_server(server.clone());
                    if ns.protocol == ResolverProtocol::Plain {
                        config.add_name_server(NameServerConfig {
                            protocol: ProtocolConfig::Tcp,
                            ..server
                        });
                    }
                }
                (config, ResolverOpts::default())
            }
        }
    }
}

impl UpstreamResolverConfig {
    pub fn build(&self) -> TokioResolver {
        let (config, options) = self.to_resolver_parts();
        TokioResolver::builder_with_config(config, TokioConnectionProvider::default())
            .with_options(options)
            .build()
    }
}
