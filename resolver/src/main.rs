mod api;
mod app;
mod config;
mod domain;
pub mod error;
mod failover;
mod fake_ip;
mod handler;
mod health_check;
mod route_controller;
mod storage;

use crate::app::App;
use crate::config::Config;
use env_logger::Env;
use hickory_server::Server;
use log::info;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(Env::default().default_filter_or("info"))
        .filter_module("hickory_server::server", log::LevelFilter::Warn)
        .init();

    let config = Config::load()?;

    if let Some(metrics_bind) = Config::get_metrics_bind() {
        info!("starting prometheus exporter on {}", metrics_bind);
        metrics_exporter_prometheus::PrometheusBuilder::new()
            .idle_timeout(
                metrics_util::MetricKindMask::ALL,
                Some(Duration::from_secs(300)),
            )
            .with_http_listener(metrics_bind.parse::<std::net::SocketAddr>()?)
            .install()?;
    }

    let probe_zone = std::env::var("MONADNS_DNS_PROBE_ZONE")
        .ok()
        .map(|name| domain::domain_name(&name))
        .transpose()?;
    let socket = UdpSocket::bind(Config::get_dns_bind()).await?;
    let tcp_listener = tokio::net::TcpListener::bind(Config::get_dns_bind()).await?;
    let listener = tokio::net::TcpListener::bind(Config::get_http_bind()).await?;
    let mut sigterm = signal(SignalKind::terminate())?;
    let mut sigint = signal(SignalKind::interrupt())?;
    let app = Arc::new(App::new(config).await?);
    let handler = app.handler();
    if let Some(zone) = probe_zone {
        handler.start_probe(zone);
    }
    let mut server = Server::new(handler.clone());

    server.register_socket(socket);

    const TCP_RESPONSE_BUFFER_SIZE: usize = 32;
    server.register_listener(
        tcp_listener,
        Duration::from_secs(10),
        TCP_RESPONSE_BUFFER_SIZE,
    );

    let api_app = api::create_router(app.clone());

    info!("listening on {}", Config::get_http_bind());
    let result: anyhow::Result<()> = tokio::select! {
        res = server.block_until_done() => res.map_err(Into::into),
        res = axum::serve(listener,api_app) => res.map_err(Into::into),
        _ = sigint.recv() => {
            info!("received SIGINT");
            Ok(())
        }
        _ = sigterm.recv() => {
            info!("received SIGTERM");
            Ok(())
        }
    };
    app.shutdown().await?;
    info!("bye!");
    result
}
