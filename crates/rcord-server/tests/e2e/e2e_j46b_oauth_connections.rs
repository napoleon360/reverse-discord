use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode as Code};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::connections::ConnectionProvider;
use rcord_proto::e2ee::encode_base64url;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator, UserId};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::connections::dns::{encode_answer, question_of, Record, Resolver};
use rcord_server::connections::{Column, ConnectionService, Credentials, RiotRegion};
use rcord_server::state::AppState;
use rcord_server::storage::unfurl::{Network, Outbound};
use reqwest::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, COOKIE, SET_COOKIE};
use reqwest::{Client, Method, StatusCode, Url};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j46b connexions verifiees";
const ENC_KEY: &str = "4f2c9b8e1d7a6053c2b1e9f8a7d6c5b4a3928170f6e5d4c3b2a1908f7e6d5c4b";
const GITHUB_ID: &str = "gh-client";
const GITHUB_SECRET: &str = "gh-secret-value";
const SPOTIFY_ID: &str = "spotify-client";
const TWITCH_ID: &str = "twitch-client";
const TWITCH_SECRET: &str = "twitch-secret-value";
const STEAM_KEY: &str = "STEAMWEBAPIKEY0123456789ABCDEF";
const STEAM_ID: &str = "76561197960287930";
const STEAM_SIG: &str = "valid-signature";
const OPENID_NS: &str = "http://specs.openid.net/auth/2.0";
const STEAM_LOGIN: &str = "https://steamcommunity.com/openid/login";
const RIOT_ID: &str = "riot-client";
const RIOT_SECRET: &str = "riot-secret-value";
const RIOT_PUUID: &str = "rG7mX2-kq_Lw9vT4bN8cJ1yH5zP0sD3fA6eU2iO7uY4tR1wQ9xC5vB8nM3lK6jZ0hG2pE7aS";
const RIOT_EUROPE: &str = "europe.api.riotgames.com";
const RIOT_AMERICAS: &str = "americas.api.riotgames.com";
const TOTP_KEY: &str = "j49 riot stage administrator totp sealing key 0123456789abcdef";
const PROVIDER_HOSTS: [&str; 13] = [
    "github.com",
    "api.github.com",
    "accounts.spotify.com",
    "api.spotify.com",
    "id.twitch.tv",
    "api.twitch.tv",
    "steamcommunity.com",
    "api.steampowered.com",
    "bob-blog.org",
    "auth.riotgames.com",
    RIOT_EUROPE,
    RIOT_AMERICAS,
    "asia.api.riotgames.com",
];
const WEB_HOSTS: [&str; 3] = ["bob-blog.org", "plain-redirect.org", "carol-site.org"];

