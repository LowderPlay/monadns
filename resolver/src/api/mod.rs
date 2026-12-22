use crate::app::{Dashboard, Decision};
mod domains;
mod exports;
mod geo;
mod ips;

use crate::app::{App, PolicyChange};
use crate::config::{Config, FailoverMode, PatchConfig, UpstreamResolverConfig};
use crate::domain::Policy;
use crate::domain::{DomainList, DomainRule, GeoSource, IpList, IpRule};
use crate::health_check::InterfaceHealthStatus;
use axum::{
    Json, Router,
    extract::{Path, Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use axum_embed::ServeEmbed;
use domains::*;
use exports::*;
use frontend::FrontendDist;
use geo::*;
use ips::*;

use serde::Serialize;
use std::sync::{Arc, LazyLock};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_swagger_ui::SwaggerUi;

#[derive(Serialize, ToSchema)]
pub struct AvailableGeoOptions {
    pub geosite: Vec<String>,
    pub geoip: Vec<String>,
}

#[derive(Debug)]
struct ApiError(StatusCode, String);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({"error":self.1}))).into_response()
    }
}
impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        let status = match &e {
            sqlx::Error::RowNotFound => StatusCode::NOT_FOUND,
            sqlx::Error::Database(d) if d.is_unique_violation() => StatusCode::CONFLICT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self(status, e.to_string())
    }
}
impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        if e.is::<crate::error::InitialSyncFailed>() {
            return Self(StatusCode::BAD_GATEWAY, e.to_string());
        }
        if e.is::<sqlx::Error>() {
            return e.downcast::<sqlx::Error>().unwrap().into();
        }
        let message = e.to_string();
        let status = if e.is::<crate::error::RecordNotFound>() {
            StatusCode::NOT_FOUND
        } else if e.is::<std::io::Error>()
            || e.is::<crate::error::NftFailure>()
            || e.is::<rtnetlink::Error>()
        {
            StatusCode::INTERNAL_SERVER_ERROR
        } else {
            StatusCode::BAD_REQUEST
        };
        Self(status, message)
    }
}
#[derive(OpenApi)]
#[openapi(
    paths(
        version, dashboard, test_rule,
        get_config, patch_config, get_interface_health,
        list_domain_rules, add_domain_rule, remove_domain_rule,
        list_domain_lists, add_domain_list, remove_domain_list, sync_domain_list, reorder_domain_lists,
        list_ip_rules, add_ip_rule, remove_ip_rule,
        list_ip_lists, add_ip_list, remove_ip_list, sync_ip_list, reorder_ip_lists,
        list_geo_sources, add_geo_source, remove_geo_source, sync_geo_source, get_geo_options,
        export_domains, export_ips
    ),
    components(schemas(Config, FailoverMode, PatchConfig, UpstreamResolverConfig, DomainRule, DomainList, IpRule, IpList, GeoSource, AvailableGeoOptions, InterfaceHealthStatus)),
    modifiers(&SecurityAddon),
    security(
        ("api_key" = [])
    ),
    servers(
        (url = "/api")
    )
)]
pub struct ApiDoc;

struct SecurityAddon;

impl utoipa::Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "api_key",
                utoipa::openapi::security::SecurityScheme::ApiKey(
                    utoipa::openapi::security::ApiKey::Header(
                        utoipa::openapi::security::ApiKeyValue::new("X-Api-Key"),
                    ),
                ),
            );
        }
    }
}

static API_PASSWORD: LazyLock<Option<String>> = LazyLock::new(|| {
    let password = std::env::var("MONADNS_API_PASSWORD")
        .ok()
        .filter(|p| !p.is_empty());
    if password.is_none() {
        log::warn!("MONADNS_API_PASSWORD not set, API is open!");
    }

    password
});

async fn auth_middleware(req: Request, next: Next) -> Response {
    if let Some(expected) = &*API_PASSWORD {
        let auth_header = req.headers().get("X-Api-Key").and_then(|h| h.to_str().ok());
        if auth_header != Some(expected) {
            return (StatusCode::UNAUTHORIZED, "Invalid API Key").into_response();
        }
    }

    // Complete policy transactions even if the HTTP client disconnects.
    if req.method() == axum::http::Method::POST {
        return tokio::spawn(async move { next.run(req).await })
            .await
            .unwrap_or_else(|e| {
                ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
            });
    }
    next.run(req).await
}

