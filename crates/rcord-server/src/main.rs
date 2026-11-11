use rcord_server::{app, config};
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let config = config::Config::from_env()?;
    info!(bind = %config.http_bind, "starting rcord-server");
    app::serve(config).await
}
