use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::api::marketplace::Marketplace;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_TYPE, RETRY_AFTER};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j59c marche communautaire relu";
const VECTORS: &str = include_str!("../../../../docs/protocol/rcordmod-vectors.json");
const BOUNDARY: &str = "rcordj59cboundary";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(500);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const SUDO_CODE: i64 = 40058;
const ARCHIVE_REFUSED: i64 = 40153;
const CLOSED: i64 = 40154;
const QUOTA: i64 = 40155;
const CONFLICT: i64 = 40156;
const REVOKED: i64 = 40157;
const TEXT: i64 = 40158;

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

#[derive(Clone)]
struct Account {
    token: String,
    id: Snowflake,
}

struct Server {
    http: String,
    gateway: String,
    client: Client,
    pool: SqlitePool,
    root: PathBuf,
}

struct Download {
    status: StatusCode,
    header_sha: Option<String>,
    content_type: Option<String>,
    disposition: Option<String>,
    nosniff: bool,
    bytes: Vec<u8>,
}

fn scratch(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "rcord-e2e-j59c-{}-{label}-{}",
        std::process::id(),
        crate::common::next_worker()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch folder");
    root
}

fn config_in(root: &Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: format!(
            "sqlite://{}?mode=rwc",
            root.join("rcord.db").to_string_lossy().replace('\\', "/")
        ),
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
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn start_with(label: &str, policy: &[(&str, &str)]) -> Server {
    let root = scratch(label);
    let config = config_in(&root);
    let db = Db::connect(&config.database_url).await.expect("database");
    let pool = db.pool.clone();
    let mut state = AppState::new(db, config);
    *state.ids.lock().await = SnowflakeGenerator::new(crate::common::next_worker());
    let values: Vec<(String, String)> = policy
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect();
    state.marketplace = Arc::new(
        Marketplace::parse(|name| {
            values
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        })
        .expect("marketplace policy"),
    );
    let app = rcord_server::app::router(state);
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
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        pool,
        root,
    }
}

async fn start(label: &str) -> Server {
    start_with(label, &[]).await
}

fn vector(name: &str) -> Vec<u8> {
    let parsed: Value = serde_json::from_str(VECTORS).expect("vectors");
    let case = parsed["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["name"] == name)
        .unwrap_or_else(|| panic!("vector {name}"))
        .clone();
    base64::engine::general_purpose::STANDARD
        .decode(case["archive"].as_str().expect("archive"))
        .expect("base64")
}

fn vector_sha(name: &str) -> String {
    hex::encode(Sha256::digest(vector(name)))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        let name_len = name.len() as u16;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0x0021u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0x0021u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn listed(path: &str, data: &[u8]) -> Value {
    json!({ "path": path, "sha256": hex::encode(Sha256::digest(data)), "size": data.len() })
}

fn theme_archive(id: &str, version: &str, css: &str) -> Vec<u8> {
    let manifest = json!({
        "format": 1,
        "id": id,
        "name": "Crépuscule",
        "version": version,
        "author": "Atelier",
        "description": "Un thème du soir",
        "class": "theme",
        "permissions": [],
        "files": [listed("theme.css", css.as_bytes())],
        "styles": ["theme.css"]
    })
    .to_string();
    zip(&[
        ("manifest.json", manifest.as_bytes()),
        ("theme.css", css.as_bytes()),
    ])
}

fn plugin_archive(id: &str, version: &str, code: &str) -> Vec<u8> {
    let manifest = json!({
        "format": 1,
        "id": id,
        "name": "Horloge",
        "version": version,
        "author": "Atelier",
        "description": "Affiche l'heure",
        "class": "plugin",
        "permissions": ["notifications:toast"],
        "main": "main.js",
        "files": [listed("main.js", code.as_bytes())]
    })
    .to_string();
    zip(&[
        ("manifest.json", manifest.as_bytes()),
        ("main.js", code.as_bytes()),
    ])
}

fn form(summary: &str, notes: &str, archive: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in [("summary", summary), ("release_notes", notes)] {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"archive\"; filename=\"mod.rcordmod\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(archive);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn code_of(body: &Value) -> i64 {
    body["code"].as_i64().unwrap_or_default()
}

fn ids_of(list: &Value) -> Vec<Snowflake> {
    list.as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["id"].snowflake())
                .collect()
        })
        .unwrap_or_default()
}

impl Server {
    async fn finish(self) {
        self.pool.close().await;
        let _ = std::fs::remove_dir_all(&self.root);
    }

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
            .header("Authorization", format!("Bearer {}", account.token));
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
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn admin(&self, username: &str) -> Account {
        let account = self.register(username).await;
        let promoted = rcord_db::repos::instance::set_admin_by_username(&self.pool, username, true)
            .await
            .expect("promotion");
        assert!(promoted.is_some());
        crate::common::arm_admin(&self.client, &self.url(""), &account.token, PASSWORD).await;
        account
    }

    async fn drop_sudo(&self, account: &Account) {
        sqlx::query("UPDATE sessions SET sudo_until = NULL WHERE user_id = ?")
            .bind(account.id.as_u64() as i64)
            .execute(&self.pool)
            .await
            .expect("sudo window closed");
    }

    async fn upload(
        &self,
        path: &str,
        account: &Account,
        summary: &str,
        notes: &str,
        archive: &[u8],
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url(path))
            .header("Authorization", format!("Bearer {}", account.token))
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(form(summary, notes, archive))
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

    async fn publish(&self, account: &Account, summary: &str, archive: &[u8]) -> Value {
        let (status, body) = self
            .upload(
                "/marketplace/mods",
                account,
                summary,
                "Première version",
                archive,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body
    }

    async fn fetch(&self, path: &str, account: &Account) -> Download {
        let response = self
            .client
            .get(self.url(path))
            .header("Authorization", format!("Bearer {}", account.token))
            .send()
            .await
            .expect("download request");
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string)
        };
        let status = response.status();
        let header_sha = header("x-rcord-mod-sha256");
        let content_type = header(CONTENT_TYPE.as_str());
        let disposition = header(CONTENT_DISPOSITION.as_str());
        let nosniff = header("x-content-type-options").as_deref() == Some("nosniff");
        let bytes = response.bytes().await.expect("download body").to_vec();
        Download {
            status,
            header_sha,
            content_type,
            disposition,
            nosniff,
            bytes,
        }
    }

    async fn catalog(&self, query: &str, account: &Account) -> Value {
        let (status, page) = self
            .get(&format!("/marketplace/mods{query}"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page
    }

    async fn connect(&self, account: &Account) -> Socket {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway upgrade");
        assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
        let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        dispatch_where(&mut socket, "READY", |_| true).await;
        socket
    }

    async fn log_details(&self) -> Vec<String> {
        sqlx::query_scalar::<_, Option<String>>("SELECT detail FROM admin_security_log ORDER BY id")
            .fetch_all(&self.pool)
            .await
            .expect("security log")
            .into_iter()
            .flatten()
            .collect()
    }

    fn stored_files(&self) -> Vec<String> {
        std::fs::read_dir(self.root.join("marketplace"))
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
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
            Ok(Some(Ok(_))) => {}
            Ok(_) => return true,
        }
    }
}