#[derive(Default)]
struct Fake {
    github_login: String,
    github_followers: u64,
    tokens: HashMap<String, (&'static str, bool)>,
    refreshes: HashMap<String, &'static str>,
    used_codes: HashSet<String>,
    issued: u32,
    token_calls: u32,
    refresh_calls: u32,
    spotify_playing: bool,
    steam_checks: u32,
    well_known: HashMap<String, String>,
    web_hits: u32,
    riot_game_name: String,
    riot_tag_line: String,
    riot_host: String,
    riot_hosts_seen: Vec<String>,
    riot_refresh_calls: u32,
}

type Shared = Arc<Mutex<Fake>>;
type Zone = Arc<Mutex<HashMap<(String, u16), Vec<Record>>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Setup {
    Full,
    PublicWeb,
    Bare,
    Stage,
    RiotAmericas,
}

struct Harness {
    http: String,
    gateway: String,
    client: Client,
    state: AppState,
    fake: Shared,
    zone: Zone,
    files: PathBuf,
}

struct Account {
    token: String,
    id: Snowflake,
    username: String,
}

struct Flow {
    location: Url,
    cookie: String,
    state: String,
    pairs: Vec<(String, String)>,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j46b-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

fn config_in(root: &std::path::Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: String::new(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: rcord_server::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: rcord_server::config::DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

fn s256(verifier: &str) -> String {
    encode_base64url(&Sha256::digest(verifier.as_bytes()))
}

fn bearer(headers: &HeaderMap) -> String {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default()
        .to_string()
}

fn issue(fake: &mut Fake, provider: &'static str, prefix: &str, refresh: bool) -> Value {
    fake.issued += 1;
    let access = format!("{prefix}-access-plaintext-{}", fake.issued);
    fake.tokens.insert(access.clone(), (provider, false));
    let mut answer = json!({ "access_token": access, "token_type": "bearer" });
    if refresh {
        let refresh_token = format!("{prefix}-refresh-plaintext-{}", fake.issued);
        fake.refreshes.insert(refresh_token.clone(), provider);
        answer["refresh_token"] = json!(refresh_token);
        answer["expires_in"] = json!(3_600);
    }
    answer
}

fn code_ok(fake: &mut Fake, code: &str, verifier: Option<&str>) -> bool {
    if !fake.used_codes.insert(code.to_string()) {
        return false;
    }
    match (code.strip_prefix("ok."), verifier) {
        (Some(challenge), Some(verifier)) => s256(verifier) == challenge,
        _ => false,
    }
}

async fn github_token(
    State(fake): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let mut fake = fake.lock().expect("fake");
    fake.token_calls += 1;
    let field = |name: &str| form.get(name).map(String::as_str);
    if field("client_id") != Some(GITHUB_ID) || field("client_secret") != Some(GITHUB_SECRET) {
        return Json(json!({ "error": "incorrect_client_credentials" })).into_response();
    }
    if field("grant_type") == Some("refresh_token") {
        return Json(json!({ "error": "bad_refresh_token" })).into_response();
    }
    let expected_redirect = field("redirect_uri").unwrap_or_default();
    if !expected_redirect.ends_with("/api/v1/connections/github/callback") {
        return Json(json!({ "error": "redirect_uri_mismatch" })).into_response();
    }
    let code = field("code").unwrap_or_default().to_string();
    if !code_ok(&mut fake, &code, field("code_verifier")) {
        return Json(json!({ "error": "bad_verification_code" })).into_response();
    }
    Json(issue(&mut fake, "github", "gho", false)).into_response()
}

async fn github_user(State(fake): State<Shared>, headers: HeaderMap) -> Response {
    let mut fake = fake.lock().expect("fake");
    if headers.get("user-agent").is_none() {
        return Code::FORBIDDEN.into_response();
    }
    if fake.tokens.get(&bearer(&headers)) != Some(&("github", false)) {
        return (
            Code::UNAUTHORIZED,
            Json(json!({ "message": "Bad credentials" })),
        )
            .into_response();
    }
    let answer = Json(json!({
        "id": 583231,
        "login": fake.github_login,
        "created_at": "2020-04-06T00:00:00Z",
        "followers": fake.github_followers,
        "public_repos": 8
    }));
    fake.github_followers += 1;
    answer.into_response()
}

async fn spotify_token(
    State(fake): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let mut fake = fake.lock().expect("fake");
    fake.token_calls += 1;
    let field = |name: &str| form.get(name).map(String::as_str);
    if field("client_id") != Some(SPOTIFY_ID) || form.contains_key("client_secret") {
        return (
            Code::BAD_REQUEST,
            Json(json!({ "error": "invalid_client" })),
        )
            .into_response();
    }
    match field("grant_type") {
        Some("authorization_code") => {
            let code = field("code").unwrap_or_default().to_string();
            if !code_ok(&mut fake, &code, field("code_verifier")) {
                return (Code::BAD_REQUEST, Json(json!({ "error": "invalid_grant" })))
                    .into_response();
            }
            Json(issue(&mut fake, "spotify", "spot", true)).into_response()
        }
        Some("refresh_token") => {
            fake.refresh_calls += 1;
            let known = field("refresh_token")
                .and_then(|token| fake.refreshes.get(token))
                .copied();
            if known != Some("spotify") {
                return (Code::BAD_REQUEST, Json(json!({ "error": "invalid_grant" })))
                    .into_response();
            }
            Json(issue(&mut fake, "spotify", "spot", true)).into_response()
        }
        _ => (
            Code::BAD_REQUEST,
            Json(json!({ "error": "unsupported_grant_type" })),
        )
            .into_response(),
    }
}

async fn spotify_me(State(fake): State<Shared>, headers: HeaderMap) -> Response {
    let fake = fake.lock().expect("fake");
    match fake.tokens.get(&bearer(&headers)) {
        Some(("spotify", false)) => Json(json!({
            "id": "wizzler",
            "display_name": "Wiz en musique",
            "followers": { "total": 42 },
            "product": "premium"
        }))
        .into_response(),
        _ => Code::UNAUTHORIZED.into_response(),
    }
}

async fn spotify_playing(State(fake): State<Shared>, headers: HeaderMap) -> Response {
    let fake = fake.lock().expect("fake");
    if fake.tokens.get(&bearer(&headers)) != Some(&("spotify", false)) {
        return Code::UNAUTHORIZED.into_response();
    }
    if !fake.spotify_playing {
        return Code::NO_CONTENT.into_response();
    }
    Json(json!({
        "is_playing": true,
        "progress_ms": 42_000,
        "currently_playing_type": "track",
        "item": {
            "name": "Clair de lune",
            "duration_ms": 300_000,
            "artists": [{ "name": "Debussy" }]
        }
    }))
    .into_response()
}

async fn twitch_token(
    State(fake): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let mut fake = fake.lock().expect("fake");
    fake.token_calls += 1;
    let field = |name: &str| form.get(name).map(String::as_str);
    if field("client_id") != Some(TWITCH_ID) || field("client_secret") != Some(TWITCH_SECRET) {
        return (
            Code::BAD_REQUEST,
            Json(json!({ "message": "invalid client" })),
        )
            .into_response();
    }
    match field("grant_type") {
        Some("authorization_code") => {
            let code = field("code").unwrap_or_default().to_string();
            if !code_ok(&mut fake, &code, field("code_verifier")) {
                return (
                    Code::BAD_REQUEST,
                    Json(json!({ "message": "Invalid authorization code" })),
                )
                    .into_response();
            }
            Json(issue(&mut fake, "twitch", "twi", true)).into_response()
        }
        Some("refresh_token") => {
            fake.refresh_calls += 1;
            let known = field("refresh_token")
                .and_then(|token| fake.refreshes.get(token))
                .copied();
            if known != Some("twitch") {
                return (
                    Code::BAD_REQUEST,
                    Json(json!({ "message": "Invalid refresh token" })),
                )
                    .into_response();
            }
            Json(issue(&mut fake, "twitch", "twi", true)).into_response()
        }
        _ => Code::BAD_REQUEST.into_response(),
    }
}

async fn twitch_users(State(fake): State<Shared>, headers: HeaderMap) -> Response {
    let fake = fake.lock().expect("fake");
    let client = headers
        .get("client-id")
        .and_then(|value| value.to_str().ok());
    if client != Some(TWITCH_ID) || fake.tokens.get(&bearer(&headers)) != Some(&("twitch", false)) {
        return Code::UNAUTHORIZED.into_response();
    }
    Json(json!({ "data": [{
        "id": "141981764",
        "login": "rcordlive",
        "display_name": "RcordLive",
        "created_at": "2016-12-14T20:32:28Z",
        "broadcaster_type": "affiliate"
    }]}))
    .into_response()
}

fn riot_basic() -> String {
    format!(
        "Basic {}",
        rcord_server::turn::encode_base64(format!("{RIOT_ID}:{RIOT_SECRET}").as_bytes())
    )
}

fn riot_issue(fake: &mut Fake) -> Value {
    fake.issued += 1;
    let body = "Q".repeat(700);
    let access = format!(
        "eyJraWQiOiJzMSIsImFsZyI6IlJTMjU2In0.{body}.riot-access-plaintext-{}",
        fake.issued
    );
    let refresh = format!(
        "eyJhbGciOiJSUzI1NiJ9.{body}.riot-refresh-plaintext-{}",
        fake.issued
    );
    fake.tokens.insert(access.clone(), ("riot", false));
    fake.refreshes.insert(refresh.clone(), "riot");
    json!({
        "access_token": access,
        "refresh_token": refresh,
        "id_token": "eyJhbGciOiJSUzI1NiJ9.e30.sig",
        "token_type": "Bearer",
        "scope": "openid offline_access",
        "expires_in": 600
    })
}

async fn riot_token(
    State(fake): State<Shared>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let mut fake = fake.lock().expect("fake");
    fake.token_calls += 1;
    let field = |name: &str| form.get(name).map(String::as_str);
    let authorization = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok());
    if authorization != Some(riot_basic().as_str())
        || form.contains_key("client_secret")
        || form.contains_key("client_id")
    {
        return (
            Code::UNAUTHORIZED,
            Json(json!({ "error": "invalid_client" })),
        )
            .into_response();
    }
    match field("grant_type") {
        Some("authorization_code") => {
            if !field("redirect_uri")
                .unwrap_or_default()
                .ends_with("/api/v1/connections/riot/callback")
            {
                return (Code::BAD_REQUEST, Json(json!({ "error": "invalid_grant" })))
                    .into_response();
            }
            let code = field("code").unwrap_or_default().to_string();
            if !code_ok(&mut fake, &code, field("code_verifier")) {
                return (Code::BAD_REQUEST, Json(json!({ "error": "invalid_grant" })))
                    .into_response();
            }
            Json(riot_issue(&mut fake)).into_response()
        }
        Some("refresh_token") => {
            fake.riot_refresh_calls += 1;
            let presented = field("refresh_token").unwrap_or_default().to_string();
            if fake.refreshes.remove(&presented) != Some("riot") {
                return (Code::BAD_REQUEST, Json(json!({ "error": "invalid_grant" })))
                    .into_response();
            }
            Json(riot_issue(&mut fake)).into_response()
        }
        _ => (
            Code::BAD_REQUEST,
            Json(json!({ "error": "unsupported_grant_type" })),
        )
            .into_response(),
    }
}

async fn riot_account(State(fake): State<Shared>, headers: HeaderMap) -> Response {
    let mut fake = fake.lock().expect("fake");
    let host = headers
        .get("host")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    fake.riot_hosts_seen.push(host.clone());
    if host != fake.riot_host {
        return (
            Code::NOT_FOUND,
            Json(json!({ "status": { "status_code": 404 } })),
        )
            .into_response();
    }
    if fake.tokens.get(&bearer(&headers)) != Some(&("riot", false)) {
        return (
            Code::UNAUTHORIZED,
            Json(json!({ "status": { "message": "Unauthorized", "status_code": 401 } })),
        )
            .into_response();
    }
    Json(json!({
        "puuid": RIOT_PUUID,
        "gameName": fake.riot_game_name,
        "tagLine": fake.riot_tag_line
    }))
    .into_response()
}

async fn steam_check(
    State(fake): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let mut fake = fake.lock().expect("fake");
    fake.steam_checks += 1;
    let field = |name: &str| form.get(name).map(String::as_str);
    let valid = field("openid.mode") == Some("check_authentication")
        && field("openid.sig") == Some(STEAM_SIG)
        && field("openid.claimed_id")
            == Some(&format!("https://steamcommunity.com/openid/id/{STEAM_ID}"));
    format!("ns:{OPENID_NS}\nis_valid:{valid}\n").into_response()
}

async fn steam_summaries(
    axum::extract::Query(query): axum::extract::Query<HashMap<String, String>>,
) -> Response {
    if query.get("key").map(String::as_str) != Some(STEAM_KEY) {
        return Code::FORBIDDEN.into_response();
    }
    Json(json!({ "response": { "players": [{
        "steamid": STEAM_ID,
        "personaname": "Gaben de test",
        "timecreated": 1_586_131_200
    }]}}))
    .into_response()
}

async fn well_known(State(fake): State<Shared>, headers: HeaderMap) -> Response {
    let mut fake = fake.lock().expect("fake");
    fake.web_hits += 1;
    let host = headers
        .get("host")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    if host == "plain-redirect.org" {
        return (
            Code::FOUND,
            [(
                "location",
                "http://plain-redirect.org/.well-known/rcord-verification.txt",
            )],
        )
            .into_response();
    }
    match fake.well_known.get(&host) {
        Some(body) => body.clone().into_response(),
        None => Code::NOT_FOUND.into_response(),
    }
}

async fn spawn_fake(fake: Shared) -> SocketAddr {
    let app = Router::new()
        .route("/login/oauth/access_token", post(github_token))
        .route("/user", get(github_user))
        .route("/api/token", post(spotify_token))
        .route("/v1/me", get(spotify_me))
        .route("/v1/me/player/currently-playing", get(spotify_playing))
        .route("/oauth2/token", post(twitch_token))
        .route("/helix/users", get(twitch_users))
        .route("/openid/login", post(steam_check))
        .route("/ISteamUser/GetPlayerSummaries/v2/", get(steam_summaries))
        .route("/.well-known/rcord-verification.txt", get(well_known))
        .route("/token", post(riot_token))
        .route("/riot/account/v1/accounts/me", get(riot_account))
        .with_state(fake);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("fake port");
    let addr = listener.local_addr().expect("fake address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

async fn spawn_dns(zone: Zone) -> SocketAddr {
    let socket = UdpSocket::bind("127.0.0.1:0").await.expect("dns port");
    let addr = socket.local_addr().expect("dns address");
    tokio::spawn(async move {
        let mut buffer = [0u8; 1500];
        loop {
            let Ok((read, peer)) = socket.recv_from(&mut buffer).await else {
                return;
            };
            let query = &buffer[..read];
            let Some((name, kind)) = question_of(query) else {
                continue;
            };
            let records = zone
                .lock()
                .expect("zone")
                .get(&(name, kind))
                .cloned()
                .unwrap_or_default();
            let code = if records.is_empty() { 3 } else { 0 };
            if let Some(reply) = encode_answer(query, &records, code, false) {
                let _ = socket.send_to(&reply, peer).await;
            }
        }
    });
    addr
}

fn credentials() -> Vec<(ConnectionProvider, Credentials)> {
    vec![
        (
            ConnectionProvider::Github,
            Credentials {
                client_id: GITHUB_ID.into(),
                client_secret: GITHUB_SECRET.into(),
            },
        ),
        (
            ConnectionProvider::Spotify,
            Credentials {
                client_id: SPOTIFY_ID.into(),
                client_secret: String::new(),
            },
        ),
        (
            ConnectionProvider::Twitch,
            Credentials {
                client_id: TWITCH_ID.into(),
                client_secret: TWITCH_SECRET.into(),
            },
        ),
        (
            ConnectionProvider::Steam,
            Credentials {
                client_id: String::new(),
                client_secret: STEAM_KEY.into(),
            },
        ),
        (
            ConnectionProvider::Riot,
            Credentials {
                client_id: RIOT_ID.into(),
                client_secret: RIOT_SECRET.into(),
            },
        ),
    ]
}

async fn spawn(label: &str, setup: Setup) -> Harness {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    spawn_on(label, setup, listener, None).await
}

async fn spawn_on(
    label: &str,
    setup: Setup,
    listener: TcpListener,
    ui: Option<PathBuf>,
) -> Harness {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let addr = listener.local_addr().expect("local address");
    let fake: Shared = Arc::new(Mutex::new(Fake {
        github_login: "octocat".into(),
        github_followers: 3,
        riot_game_name: "Faker".into(),
        riot_tag_line: "KR1".into(),
        riot_host: RIOT_EUROPE.into(),
        ..Fake::default()
    }));
    let zone: Zone = Arc::new(Mutex::new(HashMap::new()));
    let fake_addr = spawn_fake(Arc::clone(&fake)).await;
    let dns_addr = spawn_dns(Arc::clone(&zone)).await;
    let mut state = AppState::new(db, config);
    state.http = Arc::new(HttpPolicy {
        ui_dir: ui,
        ..HttpPolicy::default()
    });
    if setup == Setup::Stage {
        state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    }
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    state.outbound = Arc::new(Outbound::new(Network::pinned(
        PROVIDER_HOSTS.map(|host| (host, fake_addr)),
    )));
    let mut service = match setup {
        Setup::Bare => ConnectionService::default(),
        Setup::Full | Setup::PublicWeb | Setup::RiotAmericas => ConnectionService::configure(
            Some(&format!("http://{addr}")),
            Some(ENC_KEY),
            credentials(),
        )
        .expect("connection service"),
        Setup::Stage => ConnectionService::configure(
            Some(&format!("http://{addr}")),
            Some(ENC_KEY),
            credentials()
                .into_iter()
                .filter(|(provider, _)| *provider != ConnectionProvider::Twitch)
                .collect(),
        )
        .expect("connection service"),
    };
    if setup == Setup::RiotAmericas {
        service.riot_region = RiotRegion::Americas;
    }
    if setup != Setup::Bare {
        service.dns = Resolver::new(Some(dns_addr));
        service.web = if setup == Setup::PublicWeb {
            Network::Public
        } else {
            Network::pinned(WEB_HOSTS.map(|host| (host, fake_addr)))
        };
    }
    state.connections = Arc::new(service);
    let app = rcord_server::app::router(state.clone());
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    Harness {
        http: format!("http://{addr}"),
        gateway: format!("ws://{addr}/gateway"),
        client: Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("client"),
        state,
        fake,
        zone,
        files,
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

fn pairs_of(url: &Url) -> Vec<(String, String)> {
    url.query_pairs().into_owned().collect()
}

fn value_of(pairs: &[(String, String)], name: &str) -> Option<String> {
    pairs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

fn encoded(pairs: &[(&str, &str)]) -> String {
    let mut url = Url::parse("http://query.test/").expect("base");
    url.query_pairs_mut().extend_pairs(pairs);
    url.query().unwrap_or_default().to_string()
}

impl Harness {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, Some(&account.token), None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(&account.token), Some(body))
            .await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, Some(&account.token), Some(body))
            .await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, Some(&account.token), None)
            .await
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .call(
                Method::POST,
                "/auth/register",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: id_of(&body["user"]["id"]),
            username: username.to_string(),
        }
    }

    async fn guild_with(&self, owner: &Account, members: &[&Account]) {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": "QG" })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = id_of(&guild["id"]);
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
    }

    async fn page(
        &self,
        url: &str,
        cookie: Option<&str>,
    ) -> (StatusCode, String, reqwest::header::HeaderMap) {
        let mut request = self.client.get(url);
        if let Some(cookie) = cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = request.send().await.expect("page request");
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.text().await.expect("page body");
        (status, body, headers)
    }

    async fn authorize(
        &self,
        account: &Account,
        provider: &str,
        body: Value,
    ) -> (StatusCode, Value, reqwest::header::HeaderMap) {
        let response = self
            .client
            .post(self.url(&format!("/users/@me/connections/{provider}/authorize")))
            .bearer_auth(&account.token)
            .json(&body)
            .send()
            .await
            .expect("authorize request");
        let status = response.status();
        let headers = response.headers().clone();
        let text = response.text().await.expect("authorize body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
            headers,
        )
    }

    async fn begin(&self, account: &Account, provider: &str) -> Flow {
        let (status, authorized, headers) = self.authorize(account, provider, json!({})).await;
        assert_eq!(status, StatusCode::OK, "authorize {provider}: {authorized}");
        assert_eq!(authorized["code_required"], false);
        assert_eq!(
            headers.get(CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
        let location =
            Url::parse(authorized["url"].as_str().expect("provider url")).expect("provider url");
        assert!(
            !location.as_str().starts_with(&self.http) && !location.as_str().contains("ticket"),
            "the provider address carries no transferable ticket: {location}"
        );
        let set_cookie = headers
            .get(SET_COOKIE)
            .and_then(|value| value.to_str().ok())
            .expect("binding cookie")
            .to_string();
        assert!(set_cookie.contains("HttpOnly"), "{set_cookie}");
        assert!(set_cookie.contains("SameSite=Lax"), "{set_cookie}");
        assert!(
            set_cookie.contains("Path=/api/v1/connections/"),
            "{set_cookie}"
        );
        let cookie = set_cookie
            .split(';')
            .next()
            .expect("cookie pair")
            .to_string();
        let pairs = pairs_of(&location);
        let state = if provider == "steam" {
            let back = Url::parse(&value_of(&pairs, "openid.return_to").expect("return_to"))
                .expect("return url");
            value_of(&pairs_of(&back), "state").expect("steam state")
        } else {
            value_of(&pairs, "state").expect("state")
        };
        Flow {
            location,
            cookie,
            state,
            pairs,
        }
    }

    fn callback(&self, provider: &str, query: &str) -> String {
        format!(
            "{}/api/v1/connections/{provider}/callback?{query}",
            self.http
        )
    }

    async fn approve(&self, provider: &str, flow: &Flow) -> (StatusCode, String) {
        let code = format!(
            "ok.{}",
            value_of(&flow.pairs, "code_challenge").expect("PKCE challenge")
        );
        let query = encoded(&[("code", &code), ("state", &flow.state)]);
        let (status, body, _) = self
            .page(&self.callback(provider, &query), Some(&flow.cookie))
            .await;
        (status, body)
    }

    async fn link(&self, account: &Account, provider: &str) -> Value {
        let flow = self.begin(account, provider).await;
        let (status, body) = self.approve(provider, &flow).await;
        assert_eq!(status, StatusCode::OK, "{provider}: {body}");
        assert!(body.contains("data-outcome=\"linked\""), "{body}");
        let (_, list) = self.get("/users/@me/connections", account).await;
        list.as_array()
            .expect("connections")
            .iter()
            .find(|connection| connection["provider"] == provider)
            .cloned()
            .expect("linked connection")
    }

    async fn stored_tokens(
        &self,
        provider: &str,
    ) -> Vec<(Option<String>, Option<String>, i64, String)> {
        sqlx::query_as::<_, (Option<String>, Option<String>, i64, String)>(
            "SELECT access_token, refresh_token, user_id, external_id FROM user_connections WHERE provider = ?",
        )
        .bind(provider)
        .fetch_all(&self.state.db.pool)
        .await
        .expect("stored tokens")
    }

    async fn cleanup(&self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

async fn next_frame(socket: &mut Socket) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("gateway frame before timeout")
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).expect("gateway json");
        }
    }
}

async fn next_dispatch(socket: &mut Socket, event: &str) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event {
            return frame["d"].clone();
        }
    }
}

async fn connect_as(harness: &Harness, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&harness.gateway)
        .await
        .expect("gateway upgrade");
    let hello = next_frame(&mut socket).await;
    assert_eq!(hello["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    next_dispatch(&mut socket, "READY").await;
    socket
}

#[tokio::test]
async fn github_flow_links_a_verified_account_with_pkce_and_sealed_tokens() {
    let harness = spawn("github", Setup::Full).await;
    let alice = harness.register("alice_gh").await;
    let mut socket = connect_as(&harness, &alice).await;
    let flow = harness.begin(&alice, "github").await;
    assert_eq!(
        flow.location.as_str().split('?').next(),
        Some("https://github.com/login/oauth/authorize")
    );
    assert_eq!(
        value_of(&flow.pairs, "client_id").as_deref(),
        Some(GITHUB_ID)
    );
    assert_eq!(
        value_of(&flow.pairs, "redirect_uri"),
        Some(format!(
            "{}/api/v1/connections/github/callback",
            harness.http
        ))
    );
    assert_eq!(
        value_of(&flow.pairs, "code_challenge_method").as_deref(),
        Some("S256")
    );
    assert_eq!(value_of(&flow.pairs, "client_secret"), None);
    let wrong_code = encoded(&[("code", "ok.not-the-challenge"), ("state", &flow.state)]);
    let (status, body, _) = harness
        .page(&harness.callback("github", &wrong_code), Some(&flow.cookie))
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_GATEWAY,
        "a wrong PKCE verifier fails: {body}"
    );
    assert!(body.contains("provider_failed"));
    let flow = harness.begin(&alice, "github").await;
    let code = format!(
        "ok.{}",
        value_of(&flow.pairs, "code_challenge").expect("challenge")
    );
    let query = encoded(&[("code", &code), ("state", &flow.state)]);
    let (status, body, headers) = harness
        .page(&harness.callback("github", &query), Some(&flow.cookie))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("« octocat »"), "{body}");
    assert!(body.contains(&format!("« {} »", alice.username)), "{body}");
    assert!(!body.contains("<script"));
    let policy = headers
        .get(CONTENT_SECURITY_POLICY)
        .and_then(|value| value.to_str().ok())
        .expect("page policy");
    assert!(policy.starts_with("default-src 'none'"), "{policy}");
    assert!(
        !policy.contains("script-src") && !policy.contains("unsafe"),
        "{policy}"
    );
    assert_eq!(
        headers.get("cache-control").and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    assert!(headers
        .get(SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|cookie| cookie.contains("Max-Age=0")));
    let update = next_dispatch(&mut socket, "USER_CONNECTIONS_UPDATE").await;
    assert_eq!(update["connections"][0]["provider"], "github");
    assert_eq!(update["connections"][0]["name"], "octocat");
    let (status, replayed, _) = harness
        .page(&harness.callback("github", &query), Some(&flow.cookie))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{replayed}");
    assert!(replayed.contains("data-outcome=\"expired\""));
    let (status, list) = harness.get("/users/@me/connections", &alice).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let connection = &list[0];
    assert_eq!(list.as_array().map(Vec::len), Some(1));
    assert_eq!(connection["external_id"], "583231");
    assert_eq!(connection["verified"], true);
    assert_eq!(connection["profile_url"], "https://github.com/octocat");
    assert_eq!(connection["metadata"]["member_since"], 1_586_131_200);
    assert_eq!(connection["metadata"]["repositories"], 8);
    assert_eq!(connection["refreshable"], true);
    assert_eq!(connection["show_on_profile"], true);
    let stored = harness.stored_tokens("github").await;
    assert_eq!(stored.len(), 1);
    let (access, refresh, user_id, external) = &stored[0];
    let sealed = access.as_deref().expect("sealed access token");
    assert!(sealed.starts_with("enc2:"), "{sealed}");
    assert!(!sealed.contains("plaintext"));
    assert_eq!(refresh, &None);
    let owner = UserId::from_u64(*user_id as u64);
    let plain = harness
        .state
        .connections
        .open_token(
            owner,
            ConnectionProvider::Github,
            Column::Access,
            external,
            sealed,
        )
        .expect("AES-256-GCM opens with the right key and binding");
    assert_eq!(
        harness.state.connections.open_token(
            owner,
            ConnectionProvider::Github,
            Column::Refresh,
            external,
            sealed,
        ),
        None,
        "an access token cannot be read as a refresh token"
    );
    assert!(plain.starts_with("gho-access-plaintext-"), "{plain}");
    let other_key = ConnectionService::configure(
        Some(&harness.http),
        Some("0000000000000000000000000000000000000000000000000000000000000001"),
        Vec::new(),
    )
    .expect("other key");
    assert_eq!(
        other_key.open_token(
            owner,
            ConnectionProvider::Github,
            Column::Access,
            external,
            sealed
        ),
        None
    );
    let (_, export) = harness.get("/users/@me/connections", &alice).await;
    let (_, profile) = harness.get(&format!("/users/{}", alice.id), &alice).await;
    let (_, providers) = harness.get("/connections/providers", &alice).await;
    for answer in [&export, &profile, &providers] {
        let text = answer.to_string();
        assert!(!text.contains(&plain), "the token never leaves the server");
        assert!(!text.contains("enc2:"), "nor its sealed form");
        assert!(!text.contains(GITHUB_SECRET));
    }
    let raw: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND sql LIKE '%access_token%'",
    )
    .fetch_all(&harness.state.db.pool)
    .await
    .expect("schema");
    assert_eq!(raw.len(), 1);
    let plaintext_rows: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM user_connections WHERE access_token LIKE ?1 OR refresh_token LIKE ?1",
    )
    .bind("%plaintext%")
    .fetch_one(&harness.state.db.pool)
    .await
    .expect("scan");
    assert_eq!(plaintext_rows.0, 0);
    harness.cleanup().await;
}

