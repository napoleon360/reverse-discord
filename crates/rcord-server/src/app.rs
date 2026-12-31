use crate::api;
use crate::auth::vault::{TotpVault, TOTP_SECRET_VAR};
use crate::config::{Config, HttpPolicy, UI_INDEX_FILE};
use crate::gateway;
use crate::maintenance;
use crate::metrics;
use crate::middleware;
use crate::state::AppState;
use axum::extract::{Path as RoutePath, Request, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_FRAME_OPTIONS};
use axum::http::{HeaderName, HeaderValue, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use rcord_db::erasure::Erasure;
use rcord_db::Db;
use rcord_proto::plugins::{
    sandbox_document, sandbox_policy, SANDBOX_CACHE_CONTROL, SANDBOX_PERMISSIONS_POLICY,
    SANDBOX_ROUTE, SANDBOX_WEB_ANCESTORS,
};
use rcord_proto::relay::RELAY_PATH;
use rcord_proto::rest::InvitePreview;
use std::future::IntoFuture;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use tracing::{info, warn};

async fn opened(url: &str) -> anyhow::Result<Db> {
    let (db, erasure) = rcord_db::erasure::connect_and_erase(url).await?;
    match erasure {
        Erasure::Settled => {}
        Erasure::Finished(erased) => info!(
            notes = erased.notes,
            took_ms = u64::try_from(erased.took.as_millis()).unwrap_or(u64::MAX),
            "the notes of the reminders set on secret messages are gone from the database file; the backups made before this line still hold them: delete them once this update is checked"
        ),
        Erasure::Unfinished(error) => warn!(
            error = format!("{error:#}"),
            "the notes of the reminders set on secret messages are not erased yet: the server works without it and starts again at the next start"
        ),
    }
    Ok(db)
}

pub async fn serve(config: Config) -> anyhow::Result<()> {
    let security = Arc::new(crate::hardening::SecurityPolicy::from_env()?);
    crate::hardening::check_startup(config.http_bind, security.production)?;
    if std::env::var_os("RCORD_INITIAL_ADMIN").is_some() {
        warn!("RCORD_INITIAL_ADMIN is ignored: grant administration on the host with rcord-cli admin promote <username>");
    }
    crate::storage::local_fs::ensure(&config.data_dir).await?;
    crate::storage::local_fs::ensure(&config.attachment_dir).await?;

    if config.voice_token_secret.is_empty() {
        warn!("RCORD_VOICE_TOKEN_SECRET is not set: POST /voice/join returns no SFU credentials");
    }

    let http = Arc::new(HttpPolicy::from_env()?);
    warn_about_transport(&config, &http);
    let vault = Arc::new(TotpVault::from_env(&config.voice_token_secret)?);
    let db = opened(&config.database_url).await?;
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
    let mut state = AppState::new(db, config.clone());
    state.http = http;
    state.security = security;
    state.gifs = Arc::new(crate::gifs::GifProvider::from_env()?);
    state.gif_library = crate::api::gif_library::mode_from_env()?;
    state
        .voice
        .set_bot_cap(crate::gateway::bot_voice::cap_from_env()?);
    state
        .bots
        .set_max_shards(crate::gateway::shards::max_shards_from_env()?);
    if let Some(provider) = state.gifs.name() {
        info!(
            provider,
            "GIF search goes through the server to the configured provider"
        );
    }
    state.totp_vault = vault;
    state.mail = Arc::new(crate::mail::MailService::from_env()?);
    state.webauthn = Arc::new(crate::webauthn::Policy::from_env(
        &state.config.public_host,
        state.security.production,
    )?);
    state.username_cooldown_days = crate::api::username::cooldown_from_env()?;
    state.scheduled_messages_max = crate::api::scheduled::max_from_env()?;
    state.max_upload_bytes = crate::api::upload_sessions::ceiling_from_env()?;
    state.super_reactions_per_hour = crate::api::reactions::per_hour_from_env()?;
    state.boosts = crate::api::boosts::policy_from_env()?;
    state.public_web = Arc::new(crate::api::public_web::PublicWeb::from_env(
        &state.config.public_host,
    )?);
    if !state.public_web.available {
        let closed = rcord_db::repos::public_web::close_everything(&state.db.pool).await?;
        if closed > 0 {
            info!(
                closed,
                "public web channels closed, the instance no longer allows them"
            );
        }
    }
    state.marketplace = Arc::new(crate::api::marketplace::Marketplace::from_env()?);
    crate::api::marketplace::prepare(&state).await?;
    state.reviews = Arc::new(crate::chess_review::ReviewService::new(
        crate::chess_review::ReviewSettings::from_env()?,
    ));
    if !state.mail.enabled() {
        info!("outgoing e-mail is off: password reset by e-mail is unavailable");
    }
    if let Some(rp_id) = state.webauthn.rp_id() {
        info!(rp_id, "passkeys are available");
    }
    state.turn = Arc::new(crate::turn::TurnService::from_env()?);
    if state.turn.enabled() {
        info!(
            servers = state.turn.urls().len(),
            ttl_secs = state.turn.ttl_secs(),
            "TURN relays receive ephemeral credentials on every voice join"
        );
    }
    state.connections = Arc::new(crate::connections::ConnectionService::from_env()?);
    report_connections(&state.connections);
    match crate::connections::link::reseal_legacy(&state).await {
        Ok((0, 0)) => {}
        Ok((upgraded, unreadable)) => info!(
            upgraded,
            unreadable, "connection tokens resealed with their column-bound encryption context"
        ),
        Err(error) => warn!(%error, "connection tokens could not be resealed"),
    }
    state.engines = Arc::new(crate::activities::games::bots::BotService::detect().await);
    state.activities.set_engines(state.engines.engines());
    crate::chess_review::settle(&state).await;
    let system_id = crate::system::ensure(&state).await?;
    let official = match crate::official_bot::prepare(
        &state,
        system_id,
        crate::official_bot::flag(crate::official_bot::PROVISION_VAR),
    )
    .await
    {
        Ok(official) => official,
        Err(error) => {
            warn!(%error, "the official bot could not be prepared");
            None
        }
    };
    if let Err(error) = gateway::voice_places::recall(&state).await {
        warn!(%error, "voice places could not be read at startup");
    }
    if let Err(error) = crate::insights::recall(&state).await {
        warn!(%error, "the servers that keep statistics could not be read at startup");
    }
    tokio::spawn(gateway::voice_state::sweep_orphans(state.clone()));
    tokio::spawn(gateway::relay_census::run(state.clone()));
    tokio::spawn(gateway::voice_mls::run(state.clone()));
    tokio::spawn(gateway::voice_places::run(state.clone()));
    tokio::spawn(maintenance::run_periodic(state.clone()));
    tokio::spawn(crate::timers::run(state.clone()));
    tokio::spawn(crate::summaries::run(state.clone()));
    tokio::spawn(gateway::activities::run(state.clone()));
    tokio::spawn(crate::activity_time::run(state.clone()));
    api::activity_apps::refresh_quietly(&state).await;
    tokio::spawn(crate::feeds::run(state.clone()));
    tokio::spawn(crate::connections::activity::run(state.clone()));
    let kept = state.clone();
    let app = router(state);

    let listener = TcpListener::bind(config.http_bind).await?;
    let bound = listener.local_addr()?;
    info!(addr = %bound, "listening");
    let launching = (official.is_some()
        && crate::official_bot::flag(crate::official_bot::AUTOSTART_VAR))
    .then(|| {
        let data_dir = config.data_dir.clone();
        tokio::spawn(async move { crate::supervisor::launch(bound, &data_dir).await })
    });
    let (stopping, stopped) = tokio::sync::watch::channel(false);
    let serving = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown_signal().await;
        let _ = stopping.send(true);
    })
    .into_future();
    tokio::select! {
        served = serving => served?,
        () = grace_expired(stopped) => warn!("open connections did not close in time: stopping anyway"),
    }
    let supervisor = match launching {
        Some(task) => task.await.ok().flatten(),
        None => None,
    };
    wind_down(&kept, supervisor).await;
    info!("stopped");
    Ok(())
}

