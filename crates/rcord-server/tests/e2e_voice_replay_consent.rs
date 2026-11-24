use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_VOICE_STATE: u64 = 4;
const OP_HELLO: u64 = 10;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(170);

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j29-unused");
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 16,
        voice_token_secret: SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server() -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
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
    }
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "j29 correct horse battery" }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, self.url(path))
            .bearer_auth(&account.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn create_guild(&self, owner: &Account, name: &str, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for guest in guests {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        guild_id
    }

    async fn voice_channels(&self, owner: &Account, guild_id: Snowflake) -> (Snowflake, Snowflake) {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK);
        let first = channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .and_then(|channel| channel["id"].snowflake())
            .expect("a voice channel");
        let (status, annex) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": "Annexe", "kind": "voice" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{annex}");
        (first, annex["id"].snowflake().expect("annex id"))
    }

    async fn join_voice(&self, account: &Account, guild_id: Snowflake, channel_id: Snowflake) {
        let (status, body) = self
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": guild_id, "channel_id": channel_id }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn consent(&self, account: &Account, allowed: Value) -> (StatusCode, Value) {
        self.patch(
            "/voice/state",
            account,
            json!({ "allow_voice_replay": allowed }),
        )
        .await
    }
}

async fn next_frame(socket: &mut Socket) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("gateway activity before timeout")
            .and_then(Result::ok)
            .expect("gateway still open");
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).expect("gateway json");
        }
    }
}

async fn dispatch_where(socket: &mut Socket, event: &str, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

async fn quiet_about(socket: &mut Socket, event: &str, user: Snowflake) -> bool {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return true;
        }
        match tokio::time::timeout(remaining, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["t"] == event && frame["d"]["user_id"].snowflake() == Some(user) {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(_) => return true,
        }
    }
}

async fn send_op(socket: &mut Socket, op: u64, data: Value) {
    let frame = json!({ "op": op, "d": data });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("gateway send");
}

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    (socket, ready)
}

fn consents(data: &Value) -> bool {
    data["allow_voice_replay"] == true
}

async fn state_of(socket: &mut Socket, user: &Account) -> Value {
    dispatch_where(socket, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(user.id)
    })
    .await
}

fn ready_voice_state(ready: &Value, user: &Account) -> Option<Value> {
    ready["voice_states"].as_array().and_then(|states| {
        states
            .iter()
            .find(|state| state["user_id"].snowflake() == Some(user.id))
            .cloned()
    })
}

#[tokio::test]
async fn voice_replay_consent_is_off_by_default_announced_to_the_channel_and_withdrawn() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Replay", &[&bob, &carol]).await;
    let (lounge, _) = server.voice_channels(&alice, guild_id).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let (status, refused) = server.consent(&alice, json!(true)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    server.join_voice(&alice, guild_id, lounge).await;
    let joined = state_of(&mut bob_ws, &alice).await;
    assert_eq!(joined["channel_id"].snowflake(), Some(lounge));
    assert!(joined.get("allow_voice_replay").is_none(), "{joined}");
    server.join_voice(&bob, guild_id, lounge).await;

    let (status, empty) = server.patch("/voice/state", &alice, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{empty}");
    let (status, malformed) = server.consent(&alice, json!("oui")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{malformed}");

    let (status, granted) = server.consent(&alice, json!(true)).await;
    assert_eq!(status, StatusCode::OK, "{granted}");
    assert_eq!(granted["allow_voice_replay"], true);
    assert_eq!(granted["user_id"].snowflake(), Some(alice.id));
    let announced = dispatch_where(&mut bob_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(alice.id) && consents(data)
    })
    .await;
    assert_eq!(announced["channel_id"].snowflake(), Some(lounge));

    let (status, again) = server.consent(&alice, json!(true)).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert!(quiet_about(&mut bob_ws, "VOICE_STATE_UPDATE", alice.id).await);

    let (_, carol_ready) = connect_as(&server, &carol).await;
    let snapshot = ready_voice_state(&carol_ready, &alice).expect("alice in the snapshot");
    assert_eq!(snapshot["allow_voice_replay"], true, "{snapshot}");
    let bob_snapshot = ready_voice_state(&carol_ready, &bob).expect("bob in the snapshot");
    assert!(bob_snapshot.get("allow_voice_replay").is_none());

    send_op(
        &mut bob_ws,
        OP_VOICE_STATE,
        json!({ "guild_id": guild_id, "channel_id": lounge, "self_mute": true }),
    )
    .await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    send_op(
        &mut alice_ws,
        OP_VOICE_STATE,
        json!({ "guild_id": guild_id, "channel_id": lounge, "self_mute": true }),
    )
    .await;
    let muted = dispatch_where(&mut bob_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(alice.id) && data["self_mute"] == true
    })
    .await;
    assert_eq!(muted["allow_voice_replay"], true, "{muted}");

    let (status, withdrawn) = server.consent(&alice, json!(false)).await;
    assert_eq!(status, StatusCode::OK, "{withdrawn}");
    assert!(withdrawn.get("allow_voice_replay").is_none());
    let revoked = dispatch_where(&mut bob_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(alice.id) && !consents(data)
    })
    .await;
    assert_eq!(revoked["channel_id"].snowflake(), Some(lounge));
}