#[tokio::test]
async fn forged_expired_foreign_and_replayed_states_are_refused() {
    let harness = spawn("states", Setup::Full).await;
    let alice = harness.register("alice_states").await;
    let bob = harness.register("bob_states").await;
    let flow = harness.begin(&alice, "github").await;
    let (nonce, signature) = flow.state.split_once('.').expect("signed state");
    let mut flipped = signature.to_string();
    let last = flipped.pop().expect("char");
    flipped.push(if last == 'A' { 'B' } else { 'A' });
    let forged = format!("{nonce}.{flipped}");
    let query = encoded(&[("code", "ok.x"), ("state", &forged)]);
    let (status, body, _) = harness
        .page(&harness.callback("github", &query), Some(&flow.cookie))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body.contains("data-outcome=\"invalid\""),
        "a forged signature"
    );
    let (_, body) = harness.approve("github", &flow).await;
    assert!(
        body.contains("data-outcome=\"expired\""),
        "the forged attempt consumed the flow"
    );
    for malformed in [
        "",
        "pas-un-state",
        "a.b",
        &format!("{}.{}", "A".repeat(43), "B".repeat(43)),
    ] {
        let query = encoded(&[("code", "ok.x"), ("state", malformed)]);
        let (status, body, _) = harness
            .page(&harness.callback("github", &query), Some(&flow.cookie))
            .await;
        assert!(status.is_client_error(), "{malformed}: {status}");
        assert!(
            body.contains("data-outcome=\"invalid\"") || body.contains("data-outcome=\"expired\""),
            "{malformed}: {body}"
        );
    }
    let flow = harness.begin(&alice, "github").await;
    let (nonce, _) = flow.state.split_once('.').expect("signed state");
    let past = now_secs() - 5;
    sqlx::query("UPDATE connection_flows SET expires_at = ? WHERE user_id = ?")
        .bind(past)
        .bind(alice.id.as_u64() as i64)
        .execute(&harness.state.db.pool)
        .await
        .expect("time passes");
    let aged = harness.state.connections.signed_state(
        nonce,
        UserId::from_u64(alice.id.as_u64()),
        ConnectionProvider::Github,
        past,
    );
    let query = encoded(&[("code", "ok.x"), ("state", &aged)]);
    let (status, body, _) = harness
        .page(&harness.callback("github", &query), Some(&flow.cookie))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("data-outcome=\"expired\""), "{body}");
    let alice_flow = harness.begin(&alice, "github").await;
    let bob_flow = harness.begin(&bob, "github").await;
    let query = encoded(&[("code", "ok.x"), ("state", &alice_flow.state)]);
    let (status, body, _) = harness
        .page(&harness.callback("github", &query), Some(&bob_flow.cookie))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(
        body.contains("data-outcome=\"other_browser\""),
        "Bob's browser carries Alice's state"
    );
    let (status, body) = harness.approve("github", &bob_flow).await;
    assert_eq!(status, StatusCode::OK, "Bob's own flow still works: {body}");
    let other_flow = harness.begin(&alice, "github").await;
    let query = encoded(&[("code", "ok.x"), ("state", &other_flow.state)]);
    let (status, body, _) = harness
        .page(&harness.callback("github", &query), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(
        body.contains("data-outcome=\"other_browser\""),
        "no binding cookie at all"
    );
    let claimed = harness.begin(&alice, "github").await;
    let (nonce, _) = claimed.state.split_once('.').expect("signed state");
    let expires: (i64,) =
        sqlx::query_as("SELECT expires_at FROM connection_flows WHERE user_id = ?")
            .bind(alice.id.as_u64() as i64)
            .fetch_one(&harness.state.db.pool)
            .await
            .expect("flow");
    let as_bob = harness.state.connections.signed_state(
        nonce,
        UserId::from_u64(bob.id.as_u64()),
        ConnectionProvider::Github,
        expires.0,
    );
    let query = encoded(&[("code", "ok.x"), ("state", &as_bob)]);
    let (status, body, _) = harness
        .page(&harness.callback("github", &query), Some(&claimed.cookie))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body.contains("data-outcome=\"invalid\""),
        "a state re-signed for another user"
    );
    let (status, steam_state, _) = harness
        .page(
            &harness.callback("steam", &encoded(&[("state", &claimed.state)])),
            Some(&claimed.cookie),
        )
        .await;
    assert!(status.is_client_error(), "{steam_state}");
    let (_, alice_list) = harness.get("/users/@me/connections", &alice).await;
    assert_eq!(alice_list, json!([]), "nothing was linked to Alice");
    let (_, bob_list) = harness.get("/users/@me/connections", &bob).await;
    assert_eq!(bob_list.as_array().map(Vec::len), Some(1));
    let twitch_flow = harness.begin(&alice, "twitch").await;
    let crossed = encoded(&[("code", "ok.x"), ("state", &twitch_flow.state)]);
    let (status, body, _) = harness
        .page(
            &harness.callback("github", &crossed),
            Some(&twitch_flow.cookie),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body.contains("data-outcome=\"invalid\""),
        "a state is bound to its provider"
    );
    let (_, body) = harness.approve("twitch", &twitch_flow).await;
    assert!(
        body.contains("data-outcome=\"expired\""),
        "the crossed attempt consumed the Twitch flow"
    );
    let mut limited = false;
    for _ in 0..12 {
        let (status, _) = harness
            .post(
                "/users/@me/connections/spotify/authorize",
                &alice,
                json!({}),
            )
            .await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            break;
        }
        assert_eq!(status, StatusCode::OK);
    }
    assert!(limited, "authorize is rate limited");
    harness.cleanup().await;
}

