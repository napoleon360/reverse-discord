use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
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
const PASSWORD: &str = "j39 voix pro et aperçus";
const NOT_STREAMING: i64 = 40083;
const INVITE_REFUSED: i64 = 40084;
const KEYBIND_CONFLICT: i64 = 40085;
const VIEW_CHANNEL: u64 = 1;
const CONNECT: u64 = 1 << 3;
const PREVIEW_MAX: usize = 25 * 1024;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(170);

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    state: AppState,
}

struct Account {
    token: String,
    id: Snowflake,
}

struct Room {
    guild: Snowflake,
    lobby: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j39-{label}-{}-{stamp}",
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
        state,
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

fn jpeg(size: usize) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
    bytes.extend((0..size.saturating_sub(4)).map(|index| (index % 251) as u8));
    bytes
}

fn files_under(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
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
        }
    }

    async fn room(&self, owner: &Account, name: &str, members: &[&Account]) -> Room {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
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
        let (status, listed) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let lobby = listed
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .map(|channel| id_of(&channel["id"]))
            .expect("voice channel");
        Room {
            guild: guild_id,
            lobby,
        }
    }

    async fn enter_voice(&self, account: &Account, room: &Room) {
        let (status, joined) = self
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": room.guild.to_string(), "channel_id": room.lobby.to_string() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
    }

    async fn stream(&self, account: &Account, on: bool) {
        let (status, body) = self
            .patch("/voice/state", account, json!({ "self_stream": on }))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn deny(&self, owner: &Account, channel: Snowflake, member: &Account, deny: u64) {
        let (status, body) = self
            .put(
                &format!("/channels/{channel}/overwrites/{}", member.id),
                owner,
                json!({ "target_kind": "member", "allow": 0, "deny": deny }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn publish(&self, account: &Account, bytes: Vec<u8>) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url("/voice/stream-preview"))
            .bearer_auth(&account.token)
            .header("content-type", "image/jpeg")
            .body(bytes)
            .send()
            .await
            .expect("preview upload");
        let status = response.status();
        let text = response.text().await.expect("preview answer");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn preview(
        &self,
        viewer: &Account,
        channel: Snowflake,
        streamer: &Account,
    ) -> (StatusCode, Option<String>, Option<String>, Vec<u8>) {
        let response = self
            .client
            .get(self.url(&format!(
                "/channels/{channel}/stream-previews/{}",
                streamer.id
            )))
            .bearer_auth(&viewer.token)
            .send()
            .await
            .expect("preview request");
        let status = response.status();
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string)
        };
        let kind = header("content-type");
        let cache = header("cache-control");
        let body = response.bytes().await.expect("preview bytes").to_vec();
        (status, kind, cache, body)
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

#[tokio::test]
async fn stream_previews_stay_in_memory_bounded_and_behind_voice_permissions() {
    let server = spawn_server("preview").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let room = server.room(&alice, "Plateau", &[&bob, &carol]).await;

    let (status, refused) = server.publish(&alice, jpeg(2_000)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], NOT_STREAMING);
    server.enter_voice(&alice, &room).await;
    let (status, refused) = server.publish(&alice, jpeg(2_000)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "seated but not streaming");
    assert_eq!(refused["code"], NOT_STREAMING);
    server.stream(&alice, true).await;

    let (status, _) = server.publish(&alice, jpeg(PREVIEW_MAX + 1)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, _) = server
        .publish(&alice, b"\x89PNG\r\n\x1a\n-not-allowed".to_vec())
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(server.state.previews.is_empty());

    let shot = jpeg(PREVIEW_MAX);
    let (status, receipt) = server.publish(&alice, shot.clone()).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    assert_eq!(receipt["bytes"], PREVIEW_MAX);
    assert_eq!(id_of(&receipt["channel_id"]), room.lobby);
    assert_eq!(receipt["next_after_secs"], 15);
    let (status, _) = server.publish(&alice, jpeg(1_000)).await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "one preview per period"
    );
    assert_eq!(server.state.previews.len(), 1);
    assert!(
        files_under(&server.files)
            .iter()
            .all(|path| !std::fs::read(path)
                .unwrap_or_default()
                .starts_with(&[0xFF, 0xD8, 0xFF])),
        "the preview is never written to disk"
    );

    let (status, kind, cache, body) = server.preview(&bob, room.lobby, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kind.as_deref(), Some("image/jpeg"));
    assert_eq!(cache.as_deref(), Some("private, no-store"));
    assert_eq!(body, shot);

    let (status, arena) = server
        .post(
            &format!("/guilds/{}/channels", room.guild),
            &alice,
            json!({ "name": "Arène", "kind": "voice" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{arena}");
    let arena = id_of(&arena["id"]);
    for _ in 0..3 {
        let (status, ..) = server.preview(&bob, arena, &alice).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "alice streams in the lobby, not here"
        );
    }
    assert_eq!(
        server.state.previews.len(),
        1,
        "asking another channel never erases the live preview"
    );
    let (status, .., again) = server.preview(&bob, room.lobby, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again, shot);

    let (status, ..) = server.preview(&dave, room.lobby, &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "outsiders learn nothing");
    server.deny(&alice, room.lobby, &carol, CONNECT).await;
    let (status, ..) = server.preview(&carol, room.lobby, &alice).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "members who cannot join see no preview"
    );
    server.deny(&alice, room.lobby, &carol, VIEW_CHANNEL).await;
    let (status, ..) = server.preview(&carol, room.lobby, &alice).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, ..) = server.preview(&bob, room.lobby, &bob).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "no preview for a member who does not stream"
    );

    server.stream(&alice, false).await;
    let (status, ..) = server.preview(&bob, room.lobby, &alice).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "the preview ends with the stream"
    );
    assert!(
        server.state.previews.is_empty(),
        "and leaves memory at once"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn stale_previews_are_swept_when_the_streamer_leaves() {
    let server = spawn_server("sweep").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, "Balayage", &[&bob]).await;
    server.enter_voice(&alice, &room).await;
    server.stream(&alice, true).await;
    let (status, _) = server.publish(&alice, jpeg(4_000)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rcord_server::api::stream_previews::sweep(&server.state), 0);
    let (status, _) = server
        .call(Method::POST, "/voice/leave", Some(&alice.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rcord_server::api::stream_previews::sweep(&server.state), 1);
    assert!(server.state.previews.is_empty());
    let (status, ..) = server.preview(&bob, room.lobby, &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    server.cleanup().await;
}

#[tokio::test]
async fn voice_invites_ring_reachable_members_and_refuse_blocked_or_outside_ones() {
    let server = spawn_server("invite").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let room = server.room(&alice, "Salon", &[&bob, &carol, &erin]).await;
    let (status, outside) = server
        .post("/guilds", &dave, json!({ "name": "Ailleurs" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{outside}");

    let (status, _) = server
        .post(
            "/voice/invite",
            &alice,
            json!({ "user_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "the sender must sit in a voice channel"
    );

    server.enter_voice(&alice, &room).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let (status, sent) = server
        .post(
            "/voice/invite",
            &alice,
            json!({ "user_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let received = next_dispatch(&mut bob_ws, "VOICE_INVITE_CREATE").await;
    assert_eq!(id_of(&received["from"]["id"]), alice.id);
    assert_eq!(id_of(&received["channel_id"]), room.lobby);
    assert_eq!(id_of(&received["guild_id"]), room.guild);
    assert_eq!(received["guild_name"], "Salon");
    assert_eq!(
        received["expires_at"].as_i64().expect("expiry")
            - received["created_at"].as_i64().expect("creation"),
        120
    );
    assert_eq!(received["id"], sent["id"]);
    let (status, _) = server
        .post(
            "/voice/invite",
            &alice,
            json!({ "user_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "no ringing in a loop"
    );

    let (status, refused) = server
        .post(
            "/voice/invite",
            &alice,
            json!({ "user_id": dave.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], INVITE_REFUSED, "no common server");

    let (status, blocked) = server
        .call(
            Method::PUT,
            &format!("/friends/{}/block", alice.id),
            Some(&carol.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{blocked}");
    let (status, refused) = server
        .post(
            "/voice/invite",
            &alice,
            json!({ "user_id": carol.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["code"], INVITE_REFUSED, "blocked by the target");

    server.deny(&alice, room.lobby, &erin, CONNECT).await;
    let (status, refused) = server
        .post(
            "/voice/invite",
            &alice,
            json!({ "user_id": erin.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["code"], INVITE_REFUSED, "the target could not join");

    let (status, refused) = server
        .post(
            "/voice/invite",
            &alice,
            json!({ "user_id": alice.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["code"], INVITE_REFUSED);

    server.enter_voice(&bob, &room).await;
    let (status, _) = server
        .post(
            "/voice/invite",
            &erin,
            json!({ "user_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "erin is not in voice");
    server.cleanup().await;
}

#[tokio::test]
async fn keybinds_persist_per_user_validate_and_sync_every_session() {
    let server = spawn_server("keybinds").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;

    let (status, empty) = server.get("/users/@me/keybinds", &alice).await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert_eq!(empty["keybinds"], json!([]));
    assert!(empty["updated_at"].is_null());

    let mut alice_ws = connect_as(&server, &alice).await;
    let binds = json!({ "keybinds": [
        { "id": "mute", "action": "toggle-mute", "combo": "Shift+Ctrl+m", "global": true },
        { "id": "ptt", "action": "push-to-talk", "combo": "Mouse4" },
        { "id": "horn", "action": "soundboard", "combo": "Alt+1", "sound": "airhorn", "enabled": false },
        { "id": "cam", "action": "toggle-camera", "combo": "Ctrl+Alt+V" }
    ] });
    let (status, saved) = server.put("/users/@me/keybinds", &alice, binds).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["keybinds"][0]["combo"], "Ctrl+Shift+M");
    assert_eq!(saved["keybinds"][2]["enabled"], false);
    assert!(saved["updated_at"].as_i64().is_some());
    let synced = next_dispatch(&mut alice_ws, "USER_KEYBINDS_UPDATE").await;
    assert_eq!(synced, saved);

    let (status, again) = server.get("/users/@me/keybinds", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again, saved, "the list survives across requests");
    let (status, other) = server.get("/users/@me/keybinds", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        other["keybinds"],
        json!([]),
        "keybinds are private to each user"
    );

    let (status, clash) = server
        .put(
            "/users/@me/keybinds",
            &alice,
            json!({ "keybinds": [
                { "id": "a", "action": "toggle-mute", "combo": "Ctrl+M" },
                { "id": "b", "action": "toggle-deafen", "combo": "Ctrl+m" }
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{clash}");
    assert_eq!(clash["code"], KEYBIND_CONFLICT);
    for refused in [
        json!([{ "id": "g", "action": "push-to-talk", "combo": "Mouse5", "global": true }]),
        json!([{ "id": "s", "action": "soundboard", "combo": "F9" }]),
        json!([{ "id": "x", "action": "toggle-mute", "combo": "Ctrl+Shift" }]),
        json!([{ "id": "y", "action": "launch-rocket", "combo": "F9" }]),
    ] {
        let (status, body) = server
            .put(
                "/users/@me/keybinds",
                &alice,
                json!({ "keybinds": refused }),
            )
            .await;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::UNPROCESSABLE_ENTITY,
            "{status} {body}"
        );
    }
    let many: Vec<Value> = (0..51)
        .map(|index| json!({ "id": format!("k{index}"), "action": "toggle-mute", "combo": "F8", "enabled": false }))
        .collect();
    let (status, _) = server
        .put("/users/@me/keybinds", &alice, json!({ "keybinds": many }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, kept) = server.get("/users/@me/keybinds", &alice).await;
    assert_eq!(kept, saved, "a refused list leaves the saved one untouched");

    let (status, cleared) = server
        .put("/users/@me/keybinds", &alice, json!({ "keybinds": [] }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cleared["keybinds"], json!([]));
    assert!(cleared["updated_at"].as_i64() > saved["updated_at"].as_i64());
    server.cleanup().await;
}