pub fn create_router(app: Arc<App>) -> Router {
    let (api_routes, openapi) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .route("/version", get(version))
        .route("/dashboard", get(dashboard))
        .route("/rules/test", post(test_rule))
        .route("/config", get(get_config).patch(patch_config))
        .route("/health/interfaces", get(get_interface_health))
        .route("/domains", get(list_domain_rules).post(add_domain_rule))
        .route("/domains/{domain}", delete(remove_domain_rule))
        .route("/lists", get(list_domain_lists).post(add_domain_list))
        .route("/lists/reorder", post(reorder_domain_lists))
        .route("/lists/{id}", delete(remove_domain_list))
        .route("/lists/{id}/sync", post(sync_domain_list))
        .route("/ips", get(list_ip_rules).post(add_ip_rule))
        .route("/ips/{*subnet}", delete(remove_ip_rule))
        .route("/ip-lists", get(list_ip_lists).post(add_ip_list))
        .route("/ip-lists/reorder", post(reorder_ip_lists))
        .route("/ip-lists/{id}", delete(remove_ip_list))
        .route("/ip-lists/{id}/sync", post(sync_ip_list))
        .route("/geo-sources", get(list_geo_sources).post(add_geo_source))
        .route("/geo-sources/{id}", delete(remove_geo_source))
        .route("/geo-sources/{id}/sync", post(sync_geo_source))
        .route("/geo-options", get(get_geo_options))
        .with_state(app.clone())
        .split_for_parts();

    let export_routes = Router::new()
        .route("/domains.lst", get(export_domains))
        .route("/ips.lst", get(export_ips))
        .with_state(app);

    let serve_assets = ServeEmbed::<FrontendDist>::new();

    let api_routes = api_routes.layer(middleware::from_fn(auth_middleware));

    Router::new()
        .nest("/api", api_routes)
        .nest("/api/export", export_routes)
        .merge(SwaggerUi::new("/swagger").url("/api-docs/openapi.json", openapi))
        .fallback_service(serve_assets)
}

/// Get current interface health check status
#[utoipa::path(
    get,
    path = "/health/interfaces",
    responses(
        (status = 200, description = "Interface health check status", body = [InterfaceHealthStatus])
    )
)]
async fn get_interface_health(State(app): State<Arc<App>>) -> Json<Vec<InterfaceHealthStatus>> {
    Json(app.interface_health_statuses())
}

/// Get current configuration
#[utoipa::path(
    get,
    path = "/config",
    responses(
        (status = 200, description = "Current configuration", body = Config)
    )
)]
async fn get_config(State(app): State<Arc<App>>) -> Json<Config> {
    Json((*app.current_config()).clone())
}

/// Patch configuration
#[utoipa::path(
    patch,
    path = "/config",
    request_body = PatchConfig,
    responses(
        (status = 200, description = "Configuration updated", body = String),
        (status = 500, description = "Failed to update configuration", body = String)
    )
)]
async fn patch_config(
    State(app): State<Arc<App>>,
    Json(patch): Json<PatchConfig>,
) -> Result<Json<String>, ApiError> {
    tokio::spawn(async move { app.patch_config(patch).await })
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json("Config updated".into()))
}

/// Release version of the running resolver.
#[utoipa::path(get, path="/version", responses((status=200, body=String)))]
async fn version() -> Json<&'static str> {
    Json(env!("CARGO_PKG_VERSION"))
}

#[utoipa::path(get, path="/dashboard", responses((status=200, body=Dashboard)))]
async fn dashboard(State(app): State<Arc<App>>) -> Result<Json<Dashboard>, ApiError> {
    Ok(Json(app.dashboard().await?))
}

#[derive(serde::Deserialize, ToSchema)]
struct TestInput {
    value: String,
}

/// Evaluate a domain or IP against current policies without resolving it.
#[utoipa::path(post, path="/rules/test", request_body=TestInput, responses((status=200, body=Option<Decision>)))]
async fn test_rule(
    State(app): State<Arc<App>>,
    Json(input): Json<TestInput>,
) -> Result<Json<Option<Decision>>, ApiError> {
    Ok(Json(app.test_rule(&input.value).await?))
}