#[tokio::test]
async fn steam_openid_flow_checks_the_assertion_with_steam() {
    let harness = spawn("steam", Setup::Full).await;
    let alice = harness.register("alice_steam").await;
    let flow = harness.begin(&alice, "steam").await;
    assert_eq!(flow.location.as_str().split('?').next(), Some(STEAM_LOGIN));
    assert_eq!(
        value_of(&flow.pairs, "openid.mode").as_deref(),
        Some("checkid_setup")
    );
    assert_eq!(
        value_of(&flow.pairs, "openid.realm"),
        Some(format!("{}/", harness.http))
    );
    let back = value_of(&flow.pairs, "openid.return_to").expect("return_to");
    assert!(back.starts_with(&format!(
        "{}/api/v1/connections/steam/callback?state=",
        harness.http
    )));
    let assertion = |claimed: &str, sig: &str, return_to: &str| {
        encoded(&[
            ("openid.ns", OPENID_NS),
            ("openid.mode", "id_res"),
            ("openid.op_endpoint", STEAM_LOGIN),
            ("openid.claimed_id", claimed),
            ("openid.identity", claimed),
            ("openid.return_to", return_to),
            ("openid.response_nonce", "2026-11-30T10:00:00Z0123456789"),
            ("openid.assoc_handle", "1234567890"),
            (
                "openid.signed",
                "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle",
            ),
            ("openid.sig", sig),
        ])
    };
    let claimed = format!("https://steamcommunity.com/openid/id/{STEAM_ID}");
    let forged = format!("{back}&{}", assertion(&claimed, "forged-signature", &back));
    let (status, body, _) = harness.page(&forged, Some(&flow.cookie)).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert!(body.contains("data-outcome=\"provider_failed\""));
    assert_eq!(harness.fake.lock().expect("fake").steam_checks, 1);
    let flow = harness.begin(&alice, "steam").await;
    let back = value_of(&flow.pairs, "openid.return_to").expect("return_to");
    let elsewhere = back.replace("callback?state=", "callback?other=1&state=");
    let moved = format!("{back}&{}", assertion(&claimed, STEAM_SIG, &elsewhere));
    let (status, body, _) = harness.page(&moved, Some(&flow.cookie)).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert_eq!(
        harness.fake.lock().expect("fake").steam_checks,
        1,
        "an assertion for another return address is refused before asking Steam"
    );
    let flow = harness.begin(&alice, "steam").await;
    let back = value_of(&flow.pairs, "openid.return_to").expect("return_to");
    let cancelled = format!(
        "{back}&{}",
        encoded(&[("openid.ns", OPENID_NS), ("openid.mode", "cancel")])
    );
    let (status, body, _) = harness.page(&cancelled, Some(&flow.cookie)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("data-outcome=\"cancelled\""));
    let flow = harness.begin(&alice, "steam").await;
    let back = value_of(&flow.pairs, "openid.return_to").expect("return_to");
    let genuine = format!("{back}&{}", assertion(&claimed, STEAM_SIG, &back));
    let (status, body, _) = harness.page(&genuine, Some(&flow.cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("« Gaben de test »"), "{body}");
    let (_, list) = harness.get("/users/@me/connections", &alice).await;
    let steam = &list[0];
    assert_eq!(steam["provider"], "steam");
    assert_eq!(steam["external_id"], STEAM_ID);
    assert_eq!(
        steam["profile_url"],
        format!("https://steamcommunity.com/profiles/{STEAM_ID}")
    );
    assert_eq!(steam["metadata"]["member_since"], 1_586_131_200);
    let stored = harness.stored_tokens("steam").await;
    assert_eq!(stored[0].0, None, "OpenID leaves no token to store");
    let (status, refreshed) = harness
        .post(
            &format!(
                "/users/@me/connections/{}/refresh",
                steam["id"].as_str().expect("id")
            ),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    assert_eq!(refreshed["name"], "Gaben de test");
    harness.cleanup().await;
}

#[tokio::test]
async fn domains_are_verified_by_dns_or_well_known_behind_ssrf_guards() {
    let harness = spawn("domain", Setup::Full).await;
    let alice = harness.register("alice_domain").await;
    let bob = harness.register("bob_domain").await;
    for refused in [
        "127.0.0.1",
        "localhost",
        "10.0.0.1",
        "169.254.169.254",
        "[::1]",
        "intranet.local",
        "https://alice-site.org",
        "alice-site.org:8443",
    ] {
        let (status, body) = harness
            .post(
                "/users/@me/connections/domain/challenge",
                &alice,
                json!({ "domain": refused }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}: {body}");
        assert_eq!(body["code"], 40092, "{refused}");
    }
    let (status, challenge) = harness
        .post(
            "/users/@me/connections/domain/challenge",
            &alice,
            json!({ "domain": "Alice-Site.org." }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{challenge}");
    assert_eq!(challenge["domain"], "alice-site.org");
    assert_eq!(challenge["record_name"], "_rcord.alice-site.org");
    let token = challenge["token"].as_str().expect("token").to_string();
    assert_eq!(token.len(), 43);
    assert_eq!(
        challenge["record_value"],
        format!("rcord-verification={token}")
    );
    assert_eq!(
        challenge["well_known_url"],
        "https://alice-site.org/.well-known/rcord-verification.txt"
    );
    let (status, body) = harness
        .post(
            "/users/@me/connections/domain/verify",
            &alice,
            json!({ "domain": "alice-site.org", "method": "dns" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], 40093, "nothing published yet");
    harness.zone.lock().expect("zone").insert(
        ("_rcord.alice-site.org".into(), 16),
        vec![
            Record::Text("v=spf1 -all".into()),
            Record::Text(format!("rcord-verification={token}")),
        ],
    );
    let (status, body) = harness
        .post(
            "/users/@me/connections/domain/verify",
            &bob,
            json!({ "domain": "alice-site.org" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body["code"], 40096,
        "Bob never asked for a token for this domain"
    );
    let (status, verified) = harness
        .post(
            "/users/@me/connections/domain/verify",
            &alice,
            json!({ "domain": "alice-site.org", "method": "dns" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{verified}");
    assert_eq!(verified["provider"], "domain");
    assert_eq!(verified["name"], "alice-site.org");
    assert_eq!(verified["profile_url"], "https://alice-site.org");
    assert!(verified["metadata"]["verified_at"].as_i64().is_some());
    let (status, again) = harness
        .post(
            "/users/@me/connections/domain/challenge",
            &alice,
            json!({ "domain": "alice-site.org" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        again["token"],
        token.as_str(),
        "a verified domain keeps its token"
    );
    let (status, refreshed) = harness
        .post(
            &format!(
                "/users/@me/connections/{}/refresh",
                verified["id"].as_str().expect("id")
            ),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the record is checked again: {refreshed}"
    );
    harness.zone.lock().expect("zone").clear();
    let (status, gone) = harness
        .post(
            &format!(
                "/users/@me/connections/{}/refresh",
                verified["id"].as_str().expect("id")
            ),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{gone}");
    assert_eq!(gone["code"], 40093);
    let (_, blog) = harness
        .post(
            "/users/@me/connections/domain/challenge",
            &bob,
            json!({ "domain": "bob-blog.org" }),
        )
        .await;
    let blog_token = blog["token"].as_str().expect("token").to_string();
    harness.fake.lock().expect("fake").well_known.insert(
        "bob-blog.org".into(),
        format!("# rcord\nrcord-verification={blog_token}\n"),
    );
    let (status, verified) = harness
        .post(
            "/users/@me/connections/domain/verify",
            &bob,
            json!({ "domain": "bob-blog.org", "method": "http" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{verified}");
    let (_, plain) = harness
        .post(
            "/users/@me/connections/domain/challenge",
            &bob,
            json!({ "domain": "plain-redirect.org" }),
        )
        .await;
    assert!(plain["token"].is_string());
    let (status, body) = harness
        .post(
            "/users/@me/connections/domain/verify",
            &bob,
            json!({ "domain": "plain-redirect.org", "method": "http" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body["code"], 40094,
        "a redirection to plain http is refused"
    );
    harness.cleanup().await;

    let public = spawn("domain-ssrf", Setup::PublicWeb).await;
    let carol = public.register("carol_ssrf").await;
    for (domain, address) in [
        ("evil-loopback.org", "127.0.0.1"),
        ("evil-private.org", "10.0.0.8"),
        ("evil-metadata.org", "169.254.169.254"),
        ("evil-six.org", "::1"),
    ] {
        let address: IpAddr = address.parse().expect("address");
        let kind = if address.is_ipv4() { 1 } else { 28 };
        public
            .zone
            .lock()
            .expect("zone")
            .insert((domain.into(), kind), vec![Record::Address(address)]);
        let (status, _) = public
            .post(
                "/users/@me/connections/domain/challenge",
                &carol,
                json!({ "domain": domain }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{domain}");
        let (status, body) = public
            .post(
                "/users/@me/connections/domain/verify",
                &carol,
                json!({ "domain": domain, "method": "http" }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{domain}: {body}");
        assert_eq!(
            body["code"], 40094,
            "{domain} resolves to a private address"
        );
    }
    assert_eq!(
        public.fake.lock().expect("fake").web_hits,
        0,
        "no request ever left for a private address"
    );
    let (_, list) = public.get("/users/@me/connections", &carol).await;
    assert_eq!(list, json!([]));
    public.cleanup().await;
}

#[tokio::test]
async fn refresh_switches_public_profile_activity_and_unlinking() {
    let harness = spawn("lifecycle", Setup::Full).await;
    let alice = harness.register("alice_life").await;
    let bob = harness.register("bob_life").await;
    harness.guild_with(&alice, &[&bob]).await;
    let mut alice_socket = connect_as(&harness, &alice).await;
    let mut bob_socket = connect_as(&harness, &bob).await;
    let github = harness.link(&alice, "github").await;
    let spotify = harness.link(&alice, "spotify").await;
    let twitch = harness.link(&alice, "twitch").await;
    assert_eq!(spotify["name"], "Wiz en musique");
    assert_eq!(spotify["metadata"]["premium"], true);
    assert_eq!(spotify["metadata"]["followers"], 42);
    assert_eq!(twitch["profile_url"], "https://www.twitch.tv/rcordlive");
    assert_eq!(twitch["metadata"]["creator"], "affiliate");
    let github_id = github["id"].as_str().expect("id").to_string();
    let spotify_id = spotify["id"].as_str().expect("id").to_string();
    let twitch_id = twitch["id"].as_str().expect("id").to_string();
    {
        let mut fake = harness.fake.lock().expect("fake");
        fake.github_login = "octo-renamed".into();
        fake.github_followers = 99;
    }
    let (status, refreshed) = harness
        .post(
            &format!("/users/@me/connections/{github_id}/refresh"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    assert_eq!(refreshed["name"], "octo-renamed");
    assert_eq!(refreshed["profile_url"], "https://github.com/octo-renamed");
    assert_eq!(refreshed["metadata"]["followers"], 99);
    loop {
        let update = next_dispatch(&mut alice_socket, "USER_CONNECTIONS_UPDATE").await;
        if update["connections"]
            .as_array()
            .is_some_and(|list| list.iter().any(|entry| entry["name"] == "octo-renamed"))
        {
            break;
        }
    }
    let before = harness.stored_tokens("twitch").await[0].0.clone();
    sqlx::query("UPDATE user_connections SET token_expires_at = ? WHERE provider = 'twitch'")
        .bind(now_secs() - 10)
        .execute(&harness.state.db.pool)
        .await
        .expect("expired token");
    let refresh_calls = harness.fake.lock().expect("fake").refresh_calls;
    let (status, body) = harness
        .post(
            &format!("/users/@me/connections/{twitch_id}/refresh"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        harness.fake.lock().expect("fake").refresh_calls,
        refresh_calls + 1
    );
    let after = harness.stored_tokens("twitch").await[0].clone();
    assert_ne!(after.0, before, "a fresh sealed access token");
    assert!(after
        .0
        .as_deref()
        .is_some_and(|token| token.starts_with("enc2:")));
    assert!(after
        .1
        .as_deref()
        .is_some_and(|token| token.starts_with("enc2:")));
    for revoked in harness.fake.lock().expect("fake").tokens.values_mut() {
        if revoked.0 == "github" {
            revoked.1 = true;
        }
    }
    let (status, body) = harness
        .post(
            &format!("/users/@me/connections/{github_id}/refresh"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], 40095, "a token revoked at the provider");
    let (_, seen) = harness.get(&format!("/users/{}", alice.id), &bob).await;
    let shown = seen["details"]["connections"]
        .as_array()
        .expect("public list")
        .clone();
    assert_eq!(shown.len(), 3);
    let public_github = shown
        .iter()
        .find(|entry| entry["provider"] == "github")
        .expect("github");
    assert_eq!(public_github["name"], "octo-renamed");
    assert_eq!(public_github["verified"], true);
    assert_eq!(public_github["metadata"]["member_since"], 1_586_131_200);
    assert!(public_github.get("external_id").is_none());
    assert!(public_github.get("show_on_profile").is_none());
    assert!(!seen.to_string().contains("plaintext"));
    let (status, hidden) = harness
        .patch(
            &format!("/users/@me/connections/{twitch_id}"),
            &alice,
            json!({ "show_on_profile": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden["show_on_profile"], false);
    let (status, quiet) = harness
        .patch(
            &format!("/users/@me/connections/{github_id}"),
            &alice,
            json!({ "show_metadata": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{quiet}");
    let (_, seen) = harness.get(&format!("/users/{}", alice.id), &bob).await;
    let shown = seen["details"]["connections"]
        .as_array()
        .expect("public list")
        .clone();
    assert!(shown.iter().all(|entry| entry["provider"] != "twitch"));
    let public_github = shown
        .iter()
        .find(|entry| entry["provider"] == "github")
        .expect("github");
    assert!(public_github.get("metadata").is_none(), "{public_github}");
    let (status, body) = harness
        .patch(
            &format!("/users/@me/connections/{github_id}"),
            &alice,
            json!({ "show_activity": true }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = harness
        .patch(
            &format!("/users/@me/connections/{github_id}"),
            &alice,
            json!({ "access_token": "x" }),
        )
        .await;
    assert!(status.is_client_error(), "{body}");
    let (status, body) = harness
        .patch(
            &format!("/users/@me/connections/{github_id}"),
            &bob,
            json!({ "show_on_profile": false }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    harness.fake.lock().expect("fake").spotify_playing = true;
    let (status, listening) = harness
        .patch(
            &format!("/users/@me/connections/{spotify_id}"),
            &alice,
            json!({ "show_activity": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{listening}");
    assert_eq!(listening["show_activity"], true);
    let linked = rcord_server::gateway::presence::linked(UserId::from_u64(alice.id.as_u64()))
        .expect("Spotify shown as an activity");
    assert_eq!(linked.name, "Spotify");
    assert_eq!(linked.details.as_deref(), Some("Clair de lune"));
    assert_eq!(linked.state.as_deref(), Some("Debussy"));
    loop {
        let presence = next_dispatch(&mut bob_socket, "PRESENCE_UPDATE").await;
        if presence["user_id"] == alice.id.to_string()
            && presence["activities"]
                .as_array()
                .is_some_and(|list| list.iter().any(|entry| entry["name"] == "Spotify"))
        {
            assert_eq!(presence["activities"][0]["kind"], "listening");
            break;
        }
    }
    sqlx::query("UPDATE user_connections SET token_expires_at = ? WHERE provider = 'spotify'")
        .bind(now_secs() - 10)
        .execute(&harness.state.db.pool)
        .await
        .expect("expired token");
    harness.fake.lock().expect("fake").spotify_playing = false;
    let shown = rcord_server::connections::activity::sweep(&harness.state, now_secs())
        .await
        .expect("sweep");
    assert_eq!(shown, 0);
    assert_eq!(
        rcord_server::gateway::presence::linked(UserId::from_u64(alice.id.as_u64())),
        None,
        "the activity disappears with the music"
    );
    harness.fake.lock().expect("fake").spotify_playing = true;
    assert_eq!(
        rcord_server::connections::activity::sweep(&harness.state, now_secs())
            .await
            .expect("sweep"),
        1
    );
    let (status, _) = harness
        .patch(
            &format!("/users/@me/connections/{spotify_id}"),
            &alice,
            json!({ "show_activity": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        rcord_server::gateway::presence::linked(UserId::from_u64(alice.id.as_u64())),
        None
    );
    let (status, _) = harness
        .delete(&format!("/users/@me/connections/{spotify_id}"), &bob)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "Bob cannot remove Alice's connection"
    );
    let (status, _) = harness
        .delete(&format!("/users/@me/connections/{spotify_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .delete(&format!("/users/@me/connections/{spotify_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    loop {
        let update = next_dispatch(&mut alice_socket, "USER_CONNECTIONS_UPDATE").await;
        let list = update["connections"].as_array().expect("list").clone();
        if list.len() == 2 {
            assert!(list.iter().all(|entry| entry["provider"] != "spotify"));
            break;
        }
    }
    assert!(harness.stored_tokens("spotify").await.is_empty());
    harness.cleanup().await;
}

async fn riot_connection(harness: &Harness, account: &Account) -> Value {
    let (_, list) = harness.get("/users/@me/connections", account).await;
    list.as_array()
        .expect("connections")
        .iter()
        .find(|connection| connection["provider"] == "riot")
        .cloned()
        .expect("riot connection")
}

fn riot_plain(harness: &Harness, user_id: i64, column: Column, sealed: &str) -> String {
    harness
        .state
        .connections
        .open_token(
            UserId::from_u64(user_id as u64),
            ConnectionProvider::Riot,
            column,
            RIOT_PUUID,
            sealed,
        )
        .expect("the sealed Riot token opens with its binding")
}

#[tokio::test]
async fn riot_rso_flow_links_the_riot_id_with_pkce_sealed_tokens_and_refresh() {
    let harness = spawn("riot", Setup::Full).await;
    let alice = harness.register("alice_riot").await;
    let bob = harness.register("bob_riot").await;
    harness.guild_with(&alice, &[&bob]).await;
    let mut socket = connect_as(&harness, &alice).await;
    let (_, providers) = harness.get("/connections/providers", &alice).await;
    let riot_info = providers
        .as_array()
        .expect("providers")
        .iter()
        .find(|entry| entry["provider"] == "riot")
        .cloned()
        .expect("riot listed");
    assert_eq!(riot_info["method"], "oauth2");
    assert_eq!(riot_info["available"], true);
    assert_eq!(riot_info["activity"], false);
    let flow = harness.begin(&alice, "riot").await;
    assert_eq!(
        flow.location.as_str().split('?').next(),
        Some("https://auth.riotgames.com/authorize")
    );
    assert_eq!(value_of(&flow.pairs, "client_id").as_deref(), Some(RIOT_ID));
    assert_eq!(
        value_of(&flow.pairs, "scope").as_deref(),
        Some("openid offline_access")
    );
    assert_eq!(
        value_of(&flow.pairs, "response_type").as_deref(),
        Some("code")
    );
    assert_eq!(
        value_of(&flow.pairs, "code_challenge_method").as_deref(),
        Some("S256")
    );
    assert_eq!(
        value_of(&flow.pairs, "redirect_uri"),
        Some(format!("{}/api/v1/connections/riot/callback", harness.http))
    );
    assert!(!flow.location.as_str().contains(RIOT_SECRET));
    let wrong = encoded(&[("code", "ok.not-the-challenge"), ("state", &flow.state)]);
    let (status, body, _) = harness
        .page(&harness.callback("riot", &wrong), Some(&flow.cookie))
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert!(body.contains("provider_failed"));
    let flow = harness.begin(&alice, "riot").await;
    let (status, body) = harness.approve("riot", &flow).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("data-outcome=\"linked\""), "{body}");
    assert!(body.contains("Riot Games « Faker#KR1 »"), "{body}");
    assert!(!body.contains("<script"));
    let update = next_dispatch(&mut socket, "USER_CONNECTIONS_UPDATE").await;
    assert_eq!(update["connections"][0]["provider"], "riot");
    assert_eq!(update["connections"][0]["name"], "Faker#KR1");
    let riot = riot_connection(&harness, &alice).await;
    assert_eq!(riot["external_id"], RIOT_PUUID);
    assert_eq!(riot["name"], "Faker#KR1");
    assert_eq!(riot["verified"], true);
    assert_eq!(riot["refreshable"], true);
    assert_eq!(riot["show_activity"], false);
    assert!(riot["profile_url"].is_null(), "{riot}");
    assert!(
        harness
            .fake
            .lock()
            .expect("fake")
            .riot_hosts_seen
            .iter()
            .all(|host| host == RIOT_EUROPE),
        "the account call goes to the configured cluster"
    );
    let stored = harness.stored_tokens("riot").await;
    assert_eq!(stored.len(), 1);
    let (access, refresh, user_id, external) = &stored[0];
    assert_eq!(external, RIOT_PUUID);
    let sealed_access = access.as_deref().expect("sealed access token").to_string();
    let sealed_refresh = refresh
        .as_deref()
        .expect("sealed refresh token")
        .to_string();
    for sealed in [&sealed_access, &sealed_refresh] {
        assert!(sealed.starts_with("enc2:"), "{sealed}");
        assert!(!sealed.contains("plaintext") && !sealed.contains("eyJ"));
    }
    let plain_access = riot_plain(&harness, *user_id, Column::Access, &sealed_access);
    assert!(plain_access.starts_with("eyJ"), "{plain_access}");
    assert!(plain_access.len() > 700);
    assert!(
        riot_plain(&harness, *user_id, Column::Refresh, &sealed_refresh)
            .contains("riot-refresh-plaintext")
    );
    let expires: (Option<i64>,) =
        sqlx::query_as("SELECT token_expires_at FROM user_connections WHERE provider = 'riot'")
            .fetch_one(&harness.state.db.pool)
            .await
            .expect("expiry");
    let left = expires.0.expect("expiry stored") - now_secs();
    assert!((590..=600).contains(&left), "{left}");
    let (_, own) = harness.get("/users/@me/connections", &alice).await;
    let (_, providers) = harness.get("/connections/providers", &alice).await;
    let (_, seen) = harness.get(&format!("/users/{}", alice.id), &bob).await;
    for answer in [&own, &providers, &seen] {
        let text = answer.to_string();
        assert!(!text.contains("plaintext") && !text.contains("eyJ"));
        assert!(!text.contains("enc2:"));
        assert!(!text.contains(RIOT_SECRET));
    }
    let public_riot = seen["details"]["connections"]
        .as_array()
        .expect("public list")
        .iter()
        .find(|entry| entry["provider"] == "riot")
        .cloned()
        .expect("riot on the profile");
    assert_eq!(public_riot["name"], "Faker#KR1");
    assert_eq!(public_riot["verified"], true);
    assert!(public_riot["profile_url"].is_null());
    assert!(public_riot.get("external_id").is_none());
    assert!(public_riot.get("metadata").is_none());
    let riot_id = riot["id"].as_str().expect("id").to_string();
    {
        let mut fake = harness.fake.lock().expect("fake");
        fake.riot_game_name = "Hide on bush".into();
        fake.riot_tag_line = "T1".into();
    }
    sqlx::query("UPDATE user_connections SET token_expires_at = ? WHERE provider = 'riot'")
        .bind(now_secs() - 10)
        .execute(&harness.state.db.pool)
        .await
        .expect("expired token");
    let (status, refreshed) = harness
        .post(
            &format!("/users/@me/connections/{riot_id}/refresh"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    assert_eq!(refreshed["name"], "Hide on bush#T1");
    assert_eq!(refreshed["external_id"], RIOT_PUUID);
    assert_eq!(harness.fake.lock().expect("fake").riot_refresh_calls, 1);
    let rotated = harness.stored_tokens("riot").await[0].clone();
    let new_access = rotated.0.expect("new access token");
    let new_refresh = rotated.1.expect("new refresh token");
    assert_ne!(new_access, sealed_access, "a fresh sealed access token");
    assert_ne!(new_refresh, sealed_refresh, "the rotated refresh token");
    assert!(new_access.starts_with("enc2:") && new_refresh.starts_with("enc2:"));
    assert!(!harness
        .fake
        .lock()
        .expect("fake")
        .refreshes
        .contains_key(&riot_plain(
            &harness,
            *user_id,
            Column::Refresh,
            &sealed_refresh
        )));
    loop {
        let update = next_dispatch(&mut socket, "USER_CONNECTIONS_UPDATE").await;
        if update["connections"]
            .as_array()
            .is_some_and(|list| list.iter().any(|entry| entry["name"] == "Hide on bush#T1"))
        {
            break;
        }
    }
    let (status, again) = harness
        .post(
            &format!("/users/@me/connections/{riot_id}/refresh"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(
        harness.fake.lock().expect("fake").riot_refresh_calls,
        1,
        "a fresh access token is reused"
    );
    {
        let mut fake = harness.fake.lock().expect("fake");
        for revoked in fake.tokens.values_mut() {
            if revoked.0 == "riot" {
                revoked.1 = true;
            }
        }
        fake.refreshes.retain(|_, provider| *provider != "riot");
    }
    sqlx::query("UPDATE user_connections SET token_expires_at = ? WHERE provider = 'riot'")
        .bind(now_secs() - 10)
        .execute(&harness.state.db.pool)
        .await
        .expect("expired token");
    let (status, body) = harness
        .post(
            &format!("/users/@me/connections/{riot_id}/refresh"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], 40095, "a refresh token revoked at Riot");
    let (status, body) = harness
        .patch(
            &format!("/users/@me/connections/{riot_id}"),
            &alice,
            json!({ "show_activity": true }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = harness
        .delete(&format!("/users/@me/connections/{riot_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(harness.stored_tokens("riot").await.is_empty());
    harness.cleanup().await;
}

#[tokio::test]
async fn riot_region_routes_the_account_call_to_its_cluster() {
    let harness = spawn("riot-americas", Setup::RiotAmericas).await;
    let alice = harness.register("alice_na").await;
    let flow = harness.begin(&alice, "riot").await;
    let (status, body) = harness.approve("riot", &flow).await;
    assert_eq!(
        status,
        StatusCode::BAD_GATEWAY,
        "the europe cluster is not asked: {body}"
    );
    assert_eq!(
        harness.fake.lock().expect("fake").riot_hosts_seen,
        vec![RIOT_AMERICAS.to_string()]
    );
    harness.fake.lock().expect("fake").riot_host = RIOT_AMERICAS.into();
    let flow = harness.begin(&alice, "riot").await;
    let (status, body) = harness.approve("riot", &flow).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(riot_connection(&harness, &alice).await["name"], "Faker#KR1");
    let partial = ConnectionService::configure(
        Some(&harness.http),
        Some(ENC_KEY),
        vec![(
            ConnectionProvider::Riot,
            Credentials {
                client_id: RIOT_ID.into(),
                client_secret: String::new(),
            },
        )],
    )
    .expect("partial service");
    assert!(
        !partial.available(ConnectionProvider::Riot),
        "an identifier without its secret leaves Riot off"
    );
    harness.cleanup().await;
}

#[tokio::test]
async fn unconfigured_providers_are_reported_and_refused() {
    let harness = spawn("bare", Setup::Bare).await;
    let alice = harness.register("alice_bare").await;
    let (status, providers) = harness.get("/connections/providers", &alice).await;
    assert_eq!(status, StatusCode::OK, "{providers}");
    let listed: Vec<(String, bool)> = providers
        .as_array()
        .expect("providers")
        .iter()
        .map(|entry| {
            (
                entry["provider"].as_str().expect("provider").to_string(),
                entry["available"].as_bool().expect("available"),
            )
        })
        .collect();
    assert_eq!(
        listed,
        ConnectionProvider::ALL
            .iter()
            .map(|provider| (provider.as_str().to_string(), false))
            .collect::<Vec<_>>()
    );
    for provider in ["github", "spotify", "twitch", "steam", "riot"] {
        let (status, body) = harness
            .post(
                &format!("/users/@me/connections/{provider}/authorize"),
                &alice,
                json!({}),
            )
            .await;
        assert_eq!(
            status,
            StatusCode::SERVICE_UNAVAILABLE,
            "{provider}: {body}"
        );
        let (status, page, _) = harness
            .page(
                &format!(
                    "{}/api/v1/connections/{provider}/start?ticket={}",
                    harness.http,
                    "A".repeat(43)
                ),
                None,
            )
            .await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{provider}: the ticket start page is gone: {page}"
        );
    }
    for unknown in ["myspace", "domain"] {
        let (status, _) = harness
            .post(
                &format!("/users/@me/connections/{unknown}/authorize"),
                &alice,
                json!({}),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");
    }
    let (status, body) = harness
        .post(
            "/users/@me/connections/domain/challenge",
            &alice,
            json!({ "domain": "alice-site.org" }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "no DNS resolver: {body}"
    );
    let (status, page, _) = harness
        .page(
            &format!(
                "{}/api/v1/connections/myspace/callback?state=x",
                harness.http
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(page.contains("data-outcome=\"invalid\""));
    let (status, body) = harness
        .call(Method::GET, "/connections/providers", None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    harness.cleanup().await;
}

#[tokio::test]
#[ignore]
async fn chrome_stage_serves_the_interface_with_fake_providers() {
    let ui = PathBuf::from(std::env::var("RCORD_J46B_UI_DIR").expect("RCORD_J46B_UI_DIR"));
    let port: u16 = std::env::var("RCORD_J46B_PORT")
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(8946);
    let lifetime = Duration::from_secs(
        std::env::var("RCORD_J46B_SECONDS")
            .ok()
            .and_then(|raw| raw.parse().ok())
            .unwrap_or(900),
    );
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("stage port");
    let harness = spawn_on("stage", Setup::Stage, listener, Some(ui)).await;
    harness.fake.lock().expect("fake").spotify_playing = true;
    let pool = harness.state.db.pool.clone();
    let zone = Arc::clone(&harness.zone);
    let state = harness.state.clone();
    let started = std::time::Instant::now();
    println!("J46B STAGE READY {}", harness.http);
    while started.elapsed() < lifetime {
        let published: Vec<(String, String)> =
            sqlx::query_as("SELECT domain, token FROM domain_challenges")
                .fetch_all(&pool)
                .await
                .unwrap_or_default();
        {
            let mut records = zone.lock().expect("zone");
            for (domain, token) in published {
                records.insert(
                    (format!("_rcord.{domain}"), 16),
                    vec![Record::Text(format!("rcord-verification={token}"))],
                );
            }
        }
        let _ = rcord_server::connections::activity::sweep(&state, now_secs()).await;
        tokio::time::sleep(Duration::from_millis(1_000)).await;
    }
    harness.cleanup().await;
}
