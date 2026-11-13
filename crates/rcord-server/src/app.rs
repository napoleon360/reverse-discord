use crate::api;
use crate::config::{Config, HttpPolicy, UI_INDEX_FILE};
use crate::gateway;
use crate::maintenance;
use crate::metrics;
use crate::middleware;
use crate::state::AppState;
use axum::extract::Request;
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY};
use axum::http::{HeaderValue, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use rcord_db::Db;
use rcord_proto::relay::RELAY_PATH;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::services::ServeDir;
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
        .route(RELAY_PATH, get(gateway::relay::ws_handler))
}

pub const UI_CONTENT_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob: https:; media-src 'self' blob:; connect-src 'self'; font-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";
pub const UI_SAME_ORIGIN_META: &str = "<meta name=\"rcord-api\" content=\"same-origin\" />";

pub fn same_origin_page(page: &str) -> String {
    match page.find("</head>") {
        Some(at) => format!("{}{UI_SAME_ORIGIN_META}{}", &page[..at], &page[at..]),
        None => format!("{UI_SAME_ORIGIN_META}{page}"),
    }
}

async fn ui_index(index: &Path) -> Response {
    match tokio::fs::read_to_string(index).await {
        Ok(page) => (
            [(CACHE_CONTROL, HeaderValue::from_static("no-cache"))],
            Html(same_origin_page(&page)),
        )
            .into_response(),
        Err(error) => {
            warn!(%error, file = %index.display(), "interface page could not be read");
            StatusCode::NOT_FOUND.into_response()
        }
    }
}

async fn ui_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(UI_CONTENT_POLICY),
    );
    response
}

fn ui_routes(directory: PathBuf) -> Router {
    let index = directory.join(UI_INDEX_FILE);
    let page = move |uri: Uri| {
        let index = index.clone();
        async move {
            if uri.path().starts_with("/api/") {
                return StatusCode::NOT_FOUND.into_response();
            }
            ui_index(&index).await
        }
    };
    let files = ServeDir::new(directory)
        .append_index_html_on_directories(false)
        .fallback(get(page.clone()));
    Router::new()
        .route("/", get(page.clone()))
        .route("/index.html", get(page))
        .fallback_service(files)
        .layer(axum::middleware::from_fn(ui_headers))
}

pub fn router(state: AppState) -> Router {
    let http = Arc::clone(&state.http);
    let served = Router::new()
        .route("/health", get(health))
        .route("/metrics", get(metrics::handler))
        .route("/gateway", get(gateway::ws_handler))
        .nest("/api/v1", api_routes())
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            middleware::rate_limit::limit_requests,
        ))
        .with_state(state);
    let served = match http.ui_dir.clone() {
        Some(directory) => served.fallback_service(ui_routes(directory)),
        None => served,
    };
    served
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
