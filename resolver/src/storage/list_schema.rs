use super::*;
pub trait SyncableList: Send + Sync + for<'a> FromRow<'a, sqlx::sqlite::SqliteRow> + Unpin {
    fn interface(&self) -> Option<&str>;
    fn include_subdomains(&self) -> Option<bool> {
        None
    }
    fn id(&self) -> Option<i64>;
    fn url(&self) -> &str;
    fn update_interval_seconds(&self) -> i64;
    fn last_updated(&self) -> Option<DateTime<Utc>>;
    fn table_name() -> &'static str;
    fn entries_table_name() -> &'static str;
    fn entry_column_name() -> &'static str;
    fn process_line(line: &str) -> String;
}

impl SyncableList for DomainList {
    fn interface(&self) -> Option<&str> {
        self.interface.as_deref()
    }
    fn include_subdomains(&self) -> Option<bool> {
        Some(self.include_subdomains)
    }
    fn id(&self) -> Option<i64> {
        self.id
    }
    fn url(&self) -> &str {
        &self.url
    }
    fn update_interval_seconds(&self) -> i64 {
        self.update_interval_seconds
    }
    fn last_updated(&self) -> Option<DateTime<Utc>> {
        self.last_updated
    }
    fn table_name() -> &'static str {
        "domain_lists"
    }
    fn entries_table_name() -> &'static str {
        "list_domains"
    }
    fn entry_column_name() -> &'static str {
        "domain"
    }
    fn process_line(line: &str) -> String {
        line.trim().trim_end_matches('.').to_string()
    }
}

impl SyncableList for IpList {
    fn interface(&self) -> Option<&str> {
        self.interface.as_deref()
    }
    fn id(&self) -> Option<i64> {
        self.id
    }
    fn url(&self) -> &str {
        &self.url
    }
    fn update_interval_seconds(&self) -> i64 {
        self.update_interval_seconds
    }
    fn last_updated(&self) -> Option<DateTime<Utc>> {
        self.last_updated
    }
    fn table_name() -> &'static str {
        "ip_lists"
    }
    fn entries_table_name() -> &'static str {
        "list_ips"
    }
    fn entry_column_name() -> &'static str {
        "subnet"
    }
    fn process_line(line: &str) -> String {
        line.trim().to_string()
    }
}
