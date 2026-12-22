mod counters;
use rtnetlink::packet_route::rule::{RuleAction, RuleAttribute};
use rtnetlink::{IpVersion, new_connection};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use tokio::sync::Mutex;

use super::Mapping;
use crate::config::InterfaceConfig;
use crate::domain::PolicyId;
use crate::domain::subnets::resolve_subnets;
use crate::route_controller::RouteController;
use async_trait::async_trait;
use futures::stream::TryStreamExt;
use ipnet::IpNet;
use log::error;
use rtnetlink::packet_route::route::RouteProtocol;
use std::fmt::Write;
const OWNER: u8 = 197;
const TABLE: &str = "inet monadns_steering";

async fn apply(script: String) -> anyhow::Result<()> {
    tokio::time::timeout(std::time::Duration::from_secs(30), run_nft(script))
        .await
        .map_err(|_| crate::error::NftFailure("transaction timed out".into()))?
}
async fn run_nft(script: String) -> anyhow::Result<()> {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt;
    if script.is_empty() {
        return Ok(());
    }
    let mut child = tokio::process::Command::new("nft")
        .args(["-f", "-"])
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let (sent, result) = tokio::join!(
        async move { input.write_all(script.as_bytes()).await },
        child.wait_with_output()
    );
    let output = result?;
    if !output.status.success() {
        metrics::counter!("nft_update_failures").increment(1);
        return Err(crate::error::NftFailure(format!(
            "update failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
        .into());
    }
    sent?;
    Ok(())
}

#[derive(Clone)]
pub struct NetworkManager {
    interfaces: Arc<RwLock<Vec<InterfaceConfig>>>,
    policy_marks: Arc<RwLock<HashMap<u32, u32>>>,
    nft_table_name: String,
    nft_update_lock: Arc<Mutex<()>>,
}

impl NetworkManager {
    pub fn new(interfaces: Vec<InterfaceConfig>) -> Self {
        Self {
            interfaces: Arc::new(RwLock::new(interfaces)),
            policy_marks: Arc::new(RwLock::new(HashMap::new())),
            nft_table_name: "monadns_steering".to_string(),
            nft_update_lock: Arc::new(Mutex::new(())),
        }
    }

    fn interfaces(&self) -> Vec<InterfaceConfig> {
        self.interfaces.read().unwrap().clone()
    }

    pub async fn init(&self) -> anyhow::Result<()> {
        self.cleanup().await?;
        if let Err(err) = async {
            self.init_routing().await?;
            apply(Self::rules(&self.interfaces(), true)?).await
        }
        .await
        {
            if let Err(e) = self.cleanup().await {
                error!("init rollback failed: {e}");
            }
            return Err(err);
        }

        Ok(())
    }

    async fn init_routing(&self) -> anyhow::Result<()> {
        Self::add_routing_rules_for(&self.interfaces()).await
    }

    async fn add_routing_rules_for(interfaces: &[InterfaceConfig]) -> anyhow::Result<()> {
        let (conn, handle, _) = new_connection()?;
        tokio::spawn(conn);

        for iface in interfaces {
            // Add Rule: fwmark -> table
            let mut rule = handle
                .rule()
                .add()
                .v4()
                .table_id(iface.table_id as u32)
                .fw_mark(iface.fwmark)
                .priority(100)
                .action(RuleAction::ToTable);
            rule.message_mut()
                .attributes
                .push(RuleAttribute::Protocol(RouteProtocol::from(OWNER)));
            rule.execute().await?;

            let mut rule = handle
                .rule()
                .add()
                .v6()
                .table_id(iface.table_id as u32)
                .fw_mark(iface.fwmark)
                .priority(100)
                .action(RuleAction::ToTable);
            rule.message_mut()
                .attributes
                .push(RuleAttribute::Protocol(RouteProtocol::from(OWNER)));
            rule.execute().await?;
        }

        Ok(())
    }

    async fn cleanup_routing_for(interfaces: &[InterfaceConfig]) -> anyhow::Result<()> {
        let (conn, handle, _) = new_connection()?;
        tokio::spawn(conn);

        for version in [IpVersion::V4, IpVersion::V6] {
            let mut rules = handle.rule().get(version).execute();
            while let Some(rule) = rules.try_next().await? {
                if let Some(mark) = rule.attributes.iter().find_map(|attr| match attr {
                    RuleAttribute::FwMark(m) => Some(*m),
                    _ => None,
                }) && rule.attributes.contains(&RuleAttribute::Priority(100))
                    && rule
                        .attributes
                        .contains(&RuleAttribute::Protocol(RouteProtocol::from(OWNER)))
                    && interfaces
                        .iter()
                        .any(|iface| iface.fwmark == mark && iface.table_id == rule.header.table)
                {
                    handle.rule().del(rule).execute().await?;
                }
            }
        }

        Ok(())
    }

    // Only formatted IPs, integer fields and validated kernel interface names
    // are interpolated. Each script is one atomic nft transaction.
    fn rules(interfaces: &[InterfaceConfig], init: bool) -> anyhow::Result<String> {
        let mut s = String::new();
        if init {
            writeln!(s, "add table {TABLE}")?;
            writeln!(s, "add map {TABLE} policy_to_mark {{ type mark : mark; }}")?;
            for (v, addr) in [(4, "ipv4_addr"), (6, "ipv6_addr")] {
                writeln!(
                    s,
                    "add map {TABLE} fake_to_real_v{v} {{ type {addr} : {addr}; }}"
                )?;
                writeln!(
                    s,
                    "add map {TABLE} fake_to_policy_v{v} {{ type {addr} : mark; }}"
                )?;
            }
            for name in ["fakeip", "subnet"] {
                writeln!(s, "add counter {TABLE} cnt_steering_{name}")?;
            }
            Self::append_policy_lookup(&mut s, true)?;
        }
        for (chain, kind, hook, prio) in [
            ("mangle_prerouting", "filter", "prerouting", -150),
            ("mangle_output", "route", "output", -150),
            ("output", "nat", "output", -100),
            ("prerouting", "nat", "prerouting", -100),
            ("postrouting", "nat", "postrouting", 100),
            ("forward", "filter", "forward", 100),
            ("check_egress", "filter", "postrouting", 0),
        ] {
            if init {
                writeln!(
                    s,
                    "add chain {TABLE} {chain} {{ type {kind} hook {hook} priority {prio}; policy accept; }}"
                )?;
            } else {
                writeln!(s, "flush chain {TABLE} {chain}")?;
            }
        }
        for i in interfaces {
            let name = &i.name;
            anyhow::ensure!(
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c)),
                "Bad interface name"
            );
            // An empty policy table falls through to the main table. Reject
            // that path before SNAT, including packets from existing flows.
            for chain in ["forward", "check_egress"] {
                let guard = format!(
                    "add rule {TABLE} {chain} ct direction original ct mark {} meta mark {} oifname != \"{name}\"",
                    i.fwmark, i.fwmark
                );
                if chain == "check_egress" {
                    writeln!(s, "{guard} drop")?;
                    continue;
                }
                writeln!(s, "{guard} meta l4proto tcp reject with tcp reset")?;
                writeln!(s, "{guard} reject with icmpx type no-route")?;
            }
            for v in [4, 6] {
                for dir in ["rx", "tx"] {
                    writeln!(s, "add counter {TABLE} cnt_v{v}_{dir}_{name}")?;
                }
                writeln!(
                    s,
                    "add rule {TABLE} mangle_prerouting meta nfproto ipv{v} ct direction reply ct mark {} counter name \"cnt_v{v}_rx_{name}\"",
                    i.fwmark
                )?;
            }
        }
        for chain in ["mangle_prerouting", "mangle_output"] {
            let rule = format!("add rule {TABLE} {chain}");
            writeln!(s, "{rule} ct direction reply return")?;
            for i in interfaces {
                // Preserve original SNAT and routing for established connections.
                writeln!(
                    s,
                    "{rule} meta mark 0 ct mark {} meta mark set ct mark",
                    i.fwmark
                )?;
            }
            writeln!(s, "{rule} meta mark 0 jump lookup_policy")?;
            for v in [4, 6] {
                for i in interfaces {
                    writeln!(
                        s,
                        "{rule} meta nfproto ipv{v} ct mark {} meta mark {} counter name \"cnt_v{v}_tx_{}\"",
                        i.fwmark, i.fwmark, i.name
                    )?;
                }
            }
        }
        for (v, ip) in [(4, "ip"), (6, "ip6")] {
            for chain in ["prerouting", "output"] {
                writeln!(
                    s,
                    "add rule {TABLE} {chain} dnat {ip} to {ip} daddr map @fake_to_real_v{v}"
                )?;
            }
            for i in interfaces {
                let nat = if let Some(addr) = if v == 4 { i.ipv4_snat } else { i.ipv6_snat } {
                    format!("{ip} saddr != {addr} snat {ip} to {addr}")
                } else {
                    "masquerade".into()
                };
                writeln!(
                    s,
                    "add rule {TABLE} postrouting meta nfproto ipv{v} meta mark {} oifname \"{}\" {nat}",
                    i.fwmark, i.name
                )?;
            }
        }
        for i in interfaces {
            if let Some(mss) = i.tcp_mss_clamp {
                for chain in ["forward", "mangle_output"] {
                    writeln!(
                        s,
                        "add rule {TABLE} {chain} meta mark {} tcp flags & syn == syn tcp option maxseg size > {mss} tcp option maxseg size set {mss}",
                        i.fwmark
                    )?;
                }
            }
        }
        Ok(s)
    }

    // Rebuilding a live interval map in place can transiently match addresses
    // outside its ranges. Even one false hit persists through ct mark restore.
    // Replace both maps and their only references in the same nft transaction.
    fn append_policy_lookup(s: &mut String, init: bool) -> anyhow::Result<()> {
        if init {
            writeln!(s, "add chain {TABLE} lookup_policy")?;
        } else {
            writeln!(s, "flush chain {TABLE} lookup_policy")?;
        }
        for (v, addr) in [(4, "ipv4_addr"), (6, "ipv6_addr")] {
            if !init {
                writeln!(s, "delete map {TABLE} subnet_to_policy_v{v}")?;
            }
            writeln!(
                s,
                "add map {TABLE} subnet_to_policy_v{v} {{ type {addr} : mark; flags interval; }}"
            )?;
        }
        for (v, ip) in [(4, "ip"), (6, "ip6")] {
            for (map, counter) in [("fake", "fakeip"), ("subnet", "subnet")] {
                writeln!(
                    s,
                    "add rule {TABLE} lookup_policy meta mark 0 {ip} daddr @{map}_to_policy_v{v} counter name cnt_steering_{counter} meta mark set {ip} daddr map @{map}_to_policy_v{v} meta mark set meta mark map @policy_to_mark ct mark set meta mark"
                )?;
            }
        }
        Ok(())
    }

    fn append_marks(&self, s: &mut String, marks: &HashMap<u32, u32>) -> anyhow::Result<()> {
        let current = self.policy_marks.read().unwrap();
        for (&key, &mark) in marks {
            if current.get(&key) == Some(&mark) {
                continue;
            }
            if current.contains_key(&key) {
                writeln!(s, "delete element {TABLE} policy_to_mark {{ {key} }}")?;
            }
            writeln!(s, "add element {TABLE} policy_to_mark {{ {key} : {mark} }}")?;
        }
        Ok(())
    }
}
#[async_trait]
impl RouteController for NetworkManager {
    async fn install(&self, entries: &[Mapping]) -> anyhow::Result<()> {
        // Family workers own disjoint maps. Only a missing policy requires the policy lock.
        let mut s = String::new();
        let mut missing = HashMap::new();
        for m in entries {
            let key = m.policy.nft_key()?;
            if !self.policy_marks.read().unwrap().contains_key(&key) {
                missing.insert(key, m.mark);
            }
            let v = if m.fake.is_ipv4() { 4 } else { 6 };
            for (name, value) in [("real", m.real.to_string()), ("policy", key.to_string())] {
                if m.replace {
                    writeln!(
                        s,
                        "delete element {TABLE} fake_to_{name}_v{v} {{ {} }}",
                        m.fake
                    )?;
                }
                writeln!(
                    s,
                    "add element {TABLE} fake_to_{name}_v{v} {{ {} : {value} }}",
                    m.fake
                )?;
            }
        }
        if missing.is_empty() {
            return apply(s).await;
        }
        let _guard = self.nft_update_lock.lock().await;
        missing.retain(|key, _| !self.policy_marks.read().unwrap().contains_key(key));
        self.append_marks(&mut s, &missing)?;
        apply(s).await?;
        self.policy_marks.write().unwrap().extend(missing);
        Ok(())
    }

