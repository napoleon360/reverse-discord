use crate::common::{connect_async, GatewaySocket};
use crate::e2e_j58_hs_b_chess_review::{
    engine, raw_id, scratch_log, spawn_server as spawn_chess, Account as Player, JsonId, Peer,
    TestServer as ChessServer, PASSWORD as CHESS_PASSWORD,
};
use aes_gcm::aead::{Aead, KeyInit, Nonce};
use aes_gcm::Aes128Gcm;
use axum::extract::{Path as RoutePath, State};
use hkdf::Hkdf;
use p256::{PublicKey, SecretKey};
use rcord_db::repos::instance;
use rcord_db::Db;
use rcord_proto::e2ee::encode_base64url;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::instance_ai::InstanceAiSettings;
use rcord_proto::Permissions;
use rcord_server::ai::{AiClient, AiLimits};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::Config;
use rcord_server::online_alerts::{AlertBook, AlertTiming};
use rcord_server::push::{public_point, random_secret};
use rcord_server::state::AppState;
use rcord_server::storage::unfurl::{Network, Outbound};
use rcord_server::summaries::{tick, SETTLE_MS};
use reqwest::header::AUTHORIZATION;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sha2::Sha256;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(1_200);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
pub(crate) const PASSWORD: &str = "j58 correctifs mentions bilans";
const TOTP_KEY: &str = "j58 correctifs administrateur de l instance cle de scellement 0123456789";
const REVIEW_UPDATE: &str = "CHESS_REVIEW_UPDATE";
const PERSONAL_FULL: i64 = 40146;
const INSTANCE_FULL: i64 = 40145;
const BURST_TEXT: &str = "Rendez-vous samedi pour la sortie au lac";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Brain {
    Reply,
    Status,
    Slow,
    Garbage,
}

type Shared = (Arc<Mutex<Brain>>, Arc<Mutex<usize>>);

pub(crate) struct FakeAi {
    url: String,
    brain: Arc<Mutex<Brain>>,
    calls: Arc<Mutex<usize>>,
}

impl FakeAi {
    pub(crate) fn set(&self, brain: Brain) {
        *self.brain.lock().expect("brain") = brain;
    }

    pub(crate) fn calls(&self) -> usize {
        *self.calls.lock().expect("calls")
    }
}

async fn answer(
    State((brain, calls)): State<Shared>,
    axum::Json(_body): axum::Json<Value>,
) -> (StatusCode, axum::Json<Value>) {
    let mode = *brain.lock().expect("brain");
    let call = {
        let mut calls = calls.lock().expect("calls");
        *calls += 1;
        *calls
    };
    let valid = json!({
        "topic": format!("Sortie au lac n°{call}"),
        "summary": "Les membres organisent la sortie de samedi au lac."
    })
    .to_string();
    let content = match mode {
        Brain::Status => {
            return (
                StatusCode::BAD_REQUEST,
                axum::Json(json!({ "error": "context length exceeded" })),
            )
        }
        Brain::Slow => {
            tokio::time::sleep(Duration::from_secs(3)).await;
            valid
        }
        Brain::Garbage => json!({ "topic": "x", "summary": "y", "admin": true }).to_string(),
        Brain::Reply => valid,
    };
    (
        StatusCode::OK,
        axum::Json(json!({ "choices": [{ "message": { "content": content } }] })),
    )
}

pub(crate) async fn fake_ai() -> FakeAi {
    let brain = Arc::new(Mutex::new(Brain::Reply));
    let calls = Arc::new(Mutex::new(0));
    let app = axum::Router::new()
        .route("/v1/chat/completions", axum::routing::post(answer))
        .with_state((Arc::clone(&brain), Arc::clone(&calls)));
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("fake ai port");
    let addr = listener.local_addr().expect("fake ai address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    FakeAi {
        url: format!("http://{addr}"),
        brain,
        calls,
    }
}

async fn closed_endpoint() -> String {
    let closed = TcpListener::bind("127.0.0.1:0").await.expect("free port");
    let gone = format!("http://{}", closed.local_addr().expect("address"));
    drop(closed);
    gone
}

pub(crate) type Inbox = Arc<Mutex<Vec<Vec<u8>>>>;

async fn delivered(
    State(inbox): State<Inbox>,
    RoutePath(_endpoint): RoutePath<String>,
    body: axum::body::Bytes,
) -> StatusCode {
    inbox.lock().expect("inbox").push(body.to_vec());
    StatusCode::CREATED
}

pub(crate) async fn push_service() -> (Inbox, SocketAddr) {
    let inbox: Inbox = Arc::new(Mutex::new(Vec::new()));
    let app = axum::Router::new()
        .route("/push/{id}", axum::routing::post(delivered))
        .with_state(Arc::clone(&inbox));
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("push service port");
    let address = listener.local_addr().expect("push service address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (inbox, address)
}

pub(crate) fn decrypt(body: &[u8], secret: &SecretKey, auth: &[u8]) -> Value {
    let salt = &body[..16];
    let server_key = &body[21..86];
    let shared =
        secret.diffie_hellman(&PublicKey::from_sec1_bytes(server_key).expect("server key"));
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(&public_point(secret));
    info.extend_from_slice(server_key);
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes().as_slice())
        .expand(&info, &mut ikm)
        .expect("ikm");
    let content = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    content
        .expand(b"Content-Encoding: aes128gcm\0", &mut cek)
        .expect("cek");
    content
        .expand(b"Content-Encoding: nonce\0", &mut nonce)
        .expect("nonce");
    let plain = Aes128Gcm::new_from_slice(&cek)
        .expect("cipher")
        .decrypt(&Nonce::<Aes128Gcm>::from(nonce), &body[86..])
        .expect("decrypted record");
    serde_json::from_slice(&plain[..plain.len() - 1]).expect("payload json")
}

