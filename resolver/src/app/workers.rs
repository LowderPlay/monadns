use super::*;

impl App {
    pub(super) fn start_feed_worker(repository: Arc<SqliteRepository>) {
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
            loop {
                interval.tick().await;
                if let Err(e) = repository.sync_lists::<DomainList>().await {
                    error!("Error syncing domain lists: {}", e);
                }
                if let Err(e) = repository.sync_lists::<IpList>().await {
                    error!("Error syncing IP lists: {}", e);
                }
                if let Err(e) = repository.sync_geo_sources().await {
                    error!("Error syncing geo sources: {}", e);
                }
            }
        });
    }

    pub(super) fn restart_health_checks(&self) {
        let mut tasks = self.health_check_tasks.lock().unwrap();
        for task in tasks.drain(..) {
            task.abort();
        }

        let config = self.config.load();
        self.health_status.retain(|(name, host), status| {
            config.interfaces.iter().any(|i| {
                &i.name == name
                    && i.health_check_hosts.contains(host)
                    && status.enabled == i.health_check_enabled
            })
        });
        let settings = HealthCheckSettings {
            interval_seconds: config.health_check_interval_seconds.max(1),
            timeout_seconds: config.health_check_timeout_seconds.max(1),
            ping_count: config.health_check_ping_count.max(1),
        };
        tasks.extend(config.interfaces.iter().flat_map(|interface| {
            let health_status = self.health_status.clone();
            interface.health_check_hosts.iter().cloned().map({
                let interface = interface.clone();
                move |host| {
                    health_check::spawn(interface.clone(), host, settings, health_status.clone())
                }
            })
        }));
        info!("started {} interface health check workers", tasks.len());
    }

    pub(super) fn start_metrics_worker(&self) {
        let handler = self.handler.clone();
        let repository = self.repository.clone();
        info!("starting nftables metrics worker");
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
            let mut last = None;
            let mut refresh = tokio::time::Instant::now();
            loop {
                interval.tick().await;
                let state = handler.state.load();
                if let Err(e) = state.route_controller.fetch_metrics().await {
                    error!("failed to fetch nft metrics: {}", e);
                }
                if let Ok(revision) = repository.revision().await
                    && (last != Some(revision) || tokio::time::Instant::now() >= refresh)
                {
                    match repository.update_metrics().await {
                        Ok(()) => {
                            last = Some(revision);
                            refresh =
                                tokio::time::Instant::now() + std::time::Duration::from_secs(120);
                        }
                        Err(e) => error!("Database metrics: {e}"),
                    }
                }
            }
        });
    }

    pub(super) fn start_subnet_sync_worker(&self) {
        let handler = self.handler.clone();
        let repository = self.repository.clone();
        let changes = self.changes.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut last = None;
            let mut gc = tokio::time::Instant::now();
            loop {
                interval.tick().await;
                let _lock = changes.lock().await;
                let state = handler.state.load();
                let config = state.config.load_full();
                let effective: Vec<_> = config
                    .interfaces
                    .iter()
                    .map(|i| {
                        failover::resolve_effective_interface(
                            &config,
                            Some(&i.name),
                            &state.health_status,
                        )
                        .fwmark
                    })
                    .collect();
                let revision = match repository.revision().await {
                    Ok(r) => r,
                    Err(e) => {
                        error!("revision: {e}");
                        continue;
                    }
                };
                let desired = (revision, config.clone(), effective);
                if last.as_ref() != Some(&desired) {
                    let result = Self::sync_all(
                        &config,
                        &state.health_status,
                        &repository,
                        state.route_controller.clone(),
                    )
                    .await;
                    if let Err(e) = result {
                        error!("Policy sync failed, retrying: {e}");
                        continue;
                    }
                    if let Some((_, _, prior)) = &last
                        && prior != &desired.2
                        // Interface-bound resolvers already have independent caches and sockets.
                        && config.dns_routing_mode == crate::config::DnsRoutingMode::System
                    {
                        let pool = match ResolverPool::new(&config) {
                            Ok(pool) => pool,
                            Err(e) => {
                                error!("Failed to rebuild DNS resolver, retrying: {e}");
                                continue;
                            }
                        };
                        state.upstream.store(Arc::new(pool));
                        metrics::counter!("dns_resolver_resets").increment(1);
                    }
                    last = Some(desired);
                    gc = tokio::time::Instant::now();
                }
                if tokio::time::Instant::now() >= gc {
                    if let Err(e) = Self::prune(&repository, &state).await {
                        error!("Policy cleanup: {e}");
                    }
                    gc = tokio::time::Instant::now() + std::time::Duration::from_secs(60);
                }
            }
        });
    }

    async fn prune(repository: &SqliteRepository, state: &HandlerState) -> anyhow::Result<()> {
        let active = repository.active_policy_keys().await?;
        state.route_controller.prune(&active).await
    }
}