    async fn expire(&self, ips: &[std::net::IpAddr]) -> anyhow::Result<()> {
        let mut script = String::new();
        for ip in ips {
            let v = if ip.is_ipv4() { 4 } else { 6 };
            for name in ["real", "policy"] {
                writeln!(
                    script,
                    "delete element {TABLE} fake_to_{name}_v{v} {{ {ip} }}"
                )?;
            }
        }
        apply(script).await
    }

    async fn prune(&self, active: &HashSet<u32>) -> anyhow::Result<()> {
        let _guard = self.nft_update_lock.lock().await;
        let mut s = String::new();
        for key in self
            .policy_marks
            .read()
            .unwrap()
            .keys()
            .filter(|k| !active.contains(k))
        {
            writeln!(s, "delete element {TABLE} policy_to_mark {{ {key} }}")?;
        }
        apply(s).await?;
        self.policy_marks
            .write()
            .unwrap()
            .retain(|k, _| active.contains(k));
        Ok(())
    }

    async fn set_policy_mark(&self, id: PolicyId, mark: u32) -> anyhow::Result<()> {
        let _guard = self.nft_update_lock.lock().await;
        let marks = HashMap::from([(id.nft_key()?, mark)]);
        let mut s = String::new();
        self.append_marks(&mut s, &marks)?;
        apply(s).await?;
        self.policy_marks.write().unwrap().extend(marks);
        Ok(())
    }

