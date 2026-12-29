use crate::common::{connect_async, GatewaySocket};
use crate::e2e_j59b_ratchet_devices as ratchet;
use axum::extract::{Path as RoutePath, State as RouteState};
use rcord_db::Db;
use rcord_proto::e2ee::encode_base64url;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::Config;
use rcord_server::maintenance;
use rcord_server::push::{public_point, random_secret};
use rcord_server::state::AppState;
use rcord_server::storage::unfurl::{Network, Outbound};
use rcord_voice::engine::Engine;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, UdpSocket};
use tokio_tungstenite::tungstenite::Message;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(900);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const PASSWORD: &str = "j63a ignorer et demandes";
const VOICE_SECRET: &str = "0123456789abcdef0123456789abcdef";
const RING: Duration = Duration::from_millis(800);
const LIMIT_CODE: i64 = 40160;
const WAITING_CODE: i64 = 40161;

type Pushed = Arc<Mutex<Vec<String>>>;

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    state: AppState,
    pushed: Pushed,
}

struct Account {
    authorization: String,
    identify: String,
    id: Snowflake,
}

struct Room {
    guild: Snowflake,
    general: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j63a-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn config_in(root: &Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "chat.example.test".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: VOICE_SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: rcord_server::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: rcord_server::config::DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn push_service(
    RouteState(pushed): RouteState<Pushed>,
    RoutePath(id): RoutePath<String>,
) -> axum::http::StatusCode {
    pushed.lock().expect("pushed").push(id);
    axum::http::StatusCode::CREATED
}

async fn spawn_push_service() -> (Pushed, SocketAddr) {
    let pushed = Pushed::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("push port");
    let address = listener.local_addr().expect("push address");
    let app = axum::Router::new()
        .route("/push/{id}", axum::routing::post(push_service))
        .with_state(Arc::clone(&pushed));
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (pushed, address)
}

async fn spawn_sfu() -> SocketAddr {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let control = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("control socket");
    let address = control.local_addr().expect("control address");
    tokio::spawn(rcord_voice::sfu::serve(
        media,
        control,
        Engine::new(VOICE_SECRET, candidate),
        VOICE_SECRET.to_owned(),
    ));
    address
}

async fn spawn_server(label: &str) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let mut config = config_in(&files);
    config.voice_control_addr = Some(spawn_sfu().await.to_string());
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let (pushed, address) = spawn_push_service().await;
    let mut state = AppState::new(db, config);
    state.call_ring_timeout = RING;
    state.outbound = Arc::new(Outbound::new(Network::pinned([(
        "push.example.test",
        address,
    )])));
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
        pushed,
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

fn public_jwk(seed: u8) -> Value {
    json!({
        "kty": "EC",
        "crv": "P-256",
        "x": encode_base64url(&[seed; 32]),
        "y": encode_base64url(&[seed + 1; 32]),
    })
}

impl TestServer {
    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http))
            .header("authorization", &account.authorization);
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

