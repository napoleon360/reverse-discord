use crate::api;
use crate::config::{Config, HttpPolicy};
use crate::gateway;
use crate::maintenance;
use crate::metrics;
use crate::middleware;
use crate::state::AppState;
use axum::routing::get;
use axum::Router;
use rcord_db::Db;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;
use tracing::{info, warn};

pub async fn serve(config: Config) -> anyhow::Result<()> {
    crate::storage::local_fs::ensure(&config.data_dir).await?;
    crate::storage::local_fs::ensure(&config.attachment_dir).await?;

    if config.voice_token_secret.is_empty() {
        warn!("RCORD_VOICE_TOKEN_SECRET is not set: POST /voice/join returns no SFU credentials");
    }

    let http = Arc::new(HttpPolicy::from_env()?);
    let db = Db::connect(&config.database_url).await?;
    let initial_admin = std::env::var(maintenance::INITIAL_ADMIN_VAR).ok();
    maintenance::promote_initial_admin(&db.pool, initial_admin.as_deref()).await?;
    let mut state = AppState::new(db, config.clone());
    state.http = http;
    tokio::spawn(gateway::voice_state::sweep_orphans(state.clone()));
    tokio::spawn(maintenance::run_periodic(state.clone()));
    let app = router(state);

    let listener = TcpListener::bind(config.http_bind).await?;
    info!(addr = %config.http_bind, "listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

fn api_routes() -> Router<AppState> {
    api::router()
        .merge(api::account::routes())
        .merge(api::admin::routes())
        .merge(api::moderation::routes())
        .merge(api::preferences::routes())
        .merge(api::friends::routes())
        .merge(api::dms::routes())
        .merge(api::reactions::routes())
        .merge(api::read_states::routes())
        .merge(api::roles::routes())
        .merge(api::search::routes())
        .merge(api::security::routes())
}

pub fn router(state: AppState) -> Router {
    let http = Arc::clone(&state.http);
    Router::new()
        .route("/health", get(health))
        .route("/metrics", get(metrics::handler))
        .route("/gateway", get(gateway::ws_handler))
        .nest("/api/v1", api_routes())
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            middleware::rate_limit::limit_requests,
        ))
        .with_state(state)
        .layer(axum::middleware::from_fn(metrics::track_requests))
        .layer(TraceLayer::new_for_http().make_span_with(middleware::request_log::request_span))
        .layer(middleware::security_headers::cors_layer(&http))
        .layer(axum::middleware::from_fn_with_state(
            http,
            middleware::security_headers::apply,
        ))
        .layer(axum::middleware::from_fn(
            middleware::request_log::log_requests,
        ))
}

async fn health() -> &'static str {
    "ok"
}
