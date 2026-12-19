use futures_util::future::join_all;
use rcord_db::repos::instance;
use rcord_db::Db;
use rcord_proto::admin::InstanceSettings;
use rcord_proto::e2ee::encode_base64url;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::uploads::{
    ceiling_bytes, MIB, UPLOAD_CHUNK_CONFLICT_CODE, UPLOAD_DIGEST_MISMATCH_CODE,
    UPLOAD_INCOMPLETE_CODE, UPLOAD_SESSION_IDLE_SECS, UPLOAD_SESSION_LIMIT_CODE,
};
use rcord_server::api::upload_sessions;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j59a envoi fragmente avec reprise";
const BOUNDARY: &str = "rcord-j59a-boundary";
const E2EE_CODE: i64 = 40037;
const STORAGE_FULL_CODE: i64 = 40063;
const MI: usize = MIB as usize;

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
    fn text(&self) -> String;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }

    fn text(&self) -> String {
        self.as_str().expect("a string id").to_string()
    }
}

#[derive(Clone)]
struct Account {
    authorization: String,
    id: Snowflake,
}

struct Server {
    http: String,
    client: Client,
    pool: SqlitePool,
    state: AppState,
    root: PathBuf,
}

fn scratch(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "rcord-e2e-j59a-{}-{label}-{}",
        std::process::id(),
        crate::common::next_worker()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch folder");
    root
}

fn file_database(root: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        root.join("rcord.db").to_string_lossy().replace('\\', "/")
    )
}

