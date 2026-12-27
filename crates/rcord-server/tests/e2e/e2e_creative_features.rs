use aes_gcm::aead::{Aead, KeyInit, Nonce, Payload};
use aes_gcm::Aes256Gcm;
use futures_util::{SinkExt, StreamExt};
use hkdf::Hkdf;
use rand::RngCore;
use rcord_db::Db;
use rcord_proto::e2ee::{decode_base64url, encode_base64url};
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::whiteboard::WHITEBOARD_DRAW_LIMIT;
use rcord_proto::Permissions;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sha2::Sha256;
use std::net::SocketAddr;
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
const OP_HELLO: u64 = 10;
const OP_WHITEBOARD: u64 = 14;
const BOUNDARY: &str = "rcord-j30-boundary";
const FIRST_VIDEO: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
const SECOND_VIDEO: &str = "https://youtu.be/aqz-KE-bpKQ";
const MARKER: &str = "rendez-vous secret sous le vieux chene a minuit";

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
    db: Db,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j30-unused");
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
    let state = AppState::new(db.clone(), config);
    let worker = crate::common::next_worker();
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
        db,
    }
}

fn multipart(fields: &[(&str, String)], file: (&str, &str, &[u8])) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        let part = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        );
        body.extend_from_slice(part.as_bytes());
    }
    let (filename, content_type, bytes) = file;
    let head = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
    );
    body.extend_from_slice(head.as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "j30 correct horse battery" }))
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

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, Some(body)).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn upload(&self, account: &Account, dm_id: Snowflake) -> (StatusCode, Value) {
        let body = multipart(
            &[("dm_id", dm_id.to_string())],
            ("note.txt", "text/plain", MARKER.as_bytes()),
        );
        let response = self
            .client
            .post(self.url("/uploads"))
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
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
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

    async fn channel_of_kind(&self, owner: &Account, guild_id: Snowflake, kind: &str) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK);
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == kind)
            .and_then(|channel| channel["id"].snowflake())
            .expect("a channel of that kind")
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

    async fn watch(&self, account: &Account, command: Value) -> (StatusCode, Value) {
        self.post("/voice/watch", account, command).await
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

async fn quiet(socket: &mut Socket, event: &str) -> bool {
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
                if frame["t"] == event {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(_) => return true,
        }
    }
}

