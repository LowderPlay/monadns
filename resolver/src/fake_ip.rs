use crate::{
    domain::PolicyId,
    route_controller::{Mapping, RouteController},
};
use chrono::Utc;
use ipnet::IpNet;
#[async_trait::async_trait]
pub trait LeaseStore: Send + Sync {
    async fn active_leases(&self) -> anyhow::Result<Vec<(Mapping, i64)>>;
    async fn persist(&self, entries: &[Mapping], until: i64) -> anyhow::Result<()>;
}
use std::{
    collections::{BTreeSet, HashMap},
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    sync::Arc,
};
use tokio::sync::{mpsc, oneshot};

const LIMIT: u64 = 1_000_000;
// Allow the full DNS TTL plus the request deadline before recycling.
const MIN_REMAINING: i64 = 70;
const LEASE_SECONDS: i64 = 120;
type Key = (IpAddr, PolicyId);
type Assignments = Arc<dashmap::DashMap<Key, (IpAddr, i64)>>;
struct Request {
    key: Key,
    mark: u32,
    reply: oneshot::Sender<anyhow::Result<IpAddr>>,
}
pub struct IpManager {
    sender: mpsc::Sender<Request>,
    assigned: Assignments,
}
struct Pool {
    network: IpNet,
    next: u64,
    capacity: u64,
    assigned: Assignments,
    by_ip: HashMap<IpAddr, Key>,
    expiry: BTreeSet<(i64, IpAddr)>,
    controller: Arc<dyn RouteController>,
    db: Option<Arc<dyn LeaseStore>>,
}
impl IpManager {
    pub async fn new(
        controller: Arc<dyn RouteController>,
        network: IpNet,
        db: Option<Arc<dyn LeaseStore>>,
    ) -> anyhow::Result<Self> {
        let capacity = match network {
            IpNet::V4(v) => (1u64 << (32 - v.prefix_len())).saturating_sub(2),
            IpNet::V6(v) => (1u64 << (128 - v.prefix_len()).min(63)) - 1,
        }
        .min(LIMIT);
        anyhow::ensure!(capacity > 0, "Empty fake address pool");
        let mut pool = Pool {
            network,
            next: 0,
            capacity,
            assigned: Default::default(),
            by_ip: Default::default(),
            expiry: Default::default(),
            controller,
            db,
        };
        pool.restore().await?;
        let (sender, mut receiver) = mpsc::channel::<Request>(4096);
        let assigned = pool.assigned.clone();
        // A single owner commits reservations independently of request cancellation.
        tokio::spawn(async move {
            let mut requests = Vec::with_capacity(256);
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
            loop {
                tokio::select! {
                n=receiver.recv_many(&mut requests,256)=>{
                if n==0{break;}
                pool.process(&mut requests).await;
                }
                _=tick.tick()=>if let Err(e)=pool.sweep().await{log::error!("Lease cleanup failed: {e}");}
                }
            }
        });
        Ok(Self { sender, assigned })
    }

    pub async fn get_or_assign_ip(
        &self,
        real: &IpAddr,
        policy: PolicyId,
        mark: u32,
    ) -> anyhow::Result<IpAddr> {
        if let Some(entry) = self.assigned.get(&(*real, policy))
            && entry.1 > Utc::now().timestamp() + MIN_REMAINING
        {
            return Ok(entry.0);
        }
        let (tx, rx) = oneshot::channel();
        self.sender
            .send(Request {
                key: (*real, policy),
                mark,
                reply: tx,
            })
            .await
            .map_err(|_| anyhow::anyhow!("Address worker unavailable"))?;
        rx.await?
    }
}
impl Pool {
    fn address(&self, n: u64) -> IpAddr {
        match self.network {
            IpNet::V4(v) => Ipv4Addr::from(u32::from(v.network()) + 1 + n as u32).into(),
            IpNet::V6(v) => Ipv6Addr::from(u128::from(v.network()) + 1 + n as u128).into(),
        }
    }
    fn publish(&mut self, m: Mapping, until: i64) {
        let key = (m.real, m.policy);
        if let Some(old) = self.by_ip.insert(m.fake, key)
            && let Some((_, entry)) = self.assigned.remove(&old)
        {
            self.expiry.remove(&(entry.1, m.fake));
        }
        self.assigned.insert(key, (m.fake, until));
        self.expiry.insert((until, m.fake));
        metrics::gauge!("mapped_ip_count","family"=>if m.fake.is_ipv4(){"ipv4"}else{"ipv6"})
            .set(self.assigned.len() as f64);
    }