pub(crate) struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    pub(crate) state: AppState,
}

pub(crate) struct Account {
    authorization: String,
    identify: String,
    pub(crate) id: Snowflake,
}

pub(crate) struct Room {
    pub(crate) guild: Snowflake,
    pub(crate) general: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j58fixa-{label}-{}-{stamp}",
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

pub(crate) async fn spawn_server(label: &str) -> TestServer {
    spawn_server_with(label, None).await
}

pub(crate) async fn spawn_server_with(label: &str, push: Option<SocketAddr>) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    state.ai = Arc::new(AiClient::new(AiLimits {
        request_timeout: Duration::from_secs(1),
        ..AiLimits::default()
    }));
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    if let Some(address) = push {
        state.outbound = Arc::new(Outbound::new(Network::pinned([(
            "push.example.test",
            address,
        )])));
        state.online_alerts = Arc::new(AlertBook::new(AlertTiming {
            cooldown: Duration::ZERO,
            grace: Duration::ZERO,
            startup_quiet: Duration::ZERO,
        }));
    }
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

pub(crate) fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

pub(crate) fn settled() -> i64 {
    rcord_server::summaries::now_ms() + SETTLE_MS + 1_000
}

fn reaction(channel: Snowflake, message: Snowflake, burst: bool) -> String {
    let query = if burst { "?burst=true" } else { "" };
    format!("/channels/{channel}/messages/{message}/reactions/%E2%9C%85{query}")
}

impl TestServer {
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    pub(crate) async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, self.url(path))
            .header(AUTHORIZATION, &account.authorization);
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

