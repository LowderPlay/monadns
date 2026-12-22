use super::*;
async fn database() -> SqliteRepository {
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    SqliteRepository {
        pool,
        sync_lock: Default::default(),
    }
}
fn list(url: &str) -> DomainList {
    DomainList {
        id: None,
        url: url.into(),
        interface: None,
        include_subdomains: true,
        update_interval_seconds: 60,
        last_updated: None,
        priority: 0,
    }
}
#[tokio::test]
async fn stable_ids_and_case_insensitive_rules() -> anyhow::Result<()> {
    let db = database().await;
    let mut tx = db.pool.begin().await?;
    let id = db.add_rule(&mut tx, "Example.ORG.", true, None).await?;
    tx.commit().await?;
    assert_eq!(
        db.should_intercept("Sub.example.org.")
            .await?
            .unwrap()
            .policy_id,
        PolicyId::DomainRule(id)
    );
    db.remove_rule("EXAMPLE.ORG").await?;
    let mut tx = db.pool.begin().await?;
    assert_ne!(db.add_rule(&mut tx, "other.org", false, None).await?, id);
    let a = db.add_ip_rule(&mut tx, "192.0.2.3/24", None).await?;
    assert_eq!(a, db.add_ip_rule(&mut tx, "192.0.2.0/24", None).await?);
    tx.commit().await?;
    assert_eq!(db.list_ip_rules().await?.len(), 1);
    db.pool.close().await;
    assert!(db.should_intercept("other.org").await.is_err());
    Ok(())
}
#[tokio::test]
async fn failed_sync_keeps_valid_entries_and_timestamp() -> anyhow::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let db = database().await;
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", server.local_addr()?);
    tokio::spawn(async move {
        for (code, body) in [
            ("200 OK", "Example.org"),
            ("503 Unavailable", "oops"),
            ("200 OK", "<html>invalid</html>"),
        ] {
            let (mut stream, _) = server.accept().await.unwrap();
            let _ = stream.read(&mut [0; 4096]).await.unwrap();
            stream
                .write_all(
                    format!(
                        "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        }
    });
    let mut tx = db.pool.begin().await?;
    let id = db.save_list(&mut tx, list(&url)).await?.0;
    tx.commit().await?;
    db.sync_list::<DomainList>(id).await?;
    let before = db.lists::<DomainList>().await?[0].last_updated.unwrap();
    for _ in 0..2 {
        assert!(db.sync_list::<DomainList>(id).await.is_err());
        assert_eq!(db.get_all_domains().await?, ["example.org"]);
        assert_eq!(
            db.lists::<DomainList>().await?[0].last_updated,
            Some(before)
        );
    }
    Ok(())
}
#[tokio::test]
async fn geo_matching_and_order_survive_edits() -> anyhow::Result<()> {
    let db = database().await;
    let mut tx = db.pool.begin().await?;
    let first = db.save_list(&mut tx, list("https://example.org")).await?.0;
    let second = db.save_list(&mut tx, list("https://example.com")).await?.0;
    sqlx::query("INSERT INTO list_domains VALUES ('previous.org',?)")
        .bind(first)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO geo_sources VALUES(1,'https://example.net','geosite',60,NULL)")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO geosite_data VALUES(1,'EXAMPLE','partial',0),(1,'EXAMPLE','suffix.org',2),(1,'EXAMPLE','exact.org',3)").execute(&mut *tx).await?;
    tx.commit().await?;
    db.reorder_lists::<DomainList>(vec![second, first]).await?;
    let mut tx = db.pool.begin().await?;
    let mut updated = list("geosite://example");
    updated.id = Some(first);
    db.save_list(&mut tx, updated).await?;
    let last = db.save_list(&mut tx, list("https://third.org")).await?.0;
    tx.commit().await?;
    db.sync_list::<DomainList>(first).await?;
    assert_eq!(
        db.lists::<DomainList>()
            .await?
            .iter()
            .map(|l| l.id.unwrap())
            .collect::<Vec<_>>(),
        [second, first, last]
    );
    for name in ["apartial.org", "sub.suffix.org", "exact.org"] {
        assert!(db.should_intercept(name).await?.is_some(), "{name}");
    }
    for name in ["previous.org", "sub.exact.org"] {
        assert!(db.should_intercept(name).await?.is_none());
    }
    Ok(())
}

#[tokio::test]
async fn ip_list_edits_invalidate_cache_only_when_url_changes() -> anyhow::Result<()> {
    let db = database().await;
    let list = IpList {
        id: None,
        url: "https://example.org/ips".into(),
        update_interval_seconds: 60,
        last_updated: None,
        interface: None,
        priority: 0,
    };
    let pending = db.stage_policy(Policy::IpList(list)).await?;
    assert!(pending.needs_sync);
    let id = pending.id.raw_id();
    pending.commit().await?;
    sqlx::query("INSERT INTO list_ips (subnet, list_id) VALUES ('192.0.2.0/24', ?)")
        .bind(id)
        .execute(&db.pool)
        .await?;
    sqlx::query("UPDATE ip_lists SET last_updated=? WHERE id=?")
        .bind(Utc::now())
        .bind(id)
        .execute(&db.pool)
        .await?;

    let mut list = db.lists::<IpList>().await?.remove(0);
    list.interface = Some("wan".into());
    let pending = db.stage_policy(Policy::IpList(list)).await?;
    assert!(!pending.needs_sync);
    assert_eq!(pending.id, PolicyId::IpList(id));
    pending.commit().await?;
    let mut list = db.lists::<IpList>().await?.remove(0);
    assert!(list.last_updated.is_some());
    assert_eq!(list.interface.as_deref(), Some("wan"));
    assert_eq!(db.get_all_subnets().await?.len(), 1);

    list.url = "https://example.org/replacement".into();
    let pending = db.stage_policy(Policy::IpList(list)).await?;
    assert!(pending.needs_sync);
    pending.commit().await?;
    assert!(db.lists::<IpList>().await?[0].last_updated.is_none());
    assert!(db.get_all_subnets().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn dropping_a_staged_policy_rolls_back_the_write() -> anyhow::Result<()> {
    let db = database().await;
    let pending = db
        .stage_policy(Policy::DomainList(list("https://example.org")))
        .await?;
    drop(pending);
    assert!(db.lists::<DomainList>().await?.is_empty());
    Ok(())
}