pub const SHUTDOWN_GRACE: std::time::Duration = std::time::Duration::from_secs(10);

async fn grace_expired(mut stopped: tokio::sync::watch::Receiver<bool>) {
    if stopped.wait_for(|stopped| *stopped).await.is_err() {
        std::future::pending::<()>().await;
    }
    tokio::time::sleep(SHUTDOWN_GRACE).await;
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(error) => {
                warn!(%error, "SIGTERM cannot be watched");
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_close, ctrl_shutdown};
        match (ctrl_break(), ctrl_close(), ctrl_shutdown()) {
            (Ok(mut pause), Ok(mut close), Ok(mut shutdown)) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = pause.recv() => {}
                    _ = close.recv() => {}
                    _ = shutdown.recv() => {}
                }
            }
            _ => {
                warn!("console close events cannot be watched");
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    info!("stopping");
}

pub async fn wind_down(state: &AppState, supervisor: Option<crate::supervisor::Supervisor>) {
    if let Some(supervisor) = supervisor {
        supervisor.stop().await;
    }
    state.reviews.stop(state).await;
    crate::activity_time::checkpoint(state).await;
    crate::insights::wind_down(
        state,
        i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX),
    )
    .await;
    gateway::voice_places::wind_down(state).await;
    crate::health::flush_server_errors(&state.db.pool).await;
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

