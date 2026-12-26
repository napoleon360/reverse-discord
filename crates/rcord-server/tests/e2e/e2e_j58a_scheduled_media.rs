use aes_gcm::aead::{Aead, KeyInit, Nonce};
use aes_gcm::Aes128Gcm;
use axum::extract::{Path as RoutePath, State as RouteState};
use axum::http::StatusCode as RouteStatus;
use axum::response::IntoResponse;
use axum::routing::post as route_post;
use futures_util::{SinkExt, StreamExt};
use hkdf::Hkdf;
use p256::{PublicKey, SecretKey};
use rcord_db::Db;
use rcord_proto::e2ee::encode_base64url;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::Config;
use rcord_server::push::{public_point, random_secret};
use rcord_server::state::AppState;
use rcord_server::storage::unfurl::{Network, Outbound};
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sha2::Sha256;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
type Pushes = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const WAIT: Duration = Duration::from_secs(8);
const TICK: Duration = Duration::from_millis(150);
const QUIET: Duration = Duration::from_millis(500);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j58a programmes et galeries";
const BOUNDARY: &str = "rcordj58aboundary";
const HOUR: i64 = 3_600;
const SEND_MESSAGES: u64 = 1 << 1;
const MENTION_EVERYONE: u64 = 1 << 15;
const TOTP_KEY: &str = "j58a-totp-sealing-key-0123456789abcdef";

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    state: AppState,
    pushes: Pushes,
}

