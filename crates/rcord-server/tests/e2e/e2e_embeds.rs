use crate::common;

use axum::extract::{Path as RoutePath, Query, State};
use axum::http::header::{CONTENT_TYPE as REMOTE_TYPE, HOST, LOCATION};
use axum::http::{HeaderMap as RemoteHeaders, StatusCode as RemoteStatus};
use axum::response::{IntoResponse, Response as RemoteResponse};
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use rcord_db::repos::link_previews::{self, StoredPreview};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::api::embeds::{
    thumb_signature, EmbedService, FAILURE_TTL_SECS, PREVIEW_TTL_SECS, THUMB_CACHE, THUMB_WEEK_SECS,
};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::Config;
use rcord_server::maintenance::{self, embed_thumb_dir, EMBED_RETENTION_SECS};
use rcord_server::state::AppState;
use rcord_server::storage::unfurl::Network;
use reqwest::header::{CACHE_CONTROL, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(500);
const SETTLE_ATTEMPTS: usize = 80;
const SETTLE_STEP: Duration = Duration::from_millis(100);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j18 correct horse battery";
const TOTP_KEY: &str = "j34 embeds administrator totp sealing key 0123456789abcdef";
const VIDEO_ID: &str = "dQw4w9WgXcQ";
const VIDEO_KEY: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
const VIDEO_TITLE: &str = "Rick Astley - Never Gonna Give You Up (Official Video)";
const VIDEO_CHANNEL: &str = "Rick Astley";
const ARTICLE: &str = "https://news.example/article";
const ARTICLE_PAGE: &str = "<!doctype html><html><head><title>Titre de repli</title>\
<meta property=\"og:title\" content=\"Le Pi h&eacute;berge tout &amp; plus\">\
<meta property=\"og:description\" content=\"Un   serveur de discussion\n auto-h&#233;berg&#xE9;.\">\
<meta property=\"og:site_name\" content=\"Les Nouvelles\">\
<meta property=\"og:image\" content=\"https://cdn.news.example/cover.png\">\
<meta name=\"theme-color\" content=\"#1A2B3C\">\
<meta name=\"author\" content=\"Ada Lovelace\">\
</head><body><p>corps</p></body></html>";

#[derive(Clone, Default)]
struct Remote {
    oembed: Arc<AtomicUsize>,
    thumbs: Arc<AtomicUsize>,
    pages: Arc<AtomicUsize>,
    images: Arc<AtomicUsize>,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Remote {
    fn note(&self, headers: &RemoteHeaders, what: &str) {
        let host = headers
            .get(HOST)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        self.seen
            .lock()
            .expect("seen requests")
            .push(format!("{host} {what}"));
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().expect("seen requests").clone()
    }

    fn total(&self) -> usize {
        self.oembed.load(Ordering::SeqCst)
            + self.thumbs.load(Ordering::SeqCst)
            + self.pages.load(Ordering::SeqCst)
            + self.images.load(Ordering::SeqCst)
    }
}

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    state: AppState,
    remote: Remote,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j18-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn config_in(root: &Path) -> Config {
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

fn encoded(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, format)
        .expect("encoded image");
    cursor.into_inner()
}

fn photo(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        Rgb([(x % 256) as u8, (y % 256) as u8, 120])
    }))
}

async fn oembed(
    State(remote): State<Remote>,
    headers: RemoteHeaders,
    Query(query): Query<HashMap<String, String>>,
) -> RemoteResponse {
    remote.oembed.fetch_add(1, Ordering::SeqCst);
    let asked = query.get("url").cloned().unwrap_or_default();
    let format = query.get("format").cloned().unwrap_or_default();
    remote.note(&headers, &format!("/oembed format={format} url={asked}"));
    if asked != VIDEO_KEY || format != "json" {
        return (RemoteStatus::NOT_FOUND, "Not Found").into_response();
    }
    axum::Json(json!({
        "title": VIDEO_TITLE,
        "author_name": VIDEO_CHANNEL,
        "author_url": "https://www.youtube.com/@RickAstleyYT",
        "type": "video",
        "provider_name": "YouTube",
        "thumbnail_url": format!("https://i.ytimg.com/vi/{VIDEO_ID}/hqdefault.jpg"),
        "html": "<iframe src=\"https://www.youtube.com/embed/dQw4w9WgXcQ\"></iframe>"
    }))
    .into_response()
}

