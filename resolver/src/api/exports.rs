use super::*;

/// Export all domains as a .lst file
#[utoipa::path(
    get,
    path = "/export/domains.lst",
    responses(
        (status = 200, description = "All enabled domains", body = String),
        (status = 403, description = "Export disabled", body = String)
    )
)]
pub(super) async fn export_domains(State(app): State<Arc<App>>) -> impl IntoResponse {
    let config = app.current_config();
    if !config.export_enabled {
        return (StatusCode::FORBIDDEN, "Export disabled").into_response();
    }

    text_export(app.repository().get_all_domains().await)
}

/// Export all IP subnets as a .lst file
#[utoipa::path(
    get,
    path = "/export/ips.lst",
    responses(
        (status = 200, description = "All enabled subnets", body = String),
        (status = 403, description = "Export disabled", body = String)
    )
)]
pub(super) async fn export_ips(State(app): State<Arc<App>>) -> impl IntoResponse {
    let config = app.current_config();
    if !config.export_enabled {
        return (StatusCode::FORBIDDEN, "Export disabled").into_response();
    }

    let subnets = app
        .repository()
        .get_all_subnets()
        .await
        .map(|policies| policies.into_iter().map(|policy| policy.subnet).collect());
    text_export(subnets)
}

fn text_export(entries: anyhow::Result<Vec<String>>) -> Response {
    match entries {
        Ok(lines) => lines.join("\n").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
