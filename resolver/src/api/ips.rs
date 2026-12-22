use super::*;

/// List all IP rules
#[utoipa::path(
    get,
    path = "/ips",
    responses(
        (status = 200, description = "List of IP rules", body = [IpRule])
    )
)]
pub(super) async fn list_ip_rules(
    State(app): State<Arc<App>>,
) -> Result<Json<Vec<IpRule>>, ApiError> {
    Ok(Json(app.repository().list_ip_rules().await?))
}

/// Add or update an IP rule
#[utoipa::path(
    post,
    path = "/ips",
    request_body = IpRule,
    responses(
        (status = 200, description = "IP rule added or updated", body = String),
        (status = 500, description = "Failed to add IP rule", body = String)
    )
)]
pub(super) async fn add_ip_rule(
    State(app): State<Arc<App>>,
    Json(rule): Json<IpRule>,
) -> Result<Json<String>, ApiError> {
    app.save_policy(Policy::IpRule(rule)).await?;
    Ok(Json("IP rule added".to_string()))
}

/// Remove an IP rule
#[utoipa::path(
    delete,
    path = "/ips/{subnet}",
    params(
        ("subnet" = String, Path, description = "Subnet to remove")
    ),
    responses(
        (status = 200, description = "IP rule removed", body = String),
        (status = 500, description = "Failed to remove IP rule", body = String)
    )
)]
pub(super) async fn remove_ip_rule(
    State(app): State<Arc<App>>,
    Path(subnet): Path<String>,
) -> Result<Json<String>, ApiError> {
    app.change_policy(PolicyChange::RemoveIpRule(subnet))
        .await?;
    Ok(Json("IP rule removed".to_string()))
}

/// List all IP lists
#[utoipa::path(
    get,
    path = "/ip-lists",
    responses(
        (status = 200, description = "List of IP lists", body = [IpList])
    )
)]
pub(super) async fn list_ip_lists(
    State(app): State<Arc<App>>,
) -> Result<Json<Vec<IpList>>, ApiError> {
    Ok(Json(app.repository().lists::<IpList>().await?))
}

/// Add an IP list
#[utoipa::path(
    post,
    path = "/ip-lists",
    request_body = IpList,
    responses(
        (status = 200, description = "IP list added", body = String),
        (status = 500, description = "Failed to add IP list", body = String)
    )
)]
pub(super) async fn add_ip_list(
    State(app): State<Arc<App>>,
    Json(list): Json<IpList>,
) -> Result<Json<String>, ApiError> {
    let list_id = app.save_policy(Policy::IpList(list)).await?;
    Ok(Json(format!("IP list added with id {}", list_id)))
}

/// Remove an IP list
#[utoipa::path(
    delete,
    path = "/ip-lists/{id}",
    params(
        ("id" = i64, Path, description = "ID of the IP list to remove")
    ),
    responses(
        (status = 200, description = "IP list removed", body = String),
        (status = 500, description = "Failed to remove IP list", body = String)
    )
)]
pub(super) async fn remove_ip_list(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
) -> Result<Json<String>, ApiError> {
    app.change_policy(PolicyChange::RemoveIpList(id)).await?;
    Ok(Json("IP list removed".to_string()))
}

/// Reorder IP lists
#[utoipa::path(
    post,
    path = "/ip-lists/reorder",
    request_body = [i64],
    responses(
        (status = 200, description = "IP lists reordered", body = String),
        (status = 500, description = "Failed to reorder IP lists", body = String)
    )
)]
pub(super) async fn reorder_ip_lists(
    State(app): State<Arc<App>>,
    Json(ids): Json<Vec<i64>>,
) -> Result<Json<String>, ApiError> {
    app.change_policy(PolicyChange::ReorderIpLists(ids)).await?;
    Ok(Json("IP lists reordered".to_string()))
}

/// Sync an IP list
#[utoipa::path(
    post,
    path = "/ip-lists/{id}/sync",
    params(
        ("id" = i64, Path, description = "ID of the IP list to sync")
    ),
    responses(
        (status = 200, description = "IP list sync complete", body = String),
        (status = 500, description = "Failed to sync IP list", body = String)
    )
)]
pub(super) async fn sync_ip_list(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
) -> Result<Json<String>, ApiError> {
    app.repository()
        .sync_list::<IpList>(id)
        .await
        .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json("Sync complete".into()))
}