    async fn update_interfaces(&self, interfaces: Vec<InterfaceConfig>) -> anyhow::Result<()> {
        let _guard = self.nft_update_lock.lock().await;
        let old = self.interfaces();
        if interfaces == old {
            return Ok(());
        }
        let diff = |a: &[InterfaceConfig], b: &[InterfaceConfig]| {
            a.iter()
                .filter(|i| {
                    !b.iter()
                        .any(|j| i.fwmark == j.fwmark && i.table_id == j.table_id)
                })
                .cloned()
                .collect::<Vec<_>>()
        };
        let add = diff(&interfaces, &old);
        let remove = diff(&old, &interfaces);
        let mut script = Self::rules(&interfaces, false)?;
        for iface in old
            .iter()
            .filter(|o| !interfaces.iter().any(|i| i.name == o.name))
        {
            for base in ["cnt_v4_tx", "cnt_v4_rx", "cnt_v6_tx", "cnt_v6_rx"] {
                writeln!(script, "delete counter {TABLE} {base}_{}", iface.name)?;
            }
        }
        if let Err(e) = async {
            Self::add_routing_rules_for(&add).await?;
            Self::cleanup_routing_for(&remove).await?;
            apply(script).await
        }
        .await
        {
            Self::cleanup_routing_for(&add).await?;
            Self::cleanup_routing_for(&remove).await?;
            Self::add_routing_rules_for(&remove).await?;
            return Err(e);
        }
        *self.interfaces.write().unwrap() = interfaces;
        Ok(())
    }