async fn video_thumb(
    State(remote): State<Remote>,
    headers: RemoteHeaders,
    RoutePath(video_id): RoutePath<String>,
) -> RemoteResponse {
    remote.thumbs.fetch_add(1, Ordering::SeqCst);
    remote.note(&headers, &format!("/vi/{video_id}/hqdefault.jpg"));
    (
        [(REMOTE_TYPE, "image/jpeg")],
        encoded(&photo(480, 360), ImageFormat::Jpeg),
    )
        .into_response()
}

async fn article(State(remote): State<Remote>, headers: RemoteHeaders) -> RemoteResponse {
    remote.pages.fetch_add(1, Ordering::SeqCst);
    remote.note(&headers, "/article");
    ([(REMOTE_TYPE, "text/html; charset=utf-8")], ARTICLE_PAGE).into_response()
}

async fn bare(State(remote): State<Remote>) -> RemoteResponse {
    remote.pages.fetch_add(1, Ordering::SeqCst);
    (
        [(REMOTE_TYPE, "text/html")],
        "<html><body><p>rien</p></body></html>",
    )
        .into_response()
}

async fn leak(State(remote): State<Remote>) -> RemoteResponse {
    remote.pages.fetch_add(1, Ordering::SeqCst);
    (RemoteStatus::FOUND, [(LOCATION, "https://10.0.0.1/secret")]).into_response()
}

async fn cover(State(remote): State<Remote>, headers: RemoteHeaders) -> RemoteResponse {
    remote.images.fetch_add(1, Ordering::SeqCst);
    remote.note(&headers, "/cover.png");
    (
        [(REMOTE_TYPE, "image/png")],
        encoded(&photo(1_600, 900), ImageFormat::Png),
    )
        .into_response()
}

async fn picture(State(remote): State<Remote>) -> RemoteResponse {
    remote.images.fetch_add(1, Ordering::SeqCst);
    let logo = DynamicImage::ImageRgba8(RgbaImage::from_fn(200, 100, |x, _| {
        Rgba([30, 120, 220, if x < 100 { 0 } else { 255 }])
    }));
    (
        [(REMOTE_TYPE, "image/png")],
        encoded(&logo, ImageFormat::Png),
    )
        .into_response()
}

