use futures_util::{SinkExt, StreamExt};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{DynamicImage, ImageFormat, ImageReader, Rgb, RgbImage, Rgba, RgbaImage};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::header::{CACHE_CONTROL, CONTENT_TYPE};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "correct horse battery";
const BOUNDARY: &str = "rcordcosmeticsboundary";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const YEAR_CACHE: &str = "public, max-age=31536000, immutable";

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
    files: PathBuf,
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
    let directory = std::env::temp_dir().join(format!(
        "rcord-e2e-cosmetics-{label}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("attachments")).expect("scratch directory");
    directory
}

fn test_config(root: &Path) -> Config {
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
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(label: &str) -> TestServer {
    let files = scratch(label);
    let config = test_config(&files);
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
        files,
    }
}

fn picture(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let image = DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        Rgb([(x % 256) as u8, (y % 256) as u8, 90])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    image.write_to(&mut cursor, format).expect("encoded image");
    cursor.into_inner()
}

fn animation(width: u32, height: u32, frames: usize) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 30);
        encoder.set_repeat(Repeat::Infinite).expect("repeat");
        for index in 0..frames {
            let shade = u8::try_from(index * 70 % 256).expect("shade");
            let canvas = RgbaImage::from_fn(width, height, |x, _| {
                Rgba([shade, (x % 256) as u8, 30, 255])
            });
            encoder
                .encode_frame(image::Frame::from_parts(
                    canvas,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(100, 1),
                ))
                .expect("frame");
        }
    }
    out
}

fn gif_frames(bytes: &[u8]) -> Vec<(u16, u16)> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    let mut decoder = options
        .read_info(std::io::Cursor::new(bytes))
        .expect("gif decoder");
    let mut frames = Vec::new();
    while let Some(frame) = decoder.read_next_frame().expect("frame") {
        frames.push((frame.width, frame.height));
    }
    frames
}

fn dimensions(bytes: &[u8]) -> (u32, u32) {
    let decoded = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .expect("format")
        .decode()
        .expect("decodable image");
    (decoded.width(), decoded.height())
}

fn multipart(fields: &[(&str, &str)], file: Option<(&str, &str, &[u8])>) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some((filename, content_type, bytes)) = file {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn encoded(segment: &str) -> String {
    segment
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

impl TestServer {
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
            .request(method, format!("{}/api/v1{path}", self.http))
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

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn put(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, None).await
    }

    async fn send_form(&self, path: &str, account: &Account, body: Vec<u8>) -> (StatusCode, Value) {
        let response = self
            .client
            .post(format!("{}/api/v1{path}", self.http))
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

    async fn public(&self, path: &str) -> (StatusCode, String, String, Vec<u8>) {
        let response = self
            .client
            .get(format!("{}{path}", self.http))
            .send()
            .await
            .expect("public request");
        let status = response.status();
        let header = |name| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_string()
        };
        let content_type = header(CONTENT_TYPE);
        let cache = header(CACHE_CONTROL);
        let bytes = response.bytes().await.expect("public body").to_vec();
        (status, content_type, cache, bytes)
    }

    async fn guild(
        &self,
        owner: &Account,
        name: &str,
        members: &[&Account],
    ) -> (Snowflake, Snowflake) {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "guild: {guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "invite: {invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "join: {joined}");
        }
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "channels: {channels}");
        let text = channels
            .as_array()
            .expect("channel list")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].snowflake())
            .expect("text channel");
        (guild_id, text)
    }

    async fn say(&self, account: &Account, channel_id: Snowflake, content: &str) -> Value {
        let (status, message) = self
            .post(
                &format!("/channels/{channel_id}/messages"),
                account,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "message: {message}");
        message
    }

    fn avatar_file(&self, url: &str) -> PathBuf {
        self.files
            .join("avatars")
            .join(url.trim_start_matches("/api/v1/avatars/"))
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

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(identify.to_string().into()))
        .await
        .expect("identify");
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    (socket, ready)
}

fn audit_actions(page: &Value) -> Vec<String> {
    page["entries"]
        .as_array()
        .expect("audit entries")
        .iter()
        .filter_map(|entry| entry["action_type"].as_str().map(str::to_string))
        .collect()
}

fn reaction_emojis(summary: &Value) -> Vec<String> {
    summary
        .as_array()
        .expect("reaction summary")
        .iter()
        .filter_map(|entry| entry["emoji"].as_str().map(str::to_string))
        .collect()
}

