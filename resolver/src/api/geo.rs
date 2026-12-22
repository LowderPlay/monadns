use super::*;

/// List all geo sources
#[utoipa::path(
    get,
    path = "/geo-sources",
    responses(
        (status = 200, description = "List of geo sources", body = [GeoSource])
    )
)]
pub(super) async fn list_geo_sources(
    State(app): State<Arc<App>>,
) -> Result<Json<Vec<GeoSource>>, ApiError> {
    Ok(Json(app.repository().list_geo_sources().await?))
}

/// Add a geo source
#[utoipa::path(
    post,
    path = "/geo-sources",
    request_body = GeoSource,
    responses(
        (status = 200, description = "Geo source added", body = String),
        (status = 500, description = "Failed to add geo source", body = String)
    )
)]
pub(super) async fn add_geo_source(
    State(app): State<Arc<App>>,
    Json(source): Json<GeoSource>,
) -> Result<Json<String>, ApiError> {
    let source_id = app.add_geo_source(source).await?;
    Ok(Json(format!("Geo source added with id {}", source_id)))
}

/// Remove a geo source
#[utoipa::path(
    delete,
    path = "/geo-sources/{id}",
    params(
        ("id" = i64, Path, description = "ID of the geo source to remove")
    ),
    responses(
        (status = 200, description = "Geo source removed", body = String),
        (status = 500, description = "Failed to remove geo source", body = String)
    )
)]
pub(super) async fn remove_geo_source(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
) -> Result<Json<String>, ApiError> {
    app.change_policy(PolicyChange::RemoveGeoSource(id)).await?;
    Ok(Json("Geo source removed".to_string()))
}

/// Sync a geo source
#[utoipa::path(
    post,
    path = "/geo-sources/{id}/sync",
    params(
        ("id" = i64, Path, description = "ID of the geo source to sync")
    ),
    responses(
        (status = 200, description = "Geo source sync complete", body = String),
        (status = 500, description = "Failed to sync geo source", body = String)
    )
)]
pub(super) async fn sync_geo_source(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
) -> Result<Json<String>, ApiError> {
    app.repository()
        .sync_geo_source_by_id(id)
        .await
        .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json("Sync complete".into()))
}

/// Get available geosite and geoip categories
#[utoipa::path(
    get,
    path = "/geo-options",
    responses(
        (status = 200, description = "Available geo categories", body = AvailableGeoOptions)
    )
)]
pub(super) async fn get_geo_options(
    State(app): State<Arc<App>>,
) -> Result<Json<AvailableGeoOptions>, ApiError> {
    let geosite = app.repository().list_geosite_categories().await?;
    let geoip = app.repository().list_geoip_categories().await?;

    Ok(Json(AvailableGeoOptions { geosite, geoip }))
}
