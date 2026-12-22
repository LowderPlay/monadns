pub mod activity;
mod runtime;
mod upstream;
use crate::config::{DnsRoutingMode, InterfaceConfig};
use crate::domain::{DomainMatcher, Intercept, PolicyId};
use crate::failover;
use crate::fake_ip::IpManager;
use crate::health_check::InterfaceHealthRegistry;
use crate::route_controller::RouteController;
use arc_swap::ArcSwap;
use hickory_proto::ProtoErrorKind;
use hickory_proto::op::{Header, ResponseCode};
use hickory_proto::rr::rdata::svcb::{IpHint, SvcParamValue};
use hickory_proto::rr::rdata::{A, AAAA, HTTPS, SVCB, TXT};
use hickory_proto::rr::{Name, RData, Record};
use hickory_server::authority::MessageResponseBuilder;
use hickory_server::server::{Request, RequestHandler, ResponseHandler, ResponseInfo};
use log::{debug, error};
use std::net::IpAddr;
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, timeout};
pub(crate) use upstream::ResolverPool;
use upstream::UpstreamResult;

use crate::config::Config;

pub struct HandlerState {
    pub config: Arc<ArcSwap<Config>>,
    pub v4: IpManager,
    pub v6: IpManager,
    pub upstream: ArcSwap<ResolverPool>,
    pub gate: Arc<tokio::sync::RwLock<()>>,
    pub domain: Arc<dyn DomainMatcher>,
    pub route_controller: Arc<dyn RouteController>,
    pub health_status: InterfaceHealthRegistry,
}

impl HandlerState {
    fn effective(&self, config: &Config, hit: &Intercept) -> InterfaceConfig {
        failover::resolve_effective_interface(config, Some(&hit.interface), &self.health_status)
    }

    async fn lookup(
        &self,
        name: &str,
        kind: hickory_proto::rr::RecordType,
    ) -> anyhow::Result<(Arc<ResolverPool>, Option<InterfaceConfig>, UpstreamResult)> {
        let (pool, route) = {
            let _gate = self.gate.read().await;
            let config = self.config.load();
            let matched = if config.dns_routing_mode == DnsRoutingMode::FollowPolicy {
                self.domain
                    .preview_domain(name)
                    .await?
                    .map(|hit| self.effective(&config, &hit))
            } else {
                None
            };
            (
                self.upstream.load_full(),
                failover::dns_egress(&config, matched.as_ref(), &self.health_status),
            )
        };
        let result = pool.lookup(route.as_ref(), name, kind).await?;
        Ok((pool, route, result))
    }
}

#[derive(Clone)]
pub struct FakeIpHandler {
    pub activity: Arc<activity::Activity>,
    pub state: Arc<ArcSwap<HandlerState>>,
}

impl FakeIpHandler {
    pub fn new(state: HandlerState) -> Self {
        Self {
            activity: Default::default(),
            state: Arc::new(ArcSwap::from(Arc::new(state))),
        }
    }

    async fn handle_svcb(
        &self,
        svcb: &SVCB,
        policy_id: PolicyId,
        fwmark: u32,
    ) -> anyhow::Result<SVCB> {
        let state = self.state.load();
        let mut params = vec![];
        for (k, v) in svcb.svc_params() {
            params.push((
                *k,
                match v {
                    SvcParamValue::Ipv4Hint(IpHint(a)) => {
                        let mut ips = vec![];
                        for ip in a {
                            let IpAddr::V4(ipv4) = state
                                .v4
                                .get_or_assign_ip(&IpAddr::V4(ip.0), policy_id, fwmark)
                                .await?
                            else {
                                anyhow::bail!("Incorrect mapping family")
                            };
                            ips.push(A(ipv4));
                        }
                        SvcParamValue::Ipv4Hint(IpHint(ips))
                    }
                    SvcParamValue::Ipv6Hint(IpHint(aaaa)) => {
                        let mut ips = vec![];
                        for ip in aaaa {
                            let IpAddr::V6(ipv6) = state
                                .v6
                                .get_or_assign_ip(&IpAddr::V6(ip.0), policy_id, fwmark)
                                .await?
                            else {
                                anyhow::bail!("Incorrect mapping family")
                            };
                            ips.push(AAAA(ipv6));
                        }
                        SvcParamValue::Ipv6Hint(IpHint(ips))
                    }
                    v => v.clone(),
                },
            ));
        }

        Ok(SVCB::new(
            svcb.svc_priority(),
            svcb.target_name().clone(),
            params,
        ))
    }
}

struct Answer {
    code: ResponseCode,
    answers: Vec<Record>,
    soa: Vec<Record>,
    additional: Vec<Record>,
}

impl Answer {
    fn empty(code: ResponseCode) -> Self {
        Self {
            code,
            answers: vec![],
            soa: vec![],
            additional: vec![],
        }
    }
}