    async fn sweep(&mut self) -> anyhow::Result<()> {
        let now = Utc::now().timestamp();
        let expired: Vec<_> = self
            .expiry
            .iter()
            .take_while(|(t, _)| *t <= now)
            .take(4096)
            .copied()
            .collect();
        if !expired.is_empty() {
            let ips: Vec<_> = expired.iter().map(|(_, ip)| *ip).collect();
            self.controller.expire(&ips).await?;
            for (t, ip) in expired {
                self.expiry.remove(&(t, ip));
                if let Some(key) = self.by_ip.remove(&ip) {
                    self.assigned.remove(&key);
                }
                let index = match (self.network, ip) {
                    (IpNet::V4(net), IpAddr::V4(ip)) => u32::from(ip)
                        .saturating_sub(u32::from(net.network()))
                        .saturating_sub(1)
                        as u64,
                    (IpNet::V6(net), IpAddr::V6(ip)) => u128::from(ip)
                        .saturating_sub(u128::from(net.network()))
                        .saturating_sub(1)
                        as u64,
                    _ => continue,
                };
                self.next = self.next.min(index);
            }
        }
        metrics::gauge!("mapped_ip_count","family"=>if matches!(self.network,IpNet::V4(_)){"ipv4"}else{"ipv6"}).set(self.assigned.len() as f64);
        Ok(())
    }

    async fn restore(&mut self) -> anyhow::Result<()> {
        let Some(db) = self.db.clone() else {
            return Ok(());
        };
        let mut entries = Vec::new();
        for (mapping, until) in db.active_leases().await? {
            if !self.network.contains(&mapping.fake) {
                continue;
            }
            self.publish(mapping, until);
            entries.push(mapping);
        }
        for chunk in entries.chunks(512) {
            self.controller.install(chunk).await?;
        }
        Ok(())
    }

    async fn commit(&self, entries: &[Mapping], until: i64) -> anyhow::Result<()> {
        if let Some(db) = &self.db {
            db.persist(entries, until).await?;
        }
        let new: Vec<_> = entries
            .iter()
            .copied()
            .filter(|m| self.by_ip.get(&m.fake) != Some(&(m.real, m.policy)))
            .collect();
        if !new.is_empty() {
            self.controller.install(&new).await?;
        }
        Ok(())
    }

