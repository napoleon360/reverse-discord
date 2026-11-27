use futures_util::{SinkExt, StreamExt};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
use reqwest::header::{CONTENT_TYPE, COOKIE, SET_COOKIE};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j36 profils complets";
const BOUNDARY: &str = "rcord-j36-boundary";
const REFRESH_REFUSED: i64 = 40067;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(170);

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
}

struct Account {
    token: String,
    id: Snowflake,
    username: String,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j36-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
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

async fn spawn_server(label: &str) -> TestServer {
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.http = Arc::new(HttpPolicy::default());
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
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

impl TestServer {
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

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, path, Some(&account.token), Some(body))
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

    async fn guild_with(&self, owner: &Account, members: &[&Account]) -> Snowflake {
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
        guild_id
    }

    async fn befriend(&self, left: &Account, right: &Account) {
        let (status, asked) = self
            .post("/friends", left, json!({ "username": right.username }))
            .await;
        assert_eq!(status, StatusCode::OK, "{asked}");
        let (status, accepted) = self
            .put(&format!("/friends/{}", left.id), right, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{accepted}");
    }

    async fn upload(&self, path: &str, account: &Account, file: (&str, &str, &[u8])) -> Value {
        let (name, kind, bytes) = file;
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {kind}\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        let response = self
            .client
            .post(self.url(path))
            .bearer_auth(&account.token)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(body)
            .send()
            .await
            .expect("upload request");
        let status = response.status();
        let text = response.text().await.expect("upload body");
        assert_eq!(status, StatusCode::OK, "{path}: {text}");
        serde_json::from_str(&text).expect("upload json")
    }

    async fn public(&self, path: &str) -> (StatusCode, String, Vec<u8>) {
        let response = self
            .client
            .get(format!("{}{path}", self.http))
            .send()
            .await
            .expect("public request");
        let status = response.status();
        let kind = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let bytes = response.bytes().await.expect("public body").to_vec();
        (status, kind, bytes)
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

fn animation(width: u32, height: u32, frames: usize) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 30);
        encoder.set_repeat(Repeat::Infinite).expect("repeat");
        for index in 0..frames {
            let shade = u8::try_from(index * 80 % 256).expect("shade");
            let canvas = RgbaImage::from_fn(width, height, |x, _| {
                Rgba([shade, (x % 256) as u8, 60, 255])
            });
            encoder
                .encode_frame(image::Frame::from_parts(
                    canvas,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(90, 1),
                ))
                .expect("frame");
        }
    }
    out
}

fn chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = tag.to_vec();
    out.extend_from_slice(&u32::try_from(payload.len()).expect("size").to_le_bytes());
    out.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn u24(value: u32) -> [u8; 3] {
    let bytes = value.to_le_bytes();
    [bytes[0], bytes[1], bytes[2]]
}

fn animated_webp(width: u32, height: u32, frames: usize) -> Vec<u8> {
    let mut header = vec![0x12, 0, 0, 0];
    header.extend_from_slice(&u24(width - 1));
    header.extend_from_slice(&u24(height - 1));
    let mut body = b"WEBP".to_vec();
    body.extend(chunk(b"VP8X", &header));
    body.extend(chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]));
    for index in 0..frames {
        let shade = u8::try_from(index * 90 % 256).expect("shade");
        let picture = DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |_, y| {
            Rgba([shade, (y % 256) as u8, 20, 255])
        }));
        let mut cursor = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut cursor, ImageFormat::WebP)
            .expect("webp frame");
        let still = cursor.into_inner();
        let mut frame = Vec::new();
        frame.extend_from_slice(&u24(0));
        frame.extend_from_slice(&u24(0));
        frame.extend_from_slice(&u24(width - 1));
        frame.extend_from_slice(&u24(height - 1));
        frame.extend_from_slice(&u24(150));
        frame.push(0x02);
        frame.extend_from_slice(&still[12..]);
        body.extend(chunk(b"ANMF", &frame));
    }
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&u32::try_from(body.len()).expect("riff").to_le_bytes());
    file.extend(body);
    file
}

