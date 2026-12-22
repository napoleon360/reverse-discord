use futures_util::{SinkExt, StreamExt};
use rcord_db::repos::channels;
use rcord_db::Db;
use rcord_proto::ids::{ChannelId, Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j60 statut du salon vocal";
const AUTOMOD_BLOCKED: i64 = 40034;
const STATUS_EVENT: &str = "VOICE_CHANNEL_STATUS_UPDATE";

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
    general: Snowflake,
    lobby: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j60-{label}-{}-{stamp}",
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
    let worker = crate::common::next_worker();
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

impl TestServer {
    async fn call(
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

    async fn channels(&self, account: &Account, guild: Snowflake) -> Vec<Value> {
        let (status, listed) = self
            .get(&format!("/guilds/{guild}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed.as_array().expect("channels").clone()
    }

    async fn room(&self, owner: &Account, members: &[&Account]) -> Room {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Salon J60" }))
            .await;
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
        let listed = self.channels(owner, guild_id).await;
        let of_kind = |kind: &str| {
            listed
                .iter()
                .find(|channel| channel["kind"] == kind)
                .map(|channel| id_of(&channel["id"]))
                .expect("default channel")
        };
        Room {
            guild: guild_id,
            general: of_kind("text"),
            lobby: of_kind("voice"),
        }
    }

    async fn overwrite(
        &self,
        owner: &Account,
        channel: Snowflake,
        member: &Account,
        allow: Permissions,
        deny: Permissions,
    ) {
        let (status, body) = self
            .put(
                &format!("/channels/{channel}/overwrites/{}", member.id),
                owner,
                json!({ "target_kind": "member", "allow": allow.bits(), "deny": deny.bits() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn enter_voice(&self, account: &Account, room: &Room) -> (StatusCode, Value) {
        self.post(
            "/voice/join",
            account,
            json!({ "guild_id": room.guild.to_string(), "channel_id": room.lobby.to_string() }),
        )
        .await
    }

    async fn set_status(&self, account: &Account, room: &Room, text: &str) -> (StatusCode, Value) {
        self.put(
            &format!("/channels/{}/voice-status", room.lobby),
            account,
            json!({ "status": text }),
        )
        .await
    }

    async fn status_seen_by(&self, account: &Account, room: &Room) -> Option<String> {
        self.channels(account, room.guild)
            .await
            .iter()
            .find(|channel| id_of(&channel["id"]) == room.lobby)
            .and_then(|channel| channel.get("voice_status"))
            .and_then(Value::as_str)
            .map(str::to_string)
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

async fn dispatched_until(socket: &mut Socket, last: &str) -> Vec<String> {
    let mut seen = Vec::new();
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] != OP_DISPATCH {
            continue;
        }
        let name = frame["t"].as_str().unwrap_or_default().to_string();
        if name == last {
            return seen;
        }
        seen.push(name);
    }
}

async fn silent(socket: &mut Socket, event: &str) -> bool {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return true;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH && frame["t"] == event {
                    return false;
                }
            }
            Ok(_) => {}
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
async fn the_status_reaches_only_members_who_see_the_voice_channel() {
    let server = spawn_server("visibility").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, &[&bob, &carol]).await;
    server
        .overwrite(
            &alice,
            room.lobby,
            &carol,
            Permissions::empty(),
            Permissions::VIEW_CHANNEL,
        )
        .await;
    let mut bob_feed = connect_as(&server, &bob).await;
    let mut carol_feed = connect_as(&server, &carol).await;

    let (status, joined) = server.enter_voice(&alice, &room).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, set) = server.set_status(&alice, &room, "🎮 En game").await;
    assert_eq!(status, StatusCode::OK, "{set}");
    let seen = next_dispatch(&mut bob_feed, STATUS_EVENT).await;
    assert_eq!(seen["status"], "🎮 En game");
    assert_eq!(id_of(&seen["channel_id"]), room.lobby);
    assert_eq!(id_of(&seen["user_id"]), alice.id);

    let (status, posted) = server
        .post(
            &format!("/channels/{}/messages", room.general),
            &alice,
            json!({ "content": "on est en vocal" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let before_message = dispatched_until(&mut carol_feed, "MESSAGE_CREATE").await;
    assert!(
        !before_message.iter().any(|name| name == STATUS_EVENT),
        "{before_message:?}"
    );
    assert_eq!(
        server.status_seen_by(&bob, &room).await.as_deref(),
        Some("🎮 En game")
    );
    assert_eq!(server.status_seen_by(&carol, &room).await, None);
    let (status, refused) = server.set_status(&carol, &room, "Chill").await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status} {refused}"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn speakers_in_the_room_and_channel_managers_may_set_it_others_may_not() {
    let server = spawn_server("speak").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let dave = server.register("dave").await;
    let room = server.room(&alice, &[&bob, &dave]).await;

    let (status, refused) = server.set_status(&bob, &room, "Chill").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, joined) = server.enter_voice(&bob, &room).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, set) = server.set_status(&bob, &room, "Chill").await;
    assert_eq!(status, StatusCode::OK, "{set}");

    server
        .overwrite(
            &alice,
            room.lobby,
            &bob,
            Permissions::empty(),
            Permissions::SPEAK,
        )
        .await;
    let (status, muted) = server.set_status(&bob, &room, "Études").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{muted}");
    assert_eq!(
        server.status_seen_by(&alice, &room).await.as_deref(),
        Some("Chill")
    );

    let (status, outside) = server.set_status(&dave, &room, "Musique").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{outside}");
    let (status, role) = server
        .post(
            &format!("/guilds/{}/roles", room.guild),
            &alice,
            json!({ "name": "Gestion", "permissions": (Permissions::VIEW_CHANNEL | Permissions::MANAGE_CHANNELS).bits() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{role}");
    let (status, granted) = server
        .put(
            &format!(
                "/guilds/{}/members/{}/roles/{}",
                room.guild,
                dave.id,
                id_of(&role["id"])
            ),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{granted}");
    let (status, managed) = server.set_status(&dave, &room, "Musique").await;
    assert_eq!(status, StatusCode::OK, "{managed}");
    let (status, long) = server.set_status(&dave, &room, &"é".repeat(65)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{long}");
    let (status, longest) = server.set_status(&dave, &room, &"é".repeat(64)).await;
    assert_eq!(status, StatusCode::OK, "{longest}");
    for hidden in [
        "\u{202E}emag nE",
        "Chill\u{0}",
        "En\tgame",
        "En\u{2028}game",
        "\u{200B}\u{2060}",
        "\u{2800}",
        "\u{FFF0}",
    ] {
        let (status, refused) = server.set_status(&dave, &room, hidden).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    }
    assert_eq!(
        server.status_seen_by(&dave, &room).await,
        Some("é".repeat(64))
    );
    server.cleanup().await;
}

#[tokio::test]
async fn automod_screens_the_status_text_like_a_message() {
    let server = spawn_server("automod").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, &[&bob]).await;
    let (status, rule) = server
        .post(
            &format!("/guilds/{}/automod/rules", room.guild),
            &alice,
            json!({
                "name": "Mot interdit",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["interdit"] },
                "actions": [{ "type": "block_message" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    let mut watcher = connect_as(&server, &alice).await;
    let (status, joined) = server.enter_voice(&bob, &room).await;
    assert_eq!(status, StatusCode::OK, "{joined}");

    let (status, blocked) = server.set_status(&bob, &room, "Contenu interdit ici").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{blocked}");
    assert_eq!(blocked["code"], AUTOMOD_BLOCKED, "{blocked}");
    assert!(silent(&mut watcher, STATUS_EVENT).await);
    assert_eq!(server.status_seen_by(&alice, &room).await, None);

    let (status, allowed) = server.set_status(&bob, &room, "Études").await;
    assert_eq!(status, StatusCode::OK, "{allowed}");
    let (status, cleared) = server.set_status(&bob, &room, "").await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    let (status, owner) = server
        .set_status(&alice, &room, "Le propriétaire dit interdit")
        .await;
    assert_eq!(status, StatusCode::OK, "{owner}");
    server.cleanup().await;
}

#[tokio::test]
async fn the_status_is_cleared_when_the_room_empties_and_after_a_restart() {
    let server = spawn_server("cleared").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, &[&bob]).await;
    let mut watcher = connect_as(&server, &alice).await;

    let (status, joined) = server.enter_voice(&bob, &room).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, set) = server.set_status(&bob, &room, "Musique").await;
    assert_eq!(status, StatusCode::OK, "{set}");
    next_dispatch(&mut watcher, STATUS_EVENT).await;
    let (status, _) = server.post("/voice/leave", &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let cleared = next_dispatch(&mut watcher, STATUS_EVENT).await;
    assert_eq!(cleared["status"], "");
    assert!(
        cleared.get("user_id").is_none_or(Value::is_null),
        "{cleared}"
    );
    assert_eq!(server.status_seen_by(&alice, &room).await, None);

    let lobby = ChannelId::from_u64(room.lobby.as_u64());
    assert!(
        channels::set_voice_status(&server.state.db.pool, lobby, "Reste d'avant l'arrêt")
            .await
            .expect("stale status")
    );
    let swept = rcord_server::api::voice_channels::sweep_stale_statuses(&server.state)
        .await
        .expect("sweep");
    assert_eq!(swept, 1);
    let announced = next_dispatch(&mut watcher, STATUS_EVENT).await;
    assert_eq!(announced["status"], "");
    assert_eq!(server.status_seen_by(&alice, &room).await, None);

    let (status, joined) = server.enter_voice(&bob, &room).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, set) = server.set_status(&bob, &room, "Chill").await;
    assert_eq!(status, StatusCode::OK, "{set}");
    let kept = rcord_server::api::voice_channels::sweep_stale_statuses(&server.state)
        .await
        .expect("sweep");
    assert_eq!(kept, 0);
    assert_eq!(
        server.status_seen_by(&alice, &room).await.as_deref(),
        Some("Chill")
    );
    server.cleanup().await;
}
