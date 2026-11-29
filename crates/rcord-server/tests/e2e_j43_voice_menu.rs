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
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j43 menu vocal complet";
const STREAM_REFUSED: i64 = 40086;
const STREAM: u64 = 1 << 14;
const MANAGE_NICKNAMES: u64 = 1 << 21;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(200);

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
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
        "rcord-e2e-j43-{label}-{}-{stamp}",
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
    let app = rcord_server::app::router(state);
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

    async fn ask(&self, sender: &Account, target: &Account) -> (StatusCode, Value) {
        self.post(
            "/voice/stream-request",
            sender,
            json!({ "user_id": target.id.to_string() }),
        )
        .await
    }

    async fn rename(
        &self,
        room: &Room,
        actor: &Account,
        target: &Account,
        nick: Value,
    ) -> (StatusCode, Value) {
        self.patch(
            &format!("/guilds/{}/members/{}/nick", room.guild, target.id),
            actor,
            json!({ "nick": nick, "reason": "pseudo illisible" }),
        )
        .await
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

async fn silent_on(socket: &mut Socket, event: &str) -> bool {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH && frame["t"] == event {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(_) => return true,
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
async fn a_stream_request_reaches_only_a_seated_member_who_could_stream() {
    let server = spawn_server("stream-request").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let room = server.room(&alice, "Salon", &[&bob, &carol, &dave]).await;

    let (status, _) = server.ask(&bob, &alice).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "the sender must sit in the voice channel"
    );
    server.enter_voice(&alice, &room).await;
    server.enter_voice(&bob, &room).await;
    let (status, _) = server.ask(&bob, &bob).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "nobody asks themselves");
    let (status, _) = server.ask(&bob, &carol).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "the target must sit in the same channel"
    );

    let mut alice_ws = connect_as(&server, &alice).await;
    let (status, sent) = server.ask(&bob, &alice).await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let received = next_dispatch(&mut alice_ws, "VOICE_STREAM_REQUEST").await;
    assert_eq!(received["id"], sent["id"]);
    assert_eq!(id_of(&received["from"]["id"]), bob.id);
    assert_eq!(id_of(&received["channel_id"]), room.lobby);
    assert_eq!(id_of(&received["guild_id"]), room.guild);
    let (status, _) = server.ask(&bob, &alice).await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "one request per minute and per pair"
    );
    assert!(silent_on(&mut alice_ws, "VOICE_STREAM_REQUEST").await);

    let (status, streaming) = server
        .patch("/voice/state", &alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{streaming}");
    server.enter_voice(&carol, &room).await;
    let (status, live) = server.ask(&carol, &alice).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{live}");

    let (status, denied) = server
        .put(
            &format!("/channels/{}/overwrites/{}", room.lobby, dave.id),
            &alice,
            json!({ "target_kind": "member", "allow": 0, "deny": STREAM }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{denied}");
    server.enter_voice(&dave, &room).await;
    let (status, refused) = server.ask(&carol, &dave).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], STREAM_REFUSED, "dave may not stream here");

    let (status, blocked) = server
        .call(
            Method::PUT,
            &format!("/friends/{}/block", carol.id),
            Some(&bob.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{blocked}");
    let (status, refused) = server.ask(&carol, &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["code"], STREAM_REFUSED, "blocked by the target");
    server.cleanup().await;
}

#[tokio::test]
async fn nicknames_of_others_need_manage_nicknames_and_a_higher_rank() {
    let server = spawn_server("nicknames").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, "Pseudos", &[&bob, &carol]).await;

    let (status, _) = server.rename(&room, &bob, &carol, json!("Caro")).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "no right yet");
    let (status, role) = server
        .post(
            &format!("/guilds/{}/roles", room.guild),
            &alice,
            json!({ "name": "Pseudos", "permissions": MANAGE_NICKNAMES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{role}");
    let role_id = id_of(&role["id"]);
    let (status, assigned) = server
        .put(
            &format!("/guilds/{}/members/{}/roles/{role_id}", room.guild, bob.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{assigned}");

    let mut carol_ws = connect_as(&server, &carol).await;
    let (status, renamed) = server.rename(&room, &bob, &carol, json!("Caro")).await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    assert_eq!(renamed["nick"], "Caro");
    let announced = next_dispatch(&mut carol_ws, "GUILD_MEMBER_PROFILE_UPDATE").await;
    assert_eq!(id_of(&announced["user_id"]), carol.id);
    assert_eq!(announced["nick"], "Caro");

    let (status, _) = server.rename(&room, &bob, &alice, json!("Chef")).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the owner outranks bob");
    let (status, _) = server.rename(&room, &bob, &bob, json!("Moi")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "own nickname goes by @me");
    let (status, _) = server
        .rename(&room, &bob, &carol, json!("x".repeat(40)))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "bounded like any nickname");
    let (status, missing) = server
        .patch(
            &format!("/guilds/{}/members/{}/nick", room.guild, carol.id),
            &bob,
            json!({ "reason": "rien" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{missing}");
    let (status, cleared) = server.rename(&room, &alice, &carol, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert!(cleared["nick"].is_null());

    let (status, page) = server
        .get(
            &format!(
                "/guilds/{}/audit-logs?target_id={}&action_type=member_nick_update",
                room.guild, carol.id
            ),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let entries = page["entries"].as_array().expect("audit entries");
    assert_eq!(entries.len(), 2);
    assert!(entries
        .iter()
        .all(|entry| id_of(&entry["target_id"]) == carol.id));
    assert_eq!(entries[1]["changes"]["nick"]["new"], "Caro");
    assert_eq!(entries[1]["reason"], "pseudo illisible");
    let (status, page) = server
        .get(
            &format!("/guilds/{}/audit-logs?target_id={}", room.guild, alice.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page["entries"]
        .as_array()
        .expect("audit entries")
        .iter()
        .all(|entry| id_of(&entry["target_id"]) == alice.id));
    server.cleanup().await;
}
