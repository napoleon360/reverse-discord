mod api;
mod app;
mod auth;
mod config;
mod error;
mod gateway;
mod metrics;
mod middleware;
mod state;
mod storage;

use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let config = config::Config::from_env()?;
    info!(bind = %config.http_bind, "starting rcord-server");
    app::serve(config).await
}
