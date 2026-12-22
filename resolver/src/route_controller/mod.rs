pub mod nftables;
use crate::config::InterfaceConfig;
use crate::domain::PolicyId;
use async_trait::async_trait;
use std::net::IpAddr;

#[derive(Clone, Copy, Debug)]
pub struct Mapping {
    pub fake: IpAddr,
    pub real: IpAddr,
    pub policy: PolicyId,
    pub mark: u32,
    pub replace: bool,
}
#[async_trait]
pub trait RouteController: Send + Sync {
    async fn install(&self, entries: &[Mapping]) -> anyhow::Result<()>;
    async fn expire(&self, _ips: &[IpAddr]) -> anyhow::Result<()> {
        Ok(())
    }

    async fn prune(&self, _active: &std::collections::HashSet<u32>) -> anyhow::Result<()> {
        Ok(())
    }

    async fn set_policy_mark(&self, policy_id: PolicyId, fwmark: u32) -> anyhow::Result<()>;
    async fn update_interfaces(&self, interfaces: Vec<InterfaceConfig>) -> anyhow::Result<()>;
    async fn cleanup(&self) -> anyhow::Result<()>;
    async fn fetch_metrics(&self) -> anyhow::Result<()>;
    async fn sync_policies(
        &self,
        subnets: Vec<(String, i64, PolicyId)>,
        _marks: std::collections::HashMap<u32, u32>,
    ) -> anyhow::Result<()>;
}