#[tokio::test]
async fn themes_and_packs_publish_at_once_and_install_with_a_verified_sha256() {
    let server = start("publish").await;
    let alice = server.register("alice59c").await;
    let bob = server.register("bob59c").await;
    let carol = server.register("carol59c").await;

    let theme = server
        .publish(
            &alice,
            "Un violet doux pour le soir",
            &vector("theme-with-preview"),
        )
        .await;
    assert_eq!(theme["status"], "approved", "{theme}");
    assert_eq!(theme["verified"], false);
    assert_eq!(theme["class"], "theme");
    assert_eq!(theme["sha256"], vector_sha("theme-with-preview"));
    assert_eq!(theme["author"]["username"], "alice59c");
    let theme_id = theme["id"].snowflake().expect("theme id");
    let pack = server
        .publish(&alice, "Un ping discret", &vector("soundpack-wav"))
        .await;
    assert_eq!(pack["status"], "approved");
    let pack_id = pack["id"].snowflake().expect("pack id");
    let pack_version = pack["version_id"].snowflake().expect("pack version");

    let page = server.catalog("", &bob).await;
    let listed = ids_of(&page["mods"]);
    assert!(
        listed.contains(&theme_id) && listed.contains(&pack_id),
        "{page}"
    );
    assert_eq!(page["total"], 2);
    let packs = server.catalog("?kind=soundpack", &bob).await;
    assert_eq!(ids_of(&packs["mods"]), [pack_id]);
    let searched = server.catalog("?q=alice59c&sort=recent", &bob).await;
    assert_eq!(ids_of(&searched["mods"]).len(), 2);
    let none = server.catalog("?q=%25%5F%25", &bob).await;
    assert!(ids_of(&none["mods"]).is_empty(), "{none}");
    let (status, refused) = server.get("/marketplace/mods?kind=script", &bob).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let (status, detail) = server
        .get(&format!("/marketplace/mods/{pack_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["sounds"][0]["id"], "chat.message");
    assert!(
        detail["sounds"][0]["duration_ms"]
            .as_u64()
            .expect("duration")
            > 0
    );
    assert_eq!(detail["installed"], false);
    let wav = detail["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|file| file["path"] == "sounds/ping.wav")
        .expect("listed sound")
        .clone();
    assert_eq!(wav["kind"], "sound");
    let extract = server
        .fetch(
            &format!("/marketplace/mods/{pack_id}/files?path=sounds/ping.wav"),
            &bob,
        )
        .await;
    assert_eq!(extract.status, StatusCode::OK);
    assert_eq!(hex::encode(Sha256::digest(&extract.bytes)), wav["sha256"]);
    assert_eq!(
        extract.content_type.as_deref(),
        Some("application/octet-stream")
    );
    assert!(extract.nosniff);
    assert!(extract
        .disposition
        .as_deref()
        .is_some_and(|value| value.starts_with("attachment")));
    for hidden in ["../rcord.db", "sounds/absent.wav", "manifest.json/../x"] {
        let refused = server
            .fetch(
                &format!("/marketplace/mods/{pack_id}/files?path={hidden}"),
                &bob,
            )
            .await;
        assert_eq!(refused.status, StatusCode::NOT_FOUND, "{hidden}");
    }

    let download = server
        .fetch(&format!("/marketplace/mods/{pack_id}/download"), &bob)
        .await;
    assert_eq!(download.status, StatusCode::OK);
    let sha = download.header_sha.clone().expect("sha header");
    assert_eq!(sha, vector_sha("soundpack-wav"));
    assert_eq!(hex::encode(Sha256::digest(&download.bytes)), sha);
    assert_eq!(
        download.content_type.as_deref(),
        Some("application/octet-stream")
    );
    assert!(download.nosniff);
    assert_eq!(
        download.disposition.as_deref(),
        Some("attachment; filename=\"rcord.test.pack-1.0.0.rcordmod\"")
    );
    assert!(rcord_mods::verify_archive(&download.bytes).is_ok());

    let (status, body) = server
        .post(
            &format!("/marketplace/mods/{pack_id}/install"),
            &bob,
            json!({ "version_id": pack_version.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, rated) = server
        .put(
            &format!("/marketplace/mods/{pack_id}/rating"),
            &bob,
            json!({ "stars": 5, "review": "Très agréable" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rated}");
    assert_eq!(rated["rating_count"], 1);
    assert_eq!(rated["rating_average"], 5.0);
    assert_eq!(rated["installs"], 1);
    assert_eq!(rated["installed"], true);
    assert_eq!(rated["my_rating"]["stars"], 5);
    let (status, _) = server
        .put(
            &format!("/marketplace/mods/{pack_id}/rating"),
            &alice,
            json!({ "stars": 5 }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "authors do not rate their own mod"
    );
    let (status, _) = server
        .put(
            &format!("/marketplace/mods/{pack_id}/rating"),
            &carol,
            json!({ "stars": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "rating needs an install");

    let (status, synced) = server
        .post(
            "/marketplace/sync",
            &bob,
            json!({ "mods": [{ "id": pack_id.to_string(), "sha256": sha }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{synced}");
    assert!(synced["updates"].as_array().expect("updates").is_empty());
    assert!(synced["withdrawn"]
        .as_array()
        .expect("withdrawn")
        .is_empty());
    let (_, elsewhere) = server
        .post("/marketplace/sync", &bob, json!({ "mods": [] }))
        .await;
    assert_eq!(ids_of(&elsewhere["elsewhere"]), [pack_id], "{elsewhere}");

    let bumped = theme_archive(
        "rcord.test.theme",
        "1.0.1",
        ":root { --rcord-brand: #6d28d9; }\n",
    );
    let (status, mine) = server
        .upload(
            &format!("/marketplace/mods/{theme_id}/versions"),
            &alice,
            "",
            "Violet plus profond",
            &bumped,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{mine}");
    assert_eq!(mine["version"], "1.0.1");
    assert_eq!(mine["versions"].as_array().expect("versions").len(), 2);
    assert_eq!(mine["summary"], "Un violet doux pour le soir");
    let (status, synced) = server
        .post(
            "/marketplace/sync",
            &bob,
            json!({ "mods": [{ "id": theme_id.to_string(), "sha256": vector_sha("theme-with-preview") }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(synced["updates"][0]["version"], "1.0.1", "{synced}");
    assert_eq!(
        synced["updates"][0]["sha256"],
        hex::encode(Sha256::digest(&bumped))
    );
    let (status, older) = server
        .upload(
            &format!("/marketplace/mods/{theme_id}/versions"),
            &alice,
            "",
            "",
            &theme_archive(
                "rcord.test.theme",
                "1.0.1",
                ":root { --rcord-brand: #111; }\n",
            ),
        )
        .await;
    assert_eq!(
        (status, code_of(&older)),
        (StatusCode::BAD_REQUEST, CONFLICT),
        "{older}"
    );
    let (status, stolen) = server
        .upload(
            "/marketplace/mods",
            &carol,
            "Copie",
            "",
            &vector("soundpack-wav"),
        )
        .await;
    assert_eq!(
        (status, code_of(&stolen)),
        (StatusCode::BAD_REQUEST, CONFLICT),
        "{stolen}"
    );
    let (status, foreign) = server
        .upload(
            &format!("/marketplace/mods/{theme_id}/versions"),
            &carol,
            "",
            "",
            &theme_archive(
                "rcord.test.theme",
                "2.0.0",
                ":root { --rcord-brand: #222; }\n",
            ),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{foreign}");
    let details = server.log_details().await;
    assert!(
        details
            .iter()
            .any(|detail| detail.contains("manifest=rcord.test.theme")
                && detail.contains("version=1.0.1")),
        "{details:?}"
    );
    server.finish().await;
}

#[tokio::test]
async fn a_plugin_stays_invisible_while_in_review_then_appears_approved_with_its_badge() {
    let server = start("review").await;
    let admin = server.admin("gerant59c").await;
    let alice = server.register("autrice59c").await;
    let bob = server.register("lecteur59c").await;
    let theme = server
        .publish(&alice, "Un thème déclaratif", &vector("theme-with-preview"))
        .await;
    let theme_id = theme["id"].snowflake().expect("theme id");
    let plugin = server
        .publish(&alice, "Une horloge isolée", &vector("plugin-structure"))
        .await;
    assert_eq!(plugin["status"], "pending_review", "{plugin}");
    assert!(plugin["version_id"].is_null());
    let plugin_id = plugin["id"].snowflake().expect("plugin id");
    let version_id = plugin["versions"][0]["id"].snowflake().expect("version id");

    let unknown = 4_242_424_242u64;
    let (unknown_status, unknown_body) = server
        .get(&format!("/marketplace/mods/{unknown}"), &bob)
        .await;
    let (status, hidden) = server
        .get(&format!("/marketplace/mods/{plugin_id}"), &bob)
        .await;
    assert_eq!((status, &hidden), (unknown_status, &unknown_body));
    assert_eq!(status, StatusCode::NOT_FOUND);
    for path in [
        format!("/marketplace/mods/{plugin_id}/download"),
        format!("/marketplace/mods/{plugin_id}/files?path=main.js"),
        format!("/marketplace/mods/{plugin_id}/ratings"),
    ] {
        let fetched = server.fetch(&path, &bob).await;
        assert_eq!(fetched.status, StatusCode::NOT_FOUND, "{path}");
    }
    let plugins = server.catalog("?kind=plugin", &bob).await;
    assert!(ids_of(&plugins["mods"]).is_empty(), "{plugins}");
    let (status, own) = server
        .get(&format!("/marketplace/mods/{plugin_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["status"], "pending_review");
    let (status, _) = server
        .post(
            &format!("/marketplace/mods/{plugin_id}/report"),
            &bob,
            json!({ "reason": "Je ne le vois pas" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, queue) = server.get("/admin/marketplace/queue", &admin).await;
    assert_eq!(status, StatusCode::OK, "{queue}");
    let entries = queue.as_array().expect("queue");
    assert_eq!(entries.len(), 1, "{queue}");
    assert_eq!(entries[0]["mod"]["id"], plugin_id.to_string());
    assert_eq!(
        entries[0]["version"]["permissions"],
        json!(["notifications:toast"])
    );
    let (status, source) = server
        .get(
            &format!("/admin/marketplace/versions/{version_id}/source"),
            &admin,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    assert!(source["manifest"]
        .as_str()
        .expect("manifest")
        .contains("\"main\":\"main.js\""));
    assert_eq!(source["files"][0]["path"], "main.js");
    assert_eq!(source["files"][0]["kind"], "code");
    assert_eq!(source["files"][0]["text"], "export default {};\n");

    let (status, approved) = server
        .post(
            &format!("/admin/marketplace/versions/{version_id}/approve"),
            &admin,
            json!({ "reason": "Code relu" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_eq!(approved["status"], "approved");
    assert_eq!(approved["verified"], true);
    let (status, again) = server
        .post(
            &format!("/admin/marketplace/versions/{version_id}/approve"),
            &admin,
            json!({}),
        )
        .await;
    assert_eq!(
        (status, code_of(&again)),
        (StatusCode::BAD_REQUEST, CONFLICT)
    );

    let plugins = server.catalog("?kind=plugin", &bob).await;
    assert_eq!(ids_of(&plugins["mods"]), [plugin_id]);
    assert_eq!(plugins["mods"][0]["verified"], true);
    assert_eq!(
        plugins["mods"][0]["permissions"],
        json!(["notifications:toast"])
    );
    let verified = server.catalog("?verified_only=true", &bob).await;
    assert_eq!(ids_of(&verified["mods"]), [plugin_id], "{verified}");
    assert!(!ids_of(&verified["mods"]).contains(&theme_id));
    let download = server
        .fetch(&format!("/marketplace/mods/{plugin_id}/download"), &bob)
        .await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(download.header_sha, Some(vector_sha("plugin-structure")));
    let code = server
        .fetch(
            &format!("/marketplace/mods/{plugin_id}/files?path=main.js"),
            &bob,
        )
        .await;
    assert_eq!(code.status, StatusCode::OK);
    assert_eq!(code.bytes, b"export default {};\n");

    let update = plugin_archive("rcord.test.plugin", "0.2.0", "export default { a: 1 };\n");
    let (status, mine) = server
        .upload(
            &format!("/marketplace/mods/{plugin_id}/versions"),
            &alice,
            "",
            "Nouvelle horloge",
            &update,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{mine}");
    assert_eq!(
        mine["version"], "0.1.0",
        "the approved version stays public"
    );
    let (_, synced) = server
        .post(
            "/marketplace/sync",
            &bob,
            json!({ "mods": [{ "id": plugin_id.to_string(), "sha256": vector_sha("plugin-structure") }] }),
        )
        .await;
    assert!(
        synced["updates"].as_array().expect("updates").is_empty(),
        "{synced}"
    );
    let pending = mine["versions"]
        .as_array()
        .expect("versions")
        .iter()
        .find(|version| version["version"] == "0.2.0")
        .expect("pending version")["id"]
        .snowflake()
        .expect("pending id");
    let unseen = server
        .fetch(
            &format!("/marketplace/mods/{plugin_id}/download?version={pending}"),
            &bob,
        )
        .await;
    assert_eq!(unseen.status, StatusCode::NOT_FOUND);
    let (status, rejected) = server
        .post(
            &format!("/admin/marketplace/versions/{pending}/reject"),
            &admin,
            json!({ "reason": "Le code charge une ressource distante" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rejected}");
    assert_eq!(rejected["status"], "approved");
    let (_, mine) = server.get("/marketplace/mine", &alice).await;
    let refused = mine[0]["versions"]
        .as_array()
        .expect("versions")
        .iter()
        .find(|version| version["version"] == "0.2.0")
        .expect("refused version")
        .clone();
    assert_eq!(refused["status"], "rejected");
    assert_eq!(
        refused["review_reason"],
        "Le code charge une ressource distante"
    );
    let details = server.log_details().await;
    assert!(details
        .iter()
        .any(|detail| detail.starts_with("approve ") && detail.contains("rcord.test.plugin")));
    assert!(details
        .iter()
        .any(|detail| detail.starts_with("reject ") && detail.contains("version=0.2.0")));
    server.finish().await;
}

#[tokio::test]
async fn attack_archives_are_refused_with_400_and_nothing_is_stored() {
    let server = start("attacks").await;
    let mut attackers = Vec::new();
    for index in 0..4 {
        attackers.push(server.register(&format!("mallory59c{index}")).await);
    }
    let mut sent = 0usize;
    let mut next = || {
        sent += 1;
        &attackers[(sent - 1) / 5]
    };
    let passwd = b"root:x:0:0:root:/root:/bin/sh\n";
    let traversal = {
        let manifest = json!({
            "format": 1, "id": "rcord.evil.slip", "name": "Glissade", "version": "1.0.0",
            "author": "x", "description": "", "class": "theme", "permissions": [],
            "files": [listed("../../etc/passwd", passwd)], "styles": []
        })
        .to_string();
        zip(&[
            ("manifest.json", manifest.as_bytes()),
            ("../../etc/passwd", passwd),
        ])
    };
    let mut cases: Vec<(String, Vec<u8>, &str)> =
        vec![("zip-slip-etc-passwd".into(), traversal, "path-invalid")];
    for (name, code) in [
        ("zip-slip-parent", "path-invalid"),
        ("zip-slip-absolute", "path-invalid"),
        ("zip-bomb-ratio", "ratio"),
        ("fake-audio-html", "audio-format"),
        ("css-javascript", "css-script"),
        ("css-import", "css-import"),
        ("css-network-url", "css-url"),
        ("manifest-not-json", "manifest-invalid"),
        ("manifest-unknown-key", "manifest-invalid"),
        ("permission-unknown", "permission-unknown"),
        ("hash-mismatch", "hash-mismatch"),
        ("file-unlisted", "file-unlisted"),
        ("name-direction-202e", "manifest-invalid"),
    ] {
        cases.push((name.into(), vector(name), code));
    }
    for (name, archive, expected) in cases {
        let (status, body) = server
            .upload("/marketplace/mods", next(), "Piège", "", &archive)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name}: {body}");
        assert_eq!(code_of(&body), ARCHIVE_REFUSED, "{name}: {body}");
        let message = body["message"].as_str().expect("message");
        let reported = message.split(':').next().unwrap_or_default();
        let actual = rcord_mods::verify_archive(&archive)
            .map(|_| "accepted")
            .unwrap_or_else(|refusal| refusal.error.code());
        assert_eq!(reported, actual, "{name}: {message}");
        assert_eq!(reported, expected, "{name}: {message}");
    }
    let (status, body) = server
        .upload(
            "/marketplace/mods",
            next(),
            "Nom \u{202e}inversé",
            "",
            &vector("theme-with-preview"),
        )
        .await;
    assert_eq!(
        (status, code_of(&body)),
        (StatusCode::BAD_REQUEST, TEXT),
        "{body}"
    );
    let (status, body) = server
        .upload(
            "/marketplace/mods",
            next(),
            "",
            "",
            &vector("theme-with-preview"),
        )
        .await;
    assert_eq!(
        (status, code_of(&body)),
        (StatusCode::BAD_REQUEST, TEXT),
        "{body}"
    );
    let (status, body) = server
        .upload("/marketplace/mods", next(), "Vide", "", &[])
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let oversized = vec![0u8; rcord_mods::ARCHIVE_MAX_BYTES + 1];
    let (status, _) = server
        .upload("/marketplace/mods", next(), "Énorme", "", &oversized)
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, body) = server
        .upload(
            "/marketplace/mods",
            &attackers[0],
            "Encore",
            "",
            &vector("theme-with-preview"),
        )
        .await;
    assert_eq!(
        (status, code_of(&body)),
        (StatusCode::TOO_MANY_REQUESTS, 40029),
        "{body}"
    );
    let page = server.catalog("", &attackers[0]).await;
    assert_eq!(page["total"], 0, "{page}");
    for attacker in &attackers {
        let (_, mine) = server.get("/marketplace/mine", attacker).await;
        assert_eq!(mine, json!([]));
    }
    assert!(
        server.stored_files().is_empty(),
        "{:?}",
        server.stored_files()
    );
    assert!(!server.root.join("etc").exists());
    server.finish().await;
}

#[tokio::test]
async fn revocation_removes_the_mod_everywhere_and_reaches_every_connected_client() {
    let server = start("revoke").await;
    let admin = server.admin("veilleur59c").await;
    let alice = server.register("createur59c").await;
    let bob = server.register("joueur59c").await;
    let carol = server.register("voisine59c").await;
    let pack = server
        .publish(&alice, "Un ping discret", &vector("soundpack-wav"))
        .await;
    let pack_id = pack["id"].snowflake().expect("pack id");
    let version_id = pack["version_id"].as_str().expect("version").to_string();
    let (status, _) = server
        .post(
            &format!("/marketplace/mods/{pack_id}/install"),
            &bob,
            json!({ "version_id": version_id }),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let pending = server
        .publish(&alice, "Une horloge", &vector("plugin-structure"))
        .await;
    let pending_id = pending["id"].snowflake().expect("plugin id");

    let mut bob_socket = server.connect(&bob).await;
    let mut carol_socket = server.connect(&carol).await;
    let mut alice_socket = server.connect(&alice).await;
    let (status, revoked) = server
        .post(
            &format!("/admin/marketplace/mods/{pack_id}/revoke"),
            &admin,
            json!({ "reason": "Le pack imite un son système" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    assert_eq!(revoked["id"], pack_id.to_string());
    for socket in [&mut bob_socket, &mut carol_socket, &mut alice_socket] {
        let event = dispatch_where(socket, "MOD_REVOKED", |data| {
            data["id"] == pack_id.to_string()
        })
        .await;
        assert_eq!(event["manifest_id"], "rcord.test.pack");
        assert_eq!(event["class"], "soundpack");
        assert_eq!(event["reason"], "Le pack imite un son système");
        assert_eq!(event["sha256"], json!([vector_sha("soundpack-wav")]));
    }

    let page = server.catalog("", &bob).await;
    assert!(!ids_of(&page["mods"]).contains(&pack_id), "{page}");
    let (status, _) = server
        .get(&format!("/marketplace/mods/{pack_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let download = server
        .fetch(&format!("/marketplace/mods/{pack_id}/download"), &bob)
        .await;
    assert_eq!(download.status, StatusCode::FORBIDDEN);
    let body: Value = serde_json::from_slice(&download.bytes).expect("refusal body");
    assert_eq!(code_of(&body), REVOKED);
    let (status, body) = server
        .post(
            &format!("/marketplace/mods/{pack_id}/install"),
            &carol,
            json!({ "version_id": version_id }),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::FORBIDDEN, REVOKED));
    let (status, synced) = server
        .post(
            "/marketplace/sync",
            &bob,
            json!({ "mods": [{ "id": pack_id.to_string(), "sha256": vector_sha("soundpack-wav") }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&synced["revoked"]), [pack_id], "{synced}");
    assert!(synced["withdrawn"]
        .as_array()
        .expect("withdrawn")
        .is_empty());
    let (_, fresh_device) = server
        .post("/marketplace/sync", &carol, json!({ "mods": [] }))
        .await;
    assert_eq!(ids_of(&fresh_device["revoked"]), [pack_id]);
    let (status, body) = server
        .delete(&format!("/marketplace/mods/{pack_id}"), &alice)
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::FORBIDDEN, REVOKED));
    let (status, body) = server
        .upload(
            &format!("/marketplace/mods/{pack_id}/versions"),
            &alice,
            "",
            "",
            &vector("soundpack-every-container"),
        )
        .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::BAD_REQUEST,
        "{body}"
    );
    let (_, mine) = server.get("/marketplace/mine", &alice).await;
    let listed = mine
        .as_array()
        .expect("mine")
        .iter()
        .find(|item| item["id"] == pack_id.to_string())
        .expect("revoked mod stays listed for its author")
        .clone();
    assert_eq!(listed["status"], "revoked");
    assert_eq!(listed["revoked_reason"], "Le pack imite un son système");

    let (status, _) = server
        .post(
            &format!("/admin/marketplace/mods/{pack_id}/revoke"),
            &admin,
            json!({ "reason": "Encore" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        quiet(&mut bob_socket, "MOD_REVOKED").await,
        "no second broadcast"
    );

    let (status, _) = server
        .post(
            &format!("/admin/marketplace/mods/{pending_id}/revoke"),
            &admin,
            json!({ "reason": "Code malveillant" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let event = dispatch_where(&mut alice_socket, "MOD_REVOKED", |data| {
        data["id"] == pending_id.to_string()
    })
    .await;
    assert_eq!(event["reason"], "Code malveillant");
    assert!(
        quiet(&mut carol_socket, "MOD_REVOKED").await,
        "a never public mod stays private"
    );
    let (_, synced) = server
        .post("/marketplace/sync", &carol, json!({ "mods": [] }))
        .await;
    assert!(!ids_of(&synced["revoked"]).contains(&pending_id));
    let (status, body) = server
        .post(
            &format!(
                "/admin/marketplace/versions/{}/approve",
                pending["versions"][0]["id"].as_str().expect("version")
            ),
            &admin,
            json!({}),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::FORBIDDEN, REVOKED));
    let bot = server
        .client
        .get(server.url("/marketplace/mods"))
        .header("Authorization", "Bot invented.token")
        .send()
        .await
        .expect("bot request");
    assert_eq!(bot.status(), StatusCode::UNAUTHORIZED);
    let details = server.log_details().await;
    assert!(details
        .iter()
        .any(|detail| detail.starts_with("revoke ") && detail.contains("broadcast=all")));
    assert!(details
        .iter()
        .any(|detail| detail.starts_with("revoke ") && detail.contains("broadcast=author")));
    server.finish().await;
}

#[tokio::test]
async fn ratings_and_reports_are_bounded_and_reach_the_administration() {
    let server = start("ratings").await;
    let admin = server.admin("moderatrice59c").await;
    let alice = server.register("musicienne59c").await;
    let bob = server.register("auditeur59c").await;
    let carol = server.register("auditrice59c").await;
    let pack = server
        .publish(&alice, "Un ping discret", &vector("soundpack-wav"))
        .await;
    let pack_id = pack["id"].snowflake().expect("pack id");
    let version_id = pack["version_id"].as_str().expect("version").to_string();
    for listener in [&bob, &carol] {
        let (status, _) = server
            .post(
                &format!("/marketplace/mods/{pack_id}/install"),
                listener,
                json!({ "version_id": version_id }),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let rating = format!("/marketplace/mods/{pack_id}/rating");
    let (_, rated) = server
        .put(
            &rating,
            &bob,
            json!({ "stars": 4, "review": "Bien\nmais court" }),
        )
        .await;
    assert_eq!(rated["rating_average"], 4.0);
    let (_, rated) = server.put(&rating, &carol, json!({ "stars": 2 })).await;
    assert_eq!(
        (
            rated["rating_average"].as_f64(),
            rated["rating_count"].as_i64()
        ),
        (Some(3.0), Some(2))
    );
    let (_, rated) = server
        .put(
            &rating,
            &bob,
            json!({ "stars": 5, "review": "Finalement parfait" }),
        )
        .await;
    assert_eq!(rated["rating_average"], 3.5);
    assert_eq!(rated["rating_count"], 2);
    let (status, reviews) = server
        .get(&format!("/marketplace/mods/{pack_id}/ratings"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let listed = reviews.as_array().expect("reviews");
    assert_eq!(listed.len(), 2, "{reviews}");
    let updated = listed
        .iter()
        .find(|review| review["user"]["username"] == "auditeur59c")
        .expect("updated review");
    assert_eq!(updated["review"], "Finalement parfait");
    assert_eq!(updated["stars"], 5);
    for (body, expected) in [
        (json!({ "stars": 0 }), StatusCode::BAD_REQUEST),
        (json!({ "stars": 6 }), StatusCode::BAD_REQUEST),
        (
            json!({ "stars": 3, "review": "a\u{2066}b" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "stars": 3, "review": "x".repeat(501) }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "stars": 3, "extra": true }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, answer) = server.put(&rating, &carol, body.clone()).await;
        assert_eq!(status, expected, "{body}: {answer}");
    }
    let (status, removed) = server.delete(&rating, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (
            removed["rating_count"].as_i64(),
            removed["rating_average"].as_f64()
        ),
        (Some(1), Some(5.0))
    );

    let report = format!("/marketplace/mods/{pack_id}/report");
    let (status, body) = server.post(&report, &bob, json!({ "reason": "  " })).await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, TEXT));
    let (status, _) = server
        .post(
            &report,
            &bob,
            json!({ "reason": "Le son ressemble à une alerte système" }),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server
        .post(&report, &bob, json!({ "reason": "Encore" }))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server
        .post(&report, &alice, json!({ "reason": "Moi-même" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, detail) = server
        .get(&format!("/marketplace/mods/{pack_id}"), &bob)
        .await;
    assert_eq!(detail["reported"], true);
    let (_, mine) = server.get("/marketplace/mine", &alice).await;
    assert_eq!(mine[0]["open_reports"], 1);
    let (status, reports) = server
        .get("/admin/marketplace/reports?status=open", &admin)
        .await;
    assert_eq!(status, StatusCode::OK, "{reports}");
    let listed = reports.as_array().expect("reports");
    assert_eq!(listed.len(), 1, "{reports}");
    assert_eq!(listed[0]["reporter"]["username"], "auditeur59c");
    assert_eq!(listed[0]["reason"], "Le son ressemble à une alerte système");
    let report_id = listed[0]["id"].as_str().expect("report id").to_string();
    let (status, _) = server
        .post(
            &format!("/admin/marketplace/reports/{report_id}/resolve"),
            &admin,
            json!({ "status": "dismissed" }),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, open) = server
        .get("/admin/marketplace/reports?status=open", &admin)
        .await;
    assert_eq!(open, json!([]));
    let (status, _) = server
        .post(
            &format!("/admin/marketplace/reports/{report_id}/resolve"),
            &admin,
            json!({ "status": "resolved" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let mut limited = false;
    for attempt in 0..12 {
        let (status, _) = server
            .post(
                &report,
                &carol,
                json!({ "reason": format!("Signalement {attempt}") }),
            )
            .await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            assert!(attempt >= 10, "limit reached after {attempt} reports");
            break;
        }
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    assert!(limited, "reports are rate limited");
    let (_, export) = server.get("/users/@me/export", &bob).await;
    assert_eq!(
        export["marketplace"]["ratings"][0]["stars"], 5,
        "{}",
        export["marketplace"]
    );
    assert_eq!(
        export["marketplace"]["installs"][0]["mod_id"],
        pack_id.to_string()
    );
    let reports = export["marketplace"]["reports"]
        .as_array()
        .expect("exported reports");
    assert_eq!(reports.len(), 1, "{}", export["marketplace"]);
    assert_eq!(reports[0]["mod_id"], pack_id.to_string());
    assert!(
        reports[0]["reason"]
            .as_str()
            .is_some_and(|reason| !reason.trim().is_empty()),
        "{}",
        reports[0]
    );
    server.finish().await;
}

#[tokio::test]
async fn approval_and_revocation_need_an_instance_admin_with_sudo() {
    let server = start("sudo").await;
    let admin = server.admin("chef59c").await;
    let alice = server.register("dev59c").await;
    let plugin = server
        .publish(&alice, "Une horloge", &vector("plugin-structure"))
        .await;
    let plugin_id = plugin["id"].as_str().expect("plugin id").to_string();
    let version_id = plugin["versions"][0]["id"]
        .as_str()
        .expect("version")
        .to_string();
    let attempts = [
        (Method::GET, "/admin/marketplace/queue".to_string(), None),
        (
            Method::GET,
            format!("/admin/marketplace/versions/{version_id}/source"),
            None,
        ),
        (
            Method::POST,
            format!("/admin/marketplace/versions/{version_id}/approve"),
            Some(json!({})),
        ),
        (
            Method::POST,
            format!("/admin/marketplace/versions/{version_id}/reject"),
            Some(json!({ "reason": "Non" })),
        ),
        (
            Method::POST,
            format!("/admin/marketplace/mods/{plugin_id}/revoke"),
            Some(json!({ "reason": "Non" })),
        ),
        (
            Method::PUT,
            format!("/admin/marketplace/mods/{plugin_id}/featured"),
            Some(json!({ "featured": true })),
        ),
    ];
    for (method, path, body) in &attempts {
        let (status, answer) = server
            .call(method.clone(), path, &alice, body.clone())
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {answer}");
        assert_ne!(code_of(&answer), SUDO_CODE, "{method} {path}");
    }
    server.drop_sudo(&admin).await;
    for (method, path, body) in &attempts {
        let (status, answer) = server
            .call(method.clone(), path, &admin, body.clone())
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {answer}");
        assert_eq!(code_of(&answer), SUDO_CODE, "{method} {path}: {answer}");
    }
    let (status, own) = server
        .get(&format!("/marketplace/mods/{plugin_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(own["status"], "pending_review", "nothing changed: {own}");
    let denied = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM admin_security_log WHERE outcome = 'denied' AND route LIKE '%/admin/marketplace/%'",
    )
    .fetch_one(&server.pool)
    .await
    .expect("denied entries");
    assert!(denied >= 4, "{denied}");
    server.finish().await;
}

#[tokio::test]
async fn instance_switches_close_the_marketplace_or_its_plugins_and_bound_publications() {
    let closed = start_with("closed", &[("RCORD_MARKETPLACE_ENABLED", "false")]).await;
    let alice = closed.register("fermee59c").await;
    let (status, state) = closed.get("/marketplace/status", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["enabled"], false);
    let (status, body) = closed.get("/marketplace/mods", &alice).await;
    assert_eq!((status, code_of(&body)), (StatusCode::FORBIDDEN, CLOSED));
    let (status, body) = closed
        .upload(
            "/marketplace/mods",
            &alice,
            "Thème",
            "",
            &vector("theme-with-preview"),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::FORBIDDEN, CLOSED));
    let (status, _) = closed
        .post("/marketplace/sync", &alice, json!({ "mods": [] }))
        .await;
    assert_eq!(status, StatusCode::OK, "revocations still reach devices");
    let (status, page) = closed.get("/marketplace/revocations", &alice).await;
    assert_eq!(status, StatusCode::OK, "every page of them too");
    assert_eq!(page["revoked"], json!([]));
    closed.finish().await;

    let scripted = start_with(
        "nojs",
        &[
            ("RCORD_MARKETPLACE_ALLOW_JS_PLUGINS", "false"),
            ("RCORD_MARKETPLACE_REQUIRE_APPROVAL", "true"),
            ("RCORD_MARKETPLACE_MAX_MODS_PER_USER", "1"),
        ],
    )
    .await;
    let bob = scripted.register("sansjs59c").await;
    let (_, state) = scripted.get("/marketplace/status", &bob).await;
    assert_eq!(state["allow_js_plugins"], false);
    assert_eq!(state["require_approval"], true);
    let (status, body) = scripted
        .upload(
            "/marketplace/mods",
            &bob,
            "Horloge",
            "",
            &vector("plugin-structure"),
        )
        .await;
    assert_eq!(
        (status, code_of(&body)),
        (StatusCode::FORBIDDEN, CLOSED),
        "{body}"
    );
    let (status, body) = scripted.get("/marketplace/mods?kind=plugin", &bob).await;
    assert_eq!((status, code_of(&body)), (StatusCode::FORBIDDEN, CLOSED));
    let theme = scripted
        .publish(&bob, "Thème en revue", &vector("theme-with-preview"))
        .await;
    assert_eq!(
        theme["status"], "pending_review",
        "approval is required: {theme}"
    );
    let (status, body) = scripted
        .upload(
            "/marketplace/mods",
            &bob,
            "Second",
            "",
            &vector("soundpack-wav"),
        )
        .await;
    assert_eq!(
        (status, code_of(&body)),
        (StatusCode::FORBIDDEN, QUOTA),
        "{body}"
    );
    assert_eq!(
        scripted.stored_files().len(),
        1,
        "{:?}",
        scripted.stored_files()
    );
    scripted.finish().await;
}

#[tokio::test]
async fn account_deletion_erases_marketplace_data_but_keeps_revocations() {
    let server = start("erase").await;
    let admin = server.admin("gardien59c").await;
    let alice = server.register("partante59c").await;
    let bob = server.register("restant59c").await;
    let theme = server
        .publish(&alice, "Un thème", &vector("theme-with-preview"))
        .await;
    let theme_id = theme["id"].snowflake().expect("theme id");
    let pack = server
        .publish(&alice, "Un pack", &vector("soundpack-wav"))
        .await;
    let pack_id = pack["id"].snowflake().expect("pack id");
    let (status, _) = server
        .post(
            &format!("/admin/marketplace/mods/{pack_id}/revoke"),
            &admin,
            json!({ "reason": "Imitation" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .post(
            &format!("/marketplace/mods/{theme_id}/install"),
            &bob,
            json!({ "version_id": theme["version_id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, export) = server.get("/users/@me/export", &alice).await;
    assert_eq!(
        export["marketplace"]["mods"].as_array().map(Vec::len),
        Some(2),
        "{}",
        export["marketplace"]
    );
    assert_eq!(server.stored_files().len(), 2);
    let (status, body) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &alice,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let page = server.catalog("", &bob).await;
    assert_eq!(page["total"], 0, "{page}");
    let (_, synced) = server
        .post(
            "/marketplace/sync",
            &bob,
            json!({ "mods": [{ "id": theme_id.to_string(), "sha256": vector_sha("theme-with-preview") }] }),
        )
        .await;
    assert_eq!(ids_of(&synced["revoked"]), [pack_id], "{synced}");
    assert_eq!(
        synced["withdrawn"].as_array().map(|items| items
            .iter()
            .filter_map(|item| item.snowflake())
            .collect::<Vec<_>>()),
        Some(vec![theme_id])
    );
    assert!(
        server.stored_files().is_empty(),
        "{:?}",
        server.stored_files()
    );
    assert!(
        rcord_db::repos::marketplace::servable_storage_paths(&server.pool)
            .await
            .expect("servable archives")
            .is_empty(),
        "the revoked pack of a deleted account keeps its hashes but is not counted as a missing archive at startup"
    );
    let left = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM marketplace_mods WHERE author_id = ? AND (summary <> '' OR description <> '')",
    )
    .bind(alice.id.as_u64() as i64)
    .fetch_one(&server.pool)
    .await
    .expect("leftovers");
    assert_eq!(left, 0);
    server.finish().await;
}

async fn install_by(server: &Server, account: &Account, published: &Value) {
    let mod_id = published["id"].as_str().expect("mod id");
    let (status, body) = server
        .post(
            &format!("/marketplace/mods/{mod_id}/install"),
            account,
            json!({ "version_id": published["version_id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}

async fn sync_one(server: &Server, account: &Account, mod_id: Snowflake, sha256: &str) -> Value {
    let (status, synced) = server
        .post(
            "/marketplace/sync",
            account,
            json!({ "mods": [{ "id": mod_id.to_string(), "sha256": sha256 }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{synced}");
    synced
}

fn plain_ids(list: &Value) -> Vec<Snowflake> {
    list.as_array()
        .map(|items| items.iter().filter_map(JsonId::snowflake).collect())
        .unwrap_or_default()
}

async fn admin_entry(server: &Server, admin: &Account, mod_id: Snowflake) -> Option<Value> {
    let (status, listed) = server.get("/admin/marketplace/mods", admin).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    listed
        .as_array()
        .expect("administration list")
        .iter()
        .find(|item| item["id"] == mod_id.to_string())
        .cloned()
}

#[tokio::test]
async fn a_public_mod_withdrawn_by_its_author_or_left_by_a_deleted_account_stays_revocable() {
    let server = start("withdrawn").await;
    let admin = server.admin("vigie59c").await;
    let alice = server.register("fuyante59c").await;
    let bob = server.register("installe59c").await;
    let dora = server.register("partie59c").await;
    let theme = server
        .publish(&alice, "Un thème trompeur", &vector("theme-with-preview"))
        .await;
    let theme_id = theme["id"].snowflake().expect("theme id");
    let theme_sha = vector_sha("theme-with-preview");
    install_by(&server, &bob, &theme).await;
    let (status, _) = server
        .post(
            &format!("/marketplace/mods/{theme_id}/report"),
            &bob,
            json!({ "reason": "Le thème cache le bouton de déconnexion" }),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, mine) = server.get("/marketplace/mine", &alice).await;
    assert_eq!(mine[0]["open_reports"], 1, "{mine}");

    let (status, body) = server
        .delete(&format!("/marketplace/mods/{theme_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert!(
        server.stored_files().is_empty(),
        "{:?}",
        server.stored_files()
    );
    let page = server.catalog("", &bob).await;
    assert!(!ids_of(&page["mods"]).contains(&theme_id), "{page}");
    for account in [&bob, &alice] {
        let (status, _) = server
            .get(&format!("/marketplace/mods/{theme_id}"), account)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let download = server
        .fetch(&format!("/marketplace/mods/{theme_id}/download"), &bob)
        .await;
    assert_eq!(download.status, StatusCode::NOT_FOUND);
    let (_, mine) = server.get("/marketplace/mine", &alice).await;
    assert_eq!(mine, json!([]), "a withdrawn mod leaves the author's list");
    let (_, export) = server.get("/users/@me/export", &alice).await;
    assert_eq!(
        export["marketplace"]["mods"][0]["status"], "withdrawn",
        "the author's export says the server keeps a withdrawn mod: {}",
        export["marketplace"]
    );
    let (status, again) = server
        .delete(&format!("/marketplace/mods/{theme_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{again}");
    let (status, again) = server
        .upload(
            "/marketplace/mods",
            &alice,
            "Le même, revenu",
            "",
            &vector("theme-with-preview"),
        )
        .await;
    assert_eq!(
        (status, code_of(&again)),
        (StatusCode::BAD_REQUEST, CONFLICT),
        "{again}"
    );
    let (status, again) = server
        .upload(
            &format!("/marketplace/mods/{theme_id}/versions"),
            &alice,
            "",
            "",
            &theme_archive(
                "rcord.test.theme",
                "9.0.0",
                ":root { --rcord-brand: #333; }\n",
            ),
        )
        .await;
    assert!(
        status == StatusCode::BAD_REQUEST || status == StatusCode::NOT_FOUND,
        "{status} {again}"
    );
    let synced = sync_one(&server, &bob, theme_id, &theme_sha).await;
    assert_eq!(plain_ids(&synced["withdrawn"]), [theme_id], "{synced}");
    assert!(ids_of(&synced["elsewhere"]).is_empty(), "{synced}");

    let kept = admin_entry(&server, &admin, theme_id)
        .await
        .expect("the administration keeps a withdrawn public mod");
    assert_eq!(kept["withdrawn"], true, "{kept}");
    assert_eq!(kept["status"], "approved", "{kept}");
    let (status, reports) = server.get("/admin/marketplace/reports", &admin).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        reports
            .as_array()
            .expect("reports")
            .iter()
            .any(|report| report["mod"]["id"] == theme_id.to_string()),
        "{reports}"
    );
    let (status, _) = server
        .put(
            &format!("/admin/marketplace/mods/{theme_id}/featured"),
            &admin,
            json!({ "featured": true }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let mut bob_socket = server.connect(&bob).await;
    let (status, revoked) = server
        .post(
            &format!("/admin/marketplace/mods/{theme_id}/revoke"),
            &admin,
            json!({ "reason": "Thème d'hameçonnage" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    let event = dispatch_where(&mut bob_socket, "MOD_REVOKED", |data| {
        data["id"] == theme_id.to_string()
    })
    .await;
    assert_eq!(event["sha256"], json!([theme_sha]));
    let synced = sync_one(&server, &bob, theme_id, &theme_sha).await;
    assert_eq!(ids_of(&synced["revoked"]), [theme_id], "{synced}");
    assert!(plain_ids(&synced["withdrawn"]).is_empty(), "{synced}");

    let pack = server
        .publish(&dora, "Un pack qui part", &vector("soundpack-wav"))
        .await;
    let pack_id = pack["id"].snowflake().expect("pack id");
    let pack_sha = vector_sha("soundpack-wav");
    install_by(&server, &bob, &pack).await;
    let (status, body) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &dora,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        server.stored_files().is_empty(),
        "{:?}",
        server.stored_files()
    );
    let page = server.catalog("", &bob).await;
    assert!(!ids_of(&page["mods"]).contains(&pack_id), "{page}");
    let orphan = admin_entry(&server, &admin, pack_id)
        .await
        .expect("the administration keeps the public mod of a deleted account");
    assert_eq!(orphan["withdrawn"], true, "{orphan}");
    assert_eq!(orphan["summary"], "", "{orphan}");
    let (status, revoked) = server
        .post(
            &format!("/admin/marketplace/mods/{pack_id}/revoke"),
            &admin,
            json!({ "reason": "Sons trompeurs" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    let event = dispatch_where(&mut bob_socket, "MOD_REVOKED", |data| {
        data["id"] == pack_id.to_string()
    })
    .await;
    assert_eq!(event["sha256"], json!([pack_sha]));
    let synced = sync_one(&server, &bob, pack_id, &pack_sha).await;
    assert!(ids_of(&synced["revoked"]).contains(&pack_id), "{synced}");
    assert!(
        rcord_db::repos::marketplace::servable_storage_paths(&server.pool)
            .await
            .expect("servable archives")
            .is_empty(),
        "a withdrawn mod has no archive left to serve"
    );
    server.finish().await;
}

async fn newer_revocations(server: &Server, author: &Account, count: i64) {
    let later = i64::try_from(rcord_server::state::AppState::now_secs()).expect("now") + 3_600;
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?3)
         INSERT INTO marketplace_mods
             (id, slug, manifest_id, author_id, name, summary, description, class,
              latest_version_id, latest_version, status, revoked_reason, revoked_at,
              created_at, updated_at)
         SELECT 9000000 + i, 'rcord.filler.' || i, 'rcord.filler.' || i, ?1, 'Rempli', '', '',
                'theme', 8000000 + i, '1.0.0', 'revoked', 'Plus récent', ?2 + i / 7, ?2, ?2
         FROM n",
    )
    .bind(author.id.as_u64() as i64)
    .bind(later)
    .bind(count)
    .execute(&server.pool)
    .await
    .expect("newer revocations");
}

async fn revoke_as(server: &Server, admin: &Account, published: &Value, reason: &str) {
    let mod_id = published["id"].snowflake().expect("mod id");
    let (status, body) = server
        .post(
            &format!("/admin/marketplace/mods/{mod_id}/revoke"),
            admin,
            json!({ "reason": reason }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

async fn revocations_page(server: &Server, account: &Account, query: &str) -> Value {
    let (status, page) = server
        .get(&format!("/marketplace/revocations{query}"), account)
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page
}

#[tokio::test]
async fn every_revocation_reaches_a_device_that_never_says_which_files_it_holds() {
    let server = start("revocation-pages").await;
    let admin = server.admin("pagesadmin59c").await;
    let alice = server.register("pagesauteur59c").await;
    let bob = server.register("pagesfichier59c").await;
    let carol = server.register("pagesrecente59c").await;
    let pack = server
        .publish(&alice, "Un vieux pack", &vector("soundpack-wav"))
        .await;
    let pack_id = pack["id"].snowflake().expect("pack id");
    revoke_as(&server, &admin, &pack, "Ancienne révocation").await;
    newer_revocations(&server, &alice, 620).await;

    let (status, synced) = server
        .post("/marketplace/sync", &bob, json!({ "mods": [] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{synced}");
    assert_eq!(ids_of(&synced["revoked"]).len(), 500);
    assert!(
        !ids_of(&synced["revoked"]).contains(&pack_id),
        "the old revocation is out of the list"
    );
    let head = synced["revocations_head"]
        .as_str()
        .expect("head")
        .to_string();

    let mut walked: Vec<Snowflake> = Vec::new();
    let mut hashes = Vec::new();
    let mut cursor: Option<String> = None;
    let mut pages = 0;
    loop {
        let query = cursor
            .as_ref()
            .map_or(String::new(), |after| format!("?after={after}"));
        let page = revocations_page(&server, &bob, &query).await;
        let ids = ids_of(&page["revoked"]);
        assert!(!ids.is_empty() && ids.len() <= 100, "{} listed", ids.len());
        for entry in page["revoked"].as_array().expect("entries") {
            hashes.extend(entry["sha256"].as_array().expect("hashes").iter().cloned());
        }
        walked.extend(ids);
        cursor = Some(page["cursor"].as_str().expect("cursor").to_string());
        pages += 1;
        if page["more"] == false {
            break;
        }
        assert!(pages < 20, "the walk ends");
    }
    assert_eq!(pages, 7);
    assert_eq!(walked.len(), 621);
    assert_eq!(walked[0], pack_id, "oldest first");
    let mut unique = walked.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), walked.len(), "nothing is given twice");
    assert!(hashes.contains(&json!(vector_sha("soundpack-wav"))));
    assert_eq!(cursor.as_deref(), Some(head.as_str()));
    let greedy = revocations_page(&server, &bob, "?limit=4000000").await;
    assert_eq!(ids_of(&greedy["revoked"]), walked[..100]);
    assert_eq!(greedy["more"], true);

    let done = revocations_page(&server, &bob, &format!("?after={head}")).await;
    assert_eq!(
        done,
        json!({ "revoked": [], "cursor": head, "more": false })
    );

    let theme = server
        .publish(
            &carol,
            "Un thème récent",
            &theme_archive("rcord.recent", "1.0.0", ":root{--x:1}"),
        )
        .await;
    revoke_as(&server, &admin, &theme, "Nouvelle révocation").await;
    let next = revocations_page(&server, &bob, &format!("?after={head}")).await;
    assert_eq!(
        ids_of(&next["revoked"]),
        [theme["id"].snowflake().expect("theme id")],
        "a revocation made after entries dated in the future still comes last"
    );
    assert_eq!(next["more"], false);
    let (_, synced) = server
        .post("/marketplace/sync", &bob, json!({ "mods": [] }))
        .await;
    assert_eq!(synced["revocations_head"], next["cursor"]);
    server.finish().await;
}

#[tokio::test]
async fn the_revocation_pages_are_bounded_private_and_restart_after_an_older_backup() {
    let server = start("revocation-bounds").await;
    let admin = server.admin("bornesadmin59c").await;
    let alice = server.register("bornesauteur59c").await;
    let bob = server.register("bornesfichier59c").await;
    let refused = server
        .client
        .get(server.url("/marketplace/revocations"))
        .send()
        .await
        .expect("request");
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        revocations_page(&server, &bob, "").await,
        json!({ "revoked": [], "cursor": null, "more": false })
    );
    let (_, synced) = server
        .post("/marketplace/sync", &bob, json!({ "mods": [] }))
        .await;
    assert!(synced.get("revocations_head").is_none(), "{synced}");

    let first = server
        .publish(
            &alice,
            "Premier",
            &theme_archive("rcord.premier", "1.0.0", ":root{--x:1}"),
        )
        .await;
    let second = server
        .publish(
            &alice,
            "Second",
            &theme_archive("rcord.second", "1.0.0", ":root{--x:2}"),
        )
        .await;
    let hidden = server
        .publish(
            &alice,
            "Jamais relu",
            &plugin_archive("rcord.cache", "1.0.0", "rcord.ready(() => 1);"),
        )
        .await;
    for published in [&first, &second, &hidden] {
        revoke_as(&server, &admin, published, "Motif").await;
    }
    let all = revocations_page(&server, &bob, "").await;
    assert_eq!(
        ids_of(&all["revoked"]),
        [&first, &second].map(|item| item["id"].snowflake().expect("id"))
    );
    assert!(
        !all.to_string().contains("rcord.cache"),
        "a mod that was never public stays unknown to the others"
    );
    let own = revocations_page(&server, &alice, "").await;
    assert_eq!(ids_of(&own["revoked"]).len(), 3);
    let hidden_cursor = own["cursor"].as_str().expect("cursor");
    assert_eq!(
        revocations_page(&server, &bob, &format!("?after={hidden_cursor}")).await,
        all,
        "a position the account cannot see answers like an unknown one"
    );

    for (query, expected) in [("?limit=0", 1), ("?limit=1", 1), ("?limit=4000000", 2)] {
        let page = revocations_page(&server, &bob, query).await;
        assert_eq!(ids_of(&page["revoked"]).len(), expected, "{query}");
        assert_eq!(page["more"], expected == 1, "{query}");
    }
    for bad in [
        "after=abc",
        "after=",
        "after=-5",
        "after=5-",
        "after=%2B1-2",
        "after=1-2-3",
        "after=1-99999999999999999999999",
        "after=99999999999999999999-1",
        "after=11111111111111111111111111111111111111111-1",
        "limit=-1",
        "files=abc",
    ] {
        let (status, body) = server
            .get(&format!("/marketplace/revocations?{bad}"), &bob)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}: {body}");
    }

    let cursor = all["cursor"].as_str().expect("cursor").to_string();
    sqlx::query("UPDATE marketplace_mods SET revoked_at = revoked_at - 100000 WHERE id = ?")
        .bind(second["id"].snowflake().expect("id").as_u64() as i64)
        .execute(&server.pool)
        .await
        .expect("older backup");
    let replayed = revocations_page(&server, &bob, &format!("?after={cursor}")).await;
    assert_eq!(
        ids_of(&replayed["revoked"]).len(),
        2,
        "a position that no longer exists restarts the walk"
    );

    let mut accepted = 0;
    let refusal = loop {
        let response = server
            .client
            .get(server.url("/marketplace/revocations"))
            .header("Authorization", format!("Bearer {}", bob.token))
            .send()
            .await
            .expect("request");
        if response.status() == StatusCode::OK {
            accepted += 1;
        } else if response.headers().contains_key(RETRY_AFTER) {
            tokio::time::sleep(Duration::from_millis(500)).await;
        } else {
            break response.status();
        }
        assert!(accepted <= 120, "{accepted} accepted");
    };
    assert_eq!(refusal, StatusCode::TOO_MANY_REQUESTS);
    assert!(accepted > 90, "{accepted} accepted");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let (status, _) = server
        .post("/marketplace/sync", &bob, json!({ "mods": [] }))
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the check at startup keeps its own bucket"
    );
    assert_eq!(
        ids_of(&revocations_page(&server, &alice, "").await["revoked"]).len(),
        3,
        "the bucket is per account"
    );
    server.finish().await;
}

#[tokio::test]
async fn a_revocation_older_than_the_listed_ones_still_reaches_the_device_that_holds_the_mod() {
    let server = start("old-revocation").await;
    let admin = server.admin("archiviste59c").await;
    let alice = server.register("ancienne59c").await;
    let bob = server.register("fidele59c").await;
    let pack = server
        .publish(&alice, "Un vieux pack", &vector("soundpack-wav"))
        .await;
    let pack_id = pack["id"].snowflake().expect("pack id");
    install_by(&server, &bob, &pack).await;
    let (status, _) = server
        .post(
            &format!("/admin/marketplace/mods/{pack_id}/revoke"),
            &admin,
            json!({ "reason": "Ancienne révocation" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    newer_revocations(&server, &alice, 500).await;
    let synced = sync_one(&server, &bob, pack_id, &vector_sha("soundpack-wav")).await;
    let revoked = ids_of(&synced["revoked"]);
    assert!(revoked.contains(&pack_id), "{} listed", revoked.len());
    assert!(
        plain_ids(&synced["withdrawn"]).is_empty(),
        "{}",
        synced["withdrawn"]
    );
    let entry = synced["revoked"]
        .as_array()
        .expect("revoked")
        .iter()
        .find(|item| item["id"] == pack_id.to_string())
        .expect("old revocation")
        .clone();
    assert_eq!(entry["sha256"], json!([vector_sha("soundpack-wav")]));
    assert_eq!(entry["reason"], "Ancienne révocation");
    server.finish().await;
}
