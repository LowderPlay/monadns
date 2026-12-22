use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct DomainRule {
    /// Existing clients may omit this field to keep the current state.
    pub enabled: Option<bool>,
    pub id: Option<i64>,
    pub domain: String,
    pub include_subdomains: bool,
    pub interface: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct DomainList {
    pub id: Option<i64>,
    pub url: String,
    pub update_interval_seconds: i64,
    pub include_subdomains: bool,
    pub last_updated: Option<DateTime<Utc>>,
    pub interface: Option<String>,
    pub priority: i64,
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct IpRule {
    /// Existing clients may omit this field to keep the current state.
    pub enabled: Option<bool>,
    pub id: Option<i64>,
    pub subnet: String,
    pub interface: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct IpList {
    pub id: Option<i64>,
    pub url: String,
    pub update_interval_seconds: i64,
    pub last_updated: Option<DateTime<Utc>>,
    pub interface: Option<String>,
    pub priority: i64,
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct GeoSource {
    pub id: Option<i64>,
    pub url: String,
    pub r#type: String, // 'geosite' or 'geoip'
    pub update_interval_seconds: i64,
    pub last_updated: Option<DateTime<Utc>>,
}

pub fn domain_name(value: &str) -> anyhow::Result<String> {
    let value = value.trim().trim_end_matches('.');
    anyhow::ensure!(
        !value.is_empty()
            && value.len() <= 253
            && value.split('.').all(|l| !l.is_empty()
                && l.len() <= 63
                && l.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')),
        "Invalid domain name"
    );
    Ok(value.to_ascii_lowercase())
}
pub fn subnet_name(value: &str) -> anyhow::Result<String> {
    let value = value.trim();
    let net = match value.parse::<ipnet::IpNet>() {
        Ok(net) => net,
        Err(_) => ipnet::IpNet::from(value.parse::<std::net::IpAddr>()?),
    };
    Ok(net.trunc().to_string())
}
pub fn validate_source(url: &str, kind: &str, interval: i64) -> anyhow::Result<()> {
    let parsed = reqwest::Url::parse(url)?;
    anyhow::ensure!(
        interval > 0
            && parsed.host_str().is_some()
            && (matches!(parsed.scheme(), "http" | "https")
                || (kind == "domain" && url.starts_with("geosite://"))
                || (kind == "subnet" && url.starts_with("geoip://"))),
        "Invalid source URL or update interval"
    );
    Ok(())
}

pub enum Policy {
    DomainRule(DomainRule),
    IpRule(IpRule),
    DomainList(DomainList),
    IpList(IpList),
}

impl Policy {
    pub fn interface(&self) -> Option<&str> {
        match self {
            Self::DomainRule(rule) => rule.interface.as_deref(),
            Self::IpRule(rule) => rule.interface.as_deref(),
            Self::DomainList(list) => list.interface.as_deref(),
            Self::IpList(list) => list.interface.as_deref(),
        }
    }
}

/// A normalized subnet and the policy that wins for this exact network.
pub struct SubnetPolicy {
    pub subnet: String,
    pub interface: Option<String>,
    pub priority: i64,
    pub id: super::PolicyId,
}

impl SubnetPolicy {
    // Lists start at zero and decrease with their position.
    pub const RULE_PRIORITY: i64 = 1_000_000;
}