    async fn cleanup(&self) -> anyhow::Result<()> {
        let _guard = self.nft_update_lock.lock().await;
        let status = apply(format!("add table {TABLE}\ndelete table {TABLE}\n")).await;
        Self::cleanup_routing_for(&self.interfaces()).await?;
        status
    }

    async fn fetch_metrics(&self) -> anyhow::Result<()> {
        counters::publish(&self.nft_table_name).await
    }

    async fn sync_policies(
        &self,
        subnets: Vec<(String, i64, PolicyId)>,
        marks: std::collections::HashMap<u32, u32>,
    ) -> anyhow::Result<()> {
        let (mut s, marks) = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
            let mut v4 = vec![];
            let mut v6 = vec![];

            for (subnet, priority, id) in subnets {
                let key = id.nft_key()?;

                match subnet.parse::<IpNet>()? {
                    IpNet::V4(n) => v4.push((n, key, priority)),
                    IpNet::V6(n) => v6.push((n, key, priority)),
                }
            }
            let mut s = String::new();
            Self::append_policy_lookup(&mut s, false)?;
            for (v, entries) in [
                (4, resolve_subnets::<u32>(v4)),
                (6, resolve_subnets::<u128>(v6)),
            ] {
                for chunk in entries.chunks(1000) {
                    let values = chunk
                        .iter()
                        .map(|(n, k)| format!("{n} : {k}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    writeln!(
                        s,
                        "add element {TABLE} subnet_to_policy_v{v} {{ {values} }}"
                    )?;
                }
            }
            Ok((s, marks))
        })
        .await??;
        let _guard = self.nft_update_lock.lock().await;
        self.append_marks(&mut s, &marks)?;
        apply(s).await?;
        self.policy_marks.write().unwrap().extend(marks);
        Ok(())
    }
}
