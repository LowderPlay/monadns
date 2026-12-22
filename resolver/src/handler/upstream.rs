use super::*;
pub(super) enum UpstreamResult {
    Records(hickory_resolver::lookup::Lookup),
    Negative(Answer),
}

impl FakeIpHandler {
    pub(super) async fn lookup(
        &self,
        name: &str,
        kind: hickory_proto::rr::RecordType,
    ) -> anyhow::Result<UpstreamResult> {
        let state = self.state.load();
        let mut retry = false;
        loop {
            let upstream = state.upstream.load_full();
            let start = Instant::now();
            let result = timeout(Duration::from_secs(3), upstream.lookup(name, kind)).await;
            metrics::histogram!("dns_upstream_seconds").record(start.elapsed().as_secs_f64());
            match result {
                Ok(Ok(lookup)) => return Ok(UpstreamResult::Records(lookup)),
                Ok(Err(e)) => {
                    if let ProtoErrorKind::NoRecordsFound(no) = e.kind() {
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
                    let mut last = state.recovery.lock().await;
                    if Arc::ptr_eq(&upstream, &state.upstream.load_full())
                        && last.is_none_or(|t| t.elapsed() >= Duration::from_secs(3))
                    {
                        let replacement = state.config.load().upstream_resolver.build();
                        state
                            .upstream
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
                let result = handler
                    .lookup(&name, hickory_proto::rr::RecordType::A)
                    .await;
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