    pub(crate) async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
    }

    pub(crate) async fn post(
        &self,
        path: &str,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    pub(crate) async fn patch(
        &self,
        path: &str,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    pub(crate) async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    pub(crate) async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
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

    pub(crate) async fn room(&self, owner: &Account, name: &str, members: &[&Account]) -> Room {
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
        let general = listed
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .map(|channel| id_of(&channel["id"]))
            .expect("text channel");
        Room {
            guild: guild_id,
            general,
        }
    }

    pub(crate) async fn text_channel(
        &self,
        owner: &Account,
        guild: Snowflake,
        name: &str,
    ) -> Snowflake {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild}/channels"),
                owner,
                json!({ "name": name, "kind": "text" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{channel}");
        id_of(&channel["id"])
    }

    pub(crate) async fn send(&self, author: &Account, channel: Snowflake, content: &str) -> Value {
        let (status, message) = self
            .post(
                &format!("/channels/{channel}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        message
    }

    pub(crate) async fn burst(&self, authors: &[&Account], channel: Snowflake, label: &str) {
        for index in 0..11 {
            let author = authors[index % authors.len()];
            self.send(author, channel, &format!("{BURST_TEXT} {label} {index}"))
                .await;
        }
    }

    pub(crate) async fn configure_ai(&self, endpoint: &str) {
        instance::save_ai_settings(
            &self.state.db.pool,
            &InstanceAiSettings {
                enabled: true,
                endpoint: Some(endpoint.into()),
                model: Some("llama3.2".into()),
                summary_burst_messages: 10,
                ..InstanceAiSettings::default()
            },
        )
        .await
        .expect("instance ai settings");
    }

    pub(crate) async fn topics(&self, account: &Account, channel: Snowflake) -> Vec<Value> {
        let (status, listed) = self
            .get(&format!("/channels/{channel}/summaries"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed["topics"].as_array().cloned().unwrap_or_default()
    }

    pub(crate) async fn cursor_of(&self, channel: Snowflake) -> i64 {
        sqlx::query_as::<_, (i64,)>(
            "SELECT last_message_id FROM channel_summary_cursors WHERE channel_id = ?",
        )
        .bind(i64::try_from(channel.as_u64()).expect("channel id"))
        .fetch_optional(&self.state.db.pool)
        .await
        .expect("summary cursor")
        .map_or(0, |(cursor,)| cursor)
    }

    async fn member_holds(
        &self,
        owner: &Account,
        guild: Snowflake,
        member: Snowflake,
        role: Snowflake,
    ) -> bool {
        let (status, members) = self
            .get(&format!("/guilds/{guild}/member-roles"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{members}");
        members
            .as_array()
            .expect("member roles")
            .iter()
            .find(|entry| id_of(&entry["user_id"]) == member)
            .is_some_and(|entry| holds(entry, role))
    }

    pub(crate) async fn cleanup(self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

fn holds(entry: &Value, role: Snowflake) -> bool {
    entry["role_ids"]
        .as_array()
        .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(&role.to_string())))
}

pub(crate) async fn next_frame(socket: &mut GatewaySocket) -> Option<Value> {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .ok()?
            .and_then(Result::ok)?;
        if let Message::Text(text) = message {
            return Some(serde_json::from_str(&text).expect("gateway json"));
        }
    }
}

pub(crate) async fn dispatch_where(
    socket: &mut GatewaySocket,
    event: &str,
    check: impl Fn(&Value) -> bool,
) -> Option<Value> {
    loop {
        let frame = next_frame(socket).await?;
        if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
            return Some(frame["d"].clone());
        }
    }
}

pub(crate) async fn quiet_about(socket: &mut GatewaySocket, event: &str) -> Option<Value> {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return None;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return None,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["t"] == event {
                    return Some(frame);
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => return None,
        }
    }
}

pub(crate) async fn connect_as(server: &TestServer, account: &Account) -> GatewaySocket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    let hello = next_frame(&mut socket).await.expect("hello");
    assert_eq!(hello["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": account.identify } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    dispatch_where(&mut socket, "READY", |_| true)
        .await
        .expect("ready");
    socket
}

fn listed_ids(page: &Value, key: &str) -> Vec<Snowflake> {
    page[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} in {page}"))
        .iter()
        .map(|entry| id_of(&entry["message"]["id"]))
        .collect()
}

#[tokio::test]
async fn escaped_mentions_notify_nobody_while_the_shown_ones_still_do() {
    let server = spawn_server("mentions").await;
    let alice = server.register("alice_fixa").await;
    let bob = server.register("bob_fixa").await;
    let room = server.room(&alice, "Mentions", &[&bob]).await;
    let (status, role) = server
        .post(
            &format!("/guilds/{}/roles", room.guild),
            &alice,
            json!({ "name": "Veilleurs", "permissions": 0, "position": 1, "mentionable": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{role}");
    let watchers = id_of(&role["id"]);
    let (status, given) = server
        .call(
            Method::PUT,
            &format!("/guilds/{}/members/{}/roles/{watchers}", room.guild, bob.id),
            &alice,
            None,
        )
        .await;
    assert!(status.is_success(), "{given}");
    let mut bob_ws = connect_as(&server, &bob).await;

    let silent = [
        format!("\\<@{}> regarde ça", bob.id),
        format!("\\<@&{watchers}> à vous"),
        "\\@everyone \\@here réunion".to_string(),
        format!("`<@{}>` dans du code", bob.id),
        format!("```\n<@&{watchers}> @everyone\n```"),
        "\\@bob_fixa tu viens ?".to_string(),
        format!("[<@{}>](https://exemple.fr)", bob.id),
        "https://exemple.fr/@everyone".to_string(),
    ];
    let mut quiet_ids = Vec::new();
    for content in &silent {
        let message = server.send(&alice, room.general, content).await;
        assert_eq!(message["mentions"], json!([]), "{content}: {message}");
        assert_eq!(message["mention_roles"], json!([]), "{content}: {message}");
        assert_eq!(message["mention_everyone"], false, "{content}: {message}");
        assert_eq!(message["content"], json!(content), "stored as typed");
        let id = id_of(&message["id"]);
        let pushed = dispatch_where(&mut bob_ws, "MESSAGE_CREATE", |data| {
            data["id"] == json!(id.to_string())
        })
        .await
        .expect("bob sees the message");
        assert_eq!(pushed["mentions"], json!([]), "{pushed}");
        assert_eq!(pushed["mention_everyone"], false, "{pushed}");
        quiet_ids.push(id);
    }

    let doubled = server
        .send(&alice, room.general, &format!("\\\\<@{}> à toi", bob.id))
        .await;
    assert_eq!(
        doubled["mentions"][0]["id"],
        json!(bob.id.to_string()),
        "{doubled}"
    );
    let named = server
        .send(&alice, room.general, "@bob_fixa tu viens ?")
        .await;
    assert_eq!(
        named["content"],
        json!(format!("<@{}> tu viens ?", bob.id)),
        "a typed name still becomes a mention"
    );
    let role_call = server
        .send(
            &alice,
            room.general,
            &format!("<@&{watchers}> et @everyone"),
        )
        .await;
    assert_eq!(role_call["mention_roles"], json!([watchers.to_string()]));
    assert_eq!(role_call["mention_everyone"], true);
    let shown = [
        id_of(&doubled["id"]),
        id_of(&named["id"]),
        id_of(&role_call["id"]),
    ];

    let (status, mentions) = server.get("/users/@me/mentions", &bob).await;
    assert_eq!(status, StatusCode::OK, "{mentions}");
    let listed = listed_ids(&mentions, "mentions");
    for id in &quiet_ids {
        assert!(!listed.contains(id), "an escaped mention reaches the inbox");
    }
    for id in &shown {
        assert!(
            listed.contains(id),
            "a shown mention is missing from the inbox"
        );
    }
    let (status, unread) = server.get("/users/@me/inbox/unread", &bob).await;
    assert_eq!(status, StatusCode::OK, "{unread}");
    let entry = unread["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|entry| entry["channel_id"] == json!(room.general.to_string()))
        .cloned()
        .expect("general channel in the inbox");
    assert_eq!(entry["mention_count"], json!(shown.len()), "{entry}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_normal_and_a_super_reaction_at_the_same_instant_grant_the_role_once() {
    let server = spawn_server("race").await;
    let alice = server.register("alice_race").await;
    let bob = server.register("bob_race").await;
    let room = server.room(&alice, "Rôles", &[&bob]).await;
    let message = server
        .send(
            &alice,
            room.general,
            "Réagissez avec ✅ pour le rôle Joueur.",
        )
        .await;
    let role_message = id_of(&message["id"]);
    let (status, role) = server
        .post(
            &format!("/guilds/{}/roles", room.guild),
            &alice,
            json!({ "name": "Joueur", "permissions": 0, "position": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{role}");
    let gamer = id_of(&role["id"]);
    let (status, rule) = server
        .post(
            &format!("/guilds/{}/automations", room.guild),
            &alice,
            json!({
                "name": "Rôles par réaction",
                "trigger": { "type": "reaction_add", "channel_id": room.general, "message_id": role_message, "emoji": "✅" },
                "actions": [{ "type": "assign_role", "role_id": gamer }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    let mut watcher = connect_as(&server, &alice).await;
    let normal = reaction(room.general, role_message, false);
    let burst = reaction(room.general, role_message, true);
    for round in 1..=5 {
        let mut gate = server
            .state
            .db
            .pool
            .acquire()
            .await
            .expect("gate connection");
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *gate)
            .await
            .expect("hold the write lock");
        let (first, second, ()) = tokio::join!(
            server.call(Method::PUT, &normal, &bob, None),
            server.call(Method::PUT, &burst, &bob, None),
            async {
                tokio::time::sleep(Duration::from_millis(400)).await;
                sqlx::query("COMMIT")
                    .execute(&mut *gate)
                    .await
                    .expect("release the write lock");
            }
        );
        drop(gate);
        assert_eq!(
            (first.0, second.0),
            (StatusCode::OK, StatusCode::OK),
            "round {round}"
        );
        let granted = dispatch_where(&mut watcher, "GUILD_MEMBER_UPDATE", |data| {
            holds(data, gamer)
        })
        .await;
        assert!(
            granted.is_some(),
            "round {round}: both kinds were added at once and the role was never granted"
        );
        assert!(
            quiet_about(&mut watcher, "GUILD_MEMBER_UPDATE")
                .await
                .is_none(),
            "round {round}: the role is granted once"
        );
        let (status, _) = server.delete(&burst, &bob).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            quiet_about(&mut watcher, "GUILD_MEMBER_UPDATE")
                .await
                .is_none(),
            "round {round}: the normal reaction keeps the role"
        );
        assert!(server.member_holds(&alice, room.guild, bob.id, gamer).await);
        let (status, _) = server.delete(&normal, &bob).await;
        assert_eq!(status, StatusCode::OK);
        let withdrawn = dispatch_where(&mut watcher, "GUILD_MEMBER_UPDATE", |data| {
            !holds(data, gamer)
        })
        .await;
        assert!(withdrawn.is_some(), "round {round}: the role is withdrawn");
        assert!(!server.member_holds(&alice, room.guild, bob.id, gamer).await);
    }
    server.cleanup().await;
}

#[derive(Clone, Copy, Debug)]
enum Failure {
    Status,
    Timeout,
    Refused,
}

pub(crate) async fn summary_room(
    label: &str,
) -> (TestServer, FakeAi, Account, Account, Room, Snowflake) {
    let server = spawn_server(label).await;
    let ai = fake_ai().await;
    let alice = server.register(&format!("alice_{label}")).await;
    let bob = server.register(&format!("bob_{label}")).await;
    let room = server.room(&alice, "Sorties", &[&bob]).await;
    let second = server.text_channel(&alice, room.guild, "covoiturage").await;
    server.configure_ai(&ai.url).await;
    let (status, enabled) = server
        .patch(
            &format!("/guilds/{}/summaries", room.guild),
            &alice,
            json!({ "enabled": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{enabled}");
    (server, ai, alice, bob, room, second)
}

async fn fail_with(server: &TestServer, ai: &FakeAi, failure: Failure) {
    match failure {
        Failure::Status => ai.set(Brain::Status),
        Failure::Timeout => ai.set(Brain::Slow),
        Failure::Refused => server.configure_ai(&closed_endpoint().await).await,
    }
}

async fn heal(server: &TestServer, ai: &FakeAi) {
    ai.set(Brain::Reply);
    server.configure_ai(&ai.url).await;
}

async fn burst_abandoned_after_three(label: &str, failures: [Failure; 3]) {
    let (capture, _capturing) = crate::e2e_security::capture_logs().await;
    let (server, ai, alice, bob, room, second) = summary_room(label).await;
    server.burst(&[&alice, &bob], room.general, "premier").await;
    let before = server.cursor_of(room.general).await;
    for (attempt, failure) in failures.iter().enumerate() {
        fail_with(&server, &ai, *failure).await;
        let report = tick(&server.state, settled()).await;
        assert_eq!(report.stored, 0, "attempt {attempt}: {report:?}");
        if attempt < 2 {
            assert_eq!(
                (report.failed, report.skipped),
                (1, 0),
                "attempt {attempt}: {report:?}"
            );
            assert_eq!(
                server.cursor_of(room.general).await,
                before,
                "the burst is kept for a retry"
            );
        } else {
            assert_eq!(
                report.skipped, 1,
                "the third failure abandons the burst: {report:?}"
            );
        }
    }
    assert!(
        server.cursor_of(room.general).await > before,
        "the abandoned burst is passed"
    );
    heal(&server, &ai).await;
    let calls = ai.calls();
    assert_eq!(tick(&server.state, settled()).await, Default::default());
    assert_eq!(ai.calls(), calls, "an abandoned burst is never sent again");
    server.burst(&[&alice, &bob], second, "suivant").await;
    let report = tick(&server.state, settled()).await;
    assert_eq!(
        report.stored, 1,
        "the next channel goes through: {report:?}"
    );
    assert_eq!(server.topics(&bob, second).await.len(), 1);
    assert!(server.topics(&bob, room.general).await.is_empty());
    let logs = capture.text();
    assert!(
        logs.contains("abandoned after repeated AI failures"),
        "{logs}"
    );
    assert!(!logs.contains(BURST_TEXT), "no message content in the logs");
    server.cleanup().await;
}

#[tokio::test]
async fn a_burst_refused_three_times_by_status_is_abandoned() {
    burst_abandoned_after_three("strikestatus", [Failure::Status; 3]).await;
}

#[tokio::test]
async fn a_burst_timing_out_three_times_is_abandoned() {
    burst_abandoned_after_three("strikeslow", [Failure::Timeout; 3]).await;
}

#[tokio::test]
async fn a_burst_meeting_a_closed_endpoint_three_times_is_abandoned() {
    burst_abandoned_after_three("strikeclosed", [Failure::Refused; 3]).await;
}

#[tokio::test]
async fn failures_of_mixed_kinds_add_up_and_a_success_starts_over() {
    burst_abandoned_after_three(
        "strikemixed",
        [Failure::Status, Failure::Timeout, Failure::Refused],
    )
    .await;
    let (server, ai, alice, bob, room, _) = summary_room("strikereset").await;
    server.burst(&[&alice, &bob], room.general, "un").await;
    for _ in 0..2 {
        ai.set(Brain::Status);
        assert_eq!(tick(&server.state, settled()).await.failed, 1);
    }
    ai.set(Brain::Reply);
    assert_eq!(tick(&server.state, settled()).await.stored, 1);
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    server.burst(&[&alice, &bob], room.general, "deux").await;
    for attempt in 0..2 {
        ai.set(Brain::Status);
        let report = tick(&server.state, settled()).await;
        assert_eq!(
            (report.failed, report.skipped),
            (1, 0),
            "attempt {attempt}: {report:?}"
        );
    }
    ai.set(Brain::Reply);
    assert_eq!(
        tick(&server.state, settled()).await.stored,
        1,
        "a success after two failures"
    );
    assert_eq!(server.topics(&bob, room.general).await.len(), 2);
    server.cleanup().await;
}

#[tokio::test]
async fn an_answer_out_of_the_schema_counts_and_still_ends_the_burst() {
    let (capture, _capturing) = crate::e2e_security::capture_logs().await;
    let (server, ai, alice, bob, room, second) = summary_room("strikeschema").await;
    server.burst(&[&alice, &bob], room.general, "premier").await;
    ai.set(Brain::Status);
    for _ in 0..2 {
        assert_eq!(tick(&server.state, settled()).await.failed, 1);
    }
    ai.set(Brain::Garbage);
    let report = tick(&server.state, settled()).await;
    assert_eq!(
        (report.stored, report.failed, report.skipped),
        (0, 0, 1),
        "{report:?}"
    );
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    server.burst(&[&alice, &bob], room.general, "second").await;
    let report = tick(&server.state, settled()).await;
    assert_eq!(
        report.skipped, 1,
        "an answer out of the schema ends its burst at once: {report:?}"
    );
    heal(&server, &ai).await;
    let calls = ai.calls();
    assert_eq!(tick(&server.state, settled()).await, Default::default());
    assert_eq!(ai.calls(), calls);
    server.burst(&[&alice, &bob], second, "suivant").await;
    assert_eq!(tick(&server.state, settled()).await.stored, 1);
    assert!(!capture.text().contains(BURST_TEXT));
    server.cleanup().await;
}

#[tokio::test]
async fn a_stale_summary_failing_three_times_is_withdrawn() {
    let (server, ai, alice, bob, room, _) = summary_room("strikestale").await;
    server.burst(&[&alice, &bob], room.general, "lac").await;
    assert_eq!(tick(&server.state, settled()).await.stored, 1);
    let history = server
        .get(
            &format!("/channels/{}/messages?limit=5", room.general),
            &alice,
        )
        .await
        .1;
    let edited = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["author_id"] == json!(alice.id.to_string()))
        .map(|message| id_of(&message["id"]))
        .expect("a message of alice");
    let (status, _) = server
        .patch(
            &format!("/channels/{}/messages/{edited}", room.general),
            &alice,
            json!({ "content": "Finalement ce sera dimanche" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    ai.set(Brain::Status);
    for attempt in 0..2 {
        let report = tick(&server.state, settled()).await;
        assert_eq!(
            (report.failed, report.removed),
            (1, 0),
            "attempt {attempt}: {report:?}"
        );
    }
    let report = tick(&server.state, settled()).await;
    assert_eq!(
        report.removed, 1,
        "the third failure withdraws the stale topic: {report:?}"
    );
    let calls = ai.calls();
    assert_eq!(tick(&server.state, settled()).await, Default::default());
    assert_eq!(ai.calls(), calls);
    server.cleanup().await;
}

async fn chess_table(
    server: &ChessServer,
    white: &str,
    black: &str,
    guests: &[&Player],
) -> (Player, Player, Peer, Peer, Snowflake, Snowflake, Snowflake) {
    let white = server.register(white).await;
    let black = server.register(black).await;
    let mut seated: Vec<&Player> = vec![&black];
    seated.extend_from_slice(guests);
    let (guild_id, channel_id) = server.guild_channel(&white, &seated).await;
    let mut white_ws = server.connect(&white).await;
    let mut black_ws = server.connect(&black).await;
    let result_id = server
        .scholars_mate(channel_id, (&white, &mut white_ws), (&black, &mut black_ws))
        .await;
    (
        white, black, white_ws, black_ws, guild_id, channel_id, result_id,
    )
}

#[tokio::test]
async fn four_reviews_per_person_then_sixteen_for_the_instance() {
    let log = scratch_log("fixa-quota");
    let server = spawn_chess(Some(engine("slow:3000", &log).await)).await;
    let mut others = Vec::new();
    for name in ["carol", "dave", "erin", "frank"] {
        others.push(server.register(name).await);
    }
    let guests: Vec<&Player> = others.iter().collect();
    let (alice, bob, _alice_ws, _bob_ws, guild_id, channel_id, result_id) =
        chess_table(&server, "alice", "bob", &guests).await;
    let stored = raw_id(result_id);
    let mut copies = Vec::new();
    for offset in 1..=20_i64 {
        copies.push(
            server
                .archive_copy(result_id, stored + offset, channel_id, Some(guild_id))
                .await,
        );
    }
    let (status, first) = server.review(result_id, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    for copy in &copies[0..3] {
        let (status, queued) = server.review(*copy, &alice, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{queued}");
        assert_eq!(queued["status"], "queued");
    }
    let (status, refused) = server.review(copies[3], &alice, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], PERSONAL_FULL, "{refused}");
    let (status, joined) = server.review(copies[0], &bob, json!({})).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "joining a running or queued review is free: {joined}"
    );
    let (status, joined) = server.review(copies[1], &alice, json!({})).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "asking again for one's own review is free: {joined}"
    );
    let mut next = 3;
    for asker in [&bob, &others[0], &others[1]] {
        for _ in 0..4 {
            let (status, queued) = server.review(copies[next], asker, json!({})).await;
            assert_eq!(status, StatusCode::OK, "{next} {queued}");
            next += 1;
        }
        let (status, refused) = server.review(copies[next], asker, json!({})).await;
        assert_eq!(refused["code"], PERSONAL_FULL, "{status} {refused}");
    }
    assert_eq!(server.state.reviews.pending(), 16);
    let (status, full) = server.review(copies[next], &others[2], json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{full}");
    assert_eq!(full["code"], INSTANCE_FULL, "{full}");
    rcord_server::app::wind_down(&server.state, None).await;
    let _ = std::fs::remove_file(&log);
}

#[derive(Clone, Copy, Debug)]
enum Loss {
    Leave,
    Kick,
    Permission,
    Block,
    Blocks,
    LeaveGroup,
    RemovedFromGroup,
}

async fn befriend(server: &ChessServer, asker: &Player, friend: &Player) {
    let (status, asked) = server
        .post(
            "/friends",
            asker,
            json!({ "user_id": friend.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "friend request: {asked}");
    let (status, accepted) = server
        .call(Method::PUT, &format!("/friends/{}", asker.id), friend, None)
        .await;
    assert_eq!(status, StatusCode::OK, "friend accept: {accepted}");
}

async fn a_follower_stops_hearing_after(loss: Loss) {
    let log = scratch_log(&format!("fixa-loss-{loss:?}"));
    let server = spawn_chess(Some(engine("slow:700", &log).await)).await;
    let carol = server.register("carol").await;
    let (alice, bob, mut alice_ws, _bob_ws, guild_id, channel_id, played) =
        chess_table(&server, "alice", "bob", &[&carol]).await;
    let group = match loss {
        Loss::LeaveGroup | Loss::RemovedFromGroup => {
            befriend(&server, &alice, &bob).await;
            befriend(&server, &alice, &carol).await;
            let (status, opened) = server
                .post(
                    "/dms",
                    &alice,
                    json!({ "recipient_ids": [bob.id.to_string(), carol.id.to_string()] }),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{opened}");
            opened["id"].snowflake()
        }
        _ => None,
    };
    let result_id = match group {
        Some(group_id) => {
            server
                .archive_copy(played, raw_id(played) + 1, group_id, None)
                .await
        }
        None => played,
    };
    let mut carol_ws = server.connect(&carol).await;
    let (status, launched) = server.review(result_id, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{launched}");
    let (status, followed) = server
        .get(
            &format!("/activities/results/{result_id}/review/status"),
            &carol,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{followed}");
    carol_ws
        .dispatch_where(REVIEW_UPDATE, |data| {
            data["result_id"].snowflake() == Some(result_id)
                && data["analyzed_plies"].as_u64().unwrap_or(0) >= 1
        })
        .await;
    let (status, changed) = match loss {
        Loss::Leave => {
            server
                .call(
                    Method::DELETE,
                    &format!("/guilds/{guild_id}/members/me"),
                    &carol,
                    None,
                )
                .await
        }
        Loss::Kick => {
            server
                .call(
                    Method::DELETE,
                    &format!("/guilds/{guild_id}/members/{}", carol.id),
                    &alice,
                    None,
                )
                .await
        }
        Loss::Permission => {
            server
                .call(
                    Method::PUT,
                    &format!("/channels/{channel_id}/overwrites/{}", carol.id),
                    &alice,
                    Some(json!({
                        "target_kind": "member",
                        "allow": 0,
                        "deny": Permissions::VIEW_CHANNEL.bits()
                    })),
                )
                .await
        }
        Loss::Block => {
            server
                .call(
                    Method::PUT,
                    &format!("/friends/{}/block", carol.id),
                    &alice,
                    None,
                )
                .await
        }
        Loss::Blocks => {
            server
                .call(
                    Method::PUT,
                    &format!("/friends/{}/block", alice.id),
                    &carol,
                    None,
                )
                .await
        }
        Loss::LeaveGroup => {
            let group_id = group.expect("group conversation");
            server
                .call(
                    Method::DELETE,
                    &format!("/dms/{group_id}/recipients/@me"),
                    &carol,
                    None,
                )
                .await
        }
        Loss::RemovedFromGroup => {
            let group_id = group.expect("group conversation");
            server
                .call(
                    Method::DELETE,
                    &format!("/dms/{group_id}/recipients/{}", carol.id),
                    &alice,
                    None,
                )
                .await
        }
    };
    assert!(status.is_success(), "{loss:?}: {changed}");
    let ready = alice_ws.review_settled(result_id).await;
    assert_eq!(ready["status"], "ready", "{ready}");
    assert!(
        carol_ws.quiet(REVIEW_UPDATE).await,
        "{loss:?}: a follower who lost access still hears the review"
    );
    let (status, _) = server
        .get(&format!("/activities/results/{result_id}/review"), &carol)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{loss:?}");
    rcord_server::app::wind_down(&server.state, None).await;
    let _ = std::fs::remove_file(&log);
}

#[tokio::test]
async fn a_follower_who_leaves_the_server_stops_hearing_the_review() {
    a_follower_stops_hearing_after(Loss::Leave).await;
}

#[tokio::test]
async fn a_follower_who_is_kicked_stops_hearing_the_review() {
    a_follower_stops_hearing_after(Loss::Kick).await;
}

#[tokio::test]
async fn a_follower_who_loses_the_channel_stops_hearing_the_review() {
    a_follower_stops_hearing_after(Loss::Permission).await;
}

#[tokio::test]
async fn a_follower_blocked_by_a_player_stops_hearing_the_review() {
    a_follower_stops_hearing_after(Loss::Block).await;
}

#[tokio::test]
async fn a_follower_who_blocks_a_player_stops_hearing_the_review() {
    a_follower_stops_hearing_after(Loss::Blocks).await;
}

#[tokio::test]
async fn a_follower_who_leaves_the_group_stops_hearing_the_review() {
    a_follower_stops_hearing_after(Loss::LeaveGroup).await;
}

#[tokio::test]
async fn a_follower_removed_from_the_group_stops_hearing_the_review() {
    a_follower_stops_hearing_after(Loss::RemovedFromGroup).await;
}

#[tokio::test]
async fn a_review_erased_while_running_stops_its_engine_and_frees_the_slot() {
    let log = scratch_log("fixa-erase");
    let server = spawn_chess(Some(engine("slow:3000", &log).await)).await;
    let (alice, bob, mut alice_ws, _bob_ws, _, _, erased) =
        chess_table(&server, "alice", "bob", &[]).await;
    let (carol, _dave, mut carol_ws, _dave_ws, _, _, waiting) =
        chess_table(&server, "carol", "dave", &[]).await;
    let (status, _) = server.review(erased, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    alice_ws.review_where(erased, "running").await;
    let (status, queued) = server.review(waiting, &carol, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{queued}");
    assert_eq!(queued["status"], "queued");
    let (status, gone) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &bob,
            Some(json!({ "password": CHESS_PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    let erased_at = Instant::now();
    let stopped = alice_ws.review_settled(erased).await;
    assert_eq!(stopped["status"], "failed", "{stopped}");
    assert_eq!(stopped["error"], "interrupted");
    carol_ws.review_where(waiting, "running").await;
    assert!(
        erased_at.elapsed() < Duration::from_millis(2_500),
        "the slot of the erased review is freed at once, not after its analysis: {:?}",
        erased_at.elapsed()
    );
    rcord_server::app::wind_down(&server.state, None).await;
    let _ = std::fs::remove_file(&log);
}

const STREAMING: &str = r#"{"enabled":true,"hide_invites":true,"hide_personal":true,"mute_notifications":false,"mute_sounds":true}"#;

pub(crate) async fn pushes_after(inbox: &Inbox, count: usize) -> Option<Vec<Vec<u8>>> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let pushes = inbox.lock().expect("inbox").clone();
        if pushes.len() > count {
            return Some(pushes);
        }
        if tokio::time::Instant::now() >= deadline {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

pub(crate) async fn offline(user_id: Snowflake) {
    let user = rcord_proto::ids::UserId::from_u64(user_id.as_u64());
    for _ in 0..100 {
        if !rcord_server::gateway::presence::is_connected(user) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the gateway sessions are still counted as connected");
}

#[tokio::test]
async fn the_streamer_mode_follows_the_account_across_sessions_and_into_push() {
    let (inbox, address) = push_service().await;
    let server = spawn_server_with("streamer", Some(address)).await;
    let alice = server.register("alice_stream").await;
    let bob = server.register("bob_stream").await;
    server.room(&alice, "Plateau", &[&bob]).await;
    let secret = random_secret();
    let auth = [7u8; 16];
    let (status, subscribed) = server
        .post(
            "/push/subscribe",
            &bob,
            json!({
                "endpoint": "https://push.example.test/push/bob",
                "keys": {
                    "p256dh": encode_base64url(&public_point(&secret)),
                    "auth": encode_base64url(&auth)
                }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{subscribed}");
    let mut desk = connect_as(&server, &bob).await;
    let mut phone = connect_as(&server, &bob).await;
    let streaming: Value = serde_json::from_str(STREAMING).expect("streamer json");
    let (status, saved) = server
        .patch(
            "/users/@me/settings",
            &bob,
            json!({ "ui": { "streamer_mode": streaming } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["ui"]["streamer_mode"], streaming);
    for session in [&mut desk, &mut phone] {
        let synced = dispatch_where(session, "USER_SETTINGS_UPDATE", |_| true)
            .await
            .expect("both sessions hear the change");
        assert_eq!(synced["ui"]["streamer_mode"], streaming);
    }
    let (status, reloaded) = server.get("/users/@me/settings", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        reloaded["ui"]["streamer_mode"], streaming,
        "kept after a reload"
    );

    for refused in [
        json!({ "enabled": "oui", "hide_invites": true, "hide_personal": true, "mute_notifications": false, "mute_sounds": true }),
        json!({ "enabled": true }),
        json!({ "enabled": true, "hide_invites": true, "hide_personal": true, "mute_notifications": false, "mute_sounds": true, "auto_obs": true }),
        json!("on"),
    ] {
        let (status, _) = server
            .patch(
                "/users/@me/settings",
                &bob,
                json!({ "ui": { "streamer_mode": refused } }),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    }
    let (_, unchanged) = server.get("/users/@me/settings", &bob).await;
    assert_eq!(
        unchanged["ui"]["streamer_mode"], streaming,
        "a refused value changes nothing"
    );

    let _ = desk.close(None).await;
    let _ = phone.close(None).await;
    offline(bob.id).await;
    let (status, dm) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = id_of(&dm["id"]);
    let say = |content: &'static str| {
        let server = &server;
        let alice = &alice;
        async move {
            let (status, sent) = server
                .post(
                    &format!("/dms/{dm_id}/messages"),
                    alice,
                    json!({ "content": content }),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{sent}");
        }
    };
    say("Mon adresse est 12 rue des Lilas").await;
    let pushes = pushes_after(&inbox, 0).await.expect("a veiled push");
    let veiled = decrypt(&pushes[0], &secret, &auth);
    assert_eq!(veiled["title"], "rcord");
    assert_eq!(veiled["body"], "Nouveau message");
    assert_eq!(veiled["silent"], true);
    assert_eq!(veiled["tag"], format!("dm-{dm_id}"));
    assert!(!veiled.to_string().contains("Lilas") && !veiled.to_string().contains("alice_stream"));

    let mut muted = streaming.clone();
    muted["mute_notifications"] = json!(true);
    let (status, _) = server
        .patch(
            "/users/@me/settings",
            &bob,
            json!({ "ui": { "streamer_mode": muted } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    say("Tu es là ?").await;
    assert!(
        pushes_after(&inbox, 1).await.is_none(),
        "notifications muted by the streamer mode send no push"
    );

    let mut off = muted.clone();
    off["enabled"] = json!(false);
    let (status, _) = server
        .patch(
            "/users/@me/settings",
            &bob,
            json!({ "ui": { "streamer_mode": off } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    say("Fin du live, on se voit demain").await;
    let pushes = pushes_after(&inbox, 1).await.expect("a plain push");
    let plain = decrypt(&pushes[1], &secret, &auth);
    assert_eq!(plain["title"], "alice_stream");
    assert_eq!(plain["body"], "Fin du live, on se voit demain");
    assert!(plain.get("silent").is_none(), "{plain}");
    server.cleanup().await;
}

pub(crate) async fn subscribe_push(
    server: &TestServer,
    account: &Account,
    name: &str,
) -> (SecretKey, [u8; 16]) {
    let secret = random_secret();
    let auth = [9u8; 16];
    let (status, subscribed) = server
        .post(
            "/push/subscribe",
            account,
            json!({
                "endpoint": format!("https://push.example.test/push/{name}"),
                "keys": {
                    "p256dh": encode_base64url(&public_point(&secret)),
                    "auth": encode_base64url(&auth)
                }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{subscribed}");
    (secret, auth)
}

pub(crate) async fn arrive_and_leave(server: &TestServer, account: &Account) {
    let mut session = connect_as(server, account).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let _ = session.close(None).await;
    offline(account.id).await;
}

#[tokio::test]
async fn a_friend_online_push_follows_the_streamer_mode() {
    let (inbox, address) = push_service().await;
    let server = spawn_server_with("streameralert", Some(address)).await;
    let alice = server.register("alice_alert").await;
    let bob = server.register("bob_alert").await;
    let (status, asked) = server
        .post("/friends", &alice, json!({ "user_id": bob.id.to_string() }))
        .await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    let (status, accepted) = server
        .call(Method::PUT, &format!("/friends/{}", alice.id), &bob, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    let (secret, auth) = subscribe_push(&server, &bob, "bob-alert").await;
    let (status, watched) = server
        .call(
            Method::PUT,
            &format!("/users/@me/online-alerts/{}", alice.id),
            &bob,
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{watched}");

    let mut mode: Value = serde_json::from_str(STREAMING).expect("streamer json");
    let (status, _) = server
        .patch(
            "/users/@me/settings",
            &bob,
            json!({ "ui": { "streamer_mode": mode } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    arrive_and_leave(&server, &alice).await;
    let pushes = pushes_after(&inbox, 0).await.expect("a veiled alert");
    let veiled = decrypt(&pushes[0], &secret, &auth);
    assert_eq!(veiled["title"], "rcord", "{veiled}");
    assert_eq!(veiled["body"], "Un de vos amis vient de se connecter.");
    assert_eq!(veiled["silent"], true);
    assert_eq!(veiled["tag"], format!("friend-online-{}", alice.id));
    assert!(!veiled.to_string().contains("alice_alert"), "{veiled}");

    mode["mute_notifications"] = json!(true);
    let (status, _) = server
        .patch(
            "/users/@me/settings",
            &bob,
            json!({ "ui": { "streamer_mode": mode } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    arrive_and_leave(&server, &alice).await;
    assert!(
        pushes_after(&inbox, 1).await.is_none(),
        "an alert muted by the streamer mode sends no push"
    );

    mode["enabled"] = json!(false);
    let (status, _) = server
        .patch(
            "/users/@me/settings",
            &bob,
            json!({ "ui": { "streamer_mode": mode } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    arrive_and_leave(&server, &alice).await;
    let pushes = pushes_after(&inbox, 1).await.expect("a plain alert");
    let plain = decrypt(&pushes[1], &secret, &auth);
    assert_eq!(plain["title"], "alice_alert est en ligne", "{plain}");
    assert!(plain.get("silent").is_none(), "{plain}");
    server.cleanup().await;
}