impl FakeIpHandler {
    async fn answer(&self, request: &Request) -> anyhow::Result<Answer> {
        let state = self.state.load();
        let [query] = request.queries() else {
            return Ok(Answer::empty(ResponseCode::FormErr));
        };
        let name = query.name().to_string();
        debug!("query: [{}] {}", query.query_type(), name);
        let (pool, route, result) = state.lookup(&name, query.query_type()).await?;
        // Never publish an answer for a different path after an in-flight policy change.
        let _gate = state.gate.read().await;
        anyhow::ensure!(
            Arc::ptr_eq(&pool, &state.upstream.load()),
            "DNS configuration changed during lookup"
        );
        let config = state.config.load();
        let hit = match &result {
            UpstreamResult::Records(_) => state.domain.should_intercept(&name).await?,
            UpstreamResult::Negative(_)
                if config.dns_routing_mode == DnsRoutingMode::FollowPolicy =>
            {
                state.domain.preview_domain(&name).await?
            }
            UpstreamResult::Negative(_) => None,
        };
        let effective = hit.as_ref().map(|hit| state.effective(&config, hit));
        let current = failover::dns_egress(&config, effective.as_ref(), &state.health_status);
        anyhow::ensure!(current == route, "DNS route changed during lookup");
        let lookup = match result {
            UpstreamResult::Records(lookup) => lookup,
            UpstreamResult::Negative(answer) => return Ok(answer),
        };
        if let (Some(Intercept { policy_id, .. }), Some(iface_config)) = (hit, effective) {
            let fwmark = iface_config.fwmark;
            let actual_interface_name = &iface_config.name;

            let mut records = lookup.records().to_vec();
            for r in &mut records {
                let ttl = r.ttl().min(60);
                let real_ip = match r.data() {
                    RData::A(a) => {
                        state
                            .v4
                            .get_or_assign_ip(&IpAddr::V4(a.0), policy_id, fwmark)
                            .await
                    }
                    RData::AAAA(aaaa) => {
                        state
                            .v6
                            .get_or_assign_ip(&IpAddr::V6(aaaa.0), policy_id, fwmark)
                            .await
                    }
                    RData::HTTPS(HTTPS(svcb)) => {
                        let svcb = self.handle_svcb(svcb, policy_id, fwmark).await;
                        match svcb {
                            Ok(svcb) => {
                                r.set_data(RData::HTTPS(HTTPS(svcb))).set_ttl(ttl);
                                continue;
                            }
                            Err(e) => Err(e),
                        }
                    }
                    RData::SVCB(svcb) => {
                        let svcb = self.handle_svcb(svcb, policy_id, fwmark).await;
                        match svcb {
                            Ok(svcb) => {
                                r.set_data(RData::SVCB(svcb)).set_ttl(ttl);
                                continue;
                            }
                            Err(e) => Err(e),
                        }
                    }
                    _ => continue,
                };

                match real_ip {
                    Ok(IpAddr::V4(v4)) => r.set_data(RData::A(A(v4))),
                    Ok(IpAddr::V6(v6)) => r.set_data(RData::AAAA(AAAA(v6))),
                    Err(e) => return Err(e),
                }
                .set_ttl(ttl);
            }

            let additional = vec![
                Record::from_rdata(
                    Name::from_str("reason.monadns.").unwrap(),
                    60,
                    RData::TXT(TXT::new(vec![policy_id.to_string()])),
                ),
                Record::from_rdata(
                    Name::from_str("interface.monadns.").unwrap(),
                    60,
                    RData::TXT(TXT::new(vec![actual_interface_name.to_string()])),
                ),
            ];

            return Ok(Answer {
                answers: records,
                additional,
                ..Answer::empty(ResponseCode::NoError)
            });
        }
        Ok(Answer {
            answers: lookup.records().to_vec(),
            ..Answer::empty(ResponseCode::NoError)
        })
    }
}
#[async_trait::async_trait]
impl RequestHandler for FakeIpHandler {
    async fn handle_request<R: ResponseHandler>(
        &self,
        request: &Request,
        mut response_handle: R,
    ) -> ResponseInfo {
        let start = Instant::now();
        let mut header = Header::response_from_request(request.header());
        header.set_recursion_available(true);
        let result = timeout(Duration::from_secs(8), self.answer(request))
            .await
            .map_err(anyhow::Error::from)
            .and_then(|v| v);
        let Answer {
            code,
            answers,
            soa,
            additional,
        } = result.unwrap_or_else(|e| {
            error!("DNS resolution failed: {e}");
            Answer::empty(ResponseCode::ServFail)
        });
        self.activity.record(
            start.elapsed(),
            !additional.is_empty(),
            code == ResponseCode::ServFail,
        );
        header.set_response_code(code);
        let kind = request
            .queries()
            .first()
            .map(|q| q.query_type().to_string())
            .unwrap_or_default();
        metrics::counter!("dns_queries_total","type"=>kind,"intercepted"=>(!additional.is_empty()).to_string(),"response_code"=>code.to_string()).increment(1);
        let response = MessageResponseBuilder::from_message_request(request).build(
            header,
            &answers,
            [],
            &soa,
            &additional,
        );
        response_handle
            .send_response(response)
            .await
            .unwrap_or_else(|e| {
                error!("DNS response failed: {e}");
                header.set_response_code(ResponseCode::ServFail);
                header.into()
            })
    }
}
