use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::social::CLOSE_FRIENDS_MAX;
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
const PASSWORD: &str = "j22 correct horse battery";
const SECRET: &str = "0123456789abcdef0123456789abcdef";
const UNKNOWN_ID: u64 = 4_242_424_242;
const CROWD_FIRST: u64 = 900_000;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(60);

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
        "rcord-e2e-j22-{label}-{}-{stamp}",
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
        voice_token_secret: SECRET.into(),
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

fn listed(ids: &[&Account]) -> Value {
    json!(ids
        .iter()
        .map(|account| account.id.to_string())
        .collect::<Vec<_>>())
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

    async fn put(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::PUT, path, Some(&account.token), Some(json!({})))
            .await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, Some(&account.token), None)
            .await
    }

    async fn close(&self, account: &Account, friend: Snowflake) -> (StatusCode, Value) {
        self.put(&format!("/users/@me/close-friends/{friend}"), account)
            .await
    }

    async fn unclose(&self, account: &Account, friend: Snowflake) -> (StatusCode, Value) {
        self.delete(&format!("/users/@me/close-friends/{friend}"), account)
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

    async fn befriend(&self, left: &Account, right: &Account) {
        let (status, body) = self
            .call(
                Method::POST,
                "/friends",
                Some(&left.token),
                Some(json!({ "user_id": right.id })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "friend request: {body}");
        let (status, body) = self.put(&format!("/friends/{}", left.id), right).await;
        assert_eq!(status, StatusCode::OK, "friend accept: {body}");
    }

    async fn stored_rows(&self) -> i64 {
        let (rows,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM user_close_friends")
            .fetch_one(&self.state.db.pool)
            .await
            .expect("close friend rows");
        rows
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
async fn close_friends_are_added_listed_and_removed_with_every_session_told() {
    let server = spawn_server("lifecycle").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    server.befriend(&alice, &bob).await;
    let (status, pending) = server
        .call(
            Method::POST,
            "/friends",
            Some(&alice.token),
            Some(json!({ "user_id": dave.id })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{pending}");

    let (mut first, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["close_friends"], json!([]));
    assert_eq!(ready["settings"]["ui"]["dnd_allow_close_friends"], true);
    let (mut second, _) = connect_as(&server, &alice).await;
    let (mut watcher, _) = connect_as(&server, &bob).await;

    let (status, body) = server.close(&alice, bob.id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, listed(&[&bob]));
    for socket in [&mut first, &mut second] {
        let event = next_dispatch(socket, "CLOSE_FRIENDS_UPDATE").await;
        assert_eq!(event, json!({ "close_friends": listed(&[&bob]) }));
    }
    never_dispatched(&mut watcher, "CLOSE_FRIENDS_UPDATE").await;
    let (status, body) = server.get("/users/@me/close-friends", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, listed(&[&bob]));
    let (status, body) = server.get("/users/@me/close-friends", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));

    let (status, body) = server.close(&alice, bob.id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, listed(&[&bob]));
    never_dispatched(&mut first, "CLOSE_FRIENDS_UPDATE").await;

    for refused in [carol.id, dave.id, alice.id] {
        let (status, body) = server.close(&alice, refused).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}: {body}");
    }
    let (status, _) = server.close(&alice, Snowflake::from_u64(UNKNOWN_ID)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .unclose(&alice, Snowflake::from_u64(UNKNOWN_ID))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .call(Method::GET, "/users/@me/close-friends", None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (_, reloaded) = connect_as(&server, &alice).await;
    assert_eq!(reloaded["close_friends"], listed(&[&bob]));

    let (status, body) = server.unclose(&alice, bob.id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!([]));
    for socket in [&mut first, &mut second] {
        let event = next_dispatch(socket, "CLOSE_FRIENDS_UPDATE").await;
        assert_eq!(event, json!({ "close_friends": [] }));
    }
    let (status, body) = server.unclose(&alice, bob.id).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));
    never_dispatched(&mut first, "CLOSE_FRIENDS_UPDATE").await;
    let (_, emptied) = connect_as(&server, &alice).await;
    assert_eq!(emptied["close_friends"], json!([]));

    let (status, saved) = server
        .call(
            Method::PATCH,
            "/users/@me/settings",
            Some(&alice.token),
            Some(json!({ "ui": { "dnd_allow_close_friends": false } })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["ui"]["dnd_allow_close_friends"], false);
    let pushed = next_dispatch(&mut second, "USER_SETTINGS_UPDATE").await;
    assert_eq!(pushed["ui"]["dnd_allow_close_friends"], false);
    let (_, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["settings"]["ui"]["dnd_allow_close_friends"], false);
    let (status, refused) = server
        .call(
            Method::PATCH,
            "/users/@me/settings",
            Some(&alice.token),
            Some(json!({ "ui": { "dnd_allow_close_friends": "yes" } })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    server.cleanup().await;
}

#[tokio::test]
async fn unfriending_and_blocking_drop_close_friends_on_both_sides() {
    let server = spawn_server("severed").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    server.befriend(&alice, &bob).await;
    server.befriend(&alice, &carol).await;
    for (owner, friend) in [
        (&alice, &bob),
        (&bob, &alice),
        (&alice, &carol),
        (&carol, &alice),
    ] {
        let (status, body) = server.close(owner, friend.id).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    assert_eq!(server.stored_rows().await, 4);
    let (mut alice_socket, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["close_friends"], listed(&[&bob, &carol]));
    let (mut bob_socket, _) = connect_as(&server, &bob).await;
    let (mut carol_socket, _) = connect_as(&server, &carol).await;

    let (status, body) = server.delete(&format!("/friends/{}", bob.id), &alice).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let event = next_dispatch(&mut alice_socket, "CLOSE_FRIENDS_UPDATE").await;
    assert_eq!(event, json!({ "close_friends": listed(&[&carol]) }));
    let event = next_dispatch(&mut bob_socket, "CLOSE_FRIENDS_UPDATE").await;
    assert_eq!(event, json!({ "close_friends": [] }));
    never_dispatched(&mut carol_socket, "CLOSE_FRIENDS_UPDATE").await;
    let (status, body) = server.close(&alice, bob.id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let (status, body) = server
        .put(&format!("/friends/{}/block", alice.id), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let event = next_dispatch(&mut alice_socket, "CLOSE_FRIENDS_UPDATE").await;
    assert_eq!(event, json!({ "close_friends": [] }));
    let event = next_dispatch(&mut carol_socket, "CLOSE_FRIENDS_UPDATE").await;
    assert_eq!(event, json!({ "close_friends": [] }));
    assert_eq!(server.stored_rows().await, 0);
    for account in [&alice, &bob, &carol] {
        let (status, body) = server.get("/users/@me/close-friends", account).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!([]));
    }
    let (status, body) = server.close(&carol, alice.id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    server.cleanup().await;
}

#[tokio::test]
async fn close_friends_are_capped_exported_and_erased_with_the_account() {
    let server = spawn_server("export").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    server.befriend(&alice, &bob).await;
    server.befriend(&alice, &carol).await;
    let (status, body) = server.close(&alice, bob.id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server.close(&carol, alice.id).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, export) = server.get("/users/@me/export", &alice).await;
    assert_eq!(status, StatusCode::OK, "{export}");
    let exported = export["close_friends"].as_array().expect("close friends");
    assert_eq!(exported.len(), 1);
    assert_eq!(exported[0]["user_id"], json!(bob.id.to_string()));
    assert_eq!(exported[0]["username"], "bob");
    assert!(exported[0]["created_at"].as_i64().is_some_and(|at| at > 0));
    let (status, export) = server.get("/users/@me/export", &bob).await;
    assert_eq!(status, StatusCode::OK, "{export}");
    assert_eq!(export["close_friends"], json!([]));

    let pool = &server.state.db.pool;
    for offset in 0..CLOSE_FRIENDS_MAX as u64 - 1 {
        let filler = (CROWD_FIRST + offset) as i64;
        sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (?, ?, 'x')")
            .bind(filler)
            .bind(format!("filler{offset}"))
            .execute(pool)
            .await
            .expect("filler user");
        sqlx::query(
            "INSERT INTO user_close_friends (user_id, friend_id, created_at) VALUES (?, ?, 1)",
        )
        .bind(alice.id.as_u64() as i64)
        .bind(filler)
        .execute(pool)
        .await
        .expect("filler close friend");
    }
    let (status, body) = server.close(&alice, carol.id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body["message"]
        .as_str()
        .is_some_and(|message| message.contains(&CLOSE_FRIENDS_MAX.to_string())));
    sqlx::query("DELETE FROM user_close_friends WHERE user_id = ? AND friend_id >= ?")
        .bind(alice.id.as_u64() as i64)
        .bind(CROWD_FIRST as i64)
        .execute(pool)
        .await
        .expect("fillers removed");

    let (mut carol_socket, ready) = connect_as(&server, &carol).await;
    assert_eq!(ready["close_friends"], listed(&[&alice]));
    let (status, body) = server
        .call(
            Method::DELETE,
            "/users/@me",
            Some(&alice.token),
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let event = next_dispatch(&mut carol_socket, "CLOSE_FRIENDS_UPDATE").await;
    assert_eq!(event, json!({ "close_friends": [] }));
    assert_eq!(server.stored_rows().await, 0);
    let (status, body) = server.get("/users/@me/close-friends", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));
    server.cleanup().await;
}