#[tokio::test]
async fn voice_replay_consent_lapses_on_a_new_channel_a_move_and_a_departure() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, "Replay", &[&bob]).await;
    let (lounge, annex) = server.voice_channels(&alice, guild_id).await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;

    server.join_voice(&bob, guild_id, lounge).await;
    let (status, _) = server.consent(&bob, json!(true)).await;
    assert_eq!(status, StatusCode::OK);
    dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && consents(data)
    })
    .await;

    server.join_voice(&bob, guild_id, annex).await;
    let switched = dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && data["channel_id"].snowflake() == Some(annex)
    })
    .await;
    assert!(!consents(&switched), "{switched}");

    let (status, _) = server.consent(&bob, json!(true)).await;
    assert_eq!(status, StatusCode::OK);
    dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && consents(data)
    })
    .await;
    let (status, moved) = server
        .patch(
            &format!("/guilds/{guild_id}/members/{}/voice", bob.id),
            &alice,
            json!({ "channel_id": lounge }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    let relocated = dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id)
            && data["channel_id"].snowflake() == Some(lounge)
    })
    .await;
    assert!(!consents(&relocated), "{relocated}");

    let (status, _) = server.consent(&bob, json!(true)).await;
    assert_eq!(status, StatusCode::OK);
    dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && consents(data)
    })
    .await;
    let (status, _) = server.post("/voice/leave", &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let departed = dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && data["channel_id"].is_null()
    })
    .await;
    assert!(!consents(&departed));
    server.join_voice(&bob, guild_id, lounge).await;
    let back = dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id)
            && data["channel_id"].snowflake() == Some(lounge)
    })
    .await;
    assert!(!consents(&back), "{back}");
}

#[tokio::test]
async fn a_private_call_carries_replay_consent_in_its_participants() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.create_guild(&alice, "Commun", &[&bob]).await;
    let (status, dm) = server
        .post("/dms", &alice, json!({ "recipient_ids": [bob.id] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = dm["id"].snowflake().expect("dm id");
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (status, joined) = server
        .post("/voice/join", &alice, json!({ "dm_id": dm_id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, granted) = server.consent(&alice, json!(true)).await;
    assert_eq!(status, StatusCode::OK, "{granted}");
    assert!(granted["guild_id"].is_null());
    let call = dispatch_where(&mut bob_ws, "CALL_UPDATE", |data| {
        data["dm_id"].snowflake() == Some(dm_id)
            && data["participants"].as_array().is_some_and(|people| {
                people.iter().any(|person| {
                    person["user_id"].snowflake() == Some(alice.id)
                        && person["allow_voice_replay"] == true
                })
            })
    })
    .await;
    assert_eq!(call["caller_id"].snowflake(), Some(alice.id));
    let (status, _) = server.consent(&alice, json!(false)).await;
    assert_eq!(status, StatusCode::OK);
    dispatch_where(&mut bob_ws, "CALL_UPDATE", |data| {
        data["dm_id"].snowflake() == Some(dm_id)
            && data["participants"].as_array().is_some_and(|people| {
                people.iter().any(|person| {
                    person["user_id"].snowflake() == Some(alice.id)
                        && person.get("allow_voice_replay").is_none()
                })
            })
    })
    .await;
}