fn report_connections(service: &crate::connections::ConnectionService) {
    let available: Vec<&str> = rcord_proto::connections::ConnectionProvider::ALL
        .into_iter()
        .filter(|provider| service.available(*provider))
        .map(rcord_proto::connections::ConnectionProvider::as_str)
        .collect();
    info!(
        available = available.join(","),
        unavailable = service.missing().join(","),
        riot_region = service.riot_region.as_str(),
        battlenet_region = service.battlenet_region.as_str(),
        "verified account connections"
    );
    if service.public_url().is_none() {
        warn!("{} is not set: every OAuth and Bluesky connection stays unavailable (no callback address)", crate::connections::PUBLIC_URL_VAR);
    }
    if !service.seals() {
        warn!("{} is not set: every OAuth and Bluesky connection stays unavailable (their tokens are only stored encrypted)", crate::connections::ENC_KEY_VAR);
    }
    if service.bluesky_enabled
        && !service.available(rcord_proto::connections::ConnectionProvider::Bluesky)
    {
        warn!("{} is true but Bluesky needs an https:// {} and {}: the Bluesky connection stays unavailable", crate::connections::atproto::BLUESKY_ENABLED_VAR, crate::connections::PUBLIC_URL_VAR, crate::connections::ENC_KEY_VAR);
    }
    if service.dns.server().is_none() {
        warn!("{} is not set and /etc/resolv.conf names no resolver: domain verification stays unavailable", crate::connections::dns::RESOLVER_VAR);
    }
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
        .merge(api::email::routes())
        .merge(api::passkeys::routes())
        .merge(api::qr_login::routes())
        .merge(api::username::routes())
        .merge(api::admin::routes())
        .merge(api::moderation::routes())
        .merge(api::preferences::routes())
        .merge(api::friends::routes())
        .merge(api::close_friends::routes())
        .merge(api::online_alerts::routes())
        .merge(api::ignores::routes())
        .merge(api::message_requests::routes())
        .merge(api::safety::routes())
        .merge(api::family::routes())
        .merge(api::summaries::routes())
        .merge(api::chess_review::routes())
        .merge(api::chess_exercises::routes())
        .merge(api::full_profile::routes())
        .merge(api::connections::routes())
        .merge(api::dms::routes())
        .merge(api::personal_apps::routes())
        .merge(api::reactions::routes())
        .merge(api::read_states::routes())
        .merge(api::roles::routes())
        .merge(api::search::routes())
        .merge(api::security::routes())
        .merge(api::sounds::routes())
        .merge(api::marketplace::routes())
        .merge(api::emojis::routes())
        .merge(api::profiles::routes())
        .merge(api::tags::routes())
        .merge(api::decorations::routes())
        .merge(api::polls::routes())
        .merge(api::bookmarks::routes())
        .merge(api::reminders::routes())
        .merge(api::scheduled::routes())
        .merge(api::saved_notes::routes())
        .merge(api::inbox::routes())
        .merge(api::status::routes())
        .merge(api::embeds::routes())
        .merge(api::threads::routes())
        .merge(api::guild_events::routes())
        .merge(api::forums::routes())
        .merge(api::automod::routes())
        .merge(api::automod_ai::routes())
        .merge(api::raid::routes())
        .merge(api::admission::routes())
        .merge(api::vanity::routes())
        .merge(api::guide::routes())
        .merge(api::boosts::routes())
        .merge(api::public_web::routes())
        .merge(api::insights::routes())
        .merge(api::onboarding::routes())
        .merge(api::automations::routes())
        .merge(api::e2ee::routes())
        .merge(api::e2ee_devices::routes())
        .merge(api::watch::routes())
        .merge(api::stage::routes())
        .merge(api::templates::routes())
        .merge(api::feeds::routes())
        .merge(api::push::routes())
        .merge(api::whiteboard::routes())
        .merge(api::activities::routes())
        .merge(api::activity_apps::routes())
        .merge(api::activity_stats::routes())
        .merge(api::app_media::routes())
        .merge(api::applications::routes())
        .merge(api::gateway_bot::routes())
        .merge(api::oauth2::routes())
        .merge(crate::official_bot::routes())
        .merge(api::interactions::routes())
        .merge(api::webhooks::routes())
        .merge(api::instance_ai::routes())
        .merge(api::discovery::routes())
        .merge(api::system_announcements::routes())
        .merge(api::notices::routes())
        .merge(api::stickers::routes())
        .merge(api::forwards::routes())
        .merge(api::gifs::routes())
        .merge(api::gif_library::routes())
        .merge(api::voice_channels::routes())
        .merge(api::screening::routes())
        .merge(api::role_preview::routes())
        .merge(api::channel_prefs::routes())
        .merge(api::announcements::routes())
        .merge(api::keybinds::routes())
        .merge(api::stream_previews::routes())
        .merge(api::voice_invites::routes())
        .route(RELAY_PATH, get(gateway::relay::ws_handler))
        .route(
            rcord_proto::bot_voice::BOT_VOICE_PATH,
            get(gateway::bot_voice::ws_handler),
        )
}

