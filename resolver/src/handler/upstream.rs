use super::runtime::{Egress, RoutingRuntime};
use super::*;
use crate::config::{DnsRoutingMode, InterfaceConfig, UpstreamResolverConfig};
use hickory_net::{DnsError, NetError};
use hickory_resolver::Resolver;
use std::collections::HashMap;

type Upstream = Resolver<RoutingRuntime>;

pub(crate) struct ResolverPool {
    slots: HashMap<Option<u32>, ResolverSlot>,
}

impl ResolverPool {
    pub(crate) fn new(config: &Config) -> anyhow::Result<Self> {
        let settings = Arc::new(config.upstream_resolver.clone());
        let mut slots = HashMap::new();
        if config.dns_routing_mode.uses_system_route() {
            slots.insert(None, ResolverSlot::new(settings.clone(), None)?);
        }
        if config.dns_routing_mode != DnsRoutingMode::System {
            for iface in &config.interfaces {
                let route = Egress {
                    name: iface.name.clone(),
                    mark: iface.fwmark,
                };
                slots.insert(
                    Some(iface.fwmark),
                    ResolverSlot::new(settings.clone(), Some(route))?,
                );
            }
        }
        Ok(Self { slots })
    }

    // Linux may steer unbound upstream connections through a changed IP policy.
    // Interface-bound connections and their caches remain valid on their own devices.
    pub(crate) fn reset_system_route(&self) -> anyhow::Result<()> {
        if let Some(slot) = self.slots.get(&None) {
            let replacement = ResolverSlot::build(&slot.settings, None)?;
            slot.resolver.store(Arc::new(replacement));
            metrics::counter!("dns_resolver_resets").increment(1);
        }
        Ok(())
    }

    pub(super) async fn lookup(
        &self,
        route: Option<&InterfaceConfig>,
        name: &str,
        kind: hickory_proto::rr::RecordType,
    ) -> anyhow::Result<UpstreamResult> {
        self.slots
            .get(&route.map(|i| i.fwmark))
            .ok_or_else(|| anyhow::anyhow!("No upstream resolver for selected DNS interface"))?
            .lookup(name, kind)
            .await
    }
}

// Cache, connections and timeout recovery all belong to one physical egress.
struct ResolverSlot {
    settings: Arc<UpstreamResolverConfig>,
    route: Option<Egress>,
    resolver: ArcSwap<Upstream>,
    recovery: Mutex<Option<Instant>>,
}

impl ResolverSlot {
    fn new(settings: Arc<UpstreamResolverConfig>, route: Option<Egress>) -> anyhow::Result<Self> {
        let resolver = ArcSwap::from_pointee(Self::build(&settings, route.clone())?);
        Ok(Self {
            settings,
            route,
            resolver,
            recovery: Mutex::default(),
        })
    }

    fn build(
        settings: &UpstreamResolverConfig,
        egress: Option<Egress>,
    ) -> Result<Upstream, NetError> {
        let (config, options) = settings.to_resolver_parts();
        let runtime = RoutingRuntime {
            egress,
            ..Default::default()
        };
        Resolver::builder_with_config(config, runtime)
            .with_options(options)
            .build()
    }
}

pub(super) enum UpstreamResult {
    Records(hickory_resolver::lookup::Lookup),
    Negative(Answer),
}

impl ResolverSlot {
    async fn lookup(
        &self,
        name: &str,
        kind: hickory_proto::rr::RecordType,
    ) -> anyhow::Result<UpstreamResult> {
        let mut retry = false;
        loop {
            let upstream = self.resolver.load_full();
            let start = Instant::now();
            let result = timeout(Duration::from_secs(3), upstream.lookup(name, kind)).await;
            metrics::histogram!("dns_upstream_seconds").record(start.elapsed().as_secs_f64());
            match result {
                Ok(Ok(lookup)) => return Ok(UpstreamResult::Records(lookup)),
                Ok(Err(e)) => {
                    if let NetError::Dns(DnsError::NoRecordsFound(no)) = &e {
                        let soa = no
                            .soa
                            .iter()
                            .map(|r| (**r).clone().into_record_of_rdata())
                            .collect();
                        return Ok(UpstreamResult::Negative(Answer {
                            soa,
                            ..Answer::empty(no.response_code)
                        }));
                    }
                    return Err(e.into());
                }
                Err(_) => {
                    metrics::counter!("dns_upstream_timeouts").increment(1);
                    if retry {
                        anyhow::bail!("upstream timed out")
                    }
                    let mut last = self.recovery.lock().await;
                    if Arc::ptr_eq(&upstream, &self.resolver.load_full())
                        && last.is_none_or(|t| t.elapsed() >= Duration::from_secs(3))
                    {
                        let replacement = Self::build(&self.settings, self.route.clone())?;
                        self.resolver
                            .compare_and_swap(&upstream, Arc::new(replacement));
                        *last = Some(Instant::now());
                        metrics::counter!("dns_resolver_resets").increment(1);
                    }
                    retry = true;
                    metrics::counter!("dns_retries").increment(1);
                }
            }
        }
    }
}
impl FakeIpHandler {
    /// Probe a unique name in an operator-selected zone on the same connection pool.
    pub fn start_probe(&self, zone: String) {
        let handler = self.clone();
        tokio::spawn(async move {
            let mut timer = tokio::time::interval(Duration::from_secs(30));
            timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                timer.tick().await;
                let name = format!("monadns-{}.{zone}.", chrono::Utc::now().timestamp_millis());
                let start = Instant::now();
                let state = handler.state.load_full();
                let result = state
                    .lookup(&name, hickory_proto::rr::RecordType::A)
                    .await
                    .map(|(_, _, result)| result);
                let healthy = matches!(
                    result,
                    Ok(UpstreamResult::Records(_))
                        | Ok(UpstreamResult::Negative(Answer {
                            code: ResponseCode::NXDomain | ResponseCode::NoError,
                            ..
                        }))
                );
                metrics::gauge!("dns_probe_healthy").set(if healthy { 1.0 } else { 0.0 });
                metrics::histogram!("dns_probe_seconds").record(start.elapsed().as_secs_f64());
                if !healthy {
                    error!("Uncached DNS health probe failed");
                }
            }
        });
    }
}