struct Account {
    token: String,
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
        "rcord-e2e-j58a-{label}-{}-{stamp}",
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

async fn push_service(
    RouteState(pushes): RouteState<Pushes>,
    RoutePath(id): RoutePath<String>,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    pushes.lock().expect("pushes").push((id, body.to_vec()));
    RouteStatus::CREATED
}

async fn spawn_push_service() -> (Pushes, SocketAddr) {
    let pushes: Pushes = Arc::new(Mutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("push port");
    let address = listener.local_addr().expect("push address");
    let app = axum::Router::new()
        .route("/push/{id}", route_post(push_service))
        .with_state(pushes.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (pushes, address)
}

async fn spawn_server(label: &str, scheduled_max: u32) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let (pushes, address) = spawn_push_service().await;
    let mut state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    state.outbound = Arc::new(Outbound::new(Network::pinned([(
        "push.example.test",
        address,
    )])));
    state.scheduled_messages_max = scheduled_max;
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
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
        pushes,
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

fn now() -> i64 {
    rcord_server::api::messages::now_secs()
}

fn png_bytes() -> Vec<u8> {
    let picture = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(8, 6, |x, y| {
        image::Rgb([(x * 30) as u8, (y * 40) as u8, 120])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, image::ImageFormat::Png)
        .expect("png");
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

fn decrypt(body: &[u8], secret: &SecretKey, auth: &[u8]) -> Value {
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

fn public_jwk(seed: u8) -> Value {
    json!({
        "kty": "EC",
        "crv": "P-256",
        "x": encode_base64url(&[seed; 32]),
        "y": encode_base64url(&[seed.wrapping_add(1); 32]),
    })
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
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
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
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

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": PASSWORD }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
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

    async fn channel(&self, owner: &Account, guild: Snowflake, name: &str, kind: &str) -> Value {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild}/channels"),
                owner,
                json!({ "name": name, "kind": kind }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{channel}");
        channel
    }

    async fn say(&self, author: &Account, channel: Snowflake, body: Value) -> Value {
        let (status, message) = self
            .post(&format!("/channels/{channel}/messages"), author, body)
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        message
    }

    async fn open_dm(&self, account: &Account, peer: &Account) -> Snowflake {
        let (status, dm) = self
            .post(
                "/dms",
                account,
                json!({ "recipient_ids": [peer.id.to_string()] }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{dm}");
        id_of(&dm["id"])
    }

    async fn upload(
        &self,
        account: &Account,
        target: (&str, Snowflake),
        file: (&str, &str, &[u8]),
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url("/uploads"))
            .bearer_auth(&account.token)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(multipart(&[(target.0, target.1.to_string())], file))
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

    async fn uploaded(&self, account: &Account, target: (&str, Snowflake), name: &str) -> Value {
        let (status, attachment) = self
            .upload(
                account,
                target,
                (name, "text/plain", b"notes de la semaine"),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{attachment}");
        attachment
    }

    async fn schedule(&self, author: &Account, body: Value) -> Value {
        let (status, scheduled) = self.post("/scheduled-messages", author, body).await;
        assert_eq!(status, StatusCode::OK, "{scheduled}");
        assert_eq!(scheduled["status"], "pending", "{scheduled}");
        scheduled
    }

    async fn backdate(&self, scheduled: Snowflake, send_at: i64) {
        sqlx::query("UPDATE scheduled_messages SET send_at = ? WHERE id = ?")
            .bind(send_at)
            .bind(scheduled.as_u64() as i64)
            .execute(&self.state.db.pool)
            .await
            .expect("backdate");
    }

    async fn used_bytes(&self, account: &Account) -> i64 {
        sqlx::query_scalar("SELECT storage_used_bytes FROM users WHERE id = ?")
            .bind(account.id.as_u64() as i64)
            .fetch_one(&self.state.db.pool)
            .await
            .expect("storage used")
    }

    async fn stored_path(&self, attachment: Snowflake) -> Option<PathBuf> {
        let stored: Option<String> =
            sqlx::query_scalar("SELECT stored_name FROM attachments WHERE id = ?")
                .bind(attachment.as_u64() as i64)
                .fetch_optional(&self.state.db.pool)
                .await
                .expect("stored name");
        stored.map(|name| self.files.join("attachments").join(name))
    }

    async fn settled(&self, author: &Account, scheduled: Snowflake) -> Value {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let (status, current) = self
                .get(&format!("/scheduled-messages/{scheduled}"), author)
                .await;
            assert_eq!(status, StatusCode::OK, "{current}");
            if current["status"] != "pending" && current["status"] != "sending" {
                return current;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "scheduled message {scheduled} still waiting: {current}"
            );
            tokio::time::sleep(TICK).await;
        }
    }

    async fn push_count(&self) -> usize {
        self.pushes.lock().expect("pushes").len()
    }

    async fn push_after(&self, count: usize) -> Vec<u8> {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            if let Some((_, body)) = self.pushes.lock().expect("pushes").get(count) {
                return body.clone();
            }
            assert!(tokio::time::Instant::now() < deadline, "no push arrived");
            tokio::time::sleep(TICK).await;
        }
    }

    fn start_worker(&self) {
        tokio::spawn(rcord_server::timers::run_every(
            self.state.clone(),
            TICK,
            TICK,
        ));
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

async fn never_dispatched(socket: &mut Socket, prefix: &str) {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                let name = frame["t"].as_str().unwrap_or_default();
                assert!(!name.starts_with(prefix), "unexpected {name}: {frame}");
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => return,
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
async fn a_scheduled_message_reaches_the_channel_at_its_deadline_and_stays_private_to_its_author() {
    let server = spawn_server("deadline", 2).await;
    let alice = server.register("alice_j58a").await;
    let bob = server.register("bob_j58a").await;
    let room = server.room(&alice, "Programmes", &[&bob]).await;
    let mut alice_socket = connect_as(&server, &alice).await;
    let mut bob_socket = connect_as(&server, &bob).await;

    let original = server
        .say(
            &bob,
            room.general,
            json!({ "content": "Qui vient vendredi ?" }),
        )
        .await;
    let original_id = id_of(&original["id"]);
    let notes = server
        .uploaded(&alice, ("channel_id", room.general), "ordre-du-jour.txt")
        .await;
    let notes_id = id_of(&notes["id"]);

    for (body, code) in [
        (
            json!({ "channel_id": room.general.to_string(), "content": "trop tôt", "send_at": now() + 10 }),
            Some(40135),
        ),
        (
            json!({ "channel_id": room.general.to_string(), "content": "trop tard", "send_at": now() + 31 * 86_400 }),
            Some(40135),
        ),
        (
            json!({ "content": "nulle part", "send_at": now() + HOUR }),
            None,
        ),
        (
            json!({ "channel_id": room.general.to_string(), "dm_id": room.general.to_string(), "content": "partout", "send_at": now() + HOUR }),
            None,
        ),
        (
            json!({ "channel_id": room.general.to_string(), "content": "   ", "send_at": now() + HOUR }),
            None,
        ),
    ] {
        let (status, refused) = server.post("/scheduled-messages", &alice, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        if let Some(code) = code {
            assert_eq!(refused["code"], code, "{refused}");
        }
    }
    let (status, foreign) = server
        .post(
            "/scheduled-messages",
            &bob,
            json!({
                "channel_id": room.general.to_string(),
                "content": "pas mon fichier",
                "attachment_ids": [notes_id.to_string()],
                "send_at": now() + HOUR,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{foreign}");

    let scheduled = server
        .schedule(
            &alice,
            json!({
                "channel_id": room.general.to_string(),
                "content": "Moi ! Voici l'ordre du jour.",
                "attachment_ids": [notes_id.to_string()],
                "reply_to": original_id.to_string(),
                "send_at": now() + 2 * HOUR,
            }),
        )
        .await;
    let scheduled_id = id_of(&scheduled["id"]);
    assert_eq!(scheduled["attachments"].as_array().map(Vec::len), Some(1));
    assert_eq!(scheduled["guild_id"], room.guild.to_string());
    let link = scheduled["attachments"][0]["url"]
        .as_str()
        .expect("signed link of the reserved file");
    let fetched = server
        .client
        .get(format!("{}{link}", server.http))
        .send()
        .await
        .expect("reserved file");
    assert_eq!(fetched.status(), StatusCode::OK);
    let (status, _) = server
        .get(&format!("/attachments/{notes_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.get(&format!("/attachments/{notes_id}"), &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let created = next_dispatch(&mut alice_socket, "SCHEDULED_MESSAGE_CREATE").await;
    assert_eq!(created["id"], scheduled_id.to_string());
    never_dispatched(&mut bob_socket, "SCHEDULED_MESSAGE").await;

    let (status, hidden) = server
        .get(&format!("/scheduled-messages/{scheduled_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{hidden}");
    let (status, bobs) = server.get("/scheduled-messages", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bobs.as_array().map(Vec::len), Some(0));
    for (method, path) in [
        (Method::PATCH, format!("/scheduled-messages/{scheduled_id}")),
        (
            Method::DELETE,
            format!("/scheduled-messages/{scheduled_id}"),
        ),
        (
            Method::POST,
            format!("/scheduled-messages/{scheduled_id}/send"),
        ),
    ] {
        let (status, refused) = server
            .call(method, &path, &bob, Some(json!({ "content": "volé" })))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {refused}");
    }

    let (status, edited) = server
        .patch(
            &format!("/scheduled-messages/{scheduled_id}"),
            &alice,
            json!({ "content": "Moi ! Voici l'ordre du jour, à vendredi.", "silent": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["silent"], true);
    let updated = next_dispatch(&mut alice_socket, "SCHEDULED_MESSAGE_UPDATE").await;
    assert_eq!(
        updated["content"],
        "Moi ! Voici l'ordre du jour, à vendredi."
    );

    let second = server
        .schedule(
            &alice,
            json!({ "channel_id": room.general.to_string(), "content": "Rappel", "send_at": now() + HOUR }),
        )
        .await;
    let (status, full) = server
        .post(
            "/scheduled-messages",
            &alice,
            json!({ "channel_id": room.general.to_string(), "content": "Encore", "send_at": now() + HOUR }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{full}");
    assert_eq!(full["code"], 40134);

    let (status, _) = server
        .delete(
            &format!("/channels/{}/messages/{original_id}", room.general),
            &bob,
        )
        .await;
    assert!(status.is_success(), "{status}");

    server.backdate(scheduled_id, now() - 1).await;
    server.start_worker();
    let delivered = loop {
        let message = next_dispatch(&mut bob_socket, "MESSAGE_CREATE").await;
        if message["author_id"] == alice.id.to_string() {
            break message;
        }
    };
    assert_eq!(
        delivered["content"],
        "Moi ! Voici l'ordre du jour, à vendredi."
    );
    assert_eq!(delivered["attachments"].as_array().map(Vec::len), Some(1));
    assert_eq!(delivered["attachments"][0]["id"], notes_id.to_string());
    assert_eq!(delivered["reply_to"], original_id.to_string());
    assert_eq!(delivered["silent"], true);

    let sent = server.settled(&alice, scheduled_id).await;
    assert_eq!(sent["status"], "sent", "{sent}");
    assert_eq!(sent["message_id"], delivered["id"]);
    let announced = next_dispatch(&mut alice_socket, "SCHEDULED_MESSAGE_UPDATE").await;
    assert_eq!(announced["id"], scheduled_id.to_string());
    never_dispatched(&mut bob_socket, "SCHEDULED_MESSAGE").await;

    let (status, listed) = server.get("/scheduled-messages", &alice).await;
    assert_eq!(status, StatusCode::OK);
    let listed = listed.as_array().expect("scheduled list");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0]["id"], second["id"], "waiting entries come first");

    let response = server
        .client
        .get(server.url("/users/@me/export"))
        .bearer_auth(&alice.token)
        .send()
        .await
        .expect("export request");
    assert_eq!(response.status(), StatusCode::OK);
    let export: Value = response.json().await.expect("export body");
    let exported = export["scheduled_messages"]
        .as_array()
        .expect("scheduled messages in the export");
    assert_eq!(exported.len(), 2);
    assert!(exported
        .iter()
        .any(|entry| entry["status"] == "sent" && entry["message_id"] == delivered["id"]));
    assert!(exported
        .iter()
        .any(|entry| entry["status"] == "pending" && entry["content"] == "Rappel"));

    let (status, settled) = server
        .patch(
            &format!("/scheduled-messages/{scheduled_id}"),
            &alice,
            json!({ "content": "trop tard" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{settled}");
    assert_eq!(settled["code"], 40137);
    let (status, _) = server
        .delete(&format!("/scheduled-messages/{scheduled_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let removed = next_dispatch(&mut alice_socket, "SCHEDULED_MESSAGE_DELETE").await;
    assert_eq!(removed["id"], scheduled_id.to_string());
    server.cleanup().await;
}

#[tokio::test]
async fn a_deadline_fails_cleanly_when_the_author_was_banned_timed_out_blocked_silenced_or_filtered(
) {
    let server = spawn_server("refusals", 25).await;
    let alice = server.register("alice_j58a_ref").await;
    let bob = server.register("bob_j58a_ref").await;
    let carol = server.register("carol_j58a_ref").await;
    let dave = server.register("dave_j58a_ref").await;
    let erin = server.register("erin_j58a_ref").await;
    let frank = server.register("frank_j58a_ref").await;
    let room = server
        .room(&alice, "Refus", &[&bob, &carol, &dave, &erin, &frank])
        .await;
    let mut bob_socket = connect_as(&server, &bob).await;

    let empty = server.used_bytes(&bob).await;
    let file = server
        .uploaded(&bob, ("channel_id", room.general), "brouillon.txt")
        .await;
    let file_id = id_of(&file["id"]);
    let path = server.stored_path(file_id).await.expect("stored file");
    assert!(path.exists());
    assert!(server.used_bytes(&bob).await > empty);
    let banned = server
        .schedule(
            &bob,
            json!({
                "channel_id": room.general.to_string(),
                "content": "message de bob",
                "attachment_ids": [file_id.to_string()],
                "send_at": now() + HOUR,
            }),
        )
        .await;
    let timed_out = server
        .schedule(
            &carol,
            json!({ "channel_id": room.general.to_string(), "content": "message de carol", "send_at": now() + HOUR }),
        )
        .await;
    let dm = server.open_dm(&dave, &alice).await;
    let blocked = server
        .schedule(
            &dave,
            json!({ "dm_id": dm.to_string(), "content": "coucou alice", "send_at": now() + HOUR }),
        )
        .await;
    let silenced = server
        .schedule(
            &erin,
            json!({ "channel_id": room.general.to_string(), "content": "message d'erin", "send_at": now() + HOUR }),
        )
        .await;
    let filtered = server
        .schedule(
            &frank,
            json!({ "channel_id": room.general.to_string(), "content": "zut alors", "send_at": now() + HOUR }),
        )
        .await;

    let (status, ban) = server
        .put(
            &format!("/guilds/{}/bans/{}", room.guild, bob.id),
            &alice,
            json!({}),
        )
        .await;
    assert!(status.is_success(), "{ban}");
    let (status, timeout) = server
        .patch(
            &format!("/guilds/{}/members/{}", room.guild, carol.id),
            &alice,
            json!({ "communication_disabled_until": now() + HOUR }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{timeout}");
    let (status, block) = server
        .put(&format!("/friends/{}/block", dave.id), &alice, json!({}))
        .await;
    assert!(status.is_success(), "{block}");
    let (status, overwrite) = server
        .put(
            &format!("/channels/{}/overwrites/{}", room.general, erin.id),
            &alice,
            json!({ "target_kind": "member", "allow": 0, "deny": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{overwrite}");
    let (status, rule) = server
        .post(
            &format!("/guilds/{}/automod/rules", room.guild),
            &alice,
            json!({
                "name": "Gros mots",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["zut"] },
                "actions": [{ "type": "block_message" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");

    for entry in [&banned, &timed_out, &blocked, &silenced, &filtered] {
        server.backdate(id_of(&entry["id"]), now() - 1).await;
    }
    server.start_worker();
    let failed = server.settled(&bob, id_of(&banned["id"])).await;
    assert_eq!(failed["status"], "failed", "{failed}");
    assert!(
        failed["failure"] == "unavailable" || failed["failure"] == "permission",
        "{failed}"
    );
    let announced = next_dispatch(&mut bob_socket, "SCHEDULED_MESSAGE_UPDATE").await;
    assert_eq!(announced["status"], "failed");
    let failed = server.settled(&carol, id_of(&timed_out["id"])).await;
    assert_eq!(
        (failed["status"].clone(), failed["failure"].clone()),
        (json!("failed"), json!("timed_out"))
    );
    let failed = server.settled(&dave, id_of(&blocked["id"])).await;
    assert_eq!(
        (failed["status"].clone(), failed["failure"].clone()),
        (json!("failed"), json!("dm_refused"))
    );
    let failed = server.settled(&erin, id_of(&silenced["id"])).await;
    assert_eq!(
        (failed["status"].clone(), failed["failure"].clone()),
        (json!("failed"), json!("permission"))
    );
    let failed = server.settled(&frank, id_of(&filtered["id"])).await;
    assert_eq!(
        (failed["status"].clone(), failed["failure"].clone()),
        (json!("failed"), json!("automod"))
    );

    assert!(server.stored_path(file_id).await.is_none());
    assert!(!path.exists());
    assert_eq!(server.used_bytes(&bob).await, empty);
    let (status, history) = server
        .get(&format!("/channels/{}/messages", room.general), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(history.as_array().expect("history").iter().all(|message| {
        message["content"] != "message de carol"
            && message["content"] != "message d'erin"
            && message["content"] != "zut alors"
    }));
    server.cleanup().await;
}

#[tokio::test]
async fn secret_conversations_refuse_scheduling_and_canceling_frees_the_reserved_files() {
    let server = spawn_server("cancel", 25).await;
    let alice = server.register("alice_j58a_sec").await;
    let bob = server.register("bob_j58a_sec").await;
    let room = server.room(&alice, "Secrets", &[&bob]).await;
    for (account, seed) in [(&alice, 3), (&bob, 5)] {
        let (status, key) = server
            .put(
                "/users/@me/e2ee-key",
                account,
                json!({ "public_key_jwk": public_jwk(seed) }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{key}");
    }
    let (status, secret) = server
        .post(
            "/dms/secret",
            &alice,
            json!({ "recipient_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{secret}");
    let (status, refused) = server
        .post(
            "/scheduled-messages",
            &alice,
            json!({ "dm_id": secret["id"], "content": "chut", "send_at": now() + HOUR }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], 40136);

    let empty = server.used_bytes(&alice).await;
    let file = server
        .uploaded(&alice, ("channel_id", room.general), "plan.txt")
        .await;
    let file_id = id_of(&file["id"]);
    let path = server.stored_path(file_id).await.expect("stored");
    let reserved = server
        .schedule(
            &alice,
            json!({
                "channel_id": room.general.to_string(),
                "content": "le plan",
                "attachment_ids": [file_id.to_string()],
                "send_at": now() + HOUR,
            }),
        )
        .await;
    let reserved_id = id_of(&reserved["id"]);
    let (status, taken) = server
        .post(
            &format!("/channels/{}/messages", room.general),
            &alice,
            json!({ "content": "en double", "attachment_ids": [file_id.to_string()] }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a reserved file cannot be sent twice: {taken}"
    );
    assert!(server.used_bytes(&alice).await > empty);
    let (status, canceled) = server
        .delete(&format!("/scheduled-messages/{reserved_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{canceled}");
    assert_eq!(canceled["status"], "canceled");
    assert!(server.stored_path(file_id).await.is_none());
    assert!(!path.exists());
    assert_eq!(server.used_bytes(&alice).await, empty);

    let now_entry = server
        .schedule(
            &alice,
            json!({ "channel_id": room.general.to_string(), "content": "tout de suite", "send_at": now() + HOUR }),
        )
        .await;
    let (status, sent) = server
        .post(
            &format!(
                "/scheduled-messages/{}/send",
                now_entry["id"].as_str().expect("id")
            ),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    assert_eq!(sent["status"], "sent");
    let (status, history) = server
        .get(&format!("/channels/{}/messages", room.general), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(history
        .as_array()
        .expect("history")
        .iter()
        .any(|message| message["id"] == sent["message_id"]));
    let (status, again) = server
        .post(
            &format!(
                "/scheduled-messages/{}/send",
                now_entry["id"].as_str().expect("id")
            ),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{again}");
    assert_eq!(again["code"], 40137);

    let media = server.channel(&alice, room.guild, "galerie", "media").await;
    let (status, refused) = server
        .post(
            "/scheduled-messages",
            &alice,
            json!({ "channel_id": media["id"], "content": "dans la galerie", "send_at": now() + HOUR }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let gone = server
        .schedule(
            &bob,
            json!({ "channel_id": room.general.to_string(), "content": "avant de partir", "send_at": now() + HOUR }),
        )
        .await;
    let (status, deleted) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &bob,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert!(status.is_success(), "{deleted}");
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM scheduled_messages WHERE id = ?")
        .bind(id_of(&gone["id"]).as_u64() as i64)
        .fetch_one(&server.state.db.pool)
        .await
        .expect("count");
    assert_eq!(
        left, 0,
        "deleting the account removes its scheduled messages"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn deadlines_missed_while_the_server_was_down_fail_and_recent_ones_are_still_sent() {
    let server = spawn_server("restart", 25).await;
    let alice = server.register("alice_j58a_late").await;
    let bob = server.register("bob_j58a_late").await;
    let room = server.room(&alice, "Redémarrage", &[&bob]).await;
    let recent = server
        .schedule(
            &alice,
            json!({ "channel_id": room.general.to_string(), "content": "un peu en retard", "send_at": now() + HOUR }),
        )
        .await;
    let missed = server
        .schedule(
            &alice,
            json!({ "channel_id": room.general.to_string(), "content": "bien trop tard", "send_at": now() + HOUR }),
        )
        .await;
    let interrupted = server
        .schedule(
            &alice,
            json!({ "channel_id": room.general.to_string(), "content": "coupé en plein envoi", "send_at": now() + HOUR }),
        )
        .await;
    let file = server
        .uploaded(&alice, ("channel_id", room.general), "oublie.txt")
        .await;
    let missed_files = server
        .schedule(
            &alice,
            json!({
                "channel_id": room.general.to_string(),
                "content": "avec un fichier",
                "attachment_ids": [file["id"]],
                "send_at": now() + HOUR,
            }),
        )
        .await;
    server.backdate(id_of(&recent["id"]), now() - 60).await;
    server.backdate(id_of(&missed["id"]), now() - HOUR).await;
    server
        .backdate(id_of(&missed_files["id"]), now() - HOUR)
        .await;
    sqlx::query(
        "UPDATE scheduled_messages SET status = 'sending', claimed_at = ?, send_at = ? WHERE id = ?",
    )
    .bind(now() - 5)
    .bind(now() - 5)
    .bind(id_of(&interrupted["id"]).as_u64() as i64)
    .execute(&server.state.db.pool)
    .await
    .expect("interrupted send");

    server.start_worker();
    let sent = server.settled(&alice, id_of(&recent["id"])).await;
    assert_eq!(sent["status"], "sent", "{sent}");
    for (entry, reason) in [
        (&missed, "missed"),
        (&missed_files, "missed"),
        (&interrupted, "interrupted"),
    ] {
        let failed = server.settled(&alice, id_of(&entry["id"])).await;
        assert_eq!(
            (failed["status"].clone(), failed["failure"].clone()),
            (json!("failed"), json!(reason)),
            "{failed}"
        );
    }
    assert!(server.stored_path(id_of(&file["id"])).await.is_none());
    let (status, history) = server
        .get(&format!("/channels/{}/messages", room.general), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let contents: Vec<&str> = history
        .as_array()
        .expect("history")
        .iter()
        .filter_map(|message| message["content"].as_str())
        .collect();
    assert!(contents.contains(&"un peu en retard"));
    assert!(!contents.contains(&"bien trop tard"));
    server.cleanup().await;
}

#[tokio::test]
async fn slowmode_at_the_deadline_postpones_the_send_until_the_wait_is_over() {
    let server = spawn_server("slowmode", 25).await;
    let alice = server.register("alice_j58a_slow").await;
    let bob = server.register("bob_j58a_slow").await;
    let room = server.room(&alice, "Lenteur", &[&bob]).await;
    let (status, slowed) = server
        .patch(
            &format!("/channels/{}", room.general),
            &alice,
            json!({ "slowmode_secs": 2 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{slowed}");
    let scheduled = server
        .schedule(
            &bob,
            json!({ "channel_id": room.general.to_string(), "content": "patience", "send_at": now() + HOUR }),
        )
        .await;
    server
        .say(&bob, room.general, json!({ "content": "juste avant" }))
        .await;
    let spoken = now();
    server.backdate(id_of(&scheduled["id"]), now() - 1).await;
    server.start_worker();
    let sent = server.settled(&bob, id_of(&scheduled["id"])).await;
    assert_eq!(sent["status"], "sent", "{sent}");
    assert!(
        sent["updated_at"].as_i64().unwrap_or_default() > spoken,
        "the send waited for the slowmode: {sent}"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn spoiler_channels_mask_their_messages_files_and_notifications() {
    let server = spawn_server("spoiler", 25).await;
    let alice = server.register("alice_j58a_spoil").await;
    let bob = server.register("bob_j58a_spoil").await;
    let room = server.room(&alice, "Séries", &[&bob]).await;
    let spoilers = server
        .channel(&alice, room.guild, "fin-de-saison", "text")
        .await;
    let spoilers_id = id_of(&spoilers["id"]);
    let voice = server.channel(&alice, room.guild, "salon", "voice").await;

    let (status, refused) = server
        .patch(
            &format!("/channels/{spoilers_id}"),
            &bob,
            json!({ "default_spoiler": true }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = server
        .patch(
            &format!("/channels/{}", id_of(&voice["id"])),
            &alice,
            json!({ "default_spoiler": true }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, updated) = server
        .patch(
            &format!("/channels/{spoilers_id}"),
            &alice,
            json!({ "default_spoiler": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["default_spoiler"], true);
    let (status, audit) = server
        .get(&format!("/guilds/{}/audit-logs", room.guild), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert!(audit.to_string().contains("default_spoiler"), "{audit}");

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
                    "auth": encode_base64url(&auth),
                },
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{subscribed}");

    let picture = png_bytes();
    let (status, file) = server
        .upload(
            &alice,
            ("channel_id", spoilers_id),
            ("finale.png", "image/png", &picture),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{file}");
    let before = server.push_count().await;
    let masked = server
        .say(
            &alice,
            spoilers_id,
            json!({
                "content": format!("<@{}> le héros meurt à la fin", bob.id),
                "attachment_ids": [file["id"]],
            }),
        )
        .await;
    assert_eq!(masked["spoiler"], true, "{masked}");
    assert_eq!(masked["attachments"][0]["spoiler"], true, "{masked}");
    let (status, robot) = server
        .post(
            "/applications",
            &alice,
            json!({ "name": "Écho", "description": "Robot de test" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{robot}");
    let (status, installed) = server
        .post(
            &format!(
                "/applications/{}/install",
                id_of(&robot["application"]["id"])
            ),
            &alice,
            json!({ "guild_id": room.guild, "permissions": 3 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let echoed = server
        .client
        .post(server.url(&format!("/channels/{spoilers_id}/messages")))
        .header(
            "Authorization",
            format!("Bot {}", robot["token"].as_str().expect("bot token")),
        )
        .json(&json!({ "content": "Lisez le règlement le héros meurt", "reply_to": masked["id"] }))
        .send()
        .await
        .expect("bot message");
    assert_eq!(echoed.status(), StatusCode::OK);
    let echoed: Value = echoed.json().await.expect("bot message body");
    assert_eq!(echoed["author_bot"], true, "{echoed}");
    assert_eq!(echoed["spoiler"], true, "{echoed}");
    let payload = decrypt(&server.push_after(before).await, &secret, &auth);
    assert_eq!(payload["body"], "Spoiler", "{payload}");
    assert!(!payload.to_string().contains("héros"));

    let (status, forwarded) = server
        .post(
            &format!(
                "/channels/{spoilers_id}/messages/{}/forward",
                masked["id"].as_str().expect("id")
            ),
            &alice,
            json!({ "channel_id": room.general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{forwarded}");
    let carried = &forwarded["message"];
    assert!(carried.get("spoiler").is_none(), "{carried}");
    assert_eq!(carried["forwarded"]["spoiler"], true, "{carried}");
    assert_eq!(
        carried["forwarded"]["content"], "@bob_j58a_spoil le héros meurt à la fin",
        "{carried}"
    );
    let hostile = [
        "```\nle héros meurt\n``` puis ||| la fin",
        "Intro\n# Le héros meurt\n-# Paul trahit\n> tout le monde\nfin",
        "fin ||||",
        "le héros meurt |",
        "\\| \\` \\# le héros meurt \\\\",
        "||à moitié|| voilé `||` le héros meurt ||",
        "**gras** ~~barré~~ [lien](https://example.org/fin) le héros meurt",
    ];
    for content in hostile {
        let source = server
            .say(&alice, spoilers_id, json!({ "content": content }))
            .await;
        let (status, relayed) = server
            .post(
                &format!(
                    "/channels/{spoilers_id}/messages/{}/forward",
                    source["id"].as_str().expect("id")
                ),
                &bob,
                json!({ "channel_id": room.general.to_string() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{relayed}");
        assert_eq!(
            relayed["message"]["forwarded"]["spoiler"], true,
            "{relayed}"
        );
        assert_eq!(
            relayed["message"]["forwarded"]["content"], content,
            "{relayed}"
        );
    }
    let public = server
        .say(
            &alice,
            room.general,
            json!({ "content": "# Le traître est Paul" }),
        )
        .await;
    let (status, sideways) = server
        .post(
            &format!(
                "/channels/{}/messages/{}/forward",
                room.general,
                public["id"].as_str().expect("id")
            ),
            &alice,
            json!({ "channel_id": room.general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sideways}");
    assert!(
        sideways["message"]["forwarded"].get("spoiler").is_none(),
        "a forward between ordinary channels carries no veil: {sideways}"
    );
    let (status, inbound) = server
        .post(
            &format!(
                "/channels/{}/messages/{}/forward",
                room.general,
                public["id"].as_str().expect("id")
            ),
            &alice,
            json!({ "channel_id": spoilers_id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{inbound}");
    assert_eq!(inbound["message"]["spoiler"], true, "{inbound}");
    assert!(
        inbound["message"]["forwarded"].get("spoiler").is_none(),
        "{inbound}"
    );
    let (status, outbound) = server
        .post(
            &format!(
                "/channels/{spoilers_id}/messages/{}/forward",
                inbound["message"]["id"].as_str().expect("id")
            ),
            &alice,
            json!({ "channel_id": room.general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{outbound}");
    assert_eq!(
        outbound["message"]["forwarded"]["spoiler"], true,
        "{outbound}"
    );
    assert_eq!(
        outbound["message"]["forwarded"]["content"], "# Le traître est Paul",
        "{outbound}"
    );
    let (status, reloaded) = server
        .get(&format!("/channels/{}/messages", room.general), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{reloaded}");
    let stored: Vec<&Value> = reloaded
        .as_array()
        .expect("history")
        .iter()
        .filter(|message| message["forwarded"]["spoiler"] == true)
        .collect();
    assert_eq!(stored.len(), hostile.len() + 2, "{reloaded}");
    assert!(
        stored
            .iter()
            .all(|message| message.get("spoiler").is_none()),
        "{reloaded}"
    );

    let (status, reminder) = server
        .post(
            "/users/@me/reminders",
            &bob,
            json!({
                "channel_id": spoilers_id.to_string(),
                "message_id": masked["id"],
                "remind_at": now() + HOUR,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reminder}");
    assert!(!reminder.to_string().contains("héros"), "{reminder}");
    let (status, edited) = server
        .patch(
            &format!(
                "/channels/{spoilers_id}/messages/{}",
                masked["id"].as_str().expect("id")
            ),
            &alice,
            json!({ "content": "le héros survit finalement" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");

    let (status, _) = server
        .patch(
            &format!("/channels/{spoilers_id}"),
            &alice,
            json!({ "default_spoiler": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let plain = server
        .say(&alice, spoilers_id, json!({ "content": "épisode suivant" }))
        .await;
    assert!(plain.get("spoiler").is_none() || plain["spoiler"] == false);
    let (status, history) = server
        .get(&format!("/channels/{spoilers_id}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let kept = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["id"] == masked["id"])
        .expect("masked message");
    assert_eq!(kept["content"], "le héros survit finalement", "{kept}");
    assert_eq!(
        kept["spoiler"], true,
        "edited and earlier messages stay masked"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn media_channels_require_a_picture_or_video_on_every_post() {
    let server = spawn_server("media", 25).await;
    let alice = server.register("alice_j58a_media").await;
    let bob = server.register("bob_j58a_media").await;
    let room = server.room(&alice, "Photos", &[&bob]).await;
    let media = server
        .channel(&alice, room.guild, "photos-de-vacances", "media")
        .await;
    assert_eq!(media["kind"], "media");
    let media_id = id_of(&media["id"]);
    let (status, listed) = server
        .get(&format!("/guilds/{}/channels", room.guild), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(listed
        .as_array()
        .expect("channels")
        .iter()
        .any(|channel| channel["id"] == media["id"] && channel["kind"] == "media"));

    let (status, refused) = server
        .post(
            &format!("/channels/{media_id}/messages"),
            &bob,
            json!({ "content": "directement" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, fed) = server
        .post(
            &format!("/guilds/{}/feeds", room.guild),
            &alice,
            json!({ "channel_id": media_id.to_string(), "url": "https://example.org/flux.xml" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{fed}");
    assert_eq!(
        fed["message"], "channel_id must name a text channel of this server",
        "{fed}"
    );
    let forum = server
        .channel(&alice, room.guild, "debats-du-flux", "forum")
        .await;
    assert_eq!(forum["kind"], "forum");
    let (status, fed_forum) = server
        .post(
            &format!("/guilds/{}/feeds", room.guild),
            &alice,
            json!({ "channel_id": forum["id"], "url": "https://example.org/flux.xml" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{fed_forum}");
    assert_eq!(
        fed_forum, fed,
        "a forum and a media channel refuse a feed alike"
    );
    let (status, feeds) = server
        .get(&format!("/guilds/{}/feeds", room.guild), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{feeds}");
    assert_eq!(feeds.as_array().map(Vec::len), Some(0), "{feeds}");
    let posts = format!("/channels/{media_id}/forum/posts");
    let flood: Vec<String> = (1..=5_000_u64).map(|id| id.to_string()).collect();
    let (status, flooded) = server
        .post(
            &posts,
            &bob,
            json!({ "title": "", "content": "trop", "attachment_ids": flood }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{flooded}");
    assert_ne!(flooded["code"], 40138, "{flooded}");
    let (status, refused) = server
        .post(
            &posts,
            &bob,
            json!({ "title": "Rien", "content": "sans image" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], 40138);
    let text = server
        .uploaded(&bob, ("channel_id", media_id), "legende.txt")
        .await;
    let (status, refused) = server
        .post(
            &posts,
            &bob,
            json!({ "content": "un texte", "attachment_ids": [text["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], 40138);

    let picture = png_bytes();
    let (status, image) = server
        .upload(
            &bob,
            ("channel_id", media_id),
            ("plage.png", "image/png", &picture),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{image}");
    let (status, post) = server
        .post(
            &posts,
            &bob,
            json!({ "content": "Coucher de soleil\nà Biarritz", "attachment_ids": [image["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{post}");
    assert_eq!(post["thread"]["name"], "Coucher de soleil");
    assert_eq!(post["media_count"], 1, "{post}");
    assert_eq!(post["cover"]["id"], image["id"], "{post}");

    let (status, page) = server.get(&posts, &alice).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["posts"][0]["cover"]["id"], image["id"], "{page}");

    let (status, poster) = server
        .upload(
            &alice,
            ("channel_id", media_id),
            ("affiche.png", "image/png", &picture),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{poster}");
    let (status, captioned) = server
        .post(
            &posts,
            &alice,
            json!({ "content": "||Le héros meurt à la fin||", "attachment_ids": [poster["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{captioned}");
    assert_eq!(captioned["thread"]["name"], "Publication", "{captioned}");
    let response = server
        .client
        .post(server.url("/uploads"))
        .bearer_auth(&alice.token)
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(multipart(
            &[
                ("channel_id", media_id.to_string()),
                ("spoiler", "true".into()),
            ],
            ("le-heros-meurt.png", "image/png", &picture),
        ))
        .send()
        .await
        .expect("spoiler upload");
    assert_eq!(response.status(), StatusCode::OK);
    let marked: Value = response.json().await.expect("spoiler upload body");
    assert_eq!(marked["spoiler"], true, "{marked}");
    let (status, hidden) = server
        .post(&posts, &alice, json!({ "attachment_ids": [marked["id"]] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden["thread"]["name"], "Publication", "{hidden}");
    assert_eq!(hidden["spoiler"], true, "{hidden}");
    assert_eq!(hidden["cover"]["spoiler"], true, "{hidden}");

    let (status, refused) = server
        .patch(
            &format!("/channels/{media_id}/forum"),
            &bob,
            json!({ "require_tag": true }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, info) = server
        .patch(
            &format!("/channels/{media_id}/forum"),
            &alice,
            json!({ "require_tag": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{info}");
    assert_eq!(info["require_tag"], true);
    let (status, tag) = server
        .post(
            &format!("/channels/{media_id}/forum/tags"),
            &alice,
            json!({ "name": "Mer" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tag}");
    let (status, image) = server
        .upload(
            &bob,
            ("channel_id", media_id),
            ("vagues.png", "image/png", &picture),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{image}");
    let (status, refused) = server
        .post(&posts, &bob, json!({ "attachment_ids": [image["id"]] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], 40139);
    let (status, tagged) = server
        .post(
            &posts,
            &bob,
            json!({ "attachment_ids": [image["id"]], "tag_ids": [tag["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tagged}");
    assert_eq!(tagged["thread"]["name"], "vagues.png");

    let thread = tagged["thread"]["id"].as_str().expect("thread id");
    let comment = server
        .post(
            &format!("/threads/{thread}/messages"),
            &alice,
            json!({ "content": "Superbe !" }),
        )
        .await;
    assert_eq!(comment.0, StatusCode::OK, "{}", comment.1);
    assert!(comment.1.get("spoiler").is_none() || comment.1["spoiler"] == false);

    let (status, updated) = server
        .patch(
            &format!("/channels/{media_id}"),
            &alice,
            json!({ "default_spoiler": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["default_spoiler"], true);
    let (status, image) = server
        .upload(
            &bob,
            ("channel_id", media_id),
            ("intrigue.png", "image/png", &picture),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{image}");
    let (status, veiled) = server
        .post(
            &posts,
            &bob,
            json!({ "content": "La fin du film", "attachment_ids": [image["id"]], "tag_ids": [tag["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{veiled}");
    assert_eq!(veiled["spoiler"], true, "{veiled}");
    assert_eq!(veiled["thread"]["name"], "Publication", "{veiled}");
    let veiled_thread = veiled["thread"]["id"].as_str().expect("thread id");
    let (status, reply) = server
        .post(
            &format!("/threads/{veiled_thread}/messages"),
            &alice,
            json!({ "content": "Je ne dirai rien" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert_eq!(reply["spoiler"], true, "{reply}");
    let (status, page) = server.get(&posts, &alice).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(!page.to_string().contains("fin du film"), "{page}");
    let listed = page["posts"].as_array().expect("posts");
    assert!(
        listed.iter().any(
            |entry| entry["thread"]["id"] == veiled["thread"]["id"] && entry["spoiler"] == true
        ),
        "{page}"
    );
    assert!(
        listed.iter().any(
            |entry| entry["thread"]["id"] == tagged["thread"]["id"] && entry["spoiler"] != true
        ),
        "{page}"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn media_channel_slowmode_spaces_out_posts_and_replies_of_a_member() {
    let server = spawn_server("media-slowmode", 25).await;
    let alice = server.register("alice_j58a_slow").await;
    let bob = server.register("bob_j58a_slow").await;
    let room = server.room(&alice, "Lenteur", &[&bob]).await;
    let media = server
        .channel(&alice, room.guild, "galerie-lente", "media")
        .await;
    let media_id = id_of(&media["id"]);
    let (status, slowed) = server
        .patch(
            &format!("/channels/{media_id}"),
            &alice,
            json!({ "slowmode_secs": 30 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{slowed}");
    assert_eq!(slowed["slowmode_secs"], 30);
    let posts = format!("/channels/{media_id}/forum/posts");
    let picture = png_bytes();
    let mut images = Vec::new();
    for name in ["premiere.png", "seconde.png"] {
        let (status, image) = server
            .upload(
                &bob,
                ("channel_id", media_id),
                (name, "image/png", &picture),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{image}");
        images.push(image);
    }
    let (status, first) = server
        .post(
            &posts,
            &bob,
            json!({ "title": "Première", "attachment_ids": [images[0]["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, held) = server
        .post(
            &posts,
            &bob,
            json!({ "title": "Seconde", "attachment_ids": [images[1]["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{held}");
    assert_eq!(held["code"], 40031, "{held}");
    assert!(held["retry_after"].as_u64().unwrap_or(0) > 0, "{held}");
    let thread = first["thread"]["id"].as_str().expect("thread id");
    let (status, reply) = server
        .post(
            &format!("/threads/{thread}/messages"),
            &bob,
            json!({ "content": "Trop tôt" }),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{reply}");
    let (status, owner_post) = server
        .post(
            &format!("/threads/{thread}/messages"),
            &alice,
            json!({ "content": "Les gestionnaires du salon n'attendent pas" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{owner_post}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_suspended_author_never_sends_and_reads_why_once_restored() {
    let server = spawn_server("suspended", 25).await;
    let alice = server.register("alice_j58a_susp").await;
    let grace = server.register("grace_j58a_susp").await;
    let room = server.room(&alice, "Suspension", &[&grace]).await;
    let promoted = rcord_db::repos::instance::set_admin_by_username(
        &server.state.db.pool,
        "alice_j58a_susp",
        true,
    )
    .await
    .expect("promotion");
    assert!(promoted.is_some(), "alice promoted");
    crate::common::arm_admin(&server.client, &server.url(""), &alice.token, PASSWORD).await;

    let empty = server.used_bytes(&grace).await;
    let file = server
        .uploaded(&grace, ("channel_id", room.general), "annonce.txt")
        .await;
    let file_id = id_of(&file["id"]);
    let path = server.stored_path(file_id).await.expect("stored file");
    let in_channel = server
        .schedule(
            &grace,
            json!({
                "channel_id": room.general.to_string(),
                "content": "message de grace",
                "attachment_ids": [file_id.to_string()],
                "send_at": now() + HOUR,
            }),
        )
        .await;
    let dm = server.open_dm(&grace, &alice).await;
    let in_dm = server
        .schedule(
            &grace,
            json!({ "dm_id": dm.to_string(), "content": "coucou alice", "send_at": now() + HOUR }),
        )
        .await;

    let (status, disabled) = server
        .patch(
            &format!("/admin/users/{}", grace.id),
            &alice,
            json!({ "is_disabled": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    let (status, _) = server.get("/scheduled-messages", &grace).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let ids = [id_of(&in_channel["id"]), id_of(&in_dm["id"])];
    for id in ids {
        server.backdate(id, now() - 1).await;
    }
    server.start_worker();
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let mut settled = Vec::new();
        for id in ids {
            let row: (String, Option<String>) =
                sqlx::query_as("SELECT status, failure FROM scheduled_messages WHERE id = ?")
                    .bind(id.as_u64() as i64)
                    .fetch_one(&server.state.db.pool)
                    .await
                    .expect("scheduled row");
            settled.push(row);
        }
        if settled.iter().all(|(status, _)| status == "failed") {
            assert!(
                settled
                    .iter()
                    .all(|(_, failure)| failure.as_deref() == Some("suspended")),
                "{settled:?}"
            );
            break;
        }
        assert!(
            settled
                .iter()
                .all(|(status, _)| status == "pending" || status == "sending"),
            "a suspended author must never send: {settled:?}"
        );
        assert!(
            tokio::time::Instant::now() < deadline,
            "still waiting: {settled:?}"
        );
        tokio::time::sleep(TICK).await;
    }
    assert!(server.stored_path(file_id).await.is_none());
    assert!(!path.exists());
    assert_eq!(server.used_bytes(&grace).await, empty);
    let (status, history) = server
        .get(&format!("/channels/{}/messages", room.general), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(history
        .as_array()
        .expect("history")
        .iter()
        .all(|message| message["content"] != "message de grace"));
    let (status, conversation) = server.get(&format!("/dms/{dm}/messages"), &alice).await;
    assert_eq!(status, StatusCode::OK, "{conversation}");
    assert!(conversation
        .as_array()
        .expect("conversation")
        .iter()
        .all(|message| message["content"] != "coucou alice"));

    let (status, restored) = server
        .patch(
            &format!("/admin/users/{}", grace.id),
            &alice,
            json!({ "is_disabled": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    let response = server
        .client
        .post(server.url("/auth/login"))
        .json(&json!({ "username": "grace_j58a_susp", "password": PASSWORD }))
        .send()
        .await
        .expect("login request");
    assert_eq!(response.status(), StatusCode::OK);
    let session: Value = response.json().await.expect("login body");
    let grace = Account {
        token: session["token"].as_str().expect("token").to_string(),
        id: grace.id,
    };
    let (status, listed) = server.get("/scheduled-messages", &grace).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let listed = listed.as_array().expect("scheduled list");
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(listed
        .iter()
        .all(|entry| entry["status"] == "failed" && entry["failure"] == "suspended"));
    server.cleanup().await;
}

#[tokio::test]
async fn mentions_follow_the_permissions_held_at_the_deadline() {
    let server = spawn_server("mentions", 25).await;
    let alice = server.register("alice_j58a_ment").await;
    let bob = server.register("bob_j58a_ment").await;
    let carol = server.register("carol_j58a_ment").await;
    let room = server.room(&alice, "Mentions", &[&bob, &carol]).await;
    let (status, role) = server
        .post(
            &format!("/guilds/{}/roles", room.guild),
            &alice,
            json!({ "name": "Annonces", "permissions": MENTION_EVERYONE }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{role}");
    let role_id = id_of(&role["id"]);
    let assignment = format!("/guilds/{}/members/{}/roles/{role_id}", room.guild, bob.id);
    let (status, granted) = server.put(&assignment, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{granted}");

    let kept = server
        .schedule(
            &bob,
            json!({ "channel_id": room.general.to_string(), "content": "@everyone réunion à 18 h", "send_at": now() + HOUR }),
        )
        .await;
    let lost = server
        .schedule(
            &bob,
            json!({ "channel_id": room.general.to_string(), "content": "@everyone dernier rappel", "send_at": now() + HOUR }),
        )
        .await;
    let mut carol_socket = connect_as(&server, &carol).await;
    server.start_worker();

    server.backdate(id_of(&kept["id"]), now() - 1).await;
    let sent = server.settled(&bob, id_of(&kept["id"])).await;
    assert_eq!(sent["status"], "sent", "{sent}");
    let delivered = next_dispatch(&mut carol_socket, "MESSAGE_CREATE").await;
    assert_eq!(delivered["id"], sent["message_id"]);
    assert_eq!(delivered["content"], "@everyone réunion à 18 h");
    assert_eq!(delivered["mention_everyone"], true, "{delivered}");

    let (status, revoked) = server.delete(&assignment, &alice).await;
    assert!(status.is_success(), "{revoked}");
    server.backdate(id_of(&lost["id"]), now() - 1).await;
    let sent = server.settled(&bob, id_of(&lost["id"])).await;
    assert_eq!(sent["status"], "sent", "{sent}");
    let delivered = next_dispatch(&mut carol_socket, "MESSAGE_CREATE").await;
    assert_eq!(delivered["id"], sent["message_id"]);
    assert_eq!(delivered["content"], "@everyone dernier rappel");
    assert_eq!(delivered["mention_everyone"], false, "{delivered}");
    let (status, stored) = server
        .get(
            &format!(
                "/channels/{}/messages/{}",
                room.general,
                id_of(&sent["message_id"])
            ),
            &carol,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stored}");
    assert_eq!(stored["mention_everyone"], false, "{stored}");
    server.cleanup().await;
}

const CANARY: &str = "canari7391";

fn unveiled_canaries(value: &Value, veiled: bool, path: &str, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            let veiled = veiled
                || ["spoiler", "message_spoiler"]
                    .iter()
                    .any(|flag| fields.get(*flag) == Some(&Value::Bool(true)));
            for (key, inner) in fields {
                unveiled_canaries(inner, veiled, &format!("{path}.{key}"), found);
            }
        }
        Value::Array(items) => {
            for (index, inner) in items.iter().enumerate() {
                unveiled_canaries(inner, veiled, &format!("{path}[{index}]"), found);
            }
        }
        Value::String(text) if !veiled && text.contains(CANARY) => {
            found.push(format!("{path} = {text}"));
        }
        _ => {}
    }
}

#[derive(Default)]
struct Sweep {
    seen: usize,
    carried: Vec<String>,
    leaks: Vec<String>,
}

impl Sweep {
    fn check(&mut self, surface: &str, value: &Value) {
        self.seen += 1;
        if value.to_string().contains(CANARY) {
            self.carried.push(surface.to_string());
        }
        unveiled_canaries(value, false, surface, &mut self.leaks);
    }

    fn absent(&mut self, surface: &str, value: &Value) {
        self.seen += 1;
        if value.to_string().contains(CANARY) {
            self.leaks.push(format!("{surface} = {value}"));
        }
    }
}

async fn drained(socket: &mut Socket) -> Vec<Value> {
    let mut frames = Vec::new();
    loop {
        match tokio::time::timeout(QUIET, socket.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                frames.push(serde_json::from_str(&text).expect("gateway json"));
            }
            Ok(Some(Ok(_))) => {}
            _ => return frames,
        }
    }
}

#[test]
fn the_sweep_flags_a_canary_only_outside_a_spoiler_flag() {
    let mut found = Vec::new();
    let veiled = json!({
        "message": { "spoiler": true, "content": CANARY, "attachments": [{ "filename": CANARY }] },
        "report": { "message_spoiler": true, "message_content": CANARY },
        "forward": { "content": "", "forwarded": { "spoiler": true, "content": CANARY } },
    });
    unveiled_canaries(&veiled, false, "veiled", &mut found);
    assert!(found.is_empty(), "{found:?}");
    let clear = json!({
        "message": { "spoiler": false, "content": CANARY },
        "sibling": [{ "spoiler": true }, { "name": CANARY }],
        "channel": { "default_spoiler": true, "topic": CANARY },
    });
    unveiled_canaries(&clear, false, "clear", &mut found);
    assert_eq!(found.len(), 3, "{found:?}");
}

#[tokio::test]
async fn no_surface_outside_a_spoiler_channel_shows_its_text_file_name_or_link() {
    let server = spawn_server("sweep", 25).await;
    let alice = server.register("alice_j58a_sweep").await;
    let bob = server.register("bob_j58a_sweep").await;
    let room = server.room(&alice, "Cinéma", &[&bob]).await;
    let guild = room.guild;
    let fin = id_of(&server.channel(&alice, guild, "fin-du-film", "text").await["id"]);
    let journal = id_of(&server.channel(&alice, guild, "journal", "text").await["id"]);
    let debats = id_of(&server.channel(&alice, guild, "debats", "forum").await["id"]);
    let affiches = id_of(&server.channel(&alice, guild, "affiches", "media").await["id"]);
    let annonces = id_of(&server.channel(&alice, guild, "annonces", "text").await["id"]);
    for channel in [fin, debats, affiches, annonces] {
        let (status, updated) = server
            .patch(
                &format!("/channels/{channel}"),
                &alice,
                json!({ "default_spoiler": true }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{updated}");
    }
    let (status, flagged) = server
        .patch(
            &format!("/channels/{annonces}"),
            &alice,
            json!({ "is_announcement": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{flagged}");
    let (status, followed) = server
        .post(
            &format!("/channels/{annonces}/followers"),
            &alice,
            json!({ "target_channel_id": room.general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{followed}");
    let (status, rule) = server
        .post(
            &format!("/guilds/{guild}/automod/rules"),
            &alice,
            json!({
                "name": "Jurons",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["saperlipopette"] },
                "actions": [
                    { "type": "block_message" },
                    { "type": "send_alert", "channel_id": journal.to_string() }
                ]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    for body in [
        json!({
            "name": "Fins",
            "trigger_type": "keyword",
            "trigger_metadata": { "keywords": ["survit"] },
            "actions": [{ "type": "send_alert", "channel_id": journal.to_string() }]
        }),
        json!({
            "name": "Liens",
            "trigger_type": "link",
            "trigger_metadata": { "allow_list": ["example.org"] },
            "actions": [
                { "type": "block_message" },
                { "type": "send_alert", "channel_id": journal.to_string() }
            ]
        }),
    ] {
        let (status, rule) = server
            .post(&format!("/guilds/{guild}/automod/rules"), &alice, body)
            .await;
        assert_eq!(status, StatusCode::OK, "{rule}");
    }

    let secret = random_secret();
    let auth = [9u8; 16];
    let (status, subscribed) = server
        .post(
            "/push/subscribe",
            &bob,
            json!({
                "endpoint": "https://push.example.test/push/bob-sweep",
                "keys": {
                    "p256dh": encode_base64url(&public_point(&secret)),
                    "auth": encode_base64url(&auth),
                },
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{subscribed}");
    let mut sweep = Sweep::default();

    let picture = png_bytes();
    let (status, file) = server
        .upload(
            &alice,
            ("channel_id", fin),
            (&format!("{CANARY}-finale.png"), "image/png", &picture),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{file}");
    let pushes = server.push_count().await;
    let hidden = server
        .say(
            &alice,
            fin,
            json!({
                "content": format!(
                    "<@{}> # {CANARY} le héros meurt\n> ```{CANARY}``` ||| https://example.org/{CANARY} |",
                    bob.id
                ),
                "attachment_ids": [file["id"]],
            }),
        )
        .await;
    let hidden_id = id_of(&hidden["id"]);
    sweep.check("POST message", &hidden);
    let pushed = decrypt(&server.push_after(pushes).await, &secret, &auth);
    sweep.absent("push payload", &pushed);
    let whisper = server.open_dm(&alice, &bob).await;
    let pushes = server.push_count().await;
    let (status, whispered) = server
        .post(
            &format!("/channels/{fin}/messages/{hidden_id}/forward"),
            &alice,
            json!({ "dm_id": whisper.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{whispered}");
    assert!(whispered.to_string().contains(CANARY), "{whispered}");
    sweep.check("forward to a DM", &whispered);
    let pushed = decrypt(&server.push_after(pushes).await, &secret, &auth);
    sweep.absent("push payload of a forwarded spoiler", &pushed);
    let mut socket = connect_as(&server, &bob).await;

    let (status, pinned) = server
        .put(
            &format!("/channels/{fin}/pins/{hidden_id}"),
            &alice,
            json!({}),
        )
        .await;
    assert!(status.is_success(), "{pinned}");
    let (status, edited) = server
        .patch(
            &format!("/channels/{fin}/messages/{hidden_id}"),
            &alice,
            json!({
                "content": format!(
                    "<@{}> # {CANARY} le héros survit\n> ```{CANARY}``` ||| https://example.org/{CANARY} |",
                    bob.id
                )
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    sweep.check("PATCH message", &edited);

    for (surface, path) in [
        ("history", format!("/channels/{fin}/messages")),
        (
            "one message",
            format!("/channels/{fin}/messages/{hidden_id}"),
        ),
        ("pins", format!("/channels/{fin}/pins")),
        ("search", format!("/guilds/{guild}/search?q={CANARY}")),
        ("mentions", "/users/@me/mentions".to_string()),
        ("unread inbox", "/users/@me/inbox/unread".to_string()),
    ] {
        let (status, listed) = server.get(&path, &bob).await;
        assert_eq!(status, StatusCode::OK, "{surface}: {listed}");
        sweep.check(surface, &listed);
    }

    let (status, reminder) = server
        .post(
            "/users/@me/reminders",
            &bob,
            json!({
                "channel_id": fin.to_string(),
                "message_id": hidden["id"],
                "remind_at": now() + HOUR,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reminder}");
    sweep.absent("POST reminder", &reminder);
    let (status, reminders) = server.get("/users/@me/reminders", &bob).await;
    assert_eq!(status, StatusCode::OK, "{reminders}");
    sweep.absent("reminders", &reminders);

    for body in [
        json!({ "channel_id": fin.to_string(), "message_id": hidden["id"] }),
        json!({ "channel_id": fin.to_string(), "message_id": hidden["id"], "attachment_id": file["id"] }),
    ] {
        let (status, saved) = server.post("/users/@me/bookmarks", &bob, body).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        sweep.check("POST bookmark", &saved);
    }
    let (status, bookmarks) = server.get("/users/@me/bookmarks", &bob).await;
    assert_eq!(status, StatusCode::OK, "{bookmarks}");
    assert!(bookmarks.to_string().contains(CANARY), "{bookmarks}");
    sweep.check("bookmarks", &bookmarks);

    let (status, thread) = server
        .post(
            &format!("/channels/{fin}/messages/{hidden_id}/threads"),
            &bob,
            json!({ "name": "Discussion" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{thread}");
    sweep.check("POST thread", &thread);
    let thread_id = id_of(&thread["id"]);
    let (status, reply) = server
        .post(
            &format!("/threads/{thread_id}/messages"),
            &alice,
            json!({ "content": format!("{CANARY} dans le fil") }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    sweep.check("POST thread message", &reply);
    for (surface, path) in [
        ("threads", format!("/channels/{fin}/threads")),
        ("thread", format!("/threads/{thread_id}")),
        ("thread messages", format!("/threads/{thread_id}/messages")),
    ] {
        let (status, listed) = server.get(&path, &bob).await;
        assert_eq!(status, StatusCode::OK, "{surface}: {listed}");
        sweep.check(surface, &listed);
    }

    let (status, forwarded) = server
        .post(
            &format!("/channels/{fin}/messages/{hidden_id}/forward"),
            &bob,
            json!({ "channel_id": room.general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{forwarded}");
    assert!(forwarded.to_string().contains(CANARY), "{forwarded}");
    sweep.check("forward to a channel", &forwarded);
    let forward_id = id_of(&forwarded["message"]["id"]);
    let (status, flagged) = server
        .get(&format!("/channels/{journal}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{flagged}");
    assert_eq!(flagged.as_array().map(Vec::len), Some(1), "{flagged}");
    assert_eq!(flagged[0]["automod"]["rule_name"], "Fins", "{flagged}");
    assert!(flagged.to_string().contains(CANARY), "{flagged}");
    sweep.check("automod alert of a forwarded spoiler", &flagged);
    let dm = server.open_dm(&bob, &alice).await;
    let (status, relayed) = server
        .post(
            &format!("/channels/{}/messages/{forward_id}/forward", room.general),
            &bob,
            json!({ "dm_id": dm.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{relayed}");
    assert!(relayed.to_string().contains(CANARY), "{relayed}");
    sweep.check("forward of a forward to a DM", &relayed);
    let relayed_id = id_of(&relayed["dm_message"]["id"]);
    let (status, returned) = server
        .post(
            &format!("/dms/{dm}/messages/{relayed_id}/forward"),
            &alice,
            json!({ "channel_id": room.general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{returned}");
    assert!(returned.to_string().contains(CANARY), "{returned}");
    sweep.check("forward from a DM back to a channel", &returned);
    let (status, forward_reminder) = server
        .post(
            "/users/@me/reminders",
            &bob,
            json!({
                "channel_id": room.general.to_string(),
                "message_id": forwarded["message"]["id"],
                "remind_at": now() + HOUR,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{forward_reminder}");
    sweep.absent("reminder of a forward", &forward_reminder);
    for (surface, path) in [
        (
            "history of the forward",
            format!("/channels/{}/messages", room.general),
        ),
        ("DM history", format!("/dms/{dm}/messages")),
        ("DM list", "/dms".to_string()),
        ("DM search", format!("/dms/search?q={CANARY}")),
        (
            "search after forwards",
            format!("/guilds/{guild}/search?q={CANARY}"),
        ),
        ("mentions after forwards", "/users/@me/mentions".to_string()),
        (
            "unread inbox after forwards",
            "/users/@me/inbox/unread".to_string(),
        ),
    ] {
        let (status, listed) = server.get(&path, &alice).await;
        assert_eq!(status, StatusCode::OK, "{surface}: {listed}");
        sweep.check(surface, &listed);
    }

    let (status, report) = server
        .post(
            &format!("/guilds/{guild}/reports"),
            &bob,
            json!({ "target_message_id": hidden["id"], "channel_id": fin.to_string(), "reason": "divulgâche" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert!(report.to_string().contains(CANARY), "{report}");
    sweep.check("POST report", &report);
    let (status, reports) = server
        .get(&format!("/guilds/{guild}/reports"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{reports}");
    assert!(reports.to_string().contains(CANARY), "{reports}");
    sweep.check("reports", &reports);

    let (status, blocked) = server
        .post(
            &format!("/channels/{fin}/messages"),
            &bob,
            json!({ "content": format!("saperlipopette {CANARY} le traître") }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{blocked}");
    sweep.absent("blocked message refusal", &blocked);
    let (status, linked) = server
        .post(
            &format!("/channels/{fin}/messages"),
            &bob,
            json!({ "content": format!("la fin est sur https://{CANARY}.example.net/fin") }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{linked}");
    let (status, alerts) = server
        .get(&format!("/channels/{journal}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{alerts}");
    assert!(alerts.to_string().contains(CANARY), "{alerts}");
    sweep.check("automod alert", &alerts);

    let (status, topic) = server
        .post(
            &format!("/channels/{debats}/forum/posts"),
            &alice,
            json!({ "title": "Votre avis", "content": format!("{CANARY} tout le monde meurt") }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{topic}");
    sweep.check("POST forum post", &topic);
    let (status, poster) = server
        .upload(
            &alice,
            ("channel_id", affiches),
            (&format!("{CANARY}-affiche.png"), "image/png", &picture),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{poster}");
    let (status, publication) = server
        .post(
            &format!("/channels/{affiches}/forum/posts"),
            &alice,
            json!({ "content": format!("{CANARY} la dernière scène"), "attachment_ids": [poster["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{publication}");
    sweep.check("POST media post", &publication);
    for (surface, path) in [
        ("forum posts", format!("/channels/{debats}/forum/posts")),
        ("media posts", format!("/channels/{affiches}/forum/posts")),
        ("active threads", format!("/channels/{debats}/threads")),
    ] {
        let (status, listed) = server.get(&path, &bob).await;
        assert_eq!(status, StatusCode::OK, "{surface}: {listed}");
        sweep.check(surface, &listed);
    }

    let news = server
        .say(
            &alice,
            annonces,
            json!({ "content": format!("{CANARY} la suite sort demain") }),
        )
        .await;
    let (status, published) = server
        .post(
            &format!(
                "/channels/{annonces}/messages/{}/crosspost",
                id_of(&news["id"])
            ),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{published}");
    assert_eq!(published["delivered"], 1, "{published}");
    let (status, followed) = server
        .get(&format!("/channels/{}/messages", room.general), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{followed}");
    assert!(
        followed.to_string().contains("la suite sort demain"),
        "{followed}"
    );
    sweep.check("followed announcement", &followed);

    let promoted = rcord_db::repos::instance::set_admin_by_username(
        &server.state.db.pool,
        "alice_j58a_sweep",
        true,
    )
    .await
    .expect("promotion");
    assert!(promoted.is_some(), "alice promoted");
    crate::common::arm_admin(&server.client, &server.url(""), &alice.token, PASSWORD).await;
    let (status, instance_reports) = server.get("/admin/reports", &alice).await;
    assert_eq!(status, StatusCode::OK, "{instance_reports}");
    assert!(
        instance_reports.to_string().contains(CANARY),
        "{instance_reports}"
    );
    sweep.check("instance reports", &instance_reports);

    let (status, audit) = server
        .get(&format!("/guilds/{guild}/audit-logs"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert!(
        audit["entries"]
            .as_array()
            .expect("audit entries")
            .iter()
            .any(|entry| entry["action_type"] == "automod_block_message"
                && entry["changes"]["rule_name"] == "Liens"),
        "{audit}"
    );
    sweep.absent("audit log", &audit);
    let response = server
        .client
        .get(server.url("/users/@me/export"))
        .bearer_auth(&alice.token)
        .send()
        .await
        .expect("export request");
    assert_eq!(response.status(), StatusCode::OK);
    let export: Value = response.json().await.expect("export body");
    assert!(export.to_string().contains(CANARY), "{export}");
    sweep.check("data export", &export);

    let frames = drained(&mut socket).await;
    let events: Vec<&str> = frames
        .iter()
        .filter_map(|frame| frame["t"].as_str())
        .collect();
    for expected in ["MESSAGE_CREATE", "MESSAGE_UPDATE", "THREAD_CREATE"] {
        assert!(
            events.contains(&expected),
            "{expected} missing from {events:?}"
        );
    }
    for frame in &frames {
        let name = frame["t"].as_str().unwrap_or("frame");
        sweep.check(&format!("gateway {name}"), &frame["d"]);
    }

    for surface in [
        "POST message",
        "PATCH message",
        "history",
        "one message",
        "pins",
        "search",
        "mentions",
        "POST bookmark",
        "bookmarks",
        "POST thread message",
        "thread messages",
        "forward to a DM",
        "forward to a channel",
        "automod alert of a forwarded spoiler",
        "forward of a forward to a DM",
        "forward from a DM back to a channel",
        "history of the forward",
        "DM history",
        "POST report",
        "reports",
        "instance reports",
        "automod alert",
        "POST media post",
        "media posts",
        "followed announcement",
        "data export",
        "gateway MESSAGE_CREATE",
        "gateway MESSAGE_UPDATE",
    ] {
        assert!(
            sweep.carried.iter().any(|carried| carried == surface),
            "{surface} never carried the canary: {:?}",
            sweep.carried
        );
    }
    assert!(
        sweep.leaks.is_empty(),
        "{} of {} surfaces show a spoiler in clear:\n{}",
        sweep.leaks.len(),
        sweep.seen,
        sweep.leaks.join("\n")
    );
    server.cleanup().await;
}
