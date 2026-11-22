use futures_util::{SinkExt, StreamExt};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::thread::THREAD_ARCHIVED_CODE;
use rcord_proto::Permissions;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
use reqwest::header::CONTENT_TYPE;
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
const PASSWORD: &str = "j20 correct horse battery";
const SECRET: &str = "0123456789abcdef0123456789abcdef";
const BOUNDARY: &str = "rcordj20boundary";
const UNKNOWN_ID: u64 = 4_242_424_242;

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

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j20-{label}-{}-{stamp}",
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

fn ids_of(listed: &Value, field: &str) -> Vec<String> {
    listed
        .as_array()
        .expect("array")
        .iter()
        .map(|entry| entry[field].as_str().expect("identifier").to_string())
        .collect()
}

fn hit_ids(results: &Value) -> Vec<String> {
    results["hits"]
        .as_array()
        .expect("hits")
        .iter()
        .map(|hit| {
            hit["message"]["id"]
                .as_str()
                .expect("message id")
                .to_string()
        })
        .collect()
}

fn texts(ids: &[Snowflake]) -> Vec<String> {
    ids.iter().map(Snowflake::to_string).collect()
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn picture(width: u32, height: u32) -> Vec<u8> {
    let image = DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        Rgb([(x % 256) as u8, (y % 256) as u8, 120])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut cursor, ImageFormat::Png)
        .expect("encoded image");
    cursor.into_inner()
}