#[tokio::test]
async fn custom_emojis_travel_across_servers_private_messages_and_reactions() {
    let server = spawn_server("emojis").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let (hq, _) = server.guild(&alice, "HQ", &[&bob]).await;
    let (annex, annex_text) = server.guild(&carol, "Annexe", &[&bob]).await;
    let (mut bob_socket, _) = connect_as(&server, &bob).await;

    let png = picture(300, 200, ImageFormat::Png);
    let (status, refused) = server
        .send_form(
            &format!("/guilds/{hq}/emojis"),
            &bob,
            multipart(&[("name", "wave")], Some(("wave.png", "image/png", &png))),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "member without MANAGE_GUILD: {refused}"
    );
    let (status, wave) = server
        .send_form(
            &format!("/guilds/{hq}/emojis"),
            &alice,
            multipart(&[("name", "wave")], Some(("wave.png", "image/png", &png))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "wave: {wave}");
    assert_eq!(wave["animated"], false);
    assert_eq!(wave["guild_id"], json!(hq.to_string()));
    let wave_id = wave["id"].snowflake().expect("wave id");
    let update = dispatch_where(&mut bob_socket, "GUILD_EMOJIS_UPDATE", |data| {
        data["guild_id"] == json!(hq.to_string())
    })
    .await;
    assert_eq!(update["emojis"][0]["name"], "wave");

    let dance_gif = animation(200, 200, 3);
    let (status, dance) = server
        .send_form(
            &format!("/guilds/{hq}/emojis"),
            &alice,
            multipart(
                &[("name", "dance")],
                Some(("dance.gif", "image/gif", &dance_gif)),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "dance: {dance}");
    assert_eq!(dance["animated"], true);
    let dance_id = dance["id"].snowflake().expect("dance id");

    let (status, kind, cache, bytes) = server
        .public(&format!("/api/v1/emojis/{wave_id}.png"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kind, "image/png");
    assert_eq!(cache, YEAR_CACHE);
    assert_eq!(dimensions(&bytes), (128, 85));
    let (status, kind, cache, bytes) = server
        .public(&format!("/api/v1/emojis/{dance_id}.gif"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kind, "image/gif");
    assert_eq!(cache, YEAR_CACHE);
    assert_eq!(gif_frames(&bytes), [(128, 128); 3]);
    let (status, kind, _, _) = server
        .public(&format!("/api/v1/emojis/{dance_id}.png"))
        .await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/png"));
    for missing in [
        format!("/api/v1/emojis/{wave_id}.gif"),
        format!("/api/v1/emojis/{wave_id}.jpg"),
        "/api/v1/emojis/999.png".to_string(),
    ] {
        assert_eq!(
            server.public(&missing).await.0,
            StatusCode::NOT_FOUND,
            "{missing}"
        );
    }

    let jpeg = picture(64, 64, ImageFormat::Jpeg);
    for (fields, file) in [
        (
            vec![("name", "photo")],
            Some(("photo.jpg", "image/jpeg", jpeg.as_slice())),
        ),
        (
            vec![("name", "wave")],
            Some(("wave.png", "image/png", png.as_slice())),
        ),
        (
            vec![("name", "é")],
            Some(("bad.png", "image/png", png.as_slice())),
        ),
        (
            vec![("name", "x")],
            Some(("short.png", "image/png", png.as_slice())),
        ),
        (vec![("name", "nofile")], None),
    ] {
        let (status, body) = server
            .send_form(
                &format!("/guilds/{hq}/emojis"),
                &alice,
                multipart(&fields, file),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{fields:?}: {body}");
    }
    let (status, listed) = server.get(&format!("/guilds/{hq}/emojis"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(2));
    assert_eq!(
        server.get(&format!("/guilds/{hq}/emojis"), &carol).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, ready) = connect_as(&server, &bob).await;
    let names: Vec<&str> = ready["emojis"]
        .as_array()
        .expect("ready emojis")
        .iter()
        .filter_map(|emoji| emoji["name"].as_str())
        .collect();
    assert_eq!(names, ["wave", "dance"]);

    let crossed = server
        .say(
            &bob,
            annex_text,
            &format!(
                "salut <:wave:{wave_id}> <a:dance:{dance_id}> <:renamed:{wave_id}> <:ghost:42>"
            ),
        )
        .await;
    assert_eq!(
        crossed["content"],
        format!("salut <:wave:{wave_id}> <a:dance:{dance_id}> <:wave:{wave_id}> :ghost:")
    );
    let stranger = server
        .say(&carol, annex_text, &format!("et moi <:wave:{wave_id}>"))
        .await;
    assert_eq!(stranger["content"], "et moi :wave:");
    let message_id = crossed["id"].snowflake().expect("message id");
    let (status, edited) = server
        .patch(
            &format!("/channels/{annex_text}/messages/{message_id}"),
            &bob,
            json!({ "content": format!("<:dance:{dance_id}> modifié") }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "edit: {edited}");
    assert_eq!(edited["content"], format!("<a:dance:{dance_id}> modifié"));

    let (status, dm) = server
        .post("/dms", &bob, json!({ "recipient_ids": [alice.id] }))
        .await;
    assert_eq!(status, StatusCode::OK, "dm: {dm}");
    let dm_id = dm["id"].snowflake().expect("dm id");
    let (status, private) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &bob,
            json!({ "content": format!("<a:dance:{dance_id}>") }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "dm message: {private}");
    assert_eq!(private["content"], format!("<a:dance:{dance_id}>"));
    let private_id = private["id"].snowflake().expect("dm message id");

    let wave_token = encoded(&format!("<:wave:{wave_id}>"));
    let (status, refused) = server
        .put(
            &format!("/channels/{annex_text}/messages/{message_id}/reactions/{wave_token}"),
            &carol,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "carol is not in HQ: {refused}"
    );
    let short = encoded(&format!("wave:{wave_id}"));
    let (status, summary) = server
        .put(
            &format!("/channels/{annex_text}/messages/{message_id}/reactions/{short}"),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "reaction: {summary}");
    assert_eq!(reaction_emojis(&summary), [format!("<:wave:{wave_id}>")]);
    let (status, reactors) = server
        .get(
            &format!("/channels/{annex_text}/messages/{message_id}/reactions/{wave_token}"),
            &carol,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "reactors: {reactors}");
    assert_eq!(reactors["count"], 1);
    let dance_token = encoded(&format!("<a:dance:{dance_id}>"));
    let (status, summary) = server
        .put(
            &format!("/dms/{dm_id}/messages/{private_id}/reactions/{dance_token}"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "dm reaction: {summary}");
    assert_eq!(reaction_emojis(&summary), [format!("<a:dance:{dance_id}>")]);
    let (status, cleared) = server
        .delete(
            &format!("/channels/{annex_text}/messages/{message_id}/reactions/{wave_token}"),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "unreact: {cleared}");
    assert!(reaction_emojis(&cleared).is_empty());

    assert_eq!(
        server
            .delete(&format!("/guilds/{hq}/emojis/{wave_id}"), &bob)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .delete(&format!("/guilds/{annex}/emojis/{wave_id}"), &carol)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (status, _) = server
        .delete(&format!("/guilds/{hq}/emojis/{wave_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        server
            .public(&format!("/api/v1/emojis/{wave_id}.png"))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert!(!server
        .files
        .join("emojis")
        .join(format!("{wave_id}_png"))
        .exists());
    assert!(server
        .files
        .join("emojis")
        .join(format!("{dance_id}_gif"))
        .exists());
    let gone = server
        .say(&bob, annex_text, &format!("<:wave:{wave_id}>"))
        .await;
    assert_eq!(gone["content"], ":wave:");
    let (status, audit) = server
        .get(&format!("/guilds/{hq}/audit-logs"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "audit: {audit}");
    let actions = audit_actions(&audit);
    assert!(actions.contains(&"emoji_create".to_string()), "{actions:?}");
    assert!(actions.contains(&"emoji_delete".to_string()), "{actions:?}");
    let (status, _) = server.delete(&format!("/guilds/{hq}"), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!server
        .files
        .join("emojis")
        .join(format!("{dance_id}_gif"))
        .exists());
    let _ = std::fs::remove_dir_all(&server.files);
}

#[tokio::test]
async fn banners_guild_artwork_and_server_profiles_are_uploaded_as_files() {
    let server = spawn_server("profiles").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let (hq, _) = server.guild(&alice, "HQ", &[&bob]).await;
    let (mut alice_socket, _) = connect_as(&server, &alice).await;

    let banner = picture(1920, 600, ImageFormat::Png);
    let (status, user) = server
        .send_form(
            "/users/@me/banner",
            &alice,
            multipart(&[], Some(("banner.png", "image/png", &banner))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "banner: {user}");
    let banner_url = user["banner_url"].as_str().expect("banner url").to_string();
    assert!(banner_url.starts_with("/api/v1/avatars/"), "{banner_url}");
    assert!(banner_url.ends_with("_jpg"), "{banner_url}");
    let (status, kind, cache, bytes) = server.public(&banner_url).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/jpeg"));
    assert_eq!(cache, YEAR_CACHE);
    assert_eq!(dimensions(&bytes), (960, 300));

    let moving = animation(300, 300, 4);
    let (status, user) = server
        .send_form(
            "/users/@me/avatar",
            &alice,
            multipart(&[], Some(("avatar.gif", "image/gif", &moving))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "animated avatar: {user}");
    let avatar_url = user["avatar_url"].as_str().expect("avatar url").to_string();
    assert!(avatar_url.starts_with("/api/v1/avatars/a_"), "{avatar_url}");
    let (status, kind, _, still) = server.public(&avatar_url).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/png"));
    assert_eq!(dimensions(&still), (256, 256));
    let (status, kind, _, animated) = server.public(&format!("{avatar_url}_gif")).await;
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/gif"));
    assert_eq!(gif_frames(&animated), [(256, 256); 4]);

    let (status, user) = server.delete("/users/@me/banner", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(user["banner_url"], Value::Null);
    assert_eq!(user["avatar_url"], json!(avatar_url));
    assert!(!server.avatar_file(&banner_url).exists());
    let (status, _) = server.delete("/users/@me/avatar", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!server.avatar_file(&avatar_url).exists());
    assert!(!server.avatar_file(&format!("{avatar_url}_gif")).exists());

    let icon = picture(400, 300, ImageFormat::WebP);
    let (status, _) = server
        .send_form(
            &format!("/guilds/{hq}/icon"),
            &bob,
            multipart(&[], Some(("icon.webp", "image/webp", &icon))),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, guild) = server
        .send_form(
            &format!("/guilds/{hq}/icon"),
            &alice,
            multipart(&[], Some(("icon.webp", "image/webp", &icon))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "icon: {guild}");
    let icon_url = guild["icon_url"].as_str().expect("icon url").to_string();
    assert_eq!(dimensions(&server.public(&icon_url).await.3), (256, 256));
    let update = dispatch_where(&mut alice_socket, "GUILD_UPDATE", |data| {
        data["icon_url"] == json!(icon_url)
    })
    .await;
    assert_eq!(update["id"], json!(hq.to_string()));
    let guild_banner = animation(1200, 400, 2);
    let (status, guild) = server
        .send_form(
            &format!("/guilds/{hq}/banner"),
            &alice,
            multipart(&[], Some(("banner.gif", "image/gif", &guild_banner))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "guild banner: {guild}");
    let guild_banner_url = guild["banner_url"]
        .as_str()
        .expect("guild banner")
        .to_string();
    assert!(guild_banner_url.contains("/a_"), "{guild_banner_url}");
    assert_eq!(
        gif_frames(&server.public(&format!("{guild_banner_url}_gif")).await.3),
        [(960, 320); 2]
    );
    let (status, fetched) = server.get(&format!("/guilds/{hq}"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["icon_url"], json!(icon_url));
    assert_eq!(fetched["banner_url"], json!(guild_banner_url));
    let (status, guild) = server.delete(&format!("/guilds/{hq}/icon"), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(guild["icon_url"], Value::Null);
    assert!(!server.avatar_file(&icon_url).exists());

    let (status, profile) = server
        .patch(
            &format!("/guilds/{hq}/members/@me"),
            &bob,
            json!({ "nick": " Capitaine ", "bio": "Pilote\nd'essai", "accent_color": 3381759 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "profile: {profile}");
    assert_eq!(profile["nick"], "Capitaine");
    assert_eq!(profile["accent_color"], 3_381_759);
    let announced = dispatch_where(&mut alice_socket, "GUILD_MEMBER_PROFILE_UPDATE", |data| {
        data["user_id"] == json!(bob.id.to_string())
    })
    .await;
    assert_eq!(announced["bio"], "Pilote\nd'essai");
    let face = picture(120, 90, ImageFormat::Png);
    let (status, profile) = server
        .send_form(
            &format!("/guilds/{hq}/members/@me/avatar"),
            &bob,
            multipart(&[], Some(("face.png", "image/png", &face))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "server avatar: {profile}");
    let server_avatar = profile["avatar_url"]
        .as_str()
        .expect("server avatar")
        .to_string();
    assert_eq!(dimensions(&server.public(&server_avatar).await.3), (90, 90));
    let (status, listed) = server
        .get(&format!("/guilds/{hq}/member-profiles"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    assert_eq!(listed[0]["avatar_url"], json!(server_avatar));
    let (status, mine) = server.get(&format!("/guilds/{hq}/members/@me"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mine["nick"], "Capitaine");
    for (body, expected) in [
        (
            json!({ "accent_color": 16_777_216 }),
            StatusCode::BAD_REQUEST,
        ),
        (json!({}), StatusCode::BAD_REQUEST),
        (json!({ "nick": "n".repeat(33) }), StatusCode::BAD_REQUEST),
    ] {
        assert_eq!(
            server
                .patch(&format!("/guilds/{hq}/members/@me"), &bob, body.clone())
                .await
                .0,
            expected,
            "{body}"
        );
    }
    assert_eq!(
        server
            .patch(
                &format!("/guilds/{hq}/members/@me"),
                &carol,
                json!({ "nick": "intruse" })
            )
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (status, profile) = server
        .patch(
            &format!("/guilds/{hq}/members/@me"),
            &bob,
            json!({ "bio": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(profile["bio"], Value::Null);
    assert_eq!(profile["nick"], "Capitaine");
    let (status, profile) = server
        .delete(&format!("/guilds/{hq}/members/@me/avatar"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(profile["avatar_url"], Value::Null);
    assert!(!server.avatar_file(&server_avatar).exists());
    let (status, export) = server.get("/users/@me/export", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(export["guilds"][0]["nick"], "Capitaine");
    assert_eq!(export["guilds"][0]["accent_color"], 3_381_759);
    let _ = std::fs::remove_dir_all(&server.files);
}

#[tokio::test]
async fn voice_messages_long_messages_and_crafted_themes_round_trip() {
    let server = spawn_server("voice").await;
    let alice = server.register("alice").await;
    let (_, text) = server.guild(&alice, "Studio", &[]).await;
    let mut webm = vec![0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81, 0x01];
    webm.extend_from_slice(b"B\x82\x84webmB\x87\x81\x04");
    webm.resize(4_096, 0x11);
    let channel = text.to_string();
    let (status, note) = server
        .send_form(
            "/uploads",
            &alice,
            multipart(
                &[
                    ("channel_id", channel.as_str()),
                    ("duration_ms", "3250"),
                    ("waveform", "AAECAwQFBgc="),
                ],
                Some(("message-vocal.webm", "audio/webm", &webm)),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "voice upload: {note}");
    assert_eq!(note["content_type"], "audio/webm");
    assert_eq!(note["duration_ms"], 3_250);
    assert_eq!(note["waveform"], "AAECAwQFBgc=");
    let (status, message) = server
        .post(
            &format!("/channels/{text}/messages"),
            &alice,
            json!({ "content": "", "attachment_ids": [note["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "voice message: {message}");
    assert_eq!(message["attachments"][0]["duration_ms"], 3_250);
    let (status, history) = server
        .get(&format!("/channels/{text}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history[0]["attachments"][0]["waveform"], "AAECAwQFBgc=");
    let png = picture(20, 20, ImageFormat::Png);
    for (fields, bytes, kind) in [
        (
            vec![
                ("channel_id", channel.as_str()),
                ("duration_ms", "1000"),
                ("waveform", "AAEC"),
            ],
            png.as_slice(),
            "image/png",
        ),
        (
            vec![
                ("channel_id", channel.as_str()),
                ("duration_ms", "0"),
                ("waveform", "AAEC"),
            ],
            webm.as_slice(),
            "audio/webm",
        ),
        (
            vec![("channel_id", channel.as_str()), ("duration_ms", "1000")],
            webm.as_slice(),
            "audio/webm",
        ),
    ] {
        let (status, body) = server
            .send_form(
                "/uploads",
                &alice,
                multipart(&fields, Some(("f", kind, bytes))),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{fields:?}: {body}");
    }

    let longest = "é".repeat(4_000);
    assert_eq!(
        server.say(&alice, text, &longest).await["content"],
        json!(longest)
    );
    let (status, _) = server
        .post(
            &format!("/channels/{text}/messages"),
            &alice,
            json!({ "content": "é".repeat(4_001) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, settings) = server
        .patch(
            "/users/@me/settings",
            &alice,
            json!({ "ui": { "theme": "abyssal_cyan", "accent_color": 3_381_759 } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "settings: {settings}");
    assert_eq!(settings["ui"]["theme"], "abyssal_cyan");
    assert_eq!(settings["ui"]["accent_color"], 3_381_759);
    let (status, settings) = server
        .patch(
            "/users/@me/settings",
            &alice,
            json!({ "ui": { "theme": "midnight_obsidian", "accent_color": null } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(settings["ui"]["theme"], "midnight_obsidian");
    assert_eq!(settings["ui"]["accent_color"], Value::Null);
    let (status, _) = server
        .patch(
            "/users/@me/settings",
            &alice,
            json!({ "ui": { "accent_color": 16_777_216 } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .patch(
            "/users/@me/settings",
            &alice,
            json!({ "ui": { "theme": "sepia" } }),
        )
        .await;
    assert!(status.is_client_error(), "{status}");
    let (_, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["settings"]["ui"]["theme"], "midnight_obsidian");
    let _ = std::fs::remove_dir_all(&server.files);
}