async fn spawn_remote() -> (Remote, SocketAddr) {
    let remote = Remote::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("remote port");
    let address = listener.local_addr().expect("remote address");
    let app = Router::new()
        .route("/oembed", get(oembed))
        .route("/vi/{video_id}/hqdefault.jpg", get(video_thumb))
        .route("/article", get(article))
        .route("/bare", get(bare))
        .route("/leak", get(leak))
        .route("/cover.png", get(cover))
        .route("/picture.png", get(picture))
        .with_state(remote.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (remote, address)
}

async fn spawn_server(label: &str) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let (remote, address) = spawn_remote().await;
    let mut state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    state.embeds = Arc::new(EmbedService::new(Network::pinned([
        ("www.youtube.com", address),
        ("i.ytimg.com", address),
        ("news.example", address),
        ("cdn.news.example", address),
    ])));
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    let app = rcord_server::app::router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    let addr = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    TestServer {
        http: format!("http://{addr}"),
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        files,
        state,
        remote,
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

impl TestServer {
    async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http));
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

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.send(Method::POST, path, Some(&account.token), Some(body))
            .await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.send(Method::PATCH, path, Some(&account.token), Some(body))
            .await
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.send(Method::GET, path, Some(&account.token), None)
            .await
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .send(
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
        }
    }

    async fn guild_with_channel(&self, owner: &Account, members: &[&Account]) -> Snowflake {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Liens" }))
            .await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = id_of(&guild["id"]);
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": "liens", "kind": "text", "parent_id": null }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{channel}");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code");
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        id_of(&channel["id"])
    }

    async fn say(&self, channel_id: Snowflake, author: &Account, content: &str) -> Value {
        let (status, message) = self
            .post(
                &format!("/channels/{channel_id}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        message
    }

    async fn history(&self, channel_id: Snowflake, reader: &Account) -> Vec<Value> {
        let (status, listed) = self
            .get(&format!("/channels/{channel_id}/messages"), reader)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed.as_array().expect("messages").clone()
    }

    async fn row(&self, key: &str) -> Option<StoredPreview> {
        link_previews::get(&self.state.db.pool, &link_previews::url_hash(key))
            .await
            .expect("preview lookup")
    }

    async fn settled_row(&self, key: &str) -> StoredPreview {
        for _ in 0..SETTLE_ATTEMPTS {
            if let Some(row) = self.row(key).await {
                return row;
            }
            tokio::time::sleep(SETTLE_STEP).await;
        }
        panic!("no preview was stored for {key}");
    }

    async fn idle(&self) {
        for _ in 0..SETTLE_ATTEMPTS {
            if self.state.embeds.queued() == 0 {
                return;
            }
            tokio::time::sleep(SETTLE_STEP).await;
        }
        panic!("the preview queue never drained");
    }

    async fn file(&self, path: &str) -> reqwest::Response {
        self.client
            .get(format!("{}{path}", self.http))
            .send()
            .await
            .expect("file request")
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

async fn never_dispatched(socket: &mut Socket, event: &str) {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        match tokio::time::timeout_at(deadline, socket.next()).await {
            Err(_) => return,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                assert!(
                    !(frame["op"] == OP_DISPATCH && frame["t"] == event),
                    "unexpected {event}: {frame}"
                );
            }
            Ok(Some(Ok(_))) => {}
            Ok(other) => panic!("gateway closed while waiting: {other:?}"),
        }
    }
}

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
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

fn embeds_of(message: &Value) -> Vec<Value> {
    message["embeds"].as_array().cloned().unwrap_or_default()
}

#[tokio::test]
async fn video_links_get_the_channel_name_a_proxied_thumbnail_and_a_shared_cache() {
    let server = spawn_server("video").await;
    let alice = server.register("alice_j18").await;
    let bob = server.register("bob_j18").await;
    let channel_id = server.guild_with_channel(&alice, &[&bob]).await;
    let mut watcher = connect_as(&server, &bob).await;

    let posted = "https://youtu.be/dQw4w9WgXcQ?si=abc";
    let sent = server
        .say(channel_id, &alice, &format!("regarde {posted} !"))
        .await;
    assert!(sent.get("embeds").is_none(), "{sent}");
    assert!(sent.get("embeds_suppressed").is_none(), "{sent}");
    let created = next_dispatch(&mut watcher, "MESSAGE_CREATE").await;
    assert_eq!(created["id"], sent["id"]);
    assert!(created.get("embeds").is_none(), "{created}");

    let updated = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(updated["id"], sent["id"]);
    assert_eq!(updated["content"], sent["content"]);
    assert_eq!(updated["edited"], false, "a preview is not an edit");
    assert!(updated.get("embeds_suppressed").is_none(), "{updated}");
    let embeds = embeds_of(&updated);
    assert_eq!(embeds.len(), 1, "{updated}");
    let embed = &embeds[0];
    assert_eq!(embed["url"], posted);
    assert_eq!(embed["kind"], "video");
    assert_eq!(embed["provider"], "youtube");
    assert_eq!(embed["site_name"], "YouTube");
    assert_eq!(embed["author_name"], VIDEO_CHANNEL);
    assert_eq!(embed["title"], VIDEO_TITLE);
    assert_eq!(embed["theme_color"], "#ff0000");
    assert_eq!(embed["video_id"], VIDEO_ID);
    assert!(embed["description"].is_null());
    assert_eq!(embed["thumbnail"]["width"], 480);
    assert_eq!(embed["thumbnail"]["height"], 360);
    let thumb_url = embed["thumbnail"]["url"].as_str().expect("thumbnail url");
    assert!(
        thumb_url.starts_with("/api/v1/embeds/thumb/"),
        "{thumb_url}"
    );
    assert!(!thumb_url.contains("ytimg"), "{thumb_url}");

    assert_eq!(
        server.remote.seen(),
        [
            format!("www.youtube.com /oembed format=json url={VIDEO_KEY}"),
            format!("i.ytimg.com /vi/{VIDEO_ID}/hqdefault.jpg"),
        ]
    );

    let thumb = server.file(thumb_url).await;
    assert_eq!(thumb.status(), StatusCode::OK);
    assert_eq!(thumb.headers()[CONTENT_TYPE], "image/jpeg");
    assert_eq!(thumb.headers()[X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(thumb.headers()[CACHE_CONTROL], THUMB_CACHE);
    let bytes = thumb.bytes().await.expect("thumbnail bytes");
    assert_eq!(&bytes[..3], [0xFF, 0xD8, 0xFF]);
    assert_ne!(
        bytes.as_ref(),
        encoded(&photo(480, 360), ImageFormat::Jpeg).as_slice(),
        "the thumbnail is re-encoded, not relayed"
    );
    let decoded = image::load_from_memory(&bytes).expect("decodable thumbnail");
    assert_eq!((decoded.width(), decoded.height()), (480, 360));

    let (path, signature) = thumb_url.split_once("?sig=").expect("signed thumbnail");
    let secret = &server.state.config.attachment_url_secret;
    let name = path.rsplit('/').next().expect("thumbnail name");
    let week = u64::try_from(unix_now()).expect("a date") / THUMB_WEEK_SECS;
    assert!([week, week - 1]
        .map(|week| thumb_signature(secret, name, week))
        .contains(&signature.to_string()));
    let outdated = thumb_signature(secret, name, week - 3);
    assert!(embed_thumb_dir(&server.state.config).join(name).is_file());
    let flipped = if signature.starts_with('0') { "1" } else { "0" };
    for refused in [
        path.to_string(),
        format!("{path}?sig="),
        format!("{path}?sig={outdated}"),
        format!("{path}?sig={flipped}{}", &signature[1..]),
        format!("{}?sig={signature}", path.trim_end_matches("_jpg")),
        format!("/api/v1/embeds/thumb/..%2F..%2Frcord.db?sig={signature}"),
        format!("/api/v1/embeds/thumb/{name}_upload?sig={signature}"),
    ] {
        assert_eq!(
            server.file(&refused).await.status(),
            StatusCode::NOT_FOUND,
            "{refused}"
        );
    }

    let listed = server.history(channel_id, &bob).await;
    assert_eq!(embeds_of(&listed[0]), embeds, "history carries the embed");

    let row = server.settled_row(VIDEO_KEY).await;
    assert_eq!(row.expires_at - row.fetched_at, PREVIEW_TTL_SECS);
    assert!((row.fetched_at - unix_now()).abs() < 30);
    assert_eq!(row.video_id.as_deref(), Some(VIDEO_ID));
    assert_eq!(
        row.thumb.as_ref().map(|thumb| thumb.name.as_str()),
        Some(name)
    );

    let again = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10s";
    let cached = server.say(channel_id, &bob, again).await;
    let cached_embeds = embeds_of(&cached);
    assert_eq!(cached_embeds.len(), 1, "{cached}");
    assert_eq!(cached_embeds[0]["url"], again);
    assert_eq!(cached_embeds[0]["title"], VIDEO_TITLE);
    assert_eq!(cached_embeds[0]["thumbnail"], embed["thumbnail"]);
    let announced = next_dispatch(&mut watcher, "MESSAGE_CREATE").await;
    assert_eq!(announced["id"], cached["id"]);
    assert_eq!(embeds_of(&announced), cached_embeds);
    never_dispatched(&mut watcher, "MESSAGE_UPDATE").await;
    server.idle().await;
    assert_eq!(server.remote.oembed.load(Ordering::SeqCst), 1);
    assert_eq!(server.remote.thumbs.load(Ordering::SeqCst), 1);
    assert_eq!(
        server.remote.total(),
        2,
        "the cache answered the second post"
    );

    let unknown = server
        .say(
            channel_id,
            &alice,
            "https://www.youtube.com/watch?v=AAAAAAAAAAA",
        )
        .await;
    assert!(embeds_of(&unknown).is_empty());
    let missing = server
        .settled_row("https://www.youtube.com/watch?v=AAAAAAAAAAA")
        .await;
    assert!(missing.is_blank());
    assert_eq!(missing.expires_at - missing.fetched_at, FAILURE_TTL_SECS);
    assert_eq!(server.remote.oembed.load(Ordering::SeqCst), 2);
    assert_eq!(
        server.remote.thumbs.load(Ordering::SeqCst),
        1,
        "an unknown video has no thumbnail fetched"
    );
    never_dispatched(&mut watcher, "MESSAGE_UPDATE").await;
    server.cleanup().await;
}

#[tokio::test]
async fn pages_get_an_open_graph_card_and_forbidden_targets_are_never_fetched() {
    let server = spawn_server("pages").await;
    let alice = server.register("alice_j18").await;
    let bob = server.register("bob_j18").await;
    let channel_id = server.guild_with_channel(&alice, &[&bob]).await;
    let mut watcher = connect_as(&server, &bob).await;

    let sent = server
        .say(channel_id, &alice, &format!("lisez {ARTICLE}#section."))
        .await;
    let updated = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(updated["id"], sent["id"]);
    let embeds = embeds_of(&updated);
    assert_eq!(embeds.len(), 1, "{updated}");
    let embed = &embeds[0];
    assert_eq!(embed["url"], format!("{ARTICLE}#section"));
    assert_eq!(embed["kind"], "link");
    assert_eq!(embed["provider"], "generic");
    assert_eq!(embed["title"], "Le Pi héberge tout & plus");
    assert_eq!(
        embed["description"],
        "Un serveur de discussion auto-hébergé."
    );
    assert_eq!(embed["site_name"], "Les Nouvelles");
    assert_eq!(embed["author_name"], "Ada Lovelace");
    assert_eq!(embed["theme_color"], "#1a2b3c");
    assert!(embed["video_id"].is_null());
    assert_eq!(embed["thumbnail"]["width"], 800);
    assert_eq!(embed["thumbnail"]["height"], 450);
    let thumb_url = embed["thumbnail"]["url"].as_str().expect("thumbnail url");
    let thumb = server.file(thumb_url).await;
    assert_eq!(thumb.status(), StatusCode::OK);
    assert_eq!(thumb.headers()[CONTENT_TYPE], "image/jpeg");
    let decoded = image::load_from_memory(&thumb.bytes().await.expect("bytes")).expect("thumbnail");
    assert_eq!((decoded.width(), decoded.height()), (800, 450));
    assert_eq!(
        server.remote.seen(),
        ["news.example /article", "cdn.news.example /cover.png"]
    );
    assert_eq!(server.remote.total(), 2);

    let picture = server
        .say(channel_id, &alice, "https://news.example/picture.png")
        .await;
    let shown = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(shown["id"], picture["id"]);
    let image = &embeds_of(&shown)[0];
    assert_eq!(image["kind"], "image");
    assert!(image["title"].is_null());
    assert_eq!(image["site_name"], "news.example");
    assert_eq!(image["thumbnail"]["width"], 200);
    assert_eq!(image["thumbnail"]["height"], 100);
    let stored = server
        .file(image["thumbnail"]["url"].as_str().expect("thumbnail url"))
        .await;
    assert_eq!(stored.headers()[CONTENT_TYPE], "image/png");
    assert_eq!(server.remote.total(), 3);

    let before = server.remote.total();
    for (content, key) in [
        ("https://news.example/leak", "https://news.example/leak"),
        ("https://news.example/bare", "https://news.example/bare"),
        ("https://10.0.0.1/admin", "https://10.0.0.1/admin"),
        (
            "https://169.254.169.254/latest/meta-data/",
            "https://169.254.169.254/latest/meta-data/",
        ),
        ("https://192.168.1.1/", "https://192.168.1.1/"),
        ("https://100.64.0.1/", "https://100.64.0.1/"),
        ("https://[::1]/", "https://[::1]/"),
        ("https://[fc00::1]/", "https://[fc00::1]/"),
        ("https://localhost/", "https://localhost/"),
    ] {
        let refused = server.say(channel_id, &bob, content).await;
        assert!(embeds_of(&refused).is_empty(), "{content}");
        let row = server.settled_row(key).await;
        assert!(row.is_blank(), "{content}");
        if content.ends_with("/bare") {
            assert_eq!(row.expires_at - row.fetched_at, PREVIEW_TTL_SECS);
        } else {
            assert_eq!(
                row.expires_at - row.fetched_at,
                FAILURE_TTL_SECS,
                "{content}"
            );
        }
    }
    server.idle().await;
    assert_eq!(
        server.remote.total(),
        before + 2,
        "only the redirecting page and the bare page were requested"
    );
    never_dispatched(&mut watcher, "MESSAGE_UPDATE").await;

    let untouched = server.remote.total();
    for content in [
        "http://news.example/article",
        "`https://news.example/article?code`",
        "||https://news.example/article?spoiler||",
        "<https://news.example/article?bracketed>",
        "https://127.0.0.1/article",
        "rcord://invite/abcdef",
    ] {
        let plain = server.say(channel_id, &alice, content).await;
        assert!(embeds_of(&plain).is_empty(), "{content}");
    }
    server.idle().await;
    assert_eq!(server.remote.total(), untouched);
    for key in [
        "https://news.example/article?code",
        "https://news.example/article?spoiler",
        "https://news.example/article?bracketed",
        "https://127.0.0.1/article",
    ] {
        assert!(server.row(key).await.is_none(), "{key}");
    }

    let several = server
        .say(
            channel_id,
            &bob,
            &format!("{ARTICLE} {ARTICLE}?a=1 {ARTICLE}?a=2 {ARTICLE}?a=3"),
        )
        .await;
    assert_eq!(embeds_of(&several).len(), 1, "the first link is cached");
    let completed = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(completed["id"], several["id"]);
    assert_eq!(embeds_of(&completed).len(), 3, "{completed}");
    server.idle().await;
    assert!(server.row(&format!("{ARTICLE}?a=3")).await.is_none());
    server.cleanup().await;
}

#[tokio::test]
async fn authors_and_moderators_hide_embeds_and_the_instance_can_turn_them_off() {
    let server = spawn_server("suppress").await;
    let alice = server.register("alice_j18").await;
    let bob = server.register("bob_j18").await;
    let carol = server.register("carol_j18").await;
    let channel_id = server.guild_with_channel(&alice, &[&bob, &carol]).await;
    let mut watcher = connect_as(&server, &carol).await;

    let sent = server.say(channel_id, &bob, VIDEO_KEY).await;
    let message = format!("/channels/{channel_id}/messages/{}", id_of(&sent["id"]));
    let shown = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(embeds_of(&shown).len(), 1);

    let (status, refused) = server
        .patch(&message, &carol, json!({ "suppress_embeds": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = server
        .patch(&message, &alice, json!({ "content": "réécrit" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = server.patch(&message, &bob, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    never_dispatched(&mut watcher, "MESSAGE_UPDATE").await;

    let (status, hidden) = server
        .patch(&message, &alice, json!({ "suppress_embeds": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden["embeds_suppressed"], true);
    assert!(embeds_of(&hidden).is_empty());
    assert_eq!(hidden["edited"], false);
    assert_eq!(hidden["content"], VIDEO_KEY);
    let update = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(update["id"], sent["id"]);
    assert_eq!(update["embeds"], json!([]));
    assert_eq!(update["embeds_suppressed"], true);
    assert_eq!(update["edited"], false);
    let listed = server.history(channel_id, &carol).await;
    assert_eq!(listed[0]["embeds_suppressed"], true);
    assert!(embeds_of(&listed[0]).is_empty());

    let (status, same) = server
        .patch(&message, &alice, json!({ "suppress_embeds": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{same}");
    never_dispatched(&mut watcher, "MESSAGE_UPDATE").await;

    let (status, restored) = server
        .patch(&message, &bob, json!({ "suppress_embeds": false }))
        .await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert!(restored.get("embeds_suppressed").is_none(), "{restored}");
    assert_eq!(embeds_of(&restored).len(), 1);
    let update = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(embeds_of(&update).len(), 1);
    assert!(update.get("embeds_suppressed").is_none(), "{update}");

    let (status, rewritten) = server
        .patch(
            &message,
            &bob,
            json!({ "content": format!("plutôt {ARTICLE}"), "suppress_embeds": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rewritten}");
    assert_eq!(rewritten["edited"], true);
    assert_eq!(rewritten["embeds_suppressed"], true);
    assert!(embeds_of(&rewritten).is_empty());
    let update = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(update["edited"], true);
    assert_eq!(update["embeds_suppressed"], true);
    server.idle().await;
    assert!(
        server.row(ARTICLE).await.is_none(),
        "a hidden message fetches nothing"
    );

    let (status, edited) = server
        .patch(&message, &bob, json!({ "suppress_embeds": false }))
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert!(embeds_of(&edited).is_empty(), "nothing cached yet");
    let first = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert!(embeds_of(&first).is_empty());
    let second = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(embeds_of(&second)[0]["site_name"], "Les Nouvelles");
    assert_eq!(second["edited"], true);

    rcord_db::repos::instance::set_admin_by_username(&server.state.db.pool, "alice_j18", true)
        .await
        .expect("administrator");
    common::arm_admin(
        &server.client,
        &format!("{}/api/v1", server.http),
        &alice.token,
        PASSWORD,
    )
    .await;
    let (status, settings) = server.get("/admin/settings", &alice).await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["link_previews_enabled"], true);
    let (status, refused) = server
        .patch(
            "/admin/settings",
            &bob,
            json!({ "link_previews_enabled": false }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, settings) = server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "link_previews_enabled": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["link_previews_enabled"], false);
    let listed = server.history(channel_id, &carol).await;
    assert!(listed.iter().all(|entry| embeds_of(entry).is_empty()));
    let before = server.remote.total();
    let quiet = server
        .say(
            channel_id,
            &bob,
            &format!("{ARTICLE}?disabled=1 {VIDEO_KEY}"),
        )
        .await;
    assert!(embeds_of(&quiet).is_empty());
    server.idle().await;
    never_dispatched(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(server.remote.total(), before);
    assert!(server.row(&format!("{ARTICLE}?disabled=1")).await.is_none());

    let (status, settings) = server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "link_previews_enabled": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    let listed = server.history(channel_id, &carol).await;
    assert_eq!(
        embeds_of(listed.last().expect("last message")).len(),
        1,
        "cached previews come back with the setting"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn direct_messages_get_embeds_and_only_their_author_hides_them() {
    let server = spawn_server("direct").await;
    let alice = server.register("alice_j18").await;
    let bob = server.register("bob_j18").await;
    server.guild_with_channel(&alice, &[&bob]).await;
    let (status, conversation) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{conversation}");
    let dm_id = id_of(&conversation["id"]);
    let mut watcher = connect_as(&server, &bob).await;

    let (status, sent) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": format!("pour toi : {VIDEO_KEY}") }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    assert!(embeds_of(&sent).is_empty());
    let created = next_dispatch(&mut watcher, "DM_MESSAGE_CREATE").await;
    assert_eq!(created["message"]["id"], sent["id"]);
    let updated = next_dispatch(&mut watcher, "DM_MESSAGE_UPDATE").await;
    assert_eq!(updated["id"], sent["id"]);
    assert_eq!(updated["dm_id"], conversation["id"]);
    assert_eq!(updated["edited"], false);
    let embeds = embeds_of(&updated);
    assert_eq!(embeds.len(), 1, "{updated}");
    assert_eq!(embeds[0]["author_name"], VIDEO_CHANNEL);
    assert_eq!(embeds[0]["provider"], "youtube");
    let thumb = server
        .file(
            embeds[0]["thumbnail"]["url"]
                .as_str()
                .expect("thumbnail url"),
        )
        .await;
    assert_eq!(thumb.status(), StatusCode::OK);

    let (status, listed) = server.get(&format!("/dms/{dm_id}/messages"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(embeds_of(&listed[0]), embeds);

    let message = format!("/dms/{dm_id}/messages/{}", id_of(&sent["id"]));
    let (status, refused) = server
        .patch(&message, &bob, json!({ "suppress_embeds": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = server.patch(&message, &alice, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, hidden) = server
        .patch(&message, &alice, json!({ "suppress_embeds": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden["embeds_suppressed"], true);
    assert_eq!(hidden["edited"], false);
    assert!(embeds_of(&hidden).is_empty());
    let update = next_dispatch(&mut watcher, "DM_MESSAGE_UPDATE").await;
    assert_eq!(update["embeds"], json!([]));
    assert_eq!(update["embeds_suppressed"], true);
    assert_eq!(update["edited"], false);

    let (status, edited) = server
        .patch(
            &message,
            &alice,
            json!({ "content": format!("corrigé : {VIDEO_KEY}"), "suppress_embeds": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["edited"], true);
    assert_eq!(embeds_of(&edited).len(), 1);
    let update = next_dispatch(&mut watcher, "DM_MESSAGE_UPDATE").await;
    assert_eq!(update["edited"], true);
    assert_eq!(embeds_of(&update).len(), 1);
    assert_eq!(server.remote.oembed.load(Ordering::SeqCst), 1);
    server.cleanup().await;
}

#[tokio::test]
async fn previews_and_their_thumbnails_are_purged_after_seven_days() {
    let server = spawn_server("purge").await;
    let alice = server.register("alice_j18").await;
    let channel_id = server.guild_with_channel(&alice, &[]).await;
    let mut watcher = connect_as(&server, &alice).await;
    server.say(channel_id, &alice, VIDEO_KEY).await;
    next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    server.say(channel_id, &alice, ARTICLE).await;
    next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    server.idle().await;

    let video = server.settled_row(VIDEO_KEY).await;
    let page = server.settled_row(ARTICLE).await;
    let directory = embed_thumb_dir(&server.state.config);
    let video_thumb = directory.join(&video.thumb.as_ref().expect("video thumbnail").name);
    let page_thumb = directory.join(&page.thumb.as_ref().expect("page thumbnail").name);
    assert!(video_thumb.is_file() && page_thumb.is_file());
    let leftover = directory.join("0123456789abcdef0123456789abcdef_ffffffffffff_upload");
    std::fs::write(&leftover, b"interrupted").expect("interrupted download");

    let report = maintenance::purge(&server.state.db.pool, &server.state.config)
        .await
        .expect("purge");
    assert_eq!(report.expired_link_previews, 0);
    assert!(video_thumb.is_file() && page_thumb.is_file());
    assert!(leftover.is_file(), "a recent download is left alone");

    sqlx::query("UPDATE link_previews SET fetched_at = ? WHERE url_hash = ?")
        .bind(unix_now() - EMBED_RETENTION_SECS - 60)
        .bind(&video.url_hash)
        .execute(&server.state.db.pool)
        .await
        .expect("aged preview");
    sqlx::query("UPDATE link_previews SET fetched_at = ? WHERE url_hash = ?")
        .bind(unix_now() - EMBED_RETENTION_SECS + 3_600)
        .bind(&page.url_hash)
        .execute(&server.state.db.pool)
        .await
        .expect("younger preview");
    let (status, purged) = {
        rcord_db::repos::instance::set_admin_by_username(&server.state.db.pool, "alice_j18", true)
            .await
            .expect("administrator");
        common::arm_admin(
            &server.client,
            &format!("{}/api/v1", server.http),
            &alice.token,
            PASSWORD,
        )
        .await;
        server.post("/admin/purge", &alice, json!({})).await
    };
    assert_eq!(status, StatusCode::OK, "{purged}");
    assert_eq!(purged["expired_link_previews"], 1);
    assert!(!video_thumb.exists(), "the old thumbnail is deleted");
    assert!(page_thumb.is_file());
    assert!(server.row(VIDEO_KEY).await.is_none());
    assert!(server.row(ARTICLE).await.is_some());

    let listed = server.history(channel_id, &alice).await;
    assert!(embeds_of(&listed[0]).is_empty(), "{:?}", listed[0]);
    assert_eq!(embeds_of(&listed[1]).len(), 1);
    let (status, overview) = server.get("/admin/overview", &alice).await;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert!(overview["files_on_disk_bytes"].as_u64().expect("bytes") > 0);

    let fetched = server.remote.oembed.load(Ordering::SeqCst);
    let again = server.say(channel_id, &alice, VIDEO_KEY).await;
    assert!(embeds_of(&again).is_empty());
    let back = next_dispatch(&mut watcher, "MESSAGE_UPDATE").await;
    assert_eq!(back["id"], again["id"]);
    assert_eq!(embeds_of(&back)[0]["title"], VIDEO_TITLE);
    assert_eq!(server.remote.oembed.load(Ordering::SeqCst), fetched + 1);
    assert!(video_thumb.is_file(), "the thumbnail is stored again");
    server.cleanup().await;
}
