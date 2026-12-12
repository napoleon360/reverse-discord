use futures_util::{SinkExt, StreamExt};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::header::{HeaderMap, CONTENT_TYPE, RANGE};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const THUMBS_UP: &str = "👍";
const PARTY: &str = "🎉";
const BOUNDARY: &str = "rcord-test-boundary-7f3a9c";
const SECRET: &[u8] = b"SECRET-GPS-POSITION";
const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;
const UNKNOWN_ID: Snowflake = Snowflake::from_u64(424_242);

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
    files: PathBuf,
}

struct Account {
    token: String,
    id: Snowflake,
}

struct Download {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Download {
    fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }
}

async fn spawn_server() -> TestServer {
    let worker = crate::common::next_worker();
    let files = std::env::temp_dir().join(format!(
        "rcord-e2e-messaging-{}-{worker}",
        std::process::id()
    ));
    let config = Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: files.clone(),
        data_dir: files.clone(),
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 16,
        voice_token_secret: String::new(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: rcord_server::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: rcord_server::config::DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    };
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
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
        files,
    }
}

fn percent_encoded(raw: &str) -> String {
    raw.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

fn multipart(fields: &[(&str, String)], file: Option<(&str, &str, &[u8])>) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        let part = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        );
        body.extend_from_slice(part.as_bytes());
    }
    if let Some((filename, content_type, bytes)) = file {
        let head = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        );
        body.extend_from_slice(head.as_bytes());
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn gradient(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        Rgb([(x % 256) as u8, (y % 256) as u8, 128])
    }))
}

fn encoded(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, format)
        .expect("encoded image");
    cursor.into_inner()
}