async fn count_until_quiet(socket: &mut Socket, event: &str, settle: Duration) -> usize {
    let mut seen = 0;
    loop {
        match tokio::time::timeout(settle, socket.next()).await {
            Err(_) => return seen,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["t"] == event {
                    seen += 1;
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(_) => return seen,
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

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

fn expected_position(event: &Value) -> f64 {
    let state = &event["state"];
    let position = state["position_secs"].as_f64().expect("position");
    if state["playing"] != true {
        return position;
    }
    let now = event["server_time_ms"].as_u64().expect("server time");
    let updated = state["updated_at_ms"].as_u64().expect("updated at");
    position + now.saturating_sub(updated) as f64 / 1000.0
}

fn entry_of(event: &Value) -> u64 {
    event["state"]["current"]["entry_id"]
        .as_u64()
        .expect("current entry")
}

fn revision_of(event: &Value) -> u64 {
    event["state"]["revision"].as_u64().expect("revision")
}

#[tokio::test]
async fn watch_together_is_shared_with_the_voice_channel_and_follows_its_host() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Cinema", &[&bob, &carol]).await;
    let lounge = server.channel_of_kind(&alice, guild_id, "voice").await;
    let mut alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;

    let (status, refused) = server
        .watch(&carol, json!({ "action": "start", "url": FIRST_VIDEO }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    server.join_voice(&alice, guild_id, lounge).await;
    server.join_voice(&bob, guild_id, lounge).await;
    let (status, idle) = server.get("/voice/watch", &bob).await;
    assert_eq!(status, StatusCode::OK, "{idle}");
    assert!(idle["state"].is_null(), "{idle}");
    assert!(idle["server_time_ms"].as_u64().is_some());
    let (status, missing) = server
        .watch(
            &bob,
            json!({ "action": "pause", "entry_id": 1, "position_secs": 3.0 }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
    let (status, invalid) = server
        .watch(
            &alice,
            json!({ "action": "start", "url": "https://evil.example/watch?v=dQw4w9WgXcQ" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}");
    assert!(server.get("/voice/watch", &alice).await.1["state"].is_null());

    let (status, started) = server
        .watch(&alice, json!({ "action": "start", "url": FIRST_VIDEO }))
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["state"]["host_id"].snowflake(), Some(alice.id));
    assert_eq!(started["state"]["current"]["video_id"], "dQw4w9WgXcQ");
    assert_eq!(started["state"]["playing"], true);
    assert_eq!(started["channel_id"].snowflake(), Some(lounge));
    let seen = dispatch_where(&mut bob_ws, "WATCH_STATE_UPDATE", |data| {
        data["state"]["revision"] == started["state"]["revision"]
    })
    .await;
    assert_eq!(seen["state"]["current"]["video_id"], "dQw4w9WgXcQ");
    assert!(quiet(&mut carol_ws, "WATCH_STATE_UPDATE").await);
    let entry = entry_of(&started);

    let (status, forbidden) = server
        .watch(
            &bob,
            json!({ "action": "pause", "entry_id": entry, "position_secs": 9.0 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{forbidden}");
    let (status, shared) = server
        .watch(
            &alice,
            json!({ "action": "set_shared", "shared_control": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{shared}");
    let (status, paused) = server
        .watch(
            &bob,
            json!({ "action": "pause", "entry_id": entry, "position_secs": 12.5 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    let heard = dispatch_where(&mut alice_ws, "WATCH_STATE_UPDATE", |data| {
        data["state"]["playing"] == false
    })
    .await;
    assert_eq!(heard["state"]["position_secs"], 12.5);
    assert_eq!(expected_position(&heard), 12.5);

    let (status, playing) = server
        .watch(
            &alice,
            json!({ "action": "play", "entry_id": entry, "position_secs": 12.5, "duration_secs": 213.0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{playing}");
    tokio::time::sleep(Duration::from_millis(600)).await;
    let (_, later) = server.get("/voice/watch", &bob).await;
    let position = expected_position(&later);
    assert!((13.0..15.0).contains(&position), "{position} {later}");
    assert_eq!(later["state"]["duration_secs"], 213.0);

    let (status, queued) = server
        .watch(&bob, json!({ "action": "enqueue", "url": SECOND_VIDEO }))
        .await;
    assert_eq!(status, StatusCode::OK, "{queued}");
    assert_eq!(queued["state"]["queue"][0]["video_id"], "aqz-KE-bpKQ");
    let before = revision_of(&queued);
    let (_, first_end) = server
        .watch(&alice, json!({ "action": "ended", "entry_id": entry }))
        .await;
    let (_, second_end) = server
        .watch(&bob, json!({ "action": "ended", "entry_id": entry }))
        .await;
    assert_eq!(first_end["state"]["current"]["video_id"], "aqz-KE-bpKQ");
    assert_eq!(revision_of(&first_end), before + 1);
    assert_eq!(revision_of(&second_end), before + 1);
    assert!(first_end["state"]["queue"]
        .as_array()
        .expect("queue")
        .is_empty());
    dispatch_where(&mut alice_ws, "WATCH_STATE_UPDATE", |data| {
        data["state"]["revision"] == first_end["state"]["revision"]
    })
    .await;
    assert!(quiet(&mut alice_ws, "WATCH_STATE_UPDATE").await);

    let (status, left) = server.post("/voice/leave", &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{left}");
    let handed = dispatch_where(&mut bob_ws, "WATCH_STATE_UPDATE", |data| {
        data["state"]["host_id"].snowflake() == Some(bob.id)
    })
    .await;
    assert_eq!(handed["state"]["current"]["video_id"], "aqz-KE-bpKQ");
    assert!(quiet(&mut alice_ws, "WATCH_STATE_UPDATE").await);
    let (status, stopped) = server.watch(&bob, json!({ "action": "stop" })).await;
    assert_eq!(status, StatusCode::OK, "{stopped}");
    assert!(stopped["state"].is_null());

    server.join_voice(&alice, guild_id, lounge).await;
    server
        .watch(&alice, json!({ "action": "start", "url": FIRST_VIDEO }))
        .await;
    server.post("/voice/leave", &alice, json!({})).await;
    server.post("/voice/leave", &bob, json!({})).await;
    server.join_voice(&bob, guild_id, lounge).await;
    let (status, fresh) = server.get("/voice/watch", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        fresh["state"].is_null(),
        "an emptied channel forgets its session: {fresh}"
    );
}

fn stroke(id: &str, points: Value, done: bool) -> Value {
    json!({ "kind": "stroke", "id": id, "tool": "pen", "color": "#ff8800", "width": 4, "points": points, "done": done })
}

#[tokio::test]
async fn whiteboard_ops_reach_the_other_viewers_survive_in_memory_and_are_rate_limited() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server
        .create_guild(&alice, "Atelier", &[&bob, &carol])
        .await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let lounge = server.channel_of_kind(&alice, guild_id, "voice").await;
    let mut alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;
    let board = format!("/channels/{general}/whiteboard");

    let (status, opened) = server.post(&board, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{opened}");
    assert_eq!(opened["opened_by"].snowflake(), Some(alice.id));
    assert_eq!(opened["can_draw"], true);
    assert_eq!(opened["can_moderate"], true);
    let (status, joined) = server.post(&board, &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["viewers"].as_array().map(Vec::len), Some(2));
    let presence = dispatch_where(&mut alice_ws, "WHITEBOARD_PRESENCE", |_| true).await;
    assert_eq!(presence["viewers"].as_array().map(Vec::len), Some(2));

    send_op(
        &mut alice_ws,
        OP_WHITEBOARD,
        json!({ "channel_id": general.to_string(), "op": stroke("a-1", json!([[10, 10], [20, 30]]), false) }),
    )
    .await;
    let relayed = dispatch_where(&mut bob_ws, "WHITEBOARD_OP", |_| true).await;
    assert_eq!(relayed["user_id"].snowflake(), Some(alice.id));
    assert_eq!(relayed["op"]["points"], json!([[10, 10], [20, 30]]));
    send_op(
        &mut alice_ws,
        OP_WHITEBOARD,
        json!({ "channel_id": general.to_string(), "op": stroke("a-1", json!([[40, 50]]), true) }),
    )
    .await;
    dispatch_where(&mut bob_ws, "WHITEBOARD_OP", |data| {
        data["op"]["done"] == true
    })
    .await;
    send_op(
        &mut bob_ws,
        OP_WHITEBOARD,
        json!({ "channel_id": general.to_string(), "op": { "kind": "cursor", "x": 800, "y": 450 } }),
    )
    .await;
    let cursor = dispatch_where(&mut alice_ws, "WHITEBOARD_OP", |data| {
        data["op"]["kind"] == "cursor"
    })
    .await;
    assert_eq!(cursor["user_id"].snowflake(), Some(bob.id));
    assert!(quiet(&mut carol_ws, "WHITEBOARD_OP").await);

    let (status, snapshot) = server.get(&board, &bob).await;
    assert_eq!(status, StatusCode::OK, "{snapshot}");
    let items = snapshot["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0]["op"]["points"],
        json!([[10, 10], [20, 30], [40, 50]])
    );
    assert_eq!(items[0]["author_id"].snowflake(), Some(alice.id));
    let (status, outsider) = server.get(&board, &carol).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{outsider}");

    send_op(
        &mut bob_ws,
        OP_WHITEBOARD,
        json!({ "channel_id": general.to_string(), "seq": 7, "op": { "kind": "clear" } }),
    )
    .await;
    let refused = dispatch_where(&mut bob_ws, "WHITEBOARD_REJECTED", |_| true).await;
    assert_eq!(refused["reason"], "forbidden");
    assert_eq!(refused["seq"], 7);

    let burst = WHITEBOARD_DRAW_LIMIT as usize + 60;
    for index in 0..burst {
        send_op(
            &mut alice_ws,
            OP_WHITEBOARD,
            json!({ "channel_id": general.to_string(), "op": stroke(&format!("b-{index}"), json!([[index % 1600, 5]]), true) }),
        )
        .await;
    }
    let throttled = dispatch_where(&mut alice_ws, "WHITEBOARD_REJECTED", |_| true).await;
    assert_eq!(throttled["reason"], "rate_limited");
    let delivered =
        count_until_quiet(&mut bob_ws, "WHITEBOARD_OP", Duration::from_millis(800)).await;
    assert_eq!(delivered, WHITEBOARD_DRAW_LIMIT as usize - 2);
    let (_, kept) = server.get(&board, &alice).await;
    assert_eq!(
        kept["items"].as_array().map(Vec::len),
        Some(WHITEBOARD_DRAW_LIMIT as usize - 1)
    );

    let (status, _) = server.delete(&board, &bob).await;
    assert_eq!(status, StatusCode::OK);
    let alone = dispatch_where(&mut alice_ws, "WHITEBOARD_PRESENCE", |data| {
        data["viewers"].as_array().map(Vec::len) == Some(1)
    })
    .await;
    assert_eq!(alone["viewers"][0].snowflake(), Some(alice.id));
    drop(alice_ws);
    let mut cleared = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (status, reopened) = server.post(&board, &carol, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{reopened}");
        if reopened["opened_by"].snowflake() == Some(carol.id) {
            assert!(reopened["items"].as_array().expect("items").is_empty());
            cleared = true;
            break;
        }
        server.delete(&board, &carol).await;
    }
    assert!(
        cleared,
        "the last viewer leaving the gateway drops the board"
    );

    let (status, voice_board) = server
        .post(&format!("/channels/{lounge}/whiteboard"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{voice_board}");
    let (status, dm) = server
        .post(
            "/dms",
            &bob,
            json!({ "recipient_ids": [carol.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = dm["id"].snowflake().expect("dm id");
    let (status, dm_board) = server
        .post(&format!("/dms/{dm_id}/whiteboard"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{dm_board}");
    let (status, foreign) = server
        .post(&format!("/dms/{dm_id}/whiteboard"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{foreign}");
}

#[tokio::test]
async fn whoever_loses_the_right_to_write_stops_drawing_without_leaving_the_board() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, "Droits", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let _alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let board = format!("/channels/{general}/whiteboard");
    for account in [&alice, &bob] {
        let (status, joined) = server.post(&board, account, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        assert_eq!(joined["can_draw"], true);
    }
    let everyone = format!("/channels/{general}/overwrites/{guild_id}");
    for (deny, draws) in [(Permissions::SEND_MESSAGES.bits(), false), (0, true)] {
        let (status, saved) = server
            .put(
                &everyone,
                &alice,
                json!({ "target_kind": "role", "allow": 0, "deny": deny }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        let mut followed = false;
        for attempt in 0..50 {
            let id = format!("{draws}-{attempt}");
            let op = stroke(&id, json!([[attempt, 5]]), true);
            send_op(
                &mut bob_ws,
                OP_WHITEBOARD,
                json!({ "channel_id": general.to_string(), "op": op }),
            )
            .await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            let (status, seen) = server.get(&board, &alice).await;
            assert_eq!(status, StatusCode::OK, "{seen}");
            assert_eq!(seen["viewers"].as_array().map(Vec::len), Some(2));
            let drawn = seen["items"].to_string().contains(&id);
            if drawn == draws {
                followed = true;
                break;
            }
        }
        assert!(followed, "the board follows the rights: {draws}");
    }
}

fn coordinate(seed: u8) -> String {
    encode_base64url(&[seed; 32])
}

fn public_jwk(seed: u8) -> Value {
    json!({ "kty": "EC", "crv": "P-256", "x": coordinate(seed), "y": coordinate(seed.wrapping_add(1)), "ext": true, "key_ops": [] })
}

fn conversation_key(dm_id: Snowflake) -> [u8; 32] {
    let mut key = [0u8; 32];
    Hkdf::<Sha256>::new(Some(b"rcord-j30-e2e"), &[42u8; 32])
        .expand(dm_id.to_string().as_bytes(), &mut key)
        .expect("32 bytes");
    key
}

fn seal(dm_id: Snowflake, key_id: &str, plaintext: &str) -> Value {
    let key = conversation_key(dm_id);
    let cipher = Aes256Gcm::new_from_slice(&key).expect("AES key");
    let mut nonce = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce);
    let sealed = cipher
        .encrypt(
            &Nonce::<Aes256Gcm>::from(nonce),
            Payload {
                msg: plaintext.as_bytes(),
                aad: dm_id.to_string().as_bytes(),
            },
        )
        .expect("sealed");
    json!({ "ciphertext": encode_base64url(&sealed), "nonce": encode_base64url(&nonce), "sender_key_id": key_id })
}

fn open(dm_id: Snowflake, payload: &Value) -> String {
    let key = conversation_key(dm_id);
    let cipher = Aes256Gcm::new_from_slice(&key).expect("AES key");
    let nonce: [u8; 12] = decode_base64url(payload["nonce"].as_str().expect("nonce"))
        .expect("nonce bytes")
        .try_into()
        .expect("12 bytes");
    let sealed = decode_base64url(payload["ciphertext"].as_str().expect("ciphertext"))
        .expect("ciphertext bytes");
    let opened = cipher
        .decrypt(
            &Nonce::<Aes256Gcm>::from(nonce),
            Payload {
                msg: &sealed,
                aad: dm_id.to_string().as_bytes(),
            },
        )
        .expect("authentic ciphertext");
    String::from_utf8(opened).expect("utf-8")
}

async fn rows_containing(db: &Db, needle: &str) -> Vec<String> {
    let tables: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
    )
    .fetch_all(&db.pool)
    .await
    .expect("tables");
    let mut found = Vec::new();
    for (table,) in tables {
        let columns: Vec<(String,)> =
            sqlx::query_as(&format!("SELECT name FROM pragma_table_info('{table}')"))
                .fetch_all(&db.pool)
                .await
                .expect("columns");
        for (column,) in columns {
            let sql =
                format!("SELECT COUNT(*) FROM \"{table}\" WHERE CAST(\"{column}\" AS TEXT) LIKE ?");
            let (hits,): (i64,) = sqlx::query_as(&sql)
                .bind(format!("%{needle}%"))
                .fetch_one(&db.pool)
                .await
                .expect("scan");
            if hits > 0 {
                found.push(format!("{table}.{column}"));
            }
        }
    }
    found
}

async fn count(db: &Db, sql: &str) -> i64 {
    let (value,): (i64,) = sqlx::query_as(sql).fetch_one(&db.pool).await.expect(sql);
    value
}

#[tokio::test]
async fn a_secret_conversation_stores_only_ciphertext_and_never_reaches_the_search_index() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.create_guild(&alice, "Club", &[&bob]).await;
    let mut alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;

    let (status, early) = server
        .post(
            "/dms/secret",
            &alice,
            json!({ "recipient_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{early}");
    assert_eq!(early["code"], 40038);
    let (status, nothing_yet) = server.get("/users/@me/e2ee-key", &alice).await;
    assert_eq!(status, StatusCode::OK, "no key yet is not an error");
    assert!(nothing_yet.is_null(), "{nothing_yet}");
    let mut private = public_jwk(3);
    private["d"] = json!(coordinate(9));
    let (status, leaked) = server
        .put(
            "/users/@me/e2ee-key",
            &alice,
            json!({ "public_key_jwk": private }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{leaked}");
    assert_eq!(
        count(&server.db, "SELECT COUNT(*) FROM user_e2ee_keys").await,
        0
    );
    let (status, alice_key) = server
        .put(
            "/users/@me/e2ee-key",
            &alice,
            json!({ "public_key_jwk": public_jwk(3) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{alice_key}");
    let alice_key_id = alice_key["key_id"].as_str().expect("key id").to_string();
    assert_eq!(alice_key_id.len(), 16);
    assert!(alice_key["public_key_jwk"].get("ext").is_none());
    let (status, bob_key) = server
        .put(
            "/users/@me/e2ee-key",
            &bob,
            json!({ "public_key_jwk": public_jwk(5) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{bob_key}");
    let bob_key_id = bob_key["key_id"].as_str().expect("key id").to_string();
    let (status, seen_key) = server
        .get(&format!("/users/{}/e2ee-key", bob.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{seen_key}");
    assert_eq!(seen_key["key_id"], bob_key["key_id"]);

    let (status, secret) = server
        .post(
            "/dms/secret",
            &alice,
            json!({ "recipient_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{secret}");
    assert_eq!(secret["is_encrypted"], true);
    let dm_id = secret["id"].snowflake().expect("secret id");
    let (_, again) = server
        .post(
            "/dms/secret",
            &bob,
            json!({ "recipient_id": alice.id.to_string() }),
        )
        .await;
    assert_eq!(again["id"].snowflake(), Some(dm_id));
    let (status, plain) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{plain}");
    let plain_id = plain["id"].snowflake().expect("plain id");
    assert_ne!(plain_id, dm_id);
    assert!(plain.get("is_encrypted").is_none());

    let messages = format!("/dms/{dm_id}/messages");
    let (status, cleartext) = server
        .post(&messages, &alice, json!({ "content": MARKER }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{cleartext}");
    assert_eq!(cleartext["code"], 40037);
    let (status, mixed) = server
        .post(
            &messages,
            &alice,
            json!({ "content": MARKER, "encrypted": seal(dm_id, &alice_key_id, MARKER) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{mixed}");
    assert_eq!(mixed["code"], 40037);
    let (status, polled) = server
        .post(
            &messages,
            &alice,
            json!({ "encrypted": seal(dm_id, &alice_key_id, MARKER), "poll": { "question": "Q ?", "answers": ["a", "b"] } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{polled}");
    let (status, impostor) = server
        .post(
            &messages,
            &alice,
            json!({ "encrypted": seal(dm_id, &bob_key_id, MARKER) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{impostor}");
    assert_eq!(impostor["code"], 40038);
    let (status, outside) = server
        .post(
            &format!("/dms/{plain_id}/messages"),
            &alice,
            json!({ "encrypted": seal(plain_id, &alice_key_id, MARKER) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outside}");
    assert_eq!(outside["code"], 40037);
    let (status, file) = server.upload(&alice, dm_id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{file}");
    let (status, ring) = server
        .post(&format!("/dms/{dm_id}/call/ring"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{ring}");
    let (status, board) = server
        .post(&format!("/dms/{dm_id}/whiteboard"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{board}");

    let sealed = seal(dm_id, &alice_key_id, MARKER);
    let (status, posted) = server
        .post(
            &messages,
            &alice,
            json!({ "content": "", "encrypted": sealed }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    assert_eq!(posted["content"], "");
    assert_eq!(posted["encrypted"], sealed);
    let message_id = posted["id"].snowflake().expect("message id");
    let delivered = dispatch_where(&mut bob_ws, "DM_MESSAGE_CREATE", |data| {
        data["message"]["id"].snowflake() == Some(message_id)
    })
    .await;
    assert_eq!(delivered["channel"]["is_encrypted"], true);
    assert_eq!(open(dm_id, &delivered["message"]["encrypted"]), MARKER);
    let (status, reply) = server
        .post(
            &messages,
            &bob,
            json!({ "encrypted": seal(dm_id, &bob_key_id, "bien recu"), "reply_to": message_id.to_string(), "silent": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert_eq!(reply["silent"], true);
    let (status, history) = server.get(&messages, &bob).await;
    assert_eq!(status, StatusCode::OK, "{history}");
    let listed = history.as_array().expect("history");
    assert_eq!(listed.len(), 2);
    assert_eq!(open(dm_id, &listed[0]["encrypted"]), MARKER);
    assert_eq!(open(dm_id, &listed[1]["encrypted"]), "bien recu");
    let (status, edited) = server
        .patch(
            &format!("{messages}/{message_id}"),
            &alice,
            json!({ "content": "modifie en clair" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{edited}");
    assert_eq!(edited["code"], 40037);

    let (status, plain_message) = server
        .post(
            &format!("/dms/{plain_id}/messages"),
            &alice,
            json!({ "content": "un vieux chene en clair" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{plain_message}");
    let control = rows_containing(&server.db, "un vieux chene en clair").await;
    assert!(
        control.contains(&"dm_messages.content".to_string()),
        "{control:?}"
    );
    assert!(rows_containing(&server.db, MARKER).await.is_empty());
    assert!(rows_containing(&server.db, "bien recu").await.is_empty());
    assert_eq!(
        count(
            &server.db,
            &format!("SELECT COUNT(*) FROM dm_messages_fts WHERE dm_id = {dm_id}")
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &server.db,
            "SELECT COUNT(*) FROM dm_messages_fts WHERE dm_messages_fts MATCH 'chene'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &server.db,
            &format!("SELECT COUNT(*) FROM dm_messages WHERE dm_id = {dm_id} AND content = '' AND ciphertext IS NOT NULL AND nonce IS NOT NULL AND sender_key_id IS NOT NULL")
        )
        .await,
        2
    );
    let (status, search) = server.get("/dms/search?q=minuit", &alice).await;
    assert_eq!(status, StatusCode::OK, "{search}");
    assert_eq!(search["total"], 0, "{search}");

    let (status, refused) = server
        .put(
            "/users/@me/e2ee-key",
            &bob,
            json!({ "public_key_jwk": public_jwk(11) }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(
        refused["code"], 40058,
        "replacing a published key needs sudo"
    );
    let (status, same) = server
        .put(
            "/users/@me/e2ee-key",
            &bob,
            json!({ "public_key_jwk": public_jwk(5) }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "republishing the same key stays free: {same}"
    );
    let (status, sudo) = server
        .post(
            "/auth/sudo",
            &bob,
            json!({ "password": "j30 correct horse battery" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sudo}");
    let (status, rotated) = server
        .put(
            "/users/@me/e2ee-key",
            &bob,
            json!({ "public_key_jwk": public_jwk(11) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rotated}");
    let warned = dispatch_where(&mut alice_ws, "E2EE_KEY_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id)
    })
    .await;
    assert_eq!(warned["key_id"], rotated["key_id"]);
    assert_eq!(warned["dm_ids"][0].snowflake(), Some(dm_id));
    let (status, stale) = server
        .post(
            &messages,
            &bob,
            json!({ "encrypted": seal(dm_id, &bob_key_id, "vieille clef") }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{stale}");
    assert_eq!(stale["code"], 40038);

    let (status, removed) = server
        .delete(&format!("{messages}/{message_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(
        count(
            &server.db,
            &format!("SELECT COUNT(*) FROM dm_messages WHERE id = {message_id} AND deleted = 1 AND ciphertext IS NULL AND nonce IS NULL")
        )
        .await,
        1
    );
}