fn config_in(root: &Path, database_url: &str) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: database_url.to_string(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: vec!["stun:stun.example.org:3478".into()],
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn start(root: &Path, database_url: &str, ceiling_mb: Option<u32>) -> Server {
    let config = config_in(root, database_url);
    let db = Db::connect(&config.database_url).await.expect("database");
    let pool = db.pool.clone();
    let mut state = AppState::new(db, config);
    *state.ids.lock().await = SnowflakeGenerator::new(crate::common::next_worker());
    if let Some(megabytes) = ceiling_mb {
        state.max_upload_bytes = ceiling_bytes(i64::from(megabytes));
    }
    let app = rcord_server::app::router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    let addr = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    Server {
        http: format!("http://{addr}"),
        client: Client::new(),
        pool,
        state,
        root: root.to_path_buf(),
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn code_of(body: &Value) -> i64 {
    body["code"].as_i64().unwrap_or_default()
}

fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut word = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut bytes = Vec::with_capacity(len + 8);
    while bytes.len() < len {
        word ^= word << 13;
        word ^= word >> 7;
        word ^= word << 17;
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.truncate(len);
    bytes[..4].copy_from_slice(b"rcf\0");
    bytes
}

fn sha_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn piece(bytes: &[u8], chunk: usize, index: usize) -> Vec<u8> {
    let start = index * chunk;
    bytes[start..(start + chunk).min(bytes.len())].to_vec()
}

fn multipart(fields: &[(&str, &str)], file: (&str, &str, &[u8])) -> Vec<u8> {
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

fn png_bytes() -> Vec<u8> {
    let picture = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(16, 12, |x, y| {
        image::Rgb([(x * 15) as u8, (y * 20) as u8, 120])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, image::ImageFormat::Png)
        .expect("png");
    cursor.into_inner()
}

fn public_jwk(seed: u8) -> Value {
    json!({
        "kty": "EC",
        "crv": "P-256",
        "x": encode_base64url(&[seed; 32]),
        "y": encode_base64url(&[seed.wrapping_add(1); 32]),
    })
}

fn declaration(name: &str, bytes: &[u8], chunk: usize, channel: Snowflake) -> Value {
    json!({
        "filename": name,
        "total_size": bytes.len(),
        "chunk_size": chunk,
        "sha256": sha_hex(bytes),
        "channel_id": channel.to_string(),
        "encrypted": false,
        "spoiler": false,
    })
}

impl Server {
    async fn finish(self) {
        self.pool.close().await;
        let _ = std::fs::remove_dir_all(&self.root);
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn raw(
        &self,
        method: Method,
        path: &str,
        authorization: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(authorization) = authorization {
            request = request.header("Authorization", authorization);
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

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .raw(
                Method::POST,
                "/auth/register",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            authorization: format!("Bearer {}", body["token"].as_str().expect("token")),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.raw(Method::GET, path, Some(&account.authorization), None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.raw(Method::POST, path, Some(&account.authorization), Some(body))
            .await
    }

    async fn put_json(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.raw(Method::PUT, path, Some(&account.authorization), Some(body))
            .await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.raw(Method::DELETE, path, Some(&account.authorization), None)
            .await
    }

    async fn upload(
        &self,
        account: &Account,
        fields: &[(&str, &str)],
        file: (&str, &str, &[u8]),
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url("/uploads"))
            .header("Authorization", &account.authorization)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(multipart(fields, file))
            .send()
            .await
            .expect("multipart request");
        let status = response.status();
        let text = response.text().await.expect("multipart body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn open(&self, account: &Account, declaration: Value) -> (StatusCode, Value) {
        self.post("/uploads/sessions", account, declaration).await
    }

    async fn chunk(
        &self,
        account: &Account,
        session: &str,
        index: u32,
        bytes: Vec<u8>,
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .put(self.url(&format!("/uploads/sessions/{session}/chunks/{index}")))
            .header("Authorization", &account.authorization)
            .header(CONTENT_TYPE, "application/octet-stream")
            .body(bytes)
            .send()
            .await
            .expect("chunk request");
        let status = response.status();
        let text = response.text().await.expect("chunk body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn retried(
        &self,
        account: &Account,
        session: &str,
        index: u32,
        bytes: Vec<u8>,
    ) -> (StatusCode, Value) {
        for _ in 0..100 {
            let (status, body) = self.chunk(account, session, index, bytes.clone()).await;
            if status != StatusCode::TOO_MANY_REQUESTS {
                return (status, body);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("chunk {index} stayed busy");
    }

    async fn exchange(&self, request: Vec<u8>) -> Option<u16> {
        let address = self.http.trim_start_matches("http://");
        let mut socket = tokio::net::TcpStream::connect(address).await.ok()?;
        let _ = socket.write_all(&request).await;
        let mut answer = Vec::new();
        let mut buffer = [0u8; 1024];
        while !answer.windows(2).any(|pair| pair == b"\r\n") {
            let read = socket.read(&mut buffer).await.ok()?;
            if read == 0 {
                return None;
            }
            answer.extend_from_slice(&buffer[..read]);
        }
        let line = String::from_utf8_lossy(&answer);
        line.split_whitespace().nth(1)?.parse().ok()
    }

    fn chunk_head(&self, account: &Account, session: &str, index: u32, framing: &str) -> String {
        format!(
            "PUT /api/v1/uploads/sessions/{session}/chunks/{index} HTTP/1.1\r\nHost: {}\r\nAuthorization: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n{framing}\r\n",
            self.http.trim_start_matches("http://"),
            account.authorization
        )
    }

    async fn announced(
        &self,
        account: &Account,
        session: &str,
        index: u32,
        length: usize,
    ) -> Option<u16> {
        let framing = format!("Content-Length: {length}\r\nExpect: 100-continue\r\n");
        self.exchange(
            self.chunk_head(account, session, index, &framing)
                .into_bytes(),
        )
        .await
    }

    async fn streamed(
        &self,
        account: &Account,
        session: &str,
        index: u32,
        bytes: &[u8],
    ) -> Option<u16> {
        let mut request = self
            .chunk_head(account, session, index, "Transfer-Encoding: chunked\r\n")
            .into_bytes();
        request.extend_from_slice(format!("{:x}\r\n", bytes.len()).as_bytes());
        request.extend_from_slice(bytes);
        request.extend_from_slice(b"\r\n0\r\n\r\n");
        self.exchange(request).await
    }

    async fn complete(&self, account: &Account, session: &str) -> (StatusCode, Value) {
        self.post(
            &format!("/uploads/sessions/{session}/complete"),
            account,
            json!({}),
        )
        .await
    }

    async fn limits(&self, account: &Account) -> Value {
        let (status, limits) = self.get("/uploads/limits", account).await;
        assert_eq!(status, StatusCode::OK, "{limits}");
        limits
    }

    async fn configure(&self, change: impl FnOnce(&mut InstanceSettings)) {
        let mut settings = instance::settings(&self.pool).await.expect("settings");
        change(&mut settings);
        instance::save_settings(&self.pool, &settings)
            .await
            .expect("saved settings");
    }

    fn part(&self, session: &str) -> PathBuf {
        self.root
            .join("attachments")
            .join(upload_sessions::SESSIONS_DIR)
            .join(format!("{session}{}", upload_sessions::PART_SUFFIX))
    }

    async fn guild_with(&self, owner: &Account, guests: &[&Account]) -> (Snowflake, Snowflake) {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Gros fichiers" }))
            .await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].text();
        for guest in guests {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{channels}");
        let text = channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].snowflake())
            .expect("a text channel");
        (guild_id, text)
    }

    async fn download(&self, account: &Account, url: &str) -> Vec<u8> {
        let response = self
            .client
            .get(format!("{}{url}", self.http))
            .header("Authorization", &account.authorization)
            .send()
            .await
            .expect("download");
        assert_eq!(response.status(), StatusCode::OK);
        response.bytes().await.expect("downloaded bytes").to_vec()
    }
}

#[tokio::test]
async fn a_file_sent_in_chunks_out_of_order_survives_an_interruption_and_joins_a_message() {
    let root = scratch("flow");
    let server = start(&root, "sqlite::memory:", None).await;
    let alice = server.register("j59a_flow_alice").await;
    let bob = server.register("j59a_flow_bob").await;
    let (_, channel) = server.guild_with(&alice, &[&bob]).await;
    server
        .configure(|settings| settings.max_file_bytes = 20 * MIB)
        .await;

    let limits = server.limits(&alice).await;
    assert_eq!(limits["max_file_bytes"], 20 * MIB, "{limits}");
    assert_eq!(limits["ceiling_bytes"], 50 * MIB, "{limits}");
    assert_eq!(limits["direct_max_bytes"], 10 * MIB, "{limits}");
    assert_eq!(limits["chunk_min_bytes"], 2 * MIB);
    assert_eq!(limits["chunk_max_bytes"], 5 * MIB);
    assert_eq!(limits["open_sessions"], 0);
    let (status, account) = server.get("/users/@me/account", &alice).await;
    assert_eq!(status, StatusCode::OK, "{account}");
    assert_eq!(account["max_file_bytes"], 20 * MIB);

    let bytes = noise(1, 11 * MI + 5);
    let channel_id = channel.to_string();
    let (status, direct) = server
        .upload(
            &alice,
            &[("channel_id", &channel_id)],
            ("archive.bin", "application/octet-stream", &bytes),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "the direct route stays at 10 MiB: {direct}"
    );

    let chunk = 4 * MI;
    let (status, session) = server
        .open(&alice, declaration("archive.bin", &bytes, chunk, channel))
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let id = session["id"].text();
    assert_eq!(session["chunk_count"], 3);
    assert_eq!(session["state"], "open");
    assert_eq!(session["received"], json!([]));
    assert!(session["expires_at"].as_i64().expect("expiry") > now_secs());
    assert_eq!(
        std::fs::metadata(server.part(&id))
            .expect("part file")
            .len(),
        bytes.len() as u64,
        "the part file is sized up front"
    );
    assert_eq!(server.limits(&alice).await["open_sessions"], 1);

    let (status, receipt) = server.chunk(&alice, &id, 2, piece(&bytes, chunk, 2)).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    assert_eq!(receipt["received_count"], 1);
    assert_eq!(receipt["received_bytes"], (3 * MI + 5) as i64);
    let (status, receipt) = server.chunk(&alice, &id, 0, piece(&bytes, chunk, 0)).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    assert_eq!(receipt["received_count"], 2);

    let (status, early) = server.complete(&alice, &id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{early}");
    assert_eq!(code_of(&early), i64::from(UPLOAD_INCOMPLETE_CODE));

    let half = piece(&bytes, chunk, 1)[..MI].to_vec();
    let address = server.http.trim_start_matches("http://").to_string();
    let mut socket = tokio::net::TcpStream::connect(&address)
        .await
        .expect("raw connection");
    let head = format!(
        "PUT /api/v1/uploads/sessions/{id}/chunks/1 HTTP/1.1\r\nHost: {address}\r\nAuthorization: {}\r\nContent-Type: application/octet-stream\r\nContent-Length: {chunk}\r\n\r\n",
        alice.authorization
    );
    socket.write_all(head.as_bytes()).await.expect("head");
    socket.write_all(&half).await.expect("first half");
    socket.shutdown().await.expect("network cut");
    drop(socket);

    let (status, resumed) = server.get(&format!("/uploads/sessions/{id}"), &alice).await;
    assert_eq!(status, StatusCode::OK, "{resumed}");
    assert_eq!(resumed["received"], json!([0, 2]), "{resumed}");
    assert_eq!(resumed["received_bytes"], (7 * MI + 5) as i64);
    let (status, listed) = server.get("/uploads/sessions", &alice).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    assert_eq!(listed[0]["id"], id.as_str());

    let (status, receipt) = server
        .retried(&alice, &id, 1, piece(&bytes, chunk, 1))
        .await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    assert_eq!(receipt["received_count"], 3);
    assert_eq!(receipt["received_bytes"], bytes.len() as i64);

    let (status, attachment) = server.complete(&alice, &id).await;
    assert_eq!(status, StatusCode::OK, "{attachment}");
    assert_eq!(attachment["filename"], "archive.bin");
    assert_eq!(attachment["size_bytes"], bytes.len() as i64);
    assert_eq!(attachment["content_type"], "application/octet-stream");
    assert!(
        !server.part(&id).exists(),
        "the part file became the attachment"
    );
    let (status, again) = server.complete(&alice, &id).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["id"], attachment["id"], "completion runs once");
    let (status, done) = server.get(&format!("/uploads/sessions/{id}"), &alice).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["state"], "done");
    assert_eq!(server.limits(&alice).await["open_sessions"], 0);

    let attachment_id = attachment["id"].text();
    let (status, message) = server
        .post(
            &format!("/channels/{channel}/messages"),
            &alice,
            json!({ "content": "le gros fichier", "attachment_ids": [attachment_id] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{message}");
    let (status, history) = server
        .get(&format!("/channels/{channel}/messages?limit=5"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    let seen = history
        .as_array()
        .expect("history")
        .iter()
        .flat_map(|message| {
            message["attachments"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .find(|attached| attached["id"] == attachment["id"])
        .expect("bob sees the attachment");
    let received = server
        .download(&bob, seen["url"].as_str().expect("url"))
        .await;
    assert_eq!(
        sha_hex(&received),
        sha_hex(&bytes),
        "every byte arrives in order"
    );

    let pdf = {
        let mut pdf = b"%PDF-1.7\n".to_vec();
        pdf.extend(noise(2, 3 * MI));
        pdf
    };
    let mut disguised = declaration("rapport.png", &pdf, 2 * MI, channel);
    disguised["content_type"] = json!("image/png");
    let (status, session) = server.open(&alice, disguised).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let pdf_id = session["id"].text();
    let sends = (0..2)
        .map(|index| server.chunk(&alice, &pdf_id, index, piece(&pdf, 2 * MI, index as usize)));
    for (status, receipt) in join_all(sends).await {
        assert_eq!(status, StatusCode::OK, "{receipt}");
    }
    let (status, sniffed) = server.complete(&alice, &pdf_id).await;
    assert_eq!(status, StatusCode::OK, "{sniffed}");
    assert_eq!(
        sniffed["content_type"], "application/pdf",
        "the type comes from the bytes, not the declaration"
    );

    let png = png_bytes();
    let (status, session) = server
        .open(
            &alice,
            declaration("SPOILER_photo.png", &png, 2 * MI, channel),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let png_id = session["id"].text();
    let (status, receipt) = server.chunk(&alice, &png_id, 0, png.clone()).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    let (status, picture) = server.complete(&alice, &png_id).await;
    assert_eq!(status, StatusCode::OK, "{picture}");
    assert_eq!(picture["content_type"], "image/png");
    assert_eq!(
        picture["width"], 16,
        "images go through the usual processing"
    );
    assert!(picture["thumb_url"].is_string());
    assert_eq!(picture["spoiler"], true);
    server.finish().await;
}

#[tokio::test]
async fn duplicates_wrong_sizes_wrong_digests_and_strangers_are_refused() {
    let root = scratch("refusals");
    let server = start(&root, "sqlite::memory:", None).await;
    let alice = server.register("j59a_refuse_alice").await;
    let bob = server.register("j59a_refuse_bob").await;
    let mallory = server.register("j59a_refuse_mallory").await;
    let (guild, channel) = server.guild_with(&alice, &[&bob]).await;
    server
        .configure(|settings| settings.max_file_bytes = 20 * MIB)
        .await;

    let bytes = noise(3, 5 * MI);
    let chunk = 2 * MI;
    for (field, value) in [
        ("chunk_size", json!(MI)),
        ("chunk_size", json!(6 * MI)),
        ("sha256", json!("abc")),
        ("total_size", json!(0)),
        ("total_size", json!(-4)),
    ] {
        let mut bad = declaration("x.bin", &bytes, chunk, channel);
        bad[field] = value.clone();
        let (status, refused) = server.open(&alice, bad).await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "{field} = {value}: {refused}"
        );
    }
    let mut both = declaration("x.bin", &bytes, chunk, channel);
    both["dm_id"] = json!(channel.to_string());
    let (status, refused) = server.open(&alice, both).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let mut neither = declaration("x.bin", &bytes, chunk, channel);
    neither["channel_id"] = Value::Null;
    let (status, refused) = server.open(&alice, neither).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let mut unknown = declaration("x.bin", &bytes, chunk, channel);
    unknown["owner_id"] = json!(bob.id.to_string());
    let (status, refused) = server.open(&alice, unknown).await;
    assert!(status.is_client_error(), "{status}: {refused}");
    let (status, refused) = server
        .open(&mallory, declaration("x.bin", &bytes, chunk, channel))
        .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "a stranger to the server cannot upload there: {status} {refused}"
    );
    let (status, refused) = server
        .raw(
            Method::POST,
            "/uploads/sessions",
            None,
            Some(declaration("x.bin", &bytes, chunk, channel)),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{refused}");

    let (status, session) = server
        .open(&alice, declaration("x.bin", &bytes, chunk, channel))
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let id = session["id"].text();

    let (status, first) = server.chunk(&alice, &id, 0, piece(&bytes, chunk, 0)).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, same) = server.chunk(&alice, &id, 0, piece(&bytes, chunk, 0)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an identical chunk is accepted again: {same}"
    );
    assert_eq!(same["received_count"], 1);
    let (status, conflict) = server.chunk(&alice, &id, 0, noise(9, chunk)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{conflict}");
    assert_eq!(code_of(&conflict), i64::from(UPLOAD_CHUNK_CONFLICT_CODE));
    assert_eq!(
        server.announced(&alice, &id, 1, chunk - 1).await,
        Some(400),
        "a short chunk is refused from its length"
    );
    assert_eq!(
        server.announced(&alice, &id, 2, MI + 1).await,
        Some(413),
        "a long chunk is refused from its length"
    );
    assert_eq!(
        server.announced(&alice, &id, 1, 6 * MI).await,
        Some(413),
        "the route never reads more than one chunk"
    );
    assert_eq!(server.announced(&alice, &id, 3, MI).await, Some(400));
    assert_eq!(
        server.streamed(&alice, &id, 1, &noise(4, chunk - 1)).await,
        Some(400),
        "a short chunk without a declared length is refused once read"
    );
    let overflow = server.streamed(&alice, &id, 2, &noise(4, MI + 1)).await;
    assert!(
        overflow.is_none() || overflow == Some(413),
        "a long chunk without a declared length is cut off: {overflow:?}"
    );
    let (status, still) = server.get(&format!("/uploads/sessions/{id}"), &alice).await;
    assert_eq!(status, StatusCode::OK, "{still}");
    assert_eq!(
        still["received"],
        json!([0]),
        "refused chunks leave no trace"
    );

    for (method, path) in [
        (Method::GET, format!("/uploads/sessions/{id}")),
        (Method::POST, format!("/uploads/sessions/{id}/complete")),
        (Method::DELETE, format!("/uploads/sessions/{id}")),
    ] {
        let (status, body) = server
            .raw(
                method.clone(),
                &path,
                Some(&bob.authorization),
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}: {body}");
    }
    assert_eq!(server.announced(&bob, &id, 1, chunk).await, Some(404));
    let (status, listed) = server.get("/uploads/sessions", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, json!([]));

    let mut forged = declaration("x.bin", &bytes, chunk, channel);
    forged["sha256"] = json!(sha_hex(b"autre chose"));
    let (status, session) = server.open(&alice, forged).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let forged_id = session["id"].text();
    for index in 0..3 {
        let (status, receipt) = server
            .chunk(
                &alice,
                &forged_id,
                index,
                piece(&bytes, chunk, index as usize),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{receipt}");
    }
    let (status, mismatch) = server.complete(&alice, &forged_id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{mismatch}");
    assert_eq!(code_of(&mismatch), i64::from(UPLOAD_DIGEST_MISMATCH_CODE));
    let (status, _) = server
        .get(&format!("/uploads/sessions/{forged_id}"), &alice)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a forged upload is discarded"
    );
    assert!(!server.part(&forged_id).exists());

    let (status, alice_key) = server
        .put_json(
            "/users/@me/e2ee-key",
            &alice,
            json!({ "public_key_jwk": public_jwk(3) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{alice_key}");
    let (status, bob_key) = server
        .put_json(
            "/users/@me/e2ee-key",
            &bob,
            json!({ "public_key_jwk": public_jwk(5) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{bob_key}");
    let (status, secret) = server
        .post(
            "/dms/secret",
            &alice,
            json!({ "recipient_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{secret}");
    let dm = secret["id"].text();
    let sealed = noise(7, 3 * MI + 33);
    let sealed_declaration = |encrypted: bool, spoiler: bool, target: Value| {
        let mut body = json!({
            "filename": "vacances.mp4",
            "total_size": sealed.len(),
            "chunk_size": chunk,
            "sha256": sha_hex(&sealed),
            "encrypted": encrypted,
            "spoiler": spoiler,
            "content_type": "video/mp4",
        });
        for (key, value) in target.as_object().expect("target") {
            body[key] = value.clone();
        }
        body
    };
    let (status, plain) = server
        .open(
            &alice,
            sealed_declaration(false, false, json!({ "dm_id": dm })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{plain}");
    assert_eq!(code_of(&plain), E2EE_CODE);
    let (status, outside) = server
        .open(
            &alice,
            sealed_declaration(true, false, json!({ "channel_id": channel.to_string() })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outside}");
    assert_eq!(code_of(&outside), E2EE_CODE);
    let (status, flagged) = server
        .open(
            &alice,
            sealed_declaration(true, true, json!({ "dm_id": dm })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{flagged}");
    let (status, session) = server
        .open(
            &alice,
            sealed_declaration(true, false, json!({ "dm_id": dm })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(
        session["filename"], "encrypted.bin",
        "the name never reaches the server"
    );
    assert!(session["content_type"].is_null());
    assert!(!session.to_string().contains("vacances"));
    let sealed_id = session["id"].text();
    let sends = (0..2).map(|index| {
        server.chunk(
            &alice,
            &sealed_id,
            index,
            piece(&sealed, chunk, index as usize),
        )
    });
    for (status, receipt) in join_all(sends).await {
        assert_eq!(status, StatusCode::OK, "{receipt}");
    }
    let (status, opaque) = server.complete(&alice, &sealed_id).await;
    assert_eq!(status, StatusCode::OK, "{opaque}");
    assert_eq!(opaque["encrypted"], true);
    assert_eq!(opaque["filename"], "encrypted.bin");
    assert_eq!(opaque["content_type"], "application/octet-stream");
    assert!(opaque["thumb_url"].is_null() && opaque["width"].is_null());
    let (status, session) = server
        .open(&bob, declaration("y.bin", &bytes, chunk, channel))
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let bob_id = session["id"].text();
    for index in 0..3 {
        let (status, receipt) = server
            .chunk(&bob, &bob_id, index, piece(&bytes, chunk, index as usize))
            .await;
        assert_eq!(status, StatusCode::OK, "{receipt}");
    }
    let (status, kicked) = server
        .delete(&format!("/guilds/{guild}/members/{}", bob.id), &alice)
        .await;
    assert!(status.is_success(), "{kicked}");
    let (status, revoked) = server.complete(&bob, &bob_id).await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "rights are checked again at completion: {status} {revoked}"
    );
    let (status, _) = server
        .get(&format!("/uploads/sessions/{bob_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!server.part(&bob_id).exists());

    server.finish().await;
}

#[tokio::test]
async fn quota_is_reserved_at_opening_and_released_on_cancel_and_expiry() {
    let root = scratch("quota");
    let server = start(&root, "sqlite::memory:", None).await;
    let alice = server.register("j59a_quota_alice").await;
    let (_, channel) = server.guild_with(&alice, &[]).await;
    server
        .configure(|settings| {
            settings.max_file_bytes = 30 * MIB;
            settings.default_storage_quota_bytes = Some(24 * MIB);
        })
        .await;
    let limits = server.limits(&alice).await;
    assert_eq!(limits["storage_quota_bytes"], 24 * MIB, "{limits}");
    assert_eq!(limits["storage_remaining_bytes"], 24 * MIB, "{limits}");

    let big = |seed: u64| {
        json!({
            "filename": format!("film-{seed}.mkv"),
            "total_size": 16 * MIB,
            "chunk_size": 4 * MIB,
            "sha256": sha_hex(&[seed as u8]),
            "channel_id": channel.to_string(),
            "encrypted": false,
            "spoiler": false,
        })
    };
    let (status, first) = server.open(&alice, big(1)).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let first_id = first["id"].text();
    let limits = server.limits(&alice).await;
    assert_eq!(limits["storage_remaining_bytes"], 8 * MIB, "{limits}");
    assert_eq!(limits["allowance_bytes"], 8 * MIB, "{limits}");
    let (status, refused) = server.open(&alice, big(2)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{refused}");
    assert_eq!(code_of(&refused), STORAGE_FULL_CODE);
    let nine = noise(11, 9 * MI);
    let channel_id = channel.to_string();
    let (status, direct) = server
        .upload(
            &alice,
            &[("channel_id", &channel_id)],
            ("neuf.bin", "application/octet-stream", &nine),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "the reservation also binds direct uploads: {direct}"
    );

    let (status, cancelled) = server
        .delete(&format!("/uploads/sessions/{first_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    assert!(
        !server.part(&first_id).exists(),
        "cancel removes the part file"
    );
    let (status, _) = server
        .get(&format!("/uploads/sessions/{first_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        server.limits(&alice).await["storage_remaining_bytes"],
        24 * MIB,
        "cancel frees the reservation"
    );

    let (status, second) = server.open(&alice, big(2)).await;
    assert_eq!(status, StatusCode::OK, "{second}");
    let second_id = second["id"].text();
    let (status, receipt) = server.chunk(&alice, &second_id, 0, noise(12, 4 * MI)).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    std::fs::File::options()
        .write(true)
        .open(server.part(&second_id))
        .expect("part file")
        .set_modified(SystemTime::now() - Duration::from_secs(3 * 3_600))
        .expect("aged part file");
    rcord_server::maintenance::sweep(&server.pool, &server.state.config)
        .await
        .expect("maintenance sweep");
    assert!(
        server.part(&second_id).exists(),
        "the hourly attachment sweep leaves live sessions alone"
    );
    let removed = upload_sessions::sweep(&server.state, now_secs() + 60)
        .await
        .expect("early sweep");
    assert_eq!(removed, 0, "a live session is kept");
    let removed = upload_sessions::sweep(&server.state, now_secs() + UPLOAD_SESSION_IDLE_SECS + 1)
        .await
        .expect("late sweep");
    assert_eq!(removed, 1, "two idle hours end a session");
    assert!(!server.part(&second_id).exists());
    assert_eq!(
        server.limits(&alice).await["storage_remaining_bytes"],
        24 * MIB,
        "expiry frees the reservation"
    );

    let stray = root
        .join("attachments")
        .join(upload_sessions::SESSIONS_DIR)
        .join(format!("424242{}", upload_sessions::PART_SUFFIX));
    std::fs::write(&stray, b"orphan").expect("stray part");
    let fresh_stray = root
        .join("attachments")
        .join(upload_sessions::SESSIONS_DIR)
        .join(format!("434343{}", upload_sessions::PART_SUFFIX));
    std::fs::write(&fresh_stray, b"orphan").expect("fresh stray part");
    std::fs::File::options()
        .write(true)
        .open(&stray)
        .expect("stray")
        .set_modified(SystemTime::now() - Duration::from_secs(600))
        .expect("aged stray");
    let removed = upload_sessions::sweep(&server.state, now_secs())
        .await
        .expect("stray sweep");
    assert_eq!(removed, 1);
    assert!(!stray.exists(), "a part file without a session is removed");
    assert!(fresh_stray.exists(), "a part file being created is spared");

    let (status, lost) = server.open(&alice, big(3)).await;
    assert_eq!(status, StatusCode::OK, "{lost}");
    let lost_id = lost["id"].text();
    std::fs::remove_file(server.part(&lost_id)).expect("lost part");
    sqlx::query("UPDATE upload_sessions SET created_at = created_at - 600 WHERE id = ?")
        .bind(lost_id.parse::<i64>().expect("numeric id"))
        .execute(&server.pool)
        .await
        .expect("aged session");
    let removed = upload_sessions::sweep(&server.state, now_secs())
        .await
        .expect("lost sweep");
    assert_eq!(removed, 1, "a session whose file vanished is closed");
    assert_eq!(
        server.limits(&alice).await["storage_remaining_bytes"],
        24 * MIB
    );

    let small = |seed: u64| {
        json!({
            "filename": format!("note-{seed}.txt"),
            "total_size": 1000,
            "chunk_size": 2 * MIB,
            "sha256": sha_hex(&[seed as u8]),
            "channel_id": channel.to_string(),
            "encrypted": false,
            "spoiler": false,
        })
    };
    server
        .configure(|settings| settings.instance_storage_quota_bytes = Some(MIB))
        .await;
    let (status, refused) = server.open(&alice, big(4)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{refused}");
    assert_eq!(code_of(&refused), STORAGE_FULL_CODE);
    server
        .configure(|settings| settings.instance_storage_quota_bytes = None)
        .await;
    for seed in 0..10 {
        let (status, opened) = server.open(&alice, small(seed)).await;
        assert_eq!(status, StatusCode::OK, "{opened}");
    }
    assert_eq!(server.limits(&alice).await["open_sessions"], 10);
    let (status, refused) = server.open(&alice, small(10)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(code_of(&refused), i64::from(UPLOAD_SESSION_LIMIT_CODE));
    server.finish().await;
}

#[tokio::test]
async fn a_restart_mid_upload_keeps_received_chunks_and_still_frees_the_quota() {
    let root = scratch("restart");
    let database = file_database(&root);
    let before = start(&root, &database, None).await;
    let alice = before.register("j59a_restart_alice").await;
    let (_, channel) = before.guild_with(&alice, &[]).await;
    before
        .configure(|settings| {
            settings.max_file_bytes = 30 * MIB;
            settings.default_storage_quota_bytes = Some(40 * MIB);
        })
        .await;
    let bytes = noise(21, 6 * MI + 7);
    let chunk = 3 * MI;
    let (status, kept) = before
        .open(&alice, declaration("reprise.bin", &bytes, chunk, channel))
        .await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    let kept_id = kept["id"].text();
    for index in [0u32, 2] {
        let (status, receipt) = before
            .chunk(
                &alice,
                &kept_id,
                index,
                piece(&bytes, chunk, index as usize),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{receipt}");
    }
    let other = noise(22, 4 * MI);
    let (status, stuck) = before
        .open(&alice, declaration("coupure.bin", &other, 2 * MI, channel))
        .await;
    assert_eq!(status, StatusCode::OK, "{stuck}");
    let stuck_id = stuck["id"].text();
    sqlx::query("UPDATE upload_sessions SET state = 'completing' WHERE id = ?")
        .bind(stuck_id.parse::<i64>().expect("numeric id"))
        .execute(&before.pool)
        .await
        .expect("interrupted completion");
    let remaining = (40 * MI - bytes.len() - other.len()) as i64;
    assert_eq!(
        before.limits(&alice).await["storage_remaining_bytes"],
        remaining
    );

    let after = start(&root, &database, None).await;
    let reopened = upload_sessions::recover(&after.state)
        .await
        .expect("recovery");
    assert_eq!(reopened, 1, "an interrupted completion is reopened");
    assert_eq!(
        after.limits(&alice).await["storage_remaining_bytes"],
        remaining,
        "reservations survive the restart"
    );
    let (status, resumed) = after
        .get(&format!("/uploads/sessions/{kept_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{resumed}");
    assert_eq!(resumed["received"], json!([0, 2]));
    let (status, receipt) = after
        .chunk(&alice, &kept_id, 1, piece(&bytes, chunk, 1))
        .await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    let (status, attachment) = after.complete(&alice, &kept_id).await;
    assert_eq!(status, StatusCode::OK, "{attachment}");
    assert_eq!(attachment["size_bytes"], bytes.len() as i64);
    let (status, stuck) = after
        .get(&format!("/uploads/sessions/{stuck_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{stuck}");
    assert_eq!(stuck["state"], "open");

    let removed = upload_sessions::sweep(&after.state, now_secs() + UPLOAD_SESSION_IDLE_SECS + 1)
        .await
        .expect("sweep after restart");
    assert_eq!(removed, 2, "the stuck session and the finished record");
    assert!(!after.part(&stuck_id).exists());
    let (status, _) = after
        .get(&format!("/uploads/sessions/{kept_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "finished records expire too");
    assert_eq!(
        after.limits(&alice).await["storage_remaining_bytes"],
        (40 * MI - bytes.len()) as i64,
        "only the finished file still counts"
    );
    before.pool.close().await;
    after.finish().await;
}

#[tokio::test]
async fn a_completion_left_by_its_client_still_settles_and_a_stranded_one_reopens() {
    let root = scratch("detached");
    let server = start(&root, "sqlite::memory:", None).await;
    let alice = server.register("j59a_detached_alice").await;
    let (_, channel) = server.guild_with(&alice, &[]).await;
    server
        .configure(|settings| settings.max_file_bytes = 50 * MIB)
        .await;
    let bytes = noise(41, 40 * MI);
    let chunk = 5 * MI;
    let (status, session) = server
        .open(&alice, declaration("depart.bin", &bytes, chunk, channel))
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let id = session["id"].text();
    for index in 0..8 {
        let (status, receipt) = server
            .chunk(&alice, &id, index, piece(&bytes, chunk, index as usize))
            .await;
        assert_eq!(status, StatusCode::OK, "{receipt}");
    }
    let address = server.http.trim_start_matches("http://").to_string();
    let mut socket = tokio::net::TcpStream::connect(&address)
        .await
        .expect("raw connection");
    let request = format!(
        "POST /api/v1/uploads/sessions/{id}/complete HTTP/1.1\r\nHost: {address}\r\nAuthorization: {}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}",
        alice.authorization
    );
    socket.write_all(request.as_bytes()).await.expect("request");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let (status, seen) = server.get(&format!("/uploads/sessions/{id}"), &alice).await;
        assert_eq!(status, StatusCode::OK, "{seen}");
        if seen["state"] == "completing" {
            break;
        }
        assert_eq!(seen["state"], "open", "the client leaves mid-completion");
        assert!(tokio::time::Instant::now() < deadline, "{seen}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    drop(socket);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let settled = loop {
        let (status, seen) = server.get(&format!("/uploads/sessions/{id}"), &alice).await;
        assert_eq!(status, StatusCode::OK, "{seen}");
        if seen["state"] == "done" {
            break seen;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the completion never settled: {seen}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(settled["attachment"]["size_bytes"], bytes.len() as i64);
    assert_eq!(server.limits(&alice).await["open_sessions"], 0);

    let (status, stranded) = server
        .open(
            &alice,
            declaration("bloque.bin", &bytes[..MI], 2 * MI, channel),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stranded}");
    let stranded_id = stranded["id"].text();
    sqlx::query("UPDATE upload_sessions SET state = 'completing' WHERE id = ?")
        .bind(stranded_id.parse::<i64>().expect("numeric id"))
        .execute(&server.pool)
        .await
        .expect("stranded completion");
    let (status, busy) = server
        .delete(&format!("/uploads/sessions/{stranded_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{busy}");
    let reopened = upload_sessions::sweep(&server.state, now_secs())
        .await
        .expect("sweep");
    assert_eq!(reopened, 1, "a completion nobody runs is reopened");
    let (status, seen) = server
        .get(&format!("/uploads/sessions/{stranded_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen["state"], "open");
    let (status, cancelled) = server
        .delete(&format!("/uploads/sessions/{stranded_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    server.finish().await;
}

async fn session_rows(pool: &SqlitePool, session: &str) -> i64 {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM upload_sessions WHERE id = ?")
        .bind(session.parse::<i64>().expect("numeric id"))
        .fetch_one(pool)
        .await
        .expect("session rows")
}

#[tokio::test]
async fn a_declared_spoiler_veils_the_file_a_stranger_never_learns_of_a_completion_and_the_timer_loop_settles_sessions(
) {
    let root = scratch("timers");
    let server = start(&root, "sqlite::memory:", None).await;
    let alice = server.register("j59a_timers_alice").await;
    let bob = server.register("j59a_timers_bob").await;
    let (_, channel) = server.guild_with(&alice, &[&bob]).await;
    let chunk = 2 * MI;

    let bytes = noise(51, 3 * MI);
    let mut veiled = declaration("bande-annonce.bin", &bytes, chunk, channel);
    veiled["spoiler"] = json!(true);
    let (status, session) = server.open(&alice, veiled).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["spoiler"], true, "{session}");
    let id = session["id"].text();
    for index in 0..2 {
        let (status, receipt) = server
            .chunk(&alice, &id, index, piece(&bytes, chunk, index as usize))
            .await;
        assert_eq!(status, StatusCode::OK, "{receipt}");
    }
    let held = server
        .state
        .chunk_writes
        .finish(id.parse::<u64>().expect("numeric id"))
        .expect("the owner's completion pass");
    let (status, stranger) = server.complete(&bob, &id).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a stranger gets the same answer whether or not the owner is completing: {stranger}"
    );
    let (status, busy) = server.complete(&alice, &id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{busy}");
    drop(held);
    let (status, attachment) = server.complete(&alice, &id).await;
    assert_eq!(status, StatusCode::OK, "{attachment}");
    assert_eq!(
        attachment["spoiler"], true,
        "the spoiler declared at opening veils a file whose name says nothing: {attachment}"
    );

    let stranded_bytes = noise(52, 3 * MI);
    let (status, stranded) = server
        .open(
            &alice,
            declaration("bloque.bin", &stranded_bytes, chunk, channel),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stranded}");
    let stranded_id = stranded["id"].text();
    sqlx::query("UPDATE upload_sessions SET state = 'completing' WHERE id = ?")
        .bind(stranded_id.parse::<i64>().expect("numeric id"))
        .execute(&server.pool)
        .await
        .expect("completion cut by a restart");
    let stale_bytes = noise(53, 3 * MI);
    let (status, stale) = server
        .open(
            &alice,
            declaration("oublie.bin", &stale_bytes, chunk, channel),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stale}");
    let stale_id = stale["id"].text();
    sqlx::query("UPDATE upload_sessions SET expires_at = ? WHERE id = ?")
        .bind(now_secs() - 1)
        .bind(stale_id.parse::<i64>().expect("numeric id"))
        .execute(&server.pool)
        .await
        .expect("expired session");
    assert!(server.part(&stale_id).exists());
    assert_eq!(server.limits(&alice).await["open_sessions"], 2);
    let sweep_kept_away = server
        .state
        .chunk_writes
        .finish(stranded_id.parse::<u64>().expect("numeric id"))
        .expect("a pass that keeps the periodic sweep from reopening");
    tokio::spawn(rcord_server::timers::run_every(
        server.state.clone(),
        Duration::from_millis(100),
        Duration::from_millis(100),
    ));
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let (status, seen) = server
            .get(&format!("/uploads/sessions/{stranded_id}"), &alice)
            .await;
        assert_eq!(status, StatusCode::OK, "{seen}");
        let reopened = seen["state"] == "open";
        let swept = session_rows(&server.pool, &stale_id).await == 0;
        if reopened && swept {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the timer loop must reopen the interrupted completion at start and sweep the expired session: reopened {reopened}, swept {swept}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    drop(sweep_kept_away);
    assert!(!server.part(&stale_id).exists());
    assert_eq!(
        server.limits(&alice).await["open_sessions"],
        1,
        "the expired session gave its reservation back"
    );
    server.finish().await;
}

#[tokio::test]
async fn the_host_ceiling_bounds_the_admin_setting() {
    let root = scratch("ceiling");
    let server = start(&root, "sqlite::memory:", Some(12)).await;
    let alice = server.register("j59a_ceiling_alice").await;
    let (_, channel) = server.guild_with(&alice, &[]).await;
    server
        .configure(|settings| settings.max_file_bytes = 100 * MIB)
        .await;
    let limits = server.limits(&alice).await;
    assert_eq!(limits["ceiling_bytes"], 12 * MIB, "{limits}");
    assert_eq!(limits["max_file_bytes"], 12 * MIB, "{limits}");
    let (status, account) = server.get("/users/@me/account", &alice).await;
    assert_eq!(status, StatusCode::OK, "{account}");
    assert_eq!(account["max_file_bytes"], 12 * MIB);
    let (status, instance) = server.raw(Method::GET, "/instance", None, None).await;
    assert_eq!(status, StatusCode::OK, "{instance}");
    assert_eq!(instance["max_file_bytes"], 12 * MIB);
    let declared = |size: i64| {
        json!({
            "filename": "limite.bin",
            "total_size": size,
            "chunk_size": 4 * MIB,
            "sha256": sha_hex(b"limite"),
            "channel_id": channel.to_string(),
            "encrypted": false,
            "spoiler": false,
        })
    };
    let (status, over) = server.open(&alice, declared(12 * MIB + 1)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{over}");
    let (status, exact) = server.open(&alice, declared(12 * MIB)).await;
    assert_eq!(status, StatusCode::OK, "{exact}");
    server
        .configure(|settings| settings.max_file_bytes = 6 * MIB)
        .await;
    let (status, lowered) = server.open(&alice, declared(7 * MIB)).await;
    assert_eq!(
        status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "the admin setting can only lower the ceiling: {lowered}"
    );
    assert_eq!(server.limits(&alice).await["max_file_bytes"], 6 * MIB);
    server.finish().await;
}

fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .expect("free port")
        .port()
}

#[cfg(unix)]
fn status_bytes(pid: u32, field: &str) -> Option<Option<u64>> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let Some(line) = status.lines().find(|line| line.starts_with(field)) else {
        return Some(None);
    };
    Some(
        line.trim_start_matches(field)
            .trim()
            .trim_end_matches("kB")
            .trim()
            .parse::<u64>()
            .ok()
            .map(|kib| kib * 1024),
    )
}

#[cfg(unix)]
fn peak_memory_of(pid: u32) -> Option<u64> {
    status_bytes(pid, "VmHWM:").unwrap_or_else(|| memory_of(pid))
}

#[cfg(unix)]
fn memory_of(pid: u32) -> Option<u64> {
    if let Some(resident) = status_bytes(pid, "VmRSS:") {
        return resident;
    }
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let kib: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    Some(kib * 1024)
}

#[cfg(windows)]
fn memory_of(pid: u32) -> Option<u64> {
    counters_of(pid).map(|counters| counters.WorkingSetSize as u64)
}

#[cfg(windows)]
fn peak_memory_of(pid: u32) -> Option<u64> {
    counters_of(pid).map(|counters| counters.PeakWorkingSetSize as u64)
}

#[cfg(windows)]
fn counters_of(
    pid: u32,
) -> Option<windows_sys::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..PROCESS_MEMORY_COUNTERS::default()
    };
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let read = unsafe { K32GetProcessMemoryInfo(handle, &mut counters, size) };
    unsafe { CloseHandle(handle) };
    (read != 0).then_some(counters)
}

struct Spawned {
    child: std::process::Child,
    log: PathBuf,
}

impl Spawned {
    fn journal(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

impl Drop for Spawned {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn launch(root: &Path, port: u16, ceiling: &str) -> Spawned {
    let log = root.join("server.log");
    let output = std::fs::File::create(&log).expect("server log");
    let errors = output.try_clone().expect("server log");
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_rcord-server"))
        .current_dir(root)
        .env("DATABASE_URL", file_database(root))
        .env("RCORD_DATA_DIR", root)
        .env("RCORD_HTTP_BIND", format!("127.0.0.1:{port}"))
        .env("RCORD_VOICE_TOKEN_SECRET", SECRET)
        .env("RCORD_VOICE_CONTROL_ADDR", "")
        .env("RCORD_OFFICIAL_BOT_PROVISION", "0")
        .env("RCORD_OFFICIAL_BOT_AUTOSTART", "0")
        .env(upload_sessions::MAX_UPLOAD_ENV, ceiling)
        .env("RUST_LOG", "warn")
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors)
        .spawn()
        .expect("rcord-server starts");
    Spawned { child, log }
}

#[tokio::test]
async fn the_real_server_reads_its_ceiling_and_keeps_flat_memory_through_300_mib() {
    let refused_root = scratch("ceiling-refused");
    let mut refused = launch(&refused_root, free_port(), "501");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let exit = loop {
        if let Some(exit) = refused.child.try_wait().expect("server status") {
            break exit;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "a ceiling above 500 MiB must stop the server: {}",
            refused.journal()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(!exit.success());
    assert!(
        refused.journal().contains(upload_sessions::MAX_UPLOAD_ENV),
        "the refusal names the variable: {}",
        refused.journal()
    );
    drop(refused);
    let _ = std::fs::remove_dir_all(&refused_root);

    let root = scratch("memory");
    let port = free_port();
    let mut spawned = launch(&root, port, "500");
    let client = Client::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(90);
    loop {
        let healthy = client
            .get(format!("http://127.0.0.1:{port}/health"))
            .send()
            .await
            .is_ok_and(|response| response.status().is_success());
        if healthy {
            break;
        }
        assert!(
            spawned.child.try_wait().expect("server status").is_none(),
            "rcord-server exited early: {}",
            spawned.journal()
        );
        assert!(
            tokio::time::Instant::now() < deadline,
            "rcord-server did not start: {}",
            spawned.journal()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let pid = spawned.child.id();
    let db = Db::connect(&file_database(&root))
        .await
        .expect("shared database");
    let server = Server {
        http: format!("http://127.0.0.1:{port}"),
        client,
        pool: db.pool.clone(),
        state: AppState::new(db, config_in(&root, &file_database(&root))),
        root: root.clone(),
    };
    let alice = server.register("j59a_memory_alice").await;
    let (_, channel) = server.guild_with(&alice, &[]).await;
    server
        .configure(|settings| settings.max_file_bytes = 500 * MIB)
        .await;
    let limits = server.limits(&alice).await;
    assert_eq!(limits["ceiling_bytes"], 500 * MIB, "{limits}");
    assert_eq!(limits["max_file_bytes"], 500 * MIB, "{limits}");

    let chunk = 5 * MI;
    let count = 60u32;
    let block = noise(31, chunk);
    let chunk_bytes = |index: u32| {
        let mut bytes = block.clone();
        bytes[4..8].copy_from_slice(&index.to_le_bytes());
        bytes
    };
    let mut hasher = Sha256::new();
    for index in 0..count {
        hasher.update(chunk_bytes(index));
    }
    let total = i64::from(count) * chunk as i64;
    let (status, session) = server
        .open(
            &alice,
            json!({
                "filename": "trois-cents.bin",
                "total_size": total,
                "chunk_size": chunk,
                "sha256": hex::encode(hasher.finalize()),
                "channel_id": channel.to_string(),
                "encrypted": false,
                "spoiler": false,
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let id = session["id"].text();
    let mut baseline = 0u64;
    let mut peak = 0u64;
    for batch in (0..count).collect::<Vec<_>>().chunks(3) {
        let sends = batch
            .iter()
            .map(|&index| server.chunk(&alice, &id, index, chunk_bytes(index)));
        for (status, receipt) in join_all(sends).await {
            assert_eq!(status, StatusCode::OK, "{receipt}");
        }
        let resident = memory_of(pid).expect("server memory");
        if batch[0] < 6 {
            baseline = baseline.max(resident);
        } else {
            peak = peak.max(resident);
        }
    }
    let (status, attachment) = server.complete(&alice, &id).await;
    assert_eq!(status, StatusCode::OK, "{attachment}");
    assert_eq!(attachment["size_bytes"], total);
    peak = peak.max(memory_of(pid).expect("server memory"));
    let high_water = peak_memory_of(pid).expect("server peak memory");
    peak = peak.max(high_water);
    let growth = peak.saturating_sub(baseline);
    eprintln!(
        "j59a memory: baseline {} MiB, peak {} MiB, high water {} MiB, growth {} MiB over a {} MiB upload",
        baseline / MIB as u64,
        peak / MIB as u64,
        high_water / MIB as u64,
        growth / MIB as u64,
        total / MIB
    );
    assert!(
        growth < 64 * MIB as u64,
        "the server never holds the file in memory: baseline {baseline}, peak {peak}"
    );
    let stored = root.join("attachments").join(attachment["id"].text());
    assert_eq!(
        std::fs::metadata(&stored).expect("stored file").len(),
        total as u64
    );
    assert!(!server.part(&id).exists());
    assert!(spawned.child.try_wait().expect("server status").is_none());
    drop(spawned);
    server.finish().await;
}