fn jpeg_with_exif(width: u32, height: u32) -> Vec<u8> {
    let plain = encoded(&gradient(width, height), ImageFormat::Jpeg);
    let mut payload = b"Exif\0\0II*\0".to_vec();
    payload.extend_from_slice(&8u32.to_le_bytes());
    payload.extend_from_slice(&1u16.to_le_bytes());
    payload.extend_from_slice(&0x0112u16.to_le_bytes());
    payload.extend_from_slice(&3u16.to_le_bytes());
    payload.extend_from_slice(&1u32.to_le_bytes());
    payload.extend_from_slice(&6u16.to_le_bytes());
    payload.extend_from_slice(&0u16.to_le_bytes());
    payload.extend_from_slice(&0u32.to_le_bytes());
    payload.extend_from_slice(SECRET);
    let mut tagged = plain[..2].to_vec();
    tagged.extend_from_slice(&[0xFF, 0xE1]);
    tagged.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    tagged.extend_from_slice(&payload);
    tagged.extend_from_slice(&plain[2..]);
    tagged
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn decoded(bytes: &[u8]) -> DynamicImage {
    image::load_from_memory(bytes).expect("decodable image")
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "correct horse battery" }))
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

    async fn post_empty(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, None).await
    }

    async fn put(&self, path: &str, account: &Account, body: Option<Value>) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, body).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn send_form(&self, account: &Account, body: Vec<u8>) -> (StatusCode, Value) {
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
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn upload(
        &self,
        account: &Account,
        target: (&str, Snowflake),
        file: (&str, &str, &[u8]),
    ) -> (StatusCode, Value) {
        let fields = [(target.0, target.1.to_string())];
        self.send_form(account, multipart(&fields, Some(file)))
            .await
    }

    async fn stored(
        &self,
        account: &Account,
        target: (&str, Snowflake),
        file: (&str, &str, &[u8]),
    ) -> Value {
        let (status, attachment) = self.upload(account, target, file).await;
        assert_eq!(status, StatusCode::OK, "upload {}: {attachment}", file.0);
        attachment
    }

    async fn fetch(&self, relative: &str, range: Option<&str>) -> Download {
        let mut request = self.client.get(format!("{}{relative}", self.http));
        if let Some(range) = range {
            request = request.header(RANGE, range);
        }
        let response = request.send().await.expect("download request");
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.bytes().await.expect("download body").to_vec();
        Download {
            status,
            headers,
            body,
        }
    }

    async fn fetch_link(&self, attachment: &Value, field: &str) -> Download {
        let link = attachment[field].as_str().expect("signed link");
        self.fetch(link, None).await
    }

    async fn create_guild(&self, owner: &Account, name: &str, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK);
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK);
        let code = invite["code"].as_str().expect("invite code");
        for guest in guests {
            let (status, _) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK);
        }
        guild_id
    }

    async fn channel_of_kind(
        &self,
        account: &Account,
        guild_id: Snowflake,
        kind: &str,
    ) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK);
        channels
            .as_array()
            .expect("channel list")
            .iter()
            .find(|channel| channel["kind"] == kind)
            .and_then(|channel| channel["id"].snowflake())
            .expect("channel of the requested kind")
    }

    async fn create_text_channel(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
    ) -> Snowflake {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": "text", "parent_id": null }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        channel["id"].snowflake().expect("channel id")
    }

    async fn overwrite(
        &self,
        owner: &Account,
        channel_id: Snowflake,
        target: (&str, Snowflake),
        allow: Permissions,
        deny: Permissions,
    ) {
        let (status, body) = self
            .put(
                &format!("/channels/{channel_id}/overwrites/{}", target.1),
                owner,
                Some(json!({
                    "target_kind": target.0,
                    "allow": allow.bits(),
                    "deny": deny.bits()
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "overwrite: {body}");
    }

    async fn say(&self, author: &Account, channel_id: Snowflake, body: Value) -> Value {
        let (status, message) = self
            .post(&format!("/channels/{channel_id}/messages"), author, body)
            .await;
        assert_eq!(status, StatusCode::OK, "send: {message}");
        message
    }

    async fn whisper(&self, author: &Account, dm_id: Snowflake, body: Value) -> Value {
        let (status, message) = self
            .post(&format!("/dms/{dm_id}/messages"), author, body)
            .await;
        assert_eq!(status, StatusCode::OK, "direct send: {message}");
        message
    }

    async fn befriend(&self, requester: &Account, target: &Account) {
        let (status, _) = self
            .post("/friends", requester, json!({ "user_id": target.id }))
            .await;
        assert_eq!(status, StatusCode::OK);
        let (status, accepted) = self
            .put(&format!("/friends/{}", requester.id), target, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(accepted["kind"], "friend");
    }

    async fn open_dm(&self, owner: &Account, recipients: &[&Account]) -> Snowflake {
        let ids: Vec<Snowflake> = recipients.iter().map(|account| account.id).collect();
        let (status, channel) = self
            .post("/dms", owner, json!({ "recipient_ids": ids }))
            .await;
        assert_eq!(status, StatusCode::OK, "open dm: {channel}");
        channel["id"].snowflake().expect("dm id")
    }

    async fn read_state(&self, account: &Account, channel_id: Snowflake) -> Option<Value> {
        let (status, states) = self.get("/read-states", account).await;
        assert_eq!(status, StatusCode::OK);
        states
            .as_array()
            .expect("read states")
            .iter()
            .find(|state| state["channel_id"].snowflake() == Some(channel_id))
            .cloned()
    }

    async fn mention_count(&self, account: &Account, channel_id: Snowflake) -> u64 {
        self.read_state(account, channel_id)
            .await
            .expect("visible channel")["mention_count"]
            .as_u64()
            .expect("mention count")
    }

    fn stored_files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.files)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.files);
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
    let hello = next_frame(&mut socket).await;
    assert_eq!(hello["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    let ready = next_dispatch(&mut socket, "READY").await;
    (socket, ready)
}

fn ids_of(list: &Value, pointer: &str) -> Vec<Snowflake> {
    list.as_array()
        .expect("json array")
        .iter()
        .filter_map(|entry| entry.pointer(pointer).and_then(JsonId::snowflake))
        .collect()
}

fn entry_for(states: &Value, channel_id: Snowflake) -> Option<&Value> {
    states
        .as_array()?
        .iter()
        .find(|state| state["channel_id"].snowflake() == Some(channel_id))
}

#[tokio::test]
async fn uploads_are_verified_reencoded_and_served_through_signed_links() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Atelier", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let in_general = ("channel_id", general);

    let photo = server
        .stored(
            &alice,
            in_general,
            (
                "../../photo de vacances.jpg",
                "text/html",
                &jpeg_with_exif(40, 20),
            ),
        )
        .await;
    let photo_id = photo["id"].snowflake().expect("attachment id");
    assert_eq!(photo["filename"], "photo de vacances.jpg");
    assert_eq!(photo["content_type"], "image/jpeg");
    assert_eq!(photo["message_id"], Value::Null);
    assert_eq!(photo["width"], 20);
    assert_eq!(photo["height"], 40);
    let link = photo["url"].as_str().expect("signed link").to_string();
    assert!(link.starts_with(&format!("/api/v1/attachments/{photo_id}/download?exp=")));
    assert!(photo["thumb_url"]
        .as_str()
        .expect("thumbnail link")
        .contains("thumb=1"));

    let original = server.fetch_link(&photo, "url").await;
    assert_eq!(original.status, StatusCode::OK);
    assert_eq!(original.header("content-type"), "image/jpeg");
    assert_eq!(original.header("x-content-type-options"), "nosniff");
    assert!(original
        .header("content-disposition")
        .starts_with("inline;"));
    assert!(original
        .header("content-security-policy")
        .contains("default-src 'none'"));
    assert!(original
        .header("cache-control")
        .starts_with("private, max-age="));
    assert!(!contains(&original.body, SECRET));
    assert!(!contains(&original.body, b"Exif"));
    assert_eq!(
        photo["size_bytes"].as_u64(),
        Some(original.body.len() as u64)
    );
    let rewritten = decoded(&original.body);
    assert_eq!((rewritten.width(), rewritten.height()), (20, 40));

    let thumbnail = server.fetch_link(&photo, "thumb_url").await;
    assert_eq!(thumbnail.status, StatusCode::OK);
    assert_eq!(thumbnail.header("content-type"), "image/jpeg");
    assert!(thumbnail
        .header("content-disposition")
        .starts_with("inline;"));
    assert!(!contains(&thumbnail.body, SECRET));
    let small = decoded(&thumbnail.body);
    assert_eq!((small.width(), small.height()), (20, 40));

    let partial = server.fetch(&link, Some("bytes=0-9")).await;
    assert_eq!(partial.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(partial.body, &original.body[..10]);
    assert!(partial.header("content-range").starts_with("bytes 0-9/"));
    assert_eq!(partial.header("content-type"), "image/jpeg");

    let flipped = if link.ends_with('0') {
        format!("{}1", &link[..link.len() - 1])
    } else {
        format!("{}0", &link[..link.len() - 1])
    };
    assert_eq!(
        server.fetch(&flipped, None).await.status,
        StatusCode::FORBIDDEN
    );
    let signature = link.rsplit("sig=").next().expect("signature").to_string();
    let base = format!("/api/v1/attachments/{photo_id}/download");
    for forged in [
        format!("{base}?exp=1&sig={signature}"),
        format!("{base}?exp=99999999999&sig={signature}"),
        format!("{link}&thumb=1"),
        format!(
            "/api/v1/attachments/{UNKNOWN_ID}/download?{}",
            link.split('?').nth(1).expect("query")
        ),
    ] {
        assert_eq!(
            server.fetch(&forged, None).await.status,
            StatusCode::FORBIDDEN,
            "{forged}"
        );
    }
    assert_eq!(
        server.fetch(&base, None).await.status,
        StatusCode::BAD_REQUEST
    );

    let translucent = DynamicImage::ImageRgba8(RgbaImage::from_fn(900, 300, |x, _| {
        Rgba([10, 120, 200, (x % 256) as u8])
    }));
    let logo = server
        .stored(
            &alice,
            in_general,
            (
                "logo.png",
                "image/png",
                &encoded(&translucent, ImageFormat::Png),
            ),
        )
        .await;
    assert_eq!(logo["content_type"], "image/png");
    assert_eq!(logo["width"], 900);
    let logo_thumb = server.fetch_link(&logo, "thumb_url").await;
    assert_eq!(logo_thumb.header("content-type"), "image/png");
    let reduced = decoded(&logo_thumb.body);
    assert_eq!((reduced.width(), reduced.height()), (400, 133));

    let page = server
        .stored(
            &alice,
            in_general,
            ("page.html", "image/png", b"<script>alert(1)</script>"),
        )
        .await;
    let page_id = page["id"].snowflake().expect("attachment id");
    assert_eq!(page["content_type"], "text/plain; charset=utf-8");
    assert_eq!(page["thumb_url"], Value::Null);
    assert_eq!(page["width"], Value::Null);
    let served = server.fetch_link(&page, "url").await;
    assert_eq!(served.status, StatusCode::OK);
    assert_eq!(served.header("content-type"), "text/plain; charset=utf-8");
    assert!(served
        .header("content-disposition")
        .starts_with("attachment;"));
    assert_eq!(served.header("x-content-type-options"), "nosniff");
    assert_eq!(served.body, b"<script>alert(1)</script>");
    let thumbless = format!("{}&thumb=1", page["url"].as_str().expect("link"));
    assert_eq!(
        server.fetch(&thumbless, None).await.status,
        StatusCode::FORBIDDEN
    );

    let mut broken = b"\x89PNG\r\n\x1a\n".to_vec();
    broken.extend_from_slice(&[0u8; 64]);
    let (status, _) = server
        .upload(&alice, in_general, ("faux.png", "image/png", &broken))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .upload(&alice, in_general, ("vide.txt", "text/plain", b""))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let oversized = vec![b'a'; MAX_FILE_BYTES + 1];
    let (status, _) = server
        .upload(&alice, in_general, ("gros.txt", "text/plain", &oversized))
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, _) = server
        .send_form(&alice, multipart(&[], Some(("a.txt", "text/plain", b"a"))))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let both = [
        ("channel_id", general.to_string()),
        ("dm_id", general.to_string()),
    ];
    let (status, _) = server
        .send_form(
            &alice,
            multipart(&both, Some(("a.txt", "text/plain", b"a"))),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .send_form(
            &alice,
            multipart(&[("channel_id", general.to_string())], None),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .upload(&carol, in_general, ("a.txt", "text/plain", b"a"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(server
        .stored_files()
        .iter()
        .all(|name| !name.ends_with("_upload")));

    let direct = format!("/attachments/{photo_id}");
    let own = server
        .client
        .get(server.url(&direct))
        .bearer_auth(&alice.token)
        .send()
        .await
        .expect("authenticated download");
    assert_eq!(own.status(), StatusCode::OK);
    assert_eq!(
        own.headers()
            .get("cache-control")
            .and_then(|value| value.to_str().ok()),
        Some("private, no-store")
    );
    assert_eq!(server.get(&direct, &bob).await.0, StatusCode::NOT_FOUND);

    let (mut bob_socket, _) = connect_as(&server, &bob).await;
    let (status, _) = server
        .post(
            &format!("/channels/{general}/messages"),
            &bob,
            json!({ "content": "à moi", "attachment_ids": [photo_id] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let sent = server
        .say(
            &alice,
            general,
            json!({ "content": "", "attachment_ids": [photo_id, page_id, photo_id] }),
        )
        .await;
    let message_id = sent["id"].snowflake().expect("message id");
    assert_eq!(sent["content"], "");
    assert_eq!(ids_of(&sent["attachments"], "/id"), [photo_id, page_id]);
    assert_eq!(
        ids_of(&sent["attachments"], "/message_id"),
        [message_id, message_id]
    );
    let announced = next_dispatch(&mut bob_socket, "MESSAGE_CREATE").await;
    assert_eq!(announced["id"].snowflake(), Some(message_id));
    assert_eq!(
        ids_of(&announced["attachments"], "/id"),
        [photo_id, page_id]
    );
    let from_event = server.fetch_link(&announced["attachments"][0], "url").await;
    assert_eq!(from_event.status, StatusCode::OK);
    assert_eq!(from_event.body, original.body);

    for refused in [
        json!({ "content": "encore", "attachment_ids": [photo_id] }),
        json!({ "content": "inconnu", "attachment_ids": [UNKNOWN_ID] }),
        json!({ "content": "" }),
        json!({ "content": "trop", "attachment_ids": (1..=11).collect::<Vec<u64>>() }),
    ] {
        let (status, _) = server
            .post(&format!("/channels/{general}/messages"), &alice, refused)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    assert_eq!(server.get(&direct, &bob).await.0, StatusCode::OK);

    let (status, history) = server
        .get(&format!("/channels/{general}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids_of(&history[0]["attachments"], "/id"),
        [photo_id, page_id]
    );
    let listing = format!("/channels/{general}/messages/{message_id}/attachments");
    let (status, listed) = server.get(&listing, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&listed, "/id"), [photo_id, page_id]);
    assert_eq!(server.get(&listing, &carol).await.0, StatusCode::NOT_FOUND);

    let everyone = ("role", guild_id);
    server
        .overwrite(
            &alice,
            general,
            everyone,
            Permissions::empty(),
            Permissions::ATTACH_FILES,
        )
        .await;
    let (status, _) = server
        .upload(&bob, in_general, ("a.txt", "text/plain", b"a"))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    server
        .overwrite(
            &alice,
            general,
            everyone,
            Permissions::empty(),
            Permissions::VIEW_CHANNEL,
        )
        .await;
    assert_eq!(server.get(&listing, &bob).await.0, StatusCode::FORBIDDEN);
    assert_eq!(server.get(&direct, &bob).await.0, StatusCode::FORBIDDEN);

    let pending = server
        .stored(
            &alice,
            in_general,
            ("notes.txt", "text/plain", b"brouillon"),
        )
        .await;
    let pending_id = pending["id"].snowflake().expect("attachment id");
    assert!(server.stored_files().contains(&pending_id.to_string()));
    let cancel = format!("/uploads/{pending_id}");
    assert_eq!(server.delete(&cancel, &bob).await.0, StatusCode::NOT_FOUND);
    assert_eq!(server.delete(&cancel, &alice).await.0, StatusCode::OK);
    assert_eq!(
        server.delete(&cancel, &alice).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        server.fetch_link(&pending, "url").await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        server
            .delete(&format!("/uploads/{photo_id}"), &alice)
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let (status, _) = server
        .delete(
            &format!("/channels/{general}/messages/{message_id}"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        server.fetch(&link, None).await.status,
        StatusCode::NOT_FOUND
    );
    let logo_id = logo["id"].snowflake().expect("attachment id");
    let kept: Vec<String> = [logo_id.to_string(), format!("{logo_id}_tp")].into();
    assert_eq!(server.stored_files(), kept);
    server.cleanup();
}

#[tokio::test]
async fn pending_uploads_are_capped_per_user() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let guild_id = server.create_guild(&alice, "Quota", &[]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let target = ("channel_id", general);
    let mut first = None;
    for index in 0..20 {
        let stored = server
            .stored(&alice, target, ("note.txt", "text/plain", b"note"))
            .await;
        if index == 0 {
            first = stored["id"].snowflake();
        }
    }
    let (status, _) = server
        .upload(&alice, target, ("note.txt", "text/plain", b"note"))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(server.stored_files().len(), 20);
    let first = first.expect("first upload");
    assert_eq!(
        server.delete(&format!("/uploads/{first}"), &alice).await.0,
        StatusCode::OK
    );
    server
        .stored(&alice, target, ("note.txt", "text/plain", b"note"))
        .await;
    server.cleanup();
}

#[tokio::test]
async fn mentions_are_resolved_by_the_server_and_counted_per_reader() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server
        .create_guild(&alice, "Mentions", &[&bob, &carol, &dave])
        .await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let (status, role) = server
        .post(
            &format!("/guilds/{guild_id}/roles"),
            &alice,
            json!({ "name": "Modération", "permissions": 0, "position": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let role_id = role["id"].snowflake().expect("role id");
    let (status, _) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{role_id}", carol.id),
            &alice,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (mut bob_socket, ready) = connect_as(&server, &bob).await;
    let initial = entry_for(&ready["read_states"], general).expect("initial read state");
    assert_eq!(initial["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(initial["last_message_id"], Value::Null);
    assert_eq!(initial["mention_count"], 0);

    let first = server
        .say(
            &alice,
            general,
            json!({ "content": "salut @bob et @modération, pas @inconnu `@carol`" }),
        )
        .await;
    let first_id = first["id"].snowflake().expect("message id");
    let canonical = format!(
        "salut <@{}> et <@&{role_id}>, pas @inconnu `@carol`",
        bob.id
    );
    assert_eq!(first["content"], canonical.as_str());
    assert_eq!(ids_of(&first["mentions"], "/id"), [bob.id]);
    assert_eq!(first["mentions"][0]["username"], "bob");
    assert_eq!(ids_of(&first["mention_roles"], ""), [role_id]);
    assert_eq!(first["mention_everyone"], false);
    let announced = next_dispatch(&mut bob_socket, "MESSAGE_CREATE").await;
    assert_eq!(announced["content"], canonical.as_str());
    assert_eq!(announced["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(ids_of(&announced["mentions"], "/id"), [bob.id]);
    assert_eq!(ids_of(&announced["mention_roles"], ""), [role_id]);

    assert_eq!(server.mention_count(&bob, general).await, 1);
    assert_eq!(server.mention_count(&carol, general).await, 1);
    assert_eq!(server.mention_count(&dave, general).await, 0);
    assert_eq!(server.mention_count(&alice, general).await, 0);
    let unread = server
        .read_state(&dave, general)
        .await
        .expect("visible channel");
    assert_eq!(unread["last_message_id"].snowflake(), Some(first_id));
    assert_eq!(unread["last_read_message_id"], Value::Null);
    let author = server
        .read_state(&alice, general)
        .await
        .expect("visible channel");
    assert_eq!(author["last_read_message_id"].snowflake(), Some(first_id));

    let refused = server
        .say(&dave, general, json!({ "content": "@everyone debout" }))
        .await;
    assert_eq!(refused["mention_everyone"], false);
    assert_eq!(refused["content"], "@everyone debout");
    assert_eq!(server.mention_count(&bob, general).await, 1);
    assert_eq!(server.mention_count(&carol, general).await, 1);

    let everyone = server
        .say(&alice, general, json!({ "content": "@everyone réunion" }))
        .await;
    assert_eq!(everyone["mention_everyone"], true);
    let announced = next_dispatch(&mut bob_socket, "MESSAGE_CREATE").await;
    assert_eq!(announced["content"], "@everyone debout");
    let announced = next_dispatch(&mut bob_socket, "MESSAGE_CREATE").await;
    assert_eq!(announced["mention_everyone"], true);
    assert_eq!(server.mention_count(&bob, general).await, 2);
    assert_eq!(server.mention_count(&carol, general).await, 2);
    assert_eq!(server.mention_count(&dave, general).await, 1);

    let here = server
        .say(&alice, general, json!({ "content": "@here un instant" }))
        .await;
    assert_eq!(here["mention_everyone"], true);
    assert_eq!(server.mention_count(&bob, general).await, 3);
    assert_eq!(server.mention_count(&carol, general).await, 2);
    assert_eq!(server.mention_count(&dave, general).await, 1);

    let staff = server.create_text_channel(&alice, guild_id, "staff").await;
    server
        .overwrite(
            &alice,
            staff,
            ("role", guild_id),
            Permissions::empty(),
            Permissions::VIEW_CHANNEL,
        )
        .await;
    server
        .overwrite(
            &alice,
            staff,
            ("member", bob.id),
            Permissions::VIEW_CHANNEL,
            Permissions::empty(),
        )
        .await;
    let hidden = server
        .say(&alice, staff, json!({ "content": "@dave et @bob" }))
        .await;
    assert_eq!(ids_of(&hidden["mentions"], "/id"), [dave.id, bob.id]);
    assert_eq!(server.mention_count(&bob, staff).await, 1);
    assert!(server.read_state(&dave, staff).await.is_none());
    assert!(server.read_state(&carol, staff).await.is_none());
    assert_eq!(server.mention_count(&dave, general).await, 1);

    let (status, edited) = server
        .patch(
            &format!("/channels/{general}/messages/{first_id}"),
            &alice,
            json!({ "content": "finalement @carol" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(edited["id"].snowflake(), Some(first_id));
    assert_eq!(edited["edited"], true);
    assert_eq!(
        edited["content"],
        format!("finalement <@{}>", carol.id).as_str()
    );
    assert_eq!(ids_of(&edited["mentions"], "/id"), [carol.id]);
    assert_eq!(edited["mention_roles"], json!([]));
    let updated = next_dispatch(&mut bob_socket, "MESSAGE_UPDATE").await;
    assert_eq!(updated["id"].snowflake(), Some(first_id));
    assert_eq!(ids_of(&updated["mentions"], "/id"), [carol.id]);
    assert_eq!(updated["mention_roles"], json!([]));
    assert_eq!(server.mention_count(&carol, general).await, 2);
    assert_eq!(server.mention_count(&bob, general).await, 3);
    let (status, history) = server
        .get(&format!("/channels/{general}/messages"), &dave)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&history[0]["mentions"], "/id"), [carol.id]);

    server
        .overwrite(
            &alice,
            general,
            ("member", dave.id),
            Permissions::MENTION_EVERYONE,
            Permissions::empty(),
        )
        .await;
    let allowed = server
        .say(&dave, general, json!({ "content": "@everyone enfin" }))
        .await;
    assert_eq!(allowed["mention_everyone"], true);
    assert_eq!(server.mention_count(&carol, general).await, 3);
    let token = server
        .say(
            &alice,
            general,
            json!({ "content": format!("<@{}> <@{UNKNOWN_ID}> <@&{guild_id}>", bob.id) }),
        )
        .await;
    assert_eq!(ids_of(&token["mentions"], "/id"), [bob.id]);
    assert_eq!(token["mention_everyone"], true);

    let last = server
        .say(&alice, general, json!({ "content": "à supprimer @carol" }))
        .await;
    let before = server.mention_count(&carol, general).await;
    let (status, _) = server
        .delete(
            &format!(
                "/channels/{general}/messages/{}",
                last["id"].snowflake().expect("message id")
            ),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(server.mention_count(&carol, general).await, before - 1);
    server.cleanup();
}

#[tokio::test]
async fn typing_indicators_reach_only_those_who_can_see_the_conversation() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server.create_guild(&alice, "Frappe", &[&bob, &carol]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let staff = server.create_text_channel(&alice, guild_id, "staff").await;
    server
        .overwrite(
            &alice,
            staff,
            ("member", carol.id),
            Permissions::empty(),
            Permissions::VIEW_CHANNEL,
        )
        .await;
    let (mut bob_socket, _) = connect_as(&server, &bob).await;
    let (mut carol_socket, _) = connect_as(&server, &carol).await;
    let typing = |channel_id: Snowflake| format!("/channels/{channel_id}/typing");

    assert_eq!(
        server.post_empty(&typing(general), &alice).await.0,
        StatusCode::OK
    );
    for socket in [&mut bob_socket, &mut carol_socket] {
        let event = next_dispatch(socket, "TYPING_START").await;
        assert_eq!(event["channel_id"].snowflake(), Some(general));
        assert_eq!(event["guild_id"].snowflake(), Some(guild_id));
        assert_eq!(event["user_id"].snowflake(), Some(alice.id));
    }
    assert_eq!(
        server.post_empty(&typing(staff), &alice).await.0,
        StatusCode::OK
    );
    assert_eq!(
        server.post_empty(&typing(general), &bob).await.0,
        StatusCode::OK
    );
    let hidden = next_dispatch(&mut bob_socket, "TYPING_START").await;
    assert_eq!(hidden["channel_id"].snowflake(), Some(staff));
    let visible = next_dispatch(&mut carol_socket, "TYPING_START").await;
    assert_eq!(visible["channel_id"].snowflake(), Some(general));
    assert_eq!(visible["user_id"].snowflake(), Some(bob.id));

    assert_eq!(
        server.post_empty(&typing(staff), &carol).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server.post_empty(&typing(general), &dave).await.0,
        StatusCode::NOT_FOUND
    );
    server
        .overwrite(
            &alice,
            general,
            ("member", carol.id),
            Permissions::empty(),
            Permissions::SEND_MESSAGES,
        )
        .await;
    assert_eq!(
        server.post_empty(&typing(general), &carol).await.0,
        StatusCode::FORBIDDEN
    );

    let mut accepted = 2;
    loop {
        let (status, _) = server.post_empty(&typing(general), &alice).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            break;
        }
        assert_eq!(status, StatusCode::OK);
        accepted += 1;
        assert!(accepted <= 10, "the typing limit never triggered");
    }
    assert_eq!(accepted, 10);

    server.befriend(&alice, &bob).await;
    let dm_id = server.open_dm(&alice, &[&bob]).await;
    let (mut alice_socket, _) = connect_as(&server, &alice).await;
    let direct = format!("/dms/{dm_id}/typing");
    assert_eq!(server.post_empty(&direct, &bob).await.0, StatusCode::OK);
    let event = next_dispatch(&mut alice_socket, "TYPING_START").await;
    assert_eq!(event["channel_id"].snowflake(), Some(dm_id));
    assert_eq!(event["guild_id"], Value::Null);
    assert_eq!(event["user_id"].snowflake(), Some(bob.id));
    assert_eq!(
        server.post_empty(&direct, &carol).await.0,
        StatusCode::NOT_FOUND
    );
    let marker = server
        .whisper(&alice, dm_id, json!({ "content": "repère" }))
        .await;
    loop {
        let frame = next_frame(&mut bob_socket).await;
        assert_ne!(
            (frame["t"].as_str(), frame["d"]["channel_id"].snowflake()),
            (Some("TYPING_START"), Some(dm_id)),
            "the author received their own typing indicator"
        );
        if frame["t"] == "DM_MESSAGE_CREATE" {
            assert_eq!(frame["d"]["message"]["id"], marker["id"]);
            break;
        }
    }
    server.cleanup();
}

#[tokio::test]
async fn read_states_follow_messages_acks_and_other_sessions() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Lecture", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let lobby = server.channel_of_kind(&alice, guild_id, "voice").await;
    let (mut first_session, ready) = connect_as(&server, &bob).await;
    let (mut second_session, _) = connect_as(&server, &bob).await;
    let (mut alice_socket, _) = connect_as(&server, &alice).await;
    let states = ready["read_states"].as_array().expect("read states");
    assert_eq!(states.len(), 2);
    let initial = entry_for(&ready["read_states"], general).expect("general state");
    assert_eq!(initial["last_message_id"], Value::Null);
    assert_eq!(initial["unread_count"], 0);
    assert!(entry_for(&ready["read_states"], lobby).is_some());

    let m1 = server
        .say(&alice, general, json!({ "content": "un" }))
        .await["id"]
        .snowflake()
        .expect("message id");
    let m2 = server
        .say(&alice, general, json!({ "content": "deux @bob" }))
        .await["id"]
        .snowflake()
        .expect("message id");
    let unread = server.read_state(&bob, general).await.expect("state");
    assert_eq!(unread["last_message_id"].snowflake(), Some(m2));
    assert_eq!(unread["last_read_message_id"], Value::Null);
    assert_eq!(unread["mention_count"], 1);

    let ack = format!("/channels/{general}/ack");
    let (status, partial) = server.post(&ack, &bob, json!({ "message_id": m1 })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(partial["channel_id"].snowflake(), Some(general));
    assert_eq!(partial["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(partial["last_read_message_id"].snowflake(), Some(m1));
    assert_eq!(partial["last_message_id"].snowflake(), Some(m2));
    assert_eq!(partial["mention_count"], 1);
    for socket in [&mut first_session, &mut second_session] {
        let event = next_dispatch(socket, "MESSAGE_ACK").await;
        assert_eq!(event, partial);
    }
    let (status, full) = server.post_empty(&ack, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(full["last_read_message_id"].snowflake(), Some(m2));
    let event = next_dispatch(&mut first_session, "MESSAGE_ACK").await;
    assert_eq!(event["last_read_message_id"].snowflake(), Some(m2));
    let (status, clamped) = server
        .post(&ack, &bob, json!({ "message_id": u64::MAX.to_string() }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(clamped["last_read_message_id"].snowflake(), Some(m2));
    let (status, same) = server.post(&ack, &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(same["last_read_message_id"].snowflake(), Some(m2));

    let m3 = server
        .say(&bob, general, json!({ "content": "trois" }))
        .await["id"]
        .snowflake()
        .expect("message id");
    let own = server.read_state(&bob, general).await.expect("state");
    assert_eq!(own["last_read_message_id"].snowflake(), Some(m3));
    let other = next_dispatch(&mut alice_socket, "MESSAGE_CREATE").await;
    assert_eq!(other["id"].snowflake(), Some(m1));
    let (_, again) = connect_as(&server, &alice).await;
    let seen = entry_for(&again["read_states"], general).expect("state in READY");
    assert_eq!(seen["last_message_id"].snowflake(), Some(m3));
    assert_eq!(seen["last_read_message_id"].snowflake(), Some(m2));
    assert_eq!(seen["mention_count"], 0);

    let (status, voice_read) = server
        .post_empty(&format!("/channels/{lobby}/ack"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{voice_read}");
    assert_eq!(voice_read["channel_id"].snowflake(), Some(lobby));
    assert_eq!(
        server.post_empty(&ack, &carol).await.0,
        StatusCode::NOT_FOUND
    );
    let hidden = server.create_text_channel(&alice, guild_id, "secret").await;
    server
        .overwrite(
            &alice,
            hidden,
            ("role", guild_id),
            Permissions::empty(),
            Permissions::VIEW_CHANNEL,
        )
        .await;
    server
        .say(&alice, hidden, json!({ "content": "chut" }))
        .await;
    assert_eq!(
        server
            .post_empty(&format!("/channels/{hidden}/ack"), &bob)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert!(server.read_state(&bob, hidden).await.is_none());
    assert!(server.read_state(&alice, hidden).await.is_some());

    server.befriend(&alice, &bob).await;
    let dm_id = server.open_dm(&alice, &[&bob]).await;
    let empty = server.read_state(&bob, dm_id).await.expect("dm state");
    assert_eq!(empty["guild_id"], Value::Null);
    assert_eq!(empty["unread_count"], 0);
    let d1 = server
        .whisper(&alice, dm_id, json!({ "content": "un" }))
        .await["id"]
        .snowflake()
        .expect("message id");
    let d2 = server
        .whisper(&alice, dm_id, json!({ "content": "deux" }))
        .await["id"]
        .snowflake()
        .expect("message id");
    let waiting = server.read_state(&bob, dm_id).await.expect("dm state");
    assert_eq!(waiting["unread_count"], 2);
    assert_eq!(waiting["last_message_id"].snowflake(), Some(d2));
    let sender = server.read_state(&alice, dm_id).await.expect("dm state");
    assert_eq!(sender["unread_count"], 0);
    assert_eq!(sender["last_read_message_id"].snowflake(), Some(d2));
    let dm_ack = format!("/dms/{dm_id}/ack");
    let (status, partial) = server
        .post(&dm_ack, &bob, json!({ "message_id": d1 }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(partial["unread_count"], 1);
    assert_eq!(partial["guild_id"], Value::Null);
    for socket in [&mut first_session, &mut second_session] {
        loop {
            let event = next_dispatch(socket, "MESSAGE_ACK").await;
            if event["channel_id"].snowflake() == Some(dm_id) {
                assert_eq!(event, partial);
                break;
            }
        }
    }
    let (status, read) = server.post_empty(&dm_ack, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read["unread_count"], 0);
    assert_eq!(read["last_read_message_id"].snowflake(), Some(d2));
    assert_eq!(
        server.post_empty(&dm_ack, &carol).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, reconnected) = connect_as(&server, &bob).await;
    let direct = entry_for(&reconnected["read_states"], dm_id).expect("dm state in READY");
    assert_eq!(direct["unread_count"], 0);
    assert_eq!(direct["guild_id"], Value::Null);
    server.cleanup();
}

#[tokio::test]
async fn direct_messages_match_channels_feature_for_feature() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    server.befriend(&alice, &bob).await;
    server.befriend(&alice, &carol).await;
    let dm_id = server.open_dm(&alice, &[&bob]).await;
    let other_dm = server.open_dm(&alice, &[&carol]).await;
    let (mut alice_socket, _) = connect_as(&server, &alice).await;
    let (mut bob_socket, _) = connect_as(&server, &bob).await;
    let messages = format!("/dms/{dm_id}/messages");

    let first = server
        .whisper(
            &alice,
            dm_id,
            json!({ "content": "bonjour @bob et @carol" }),
        )
        .await;
    let first_id = first["id"].snowflake().expect("message id");
    assert_eq!(
        first["content"],
        format!("bonjour <@{}> et @carol", bob.id).as_str()
    );
    assert_eq!(ids_of(&first["mentions"], "/id"), [bob.id]);
    assert_eq!(first["reply_to"], Value::Null);
    assert_eq!(first["pinned"], false);
    let created = next_dispatch(&mut bob_socket, "DM_MESSAGE_CREATE").await;
    assert_eq!(created["message"]["id"].snowflake(), Some(first_id));
    assert_eq!(ids_of(&created["message"]["mentions"], "/id"), [bob.id]);
    assert_eq!(created["channel"]["id"].snowflake(), Some(dm_id));

    let picture = encoded(&gradient(30, 10), ImageFormat::Png);
    let (status, _) = server
        .upload(&carol, ("dm_id", dm_id), ("a.png", "image/png", &picture))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let file = server
        .stored(
            &bob,
            ("dm_id", dm_id),
            ("capture.png", "image/png", &picture),
        )
        .await;
    let file_id = file["id"].snowflake().expect("attachment id");
    let elsewhere = server
        .whisper(&alice, other_dm, json!({ "content": "ailleurs" }))
        .await;
    for refused in [
        json!({ "content": "réponse", "reply_to": elsewhere["id"] }),
        json!({ "content": "réponse", "reply_to": UNKNOWN_ID }),
        json!({ "content": "" }),
    ] {
        let (status, _) = server.post(&messages, &bob, refused).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = server
        .post(
            &messages,
            &alice,
            json!({ "content": "vol", "attachment_ids": [file_id] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let reply = server
        .whisper(
            &bob,
            dm_id,
            json!({ "content": "", "reply_to_id": first_id, "attachment_ids": [file_id] }),
        )
        .await;
    let reply_id = reply["id"].snowflake().expect("message id");
    assert_eq!(reply["reply_to"].snowflake(), Some(first_id));
    assert_eq!(ids_of(&reply["attachments"], "/id"), [file_id]);
    assert_eq!(reply["attachments"][0]["content_type"], "image/png");
    assert_eq!(
        reply["attachments"][0]["message_id"].snowflake(),
        Some(reply_id)
    );
    let created = loop {
        let event = next_dispatch(&mut alice_socket, "DM_MESSAGE_CREATE").await;
        if event["message"]["id"].snowflake() == Some(reply_id) {
            break event;
        }
    };
    assert_eq!(created["message"]["reply_to"].snowflake(), Some(first_id));
    let shared = server
        .fetch_link(&created["message"]["attachments"][0], "url")
        .await;
    assert_eq!(shared.status, StatusCode::OK);
    assert_eq!(shared.header("content-type"), "image/png");
    let listing = format!("/dms/{dm_id}/messages/{reply_id}/attachments");
    let (status, listed) = server.get(&listing, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&listed, "/id"), [file_id]);
    assert_eq!(server.get(&listing, &carol).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        server
            .get(&format!("/attachments/{file_id}"), &carol)
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let target = format!("{messages}/{first_id}");
    let (status, _) = server
        .patch(&target, &bob, json!({ "content": "piraté" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, edited) = server
        .patch(&target, &alice, json!({ "content": "bonsoir @everyone" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(edited["edited"], true);
    assert_eq!(edited["content"], "bonsoir @everyone");
    assert_eq!(edited["mentions"], json!([]));
    assert_eq!(edited["mention_everyone"], true);
    let updated = next_dispatch(&mut bob_socket, "DM_MESSAGE_UPDATE").await;
    assert_eq!(updated["id"].snowflake(), Some(first_id));
    assert_eq!(updated["dm_id"].snowflake(), Some(dm_id));
    assert_eq!(updated["content"], "bonsoir @everyone");
    assert_eq!(updated["mention_everyone"], true);

    let reaction = format!("{target}/reactions/{}", percent_encoded(THUMBS_UP));
    let (status, summary) = server.put(&reaction, &alice, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        summary,
        json!([{ "emoji": THUMBS_UP, "count": 1, "count_details": { "normal": 1, "burst": 0 }, "me": true, "me_burst": false }])
    );
    let added = next_dispatch(&mut bob_socket, "DM_REACTION_ADD").await;
    assert_eq!(
        added,
        json!({
            "dm_id": dm_id,
            "message_id": first_id,
            "user_id": alice.id,
            "emoji": THUMBS_UP,
            "burst": false
        })
    );
    let (status, summary) = server.put(&reaction, &bob, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(summary[0]["count"], 2);
    let (status, reactors) = server.get(&reaction, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reactors["emoji"], THUMBS_UP);
    assert_eq!(reactors["count"], 2);
    assert_eq!(ids_of(&reactors["users"], "/id"), [alice.id, bob.id]);
    assert_eq!(
        server.put(&reaction, &carol, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.get(&reaction, &carol).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        server
            .put(&format!("{target}/reactions/lol"), &bob, None)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let (status, summary) = server.delete(&reaction, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        summary,
        json!([{ "emoji": THUMBS_UP, "count": 1, "count_details": { "normal": 1, "burst": 0 }, "me": false, "me_burst": false }])
    );
    let removed = next_dispatch(&mut bob_socket, "DM_REACTION_REMOVE").await;
    assert_eq!(removed["user_id"].snowflake(), Some(alice.id));
    assert_eq!(
        server.delete(&reaction, &alice).await.0,
        StatusCode::NOT_FOUND
    );

    let pin = format!("/dms/{dm_id}/pins/{first_id}");
    assert_eq!(
        server.put(&pin, &carol, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.put(&pin, &bob, None).await.0, StatusCode::OK);
    let pinned = next_dispatch(&mut alice_socket, "DM_PINS_UPDATE").await;
    assert_eq!(
        pinned,
        json!({ "dm_id": dm_id, "message_id": first_id, "pinned": true })
    );
    let (status, pins) = server.get(&format!("/dms/{dm_id}/pins"), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&pins, "/id"), [first_id]);
    assert_eq!(pins[0]["pinned"], true);
    assert_eq!(pins[0]["reactions"][0]["count"], 1);
    assert_eq!(
        server
            .put(&format!("/dms/{dm_id}/pins/{UNKNOWN_ID}"), &bob, None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.delete(&pin, &alice).await.0, StatusCode::OK);
    let own_pin = next_dispatch(&mut bob_socket, "DM_PINS_UPDATE").await;
    assert_eq!(own_pin["pinned"], true);
    let unpinned = next_dispatch(&mut bob_socket, "DM_PINS_UPDATE").await;
    assert_eq!(unpinned["pinned"], false);

    let mut sent = vec![first_id, reply_id];
    for index in 0..5 {
        let message = server
            .whisper(
                &alice,
                dm_id,
                json!({ "content": format!("suite {index}") }),
            )
            .await;
        sent.push(message["id"].snowflake().expect("message id"));
    }
    let window = |query: String| {
        let path = format!("{messages}?{query}");
        let server = &server;
        let bob = &bob;
        async move {
            let (status, listed) = server.get(&path, bob).await;
            (status, listed)
        }
    };
    let (status, around) = window(format!("around={}&limit=3", sent[3])).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&around, "/id"), sent[2..5]);
    let (status, after) = window(format!("after={}&limit=2", sent[1])).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&after, "/id"), sent[2..4]);
    let (status, before) = window(format!("before={}&limit=2", sent[2])).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&before, "/id"), sent[..2]);
    assert_eq!(before[1]["attachments"][0]["id"].snowflake(), Some(file_id));
    assert_eq!(
        window(format!("around={}&before={}", sent[3], sent[4]))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        window(format!("around={UNKNOWN_ID}")).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        window(format!(
            "around={}",
            elsewhere["id"].snowflake().expect("id")
        ))
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.get(&messages, &carol).await.0, StatusCode::NOT_FOUND);

    let reply_target = format!("{messages}/{reply_id}");
    assert_eq!(
        server.delete(&reply_target, &alice).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(server.delete(&reply_target, &bob).await.0, StatusCode::OK);
    let deleted = loop {
        let frame = next_frame(&mut alice_socket).await;
        if frame["t"] == "DM_MESSAGE_DELETE" {
            break frame["d"].clone();
        }
    };
    assert_eq!(deleted, json!({ "id": reply_id, "dm_id": dm_id }));
    assert_eq!(
        server
            .fetch_link(&reply["attachments"][0], "url")
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        server.delete(&reply_target, &bob).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, remaining) = server.get(&messages, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!ids_of(&remaining, "/id").contains(&reply_id));
    assert!(server.stored_files().is_empty());
    server.cleanup();
}

#[tokio::test]
async fn search_results_can_be_opened_in_their_context() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Recherche", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let annex = server.create_text_channel(&alice, guild_id, "annexe").await;
    let note = server
        .stored(
            &alice,
            ("channel_id", general),
            ("notes.txt", "text/plain", b"compte rendu"),
        )
        .await;
    let mut sent = Vec::new();
    for index in 0..15 {
        let body = if index == 7 {
            json!({
                "content": "la licorne passe devant @bob",
                "attachment_ids": [note["id"]]
            })
        } else {
            json!({ "content": format!("message numéro {index}") })
        };
        let author = if index % 2 == 0 { &alice } else { &bob };
        let author = if index == 7 { &alice } else { author };
        let message = server.say(author, general, body).await;
        sent.push(message["id"].snowflake().expect("message id"));
    }
    let foreign = server
        .say(&alice, annex, json!({ "content": "autre salon" }))
        .await["id"]
        .snowflake()
        .expect("message id");

    let search = server
        .client
        .get(server.url(&format!("/guilds/{guild_id}/search")))
        .bearer_auth(&bob.token)
        .query(&[("q", "licorne")])
        .send()
        .await
        .expect("search request");
    assert_eq!(search.status(), StatusCode::OK);
    let results: Value = search.json().await.expect("search body");
    assert_eq!(results["total"], 1);
    let hit = &results["hits"][0]["message"];
    let hit_id = hit["id"].snowflake().expect("hit id");
    assert_eq!(hit_id, sent[7]);
    assert_eq!(hit["channel_id"].snowflake(), Some(general));
    assert_eq!(ids_of(&hit["mentions"], "/id"), [bob.id]);
    assert_eq!(hit["attachments"][0]["filename"], "notes.txt");
    assert!(hit["attachments"][0]["url"]
        .as_str()
        .expect("signed link")
        .contains("sig="));

    let page = |query: String, account: &Account| {
        let path = format!("/channels/{general}/messages?{query}");
        let server = &server;
        let token = Account {
            token: account.token.clone(),
            id: account.id,
        };
        async move { server.get(&path, &token).await }
    };
    let (status, context) = page(format!("around={hit_id}&limit=7"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&context, "/id"), sent[4..11]);
    assert_eq!(context[3]["id"].snowflake(), Some(hit_id));
    assert_eq!(context[3]["attachments"][0]["filename"], "notes.txt");
    let (status, newer) = page(format!("after={}&limit=3", sent[10]), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&newer, "/id"), sent[11..14]);
    let (status, older) = page(format!("before={}&limit=3", sent[4]), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&older, "/id"), sent[1..4]);
    let (status, edge) = page(format!("around={}&limit=5", sent[0]), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&edge, "/id"), sent[..3]);
    let (status, tail) = page(format!("after={}", sent[14]), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tail, json!([]));
    let (status, latest) = page("limit=2".to_string(), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&latest, "/id"), sent[13..]);
    let (status, capped) = page(format!("around={hit_id}&limit=500"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&capped, "/id"), sent);

    assert_eq!(
        page(format!("around={foreign}"), &bob).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        page(format!("around={UNKNOWN_ID}"), &bob).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        page(format!("around={hit_id}&after={}", sent[0]), &bob)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        page(format!("around={hit_id}"), &carol).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, _) = server
        .delete(&format!("/channels/{general}/messages/{}", sent[6]), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        page(format!("around={}", sent[6]), &bob).await.0,
        StatusCode::NOT_FOUND
    );
    let (status, shrunk) = page(format!("around={hit_id}&limit=3"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&shrunk, "/id"), [sent[5], sent[7], sent[8]]);

    let reaction = format!(
        "/channels/{general}/messages/{hit_id}/reactions/{}",
        percent_encoded(PARTY)
    );
    assert_eq!(server.put(&reaction, &bob, None).await.0, StatusCode::OK);
    assert_eq!(server.put(&reaction, &alice, None).await.0, StatusCode::OK);
    let (status, reactors) = server.get(&reaction, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reactors["emoji"], PARTY);
    assert_eq!(reactors["count"], 2);
    assert_eq!(ids_of(&reactors["users"], "/id"), [bob.id, alice.id]);
    assert_eq!(reactors["users"][0]["username"], "bob");
    let unused = format!(
        "/channels/{general}/messages/{hit_id}/reactions/{}",
        percent_encoded(THUMBS_UP)
    );
    let (status, nobody) = server.get(&unused, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(nobody["count"], 0);
    assert_eq!(nobody["users"], json!([]));
    assert_eq!(server.get(&reaction, &carol).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        server
            .get(
                &format!("/channels/{general}/messages/{hit_id}/reactions/lol"),
                &alice
            )
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    server
        .overwrite(
            &alice,
            general,
            ("role", guild_id),
            Permissions::empty(),
            Permissions::VIEW_CHANNEL,
        )
        .await;
    assert_eq!(server.get(&reaction, &bob).await.0, StatusCode::FORBIDDEN);
    assert_eq!(
        page(format!("around={hit_id}"), &bob).await.0,
        StatusCode::FORBIDDEN
    );
    server.cleanup();
}