fn multipart(fields: &[(&str, String)], file: (&str, &str, &[u8])) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    let (filename, content_type, bytes) = file;
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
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

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, Some(&account.token), None)
            .await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, Some(&account.token), None)
            .await
    }

    async fn form(&self, path: &str, account: &Account, body: Vec<u8>) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url(path))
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

    async fn public_status(&self, path: &str) -> (StatusCode, String) {
        let response = self
            .client
            .get(format!("{}{path}", self.http))
            .send()
            .await
            .expect("public request");
        let kind = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        (response.status(), kind)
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

    async fn channel_of_kind(
        &self,
        account: &Account,
        guild_id: Snowflake,
        kind: &str,
    ) -> Snowflake {
        let (status, listed) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let found = listed
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == kind)
            .expect("default channel")
            .clone();
        id_of(&found["id"])
    }

    async fn befriend(&self, left: &Account, right: &Account) {
        let (status, body) = self
            .post("/friends", left, json!({ "user_id": right.id }))
            .await;
        assert_eq!(status, StatusCode::OK, "friend request: {body}");
        let (status, body) = self
            .put(&format!("/friends/{}", left.id), right, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "friend accept: {body}");
    }

    async fn open_dm(&self, owner: &Account, others: &[&Account]) -> (StatusCode, Value) {
        let recipients: Vec<Snowflake> = others.iter().map(|other| other.id).collect();
        self.post("/dms", owner, json!({ "recipient_ids": recipients }))
            .await
    }

    async fn said(&self, account: &Account, channel_id: Snowflake, body: Value) -> Value {
        let (status, message) = self
            .post(&format!("/channels/{channel_id}/messages"), account, body)
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        message
    }

    async fn uploaded(
        &self,
        account: &Account,
        target: (&str, Snowflake),
        file: (&str, &str, &[u8]),
    ) -> Snowflake {
        let fields = [(target.0, target.1.to_string())];
        let (status, attachment) = self
            .form("/uploads", account, multipart(&fields, file))
            .await;
        assert_eq!(status, StatusCode::OK, "upload {}: {attachment}", file.0);
        id_of(&attachment["id"])
    }

    async fn settings(&self, account: &Account, ui: Value) -> (StatusCode, Value) {
        self.patch("/users/@me/settings", account, json!({ "ui": ui }))
            .await
    }

    async fn rows(&self, sql: &str, id: Snowflake) -> i64 {
        let (rows,) = sqlx::query_as::<_, (i64,)>(sql)
            .bind(id.as_u64() as i64)
            .fetch_one(&self.state.db.pool)
            .await
            .expect(sql);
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

async fn dispatch_where(
    socket: &mut Socket,
    event: &str,
    accepts: impl Fn(&Value) -> bool,
) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event && accepts(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

async fn next_dispatch(socket: &mut Socket, event: &str) -> Value {
    dispatch_where(socket, event, |_| true).await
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
async fn group_conversations_are_renamed_grown_and_shrunk_with_their_call_kept_in_sync() {
    let server = spawn_server("groups").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    for friend in [&bob, &carol, &dave, &erin] {
        server.befriend(&alice, friend).await;
    }
    let (status, direct) = server.open_dm(&alice, &[&bob]).await;
    assert_eq!(status, StatusCode::OK, "{direct}");
    let direct_id = id_of(&direct["id"]);
    assert_eq!(direct["owner_id"], Value::Null);
    let (status, group) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id, carol.id], "name": "Projet" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{group}");
    let group_id = id_of(&group["id"]);
    assert_eq!(group["owner_id"], json!(alice.id.to_string()));
    assert_eq!(group["icon_url"], Value::Null);
    let path = format!("/dms/{group_id}");
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut carol_ws, _) = connect_as(&server, &carol).await;
    let (mut dave_ws, _) = connect_as(&server, &dave).await;
    let (mut erin_ws, _) = connect_as(&server, &erin).await;

    let (status, renamed) = server
        .patch(&path, &bob, json!({ "name": "  Sortie du week-end " }))
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    assert_eq!(renamed["name"], "Sortie du week-end");
    let seen = next_dispatch(&mut carol_ws, "DM_UPDATE").await;
    assert_eq!(seen["id"], json!(group_id.to_string()));
    assert_eq!(seen["name"], "Sortie du week-end");
    let (status, cleared) = server.patch(&path, &carol, json!({ "name": null })).await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["name"], Value::Null);
    for (who, target, body, expected) in [
        (
            &dave,
            path.clone(),
            json!({ "name": "Intrus" }),
            StatusCode::NOT_FOUND,
        ),
        (
            &alice,
            format!("/dms/{direct_id}"),
            json!({ "name": "Duo" }),
            StatusCode::BAD_REQUEST,
        ),
        (&alice, path.clone(), json!({}), StatusCode::BAD_REQUEST),
        (
            &alice,
            path.clone(),
            json!({ "name": "x".repeat(101) }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, refused) = server.patch(&target, who, body).await;
        assert_eq!(status, expected, "{refused}");
    }

    let png = picture(300, 200);
    let fields: [(&str, String); 0] = [];
    let (status, pictured) = server
        .form(
            &format!("{path}/icon"),
            &carol,
            multipart(&fields, ("groupe.png", "image/png", &png)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{pictured}");
    let icon = pictured["icon_url"].as_str().expect("icon url").to_string();
    assert!(icon.starts_with("/api/v1/avatars/"), "{icon}");
    let seen = dispatch_where(&mut alice_ws, "DM_UPDATE", |data| {
        data["icon_url"].is_string()
    })
    .await;
    assert_eq!(seen["icon_url"], json!(icon));
    let (status, kind) = server.public_status(&icon).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/png"));
    let (status, refused) = server
        .form(
            &format!("{path}/icon"),
            &dave,
            multipart(&fields, ("groupe.png", "image/png", &png)),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, refused) = server
        .form(
            &format!("{path}/icon"),
            &alice,
            multipart(&fields, ("notes.txt", "text/plain", b"pas une image")),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, bare) = server.delete(&format!("{path}/icon"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{bare}");
    assert_eq!(bare["icon_url"], Value::Null);
    assert_eq!(server.public_status(&icon).await.0, StatusCode::NOT_FOUND);

    let seat = |target: &Account| format!("{path}/recipients/{}", target.id);
    let (status, refused) = server.put(&seat(&dave), &bob, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = server
        .put(
            &format!("{path}/recipients/{UNKNOWN_ID}"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, refused) = server
        .put(
            &format!("/dms/{direct_id}/recipients/{}", carol.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, grown) = server.put(&seat(&dave), &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{grown}");
    assert_eq!(grown["recipients"].as_array().map(Vec::len), Some(4));
    let welcomed = next_dispatch(&mut dave_ws, "DM_UPDATE").await;
    assert_eq!(welcomed["id"], json!(group_id.to_string()));
    assert_eq!(welcomed["recipients"].as_array().map(Vec::len), Some(4));
    let (status, again) = server.put(&seat(&dave), &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["recipients"].as_array().map(Vec::len), Some(4));
    let (status, listed) = server.get("/dms", &dave).await;
    assert_eq!(status, StatusCode::OK);
    assert!(ids_of(&listed, "id").contains(&group_id.to_string()));
    let (status, states) = server.get("/read-states", &dave).await;
    assert_eq!(status, StatusCode::OK, "{states}");

    let mut extras = Vec::new();
    for index in 0..7 {
        let extra = server.register(&format!("invite{index}")).await;
        server.befriend(&alice, &extra).await;
        extras.push(extra);
    }
    for extra in &extras[..6] {
        let (status, grown) = server.put(&seat(extra), &alice, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{grown}");
    }
    let (status, full) = server.put(&seat(&extras[6]), &alice, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{full}");
    let (status, crowded) = server.get(&path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(crowded["recipients"].as_array().map(Vec::len), Some(10));
    for extra in &extras[..6] {
        let (status, body) = server
            .delete(&format!("{path}/recipients/@me"), extra)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    let (status, joined) = server
        .post("/voice/join", &alice, json!({ "dm_id": group_id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let ringing = dispatch_where(&mut bob_ws, "CALL_RINGING", |data| {
        data["dm_id"] == json!(group_id.to_string())
    })
    .await;
    assert!(ringing["ringing"]
        .as_array()
        .expect("ringing")
        .contains(&json!(bob.id.to_string())));
    let (status, joined) = server
        .post("/voice/join", &bob, json!({ "dm_id": group_id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    dispatch_where(&mut alice_ws, "CALL_UPDATE", |data| {
        data["participants"].as_array().map(Vec::len) == Some(2)
    })
    .await;

    let (status, refused) = server.delete(&seat(&dave), &carol).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, removed) = server.delete(&seat(&bob), &alice).await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    let ended = dispatch_where(&mut bob_ws, "CALL_ENDED", |data| {
        data["dm_id"] == json!(group_id.to_string())
    })
    .await;
    assert_eq!(ended["reason"], "left");
    let gone = next_dispatch(&mut bob_ws, "DM_DELETE").await;
    assert_eq!(gone["id"], json!(group_id.to_string()));
    let shrunk = dispatch_where(&mut alice_ws, "DM_UPDATE", |data| {
        data["recipients"].as_array().map(Vec::len) == Some(3)
    })
    .await;
    assert!(!ids_of(&shrunk["recipients"], "id").contains(&bob.id.to_string()));
    assert_eq!(server.get(&path, &bob).await.0, StatusCode::NOT_FOUND);
    let (status, refused) = server
        .post("/voice/join", &bob, json!({ "dm_id": group_id }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, refused) = server.delete(&seat(&bob), &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");

    let (status, grown) = server.put(&seat(&erin), &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{grown}");
    let welcomed = next_dispatch(&mut erin_ws, "DM_UPDATE").await;
    assert_eq!(welcomed["id"], json!(group_id.to_string()));
    let ongoing = dispatch_where(&mut erin_ws, "CALL_UPDATE", |data| {
        data["dm_id"] == json!(group_id.to_string())
    })
    .await;
    let seated = ids_of(&ongoing["participants"], "user_id");
    assert_eq!(seated, [alice.id.to_string()]);

    let (status, body) = server
        .delete(&format!("{path}/recipients/@me"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let gone = next_dispatch(&mut carol_ws, "DM_DELETE").await;
    assert_eq!(gone["id"], json!(group_id.to_string()));
    let (status, body) = server
        .delete(&format!("{path}/recipients/@me"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let inherited = dispatch_where(&mut dave_ws, "DM_UPDATE", |data| {
        data["recipients"].as_array().map(Vec::len) == Some(2)
    })
    .await;
    assert_eq!(inherited["owner_id"], json!(dave.id.to_string()));
    let (status, refused) = server
        .post("/voice/join", &alice, json!({ "dm_id": group_id }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, removed) = server.delete(&seat(&erin), &dave).await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    let (status, message) = server
        .post(
            &format!("{path}/messages"),
            &dave,
            json!({ "content": "dernier message" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{message}");
    let (status, body) = server
        .delete(&format!("{path}/recipients/@me"), &dave)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(server.get(&path, &dave).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        server
            .rows("SELECT COUNT(*) FROM dm_channels WHERE id = ?", group_id)
            .await,
        0
    );
    assert_eq!(
        server
            .rows("SELECT COUNT(*) FROM dm_messages WHERE dm_id = ?", group_id)
            .await,
        0
    );
    assert_eq!(
        server.get(&format!("/dms/{direct_id}"), &bob).await.0,
        StatusCode::OK
    );
    server.cleanup().await;
}

#[tokio::test]
async fn privacy_settings_gate_new_conversations_and_friend_requests() {
    let server = spawn_server("privacy").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    server.guild(&alice, "Commun", &[&bob]).await;
    let (mut alice_ws, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["settings"]["ui"]["dm_privacy"], "guild_members");
    assert_eq!(
        ready["settings"]["ui"]["friend_request_privacy"],
        "everyone"
    );

    let (status, refused) = server.open_dm(&carol, &[&alice]).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, opened) = server.open_dm(&bob, &[&alice]).await;
    assert_eq!(status, StatusCode::OK, "{opened}");

    let (status, saved) = server
        .settings(&alice, json!({ "dm_privacy": "everyone" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["ui"]["dm_privacy"], "everyone");
    assert_eq!(saved["ui"]["theme"], "dark");
    let pushed = next_dispatch(&mut alice_ws, "USER_SETTINGS_UPDATE").await;
    assert_eq!(pushed["ui"]["dm_privacy"], "everyone");
    let (status, opened) = server.open_dm(&carol, &[&alice]).await;
    assert_eq!(status, StatusCode::OK, "{opened}");

    let (status, saved) = server
        .settings(&alice, json!({ "dm_privacy": "friends_only" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    for stranger in [&bob, &carol, &dave] {
        let (status, refused) = server.open_dm(stranger, &[&alice]).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    }
    let (status, opened) = server.open_dm(&alice, &[&bob]).await;
    assert_eq!(status, StatusCode::OK, "{opened}");

    let (status, saved) = server
        .settings(&alice, json!({ "friend_request_privacy": "none" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["ui"]["friend_request_privacy"], "none");
    assert_eq!(saved["ui"]["dm_privacy"], "friends_only");
    for stranger in [&bob, &carol] {
        let (status, refused) = server
            .post("/friends", stranger, json!({ "user_id": alice.id }))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    }
    let (status, listed) = server.get("/friends", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(0));

    let (status, pending) = server
        .post("/friends", &alice, json!({ "user_id": dave.id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{pending}");
    assert_eq!(pending["kind"], "pending_out");
    let (status, accepted) = server
        .post("/friends", &dave, json!({ "user_id": alice.id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    assert_eq!(accepted["kind"], "friend");
    let (status, opened) = server.open_dm(&dave, &[&alice]).await;
    assert_eq!(status, StatusCode::OK, "{opened}");

    let (status, saved) = server
        .settings(&alice, json!({ "friend_request_privacy": "guild_members" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, refused) = server
        .post("/friends", &carol, json!({ "username": "alice" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, pending) = server
        .post("/friends", &bob, json!({ "user_id": alice.id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{pending}");
    assert_eq!(pending["kind"], "pending_out");

    let (status, saved) = server
        .settings(&alice, json!({ "friend_request_privacy": "everyone" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, pending) = server
        .post("/friends", &carol, json!({ "user_id": alice.id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{pending}");
    for invalid in [
        json!({ "dm_privacy": "nobody" }),
        json!({ "friend_request_privacy": "friends_only" }),
    ] {
        let (status, refused) = server.settings(&alice, invalid).await;
        assert!(status.is_client_error(), "{status} {refused}");
    }
    let (status, kept) = server.get("/users/@me/settings", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kept["ui"]["dm_privacy"], "friends_only");
    assert_eq!(kept["ui"]["friend_request_privacy"], "everyone");
    server.cleanup().await;
}

#[tokio::test]
async fn search_filters_combine_with_text_in_guilds_and_private_conversations() {
    let server = spawn_server("search").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.guild(&alice, "Recherche", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let png = picture(64, 64);
    let image_id = server
        .uploaded(
            &alice,
            ("channel_id", general),
            ("plan.png", "image/png", &png),
        )
        .await;
    let text_id = server
        .uploaded(
            &bob,
            ("channel_id", general),
            ("compte-rendu.txt", "text/plain", b"compte rendu"),
        )
        .await;
    let first = id_of(
        &server
            .said(
                &alice,
                general,
                json!({ "content": "plan du projet", "attachment_ids": [image_id] }),
            )
            .await["id"],
    );
    let second = id_of(
        &server
            .said(
                &bob,
                general,
                json!({
                    "content": "compte rendu projet https://rcord.invalid/page",
                    "attachment_ids": [text_id]
                }),
            )
            .await["id"],
    );
    let third = id_of(
        &server
            .said(&alice, general, json!({ "content": "sans rapport" }))
            .await["id"],
    );
    let fourth = id_of(
        &server
            .said(
                &bob,
                general,
                json!({ "content": "vieux lien http://rcord.invalid/ancien" }),
            )
            .await["id"],
    );
    let search = |query: String| {
        let path = format!("/guilds/{guild_id}/search?{query}");
        let server = &server;
        let alice = &alice;
        async move { server.get(&path, alice).await }
    };
    let expect = |results: &(StatusCode, Value), ids: &[Snowflake]| {
        assert_eq!(results.0, StatusCode::OK, "{}", results.1);
        assert_eq!(hit_ids(&results.1), texts(ids), "{}", results.1);
        assert_eq!(results.1["total"], json!(ids.len()));
    };
    expect(
        &search(format!("author_id={}&sort=date", bob.id)).await,
        &[fourth, second],
    );
    expect(
        &search(format!("q=projet&author_id={}", bob.id)).await,
        &[second],
    );
    expect(&search("has=image".into()).await, &[first]);
    expect(&search("has=file&sort=date".into()).await, &[second, first]);
    expect(&search("has=link".into()).await, &[fourth, second]);
    expect(&search("has=embed".into()).await, &[second]);
    expect(
        &search(format!("has=link&before={fourth}")).await,
        &[second],
    );
    expect(
        &search(format!("after={second}&sort=date")).await,
        &[fourth, third],
    );
    expect(
        &search("after=1700000000&has=file".into()).await,
        &[second, first],
    );
    expect(&search("before=1700000000&has=file".into()).await, &[]);
    expect(
        &search(format!(
            "after={}&before={}&has=link",
            now_secs() - 3600,
            (now_secs() + 3600) * 1000
        ))
        .await,
        &[fourth, second],
    );
    expect(
        &search(format!("channel_id={general}&has=image&q=plan")).await,
        &[first],
    );
    expect(&search("q=***&has=image".into()).await, &[]);
    let hit = search("has=image".into()).await.1;
    assert_eq!(
        hit["hits"][0]["message"]["attachments"][0]["filename"],
        "plan.png"
    );
    for refused in ["", "q=", "has=video", "author_id=alice", "q=%20%20"] {
        let (status, body) = search(refused.to_string()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}: {body}");
    }
    let (status, body) = server
        .get(&format!("/guilds/{guild_id}/search?has=link"), &carol)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let (status, dm) = server.open_dm(&alice, &[&bob]).await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = id_of(&dm["id"]);
    let photo_id = server
        .uploaded(&bob, ("dm_id", dm_id), ("photo.png", "image/png", &png))
        .await;
    let mut sent = Vec::new();
    for (author, body) in [
        (&alice, json!({ "content": "ordre du jour" })),
        (
            &bob,
            json!({ "content": "la photo du jour", "attachment_ids": [photo_id] }),
        ),
        (&bob, json!({ "content": "voir https://rcord.invalid/doc" })),
    ] {
        let (status, message) = server
            .post(&format!("/dms/{dm_id}/messages"), author, body)
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        sent.push(id_of(&message["id"]));
    }
    let direct = |query: String| {
        let path = format!("/dms/search?{query}");
        let server = &server;
        let alice = &alice;
        async move { server.get(&path, alice).await }
    };
    expect(&direct("has=image".into()).await, &[sent[1]]);
    expect(&direct("has=link".into()).await, &[sent[2]]);
    expect(
        &direct(format!("author_id={}&sort=date", bob.id)).await,
        &[sent[2], sent[1]],
    );
    expect(
        &direct(format!("q=jour&author_id={}&dm_id={dm_id}", alice.id)).await,
        &[sent[0]],
    );
    expect(
        &direct(format!("before={}&author_id={}", sent[2], bob.id)).await,
        &[sent[1]],
    );
    let (status, body) = direct(String::new()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = server
        .get(&format!("/dms/search?has=link&dm_id={dm_id}"), &carol)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = server.get("/dms/search?has=link", &carol).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["total"], 0);
    server.cleanup().await;
}

#[tokio::test]
async fn notes_stay_with_their_author_and_mutuals_list_what_two_members_share() {
    let server = spawn_server("notes").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let first = server.guild(&alice, "Zèbre", &[&bob, &carol]).await;
    let second = server.guild(&bob, "Atelier", &[&alice]).await;
    server.befriend(&alice, &carol).await;
    server.befriend(&bob, &carol).await;
    let profile = format!("/users/{}", bob.id);
    let note = format!("/users/{}/note", bob.id);

    let (status, seen) = server.get(&profile, &alice).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen["username"], "bob");
    assert_eq!(seen["note"], Value::Null);
    let (status, saved) = server
        .put(
            &note,
            &alice,
            json!({ "note": "  collègue du lundi\nsalle 4 " }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["target_id"], json!(bob.id.to_string()));
    assert_eq!(saved["note"], "collègue du lundi\nsalle 4");
    let (_, seen) = server.get(&profile, &alice).await;
    assert_eq!(seen["note"], "collègue du lundi\nsalle 4");
    let (_, own) = server.get(&profile, &bob).await;
    assert_eq!(own["note"], Value::Null);
    let (_, other) = server.get(&profile, &carol).await;
    assert_eq!(other["note"], Value::Null);
    let (_, reverse) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert_eq!(reverse["note"], Value::Null);

    let (status, refused) = server
        .put(&note, &alice, json!({ "note": "x".repeat(257) }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, kept) = server
        .put(&note, &alice, json!({ "note": "é".repeat(256) }))
        .await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    let (status, refused) = server
        .put(
            &format!("/users/{}/note", dave.id),
            &alice,
            json!({ "note": "inconnu" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, refused) = server
        .put(
            &format!("/users/{UNKNOWN_ID}/note"),
            &alice,
            json!({ "note": "personne" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, cleared) = server.put(&note, &alice, json!({ "note": "   " })).await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["note"], Value::Null);
    let (_, seen) = server.get(&profile, &alice).await;
    assert_eq!(seen["note"], Value::Null);
    let (status, saved) = server.put(&note, &alice, json!({ "note": "voisin" })).await;
    assert_eq!(status, StatusCode::OK, "{saved}");

    let (status, export) = server.get("/users/@me/export", &alice).await;
    assert_eq!(status, StatusCode::OK, "{export}");
    assert_eq!(
        export["notes"],
        json!([{
            "target_id": bob.id.to_string(),
            "username": "bob",
            "note": "voisin",
            "updated_at": export["notes"][0]["updated_at"]
        }])
    );
    let (status, export) = server.get("/users/@me/export", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(export["notes"], json!([]));

    let (status, shared) = server
        .get(&format!("/users/{}/mutuals", bob.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{shared}");
    assert_eq!(
        ids_of(&shared["guilds"], "id"),
        texts(&[second, first]),
        "{shared}"
    );
    assert_eq!(shared["guilds"][0]["name"], "Atelier");
    assert_eq!(ids_of(&shared["friends"], "id"), texts(&[carol.id]));
    let (status, shared) = server
        .get(&format!("/users/{}/mutuals", bob.id), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{shared}");
    assert_eq!(ids_of(&shared["guilds"], "id"), texts(&[first]));
    assert_eq!(shared["friends"], json!([]));
    let (status, own) = server
        .get(&format!("/users/{}/mutuals", alice.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own, json!({ "guilds": [], "friends": [] }));
    for hidden in [dave.id.to_string(), UNKNOWN_ID.to_string()] {
        let (status, refused) = server
            .get(&format!("/users/{hidden}/mutuals"), &alice)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn roles_closed_to_mentions_only_notify_through_members_who_may_mention_everyone() {
    let server = spawn_server("roles").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.guild(&alice, "Mentions", &[&bob, &carol]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let (status, open) = server
        .post(
            &format!("/guilds/{guild_id}/roles"),
            &alice,
            json!({ "name": "Ouvert" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{open}");
    assert_eq!(open["mentionable"], true);
    let (status, team) = server
        .post(
            &format!("/guilds/{guild_id}/roles"),
            &alice,
            json!({ "name": "Équipe", "mentionable": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{team}");
    assert_eq!(team["mentionable"], false);
    let role_id = id_of(&team["id"]);
    let (status, assigned) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{role_id}", carol.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{assigned}");
    let (mut carol_ws, _) = connect_as(&server, &carol).await;
    let mentions_of_carol = || async {
        let (status, states) = server.get("/read-states", &carol).await;
        assert_eq!(status, StatusCode::OK, "{states}");
        states
            .as_array()
            .expect("read states")
            .iter()
            .find(|state| state["channel_id"] == json!(general.to_string()))
            .map(|state| state["mention_count"].as_u64().unwrap_or_default())
            .unwrap_or_default()
    };

    let quiet = server
        .said(
            &bob,
            general,
            json!({ "content": "@Équipe réunion à 14 h" }),
        )
        .await;
    assert_eq!(quiet["content"], "@Équipe réunion à 14 h");
    assert_eq!(quiet["mention_roles"], json!([]));
    let raw = server
        .said(
            &bob,
            general,
            json!({ "content": format!("<@&{role_id}> rappel") }),
        )
        .await;
    assert_eq!(raw["mention_roles"], json!([]));
    assert_eq!(mentions_of_carol().await, 0);

    let loud = server
        .said(
            &alice,
            general,
            json!({ "content": "@Équipe réunion à 14 h" }),
        )
        .await;
    assert_eq!(loud["content"], format!("<@&{role_id}> réunion à 14 h"));
    assert_eq!(loud["mention_roles"], json!([role_id.to_string()]));
    assert_eq!(mentions_of_carol().await, 1);

    let (status, opened) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{role_id}"),
            &alice,
            json!({ "mentionable": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{opened}");
    assert_eq!(opened["mentionable"], true);
    assert_eq!(opened["name"], "Équipe");
    let announced = dispatch_where(&mut carol_ws, "GUILD_ROLE_UPDATE", |data| {
        data["id"] == json!(role_id.to_string())
    })
    .await;
    assert_eq!(announced["mentionable"], true);
    let heard = server
        .said(&bob, general, json!({ "content": "@Équipe c'est parti" }))
        .await;
    assert_eq!(heard["mention_roles"], json!([role_id.to_string()]));
    assert_eq!(mentions_of_carol().await, 2);

    let (status, listed) = server.get(&format!("/guilds/{guild_id}/roles"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(listed
        .as_array()
        .expect("roles")
        .iter()
        .all(|role| role["mentionable"] == true));
    let (status, refused) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{guild_id}"),
            &alice,
            json!({ "mentionable": false }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, refused) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{role_id}"),
            &bob,
            json!({ "mentionable": false }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    server.cleanup().await;
}

#[tokio::test]
async fn threads_hold_their_own_messages_beside_the_channel_and_follow_its_permissions() {
    let server = spawn_server("threads").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server.guild(&alice, "Fils", &[&bob, &carol]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let voice = server.channel_of_kind(&alice, guild_id, "voice").await;
    let starter = id_of(
        &server
            .said(&alice, general, json!({ "content": "qui vient samedi ?" }))
            .await["id"],
    );
    let other = id_of(
        &server
            .said(&alice, general, json!({ "content": "autre sujet" }))
            .await["id"],
    );
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut carol_ws, _) = connect_as(&server, &carol).await;
    let open = |message: Snowflake| format!("/channels/{general}/messages/{message}/threads");

    for (who, path, body, expected) in [
        (
            &bob,
            open(starter),
            json!({ "name": "  " }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &bob,
            open(starter),
            json!({ "name": "x".repeat(101) }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &bob,
            format!("/channels/{general}/messages/{UNKNOWN_ID}/threads"),
            json!({ "name": "Perdu" }),
            StatusCode::NOT_FOUND,
        ),
        (
            &dave,
            open(starter),
            json!({ "name": "Intrus" }),
            StatusCode::NOT_FOUND,
        ),
        (
            &bob,
            format!("/channels/{voice}/messages/{starter}/threads"),
            json!({ "name": "Vocal" }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, refused) = server.post(&path, who, body).await;
        assert_eq!(status, expected, "{refused}");
    }
    let (status, thread) = server
        .post(
            &open(starter),
            &bob,
            json!({ "name": " Sortie de samedi " }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{thread}");
    let thread_id = id_of(&thread["id"]);
    assert_eq!(thread["name"], "Sortie de samedi");
    assert_eq!(thread["parent_channel_id"], json!(general.to_string()));
    assert_eq!(thread["starter_message_id"], json!(starter.to_string()));
    assert_eq!(thread["creator_id"], json!(bob.id.to_string()));
    assert_eq!(thread["message_count"], 0);
    assert_eq!(thread["archived"], false);
    let created = next_dispatch(&mut alice_ws, "THREAD_CREATE").await;
    assert_eq!(created["id"], json!(thread_id.to_string()));
    let (status, refused) = server
        .post(&open(starter), &alice, json!({ "name": "Doublon" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let inside = format!("/threads/{thread_id}/messages");
    let (status, reply) = server
        .post(&inside, &alice, json!({ "content": "moi, avec @bob" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let reply_id = id_of(&reply["id"]);
    assert_eq!(reply["thread_id"], json!(thread_id.to_string()));
    assert_eq!(reply["channel_id"], json!(general.to_string()));
    assert_eq!(reply["mentions"][0]["username"], "bob");
    let pushed = dispatch_where(&mut bob_ws, "MESSAGE_CREATE", |data| {
        data["id"] == json!(reply_id.to_string())
    })
    .await;
    assert_eq!(pushed["thread_id"], json!(thread_id.to_string()));
    let counted = next_dispatch(&mut bob_ws, "THREAD_UPDATE").await;
    assert_eq!(counted["message_count"], 1);
    assert_eq!(counted["last_message_id"], json!(reply_id.to_string()));

    let (status, channel) = server
        .get(&format!("/channels/{general}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{channel}");
    assert_eq!(ids_of(&channel, "id"), texts(&[starter, other]));
    assert_eq!(channel[0]["thread"]["id"], json!(thread_id.to_string()));
    assert_eq!(channel[0]["thread"]["message_count"], 1);
    assert_eq!(channel[0]["thread"]["name"], "Sortie de samedi");
    assert!(channel[1].get("thread").is_none());
    assert!(channel[0].get("thread_id").is_none());
    let (status, listed) = server.get(&inside, &carol).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(ids_of(&listed, "id"), texts(&[reply_id]));
    let (status, around) = server
        .get(&format!("{inside}?around={reply_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{around}");
    assert_eq!(ids_of(&around, "id"), texts(&[reply_id]));
    for (path, expected) in [
        (
            format!("/channels/{general}/messages?around={reply_id}"),
            StatusCode::NOT_FOUND,
        ),
        (format!("{inside}?around={other}"), StatusCode::NOT_FOUND),
        (
            format!("/threads/{UNKNOWN_ID}/messages"),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (status, refused) = server.get(&path, &bob).await;
        assert_eq!(status, expected, "{refused}");
    }
    assert_eq!(server.get(&inside, &dave).await.0, StatusCode::NOT_FOUND);

    let (status, states) = server.get("/read-states", &bob).await;
    assert_eq!(status, StatusCode::OK);
    let state = states
        .as_array()
        .expect("read states")
        .iter()
        .find(|state| state["channel_id"] == json!(general.to_string()))
        .expect("channel state")
        .clone();
    assert_eq!(state["last_message_id"], json!(other.to_string()));
    assert_eq!(state["mention_count"], 0);

    let (status, refused) = server
        .post(
            &inside,
            &bob,
            json!({ "content": "réponse", "reply_to": other }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, refused) = server
        .post(
            &format!("/channels/{general}/messages"),
            &bob,
            json!({ "content": "réponse", "reply_to": reply_id }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, answered) = server
        .post(
            &inside,
            &bob,
            json!({ "content": "parfait", "reply_to": reply_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answered}");
    let answer_id = id_of(&answered["id"]);
    let (status, refused) = server
        .post(&open(reply_id), &bob, json!({ "name": "Imbriqué" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, refused) = server
        .put(
            &format!("/channels/{general}/pins/{reply_id}"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");

    let (status, found) = server
        .get(&format!("/guilds/{guild_id}/search?q=parfait"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(hit_ids(&found), texts(&[answer_id]));
    assert_eq!(
        found["hits"][0]["message"]["thread_id"],
        json!(thread_id.to_string())
    );

    let (status, edited) = server
        .patch(
            &format!("/channels/{general}/messages/{answer_id}"),
            &bob,
            json!({ "content": "parfait, à samedi" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["thread_id"], json!(thread_id.to_string()));
    let (status, removed) = server
        .delete(&format!("/channels/{general}/messages/{answer_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    let deleted = dispatch_where(&mut alice_ws, "MESSAGE_DELETE", |data| {
        data["id"] == json!(answer_id.to_string())
    })
    .await;
    assert_eq!(deleted["thread_id"], json!(thread_id.to_string()));
    let counted = next_dispatch(&mut alice_ws, "THREAD_UPDATE").await;
    assert_eq!(counted["message_count"], 1);

    let path = format!("/threads/{thread_id}");
    let (status, refused) = server
        .patch(&path, &carol, json!({ "archived": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = server.patch(&path, &bob, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, archived) = server.patch(&path, &bob, json!({ "archived": true })).await;
    assert_eq!(status, StatusCode::OK, "{archived}");
    assert_eq!(archived["archived"], true);
    let announced = dispatch_where(&mut carol_ws, "THREAD_UPDATE", |data| {
        data["archived"] == true
    })
    .await;
    assert_eq!(announced["id"], json!(thread_id.to_string()));
    let (status, refused) = server
        .post(&inside, &alice, json!({ "content": "trop tard" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], THREAD_ARCHIVED_CODE);
    let threads = format!("/channels/{general}/threads");
    let (_, active) = server
        .get(&format!("{threads}?archived=false"), &carol)
        .await;
    assert_eq!(active, json!([]));
    let (_, closed) = server
        .get(&format!("{threads}?archived=true"), &carol)
        .await;
    assert_eq!(ids_of(&closed, "id"), texts(&[thread_id]));
    let (status, reopened) = server
        .patch(
            &path,
            &alice,
            json!({ "archived": false, "name": "Samedi" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reopened}");
    assert_eq!(reopened["archived"], false);
    assert_eq!(reopened["name"], "Samedi");
    dispatch_where(&mut carol_ws, "THREAD_UPDATE", |data| {
        data["name"] == "Samedi"
    })
    .await;
    let (status, all) = server.get(&threads, &carol).await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(all[0]["name"], "Samedi");
    assert_eq!(all[0]["message_count"], 1);
    let (status, shown) = server.get(&path, &carol).await;
    assert_eq!(status, StatusCode::OK, "{shown}");

    let (status, hidden) = server
        .put(
            &format!("/channels/{general}/overwrites/{}", carol.id),
            &alice,
            json!({ "target_kind": "member", "deny": Permissions::VIEW_CHANNEL.bits() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    for forbidden in [path.clone(), inside.clone(), threads.clone()] {
        let (status, refused) = server.get(&forbidden, &carol).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{forbidden}: {refused}");
    }
    let (status, refused) = server
        .post(&inside, &carol, json!({ "content": "encore là ?" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, posted) = server
        .post(&inside, &alice, json!({ "content": "entre nous" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    dispatch_where(&mut bob_ws, "THREAD_UPDATE", |data| {
        data["message_count"] == 2
    })
    .await;
    never_dispatched(&mut carol_ws, "THREAD_UPDATE").await;
    server.cleanup().await;
}

#[tokio::test]
async fn guild_events_are_announced_followed_started_and_closed() {
    let server = spawn_server("events").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.guild(&alice, "Agenda", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let voice = server.channel_of_kind(&alice, guild_id, "voice").await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let events = format!("/guilds/{guild_id}/events");
    let soon = now_secs() + 3600;
    let draft = json!({
        "name": "  Soirée jeux ",
        "description": "Apportez vos manettes",
        "channel_id": voice,
        "starts_at": soon,
        "ends_at": soon + 3600
    });

    let (status, refused) = server.post(&events, &bob, draft.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = server.post(&events, &carol, draft.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    for invalid in [
        json!({ "name": "", "starts_at": soon }),
        json!({ "name": "Passé", "starts_at": now_secs() - 3600 }),
        json!({ "name": "Inversé", "starts_at": soon, "ends_at": soon }),
        json!({ "name": "Texte", "starts_at": soon, "channel_id": general }),
        json!({ "name": "Ailleurs", "starts_at": soon, "channel_id": UNKNOWN_ID.to_string() }),
        json!({ "name": "Long", "starts_at": soon, "description": "x".repeat(1001) }),
    ] {
        let (status, refused) = server.post(&events, &alice, invalid).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    }
    let (status, created) = server.post(&events, &alice, draft).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let event_id = id_of(&created["id"]);
    assert_eq!(created["name"], "Soirée jeux");
    assert_eq!(created["status"], "scheduled");
    assert_eq!(created["channel_id"], json!(voice.to_string()));
    assert_eq!(created["creator_id"], json!(alice.id.to_string()));
    assert_eq!(created["interested_count"], 0);
    let announced = next_dispatch(&mut bob_ws, "GUILD_EVENT_CREATE").await;
    assert_eq!(announced["id"], json!(event_id.to_string()));
    assert_eq!(announced["guild_id"], json!(guild_id.to_string()));

    let (status, listed) = server.get(&events, &bob).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(ids_of(&listed, "id"), texts(&[event_id]));
    assert_eq!(listed[0]["interested"], false);
    assert_eq!(server.get(&events, &carol).await.0, StatusCode::NOT_FOUND);

    let path = format!("{events}/{event_id}");
    let interest = format!("{path}/interested");
    let (status, followed) = server.put(&interest, &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{followed}");
    assert_eq!(followed["interested"], true);
    assert_eq!(followed["interested_count"], 1);
    let added = next_dispatch(&mut alice_ws, "GUILD_EVENT_USER_ADD").await;
    assert_eq!(added["event_id"], json!(event_id.to_string()));
    assert_eq!(added["user_id"], json!(bob.id.to_string()));
    assert_eq!(added["interested_count"], 1);
    let (status, again) = server.put(&interest, &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["interested_count"], 1);
    never_dispatched(&mut alice_ws, "GUILD_EVENT_USER_ADD").await;
    let (_, seen_by_bob) = server.get(&events, &bob).await;
    assert_eq!(seen_by_bob[0]["interested"], true);
    let (_, seen_by_alice) = server.get(&events, &alice).await;
    assert_eq!(seen_by_alice[0]["interested"], false);
    assert_eq!(seen_by_alice[0]["interested_count"], 1);
    assert_eq!(
        server.put(&interest, &carol, json!({})).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, left) = server.delete(&interest, &bob).await;
    assert_eq!(status, StatusCode::OK, "{left}");
    assert_eq!(left["interested_count"], 0);
    let removed = next_dispatch(&mut alice_ws, "GUILD_EVENT_USER_REMOVE").await;
    assert_eq!(removed["interested_count"], 0);

    let (status, refused) = server.patch(&path, &bob, json!({ "name": "Piraté" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = server.patch(&path, &alice, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, refused) = server
        .patch(&path, &alice, json!({ "status": "completed" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, moved) = server
        .patch(
            &path,
            &alice,
            json!({ "name": "Tournoi", "starts_at": soon + 600, "ends_at": null, "channel_id": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["name"], "Tournoi");
    assert_eq!(moved["starts_at"], soon + 600);
    assert_eq!(moved["ends_at"], Value::Null);
    assert_eq!(moved["channel_id"], Value::Null);
    let updated = next_dispatch(&mut bob_ws, "GUILD_EVENT_UPDATE").await;
    assert_eq!(updated["name"], "Tournoi");
    let (status, started) = server
        .patch(
            &path,
            &alice,
            json!({ "status": "active", "channel_id": voice }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(started["status"], "active");
    assert_eq!(started["channel_id"], json!(voice.to_string()));
    let live = dispatch_where(&mut bob_ws, "GUILD_EVENT_UPDATE", |data| {
        data["status"] == "active"
    })
    .await;
    assert_eq!(live["id"], json!(event_id.to_string()));
    let (_, running) = server.get(&events, &bob).await;
    assert_eq!(running[0]["status"], "active");
    for invalid in [
        json!({ "starts_at": soon + 1200 }),
        json!({ "status": "canceled" }),
        json!({ "status": "scheduled" }),
    ] {
        let (status, refused) = server.patch(&path, &alice, invalid).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    }
    let (status, closed) = server
        .patch(&path, &alice, json!({ "status": "completed" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    assert_eq!(closed["status"], "completed");
    dispatch_where(&mut bob_ws, "GUILD_EVENT_UPDATE", |data| {
        data["status"] == "completed"
    })
    .await;
    let (_, remaining) = server.get(&events, &bob).await;
    assert_eq!(remaining, json!([]));
    let (status, refused) = server.put(&interest, &bob, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, refused) = server
        .patch(&path, &alice, json!({ "name": "Rejoué" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let (status, second) = server
        .post(
            &events,
            &alice,
            json!({ "name": "Réunion", "starts_at": soon }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second}");
    let second_id = id_of(&second["id"]);
    let second_path = format!("{events}/{second_id}");
    let (status, followed) = server
        .put(&format!("{second_path}/interested"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{followed}");
    let (status, body) = server
        .delete(&format!("/guilds/{guild_id}/members/me"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, after_leave) = server.get(&events, &alice).await;
    assert_eq!(after_leave[0]["interested_count"], 0);
    assert_eq!(
        server.delete(&second_path, &bob).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, body) = server.delete(&second_path, &alice).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let deleted = next_dispatch(&mut alice_ws, "GUILD_EVENT_DELETE").await;
    assert_eq!(
        deleted,
        json!({ "guild_id": guild_id.to_string(), "id": second_id.to_string() })
    );
    assert_eq!(
        server.delete(&second_path, &alice).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, canceled) = server
        .post(
            &events,
            &alice,
            json!({ "name": "Annulé", "starts_at": soon }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{canceled}");
    let (status, canceled) = server
        .patch(
            &format!("{events}/{}", id_of(&canceled["id"])),
            &alice,
            json!({ "status": "canceled" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{canceled}");
    assert_eq!(canceled["status"], "canceled");
    let (_, remaining) = server.get(&events, &alice).await;
    assert_eq!(remaining, json!([]));
    server.cleanup().await;
}