pub const UI_CONTENT_POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; font-src 'self'; manifest-src 'self'; worker-src 'self'; frame-src https://www.youtube-nocookie.com 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";
pub const UI_SOUND_ROUTE: &str = "/assets/sounds/{file}";
pub const UI_SOUND_CACHE: &str = "public, max-age=86400";
pub const UI_SOUND_TYPES: [(&str, &str); 2] = [("webm", "audio/webm"), ("m4a", "audio/mp4")];

pub fn ui_sound_type(file: &str) -> Option<&'static str> {
    let (stem, extension) = file.rsplit_once('.')?;
    let named = !stem.is_empty()
        && !stem.starts_with('.')
        && stem.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'.'
        })
        && !stem.contains("..");
    if !named {
        return None;
    }
    UI_SOUND_TYPES
        .iter()
        .find(|(known, _)| *known == extension)
        .map(|(_, content_type)| *content_type)
}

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

pub const INVITE_PAGE_ROUTE: &str = "/invite/{code}";
const INVITE_FALLBACK_TITLE: &str = "Invitation rcord";
const INVITE_FALLBACK_DESCRIPTION: &str = "Cette invitation est invalide ou a expiré.";

pub fn page_with_head(page: &str, tags: &str) -> String {
    match page.find("</head>") {
        Some(at) => format!("{}{tags}{}", &page[..at], &page[at..]),
        None => format!("{tags}{page}"),
    }
}

pub fn same_origin_page(page: &str) -> String {
    page_with_head(page, UI_SAME_ORIGIN_META)
}

pub fn escape_attribute(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for character in raw.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other if other.is_control() => escaped.push(' '),
            other => escaped.push(other),
        }
    }
    escaped
}

fn counted(count: i64, singular: &str) -> String {
    if count > 1 {
        format!("{count} {singular}s")
    } else {
        format!("{count} {singular}")
    }
}

pub fn invite_meta(preview: Option<&InvitePreview>) -> String {
    let (title, description) = match preview {
        Some(preview) => (
            format!("Rejoindre {} sur rcord", preview.guild_name),
            format!(
                "{} · {} en ligne",
                counted(preview.member_count, "membre"),
                preview.online_count
            ),
        ),
        None => (
            INVITE_FALLBACK_TITLE.to_string(),
            INVITE_FALLBACK_DESCRIPTION.to_string(),
        ),
    };
    format!(
        "<meta property=\"og:type\" content=\"website\" /><meta property=\"og:site_name\" content=\"rcord\" /><meta property=\"og:title\" content=\"{}\" /><meta property=\"og:description\" content=\"{}\" />",
        escape_attribute(&title),
        escape_attribute(&description)
    )
}