fn gif_frames(bytes: &[u8]) -> Vec<(u16, u16)> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    let mut decoder = options
        .read_info(std::io::Cursor::new(bytes))
        .expect("gif decoder");
    let mut frames = Vec::new();
    while let Some(frame) = decoder.read_next_frame().expect("frame") {
        frames.push((frame.width, frame.height));
    }
    frames
}

fn cookie_values(response: &reqwest::Response) -> Vec<String> {
    response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|cookie| cookie.split(';').next())
        .map(str::to_string)
        .collect()
}

#[tokio::test]
async fn pronouns_games_theme_and_badges_shape_the_full_profile() {
    let server = spawn_server("details").await;
    let alice = server.register("alice_j36").await;
    let bob = server.register("bob_j36").await;
    let carol = server.register("carol_j36").await;
    let guild = server.guild_with(&alice, &[&bob]).await;

    let (status, saved) = server
        .patch(
            "/users/@me/profile",
            &alice,
            json!({
                "pronouns": " elle/la ",
                "theme": { "primary": 0x5865F2, "accent": 0xEB459E },
                "avatar_decoration": "neon",
                "showcase_games": ["Hades", "  ", "hades", "Celeste", "Outer Wilds"]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["pronouns"], "elle/la");
    assert_eq!(
        saved["showcase_games"],
        json!(["Hades", "Celeste", "Outer Wilds"])
    );
    for refused in [
        json!({ "showcase_games": ["1", "2", "3", "4", "5", "6"] }),
        json!({ "theme": { "primary": 16_777_216, "accent": 0 } }),
        json!({ "avatar_decoration": "arc-en-ciel" }),
        json!({ "pronouns": "x".repeat(41) }),
        json!({}),
    ] {
        let (status, body) = server.patch("/users/@me/profile", &alice, refused).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }

    let (status, seen) = server
        .get(&format!("/users/{}?guild_id={guild}", alice.id), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    let details = &seen["details"];
    assert_eq!(details["pronouns"], "elle/la");
    assert_eq!(
        details["theme"],
        json!({ "primary": 0x5865F2, "accent": 0xEB459E })
    );
    assert_eq!(details["avatar_decoration"], "neon");
    assert_eq!(details["showcase_games"].as_array().map(Vec::len), Some(3));
    assert!(details["created_at"]
        .as_i64()
        .is_some_and(|at| at > 1_700_000_000));
    assert!(details["guild_joined_at"]
        .as_i64()
        .is_some_and(|at| at > 1_700_000_000));
    assert_eq!(details["badges"], json!([]));
    let (_, elsewhere) = server
        .get(&format!("/users/{}?guild_id=12345", alice.id), &bob)
        .await;
    assert!(elsewhere["details"].get("guild_joined_at").is_none());
    let (status, _) = server.get(&format!("/users/{}", alice.id), &carol).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a stranger sees no profile");

    let (status, app) = server
        .post("/applications", &alice, json!({ "name": "Assistant J36" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{app}");
    let (_, after) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert_eq!(after["details"]["badges"], json!(["active_developer"]));
    let application = &app["application"];
    let bot_id = application["bot"]["id"]
        .as_str()
        .expect("bot user id")
        .to_string();
    let (status, installed) = server
        .post(
            &format!(
                "/applications/{}/install",
                application["id"].as_str().expect("application id")
            ),
            &alice,
            json!({ "guild_id": guild, "permissions": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let (status, bot) = server.get(&format!("/users/{bot_id}"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{bot}");
    assert_eq!(bot["details"]["badges"], json!(["bot"]));
    let (status, own) = server.get("/users/@me/profile", &alice).await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["avatar_decoration"], "neon");
    server.cleanup().await;
}

#[tokio::test]
async fn linked_accounts_refuse_plain_http_and_keep_hidden_ones_private() {
    let server = spawn_server("connections").await;
    let alice = server.register("alice_links").await;
    let bob = server.register("bob_links").await;
    server.guild_with(&alice, &[&bob]).await;
    for url in [
        "http://github.com/alice",
        "javascript:alert(1)",
        "https://user:secret@github.com/alice",
        "https://localhost/alice",
        "ftp://github.com/alice",
    ] {
        let (status, body) = server
            .put(
                "/users/@me/connections/github",
                &alice,
                json!({ "display_name": "alice", "url": url }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{url}: {body}");
    }
    let (status, _) = server
        .put(
            "/users/@me/connections/myspace",
            &alice,
            json!({ "display_name": "alice" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = server
        .put(
            "/users/@me/connections/github",
            &alice,
            json!({ "display_name": "  alice-dev ", "url": "https://GitHub.com/alice-dev" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["display_name"], "alice-dev");
    assert_eq!(body["url"], "https://github.com/alice-dev");
    assert_eq!(body["visible"], true);
    let (status, _) = server
        .put(
            "/users/@me/connections/steam",
            &alice,
            json!({ "display_name": "alice_steam", "visible": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(
            "/users/@me/connections/spotify",
            &alice,
            json!({ "display_name": "alice en musique", "url": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, mine) = server.get("/users/@me/connections", &alice).await;
    let providers: Vec<&str> = mine
        .as_array()
        .expect("connections")
        .iter()
        .filter_map(|account| account["provider"].as_str())
        .collect();
    assert_eq!(providers, ["spotify", "steam", "github"]);
    let (_, seen) = server.get(&format!("/users/{}", alice.id), &bob).await;
    let shown: Vec<&str> = seen["details"]["connections"]
        .as_array()
        .expect("shown")
        .iter()
        .filter_map(|account| account["provider"].as_str())
        .collect();
    assert_eq!(
        shown,
        ["spotify", "github"],
        "the hidden Steam account stays private"
    );
    assert!(!seen.to_string().contains("alice_steam"));
    let (status, _) = server.delete("/users/@me/connections/github", &alice).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.delete("/users/@me/connections/github", &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    server.cleanup().await;
}

#[tokio::test]
async fn private_notes_are_isolated_per_owner_and_target() {
    let server = spawn_server("notes").await;
    let alice = server.register("alice_notes").await;
    let bob = server.register("bob_notes").await;
    let carol = server.register("carol_notes").await;
    server.guild_with(&alice, &[&bob, &carol]).await;
    let (status, _) = server
        .put(
            &format!("/users/{}/note", bob.id),
            &alice,
            json!({ "note": "collègue du lundi" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(
            &format!("/users/{}/note", bob.id),
            &carol,
            json!({ "note": "voisin de Carol" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, refused) = server
        .put(
            &format!("/users/{}/note", bob.id),
            &alice,
            json!({ "note": "é".repeat(257) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (_, by_alice) = server.get(&format!("/users/{}", bob.id), &alice).await;
    assert_eq!(by_alice["note"], "collègue du lundi");
    let (_, by_carol) = server.get(&format!("/users/{}", bob.id), &carol).await;
    assert_eq!(by_carol["note"], "voisin de Carol");
    let (_, by_bob) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert_eq!(
        by_bob["note"],
        Value::Null,
        "bob never sees notes about others"
    );
    let (_, bob_self) = server.get(&format!("/users/{}", bob.id), &bob).await;
    assert_eq!(
        bob_self["note"],
        Value::Null,
        "nor the notes written about him"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn friend_nicknames_stay_private_to_their_owner() {
    let server = spawn_server("nicknames").await;
    let alice = server.register("alice_nick").await;
    let bob = server.register("bob_nick").await;
    let carol = server.register("carol_nick").await;
    server.befriend(&alice, &bob).await;
    let mut socket = connect_as(&server, &alice).await;
    let path = format!("/users/@me/relationships/{}/nickname", bob.id);
    let (status, _) = server
        .put(
            &format!("/users/@me/relationships/{}/nickname", carol.id),
            &alice,
            json!({ "nickname": "Inconnue" }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "only a friend gets a nickname"
    );
    let (status, body) = server
        .put(&path, &alice, json!({ "nickname": "x".repeat(33) }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, saved) = server
        .put(&path, &alice, json!({ "nickname": " Bibou " }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["nickname"], "Bibou");
    let event = next_dispatch(&mut socket, "FRIEND_NICKNAME_UPDATE").await;
    assert_eq!(id_of(&event["user_id"]), bob.id);
    assert_eq!(event["nickname"], "Bibou");
    let (_, friends) = server.get("/friends", &alice).await;
    let entry = friends
        .as_array()
        .expect("friends")
        .iter()
        .find(|entry| id_of(&entry["user"]["id"]) == bob.id)
        .expect("bob listed")
        .clone();
    assert_eq!(entry["nickname"], "Bibou");
    let (_, theirs) = server.get("/friends", &bob).await;
    assert!(theirs
        .as_array()
        .expect("friends")
        .iter()
        .all(|entry| entry.get("nickname").is_none()));
    let (_, profile) = server.get(&format!("/users/{}", bob.id), &alice).await;
    assert_eq!(profile["details"]["friend_nickname"], "Bibou");
    let (_, back) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert!(back["details"].get("friend_nickname").is_none());
    let (status, cleared) = server.put(&path, &alice, json!({ "nickname": null })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cleared["nickname"], Value::Null);
    socket.close(None).await.ok();
    server.cleanup().await;
}

#[tokio::test]
async fn recent_activities_are_recorded_with_their_duration_and_audience() {
    let server = spawn_server("activities").await;
    let alice = server.register("alice_play").await;
    let bob = server.register("bob_play").await;
    let carol = server.register("carol_play").await;
    server.befriend(&alice, &bob).await;
    server.guild_with(&alice, &[&carol]).await;
    let mut socket = connect_as(&server, &alice).await;
    let started = now_ms() - 120_000;
    let (status, body) = server
        .put(
            "/users/@me/status",
            &alice,
            json!({
                "activities": [{ "kind": "playing", "name": "Hades", "started_at": started }],
                "activities_in_guilds": true
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = server
        .put(
            "/users/@me/status",
            &alice,
            json!({
                "activities": [{ "kind": "listening", "name": "Spotify", "details": "Song 2" }],
                "activities_in_guilds": false
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    socket.close(None).await.ok();
    drop(socket);
    let mut recorded = Value::Null;
    for _ in 0..50 {
        let (_, seen) = server.get(&format!("/users/{}", alice.id), &bob).await;
        recorded = seen["details"]["recent_activities"].clone();
        if recorded.as_array().is_some_and(|list| list.len() == 2) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let list = recorded.as_array().expect("recent activities");
    assert_eq!(list.len(), 2, "{recorded}");
    assert_eq!(list[0]["name"], "Spotify");
    assert_eq!(list[0]["details"], "Song 2");
    assert_eq!(list[1]["name"], "Hades");
    let hades =
        list[1]["ended_at"].as_i64().expect("end") - list[1]["started_at"].as_i64().expect("start");
    assert!((118..=130).contains(&hades), "Hades lasted {hades} s");
    let spotify =
        list[0]["ended_at"].as_i64().expect("end") - list[0]["started_at"].as_i64().expect("start");
    assert!(spotify >= 1, "Spotify lasted {spotify} s");
    let (_, member_view) = server.get(&format!("/users/{}", alice.id), &carol).await;
    let names: Vec<&str> = member_view["details"]["recent_activities"]
        .as_array()
        .expect("member view")
        .iter()
        .filter_map(|entry| entry["name"].as_str())
        .collect();
    assert_eq!(
        names,
        ["Hades"],
        "activities kept out of guilds stay with friends"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn mutual_guilds_and_friends_are_listed() {
    let server = spawn_server("mutuals").await;
    let alice = server.register("alice_mutual").await;
    let bob = server.register("bob_mutual").await;
    let dave = server.register("dave_mutual").await;
    server.befriend(&alice, &bob).await;
    server.befriend(&alice, &dave).await;
    server.befriend(&bob, &dave).await;
    let shared = server.guild_with(&alice, &[&bob]).await;
    server.guild_with(&dave, &[&alice]).await;
    let (status, mutuals) = server
        .get(&format!("/users/{}/mutuals", bob.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{mutuals}");
    let guilds: Vec<Snowflake> = mutuals["guilds"]
        .as_array()
        .expect("guilds")
        .iter()
        .map(|guild| id_of(&guild["id"]))
        .collect();
    assert_eq!(guilds, [shared]);
    let friends: Vec<Snowflake> = mutuals["friends"]
        .as_array()
        .expect("friends")
        .iter()
        .map(|friend| id_of(&friend["id"]))
        .collect();
    assert_eq!(friends, [dave.id]);
    server.cleanup().await;
}

#[tokio::test]
async fn animated_avatars_and_banners_keep_their_frames_and_change_url() {
    let server = spawn_server("animated").await;
    let alice = server.register("alice_gif").await;
    let bob = server.register("bob_gif").await;
    let erin = server.register("erin_gif").await;
    let guild = server.guild_with(&alice, &[&bob, &erin]).await;
    let (status, dm) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [erin.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let (status, _) = server
        .delete(&format!("/guilds/{guild}/members/me"), &erin)
        .await;
    assert!(status.is_success(), "erin leaves the guild: {status}");
    let mut bob_socket = connect_as(&server, &bob).await;
    let mut erin_socket = connect_as(&server, &erin).await;

    let avatar = server
        .upload(
            "/users/@me/avatar",
            &alice,
            ("dance.gif", "image/gif", &animation(300, 200, 3)),
        )
        .await;
    let first_url = avatar["avatar_url"]
        .as_str()
        .expect("avatar url")
        .to_string();
    assert!(first_url.starts_with("/api/v1/avatars/a_"), "{first_url}");
    let (status, kind, bytes) = server.public(&format!("{first_url}_gif")).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/gif"));
    assert_eq!(gif_frames(&bytes), vec![(200, 200); 3]);
    let (status, kind, _) = server.public(&first_url).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/png"));
    for socket in [&mut bob_socket, &mut erin_socket] {
        loop {
            let update = next_dispatch(socket, "USER_UPDATE").await;
            if update["avatar_url"] == json!(first_url) {
                break;
            }
        }
    }

    let webp = server
        .upload(
            "/users/@me/avatar",
            &alice,
            ("wave.webp", "image/webp", &animated_webp(260, 260, 4)),
        )
        .await;
    let second_url = webp["avatar_url"].as_str().expect("avatar url").to_string();
    assert_ne!(second_url, first_url, "each upload gets a new address");
    assert!(second_url.starts_with("/api/v1/avatars/a_"), "{second_url}");
    let (_, _, moving) = server.public(&format!("{second_url}_gif")).await;
    assert_eq!(gif_frames(&moving), vec![(256, 256); 4]);
    let (status, _, _) = server.public(&format!("{first_url}_gif")).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "the previous animation is gone"
    );

    let banner = server
        .upload(
            "/users/@me/banner",
            &alice,
            ("banner.gif", "image/gif", &animation(1200, 600, 2)),
        )
        .await;
    let banner_url = banner["banner_url"]
        .as_str()
        .expect("banner url")
        .to_string();
    assert!(banner_url.starts_with("/api/v1/avatars/a_"), "{banner_url}");
    let (status, kind, bytes) = server.public(&format!("{banner_url}_gif")).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/gif"));
    assert_eq!(gif_frames(&bytes), vec![(960, 480); 2]);
    let (_, profile) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert_eq!(profile["avatar_url"], json!(second_url));
    assert_eq!(profile["banner_url"], json!(banner_url));
    bob_socket.close(None).await.ok();
    erin_socket.close(None).await.ok();
    server.cleanup().await;
}

#[tokio::test]
async fn switching_accounts_refreshes_only_the_requested_owner() {
    let server = spawn_server("switch").await;
    let alice = server.register("alice_switch").await;
    let bob = server.register("bob_switch").await;
    let login = |username: String| {
        let client = server.client.clone();
        let url = server.url("/auth/login");
        async move {
            client
                .post(url)
                .json(&json!({ "username": username, "password": PASSWORD }))
                .send()
                .await
                .expect("login")
        }
    };
    let alice_login = login(alice.username.clone()).await;
    let alice_cookies = cookie_values(&alice_login);
    let alice_session: Value = alice_login.json().await.expect("alice session");
    let bob_login = login(bob.username.clone()).await;
    let bob_cookies = cookie_values(&bob_login);
    let bob_session: Value = bob_login.json().await.expect("bob session");
    let alice_slot = format!("rcord_refresh_{}", alice.id);
    let bob_slot = format!("rcord_refresh_{}", bob.id);
    assert!(alice_cookies
        .iter()
        .any(|cookie| cookie.starts_with(&alice_slot)));
    assert!(bob_cookies
        .iter()
        .any(|cookie| cookie.starts_with(&bob_slot)));
    let general = |cookies: &[String]| {
        cookies
            .iter()
            .find(|cookie| cookie.starts_with("rcord_refresh="))
            .cloned()
            .expect("general cookie")
    };
    let slot = |cookies: &[String], name: &str| {
        cookies
            .iter()
            .find(|cookie| cookie.starts_with(&format!("{name}=")))
            .cloned()
            .expect("account cookie")
    };
    let jar = format!(
        "{}; {}; {}",
        general(&bob_cookies),
        slot(&alice_cookies, &alice_slot),
        slot(&bob_cookies, &bob_slot)
    );
    let refresh = |cookie: String, body: Value| {
        let client = server.client.clone();
        let url = server.url("/auth/refresh");
        async move {
            client
                .post(url)
                .header(COOKIE, cookie)
                .json(&body)
                .send()
                .await
                .expect("refresh")
        }
    };
    let mismatched = refresh(
        general(&bob_cookies),
        json!({ "user_id": alice.id.to_string() }),
    )
    .await;
    assert_eq!(mismatched.status(), StatusCode::FORBIDDEN);
    let cleared = cookie_values(&mismatched);
    assert!(
        cleared
            .iter()
            .all(|cookie| !cookie.starts_with("rcord_refresh=")),
        "a refused switch keeps the current session cookie: {cleared:?}"
    );
    let refusal: Value = mismatched.json().await.expect("refusal");
    assert_eq!(refusal["code"], REFRESH_REFUSED);
    let bob_token = bob_session["token"]
        .as_str()
        .expect("bob token")
        .to_string();
    let (status, _) = server
        .call(Method::GET, "/users/@me", Some(&bob_token), None)
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "bob was not consumed by the refused switch"
    );

    let switched = refresh(jar.clone(), json!({ "user_id": alice.id.to_string() })).await;
    assert_eq!(switched.status(), StatusCode::OK);
    let set = cookie_values(&switched);
    assert!(set.iter().any(|cookie| cookie.starts_with(&alice_slot)));
    assert!(set
        .iter()
        .any(|cookie| cookie.starts_with("rcord_refresh=")));
    let renewed: Value = switched.json().await.expect("alice renewed");
    assert_eq!(id_of(&renewed["user"]["id"]), alice.id);
    let alice_token = renewed["token"].as_str().expect("alice token").to_string();
    let (status, me) = server
        .call(Method::GET, "/users/@me", Some(&alice_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(id_of(&me["id"]), alice.id);
    let (status, _) = server
        .call(
            Method::GET,
            "/users/@me",
            Some(alice_session["token"].as_str().expect("old alice token")),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "the rotated access token is retired"
    );
    let (status, _) = server
        .call(Method::GET, "/users/@me", Some(&bob_token), None)
        .await;
    assert_eq!(status, StatusCode::OK, "bob stays signed in on this device");

    let back = refresh(
        slot(&bob_cookies, &bob_slot),
        json!({ "user_id": bob.id.to_string() }),
    )
    .await;
    assert_eq!(back.status(), StatusCode::OK);
    let bob_again: Value = back.json().await.expect("bob renewed");
    assert_eq!(id_of(&bob_again["user"]["id"]), bob.id);
    server.cleanup().await;
}
