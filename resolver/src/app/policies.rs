use super::*;

pub enum PolicyChange {
    RemoveDomainRule(String),
    RemoveIpRule(String),
    RemoveDomainList(i64),
    RemoveIpList(i64),
    RemoveGeoSource(i64),
    ReorderDomainLists(Vec<i64>),
    ReorderIpLists(Vec<i64>),
}

impl App {
    pub async fn change_policy(&self, change: PolicyChange) -> anyhow::Result<()> {
        use PolicyChange::*;
        let _changes = self.changes.lock().await;
        match change {
            RemoveDomainRule(domain) => self.repository.remove_rule(&domain).await,
            RemoveIpRule(subnet) => self.repository.remove_ip_rule(&subnet).await,
            RemoveGeoSource(id) => self.repository.remove_geo_source(id).await,
            RemoveDomainList(id) => self.repository.remove_list::<DomainList>(id).await,
            RemoveIpList(id) => self.repository.remove_list::<IpList>(id).await,
            ReorderDomainLists(ids) => self.repository.reorder_lists::<DomainList>(ids).await,
            ReorderIpLists(ids) => self.repository.reorder_lists::<IpList>(ids).await,
        }
    }

    pub(super) async fn sync_all(
        config: &Config,
        health: &InterfaceHealthRegistry,
        repository: &SqliteRepository,
        route: Arc<dyn RouteController>,
    ) -> anyhow::Result<()> {
        // Resolve once per interface, then install all domain and subnet marks atomically.
        let effective: std::collections::HashMap<_, _> = config
            .interfaces
            .iter()
            .map(|i| {
                (
                    i.name.as_str(),
                    failover::resolve_effective_interface(config, Some(&i.name), health).fwmark,
                )
            })
            .collect();
        let mark = |name: Option<&str>| effective[config.resolve_interface(name).name.as_str()];
        let mut marks = std::collections::HashMap::new();
        for rule in repository.list_rules().await? {
            if let Some(id) = rule.id {
                marks.insert(
                    PolicyId::DomainRule(id).nft_key()?,
                    mark(rule.interface.as_deref()),
                );
            }
        }
        for list in repository.lists::<DomainList>().await? {
            if let Some(id) = list.id {
                marks.insert(
                    PolicyId::DomainList(id).nft_key()?,
                    mark(list.interface.as_deref()),
                );
            }
        }
        let mut subnets = Vec::new();
        for policy in repository.get_all_subnets().await? {
            marks
                .entry(policy.id.nft_key()?)
                .or_insert_with(|| mark(policy.interface.as_deref()));
            subnets.push((policy.subnet, policy.priority, policy.id));
        }
        route.sync_policies(subnets, marks).await
    }

    pub async fn add_geo_source(&self, source: crate::domain::GeoSource) -> anyhow::Result<i64> {
        let id = self.repository.add_geo_source(source).await?;
        self.repository
            .sync_geo_source_by_id(id)
            .await
            .map_err(crate::error::InitialSyncFailed::Source)?;
        Ok(id)
    }

    pub async fn save_policy(&self, policy: Policy) -> anyhow::Result<i64> {
        let (id, needs_sync) = {
            // Keep DNS readers out until the database and routing mark agree.
            let _changes = self.changes.lock().await;
            let state = self.handler.state.load();
            let _gate = state.gate.write().await;
            let interface = policy.interface();
            if let Some(name) = interface {
                anyhow::ensure!(self.config.load().has_interface(name), "Unknown interface");
            }
            let mark = self.effective_interface(interface).fwmark;
            let pending = self.repository.stage_policy(policy).await?;
            let result = (pending.id, pending.needs_sync);
            state
                .route_controller
                .set_policy_mark(pending.id, mark)
                .await?;
            pending.commit().await?;
            result
        };

        // Network downloads must never hold the DNS write gate.
        if needs_sync {
            match id {
                PolicyId::DomainList(id) => self.repository.sync_list::<DomainList>(id).await,
                PolicyId::IpList(id) => self.repository.sync_list::<IpList>(id).await,
                _ => Ok(()),
            }
            .map_err(crate::error::InitialSyncFailed::List)?;
        }
        Ok(id.raw_id())
    }
}
