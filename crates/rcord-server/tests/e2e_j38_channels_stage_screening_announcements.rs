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
const PASSWORD: &str = "j38 salons et règlement";
const SCREENING_REQUIRED: i64 = 40079;
const ANNOUNCEMENT_ONLY: i64 = 40080;
const ALREADY_PUBLISHED: i64 = 40081;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const THUMBS_UP: &str = "%F0%9F%91%8D";

static NEXT_WORKER: AtomicU8 = AtomicU8::new(150);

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
    code: String,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j38-{label}-{}-{stamp}",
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

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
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
        }
    }

    async fn channels(&self, account: &Account, guild: Snowflake) -> Vec<Value> {
        let (status, listed) = self
            .get(&format!("/guilds/{guild}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed.as_array().expect("channels").clone()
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
            self.join(member, &code).await;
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
            code,
        }
    }

    async fn join(&self, member: &Account, code: &str) {
        let (status, joined) = self
            .post(&format!("/invites/{code}"), member, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
    }

    async fn text_channel(&self, owner: &Account, guild: Snowflake, name: &str) -> Snowflake {
        let (status, created) = self
            .post(
                &format!("/guilds/{guild}/channels"),
                owner,
                json!({ "name": name, "kind": "text" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        id_of(&created["id"])
    }

    async fn say(
        &self,
        account: &Account,
        channel: Snowflake,
        content: &str,
    ) -> (StatusCode, Value) {
        self.post(
            &format!("/channels/{channel}/messages"),
            account,
            json!({ "content": content }),
        )
        .await
    }

    async fn enter_voice(
        &self,
        account: &Account,
        guild: Snowflake,
        channel: Snowflake,
    ) -> (StatusCode, Value) {
        self.post(
            "/voice/join",
            account,
            json!({ "guild_id": guild.to_string(), "channel_id": channel.to_string() }),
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

async fn dispatch_where(
    socket: &mut Socket,
    event: &str,
    wanted: impl Fn(&Value) -> bool,
) -> Value {
    loop {
        let found = next_dispatch(socket, event).await;
        if wanted(&found) {
            return found;
        }
    }
}

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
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
    let ready = next_dispatch(&mut socket, "READY").await;
    (socket, ready)
}

fn listed_ids(listed: &Value) -> Vec<Snowflake> {
    listed
        .as_array()
        .expect("list")
        .iter()
        .map(|entry| id_of(&entry["id"]))
        .collect()
}

#[tokio::test]
async fn voice_channels_carry_a_text_chat_governed_by_their_own_permissions() {
    let server = spawn_server("voice-chat").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, "QG", &[&bob]).await;
    let (mut watcher, _) = connect_as(&server, &alice).await;

    let (status, posted) = server
        .say(&bob, room.lobby, "on se retrouve en vocal")
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    assert_eq!(id_of(&posted["channel_id"]), room.lobby);
    let created = next_dispatch(&mut watcher, "MESSAGE_CREATE").await;
    assert_eq!(id_of(&created["channel_id"]), room.lobby);

    let (status, history) = server
        .get(&format!("/channels/{}/messages", room.lobby), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert_eq!(listed_ids(&history), vec![id_of(&posted["id"])]);
    let (status, acked) = server
        .post(&format!("/channels/{}/ack", room.lobby), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{acked}");
    assert_eq!(id_of(&acked["last_read_message_id"]), id_of(&posted["id"]));

    let (status, denied) = server
        .put(
            &format!("/channels/{}/overwrites/{}", room.lobby, room.guild),
            &alice,
            json!({ "target_kind": "role", "deny": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{denied}");
    let (status, refused) = server.say(&bob, room.lobby, "encore un mot").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, readable) = server
        .get(&format!("/channels/{}/messages", room.lobby), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{readable}");

    let (status, hidden) = server
        .put(
            &format!("/channels/{}/overwrites/{}", room.lobby, room.guild),
            &alice,
            json!({ "target_kind": "role", "deny": VIEW_CHANNEL }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    let (status, _) = server
        .get(&format!("/channels/{}/messages", room.lobby), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    server.cleanup().await;
}

#[tokio::test]
async fn voice_status_is_set_by_participants_broadcast_and_cleared_when_empty() {
    let server = spawn_server("voice-status").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, "QG", &[&bob]).await;
    let (mut watcher, _) = connect_as(&server, &alice).await;
    let status_path = format!("/channels/{}/voice-status", room.lobby);

    let (status, refused) = server
        .put(&status_path, &bob, json!({ "status": "En ranked" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, joined) = server.enter_voice(&bob, room.guild, room.lobby).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, set) = server
        .put(&status_path, &bob, json!({ "status": "  En ranked  " }))
        .await;
    assert_eq!(status, StatusCode::OK, "{set}");
    assert_eq!(set["status"], "En ranked");
    let event = next_dispatch(&mut watcher, "VOICE_CHANNEL_STATUS_UPDATE").await;
    assert_eq!(event["status"], "En ranked");
    assert_eq!(id_of(&event["channel_id"]), room.lobby);
    let listed = server.channels(&alice, room.guild).await;
    let lobby = listed
        .iter()
        .find(|channel| id_of(&channel["id"]) == room.lobby)
        .expect("lobby");
    assert_eq!(lobby["voice_status"], "En ranked");

    let (status, long) = server
        .put(&status_path, &bob, json!({ "status": "a".repeat(81) }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{long}");
    let (status, owner) = server
        .put(&status_path, &alice, json!({ "status": "Chill musique" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{owner}");

    let (status, _) = server.post("/voice/leave", &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let cleared = dispatch_where(&mut watcher, "VOICE_CHANNEL_STATUS_UPDATE", |event| {
        event["status"] == ""
    })
    .await;
    assert_eq!(id_of(&cleared["channel_id"]), room.lobby);
    let listed = server.channels(&alice, room.guild).await;
    let lobby = listed
        .iter()
        .find(|channel| id_of(&channel["id"]) == room.lobby)
        .expect("lobby");
    assert!(lobby.get("voice_status").is_none(), "{lobby}");
    server.cleanup().await;
}

#[tokio::test]
async fn join_to_create_spawns_a_dedicated_channel_moves_its_owner_and_removes_it_once_empty() {
    let server = spawn_server("temp-voice").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, "QG", &[&bob, &carol]).await;
    let (mut watcher, _) = connect_as(&server, &alice).await;

    let (status, refused) = server
        .patch(
            &format!("/channels/{}", room.general),
            &alice,
            json!({ "is_temp_voice_generator": true }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, generator) = server
        .patch(
            &format!("/channels/{}", room.lobby),
            &alice,
            json!({ "is_temp_voice_generator": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{generator}");
    assert_eq!(generator["is_temp_voice_generator"], true);

    let (status, joined) = server.enter_voice(&bob, room.guild, room.lobby).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let spawned = id_of(&joined["channel_id"]);
    assert_ne!(spawned, room.lobby, "bob is seated in his own channel");
    let created = dispatch_where(&mut watcher, "CHANNEL_CREATE", |event| {
        id_of(&event["id"]) == spawned
    })
    .await;
    assert_eq!(created["name"], "Vocal de bob");
    assert_eq!(id_of(&created["temp_voice_owner_id"]), bob.id);
    let seated = dispatch_where(&mut watcher, "VOICE_STATE_UPDATE", |event| {
        event["user_id"] == bob.id.to_string()
    })
    .await;
    assert_eq!(id_of(&seated["channel_id"]), spawned);

    let (status, again) = server.enter_voice(&bob, room.guild, room.lobby).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(
        id_of(&again["channel_id"]),
        spawned,
        "one channel per owner"
    );

    let (status, renamed) = server
        .patch(
            &format!("/channels/{spawned}"),
            &bob,
            json!({ "name": "Raid du soir", "user_limit": 4 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    assert_eq!(renamed["name"], "Raid du soir");
    let (status, moved) = server
        .patch(
            &format!("/channels/{spawned}"),
            &bob,
            json!({ "position": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{moved}");
    let (status, owner_status) = server
        .put(
            &format!("/channels/{spawned}/voice-status"),
            &bob,
            json!({ "status": "Session ranked" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{owner_status}");

    let (status, guest) = server.enter_voice(&carol, room.guild, spawned).await;
    assert_eq!(status, StatusCode::OK, "{guest}");
    let (status, owner_in) = server.enter_voice(&alice, room.guild, spawned).await;
    assert_eq!(status, StatusCode::OK, "{owner_in}");
    let (status, untouchable) = server
        .patch(
            &format!("/guilds/{}/voice-states/{}", room.guild, alice.id),
            &bob,
            json!({ "disconnect": true }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{untouchable}");
    let (status, muted) = server
        .patch(
            &format!("/guilds/{}/voice-states/{}", room.guild, carol.id),
            &bob,
            json!({ "server_mute": true }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{muted}");
    let (status, kicked) = server
        .patch(
            &format!("/guilds/{}/voice-states/{}", room.guild, carol.id),
            &bob,
            json!({ "disconnect": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "the host clears his room: {kicked}");
    let (status, _) = server.post("/voice/leave", &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = server.post("/voice/leave", &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let removed = dispatch_where(&mut watcher, "CHANNEL_DELETE", |event| {
        id_of(&event["id"]) == spawned
    })
    .await;
    assert_eq!(id_of(&removed["guild_id"]), room.guild);
    let listed = server.channels(&alice, room.guild).await;
    assert!(listed
        .iter()
        .all(|channel| id_of(&channel["id"]) != spawned));
    assert!(listed
        .iter()
        .any(|channel| id_of(&channel["id"]) == room.lobby));
    server.cleanup().await;
}

#[tokio::test]
async fn temporary_channels_orphaned_by_a_restart_are_swept_after_their_grace() {
    let server = spawn_server("temp-sweep").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, "QG", &[&bob]).await;
    let (status, _) = server
        .patch(
            &format!("/channels/{}", room.lobby),
            &alice,
            json!({ "is_temp_voice_generator": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, joined) = server.enter_voice(&bob, room.guild, room.lobby).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let spawned = id_of(&joined["channel_id"]);
    assert!(server
        .state
        .voice
        .leave(rcord_proto::ids::UserId::from_u64(bob.id.as_u64()))
        .is_some());
    let sweep = rcord_server::api::voice_channels::sweep_temporary;
    assert_eq!(
        sweep(&server.state, unix_now()).await.expect("fresh sweep"),
        0,
        "a channel younger than its grace is kept"
    );
    sqlx::query("UPDATE temp_voice_channels SET created_at = created_at - 120")
        .execute(&server.state.db.pool)
        .await
        .expect("age the channel");
    assert_eq!(sweep(&server.state, unix_now()).await.expect("sweep"), 1);
    assert_eq!(sweep(&server.state, unix_now()).await.expect("again"), 0);
    let listed = server.channels(&alice, room.guild).await;
    assert!(listed
        .iter()
        .all(|channel| id_of(&channel["id"]) != spawned));
    server.cleanup().await;
}

#[tokio::test]
async fn membership_screening_refuses_participation_until_the_rules_are_accepted() {
    let server = spawn_server("screening").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, "QG", &[&bob]).await;
    let screening_path = format!("/guilds/{}/screening", room.guild);

    let (status, refused) = server
        .put(
            &screening_path,
            &bob,
            json!({ "enabled": true, "rules": ["Soyez courtois"] }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, empty) = server
        .put(
            &screening_path,
            &alice,
            json!({ "enabled": true, "rules": ["  "] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{empty}");
    let (status, saved) = server
        .put(
            &screening_path,
            &alice,
            json!({
                "enabled": true,
                "description": "Bienvenue au QG",
                "rules": ["Soyez courtois", "Pas de spam"]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["rules"].as_array().map(Vec::len), Some(2));

    let (mut carol_socket, _) = connect_as(&server, &carol).await;
    server.join(&carol, &room.code).await;
    let arrival = next_dispatch(&mut carol_socket, "GUILD_CREATE").await;
    assert_eq!(arrival["screening_pending"], true);
    let (status, seen) = server.get(&screening_path, &carol).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen["pending"], true);
    assert_eq!(seen["rules"][0], "Soyez courtois");

    let (status, posted) = server.say(&bob, room.general, "bonjour").await;
    assert_eq!(
        status,
        StatusCode::OK,
        "existing members are not screened: {posted}"
    );
    let message = id_of(&posted["id"]);
    let (status, blocked) = server.say(&carol, room.general, "salut").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{blocked}");
    assert_eq!(blocked["code"], SCREENING_REQUIRED);
    let reaction = format!(
        "/channels/{}/messages/{message}/reactions/{THUMBS_UP}",
        room.general
    );
    let (status, reacted) = server.put(&reaction, &carol, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{reacted}");
    assert_eq!(reacted["code"], SCREENING_REQUIRED);
    let (status, voice) = server.enter_voice(&carol, room.guild, room.lobby).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{voice}");
    assert_eq!(voice["code"], SCREENING_REQUIRED);

    let (_, ready) = connect_as(&server, &carol).await;
    assert_eq!(
        ready["screening_pending"],
        json!([room.guild.to_string()]),
        "{}",
        ready["screening_pending"]
    );

    let (status, accepted) = server
        .post(&format!("{screening_path}/accept"), &carol, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    assert_eq!(accepted["pending"], false);
    let update = next_dispatch(&mut carol_socket, "MEMBER_SCREENING_UPDATE").await;
    assert_eq!(update["pending"], false);
    let (status, posted) = server.say(&carol, room.general, "j'ai lu les règles").await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let (status, reacted) = server.put(&reaction, &carol, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{reacted}");
    let (status, voice) = server.enter_voice(&carol, room.guild, room.lobby).await;
    assert_eq!(status, StatusCode::OK, "{voice}");
    let (_, ready) = connect_as(&server, &carol).await;
    assert!(ready.get("screening_pending").is_none(), "{ready}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_pending_member_who_receives_ownership_is_released_at_once() {
    let server = spawn_server("screening-owner").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, "Relève", &[]).await;
    let screening_path = format!("/guilds/{}/screening", room.guild);
    let (status, saved) = server
        .put(
            &screening_path,
            &alice,
            json!({ "enabled": true, "rules": ["Soyez courtois"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");

    let (mut bob_socket, _) = connect_as(&server, &bob).await;
    server.join(&bob, &room.code).await;
    let arrival = next_dispatch(&mut bob_socket, "GUILD_CREATE").await;
    assert_eq!(arrival["screening_pending"], true);
    server.join(&carol, &room.code).await;
    let (status, blocked) = server.say(&bob, room.general, "bonjour").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{blocked}");
    assert_eq!(blocked["code"], SCREENING_REQUIRED);
    let (status, seen) = server.get(&screening_path, &bob).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen["pending"], true);

    let owner_path = format!("/guilds/{}/owner", room.guild);
    let (status, transferred) = server
        .put(
            &owner_path,
            &alice,
            json!({ "user_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{transferred}");
    assert_eq!(id_of(&transferred["owner_id"]), bob.id);
    let update = next_dispatch(&mut bob_socket, "MEMBER_SCREENING_UPDATE").await;
    assert_eq!(id_of(&update["guild_id"]), room.guild);
    assert_eq!(id_of(&update["user_id"]), bob.id);
    assert_eq!(update["pending"], false);

    let (status, seen) = server.get(&screening_path, &bob).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen["pending"], false);
    assert_eq!(seen["enabled"], true);
    let (status, posted) = server
        .say(&bob, room.general, "me voici aux commandes")
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let (status, voice) = server.enter_voice(&bob, room.guild, room.lobby).await;
    assert_eq!(status, StatusCode::OK, "{voice}");
    let (_, ready) = connect_as(&server, &bob).await;
    assert!(ready.get("screening_pending").is_none(), "{ready}");

    let (status, posted) = server.say(&alice, room.general, "passation faite").await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the former owner is not screened: {posted}"
    );
    let (status, seen) = server.get(&screening_path, &alice).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen["pending"], false);
    let (status, blocked) = server.say(&carol, room.general, "et moi ?").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{blocked}");
    assert_eq!(blocked["code"], SCREENING_REQUIRED);

    let (status, returned) = server
        .put(
            &owner_path,
            &bob,
            json!({ "user_id": alice.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{returned}");
    assert_eq!(id_of(&returned["owner_id"]), alice.id);
    let (status, posted) = server.say(&bob, room.general, "toujours membre").await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the released member stays released once ownership moves on: {posted}"
    );
    let (status, seen) = server.get(&screening_path, &bob).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen["pending"], false);
    let (status, blocked) = server.say(&carol, room.general, "toujours là").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{blocked}");
    assert_eq!(blocked["code"], SCREENING_REQUIRED);
    server.cleanup().await;
}

#[tokio::test]
async fn role_preview_reflects_the_effective_permissions_of_the_inspected_role() {
    let server = spawn_server("role-preview").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, "QG", &[&bob]).await;
    let private = server.text_channel(&alice, room.guild, "coulisses").await;
    let (status, role) = server
        .post(
            &format!("/guilds/{}/roles", room.guild),
            &alice,
            json!({ "name": "Équipe" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{role}");
    let crew = id_of(&role["id"]);
    for (target, kind, allow, deny) in [
        (room.guild, "role", 0, VIEW_CHANNEL),
        (crew, "role", VIEW_CHANNEL | SEND_MESSAGES, 0),
    ] {
        let (status, set) = server
            .put(
                &format!("/channels/{private}/overwrites/{target}"),
                &alice,
                json!({ "target_kind": kind, "allow": allow, "deny": deny }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{set}");
    }
    let preview_of = |role_id: Snowflake| format!("/guilds/{}/roles/{role_id}/preview", room.guild);
    let granted_in = |preview: &Value, channel: Snowflake| -> u64 {
        preview["channels"]
            .as_array()
            .expect("channels")
            .iter()
            .find(|entry| id_of(&entry["channel_id"]) == channel)
            .and_then(|entry| entry["permissions"].as_u64())
            .expect("channel permissions")
    };

    let (status, everyone) = server.get(&preview_of(room.guild), &alice).await;
    assert_eq!(status, StatusCode::OK, "{everyone}");
    assert_eq!(everyone["role_name"], "@everyone");
    assert_eq!(granted_in(&everyone, private), 0);
    assert_ne!(granted_in(&everyone, room.general) & SEND_MESSAGES, 0);

    let (status, team) = server.get(&preview_of(crew), &alice).await;
    assert_eq!(status, StatusCode::OK, "{team}");
    assert_eq!(team["role_name"], "Équipe");
    assert_eq!(
        granted_in(&team, private) & (VIEW_CHANNEL | SEND_MESSAGES),
        VIEW_CHANNEL | SEND_MESSAGES
    );

    let (status, refused) = server.get(&preview_of(crew), &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, unknown) = server
        .get(&preview_of(Snowflake::from_u64(42)), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");
    let (status, own) = server
        .get(&format!("/channels/{private}/permissions"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_ne!(
        own["permissions"].as_u64().unwrap_or_default() & VIEW_CHANNEL,
        0,
        "the owner keeps the real permissions"
    );
    let (status, _) = server
        .get(&format!("/channels/{private}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    server.cleanup().await;
}

#[tokio::test]
async fn announcement_channels_are_followed_and_published_across_servers() {
    let server = spawn_server("announcements").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let source = server.room(&alice, "Éditeur", &[&bob]).await;
    let target = server.room(&bob, "Communauté", &[]).await;
    let news = server.text_channel(&alice, source.guild, "annonces").await;

    let (status, refused) = server
        .post(
            &format!("/channels/{news}/followers"),
            &bob,
            json!({ "target_channel_id": target.general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], ANNOUNCEMENT_ONLY);
    let (status, flagged) = server
        .patch(
            &format!("/channels/{news}"),
            &alice,
            json!({ "is_announcement": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{flagged}");
    assert_eq!(flagged["is_announcement"], true);

    let (status, targets) = server
        .get(&format!("/channels/{news}/follow-targets"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{targets}");
    let offered = targets.as_array().expect("targets");
    assert!(offered
        .iter()
        .any(|entry| id_of(&entry["channel_id"]) == target.general));
    assert!(offered
        .iter()
        .all(|entry| id_of(&entry["guild_id"]) != source.guild));

    let (status, followed) = server
        .post(
            &format!("/channels/{news}/followers"),
            &bob,
            json!({ "target_channel_id": target.general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{followed}");
    assert_eq!(followed["source_guild_name"], "Éditeur");
    let follow = id_of(&followed["id"]);
    let (status, listed) = server
        .get(&format!("/guilds/{}/follows", target.guild), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed_ids(&listed), vec![follow]);
    let (status, _) = server
        .get(&format!("/guilds/{}/follows", target.guild), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, screened) = server
        .put(
            &format!("/guilds/{}/screening", target.guild),
            &bob,
            json!({ "enabled": true, "rules": ["Lisez les annonces"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{screened}");
    let (mut relay_watch, _) = connect_as(&server, &bob).await;
    let (status, posted) = server.say(&alice, news, "Version 2 disponible").await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let message = id_of(&posted["id"]);
    let crosspost = format!("/channels/{news}/messages/{message}/crosspost");
    let (status, stranger) = server.post(&crosspost, &bob, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{stranger}");
    let (status, published) = server.post(&crosspost, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{published}");
    assert_eq!(published["delivered"], 1);
    let (status, twice) = server.post(&crosspost, &alice, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{twice}");
    assert_eq!(twice["code"], ALREADY_PUBLISHED);

    let relayed = dispatch_where(&mut relay_watch, "MESSAGE_CREATE", |event| {
        event["channel_id"] == target.general.to_string()
    })
    .await;
    assert_eq!(id_of(&relayed["app"]["follow_id"]), follow);
    assert_eq!(relayed["app"]["author_name"], "Éditeur #annonces");
    assert_eq!(relayed["forwarded"]["content"], "Version 2 disponible");
    let relayed_id = id_of(&relayed["id"]);
    let (status, history) = server
        .get(&format!("/channels/{}/messages", target.general), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert!(listed_ids(&history).contains(&relayed_id));
    let (status, source_history) = server
        .get(&format!("/channels/{news}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{source_history}");
    let original = source_history
        .as_array()
        .expect("history")
        .iter()
        .find(|entry| id_of(&entry["id"]) == message)
        .expect("original");
    assert_eq!(original["crossposted"], true);

    let (status, rule) = server
        .post(
            &format!("/guilds/{}/automod/rules", target.guild),
            &bob,
            json!({
                "name": "Filtre",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["interdit"] },
                "actions": [{ "type": "block_message" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    let (status, banned) = server.say(&alice, news, "contenu interdit ici").await;
    assert_eq!(status, StatusCode::OK, "{banned}");
    let (status, filtered) = server
        .post(
            &format!(
                "/channels/{news}/messages/{}/crosspost",
                id_of(&banned["id"])
            ),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{filtered}");
    assert_eq!(
        filtered["delivered"], 0,
        "the target server AutoMod screens relayed announcements"
    );

    let (status, removed) = server
        .delete(&format!("/channel-follows/{follow}"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    let (status, later) = server.say(&alice, news, "Version 3").await;
    assert_eq!(status, StatusCode::OK, "{later}");
    let (status, quiet) = server
        .post(
            &format!(
                "/channels/{news}/messages/{}/crosspost",
                id_of(&later["id"])
            ),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{quiet}");
    assert_eq!(quiet["delivered"], 0);
    let (status, again) = server
        .post(
            &format!("/channels/{news}/followers"),
            &bob,
            json!({ "target_channel_id": target.general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    let (status, _) = server
        .patch(
            &format!("/channels/{news}"),
            &alice,
            json!({ "is_announcement": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, dropped) = server
        .get(&format!("/guilds/{}/follows", target.guild), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{dropped}");
    assert_eq!(
        listed_ids(&dropped),
        Vec::<Snowflake>::new(),
        "no follows survive the flag"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn hiding_muted_channels_is_remembered_per_member_and_server() {
    let server = spawn_server("hide-muted").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, "QG", &[&bob]).await;
    let (mut watcher, _) = connect_as(&server, &bob).await;
    let path = format!("/users/@me/guilds/{}/channel-prefs", room.guild);
    let (status, saved) = server
        .put(&path, &bob, json!({ "hide_muted_channels": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["hide_muted_channels"], true);
    let event = next_dispatch(&mut watcher, "USER_GUILD_SETTINGS_UPDATE").await;
    assert_eq!(id_of(&event["guild_id"]), room.guild);
    let (_, ready) = connect_as(&server, &bob).await;
    assert_eq!(
        ready["hidden_muted_guilds"],
        json!([room.guild.to_string()])
    );
    let (_, other) = connect_as(&server, &alice).await;
    assert!(other.get("hidden_muted_guilds").is_none());
    let (status, _) = server
        .put(&path, &bob, json!({ "hide_muted_channels": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, ready) = connect_as(&server, &bob).await;
    assert!(ready.get("hidden_muted_guilds").is_none());
    let stranger = server.register("carol").await;
    let (status, _) = server
        .put(&path, &stranger, json!({ "hide_muted_channels": true }))
        .await;
    assert_ne!(status, StatusCode::OK);
    server.cleanup().await;
}

#[tokio::test]
async fn temporary_owners_manage_their_room_and_stage_channels_keep_a_text_chat() {
    let server = spawn_server("temp-owner-stage").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, "QG", &[&bob, &carol]).await;
    let (status, _) = server
        .patch(
            &format!("/channels/{}", room.lobby),
            &alice,
            json!({ "is_temp_voice_generator": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, joined) = server.enter_voice(&bob, room.guild, room.lobby).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let spawned = id_of(&joined["channel_id"]);
    let (status, closed) = server
        .put(
            &format!("/channels/{spawned}/overwrites/{}", carol.id),
            &bob,
            json!({ "target_kind": "member", "deny": 8 }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the owner sets who may connect: {closed}"
    );
    let (status, shut) = server.enter_voice(&carol, room.guild, spawned).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{shut}");
    let (status, foreign) = server
        .put(
            &format!("/channels/{}/overwrites/{}", room.general, carol.id),
            &bob,
            json!({ "target_kind": "member", "deny": 2 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{foreign}");
    let (mut watcher, _) = connect_as(&server, &alice).await;
    let (status, removed) = server.delete(&format!("/channels/{spawned}"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    let gone = dispatch_where(&mut watcher, "CHANNEL_DELETE", |event| {
        id_of(&event["id"]) == spawned
    })
    .await;
    assert_eq!(id_of(&gone["guild_id"]), room.guild);
    assert!(server
        .state
        .voice
        .get(rcord_proto::ids::UserId::from_u64(bob.id.as_u64()))
        .is_none());

    let (status, stage) = server
        .post(
            &format!("/guilds/{}/channels", room.guild),
            &alice,
            json!({ "name": "Conférence", "kind": "stage" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stage}");
    let stage = id_of(&stage["id"]);
    let (status, said) = server.say(&carol, stage, "question pour la scène").await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let (status, history) = server
        .get(&format!("/channels/{stage}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert_eq!(listed_ids(&history), vec![id_of(&said["id"])]);
    let (status, pinned) = server
        .put(
            &format!("/channels/{stage}/pins/{}", id_of(&said["id"])),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{pinned}");
    let (status, acked) = server
        .post(&format!("/channels/{stage}/ack"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{acked}");
    let (status, refused) = server
        .put(
            &format!("/channels/{stage}/voice-status"),
            &alice,
            json!({ "status": "Scène" }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a stage has a topic, not a voice status: {refused}"
    );
    server.cleanup().await;
}