    async fn process(&mut self, requests: &mut Vec<Request>) {
        let now = Utc::now().timestamp();
        let until = now + LEASE_SECONDS;
        let start = self.next;
        let mut pending: HashMap<Key, Mapping> = HashMap::new();
        let mut reserved = std::collections::HashSet::new();
        let mut replies = vec![];
        for request in requests.drain(..) {
            if request.reply.is_closed() {
                continue;
            }
            let key = request.key;
            if let Some(m) = pending.get(&key) {
                replies.push((request.reply, m.fake));
                continue;
            }
            let existing = self
                .assigned
                .get(&key)
                .map(|r| *r)
                .filter(|(fake, _)| !reserved.contains(fake));
            let fake = if let Some((fake, expires)) = existing {
                if expires > now + MIN_REMAINING {
                    let _ = request.reply.send(Ok(fake));
                    continue;
                }
                fake
            } else {
                while self.next < self.capacity && self.by_ip.contains_key(&self.address(self.next))
                {
                    self.next += 1;
                }
                if self.next < self.capacity {
                    let ip = self.address(self.next);
                    self.next += 1;
                    ip
                } else if let Some((_, ip)) = self
                    .expiry
                    .iter()
                    .take_while(|(t, _)| *t <= now)
                    .find(|(_, ip)| !reserved.contains(ip))
                {
                    *ip
                } else {
                    let _ = request
                        .reply
                        .send(Err(anyhow::anyhow!("All fake addresses are leased")));
                    continue;
                }
            };
            reserved.insert(fake);
            pending.insert(
                key,
                Mapping {
                    fake,
                    real: key.0,
                    policy: key.1,
                    mark: request.mark,
                    replace: self.by_ip.contains_key(&fake),
                },
            );
            replies.push((request.reply, fake));
        }
        if pending.is_empty() {
            return;
        }
        let entries: Vec<_> = pending.into_values().collect();
        let result = self.commit(&entries, until).await;
        if result.is_ok() {
            for m in entries {
                self.publish(m, until);
            }
        } else {
            self.next = start;
        }
        for (reply, fake) in replies {
            let _ = reply.send(
                result
                    .as_ref()
                    .map(|_| fake)
                    .map_err(|e| anyhow::anyhow!("{e}")),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::InterfaceConfig;
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct FailOnceController {
        mapping_attempts: AtomicUsize,
    }

    #[async_trait]
    impl RouteController for FailOnceController {
        async fn install(&self, _entries: &[Mapping]) -> anyhow::Result<()> {
            if self.mapping_attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                anyhow::bail!("injected mapping failure");
            }
            Ok(())
        }

        async fn set_policy_mark(&self, _policy_id: PolicyId, _fwmark: u32) -> anyhow::Result<()> {
            Ok(())
        }

        async fn update_interfaces(&self, _interfaces: Vec<InterfaceConfig>) -> anyhow::Result<()> {
            Ok(())
        }

        async fn cleanup(&self) -> anyhow::Result<()> {
            Ok(())
        }

        async fn fetch_metrics(&self) -> anyhow::Result<()> {
            Ok(())
        }

        async fn sync_policies(
            &self,
            _subnets: Vec<(String, i64, PolicyId)>,
            _marks: std::collections::HashMap<u32, u32>,
        ) -> anyhow::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn failed_mapping_is_not_published_and_is_retried() {
        let controller = Arc::new(FailOnceController {
            mapping_attempts: AtomicUsize::new(0),
        });
        let manager = IpManager::new(controller.clone(), "198.18.0.0/30".parse().unwrap(), None)
            .await
            .unwrap();
        let real: IpAddr = "203.0.113.10".parse().unwrap();
        let policy_id = PolicyId::DomainRule(1);

        assert!(manager.get_or_assign_ip(&real, policy_id, 7).await.is_err());

        let fake = manager.get_or_assign_ip(&real, policy_id, 7).await.unwrap();

        assert_eq!(fake, "198.18.0.1".parse::<IpAddr>().unwrap());
        assert_eq!(controller.mapping_attempts.load(Ordering::SeqCst), 2);
        assert_eq!(
            manager.get_or_assign_ip(&real, policy_id, 7).await.unwrap(),
            fake
        );
        let other = "203.0.113.11".parse().unwrap();
        assert_ne!(
            manager
                .get_or_assign_ip(&other, policy_id, 7)
                .await
                .unwrap(),
            fake
        );
        assert!(
            manager
                .get_or_assign_ip(&"203.0.113.12".parse().unwrap(), policy_id, 7)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn concurrent_queries_share_a_single_installation() -> anyhow::Result<()> {
        let controller = Arc::new(FailOnceController {
            mapping_attempts: AtomicUsize::new(1),
        });
        let manager = IpManager::new(controller.clone(), "fd00::/127".parse()?, None).await?;
        let real = "2001:db8::1".parse()?;
        let requests =
            (0..100).map(|_| manager.get_or_assign_ip(&real, PolicyId::DomainRule(1), 5));
        let replies = futures::future::try_join_all(requests).await?;
        assert!(replies.iter().all(|ip| ip == &replies[0]));
        assert_eq!(controller.mapping_attempts.load(Ordering::SeqCst), 2);
        assert!(
            IpManager::new(controller, "198.18.0.0/31".parse()?, None)
                .await
                .is_err()
        );
        Ok(())
    }
}
