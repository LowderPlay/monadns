use super::*;

/// List all domain rules
#[utoipa::path(
    get,
    path = "/domains",
    responses(
        (status = 200, description = "List of domain rules", body = [DomainRule])
    )
)]
pub(super) async fn list_domain_rules(
    State(app): State<Arc<App>>,
) -> Result<Json<Vec<DomainRule>>, ApiError> {
    Ok(Json(app.repository().list_rules().await?))
}

/// Add or update a domain rule
#[utoipa::path(
    post,
    path = "/domains",
    request_body = DomainRule,
    responses(
        (status = 200, description = "Domain rule added or updated", body = String),
        (status = 500, description = "Failed to add domain rule", body = String)
    )
)]
pub(super) async fn add_domain_rule(
    State(app): State<Arc<App>>,
    Json(rule): Json<DomainRule>,
) -> Result<Json<String>, ApiError> {
    app.save_policy(Policy::DomainRule(rule)).await?;
    Ok(Json("Domain rule added".to_string()))
}

/// Remove a domain rule
#[utoipa::path(
    delete,
    path = "/domains/{domain}",
    params(
        ("domain" = String, Path, description = "Domain to remove")
    ),
    responses(
        (status = 200, description = "Domain rule removed", body = String),
        (status = 500, description = "Failed to remove domain rule", body = String)
    )
)]
pub(super) async fn remove_domain_rule(
    State(app): State<Arc<App>>,
    Path(domain): Path<String>,
) -> Result<Json<String>, ApiError> {
    app.change_policy(PolicyChange::RemoveDomainRule(domain))
        .await?;
    Ok(Json("Domain rule removed".to_string()))
}

/// List all domain lists
#[utoipa::path(
    get,
    path = "/lists",
    responses(
        (status = 200, description = "List of domain lists", body = [DomainList])
    )
)]
pub(super) async fn list_domain_lists(
    State(app): State<Arc<App>>,
) -> Result<Json<Vec<DomainList>>, ApiError> {
    Ok(Json(app.repository().lists::<DomainList>().await?))
}

/// Add a domain list
#[utoipa::path(
    post,
    path = "/lists",
    request_body = DomainList,
    responses(
        (status = 200, description = "Domain list added", body = String),
        (status = 500, description = "Failed to add domain list", body = String)
    )
)]
pub(super) async fn add_domain_list(
    State(app): State<Arc<App>>,
    Json(list): Json<DomainList>,
) -> Result<Json<String>, ApiError> {
    let list_id = app.save_policy(Policy::DomainList(list)).await?;
    Ok(Json(format!("Domain list added with id {}", list_id)))
}

/// Remove a domain list
#[utoipa::path(
    delete,
    path = "/lists/{id}",
    params(
        ("id" = i64, Path, description = "ID of the domain list to remove")
    ),
    responses(
        (status = 200, description = "Domain list removed", body = String),
        (status = 500, description = "Failed to remove domain list", body = String)
    )
)]
pub(super) async fn remove_domain_list(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
) -> Result<Json<String>, ApiError> {
    app.change_policy(PolicyChange::RemoveDomainList(id))
        .await?;
    Ok(Json("Domain list removed".to_string()))
}

/// Reorder domain lists
#[utoipa::path(
    post,
    path = "/lists/reorder",
    request_body = [i64],
    responses(
        (status = 200, description = "Domain lists reordered", body = String),
        (status = 500, description = "Failed to reorder domain lists", body = String)
    )
)]
pub(super) async fn reorder_domain_lists(
    State(app): State<Arc<App>>,
    Json(ids): Json<Vec<i64>>,
) -> Result<Json<String>, ApiError> {
    app.change_policy(PolicyChange::ReorderDomainLists(ids))
        .await?;
    Ok(Json("Domain lists reordered".to_string()))
}

/// Sync a domain list
#[utoipa::path(
    post,
    path = "/lists/{id}/sync",
    params(
        ("id" = i64, Path, description = "ID of the domain list to sync")
    ),
    responses(
        (status = 200, description = "Domain list synced", body = String),
        (status = 500, description = "Failed to sync domain list", body = String)
    )
)]
pub(super) async fn sync_domain_list(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
) -> Result<Json<String>, ApiError> {
    app.repository()
        .sync_list::<DomainList>(id)
        .await
        .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json("Sync complete".into()))
}
