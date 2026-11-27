use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::rest::{SLOWMODE_CODE, VOICE_CHANNEL_FULL_CODE};
use rcord_proto::Permissions;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
use reqwest::header::RETRY_AFTER;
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
const PASSWORD: &str = "j19 correct horse battery";
const UNKNOWN_ID: u64 = 4_242_424_242;
const MOUNT_POINT: &str = "<div id=\"app\"></div>";
const PAGE: &str =
    "<!doctype html><html><head><title>rcord</title></head><body><div id=\"app\"></div></body></html>";

static NEXT_WORKER: AtomicU8 = AtomicU8::new(140);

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

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j19-{label}-{}-{stamp}",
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
    spawn(label, None).await
}

async fn spawn(label: &str, ui_dir: Option<PathBuf>) -> TestServer {
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.http = Arc::new(HttpPolicy {
        ui_dir,
        ..HttpPolicy::default()
    });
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

fn bits(permissions: Permissions) -> u64 {
    permissions.bits()
}

fn state_of(states: &Value, channel_id: Snowflake) -> Option<Value> {
    states
        .as_array()
        .expect("read states")
        .iter()
        .find(|entry| entry["channel_id"] == json!(channel_id.to_string()))
        .cloned()
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value, Option<String>) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let retry_after = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let text = response.text().await.expect("api body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
            retry_after,
        )
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        let (status, body, _) = self
            .send(Method::POST, path, Some(&account.token), Some(body))
            .await;
        (status, body)
    }

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        let (status, body, _) = self
            .send(Method::PUT, path, Some(&account.token), Some(body))
            .await;
        (status, body)
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        let (status, body, _) = self
            .send(Method::PATCH, path, Some(&account.token), Some(body))
            .await;
        (status, body)
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        let (status, body, _) = self
            .send(Method::GET, path, Some(&account.token), None)
            .await;
        (status, body)
    }

    async fn delete(&self, path: &str, account: &Account) -> StatusCode {
        self.send(Method::DELETE, path, Some(&account.token), None)
            .await
            .0
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body, _) = self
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

    async fn guild(&self, owner: &Account, name: &str, members: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = id_of(&guild["id"]);
        if !members.is_empty() {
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
        }
        guild_id
    }

    async fn channels(&self, account: &Account, guild_id: Snowflake) -> Vec<Value> {
        let (status, listed) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed.as_array().expect("channels").clone()
    }

    async fn channel_of_kind(
        &self,
        account: &Account,
        guild_id: Snowflake,
        kind: &str,
    ) -> Snowflake {
        let listed = self.channels(account, guild_id).await;
        let found = listed
            .iter()
            .find(|channel| channel["kind"] == kind)
            .expect("default channel");
        id_of(&found["id"])
    }

    async fn channel(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        kind: &str,
        parent_id: Option<Snowflake>,
    ) -> Snowflake {
        let (status, created) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": kind, "parent_id": parent_id }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        assert_eq!(created["topic"], "");
        assert_eq!(created["slowmode_secs"], 0);
        assert_eq!(created["user_limit"], 0);
        id_of(&created["id"])
    }

    async fn role(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        permissions: Permissions,
        member: &Account,
    ) -> Snowflake {
        let (status, role) = self
            .post(
                &format!("/guilds/{guild_id}/roles"),
                owner,
                json!({ "name": name, "permissions": bits(permissions) }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{role}");
        let role_id = id_of(&role["id"]);
        let (status, assigned) = self
            .put(
                &format!("/guilds/{guild_id}/members/{}/roles/{role_id}", member.id),
                owner,
                json!({}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{assigned}");
        role_id
    }

    async fn say(
        &self,
        account: &Account,
        channel_id: Snowflake,
        content: &str,
    ) -> (StatusCode, Value, Option<String>) {
        self.send(
            Method::POST,
            &format!("/channels/{channel_id}/messages"),
            Some(&account.token),
            Some(json!({ "content": content })),
        )
        .await
    }

    async fn said(&self, account: &Account, channel_id: Snowflake, content: &str) -> Snowflake {
        let (status, message, _) = self.say(account, channel_id, content).await;
        assert_eq!(status, StatusCode::OK, "{content}: {message}");
        id_of(&message["id"])
    }

    async fn join_voice(
        &self,
        account: &Account,
        guild_id: Snowflake,
        channel_id: Snowflake,
    ) -> (StatusCode, Value) {
        self.post(
            "/voice/join",
            account,
            json!({ "guild_id": guild_id, "channel_id": channel_id }),
        )
        .await
    }

    async fn leave_voice(&self, account: &Account) {
        let (status, body) = self.post("/voice/leave", account, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn history_status(&self, account: &Account, channel_id: Snowflake) -> StatusCode {
        self.get(&format!("/channels/{channel_id}/messages"), account)
            .await
            .0
    }

    async fn slowmode_marks(&self, channel_id: Snowflake) -> i64 {
        let (marks,) = sqlx::query_as::<_, (i64,)>(
            "SELECT COUNT(*) FROM channel_slowmode WHERE channel_id = ?",
        )
        .bind(channel_id.as_u64() as i64)
        .fetch_one(&self.state.db.pool)
        .await
        .expect("slowmode marks");
        marks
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

#[tokio::test]
async fn slowmode_delays_members_and_spares_channel_and_message_managers() {
    let server = spawn_server("slowmode").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let guild_id = server
        .guild(&alice, "Mode lent", &[&bob, &carol, &dave, &erin])
        .await;
    let channel_id = server
        .channel(&alice, guild_id, "annonces", "text", None)
        .await;
    let voice_id = server.channel_of_kind(&alice, guild_id, "voice").await;
    let path = format!("/channels/{channel_id}");
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let (status, _) = server
        .patch(&path, &bob, json!({ "slowmode_secs": 5 }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for invalid in [
        json!({ "slowmode_secs": 21_601 }),
        json!({ "topic": "a".repeat(1_025) }),
        json!({ "user_limit": 3 }),
        json!({}),
    ] {
        let (status, body) = server.patch(&path, &alice, invalid.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}: {body}");
    }
    for invalid in [json!({ "slowmode_secs": 5 }), json!({ "topic": "vocal" })] {
        let (status, body) = server
            .patch(&format!("/channels/{voice_id}"), &alice, invalid.clone())
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}: {body}");
    }

    let (status, updated) = server
        .patch(
            &path,
            &alice,
            json!({ "topic": "  Annonces de la semaine  ", "slowmode_secs": 2 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["topic"], "Annonces de la semaine");
    assert_eq!(updated["slowmode_secs"], 2);
    assert_eq!(updated["user_limit"], 0);
    let redacted = next_dispatch(&mut bob_ws, "CHANNEL_UPDATE").await;
    assert_eq!(redacted["topic"], "", "{redacted}");
    assert_eq!(redacted["slowmode_secs"], 2);
    let announced = next_dispatch(&mut bob_ws, "CHANNEL_UPDATE").await;
    assert_eq!(announced["topic"], "Annonces de la semaine", "{announced}");
    let listed = server.channels(&bob, guild_id).await;
    let seen = listed
        .iter()
        .find(|channel| channel["id"] == json!(channel_id.to_string()))
        .expect("listed channel");
    assert_eq!(seen["topic"], "Annonces de la semaine");
    assert_eq!(seen["slowmode_secs"], 2);

    server.said(&bob, channel_id, "premier").await;
    let (status, refused, retry_after) = server.say(&bob, channel_id, "trop tôt").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{refused}");
    assert_eq!(refused["code"], SLOWMODE_CODE);
    let wait = refused["retry_after"].as_u64().expect("retry_after");
    assert!((1..=2).contains(&wait), "{refused}");
    assert_eq!(retry_after, Some(wait.to_string()));
    assert_eq!(server.slowmode_marks(channel_id).await, 1);

    server.said(&alice, channel_id, "propriétaire 1").await;
    server.said(&alice, channel_id, "propriétaire 2").await;
    server
        .role(
            &alice,
            guild_id,
            "Modération",
            Permissions::MANAGE_MESSAGES,
            &carol,
        )
        .await;
    server.said(&carol, channel_id, "modératrice 1").await;
    server.said(&carol, channel_id, "modératrice 2").await;
    server
        .role(
            &alice,
            guild_id,
            "Salons",
            Permissions::MANAGE_CHANNELS,
            &erin,
        )
        .await;
    server.said(&erin, channel_id, "gestionnaire 1").await;
    server.said(&erin, channel_id, "gestionnaire 2").await;
    assert_eq!(
        server.slowmode_marks(channel_id).await,
        1,
        "exempt members leave no mark"
    );

    let (status, rejected, _) = server
        .send(
            Method::POST,
            &format!("/channels/{channel_id}/messages"),
            Some(&dave.token),
            Some(json!({ "content": "fichier", "attachment_ids": [UNKNOWN_ID.to_string()] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{rejected}");
    server
        .said(&dave, channel_id, "le refus n’a rien consommé")
        .await;
    let (status, _, _) = server.say(&dave, channel_id, "trop tôt aussi").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    tokio::time::sleep(Duration::from_millis(2_100)).await;
    server.said(&bob, channel_id, "après le délai").await;
    let (status, _, _) = server.say(&bob, channel_id, "encore trop tôt").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    let (status, cleared) = server
        .patch(&path, &alice, json!({ "slowmode_secs": 0, "topic": "" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["topic"], "");
    server.said(&bob, channel_id, "mode lent levé 1").await;
    server.said(&bob, channel_id, "mode lent levé 2").await;
    server.cleanup().await;
}

#[tokio::test]
async fn a_full_voice_channel_refuses_newcomers_except_those_who_move_members() {
    let server = spawn_server("limit").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let guild_id = server
        .guild(&alice, "Limite vocale", &[&bob, &carol, &dave, &erin])
        .await;
    let voice_id = server.channel_of_kind(&alice, guild_id, "voice").await;
    let text_id = server.channel_of_kind(&alice, guild_id, "text").await;
    let path = format!("/channels/{voice_id}");

    let (status, body) = server
        .patch(&path, &alice, json!({ "user_limit": 100 }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = server
        .patch(
            &format!("/channels/{text_id}"),
            &alice,
            json!({ "user_limit": 2 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, limited) = server
        .patch(&path, &alice, json!({ "user_limit": 2 }))
        .await;
    assert_eq!(status, StatusCode::OK, "{limited}");
    assert_eq!(limited["user_limit"], 2);

    let (status, joined) = server.join_voice(&bob, guild_id, voice_id).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, joined) = server.join_voice(&carol, guild_id, voice_id).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, refused) = server.join_voice(&dave, guild_id, voice_id).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], VOICE_CHANNEL_FULL_CODE);
    assert!(server
        .state
        .voice
        .get(rcord_proto::ids::UserId::from_u64(dave.id.as_u64()))
        .is_none());

    let (status, rejoined) = server.join_voice(&bob, guild_id, voice_id).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a seated member rejoins: {rejoined}"
    );
    let (status, owner) = server.join_voice(&alice, guild_id, voice_id).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "administrators ignore the limit: {owner}"
    );
    server
        .role(&alice, guild_id, "Régie", Permissions::MOVE_MEMBERS, &erin)
        .await;
    let (status, mover) = server.join_voice(&erin, guild_id, voice_id).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "MOVE_MEMBERS ignores the limit: {mover}"
    );
    assert_eq!(
        server
            .state
            .voice
            .occupancy(rcord_proto::ids::ChannelId::from_u64(voice_id.as_u64())),
        4
    );

    server.leave_voice(&carol).await;
    let (status, refused) = server.join_voice(&dave, guild_id, voice_id).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    server.leave_voice(&alice).await;
    server.leave_voice(&erin).await;
    let (status, joined) = server.join_voice(&dave, guild_id, voice_id).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, refused) = server.join_voice(&carol, guild_id, voice_id).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let (status, unlimited) = server
        .patch(&path, &alice, json!({ "user_limit": 0 }))
        .await;
    assert_eq!(status, StatusCode::OK, "{unlimited}");
    let (status, joined) = server.join_voice(&carol, guild_id, voice_id).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    server.cleanup().await;
}

#[tokio::test]
async fn category_overwrites_are_inherited_and_a_sync_drops_the_channel_exceptions() {
    let server = spawn_server("category").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.guild(&alice, "Héritage", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let category = server
        .channel(&alice, guild_id, "Équipe", "category", None)
        .await;
    let plans = server
        .channel(&alice, guild_id, "plans", "text", Some(category))
        .await;
    let everyone = guild_id;
    let overwrite =
        |channel: Snowflake, target: Snowflake| format!("/channels/{channel}/overwrites/{target}");
    let permissions_of = |channel: Snowflake| format!("/channels/{channel}/permissions");
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    assert_eq!(server.history_status(&bob, plans).await, StatusCode::OK);
    let (status, topic) = server
        .patch(
            &format!("/channels/{plans}"),
            &alice,
            json!({ "topic": "Feuille de route" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{topic}");

    let (status, hidden) = server
        .put(
            &overwrite(category, everyone),
            &alice,
            json!({ "target_kind": "role", "deny": bits(Permissions::VIEW_CHANNEL) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    next_dispatch(&mut bob_ws, "CHANNEL_OVERWRITE_UPDATE").await;
    assert_eq!(
        server.history_status(&bob, plans).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(server.history_status(&bob, general).await, StatusCode::OK);
    let (status, granted) = server.get(&permissions_of(plans), &bob).await;
    assert_eq!(status, StatusCode::OK, "{granted}");
    assert_eq!(granted["permissions"], 0);
    assert_eq!(server.history_status(&alice, plans).await, StatusCode::OK);
    server.said(&alice, plans, "réservé à l’équipe").await;
    never_dispatched(&mut bob_ws, "MESSAGE_CREATE").await;
    let (status, states) = server.get("/read-states", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(state_of(&states, plans).is_none(), "{states}");
    assert!(state_of(&states, general).is_some(), "{states}");
    let listed = server.channels(&bob, guild_id).await;
    let masked = listed
        .iter()
        .find(|channel| channel["id"] == json!(plans.to_string()))
        .expect("listed channel");
    assert_eq!(
        masked["topic"], "",
        "a hidden channel keeps its topic private"
    );
    let listed = server.channels(&alice, guild_id).await;
    let clear = listed
        .iter()
        .find(|channel| channel["id"] == json!(plans.to_string()))
        .expect("listed channel");
    assert_eq!(clear["topic"], "Feuille de route");
    let (_, ready) = connect_as(&server, &bob).await;
    let snapshot = ready["channels"]
        .as_array()
        .expect("ready channels")
        .iter()
        .find(|channel| channel["id"] == json!(plans.to_string()))
        .expect("channel in READY")
        .clone();
    assert_eq!(snapshot["topic"], "");

    let (status, reopened) = server
        .put(
            &overwrite(plans, everyone),
            &alice,
            json!({ "target_kind": "role", "allow": bits(Permissions::VIEW_CHANNEL) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reopened}");
    assert_eq!(server.history_status(&bob, plans).await, StatusCode::OK);
    server.said(&alice, plans, "ouvert à tous").await;
    let delivered = next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    assert_eq!(delivered["content"], "ouvert à tous");

    let (status, banned) = server
        .put(
            &overwrite(category, bob.id),
            &alice,
            json!({ "target_kind": "member", "deny": bits(Permissions::VIEW_CHANNEL) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{banned}");
    assert_eq!(
        server.history_status(&bob, plans).await,
        StatusCode::FORBIDDEN,
        "a member refused by the category stays refused"
    );
    assert_eq!(
        server.delete(&overwrite(category, bob.id), &alice).await,
        StatusCode::OK
    );
    assert_eq!(server.history_status(&bob, plans).await, StatusCode::OK);

    let sync = format!("/channels/{plans}/sync-permissions");
    let (status, _) = server.post(&sync, &bob, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = server
        .post(
            &format!("/channels/{general}/sync-permissions"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = server
        .post(
            &format!("/channels/{UNKNOWN_ID}/sync-permissions"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, inherited) = server.post(&sync, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{inherited}");
    let inherited = inherited.as_array().expect("inherited overwrites");
    assert_eq!(inherited.len(), 1, "{inherited:?}");
    assert_eq!(inherited[0]["channel_id"], json!(category.to_string()));
    assert_eq!(inherited[0]["deny"], bits(Permissions::VIEW_CHANNEL));
    let synced = next_dispatch(&mut bob_ws, "CHANNEL_PERMISSIONS_SYNC").await;
    assert_eq!(synced["channel_id"], json!(plans.to_string()));
    assert_eq!(synced["guild_id"], json!(guild_id.to_string()));
    let (status, own) = server
        .get(&format!("/channels/{plans}/overwrites"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(own, json!([]));
    assert_eq!(
        server.history_status(&bob, plans).await,
        StatusCode::FORBIDDEN
    );
    let (status, again) = server.post(&sync, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    never_dispatched(&mut bob_ws, "CHANNEL_PERMISSIONS_SYNC").await;

    let (status, moved) = server
        .patch(
            &format!("/channels/{plans}"),
            &alice,
            json!({ "parent_id": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    let detached = next_dispatch(&mut bob_ws, "CHANNEL_PERMISSIONS_SYNC").await;
    assert_eq!(detached["channel_id"], json!(plans.to_string()));
    assert_eq!(server.history_status(&bob, plans).await, StatusCode::OK);
    server.said(&alice, plans, "sorti de la catégorie").await;
    let delivered = next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    assert_eq!(delivered["content"], "sorti de la catégorie");
    let (status, placed) = server
        .patch(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!([{ "id": plans, "position": 0, "parent_id": category }]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{placed}");
    next_dispatch(&mut bob_ws, "CHANNEL_PERMISSIONS_SYNC").await;
    assert_eq!(
        server.history_status(&bob, plans).await,
        StatusCode::FORBIDDEN
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_guild_ack_marks_every_visible_channel_read_in_one_request() {
    let server = spawn_server("ack").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.guild(&alice, "Lecture", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let news = server
        .channel(&alice, guild_id, "nouvelles", "text", None)
        .await;
    let quiet = server
        .channel(&alice, guild_id, "calme", "text", None)
        .await;
    let staff = server
        .channel(&alice, guild_id, "équipe", "text", None)
        .await;
    let (status, hidden) = server
        .put(
            &format!("/channels/{staff}/overwrites/{guild_id}"),
            &alice,
            json!({ "target_kind": "role", "deny": bits(Permissions::VIEW_CHANNEL) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    let ack = format!("/guilds/{guild_id}/ack");

    let mention = format!("bonjour <@{}>", bob.id);
    server.said(&alice, general, &mention).await;
    let last_general = server.said(&alice, general, "second message").await;
    let last_news = server.said(&alice, news, "une nouvelle").await;
    let last_staff = server.said(&alice, staff, "entre nous").await;

    let (status, before) = server.get("/read-states", &bob).await;
    assert_eq!(status, StatusCode::OK);
    let unread = state_of(&before, general).expect("general state");
    assert_eq!(unread["mention_count"], 1, "{unread}");
    assert_ne!(unread["last_read_message_id"], unread["last_message_id"]);
    assert!(state_of(&before, staff).is_none());

    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (status, _) = server.post(&ack, &carol, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "non-members cannot ack");
    let (status, _) = server
        .post(&format!("/guilds/{UNKNOWN_ID}/ack"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, acked) = server.post(&ack, &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{acked}");
    assert_eq!(acked["guild_id"], json!(guild_id.to_string()));
    let states = &acked["read_states"];
    let lobby = server.channel_of_kind(&alice, guild_id, "voice").await;
    assert_eq!(states.as_array().expect("states").len(), 4, "{states}");
    assert!(
        state_of(states, lobby).is_some(),
        "voice channels keep the read state of their text chat"
    );
    for (channel_id, last) in [(general, last_general), (news, last_news)] {
        let read = state_of(states, channel_id).expect("acknowledged channel");
        assert_eq!(
            read["last_read_message_id"],
            json!(last.to_string()),
            "{read}"
        );
        assert_eq!(read["last_message_id"], json!(last.to_string()));
        assert_eq!(read["mention_count"], 0);
    }
    assert!(state_of(states, quiet).is_some());
    assert!(
        state_of(states, staff).is_none(),
        "hidden channels are left out"
    );

    let mut announced = Vec::new();
    for _ in 0..2 {
        let event = next_dispatch(&mut bob_ws, "MESSAGE_ACK").await;
        assert_eq!(event["mention_count"], 0);
        announced.push(id_of(&event["channel_id"]));
    }
    announced.sort_unstable();
    let mut expected = vec![general, news];
    expected.sort_unstable();
    assert_eq!(announced, expected);

    let (status, after) = server.get("/read-states", &bob).await;
    assert_eq!(status, StatusCode::OK);
    for channel_id in [general, news] {
        let read = state_of(&after, channel_id).expect("state");
        assert_eq!(
            read["last_read_message_id"], read["last_message_id"],
            "{read}"
        );
    }
    let (status, again) = server.post(&ack, &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    never_dispatched(&mut bob_ws, "MESSAGE_ACK").await;

    assert_eq!(
        server
            .delete(&format!("/channels/{staff}/overwrites/{guild_id}"), &alice)
            .await,
        StatusCode::OK
    );
    let (status, revealed) = server.get("/read-states", &bob).await;
    assert_eq!(status, StatusCode::OK);
    let untouched = state_of(&revealed, staff).expect("revealed channel");
    assert_eq!(untouched["last_message_id"], json!(last_staff.to_string()));
    assert_ne!(
        untouched["last_read_message_id"], untouched["last_message_id"],
        "the hidden channel was not acknowledged: {untouched}"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn message_links_open_the_interface_and_never_shadow_the_api() {
    let interface = scratch("interface");
    std::fs::create_dir_all(&interface).expect("interface directory");
    std::fs::write(interface.join("index.html"), PAGE).expect("index");
    let server = spawn("links", Some(interface.clone())).await;
    for path in [
        "/channels/117755741993484288/117755742022844416/117755742500000000",
        "/channels/@me/117755742022844416/117755742500000000",
        "/channels/117755741993484288/117755742022844416",
    ] {
        let response = server
            .client
            .get(format!("{}{path}", server.http))
            .send()
            .await
            .expect("page request");
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let kind = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        assert!(kind.starts_with("text/html"), "{path}: {kind}");
        let page = response.text().await.expect("page body");
        assert!(page.contains(MOUNT_POINT), "{path}: {page}");
        assert!(page.contains("rcord-api"), "{path}: {page}");
    }
    let response = server
        .client
        .get(format!("{}/api/v1/channels/1/2/3", server.http))
        .send()
        .await
        .expect("api request");
    assert_ne!(response.status(), StatusCode::OK);
    let body = response.text().await.expect("api body");
    assert!(
        !body.contains(MOUNT_POINT),
        "an API path is never answered by the interface"
    );
    server.cleanup().await;
    let _ = std::fs::remove_dir_all(&interface);
}
