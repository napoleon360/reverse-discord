use crate::api;
use crate::auth::vault::{TotpVault, TOTP_SECRET_VAR};
use crate::config::{Config, HttpPolicy, UI_INDEX_FILE};
use crate::gateway;
use crate::maintenance;
use crate::metrics;
use crate::middleware;
use crate::state::AppState;
use axum::extract::Request;
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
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
    warn_about_transport(&config, &http);
    let vault = Arc::new(TotpVault::from_env(&config.voice_token_secret)?);
    let db = Db::connect(&config.database_url).await?;
    require_totp_key(&vault, &db).await?;
    let resealed = vault.reseal_stored(&db.pool).await?;
    if resealed.sealed > 0 {
        info!(
            sealed = resealed.sealed,
            "two-factor secrets encrypted at rest"
        );
    }
    if resealed.unreadable > 0 {
        warn!(
            unreadable = resealed.unreadable,
            "two-factor secrets cannot be decrypted with the configured keys: those accounts sign in with a backup code or after an administrator reset"
        );
    }
    let initial_admin = std::env::var(maintenance::INITIAL_ADMIN_VAR).ok();
    maintenance::promote_initial_admin(&db.pool, initial_admin.as_deref()).await?;
    let mut state = AppState::new(db, config.clone());
    state.http = http;
    state.totp_vault = vault;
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

pub fn totp_key_refusal(vault: &TotpVault, stored_secrets: usize) -> Option<String> {
    if vault.seals() || stored_secrets == 0 {
        return None;
    }
    Some(format!(
        "{TOTP_SECRET_VAR} is not set (nor RCORD_VOICE_TOKEN_SECRET) while {stored_secrets} account(s) hold a two-factor secret: refusing to start rather than keep those secrets in clear; set {TOTP_SECRET_VAR} to at least 32 random bytes"
    ))
}

async fn require_totp_key(vault: &TotpVault, db: &Db) -> anyhow::Result<()> {
    let stored = rcord_db::repos::security::stored_secrets(&db.pool)
        .await?
        .len();
    if let Some(refusal) = totp_key_refusal(vault, stored) {
        anyhow::bail!(refusal);
    }
    if !vault.seals() {
        for line in [
            "================================================================",
            "NO KEY FOR TWO-FACTOR SECRETS: RCORD_TOTP_SECRET is not set.",
            "Two-factor authentication stays unavailable (POST /auth/totp/setup answers 503)",
            "until RCORD_TOTP_SECRET (32 random bytes or more) is set and the server restarted.",
            "================================================================",
        ] {
            warn!("{line}");
        }
    } else if std::env::var(TOTP_SECRET_VAR).map_or(true, |value| value.trim().is_empty()) {
        warn!("{TOTP_SECRET_VAR} is not set: two-factor secrets are sealed with a key derived from RCORD_VOICE_TOKEN_SECRET, so rotating that secret makes them unreadable");
    }
    Ok(())
}

fn warn_about_transport(config: &Config, http: &HttpPolicy) {
    if !config.http_bind.ip().is_loopback() {
        warn!(
            addr = %config.http_bind,
            "the HTTP listener is not bound to the loopback interface: plain HTTP requests from other hosts are refused unless they come through a trusted proxy that forwarded HTTPS"
        );
    }
    if http.trusted_proxies.is_loopback_only() && !config.http_bind.ip().is_loopback() {
        warn!(
            "RCORD_TRUSTED_PROXIES is empty: only a proxy on this host can forward HTTPS requests"
        );
    }
    if !http.trusted_proxies.has_secret() {
        warn!(
            "RCORD_PROXY_SECRET is empty: X-Forwarded-For and X-Forwarded-Proto are ignored, so behind a reverse proxy on this host every client shares the proxy address (one rate limit for all) and HSTS is not sent, and a proxy on another address (Docker bridge gateway) gets 403 for every request; set the same secret here and in the proxy (header X-Rcord-Proxy-Secret)"
        );
    }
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
        .merge(api::sounds::routes())
        .merge(api::emojis::routes())
        .merge(api::profiles::routes())
        .merge(api::polls::routes())
        .merge(api::bookmarks::routes())
        .route(RELAY_PATH, get(gateway::relay::ws_handler))
}

pub const UI_CONTENT_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; font-src 'self'; manifest-src 'self'; worker-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";
pub const UI_STATIC_FILES: [(&str, &str, &str); 4] = [
    (
        "/manifest.webmanifest",
        "application/manifest+json",
        "no-cache",
    ),
    ("/sw.js", "text/javascript; charset=utf-8", "no-cache"),
    ("/favicon.ico", "image/x-icon", "public, max-age=86400"),
    ("/favicon.svg", "image/svg+xml", "public, max-age=86400"),
];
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

async fn ui_static_file(file: &Path, content_type: &'static str, cache: &'static str) -> Response {
    match tokio::fs::read(file).await {
        Ok(bytes) => (
            [
                (CONTENT_TYPE, HeaderValue::from_static(content_type)),
                (CACHE_CONTROL, HeaderValue::from_static(cache)),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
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
    let mut router = Router::new()
        .route("/", get(page.clone()))
        .route("/index.html", get(page.clone()));
    for (path, content_type, cache) in UI_STATIC_FILES {
        let file = directory.join(path.trim_start_matches('/'));
        router = router.route(
            path,
            get(move || {
                let file = file.clone();
                async move { ui_static_file(&file, content_type, cache).await }
            }),
        );
    }
    let files = ServeDir::new(directory)
        .append_index_html_on_directories(false)
        .fallback(get(page));
    router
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
            Arc::clone(&http),
            middleware::security_headers::require_secure_transport,
        ))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_two_factor_secrets_need_a_key_to_start() {
        let keyless = TotpVault::default();
        let keyed = TotpVault::from_sources(&["j15 app test sealing key 0123456789abcdef"]);
        assert_eq!(totp_key_refusal(&keyless, 0), None);
        assert_eq!(totp_key_refusal(&keyed, 3), None);
        let refusal = totp_key_refusal(&keyless, 3).expect("refusal");
        assert!(refusal.contains("3 account(s)"));
        assert!(refusal.contains(TOTP_SECRET_VAR));
    }

    #[test]
    fn the_interface_loads_no_third_party_resource_and_caddy_serves_the_same_policy() {
        assert!(!UI_CONTENT_POLICY.contains("https:"));
        assert!(!UI_CONTENT_POLICY.contains("http:"));
        assert!(UI_CONTENT_POLICY.contains("img-src 'self' data: blob:;"));
        let caddyfile = include_str!("../../../deploy/caddy/Caddyfile");
        assert!(caddyfile.contains(&format!("Content-Security-Policy \"{UI_CONTENT_POLICY}\"")));
        assert!(caddyfile.contains("protocols tls1.3"));
        assert!(caddyfile.contains("Strict-Transport-Security \"max-age=31536000\""));
        assert!(caddyfile.contains("redir https://{host}{uri} 308"));
        assert!(caddyfile.contains(&format!(
            "header_up {} {{$RCORD_PROXY_SECRET}}",
            crate::middleware::client_ip::PROXY_SECRET_HEADER
        )));
    }
}