    async fn ok(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> Value {
        let (status, answer) = self.call(method, path, account, body).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    async fn get(&self, path: &str, account: &Account) -> Value {
        self.ok(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::POST, path, account, Some(body)).await
    }

    async fn put(&self, path: &str, account: &Account) -> Value {
        self.ok(Method::PUT, path, account, Some(json!({}))).await
    }

    async fn delete(&self, path: &str, account: &Account) -> Value {
        self.ok(Method::DELETE, path, account, None).await
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/register", self.http))
            .json(&json!({ "username": username, "password": PASSWORD }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            identify: token,
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn robot(&self, owner: &Account, guild: Snowflake) -> Account {
        let created = self
            .post(
                "/applications",
                owner,
                json!({ "name": "Facteur", "description": "Robot communautaire" }),
            )
            .await;
        let application = id_of(&created["application"]["id"]);
        self.post(
            &format!("/applications/{application}/install"),
            owner,
            json!({ "guild_id": guild, "permissions": 3 }),
        )
        .await;
        let token = created["token"].as_str().expect("bot token").to_string();
        Account {
            authorization: format!("Bot {token}"),
            identify: format!("Bot {token}"),
            id: id_of(&created["application"]["bot"]["id"]),
        }
    }

    async fn befriend(&self, left: &Account, right: &Account) {
        self.post("/friends", left, json!({ "user_id": right.id }))
            .await;
        self.put(&format!("/friends/{}", left.id), right).await;
    }

    async fn room(&self, owner: &Account, members: &[&Account]) -> Room {
        let guild = self
            .post("/guilds", owner, json!({ "name": "Atelier" }))
            .await;
        let guild = id_of(&guild["id"]);
        let invite = self
            .post(&format!("/guilds/{guild}/invites"), owner, json!({}))
            .await;
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            self.post(&format!("/invites/{code}"), member, json!({}))
                .await;
        }
        let general = self
            .get(&format!("/guilds/{guild}/channels"), owner)
            .await
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .map(|channel| id_of(&channel["id"]))
            .expect("text channel");
        Room { guild, general }
    }

    async fn direct(&self, opener: &Account, target: &Account) -> Snowflake {
        let channel = self
            .post("/dms", opener, json!({ "recipient_ids": [target.id] }))
            .await;
        id_of(&channel["id"])
    }

    async fn write(
        &self,
        author: &Account,
        dm_id: Snowflake,
        content: &str,
    ) -> (StatusCode, Value) {
        self.call(
            Method::POST,
            &format!("/dms/{dm_id}/messages"),
            author,
            Some(json!({ "content": content })),
        )
        .await
    }

    async fn tell(&self, author: &Account, dm_id: Snowflake, content: &str) -> Snowflake {
        let (status, message) = self.write(author, dm_id, content).await;
        assert_eq!(status, StatusCode::OK, "{message}");
        id_of(&message["id"])
    }

    async fn say(&self, author: &Account, channel: Snowflake, content: &str) -> Snowflake {
        let message = self
            .post(
                &format!("/channels/{channel}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        id_of(&message["id"])
    }

    async fn privacy(&self, account: &Account, mode: &str) {
        let saved = self
            .ok(
                Method::PATCH,
                "/users/@me/settings",
                account,
                Some(json!({ "ui": { "dm_privacy": mode } })),
            )
            .await;
        assert_eq!(saved["ui"]["dm_privacy"], mode);
    }

    async fn requests(&self, account: &Account) -> Vec<(Snowflake, u64)> {
        self.get("/users/@me/message-requests", account)
            .await
            .as_array()
            .expect("requests")
            .iter()
            .map(|request| {
                (
                    id_of(&request["dm_id"]),
                    request["message_count"].as_u64().expect("count"),
                )
            })
            .collect()
    }

    async fn conversations(&self, account: &Account) -> Vec<Snowflake> {
        self.get("/dms", account)
            .await
            .as_array()
            .expect("conversations")
            .iter()
            .filter(|channel| channel["saved_notes"] != true && channel["is_system_dm"] != true)
            .map(|channel| id_of(&channel["id"]))
            .collect()
    }

    async fn state_of(&self, account: &Account, channel: Snowflake) -> Option<Value> {
        let wanted = json!(channel);
        self.get("/read-states", account)
            .await
            .as_array()
            .expect("read states")
            .iter()
            .find(|state| state["channel_id"] == wanted)
            .cloned()
    }

    async fn subscribe(&self, account: &Account, name: &str) {
        let keys = json!({
            "p256dh": encode_base64url(&public_point(&random_secret())),
            "auth": encode_base64url(&[7u8; 16]),
        });
        self.post(
            "/push/subscribe",
            account,
            json!({ "endpoint": format!("https://push.example.test/push/{name}"), "keys": keys }),
        )
        .await;
    }

    fn pushes(&self) -> usize {
        self.pushed.lock().expect("pushed").len()
    }

    async fn pushes_reach(&self, count: usize) {
        for _ in 0..100 {
            if self.pushes() >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{} push instead of {count}", self.pushes());
    }

    async fn answers_no_call(&self, holder: &Account, dm_id: Snowflake) {
        for (path, body) in [
            ("/voice/join".to_string(), json!({ "dm_id": dm_id })),
            (format!("/dms/{dm_id}/call/ring"), json!({})),
            (format!("/dms/{dm_id}/call/decline"), json!({})),
        ] {
            let (status, refused) = self.call(Method::POST, &path, holder, Some(body)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {refused}");
            assert_eq!(refused["code"], WAITING_CODE, "{path}");
        }
    }

    async fn take_seat(&self, account: &Account, guild: Snowflake, channel: Snowflake) {
        self.post(
            "/voice/join",
            account,
            json!({ "guild_id": guild, "channel_id": channel }),
        )
        .await;
    }

    async fn rows(&self) -> BTreeMap<String, i64> {
        let pool = &self.state.db.pool;
        let tables: Vec<(String,)> =
            sqlx::query_as("SELECT name FROM sqlite_master WHERE type = 'table'")
                .fetch_all(pool)
                .await
                .expect("the tables");
        let mut counted = BTreeMap::new();
        for (table,) in tables {
            let (count,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM \"{table}\""))
                .fetch_one(pool)
                .await
                .expect("a count");
            counted.insert(table, count);
        }
        counted
    }

    async fn connect(&self, account: &Account) -> (GatewaySocket, Value) {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.identify } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        let ready = dispatched(&mut socket, "READY").await;
        (socket, ready)
    }

    async fn cleanup(self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

async fn dispatched(socket: &mut GatewaySocket, event: &str) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .unwrap_or_else(|_| panic!("{event} before timeout"))
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            if frame["op"] == OP_DISPATCH && frame["t"] == event {
                return frame["d"].clone();
            }
        }
    }
}

async fn heard(socket: &mut GatewaySocket) -> Vec<(String, Value)> {
    let deadline = tokio::time::Instant::now() + QUIET;
    let mut frames = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return frames;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return frames,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH {
                    frames.push((
                        frame["t"].as_str().unwrap_or_default().to_string(),
                        frame["d"].clone(),
                    ));
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => panic!("the gateway closed"),
        }
    }
}

fn names(frames: &[(String, Value)]) -> Vec<&str> {
    frames.iter().map(|(name, _)| name.as_str()).collect()
}

fn blurred(value: &Value, known: &HashMap<String, &'static str>) -> Value {
    match value {
        Value::String(raw) => match known.get(raw) {
            Some(name) => json!(format!("<{name}>")),
            None if raw.contains("/uploads/") || raw.contains("/attachments/") => json!("<file>"),
            None if raw.len() >= 12 && raw.bytes().all(|byte| byte.is_ascii_digit()) => {
                json!("<id>")
            }
            None => value.clone(),
        },
        Value::Number(raw) if raw.as_i64().is_some_and(|number| number > 1_000_000_000) => {
            json!("<time>")
        }
        Value::Array(items) => items.iter().map(|item| blurred(item, known)).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, item)| {
                (
                    known
                        .get(key)
                        .map_or_else(|| key.clone(), |name| format!("<{name}>")),
                    blurred(item, known),
                )
            })
            .collect(),
        other => other.clone(),
    }
}

#[tokio::test]
async fn an_ignored_member_is_silenced_for_one_person_and_never_learns_it() {
    let server = spawn_server("ignore").await;
    let alice = server.register("alice_j63a_ign").await;
    let bob = server.register("bob_j63a_ign").await;
    let carol = server.register("carol_j63a_ign").await;
    let room = server.room(&carol, &[&alice, &bob]).await;
    server.befriend(&bob, &alice).await;
    let dm_id = server.direct(&bob, &alice).await;
    let target = server
        .say(&carol, room.general, "On se voit demain ?")
        .await;
    server.subscribe(&alice, "alice").await;

    let ignores = format!("/users/@me/ignores/{}", bob.id);
    let (status, _) = server
        .call(
            Method::PUT,
            &format!("/users/@me/ignores/{}", alice.id),
            &alice,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .call(Method::PUT, "/users/@me/ignores/77", &alice, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (mut phone, ready) = server.connect(&alice).await;
    assert!(ready.get("ignored_user_ids").is_none());
    let (mut watcher, _) = server.connect(&bob).await;
    assert_eq!(
        server.put(&ignores, &alice).await,
        json!([bob.id]),
        "the answer is the whole list"
    );
    let update = dispatched(&mut phone, "USER_IGNORES_UPDATE").await;
    assert_eq!(update["ignored_user_ids"], json!([bob.id]));
    drop(phone);
    let told = heard(&mut watcher).await;
    assert!(
        names(&told).iter().all(|name| *name == "PRESENCE_UPDATE"),
        "Bob only sees Alice come and go: {told:?}"
    );

    let (mut laptop, ready) = server.connect(&alice).await;
    assert_eq!(ready["ignored_user_ids"], json!([bob.id]));
    server
        .ok(
            Method::PUT,
            "/users/@me/status",
            &bob,
            Some(json!({
                "activities": [{ "kind": "playing", "name": "Hades" }],
                "activities_in_guilds": true
            })),
        )
        .await;
    let mention = format!("<@{}> regarde", alice.id);
    let said = server.say(&bob, room.general, &mention).await;
    server.tell(&bob, dm_id, "coucou").await;
    server
        .post(
            &format!("/channels/{}/typing", room.general),
            &bob,
            json!({}),
        )
        .await;
    server
        .post(&format!("/dms/{dm_id}/typing"), &bob, json!({}))
        .await;
    let reaction = format!(
        "/channels/{}/messages/{target}/reactions/%F0%9F%91%8D",
        room.general
    );
    server.put(&reaction, &bob).await;
    server.put(&reaction, &carol).await;
    let frames = heard(&mut laptop).await;
    let seen = names(&frames);
    assert!(seen.contains(&"MESSAGE_CREATE") && seen.contains(&"DM_MESSAGE_CREATE"));
    assert!(!seen.contains(&"TYPING_START"), "{seen:?}");
    assert_eq!(
        seen.iter().filter(|name| **name == "REACTION_ADD").count(),
        1,
        "only Carol's reaction arrives"
    );
    for (name, data) in &frames {
        if name == "PRESENCE_UPDATE" {
            assert!(data.get("activities").is_none(), "{data}");
        }
    }
    let state = server
        .state_of(&alice, room.general)
        .await
        .expect("channel state");
    assert_eq!(state["mention_count"], 0);
    assert_ne!(state["last_message_id"], json!(said));
    let direct = server.state_of(&alice, dm_id).await.expect("dm state");
    assert_eq!(direct["unread_count"], 0);
    let inbox = server.get("/users/@me/inbox/unread", &alice).await;
    assert!(!inbox.to_string().contains("coucou"), "{inbox}");
    let profile = server.get(&format!("/users/{}", bob.id), &alice).await;
    assert!(!profile["presence"].to_string().contains("Hades"));
    let playing = format!("/guilds/{}/members/{}/activities", room.guild, bob.id);
    assert_eq!(server.get(&playing, &alice).await["activities"], json!([]));
    assert_eq!(
        server.get(&playing, &carol).await["activities"][0]["name"],
        "Hades"
    );
    let counted = |history: Value| {
        history
            .as_array()
            .expect("history")
            .iter()
            .find(|message| message["id"] == json!(target))
            .expect("message")["reactions"][0]["count"]
            .clone()
    };
    let history = format!("/channels/{}/messages", room.general);
    assert_eq!(counted(server.get(&history, &alice).await), 1);
    assert_eq!(counted(server.get(&history, &carol).await), 2);
    drop(laptop);
    tokio::time::sleep(Duration::from_millis(300)).await;
    server.say(&bob, room.general, &mention).await;
    server.tell(&bob, dm_id, "toujours là ?").await;
    server.say(&carol, room.general, &mention).await;
    server.pushes_reach(1).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(server.pushes(), 1, "only Carol rings");

    let export = server.get("/users/@me/export", &alice).await;
    assert_eq!(export["ignored_users"][0]["username"], "bob_j63a_ign");
    let export = server.get("/users/@me/export", &bob).await;
    assert!(!export.to_string().contains("ignored"), "{export}");

    assert_eq!(server.delete(&ignores, &alice).await, json!([]));
    let state = server
        .state_of(&alice, room.general)
        .await
        .expect("channel state");
    assert_eq!(state["mention_count"], 3);
    let direct = server.state_of(&alice, dm_id).await.expect("dm state");
    assert_eq!(direct["unread_count"], 2);
    server.tell(&bob, dm_id, "de retour").await;
    server.pushes_reach(2).await;
    server.cleanup().await;
}

struct Stage {
    server: TestServer,
    alice: Account,
    bob: Account,
    carol: Account,
    room: Room,
    known: HashMap<String, &'static str>,
}

async fn stage(label: &str) -> Stage {
    let server = spawn_server(label).await;
    let alice = server.register("alice_j63a_same").await;
    let bob = server.register("bob_j63a_same").await;
    let carol = server.register("carol_j63a_same").await;
    let room = server.room(&carol, &[&alice, &bob]).await;
    let known = HashMap::from([
        (alice.id.to_string(), "alice"),
        (bob.id.to_string(), "bob"),
        (carol.id.to_string(), "carol"),
        (room.guild.to_string(), "guild"),
        (room.general.to_string(), "general"),
    ]);
    Stage {
        server,
        alice,
        bob,
        carol,
        room,
        known,
    }
}

async fn observed(stage: Stage, dm_id: Snowflake, target: Snowflake) -> Vec<String> {
    let Stage {
        server,
        alice,
        bob,
        carol,
        room,
        mut known,
    } = stage;
    known.insert(dm_id.to_string(), "dm");
    known.insert(target.to_string(), "target");
    let (mut bob_socket, _) = server.connect(&bob).await;
    let (mut carol_socket, _) = server.connect(&carol).await;
    heard(&mut bob_socket).await;
    heard(&mut carol_socket).await;
    let mut log = Vec::new();
    let mention = json!({ "content": format!("<@{}> tu es là ?", alice.id) });
    let text = json!({ "content": "Bonjour" });
    let thumb = "%F0%9F%91%8D";
    let calls = [
        (Method::GET, format!("/users/{}", alice.id), None),
        (Method::GET, "/friends".to_string(), None),
        (
            Method::POST,
            format!("/channels/{}/messages", room.general),
            Some(mention),
        ),
        (
            Method::POST,
            format!("/channels/{}/typing", room.general),
            None,
        ),
        (
            Method::PUT,
            format!(
                "/channels/{}/messages/{target}/reactions/{thumb}",
                room.general
            ),
            None,
        ),
        (
            Method::GET,
            format!(
                "/channels/{}/messages/{target}/reactions/{thumb}",
                room.general
            ),
            None,
        ),
        (Method::POST, format!("/dms/{dm_id}/typing"), None),
        (
            Method::POST,
            format!("/dms/{dm_id}/messages"),
            Some(text.clone()),
        ),
        (
            Method::POST,
            format!("/dms/{dm_id}/messages"),
            Some(text.clone()),
        ),
        (
            Method::POST,
            format!("/dms/{dm_id}/messages"),
            Some(text.clone()),
        ),
        (Method::POST, format!("/dms/{dm_id}/messages"), Some(text)),
        (
            Method::POST,
            "/dms".to_string(),
            Some(json!({ "recipient_ids": [alice.id] })),
        ),
        (
            Method::POST,
            "/dms".to_string(),
            Some(json!({ "recipient_ids": [alice.id, carol.id] })),
        ),
        (
            Method::POST,
            "/friends".to_string(),
            Some(json!({ "user_id": alice.id })),
        ),
        (Method::GET, format!("/dms/{dm_id}"), None),
        (Method::GET, format!("/dms/{dm_id}/messages"), None),
        (Method::GET, "/dms".to_string(), None),
        (Method::GET, "/read-states".to_string(), None),
        (Method::GET, "/users/@me/inbox/unread".to_string(), None),
        (Method::GET, "/dms/search?q=Bonjour".to_string(), None),
        (Method::GET, "/users/@me/message-requests".to_string(), None),
        (Method::GET, "/users/@me/ignores".to_string(), None),
        (Method::GET, format!("/users/{}/mutuals", alice.id), None),
        (Method::GET, format!("/guilds/{}/members", room.guild), None),
        (Method::GET, "/users/@me/settings".to_string(), None),
    ];
    for (who, account) in [("bob", &bob), ("carol", &carol)] {
        for (method, path, body) in &calls {
            if who == "carol" && path.starts_with("/dms/") && path.contains(&dm_id.to_string()) {
                continue;
            }
            let (status, answer) = server
                .call(method.clone(), path, account, body.clone())
                .await;
            log.push(format!(
                "{who} {method} {path} {status} {}",
                blurred(&answer, &known)
            ));
        }
    }
    for (who, socket) in [("bob", &mut bob_socket), ("carol", &mut carol_socket)] {
        for (name, data) in heard(socket).await {
            log.push(format!("{who} hears {name} {}", blurred(&data, &known)));
        }
    }
    for entry in &mut log {
        for (id, name) in &known {
            *entry = entry.replace(id.as_str(), name);
        }
    }
    server.cleanup().await;
    log
}

fn assert_same(left: &[String], right: &[String]) {
    assert!(left.len() > 50, "{} observations only", left.len());
    for (one, other) in left.iter().zip(right) {
        assert_eq!(one, other);
    }
    assert_eq!(left.len(), right.len());
}

#[tokio::test]
async fn a_sender_and_an_accomplice_see_the_same_thing_with_or_without_an_ignore() {
    let mut seen = Vec::new();
    for ignoring in [false, true] {
        let stage = stage("ignore-twin").await;
        stage.server.befriend(&stage.bob, &stage.alice).await;
        let dm_id = stage.server.direct(&stage.bob, &stage.alice).await;
        let target = stage
            .server
            .say(&stage.alice, stage.room.general, "Bonjour à tous")
            .await;
        let (socket, _) = stage.server.connect(&stage.alice).await;
        if ignoring {
            for member in [&stage.bob, &stage.carol] {
                stage
                    .server
                    .put(&format!("/users/@me/ignores/{}", member.id), &stage.alice)
                    .await;
            }
        }
        seen.push(observed(stage, dm_id, target).await);
        drop(socket);
    }
    assert_same(&seen[0], &seen[1]);
}

#[tokio::test]
async fn a_sender_and_an_accomplice_see_the_same_thing_whether_a_request_waits_or_was_dismissed() {
    let mut seen = Vec::new();
    for dismissed in [false, true] {
        let stage = stage("request-twin").await;
        let dm_id = stage.server.direct(&stage.bob, &stage.alice).await;
        stage.server.tell(&stage.bob, dm_id, "Un essai").await;
        let target = stage
            .server
            .say(&stage.alice, stage.room.general, "Bonjour à tous")
            .await;
        let (socket, _) = stage.server.connect(&stage.alice).await;
        if dismissed {
            stage
                .server
                .delete(
                    &format!("/users/@me/message-requests/{dm_id}"),
                    &stage.alice,
                )
                .await;
        }
        let answers = observed(stage, dm_id, target).await;
        assert!(answers
            .iter()
            .any(|entry| entry.contains("403") && entry.contains("40160")));
        seen.push(answers);
        drop(socket);
    }
    assert_same(&seen[0], &seen[1]);
}

async fn until_the_call_ends(socket: &mut GatewaySocket) -> Vec<(String, Value)> {
    let mut frames = Vec::new();
    while !names(&frames).contains(&"CALL_ENDED") {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("the call ends")
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            let name = frame["t"].as_str().unwrap_or_default().to_string();
            if name.starts_with("CALL_") {
                frames.push((name, frame["d"].clone()));
            }
        }
    }
    frames
}

#[tokio::test]
async fn an_unanswered_call_looks_the_same_to_the_caller_whatever_the_recipient_chose() {
    let mut seen = Vec::new();
    for choice in ["none", "ignored", "waiting", "dismissed"] {
        let stage = stage(choice).await;
        let Stage {
            server, alice, bob, ..
        } = &stage;
        if matches!(choice, "none" | "ignored") {
            server.befriend(bob, alice).await;
        }
        let dm_id = server.direct(bob, alice).await;
        server.tell(bob, dm_id, "Je peux appeler ?").await;
        match choice {
            "ignored" => {
                server
                    .put(&format!("/users/@me/ignores/{}", bob.id), alice)
                    .await;
            }
            "dismissed" => {
                server
                    .delete(&format!("/users/@me/message-requests/{dm_id}"), alice)
                    .await;
            }
            _ => {}
        }
        let (mut called, _) = server.connect(alice).await;
        let (mut calling, _) = server.connect(bob).await;
        let (status, joined) = server
            .call(
                Method::POST,
                "/voice/join",
                bob,
                Some(json!({ "dm_id": dm_id })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        if matches!(choice, "waiting" | "dismissed") {
            server.answers_no_call(alice, dm_id).await;
        }
        let mut known = stage.known.clone();
        known.insert(dm_id.to_string(), "dm");
        let mut fields: Vec<String> = joined
            .as_object()
            .expect("voice seat")
            .keys()
            .cloned()
            .collect();
        fields.sort();
        let mut log = vec![fields.join(" ")];
        for (name, data) in until_the_call_ends(&mut calling).await {
            log.push(format!("{name} {}", blurred(&data, &known)));
        }
        let frames = heard(&mut called).await;
        let rings = names(&frames).contains(&"CALL_RINGING");
        assert_eq!(rings, choice == "none", "{choice}: {frames:?}");
        if matches!(choice, "waiting" | "dismissed") {
            assert!(
                frames
                    .iter()
                    .all(|(_, data)| !data.to_string().contains(&dm_id.to_string())),
                "{choice}: {frames:?}"
            );
        }
        stage.server.cleanup().await;
        seen.push(log);
    }
    assert!(seen[0].iter().any(|entry| entry.contains("unanswered")));
    for other in &seen[1..] {
        assert_eq!(&seen[0], other);
    }
}

#[tokio::test]
async fn a_reviewer_rings_the_phone_only_in_a_conversation_already_open() {
    let server = spawn_server("reviewer").await;
    let bob = server.register("bob_lot5_reviewer").await;
    let alice = server.register("alice_lot5_reviewer").await;
    let carol = server.register("carol_lot5_reviewer").await;
    let guild = server.room(&bob, &[]).await.guild;
    server.room(&bob, &[&alice]).await;
    server.subscribe(&alice, "alice").await;
    server.subscribe(&carol, "carol").await;
    server
        .call(
            Method::PUT,
            &format!("/guilds/{guild}/admission"),
            &bob,
            Some(json!({ "applications": true, "questions": [] })),
        )
        .await;
    let invite = server
        .post(&format!("/guilds/{guild}/invites"), &bob, json!({}))
        .await;
    let code = invite["code"].as_str().expect("code").to_string();
    let mut applications = Vec::new();
    for candidate in [&alice, &carol] {
        let sent = server
            .post(
                &format!("/invites/{code}/application"),
                candidate,
                json!({ "answers": [] }),
            )
            .await;
        applications.push(id_of(&sent["id"]));
    }
    let dm_id = server.direct(&bob, &alice).await;
    server.tell(&bob, dm_id, "Bonjour Alice").await;
    server
        .put(&format!("/users/@me/message-requests/{dm_id}"), &alice)
        .await;
    let before = server.pushes();
    for id in &applications {
        server
            .post(
                &format!("/guilds/{guild}/member-applications/{id}/contact"),
                &bob,
                json!({ "content": "Pouvez-vous préciser vos soirs ?" }),
            )
            .await;
    }
    server.pushes_reach(before + 1).await;
    tokio::time::sleep(QUIET).await;
    let rung = server.pushed.lock().expect("pushed")[before..].to_vec();
    assert_eq!(rung, ["alice"], "a held request stays silent");
    server.cleanup().await;
}

#[tokio::test]
async fn a_request_waits_in_silence_until_it_is_accepted() {
    let server = spawn_server("request").await;
    let alice = server.register("alice_j63a_req").await;
    let bob = server.register("bob_j63a_req").await;
    let dave = server.register("dave_j63a_req").await;
    let room = server.room(&dave, &[&alice, &bob]).await;
    server.subscribe(&alice, "alice").await;
    let settings = server.get("/users/@me/settings", &alice).await;
    assert_eq!(settings["ui"]["dm_privacy"], "requests");

    let dm_id = server.direct(&bob, &alice).await;
    let first = server.tell(&bob, dm_id, "Bonjour Alice").await;
    server
        .say(&dave, room.general, &format!("<@{}> salut", alice.id))
        .await;
    server.pushes_reach(1).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(server.pushes(), 1, "a request never rings");

    let (mut alice_socket, _) = server.connect(&alice).await;
    let (mut bob_socket, _) = server.connect(&bob).await;
    heard(&mut alice_socket).await;
    server
        .post(&format!("/dms/{dm_id}/typing"), &bob, json!({}))
        .await;
    for content in ["Je suis de l'atelier", "Vous avez une minute ?"] {
        server.tell(&bob, dm_id, content).await;
    }
    let (status, refused) = server.write(&bob, dm_id, "Allô ?").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], LIMIT_CODE);

    let frames = heard(&mut alice_socket).await;
    assert_eq!(
        names(&frames),
        ["MESSAGE_REQUEST_UPDATE"; 2],
        "the folder is the only thing that moves"
    );
    let last = &frames[1].1;
    assert_eq!(last["status"], "pending");
    assert_eq!(last["request"]["message_count"], 3);
    assert_eq!(last["request"]["excerpt"], "Vous avez une minute ?");
    assert_eq!(last["request"]["sender"]["username"], "bob_j63a_req");
    assert_eq!(server.requests(&alice).await, [(dm_id, 3)]);
    assert_eq!(server.conversations(&alice).await, []);
    assert_eq!(server.state_of(&alice, dm_id).await, None);
    assert!(!server
        .get("/users/@me/inbox/unread", &alice)
        .await
        .to_string()
        .contains("Bonjour Alice"));
    let found = server.get("/dms/search?q=Bonjour", &alice).await;
    assert_eq!(found["total"], 0);
    let (tablet, ready) = server.connect(&alice).await;
    assert_eq!(ready["message_request_ids"], json!([dm_id]));
    drop(tablet);

    heard(&mut bob_socket).await;
    let history = server.get(&format!("/dms/{dm_id}/messages"), &alice).await;
    assert_eq!(history.as_array().expect("history").len(), 3);
    server
        .post(&format!("/dms/{dm_id}/typing"), &alice, json!({}))
        .await;
    server
        .post(&format!("/dms/{dm_id}/ack"), &alice, json!({}))
        .await;
    for path in [
        format!("/dms/{dm_id}/messages/{first}/reactions/%F0%9F%91%8D"),
        format!("/dms/{dm_id}/pins/{first}"),
    ] {
        let (status, refused) = server.call(Method::PUT, &path, &alice, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {refused}");
        assert_eq!(refused["code"], WAITING_CODE);
    }
    server.answers_no_call(&alice, dm_id).await;
    assert_eq!(names(&heard(&mut bob_socket).await), Vec::<&str>::new());
    let answer = format!("/users/@me/message-requests/{dm_id}");
    let (status, _) = server.call(Method::PUT, &answer, &bob, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "nobody accepts for another");

    let accepted = server.put(&answer, &alice).await;
    assert_eq!(id_of(&accepted["id"]), dm_id);
    let update = dispatched(&mut alice_socket, "MESSAGE_REQUEST_UPDATE").await;
    assert_eq!(update["status"], "accepted");
    assert_eq!(names(&heard(&mut bob_socket).await), Vec::<&str>::new());
    assert_eq!(server.requests(&alice).await, []);
    assert_eq!(server.conversations(&alice).await, [dm_id]);
    let state = server.state_of(&alice, dm_id).await.expect("state");
    assert!(state["unread_count"].as_u64().is_some());
    server
        .post(&format!("/dms/{dm_id}/typing"), &alice, json!({}))
        .await;
    dispatched(&mut bob_socket, "TYPING_START").await;
    server.tell(&bob, dm_id, "Merci !").await;
    let received = dispatched(&mut alice_socket, "DM_MESSAGE_CREATE").await;
    assert_eq!(received["message"]["content"], "Merci !");
    drop(alice_socket);
    tokio::time::sleep(Duration::from_millis(300)).await;
    server.tell(&bob, dm_id, "À demain").await;
    server.pushes_reach(2).await;
    server.cleanup().await;
}

#[tokio::test]
async fn a_dismissed_request_leaves_the_folder_and_an_answer_or_a_friendship_opens_it() {
    let server = spawn_server("dismiss").await;
    let alice = server.register("alice_j63a_dis").await;
    let bob = server.register("bob_j63a_dis").await;
    let carol = server.register("carol_j63a_dis").await;
    server.room(&carol, &[&alice, &bob]).await;
    let from_bob = server.direct(&bob, &alice).await;
    let from_carol = server.direct(&carol, &alice).await;
    let (mut socket, _) = server.connect(&alice).await;
    server.tell(&bob, from_bob, "Bonjour").await;
    server.tell(&carol, from_carol, "Bonsoir").await;
    for _ in [from_bob, from_carol] {
        let update = dispatched(&mut socket, "MESSAGE_REQUEST_UPDATE").await;
        assert_eq!(update["status"], "pending");
    }
    let path = format!("/users/@me/message-requests/{from_bob}");
    server.delete(&path, &alice).await;
    let update = dispatched(&mut socket, "MESSAGE_REQUEST_UPDATE").await;
    assert_eq!(update["status"], "ignored");
    server.tell(&bob, from_bob, "Vous êtes là ?").await;
    assert_eq!(server.requests(&alice).await, [(from_carol, 1)]);
    assert_eq!(server.conversations(&alice).await, []);
    let update = dispatched(&mut socket, "MESSAGE_REQUEST_UPDATE").await;
    assert_eq!(update["status"], "ignored");
    assert!(update.get("request").is_none());

    server.tell(&alice, from_bob, "Me voici").await;
    let update = dispatched(&mut socket, "MESSAGE_REQUEST_UPDATE").await;
    assert_eq!(update["status"], "accepted");
    dispatched(&mut socket, "DM_MESSAGE_CREATE").await;
    assert_eq!(server.conversations(&alice).await, [from_bob]);

    server.befriend(&carol, &alice).await;
    let update = dispatched(&mut socket, "MESSAGE_REQUEST_UPDATE").await;
    assert_eq!(update["dm_ids"], json!([from_carol]));
    assert_eq!(update["status"], "accepted");
    assert_eq!(server.requests(&alice).await, []);
    server.cleanup().await;
}

#[tokio::test]
async fn a_join_is_answered_and_announced_later_when_the_database_fails_right_after_it() {
    let server = spawn_server("joindre").await;
    let alice = server.register("alice_r2_join").await;
    let bob = server.register("bob_r2_join").await;
    let room = server.room(&alice, &[]).await;
    let invite = server
        .post(
            &format!("/guilds/{}/invites", room.guild),
            &alice,
            json!({}),
        )
        .await;
    let path = format!("/invites/{}", invite["code"].as_str().expect("invite code"));
    let (mut socket, _) = server.connect(&bob).await;
    let rename = async |from: &str, to: &str| {
        sqlx::query(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .execute(&server.state.db.pool)
            .await
            .expect("a renamed table");
    };

    rename("custom_emojis", "emojis_away").await;
    let joined = server.post(&path, &bob, json!({})).await;
    assert_eq!(joined["joined"], true);
    assert!(!names(&heard(&mut socket).await).contains(&"GUILD_CREATE"));
    rename("emojis_away", "custom_emojis").await;
    let told = dispatched(&mut socket, "GUILD_CREATE").await;
    assert_eq!(id_of(&told["guild"]["id"]), room.guild);
    assert!(told["channels"]
        .as_array()
        .is_some_and(|channels| !channels.is_empty()));

    server
        .delete(&format!("/guilds/{}/members/me", room.guild), &bob)
        .await;
    heard(&mut socket).await;
    rename("custom_emojis", "emojis_away").await;
    server.post(&path, &bob, json!({})).await;
    server
        .delete(&format!("/guilds/{}/members/me", room.guild), &bob)
        .await;
    rename("emojis_away", "custom_emojis").await;
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert!(
        !names(&heard(&mut socket).await).contains(&"GUILD_CREATE"),
        "a server left in the meantime is not announced"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn robots_secrets_and_groups_follow_the_same_rule() {
    let server = spawn_server("robots").await;
    let alice = server.register("alice_j63a_bot").await;
    let bob = server.register("bob_j63a_bot").await;
    let carol = server.register("carol_j63a_bot").await;
    let room = server.room(&carol, &[&alice, &bob]).await;
    let robot = server.robot(&carol, room.guild).await;
    let (mut socket, _) = server.connect(&alice).await;

    let channel = server
        .post(
            "/users/@me/channels",
            &robot,
            json!({ "recipient_id": alice.id }),
        )
        .await;
    let dm_id = id_of(&channel["id"]);
    let opened = dispatched(&mut socket, "MESSAGE_REQUEST_UPDATE").await;
    assert_eq!(opened["dm_ids"], json!([dm_id]));
    assert!(opened.get("request").is_none(), "{opened}");
    for content in ["Votre commande est prête", "Rappel", "Dernier rappel"] {
        server.tell(&robot, dm_id, content).await;
        tokio::time::sleep(Duration::from_millis(1_100)).await;
    }
    let (status, refused) = server.write(&robot, dm_id, "Encore").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], LIMIT_CODE);
    assert_eq!(server.requests(&alice).await, [(dm_id, 3)]);
    assert!(names(&heard(&mut socket).await)
        .iter()
        .all(|name| *name == "MESSAGE_REQUEST_UPDATE"));

    for (seed, account) in [(3, &alice), (5, &bob)] {
        server
            .ok(
                Method::PUT,
                "/users/@me/e2ee-key",
                account,
                Some(json!({ "public_key_jwk": public_jwk(seed) })),
            )
            .await;
    }
    let secret = server
        .post("/dms/secret", &bob, json!({ "recipient_id": alice.id }))
        .await;
    let secret_id = id_of(&secret["id"]);
    let held = dispatched(&mut socket, "MESSAGE_REQUEST_UPDATE").await;
    assert_eq!(held["dm_ids"], json!([secret_id]));
    assert_eq!(server.conversations(&alice).await, []);

    let group = json!({ "recipient_ids": [alice.id, carol.id] });
    let (status, _) = server
        .call(Method::POST, "/dms", &bob, Some(group.clone()))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a group takes friends only");
    let dave = server.register("dave_j63a_bot").await;
    server.befriend(&bob, &carol).await;
    server.befriend(&bob, &dave).await;
    let group = server
        .post(
            "/dms",
            &bob,
            json!({ "recipient_ids": [carol.id, dave.id] }),
        )
        .await;
    let (status, _) = server
        .call(
            Method::PUT,
            &format!(
                "/dms/{}/recipients/{}",
                group["id"].as_str().expect("group"),
                alice.id
            ),
            &bob,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    server.cleanup().await;
}

struct Keyring {
    owner: ratchet::Account,
    identity: ratchet::Identity,
    device: ratchet::Device,
}

impl Keyring {
    fn of(account: &Account, seed: u8) -> Self {
        Self {
            owner: ratchet::Account {
                token: account.identify.clone(),
                id: account.id,
            },
            identity: ratchet::identity(seed),
            device: ratchet::device(seed + 1),
        }
    }

    fn list(&self, version: u64) -> Value {
        ratchet::signed_list(&self.owner, &self.identity, version, &[&self.device])
    }

    fn sealed_for(&self, reader: &Keyring) -> Value {
        json!({
            "content": "",
            "encrypted": ratchet::sealed_v3(&self.identity, &self.device, &[&reader.device]),
        })
    }

    async fn publish(&self, server: &TestServer, account: &Account) {
        let identity = json!({
            "public_key_jwk": ratchet::jwk(&self.identity.dh),
            "signing_key_jwk": ratchet::jwk(&self.identity.signing),
        });
        let prekeys = json!({
            "signed_prekey":
                ratchet::signed_prekey(&self.owner, &self.identity, &self.device, 1, 90),
            "one_time_prekeys": ratchet::one_time(1..=1),
        });
        let stock = format!("/users/@me/e2ee-devices/{}/prekeys", self.device.id);
        for (path, body) in [
            ("/users/@me/e2ee-key", identity),
            ("/users/@me/e2ee-devices", self.list(1)),
            (stock.as_str(), prekeys),
        ] {
            server.ok(Method::PUT, path, account, Some(body)).await;
        }
    }
}

async fn upload_sealed(server: &TestServer, account: &Account, dm_id: Snowflake) -> Value {
    let body = format!(
        "--j63a\r\nContent-Disposition: form-data; name=\"encrypted\"\r\n\r\ntrue\r\n\
         --j63a\r\nContent-Disposition: form-data; name=\"dm_id\"\r\n\r\n{dm_id}\r\n\
         --j63a\r\nContent-Disposition: form-data; name=\"file\"; filename=\"blob\"\r\n\
         Content-Type: application/octet-stream\r\n\r\nabcdefghijklmnopqrstuvwxyz\r\n--j63a--\r\n"
    );
    let response = server
        .client
        .post(format!("{}/api/v1/uploads", server.http))
        .header("authorization", &account.authorization)
        .header("content-type", "multipart/form-data; boundary=j63a")
        .body(body)
        .send()
        .await
        .expect("upload request");
    let status = response.status();
    let stored: Value = response.json().await.expect("upload body");
    assert_eq!(status, StatusCode::OK, "{stored}");
    stored
}

#[tokio::test]
async fn a_secret_conversation_answers_its_sender_the_same_way_whatever_the_recipient_chose() {
    let mut seen: Vec<Vec<String>> = Vec::new();
    for choice in ["open", "ignored", "waiting", "dismissed"] {
        let stage = stage(choice).await;
        let Stage {
            server,
            alice,
            bob,
            carol,
            ..
        } = &stage;
        let held = matches!(choice, "waiting" | "dismissed");
        if !held {
            server.privacy(alice, "guild_members").await;
        }
        let ours = Keyring::of(bob, 11);
        let theirs = Keyring::of(alice, 31);
        ours.publish(server, bob).await;
        theirs.publish(server, alice).await;
        let (mut reader, _) = server.connect(alice).await;
        let (mut sender, _) = server.connect(bob).await;
        let (mut accomplice, _) = server.connect(carol).await;
        for socket in [&mut reader, &mut sender, &mut accomplice] {
            heard(socket).await;
        }
        let mut known = stage.known.clone();
        for (list, name) in [
            (theirs.list(1), "first list of alice"),
            (theirs.list(2), "second list of alice"),
            (ours.list(2), "second list of bob"),
        ] {
            for part in ["payload", "signature"] {
                known.insert(list[part].as_str().expect("part").to_string(), name);
            }
        }
        let signed = ratchet::signed_prekey(&theirs.owner, &theirs.identity, &theirs.device, 1, 90);
        known.insert(
            signed["signature"].as_str().expect("signature").to_string(),
            "prekey signature",
        );
        let opening = json!({ "recipient_id": alice.id });
        let opened = server.post("/dms/secret", bob, opening.clone()).await;
        let dm_id = id_of(&opened["id"]);
        known.insert(dm_id.to_string(), "secret");
        let mut log = vec![format!("opened {}", blurred(&opened, &known))];
        let base = format!("/dms/{dm_id}");
        let first = server
            .post(&format!("{base}/messages"), bob, ours.sealed_for(&theirs))
            .await;
        log.push(format!("first {}", blurred(&first, &known)));
        match choice {
            "ignored" => {
                server
                    .put(&format!("/users/@me/ignores/{}", bob.id), alice)
                    .await;
            }
            "dismissed" => {
                server
                    .delete(&format!("/users/@me/message-requests/{dm_id}"), alice)
                    .await;
            }
            _ => {}
        }
        let first = id_of(&first["id"]);
        known.insert(first.to_string(), "first");
        let stored = upload_sealed(server, bob, dm_id).await;
        log.push(format!("upload {}", blurred(&stored, &known)));
        let mut with_file = ours.sealed_for(&theirs);
        with_file["attachment_ids"] = json!([stored["id"]]);
        with_file["reply_to"] = json!(first);
        let mut fleeting = ours.sealed_for(&theirs);
        fleeting["ttl_secs"] = json!(3_600);
        let mut unknown_key = ours.sealed_for(&theirs);
        unknown_key["encrypted"]["sender_key_id"] = json!("0123456789abcdef");
        let messages = format!("{base}/messages");
        let one = format!("{base}/messages/{first}");
        let reaction = format!("{one}/reactions/%F0%9F%91%8D");
        let peer = format!("/users/{}", alice.id);
        let bundles = json!({ "device_ids": [&theirs.device.id] });
        let gestures: Vec<(&Account, Method, String, Option<Value>)> = vec![
            (bob, Method::POST, "/dms/secret".into(), Some(opening)),
            (bob, Method::GET, format!("{peer}/e2ee-key"), None),
            (bob, Method::GET, format!("{peer}/e2ee-devices"), None),
            (
                bob,
                Method::POST,
                format!("{peer}/e2ee-bundles"),
                Some(bundles.clone()),
            ),
            (bob, Method::POST, messages.clone(), Some(with_file)),
            (
                bob,
                Method::POST,
                messages.clone(),
                Some(json!({ "content": "En clair" })),
            ),
            (bob, Method::POST, messages.clone(), Some(unknown_key)),
            (bob, Method::POST, messages.clone(), Some(fleeting)),
            (
                bob,
                Method::PATCH,
                one.clone(),
                Some(json!({ "content": "Corrigé" })),
            ),
            (bob, Method::GET, format!("{one}/attachments"), None),
            (bob, Method::PUT, reaction.clone(), None),
            (bob, Method::GET, reaction.clone(), None),
            (bob, Method::DELETE, reaction, None),
            (bob, Method::PUT, format!("{base}/pins/{first}"), None),
            (bob, Method::GET, format!("{base}/pins"), None),
            (bob, Method::DELETE, format!("{base}/pins/{first}"), None),
            (bob, Method::POST, format!("{base}/typing"), None),
            (
                bob,
                Method::PUT,
                "/users/@me/e2ee-devices".into(),
                Some(ours.list(2)),
            ),
            (
                alice,
                Method::PUT,
                "/users/@me/e2ee-devices".into(),
                Some(theirs.list(2)),
            ),
            (bob, Method::GET, format!("{peer}/e2ee-devices"), None),
            (
                bob,
                Method::POST,
                format!("{peer}/e2ee-bundles"),
                Some(bundles.clone()),
            ),
            (bob, Method::GET, messages.clone(), None),
            (bob, Method::DELETE, one.clone(), None),
            (bob, Method::DELETE, one, None),
            (bob, Method::GET, base.clone(), None),
            (bob, Method::GET, messages.clone(), None),
            (bob, Method::GET, "/dms".into(), None),
            (bob, Method::GET, "/read-states".into(), None),
            (bob, Method::GET, peer.clone(), None),
            (carol, Method::GET, peer.clone(), None),
            (carol, Method::GET, format!("{peer}/e2ee-key"), None),
            (carol, Method::GET, format!("{peer}/e2ee-devices"), None),
            (
                carol,
                Method::POST,
                format!("{peer}/e2ee-bundles"),
                Some(bundles),
            ),
            (carol, Method::GET, base, None),
            (carol, Method::GET, "/dms".into(), None),
        ];
        for (account, method, path, body) in gestures {
            let (status, answer) = server.call(method.clone(), &path, account, body).await;
            log.push(format!(
                "{} {method} {path} {status} {}",
                known[&account.id.to_string()],
                blurred(&answer, &known)
            ));
        }
        let told = heard(&mut reader).await;
        assert_eq!(
            names(&told).contains(&"DM_MESSAGE_CREATE"),
            !held,
            "{choice}: {told:?}"
        );
        for (who, socket) in [("bob", &mut sender), ("carol", &mut accomplice)] {
            for (name, data) in heard(socket).await {
                log.push(format!("{who} hears {name} {}", blurred(&data, &known)));
            }
        }
        for name in [
            "DM_MESSAGE_CREATE",
            "DM_MESSAGE_DELETE",
            "E2EE_DEVICES_UPDATE",
        ] {
            assert!(
                log.iter()
                    .any(|entry| entry.contains(&format!("bob hears {name} "))),
                "{choice}: {name}"
            );
        }
        let (status, fourth) = server
            .call(Method::POST, &messages, bob, Some(ours.sealed_for(&theirs)))
            .await;
        if held {
            assert_eq!(status, StatusCode::FORBIDDEN, "{fourth}");
            assert_eq!(fourth["code"], LIMIT_CODE);
        } else {
            assert_eq!(status, StatusCode::OK, "{fourth}");
        }
        for entry in &mut log {
            for (id, name) in &known {
                *entry = entry.replace(id.as_str(), name);
            }
        }
        stage.server.cleanup().await;
        seen.push(log);
    }
    for other in &seen[1..] {
        assert_eq!(seen[0].len(), other.len());
        for (one, twin) in seen[0].iter().zip(other) {
            assert_eq!(one, twin);
        }
    }
}

#[tokio::test]
async fn a_sender_is_answered_without_waiting_for_the_request_to_be_told() {
    let stage = stage("turn").await;
    let Stage {
        server, alice, bob, ..
    } = &stage;
    let (mut reader, _) = server.connect(alice).await;
    heard(&mut reader).await;
    let turn = server.state.request_turn.lock().await;
    let dm_id = server.direct(bob, alice).await;
    let first = server.tell(bob, dm_id, "Bonjour").await;
    let second = server.tell(bob, dm_id, "Encore").await;
    server
        .ok(
            Method::PATCH,
            &format!("/dms/{dm_id}/messages/{second}"),
            bob,
            Some(json!({ "content": "Corrigé" })),
        )
        .await;
    server
        .delete(&format!("/dms/{dm_id}/messages/{first}"), bob)
        .await;
    let early = heard(&mut reader).await;
    assert_eq!(names(&early), ["MESSAGE_REQUEST_UPDATE"], "{early:?}");
    assert_eq!(early[0].1["dm_ids"], json!([dm_id]));
    assert!(early[0].1.get("request").is_none(), "{early:?}");
    drop(turn);
    let told = heard(&mut reader).await;
    assert!(
        names(&told)
            .iter()
            .all(|name| *name == "MESSAGE_REQUEST_UPDATE"),
        "{told:?}"
    );
    let (_, last) = told.last().expect("the request is told");
    assert_eq!(last["status"], "pending");
    assert_eq!(last["request"]["message_count"], 1);
    assert_eq!(last["request"]["excerpt"], "Corrigé");
    let fleeting = json!({ "content": "Bientôt parti", "ttl_secs": 3_600 });
    server
        .post(&format!("/dms/{dm_id}/messages"), bob, fleeting)
        .await;
    let (_, last) = heard(&mut reader).await.pop().expect("a third message");
    assert_eq!(last["request"]["excerpt"], "Bientôt parti");
    let later = rcord_server::api::messages::now_secs() + 3_700;
    let gone = rcord_server::timers::sweep_ephemeral(&server.state, later)
        .await
        .expect("sweep");
    assert_eq!(gone, 1);
    let told = heard(&mut reader).await;
    assert_eq!(names(&told), ["MESSAGE_REQUEST_UPDATE"], "{told:?}");
    assert_eq!(told[0].1["request"]["message_count"], 1);
    assert_eq!(told[0].1["request"]["excerpt"], "Corrigé");
    stage.server.cleanup().await;
}

#[tokio::test]
async fn existing_accounts_keep_their_mode_and_may_take_the_new_one() {
    let server = spawn_server("modes").await;
    let alice = server.register("alice_j63a_mode").await;
    let bob = server.register("bob_j63a_mode").await;
    let carol = server.register("carol_j63a_mode").await;
    server.room(&carol, &[&alice, &bob]).await;
    server.privacy(&alice, "guild_members").await;
    sqlx::query("UPDATE user_ui_preferences SET dm_requests_offer = 1 WHERE user_id = ?")
        .bind(alice.id.as_u64() as i64)
        .execute(&server.state.db.pool)
        .await
        .expect("an account from before");
    let (mut socket, ready) = server.connect(&alice).await;
    assert_eq!(ready["settings"]["ui"]["message_requests_offer"], true);
    let dm_id = server.direct(&bob, &alice).await;
    server.tell(&bob, dm_id, "Bonjour").await;
    dispatched(&mut socket, "DM_MESSAGE_CREATE").await;
    assert_eq!(server.conversations(&alice).await, [dm_id]);
    assert_eq!(server.requests(&alice).await, []);

    server.privacy(&alice, "requests").await;
    let settings = server.get("/users/@me/settings", &alice).await;
    assert!(settings["ui"].get("message_requests_offer").is_none());
    server.tell(&bob, dm_id, "Toujours là").await;
    assert_eq!(
        dispatched(&mut socket, "DM_MESSAGE_CREATE").await["message"]["content"],
        "Toujours là",
        "an open conversation is not a request again"
    );
    let from_carol = server.direct(&carol, &alice).await;
    server.tell(&carol, from_carol, "Bonsoir").await;
    assert_eq!(server.requests(&alice).await, [(from_carol, 1)]);

    server.privacy(&alice, "friends_only").await;
    let dave = server.register("dave_j63a_mode").await;
    let (status, _) = server
        .call(
            Method::POST,
            "/dms",
            &dave,
            Some(json!({ "recipient_ids": [alice.id] })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    server.cleanup().await;
}

#[tokio::test]
async fn an_ignored_person_invites_and_asks_for_a_stream_without_a_sound_nor_a_sign() {
    const STREAM: u64 = 1 << 14;
    let mut seen = Vec::new();
    for ignoring in [false, true] {
        let stage = stage("voice-twin").await;
        let Stage {
            server,
            alice,
            bob,
            carol,
            room,
            known,
        } = &stage;
        let lounge = server
            .post(
                &format!("/guilds/{}/channels", room.guild),
                carol,
                json!({ "name": "Salon vocal", "kind": "voice" }),
            )
            .await;
        let lounge = id_of(&lounge["id"]);
        server
            .ok(
                Method::PUT,
                &format!("/channels/{lounge}/overwrites/{}", alice.id),
                carol,
                Some(json!({ "target_kind": "member", "allow": STREAM, "deny": 0 })),
            )
            .await;
        server.subscribe(alice, "alice").await;
        if ignoring {
            server
                .put(&format!("/users/@me/ignores/{}", bob.id), alice)
                .await;
        }
        let mut known = known.clone();
        known.insert(lounge.to_string(), "lounge");
        let (mut listening, _) = server.connect(alice).await;
        let (mut bob_socket, _) = server.connect(bob).await;
        let (mut carol_socket, _) = server.connect(carol).await;
        let kept = |waiting: Value, states: Value| (waiting, states);
        let before = kept(
            server.get("/users/@me/inbox/unread", alice).await,
            server.get("/read-states", alice).await,
        );
        for account in [bob, carol] {
            server.take_seat(account, room.guild, lounge).await;
        }
        for socket in [&mut listening, &mut bob_socket, &mut carol_socket] {
            heard(socket).await;
        }
        let mut log = Vec::new();
        for (path, event) in [
            ("/voice/invite", "VOICE_INVITE_CREATE"),
            ("/voice/stream-request", "VOICE_STREAM_REQUEST"),
        ] {
            if event == "VOICE_STREAM_REQUEST" {
                server.take_seat(alice, room.guild, lounge).await;
                heard(&mut listening).await;
            }
            for (who, account) in [("bob", bob), ("carol", carol)] {
                for attempt in ["first", "again"] {
                    let (status, answer) = server
                        .call(
                            Method::POST,
                            path,
                            account,
                            Some(json!({ "user_id": alice.id })),
                        )
                        .await;
                    assert_eq!(status == StatusCode::OK, attempt == "first", "{answer}");
                    log.push(format!(
                        "{who} {path} {attempt} {status} {}",
                        blurred(&answer, &known)
                    ));
                }
            }
            let senders: Vec<Snowflake> = heard(&mut listening)
                .await
                .iter()
                .filter(|(_, data)| data.get("from").is_some())
                .map(|(name, data)| {
                    assert_eq!(name, event);
                    id_of(&data["from"]["id"])
                })
                .collect();
            if ignoring {
                assert_eq!(senders, [carol.id], "{event}");
            } else {
                assert_eq!(senders, [bob.id, carol.id], "{event}");
            }
            for (who, socket) in [("bob", &mut bob_socket), ("carol", &mut carol_socket)] {
                for (name, data) in heard(socket).await {
                    log.push(format!("{who} hears {name} {}", blurred(&data, &known)));
                }
            }
        }
        let after = kept(
            server.get("/users/@me/inbox/unread", alice).await,
            server.get("/read-states", alice).await,
        );
        assert_eq!(before, after);
        assert_eq!(server.pushes(), 0);
        stage.server.cleanup().await;
        seen.push(log);
    }
    assert!(seen[0].len() >= 8);
    assert_eq!(seen[0], seen[1]);
}

#[tokio::test]
async fn the_sounds_of_an_ignored_person_are_silent_for_one_person_and_nobody_can_tell() {
    let mut seen = Vec::new();
    for ignoring in [false, true] {
        let stage = stage("sounds-twin").await;
        let Stage {
            server,
            alice,
            bob,
            carol,
            room,
            known,
        } = &stage;
        for (left, right) in [(bob, alice), (carol, alice), (bob, carol)] {
            server.befriend(left, right).await;
        }
        let lounge = server
            .post(
                &format!("/guilds/{}/channels", room.guild),
                carol,
                json!({ "name": "Salon vocal", "kind": "voice" }),
            )
            .await;
        let lounge = id_of(&lounge["id"]);
        let direct = server.direct(bob, alice).await;
        let group = server
            .post(
                "/dms",
                bob,
                json!({ "recipient_ids": [alice.id, carol.id] }),
            )
            .await;
        let group = id_of(&group["id"]);
        server
            .ok(
                Method::PATCH,
                &format!("/guilds/{}/members/@me", room.guild),
                bob,
                Some(json!({ "entrance_sound": { "builtin": "chime" } })),
            )
            .await;
        if ignoring {
            server
                .put(&format!("/users/@me/ignores/{}", bob.id), alice)
                .await;
        }
        let mut known = known.clone();
        known.insert(lounge.to_string(), "lounge");
        known.insert(direct.to_string(), "direct");
        known.insert(group.to_string(), "group");
        let (mut alice_socket, _) = server.connect(alice).await;
        let (mut bob_socket, _) = server.connect(bob).await;
        let (mut carol_socket, _) = server.connect(carol).await;
        for socket in [&mut alice_socket, &mut bob_socket, &mut carol_socket] {
            heard(socket).await;
        }
        let mut log = Vec::new();
        for (place, together, entrances) in [
            (
                json!({ "guild_id": room.guild, "channel_id": lounge }),
                true,
                1,
            ),
            (json!({ "dm_id": direct }), false, 0),
            (json!({ "dm_id": group }), true, 0),
        ] {
            let mut players = vec![("alice", alice)];
            if together {
                players.push(("carol", carol));
            }
            players.push(("bob", bob));
            for (_, account) in &players {
                server.post("/voice/join", account, place.clone()).await;
            }
            for (who, account) in players.iter().rev() {
                for sound in ["airhorn", "vuvuzela"] {
                    let body = json!({ "builtin": sound });
                    let (status, answer) = server
                        .call(Method::POST, "/voice/soundboard", account, Some(body))
                        .await;
                    let expected = if sound == "airhorn" {
                        StatusCode::OK
                    } else {
                        StatusCode::NOT_FOUND
                    };
                    assert_eq!(status, expected, "{who}: {answer}");
                    log.push(format!("{who} {status} {}", blurred(&answer, &known)));
                }
            }
            let played: Vec<Snowflake> = heard(&mut alice_socket)
                .await
                .iter()
                .filter(|(name, _)| name == "VOICE_SOUNDBOARD")
                .map(|(_, data)| id_of(&data["user_id"]))
                .collect();
            let mut expected = vec![bob.id; if ignoring { 0 } else { entrances + 1 }];
            if together {
                expected.push(carol.id);
            }
            expected.push(alice.id);
            assert_eq!(played, expected, "{place}");
            for (who, socket) in [("bob", &mut bob_socket), ("carol", &mut carol_socket)] {
                for (name, data) in heard(socket).await {
                    log.push(format!("{who} hears {name} {}", blurred(&data, &known)));
                }
            }
            for (_, account) in &players {
                server.post("/voice/leave", account, json!({})).await;
            }
            for socket in [&mut alice_socket, &mut bob_socket, &mut carol_socket] {
                heard(socket).await;
            }
        }
        let sounds = |who: &str| {
            let start = format!("{who} hears VOICE_SOUNDBOARD");
            log.iter().filter(|line| line.starts_with(&start)).count()
        };
        assert_eq!((sounds("bob"), sounds("carol")), (9, 7));
        stage.server.cleanup().await;
        seen.push(log);
    }
    assert_eq!(seen[0], seen[1]);
}

#[tokio::test]
async fn a_note_on_a_secret_message_is_refused_with_its_own_code_and_the_reminder_is_kept_without_it(
) {
    const NOTE_ON_A_SECRET: i64 = 40164;
    let server = spawn_server("secret-note").await;
    let alice = server.register("alice_j63a_note").await;
    let bob = server.register("bob_j63a_note").await;
    server.befriend(&alice, &bob).await;
    let (hers, his) = (Keyring::of(&alice, 11), Keyring::of(&bob, 31));
    hers.publish(&server, &alice).await;
    his.publish(&server, &bob).await;
    let secret = server
        .post("/dms/secret", &alice, json!({ "recipient_id": bob.id }))
        .await;
    let secret = id_of(&secret["id"]);
    let path = format!("/dms/{secret}/messages");
    let sealed = server.post(&path, &alice, hers.sealed_for(&his)).await;
    let sealed = id_of(&sealed["id"]);
    let direct = server.direct(&alice, &bob).await;
    let clear = server.tell(&alice, direct, "Bonjour").await;
    let later = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a clock")
        .as_secs()
        + 3_600;
    let remind = async |dm_id: Snowflake, message: Snowflake, note: Value| {
        let body =
            json!({ "dm_id": dm_id, "message_id": message, "remind_at": later, "note": note });
        server
            .call(Method::POST, "/users/@me/reminders", &bob, Some(body))
            .await
    };
    let (status, answer) = remind(secret, sealed, json!("lisible")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert_eq!(answer["code"], NOTE_ON_A_SECRET);
    for (dm_id, message, note) in [
        (secret, sealed, json!(null)),
        (secret, sealed, json!("   ")),
        (direct, clear, json!("lisible")),
    ] {
        let (status, answer) = remind(dm_id, message, note).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
    let listed = server.get("/users/@me/reminders", &bob).await;
    let notes: Vec<Option<&str>> = listed
        .as_array()
        .expect("reminders")
        .iter()
        .map(|reminder| reminder["note"].as_str())
        .collect();
    assert_eq!(notes, [None, None, Some("lisible")]);
    server.cleanup().await;
}

#[tokio::test]
async fn ignoring_someone_or_answering_a_request_is_written_nowhere_else() {
    let server = spawn_server("trace").await;
    let alice = server.register("alice_j63a_trace").await;
    let bob = server.register("bob_j63a_trace").await;
    let carol = server.register("carol_j63a_trace").await;
    server.room(&carol, &[&alice, &bob]).await;
    let from_bob = server.direct(&bob, &alice).await;
    let from_carol = server.direct(&carol, &alice).await;
    server.tell(&bob, from_bob, "Bonjour").await;
    server.tell(&carol, from_carol, "Bonsoir").await;
    let ignore = format!("/users/@me/ignores/{}", bob.id);
    let mut before = server.rows().await;
    assert!(before.keys().any(|table| table.contains("audit")));
    for (method, path, moved) in [
        (Method::PUT, ignore.clone(), 1),
        (Method::PUT, ignore.clone(), 0),
        (Method::DELETE, ignore.clone(), -1),
        (Method::DELETE, ignore, 0),
        (
            Method::DELETE,
            format!("/users/@me/message-requests/{from_bob}"),
            0,
        ),
        (
            Method::PUT,
            format!("/users/@me/message-requests/{from_carol}"),
            0,
        ),
    ] {
        server.ok(method.clone(), &path, &alice, None).await;
        let after = server.rows().await;
        assert_eq!(
            after["user_ignores"] - before["user_ignores"],
            moved,
            "{method} {path}"
        );
        for (table, count) in &after {
            assert!(
                *count == before[table] || ["user_ignores", "dm_read_states"].contains(&&**table),
                "{method} {path} writes in {table}"
            );
        }
        before = after;
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_report_from_a_request_reaches_one_server_and_carries_nothing_of_the_message() {
    let server = spawn_server("report").await;
    let operator = server.register("operator_j63a_rep").await;
    let alice = server.register("alice_j63a_rep").await;
    let bob = server.register("bob_j63a_rep").await;
    let carol = server.register("carol_j63a_rep").await;
    let dave = server.register("dave_j63a_rep").await;
    let chosen = server.room(&carol, &[&alice, &bob]).await;
    let other = server.room(&dave, &[&alice, &bob]).await;
    let dm_id = server.direct(&bob, &alice).await;
    let said = server.tell(&bob, dm_id, "Un propos à signaler").await;
    let shared: Vec<Snowflake> = server
        .get(&format!("/users/{}/mutuals", bob.id), &alice)
        .await["guilds"]
        .as_array()
        .expect("shared servers")
        .iter()
        .map(|guild| id_of(&guild["id"]))
        .collect();
    assert_eq!(shared.len(), 2);
    assert!(shared.contains(&chosen.guild) && shared.contains(&other.guild));

    let (mut watching, _) = server.connect(&bob).await;
    heard(&mut watching).await;
    let filed = server
        .post(
            &format!("/guilds/{}/reports", chosen.guild),
            &alice,
            json!({ "target_user_id": bob.id, "reason": "Des messages répétés" }),
        )
        .await;
    let listed = server
        .get(&format!("/guilds/{}/reports", chosen.guild), &carol)
        .await;
    maintenance::set_instance_admin(&server.state.db.pool, "operator_j63a_rep", true)
        .await
        .expect("promotion");
    crate::common::arm_admin(
        &server.client,
        &format!("{}/api/v1", server.http),
        &operator.identify,
        PASSWORD,
    )
    .await;
    let everywhere = server.get("/admin/reports", &operator).await;
    for list in [&listed, &everywhere] {
        assert_eq!(list.as_array().map(Vec::len), Some(1), "{list}");
        let report = &list[0];
        assert_eq!(report, &filed);
        assert_eq!(report["guild_id"], json!(chosen.guild));
        assert_eq!(report["reporter_id"], json!(alice.id));
        assert_eq!(report["target_user_id"], json!(bob.id));
        assert_eq!(report["reason"], "Des messages répétés");
        for private in ["target_message_id", "channel_id", "message_content"] {
            assert_eq!(report[private], Value::Null, "{private}");
        }
        let text = report.to_string();
        for private in [dm_id.to_string(), said.to_string()] {
            assert!(!text.contains(&private), "{text}");
        }
    }
    let elsewhere = format!("/guilds/{}/reports", other.guild);
    assert_eq!(server.get(&elsewhere, &dave).await, json!([]));
    assert_eq!(names(&heard(&mut watching).await), Vec::<&str>::new());
    assert_eq!(server.requests(&alice).await, [(dm_id, 1)]);

    server
        .delete(&format!("/guilds/{}/members/me", other.guild), &alice)
        .await;
    let (status, _) = server
        .call(
            Method::POST,
            &elsewhere,
            &alice,
            Some(json!({ "target_user_id": bob.id, "reason": "Trop tard" })),
        )
        .await;
    assert!(
        matches!(status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND),
        "{status}"
    );
    assert_eq!(server.get(&elsewhere, &dave).await, json!([]));
    server.cleanup().await;
}