pub fn plugin_sandbox_response() -> Response {
    let Ok(policy) = HeaderValue::from_str(&sandbox_policy(SANDBOX_WEB_ANCESTORS)) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    (
        [
            (
                CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (
                CACHE_CONTROL,
                HeaderValue::from_static(SANDBOX_CACHE_CONTROL),
            ),
            (CONTENT_SECURITY_POLICY, policy),
            (X_FRAME_OPTIONS, HeaderValue::from_static("SAMEORIGIN")),
            (
                middleware::security_headers::PERMISSIONS_POLICY_HEADER.clone(),
                HeaderValue::from_static(SANDBOX_PERMISSIONS_POLICY),
            ),
        ],
        sandbox_document(),
    )
        .into_response()
}

async fn plugin_sandbox() -> Response {
    plugin_sandbox_response()
}

async fn ui_index(index: &Path, head: &str) -> Response {
    match tokio::fs::read_to_string(index).await {
        Ok(page) => (
            [(CACHE_CONTROL, HeaderValue::from_static("no-cache"))],
            Html(page_with_head(&same_origin_page(&page), head)),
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

pub fn ui_policy(state: &AppState) -> HeaderValue {
    let approved = state.activity_apps.origins();
    if approved.is_empty() {
        return HeaderValue::from_static(UI_CONTENT_POLICY);
    }
    let policy = middleware::security_headers::ui_content_policy(UI_CONTENT_POLICY, &approved);
    HeaderValue::from_str(&policy).unwrap_or(HeaderValue::from_static(UI_CONTENT_POLICY))
}

async fn ui_headers(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(CONTENT_SECURITY_POLICY, ui_policy(&state));
    response
}

async fn invite_page(
    State(state): State<AppState>,
    RoutePath(code): RoutePath<String>,
    request: Request,
) -> Response {
    let Some(directory) = state.http.ui_dir.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let index = directory.join(UI_INDEX_FILE);
    if !middleware::rate_limit::invite_page_admitted(&state, &request) {
        return ui_index(&index, "").await;
    }
    let preview = match api::invites::usable_preview(&state, &code).await {
        Ok(preview) => preview,
        Err(error) => {
            warn!(%error, "invite preview unavailable for the invitation page");
            None
        }
    };
    ui_index(&index, &invite_meta(preview.as_ref())).await
}

async fn unlisted(request: Request, next: Next) -> Response {
    let mut answer = next.run(request).await;
    answer.headers_mut().insert(
        HeaderName::from_static("x-robots-tag"),
        HeaderValue::from_static("noindex"),
    );
    answer
}

fn ui_routes(directory: PathBuf, state: AppState) -> Router {
    let index = directory.join(UI_INDEX_FILE);
    let page = move |uri: Uri| {
        let index = index.clone();
        async move {
            if uri.path().starts_with("/api/") {
                return StatusCode::NOT_FOUND.into_response();
            }
            ui_index(&index, "").await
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
    let sounds = directory.join("assets").join("sounds");
    router = router.route(
        UI_SOUND_ROUTE,
        get(move |RoutePath(file): RoutePath<String>| {
            let sounds = sounds.clone();
            async move {
                match ui_sound_type(&file) {
                    Some(content_type) => {
                        ui_static_file(&sounds.join(&file), content_type, UI_SOUND_CACHE).await
                    }
                    None => StatusCode::NOT_FOUND.into_response(),
                }
            }
        }),
    );
    let files = ServeDir::new(directory)
        .append_index_html_on_directories(false)
        .fallback(get(page));
    router
        .fallback_service(files)
        .layer(axum::middleware::from_fn_with_state(state, ui_headers))
}

pub fn router(state: AppState) -> Router {
    let http = Arc::clone(&state.http);
    let mut routes = Router::new()
        .route("/health", get(health))
        .route(SANDBOX_ROUTE, get(plugin_sandbox))
        .route("/metrics", get(metrics::handler))
        .route("/gateway", get(gateway::ws_handler))
        .nest(
            "/api/v1",
            api_routes()
                .layer(axum::middleware::from_fn(api::audit::reason_header))
                .layer(axum::middleware::from_fn(
                    middleware::hardening::refuse_privileged_fields,
                ))
                .layer(axum::middleware::from_fn_with_state(
                    Arc::clone(&http),
                    middleware::hardening::require_allowed_origin,
                ))
                .layer(axum::middleware::from_fn_with_state(
                    state.clone(),
                    middleware::hardening::audit_admin_routes,
                ))
                .layer(axum::middleware::from_fn_with_state(
                    state.clone(),
                    gateway::voice_places::before_the_answer,
                ))
                .layer(axum::middleware::from_fn(
                    middleware::hardening::finish_mutations,
                )),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            middleware::rate_limit::limit_requests,
        ));
    routes = routes
        .route(
            crate::connections::CALLBACK_ROUTE,
            get(api::connections::callback_page),
        )
        .route(
            crate::connections::atproto::CLIENT_METADATA_ROUTE,
            get(api::connections::client_metadata),
        )
        .route(api::oauth2::METADATA_ROUTE, get(api::oauth2::metadata));
    routes = routes.merge(api::public_web::pages(&state));
    if http.ui_dir.is_some() {
        routes = routes.route(
            INVITE_PAGE_ROUTE,
            get(invite_page)
                .layer(axum::middleware::from_fn_with_state(
                    state.clone(),
                    ui_headers,
                ))
                .layer(axum::middleware::from_fn(unlisted)),
        );
    }
    let served = routes.with_state(state.clone());
    let served = match http.ui_dir.clone() {
        Some(directory) => served.fallback_service(ui_routes(directory, state)),
        None => served,
    };
    served
        .layer(axum::middleware::from_fn(metrics::track_requests))
        .layer(TraceLayer::new_for_http().make_span_with(middleware::request_log::request_span))
        .layer(middleware::security_headers::cors_layer(&http))
        .layer(axum::middleware::from_fn(
            middleware::security_headers::open_to_every_site,
        ))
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
    fn invitation_pages_carry_escaped_open_graph_tags() {
        let preview = InvitePreview {
            code: "0123456789abcdef".into(),
            guild_id: rcord_proto::ids::GuildId::from_u64(9),
            guild_name: "Les <amis> & \"co\" d'ici".into(),
            guild_icon_url: None,
            guild_banner_url: None,
            member_count: 12,
            online_count: 3,
            inviter_name: Some("alice".into()),
            expires_at: None,
            max_uses: None,
            uses: 0,
            paused: false,
            applications: false,
        };
        let tags = invite_meta(Some(&preview));
        assert!(tags.contains(
            "<meta property=\"og:title\" content=\"Rejoindre Les &lt;amis&gt; &amp; &quot;co&quot; d&#39;ici sur rcord\" />"
        ));
        assert!(tags
            .contains("<meta property=\"og:description\" content=\"12 membres · 3 en ligne\" />"));
        assert_eq!(tags.matches('<').count(), 4);
        let alone = InvitePreview {
            member_count: 1,
            online_count: 0,
            ..preview
        };
        assert!(invite_meta(Some(&alone)).contains("content=\"1 membre · 0 en ligne\""));
        let unknown = invite_meta(None);
        assert!(unknown.contains("content=\"Invitation rcord\""));
        assert!(unknown.contains("invalide ou a expiré"));
        assert_eq!(escape_attribute("a\nb\u{0}c"), "a b c");
        let page = page_with_head(
            &same_origin_page("<html><head><title>rcord</title></head><body></body></html>"),
            &unknown,
        );
        let head_end = page.find("</head>").expect("head");
        assert!(page.find("og:title").expect("tag") < head_end);
        assert!(page.find("rcord-api").expect("meta") < head_end);
        assert!(page_with_head("<body></body>", "<meta />").starts_with("<meta />"));
    }

    #[test]
    fn sounds_are_served_as_audio_with_a_daily_cache_and_only_by_their_plain_name() {
        assert_eq!(ui_sound_type("call.incoming.webm"), Some("audio/webm"));
        assert_eq!(ui_sound_type("poker.all_in.m4a"), Some("audio/mp4"));
        assert_eq!(ui_sound_type("call.incoming.mp3"), None);
        assert_eq!(ui_sound_type(".webm"), None);
        assert_eq!(ui_sound_type("..webm"), None);
        assert_eq!(ui_sound_type("a..b.webm"), None);
        assert_eq!(ui_sound_type("Call.webm"), None);
        assert_eq!(ui_sound_type("a/b.webm"), None);
        assert_eq!(ui_sound_type("a%2fb.webm"), None);
        assert_eq!(ui_sound_type("webm"), None);
        let caddyfile = include_str!("../../../deploy/caddy/Caddyfile");
        assert!(caddyfile.contains(&format!(
            "header @sounds Cache-Control \"{UI_SOUND_CACHE}\""
        )));
        assert!(caddyfile.contains(&format!(
            "header @cosmetics Cache-Control \"{UI_SOUND_CACHE}\""
        )));
        assert!(caddyfile.contains("header @soundwebm >Content-Type \"audio/webm\""));
        assert!(caddyfile.contains("header @soundm4a >Content-Type \"audio/mp4\""));
    }

    #[test]
    fn the_interface_loads_no_third_party_resource_and_caddy_serves_the_same_policy() {
        let directive = |name: &str| -> Vec<&str> {
            UI_CONTENT_POLICY
                .split(';')
                .map(str::trim)
                .find_map(|entry| entry.strip_prefix(name))
                .map(|sources| sources.split_whitespace().collect())
                .unwrap_or_default()
        };
        assert_eq!(
            directive("frame-src"),
            [rcord_proto::embed::YOUTUBE_EMBED_ORIGIN, "'self'"]
        );
        for loose in [
            "'unsafe-inline'",
            "'unsafe-eval'",
            "'unsafe-hashes'",
            "'strict-dynamic'",
        ] {
            assert!(!UI_CONTENT_POLICY.contains(loose), "{loose}");
        }
        assert_eq!(UI_CONTENT_POLICY.matches("unsafe").count(), 1);
        assert_eq!(UI_CONTENT_POLICY.matches("'wasm-unsafe-eval'").count(), 1);
        assert_eq!(directive("worker-src"), ["'self'"]);
        assert_eq!(UI_CONTENT_POLICY.matches("https:").count(), 1);
        assert!(!UI_CONTENT_POLICY.contains("http:"));
        assert!(UI_CONTENT_POLICY.contains("img-src 'self' data: blob:;"));
        assert_eq!(directive("img-src"), ["'self'", "data:", "blob:"]);
        assert_eq!(directive("connect-src"), ["'self'"]);
        assert_eq!(directive("script-src"), ["'self'", "'wasm-unsafe-eval'"]);
        assert_eq!(directive("default-src"), ["'self'"]);
        let caddyfile = include_str!("../../../deploy/caddy/Caddyfile");
        assert!(caddyfile.contains(&format!("Content-Security-Policy \"{UI_CONTENT_POLICY}\"")));
        assert!(caddyfile.contains(&format!(
            "Permissions-Policy \"{}\"",
            crate::middleware::security_headers::PERMISSIONS_POLICY
        )));
        assert!(caddyfile.contains("Cross-Origin-Opener-Policy \"same-origin\""));
        assert!(caddyfile.contains(&format!(
            "@backend path /api/* /gateway /health {SANDBOX_ROUTE} /public /public/* /robots.txt /.well-known/*\n"
        )));
        assert!(caddyfile.contains("\t?X-Frame-Options \"DENY\"\n"));
        assert!(caddyfile.contains("\t?Permissions-Policy \""));
        assert!(caddyfile.contains("protocols tls1.3"));
        assert!(caddyfile.contains("Strict-Transport-Security \"max-age=31536000\""));
        assert!(caddyfile.contains("redir https://{host}{uri} 308"));
        assert!(caddyfile.contains("@invite path /invite/*"));
        assert!(caddyfile.contains("rewrite @invite /index.html"));
        assert!(caddyfile.contains("header ?Content-Security-Policy"));
        assert!(caddyfile.contains("not path / /index.html"));
        assert!(caddyfile.contains("handle_response @unserved"));
        assert!(!caddyfile.contains("try_files"));
        let unit = include_str!("../../../deploy/systemd/rcord-server.service");
        assert!(unit.contains("Environment=RCORD_UI_DIR=/opt/rcord/ui"));
        assert!(caddyfile.contains(&format!(
            "header_up {} {{$RCORD_PROXY_SECRET}}",
            crate::middleware::client_ip::PROXY_SECRET_HEADER
        )));
    }
}
