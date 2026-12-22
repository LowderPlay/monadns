mod inspection;
pub use inspection::{Dashboard, Decision};
mod policies;
mod workers;
use crate::config::{Config, PatchConfig};
use crate::domain::{DomainList, DomainMatcher, IpList, Policy, PolicyId};
use crate::failover;
use crate::fake_ip::IpManager;
use crate::handler::{FakeIpHandler, HandlerState};
use crate::health_check::{
    self, HealthCheckSettings, InterfaceHealthRegistry, InterfaceHealthStatus,
};
use crate::route_controller::RouteController;
use crate::route_controller::nftables::NetworkManager;
use crate::storage::SqliteRepository;
use arc_swap::ArcSwap;
use ipnet::IpNet;
use log::{error, info};
pub use policies::PolicyChange;

use std::sync::Arc;
use tokio::sync::Mutex;

pub struct App {
    handler: FakeIpHandler,
    changes: Arc<Mutex<()>>,
    config: Arc<ArcSwap<Config>>,
    repository: Arc<SqliteRepository>,
    health_status: InterfaceHealthRegistry,
    health_check_tasks: std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>,
}

impl App {
    pub async fn new(config: Config) -> anyhow::Result<Self> {
        let repository = Arc::new(SqliteRepository::new(Config::get_db_path()).await?);
        Self::start_feed_worker(repository.clone());
        let config = Arc::new(ArcSwap::from(Arc::new(config)));
        let health_status = Arc::new(dashmap::DashMap::new());
        let state =
            Self::create_state(config.clone(), repository.clone(), health_status.clone()).await?;
        let handler = FakeIpHandler::new(state);

        let app = Self {
            handler,
            changes: Default::default(),
            config,
            repository,
            health_status,
            health_check_tasks: std::sync::Mutex::new(Vec::new()),
        };
        if Config::get_metrics_bind().is_some() {
            app.start_metrics_worker();
        }
        app.start_subnet_sync_worker();
        app.restart_health_checks();
        Ok(app)
    }

    pub async fn shutdown(&self) -> anyhow::Result<()> {
        let _changes = self.changes.lock().await;
        self.handler.state.load().route_controller.cleanup().await
    }

    pub fn handler(&self) -> FakeIpHandler {
        self.handler.clone()
    }

    pub fn current_config(&self) -> Arc<Config> {
        self.config.load_full()
    }

    pub fn repository(&self) -> Arc<SqliteRepository> {
        self.repository.clone()
    }

    pub fn interface_health_statuses(&self) -> Vec<InterfaceHealthStatus> {
        let config = self.config.load();
        let now = chrono::Utc::now().timestamp_millis();
        let max_age = config.health_max_age_ms();
        let mut statuses = self
            .health_status
            .iter()
            .map(|entry| {
                let mut status = entry.value().clone();
                if status.enabled && now.saturating_sub(status.updated_at_ms) > max_age {
                    status.healthy = false;
                    status.error = Some("Health result expired".into());
                }
                status
            })
            .collect::<Vec<_>>();
        statuses.sort_by(|a, b| {
            a.interface
                .cmp(&b.interface)
                .then_with(|| a.host.cmp(&b.host))
        });
        statuses
    }

    pub fn effective_interface(
        &self,
        interface_name: Option<&str>,
    ) -> crate::config::InterfaceConfig {
        let config = self.config.load();
        failover::resolve_effective_interface(&config, interface_name, &self.health_status)
    }

    async fn create_state(
        config: Arc<ArcSwap<Config>>,
        repository: Arc<SqliteRepository>,
        health_status: InterfaceHealthRegistry,
    ) -> anyhow::Result<HandlerState> {
        let current_config = config.load();
        let route_controller = NetworkManager::new(current_config.interfaces.clone());
        route_controller.init().await?;

        let upstream = current_config.upstream_resolver.build();

        let route_controller_arc: Arc<dyn RouteController> = Arc::new(route_controller);
        let route = route_controller_arc.clone();
        let result = async {
            Self::sync_all(&current_config, &health_status, &repository, route.clone()).await?;
            let state = HandlerState {
                config: config.clone(),
                v4: IpManager::new(
                    route_controller_arc.clone(),
                    IpNet::V4(current_config.ipv4_subnet),
                    Some(repository.clone()),
                )
                .await?,
                v6: IpManager::new(
                    route_controller_arc.clone(),
                    IpNet::V6(current_config.ipv6_subnet),
                    Some(repository.clone()),
                )
                .await?,
                gate: Default::default(),
                recovery: Default::default(),
                upstream: Arc::new(ArcSwap::from(Arc::new(upstream))),
                domain: repository as Arc<dyn DomainMatcher>,
                route_controller: route_controller_arc,
                health_status,
            };

            Ok(state)
        }
        .await;
        if result.is_err() {
            route.cleanup().await?;
        }
        result
    }

    pub async fn patch_config(&self, patch: PatchConfig) -> anyhow::Result<()> {
        let _lock = self.changes.lock().await;
        let state = self.handler.state.load();
        let _gate = state.gate.write().await;
        let old = self.config.load_full();
        let new = old.patch(patch);
        new.validate()?;
        anyhow::ensure!(
            old.ipv4_subnet == new.ipv4_subnet && old.ipv6_subnet == new.ipv6_subnet,
            "Changing fake IP subnets requires an offline configuration change and restart"
        );
        if *old == new {
            return Ok(());
        }
        let referenced = self.repository.referenced_interfaces().await?;
        for name in referenced.into_iter().flatten() {
            anyhow::ensure!(
                new.has_interface(&name),
                "Reassign policies using {name} before removing or renaming it"
            );
        }
        let route = state.route_controller.clone();
        let upstream = new.upstream_resolver.build();
        route.update_interfaces(new.interfaces.clone()).await?;
        if let Err(e) = async {
            Self::sync_all(&new, &self.health_status, &self.repository, route.clone()).await?;
            new.save()
        }
        .await
        {
            route.update_interfaces(old.interfaces.clone()).await?;
            Self::sync_all(&old, &self.health_status, &self.repository, route).await?;
            return Err(e);
        }
        let _recovery = state.recovery.lock().await;
        self.config.store(Arc::new(new));
        state.upstream.store(Arc::new(upstream));
        self.restart_health_checks();
        Ok(())
    }
}
