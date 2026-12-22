use super::*;

impl Config {
    pub fn get_path() -> PathBuf {
        std::env::var("MONADNS_CONFIG_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/opt/monadns/config.toml"))
    }

    pub fn load() -> anyhow::Result<Self> {
        let path = Self::get_path();
        if !path.exists() {
            info!("Config file not found at {:?}, creating default", path);
            let config = Self::default();
            config.save()?;
            return Ok(config);
        }

        let content = std::fs::read_to_string(&path)?;
        let document = toml::from_str::<toml::Value>(&content)?;
        let failover_interfaces_configured = document.get("failover_interfaces").is_some();
        let mut config: Config = toml::from_str(&content)?;
        if document.get("default_interface").is_none() {
            config.default_interface.clear();
        }
        if document.get("interfaces").is_none() {
            config.interfaces.clear();
            let name = config.iface.clone().unwrap_or_else(|| "wg0".to_string());
            config.interfaces.push(InterfaceConfig {
                name: name.clone(),
                table_id: config.table_id.unwrap_or(100),
                tcp_mss_clamp: config.tcp_mss_clamp,
                ipv4_snat: config.ipv4_snat,
                ipv6_snat: config.ipv6_snat,
                ..InterfaceConfig::default()
            });
            if config.default_interface.is_empty() {
                config.default_interface = name;
            }
        } else if !config.interfaces.is_empty() && config.default_interface.is_empty() {
            config.default_interface = config.interfaces[0].name.clone();
        }
        if !failover_interfaces_configured {
            config.failover_interfaces = config
                .interfaces
                .iter()
                .map(|interface| interface.name.clone())
                .collect();
        }

        config.validate()?;
        Ok(config)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::get_path();
        if let Some(parent) = path.parent()
            && !parent.exists()
        {
            std::fs::create_dir_all(parent)?;
        }

        let content = toml::to_string_pretty(self)?;
        use std::io::Write;
        let mut tmp = tempfile::NamedTempFile::new_in(
            path.parent().unwrap_or_else(|| std::path::Path::new(".")),
        )?;
        if let Ok(meta) = path.metadata() {
            tmp.as_file().set_permissions(meta.permissions())?;
        }
        tmp.write_all(content.as_bytes())?;
        tmp.as_file().sync_all()?;
        tmp.persist(&path).map_err(|e| e.error)?;
        info!("Config saved to {:?}", path);
        Ok(())
    }

    pub fn get_db_path() -> PathBuf {
        std::env::var("MONADNS_DB_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/opt/monadns/db.sqlite"))
    }

    pub fn get_dns_bind() -> String {
        std::env::var("MONADNS_DNS_BIND").unwrap_or_else(|_| "[::]:5553".to_string())
    }

    pub fn get_http_bind() -> String {
        std::env::var("MONADNS_HTTP_BIND").unwrap_or_else(|_| "[::1]:8080".to_string())
    }

    pub fn get_metrics_bind() -> Option<String> {
        std::env::var("MONADNS_METRICS_BIND").ok()
    }
}
