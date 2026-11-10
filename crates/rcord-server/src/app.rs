use crate::api;
use crate::config::Config;
use crate::gateway;
use crate::middleware;
use crate::state::AppState;
use axum::routing::get;
use axum::Router;
use rcord_db::Db;
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::info;

pub async fn serve(config: Config) -> anyhow::Result<()> {
    crate::storage::local_fs::ensure(&config.data_dir).await?;
    crate::storage::local_fs::ensure(&config.attachment_dir).await?;

    let db = Db::connect(&config.database_url).await?;
    let state = AppState::new(db, config.clone());
    let app = router(state);

    let listener = TcpListener::bind(config.http_bind).await?;
    info!(addr = %config.http_bind, "listening");
    axum::serve(listener, app).await?;
    Ok(())
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/gateway", get(gateway::ws_handler))
        .nest("/api/v1", api::router())
        .with_state(state)
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
        .layer(axum::middleware::from_fn(
            middleware::request_log::log_requests,
        ))
}

async fn health() -> &'static str {
    "ok"
}
