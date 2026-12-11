use crate::common;
use futures_util::{SinkExt, StreamExt};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use rcord_db::Db;
use rcord_proto::identity::DECORATION_MAX_BYTES;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::soundboard::VOICE_SOUNDBOARD;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::header::{CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "correct horse battery";
const BOUNDARY: &str = "rcordj56boundary";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const USE_SOUNDBOARD: u64 = 1 << 23;
const SPEAK: u64 = 1 << 4;

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("snowflake")
}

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
    let directory = std::env::temp_dir().join(format!(
        "rcord-e2e-j56-{label}-{}-{stamp}",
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
    let worker = common::next_worker();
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

fn wav(duration_ms: u32) -> Vec<u8> {
    let rate = 8_000u32;
    let data_len = rate * 2 * duration_ms / 1000;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data_len).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data_len.to_le_bytes());
    out.resize(out.len() + data_len as usize, 0x10);
    out
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(
        width,
        height,
        Rgba([88, 101, 242, 255]),
    ));
    let mut cursor = std::io::Cursor::new(Vec::new());
    image.write_to(&mut cursor, ImageFormat::Png).expect("png");
    cursor.into_inner()
}

fn animation(side: u32, frames: usize) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 30);
        encoder.set_repeat(Repeat::Infinite).expect("repeat");
        for index in 0..frames {
            let shade = u8::try_from(index * 70 % 256).expect("shade");
            encoder
                .encode_frame(image::Frame::from_parts(
                    RgbaImage::from_pixel(side, side, Rgba([shade, 120, 30, 255])),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(100, 1),
                ))
                .expect("frame");
        }
    }
    out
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

impl TestServer {
    fn api(&self) -> String {
        format!("{}/api/v1", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(format!("{}/auth/register", self.api()))
            .json(&json!({ "username": username, "password": PASSWORD }))
            .send()
            .await
            .expect("register request");
        let status = response.status();
        let body: Value = response.json().await.expect("register body");
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn admin(&self, username: &str) -> Account {
        let account = self.register(username).await;
        rcord_db::repos::instance::set_admin_by_username(&self.state.db.pool, username, true)
            .await
            .expect("promotion");
        common::arm_admin(&self.client, &self.api(), &account.token, PASSWORD).await;
        account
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
            .request(method, format!("{}{path}", self.api()))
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

    async fn form(&self, path: &str, account: &Account, body: Vec<u8>) -> (StatusCode, Value) {
        let response = self
            .client
            .post(format!("{}{path}", self.api()))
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

    async fn public(&self, path: &str) -> (StatusCode, String, String) {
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
        let sniffing = header(X_CONTENT_TYPE_OPTIONS);
        (status, content_type, sniffing)
    }

    async fn guild(
        &self,
        owner: &Account,
        name: &str,
        members: &[&Account],
    ) -> (Snowflake, String) {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "guild: {guild}");
        let guild_id = id_of(&guild["id"]);
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "invite: {invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            self.accept(&code, member).await;
        }
        (guild_id, code)
    }

    async fn accept(&self, code: &str, member: &Account) {
        let (status, joined) = self
            .post(&format!("/invites/{code}"), member, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "join: {joined}");
    }

    async fn voice_channel(&self, owner: &Account, guild_id: Snowflake) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "channels: {channels}");
        channels
            .as_array()
            .expect("channel list")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .map(|channel| id_of(&channel["id"]))
            .expect("voice channel")
    }

    async fn join_voice(&self, account: &Account, guild_id: Snowflake, channel_id: Snowflake) {
        let (status, joined) = self
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": guild_id, "channel_id": channel_id }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "voice join: {joined}");
    }

    async fn wear(&self, account: &Account, guild_id: Option<Snowflake>) -> (StatusCode, Value) {
        self.patch(
            "/users/@me/profile",
            account,
            json!({ "active_tag_guild_id": guild_id }),
        )
        .await
    }

    async fn tag(&self, owner: &Account, guild_id: Snowflake, text: &str) {
        let (status, saved) = self
            .put(
                &format!("/guilds/{guild_id}/tag"),
                owner,
                json!({ "text": text, "badge": "moon", "color": "#5865F2" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "tag: {saved}");
    }

    async fn audit_actions(&self, owner: &Account, guild_id: Snowflake) -> Vec<String> {
        let (status, page) = self
            .get(&format!("/guilds/{guild_id}/audit-logs"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "audit: {page}");
        page["entries"]
            .as_array()
            .expect("audit entries")
            .iter()
            .filter_map(|entry| entry["action_type"].as_str().map(str::to_string))
            .collect()
    }

    async fn finish(self) {
        drop(self.state);
        let _ = std::fs::remove_dir_all(&self.files);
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

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(identify.to_string().into()))
        .await
        .expect("identify");
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

fn is_user(data: &Value, account: &Account) -> bool {
    data["id"].as_str() == Some(account.id.to_string().as_str())
}

fn worn_tag(data: &Value) -> Option<String> {
    data["cosmetics"]["tag"]["text"]
        .as_str()
        .map(str::to_string)
}

async fn untagged(socket: &mut Socket, account: &Account) {
    dispatch_where(socket, "USER_UPDATE", |data| {
        is_user(data, account) && worn_tag(data).is_none()
    })
    .await;
}

async fn tagged(socket: &mut Socket, account: &Account, text: &str) {
    dispatch_where(socket, "USER_UPDATE", |data| {
        is_user(data, account) && worn_tag(data).as_deref() == Some(text)
    })
    .await;
}

fn keys(value: &Value) -> BTreeSet<String> {
    value.as_object().expect("object").keys().cloned().collect()
}

#[tokio::test]
async fn server_tags_are_managed_with_manage_guild_and_released_on_every_departure() {
    let server = spawn_server("tags").await;
    let alice = server.register("alice_j56").await;
    let bob = server.register("bob_j56").await;
    let carol = server.register("carol_j56").await;
    let dave = server.register("dave_j56").await;
    let (soiree, code) = server.guild(&alice, "Soirée", &[&bob, &carol, &dave]).await;
    let (discret, _) = server.guild(&dave, "Discret", &[]).await;
    let tag_path = format!("/guilds/{soiree}/tag");
    let mut bob_socket = connect_as(&server, &bob).await;
    let mut carol_socket = connect_as(&server, &carol).await;
    let mut dave_socket = connect_as(&server, &dave).await;

    let (status, refused) = server
        .put(
            &tag_path,
            &bob,
            json!({ "text": "BOB", "badge": "star", "color": "#FFFFFF" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    for body in [
        json!({ "text": "A", "badge": "moon", "color": "#5865F2" }),
        json!({ "text": "ABCDE", "badge": "moon", "color": "#5865F2" }),
        json!({ "text": "É1", "badge": "moon", "color": "#5865F2" }),
        json!({ "text": "A B", "badge": "moon", "color": "#5865F2" }),
        json!({ "text": "SOIR", "badge": "skull", "color": "#5865F2" }),
        json!({ "text": "SOIR", "badge": "moon", "color": "blue" }),
        json!({ "text": "SOIR", "badge": "moon", "color": "#FFF" }),
    ] {
        let (status, refused) = server.put(&tag_path, &alice, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body} {refused}");
    }
    server.tag(&alice, soiree, "SOIR").await;
    let announced = dispatch_where(&mut bob_socket, "GUILD_UPDATE", |data| {
        data["tag"]["text"] == "SOIR"
    })
    .await;
    assert_eq!(announced["tag"]["badge"], "moon");
    assert_eq!(announced["tag"]["color"], 0x5865F2);
    let (status, shown) = server.get(&tag_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["text"], "SOIR");
    assert!(server
        .audit_actions(&alice, soiree)
        .await
        .contains(&"guild_tag_update".to_string()));

    let (status, wearable) = server.get("/users/@me/tags", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(wearable.as_array().map(Vec::len), Some(1));
    assert_eq!(wearable[0]["guild_name"], "Soirée");
    server.tag(&dave, discret, "DSC").await;
    let (status, foreign) = server.wear(&bob, Some(discret)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{foreign}");

    let (status, saved) = server.wear(&bob, Some(soiree)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["tag"]["text"], "SOIR");
    tagged(&mut bob_socket, &bob, "SOIR").await;
    tagged(&mut carol_socket, &bob, "SOIR").await;
    for (account, socket) in [(&carol, &mut carol_socket), (&dave, &mut dave_socket)] {
        let (status, saved) = server.wear(account, Some(soiree)).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        tagged(socket, account, "SOIR").await;
    }
    let (status, members) = server
        .get(&format!("/guilds/{soiree}/members"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let listed_bob = members
        .as_array()
        .expect("members")
        .iter()
        .find(|member| is_user(member, &bob))
        .expect("bob listed");
    assert_eq!(worn_tag(listed_bob).as_deref(), Some("SOIR"));

    let (status, _) = server
        .delete(&format!("/guilds/{soiree}/members/me"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    untagged(&mut bob_socket, &bob).await;
    let (status, kicked) = server
        .delete(&format!("/guilds/{soiree}/members/{}", carol.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{kicked}");
    untagged(&mut carol_socket, &carol).await;
    let (status, banned) = server
        .put(
            &format!("/guilds/{soiree}/bans/{}", dave.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{banned}");
    untagged(&mut dave_socket, &dave).await;

    server.accept(&code, &bob).await;
    let (status, profile) = server.get("/users/@me/profile", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(profile["tag"].is_null(), "{profile}");
    let (status, _) = server.wear(&bob, Some(soiree)).await;
    assert_eq!(status, StatusCode::OK);
    tagged(&mut bob_socket, &bob, "SOIR").await;
    let (status, _) = server.delete(&tag_path, &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.delete(&tag_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    dispatch_where(&mut bob_socket, "GUILD_UPDATE", |data| {
        data.get("tag").is_some_and(Value::is_null)
    })
    .await;
    untagged(&mut bob_socket, &bob).await;
    assert!(server
        .audit_actions(&alice, soiree)
        .await
        .contains(&"guild_tag_delete".to_string()));
    let (status, cleared) = server.get(&tag_path, &bob).await;
    assert_eq!((status, cleared), (StatusCode::OK, Value::Null));
    let (status, _) = server.delete(&tag_path, &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.wear(&bob, Some(soiree)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    server.tag(&alice, soiree, "NUIT").await;
    let (status, _) = server.wear(&bob, Some(soiree)).await;
    assert_eq!(status, StatusCode::OK);
    tagged(&mut bob_socket, &bob, "NUIT").await;
    let (status, _) = server.wear(&bob, None).await;
    assert_eq!(status, StatusCode::OK);
    untagged(&mut bob_socket, &bob).await;
    let (status, _) = server.wear(&bob, Some(soiree)).await;
    assert_eq!(status, StatusCode::OK);
    tagged(&mut bob_socket, &bob, "NUIT").await;
    let (status, _) = server.delete(&format!("/guilds/{soiree}"), &alice).await;
    assert_eq!(status, StatusCode::OK);
    untagged(&mut bob_socket, &bob).await;
    server.finish().await;
}

#[tokio::test]
async fn tag_cards_reveal_nothing_of_private_servers_and_admins_reset_abusive_tags() {
    let server = spawn_server("cards").await;
    let alice = server.register("alice_card").await;
    let bob = server.register("bob_card").await;
    let eve = server.register("eve_card").await;
    let admin = server.admin("root_card").await;
    let (hidden, _) = server.guild(&alice, "Cercle fermé", &[&bob]).await;
    let (open, _) = server.guild(&alice, "Place publique", &[&bob]).await;
    let (bare, _) = server.guild(&alice, "Sans tag", &[]).await;
    server.tag(&alice, hidden, "PRIV").await;
    server.tag(&alice, open, "PUB").await;
    let (status, listed) = server
        .patch(
            &format!("/guilds/{open}/discovery"),
            &alice,
            json!({ "is_discoverable": true, "category": "gaming" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");

    let (status, private_card) = server
        .get(&format!("/guilds/{hidden}/tag-card"), &eve)
        .await;
    assert_eq!(status, StatusCode::OK, "{private_card}");
    assert_eq!(private_card["private"], true);
    assert_eq!(private_card["text"], "PRIV");
    let private_keys = keys(&private_card);
    assert_eq!(
        private_keys,
        ["badge", "color", "private", "text"]
            .into_iter()
            .map(str::to_string)
            .collect()
    );
    assert!(!private_card.to_string().contains("Cercle"));

    let (status, public_card) = server.get(&format!("/guilds/{open}/tag-card"), &eve).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(public_card["private"], false);
    assert_eq!(public_card["guild"]["name"], "Place publique");
    assert_eq!(public_card["guild"]["joinable"], true);
    assert_eq!(public_card["guild"]["member"], false);

    let (status, member_card) = server
        .get(&format!("/guilds/{hidden}/tag-card"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(member_card["guild"]["member"], true);
    assert_eq!(member_card["guild"]["joinable"], false);

    let (status, _) = server
        .put(
            &format!("/guilds/{open}/bans/{}", bob.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, banned_card) = server.get(&format!("/guilds/{open}/tag-card"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(banned_card["private"], true);
    assert_eq!(keys(&banned_card), private_keys);
    assert!(!banned_card.to_string().contains("Place"));

    let (status, _) = server.get(&format!("/guilds/{bare}/tag-card"), &eve).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.get("/guilds/424242/tag-card", &eve).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let mut bob_socket = connect_as(&server, &bob).await;
    let (status, _) = server.wear(&bob, Some(hidden)).await;
    assert_eq!(status, StatusCode::OK);
    tagged(&mut bob_socket, &bob, "PRIV").await;
    let reset = format!("/admin/guilds/{hidden}/tag");
    let (status, _) = server.delete(&reset, &alice).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, done) = server.delete(&reset, &admin).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    untagged(&mut bob_socket, &bob).await;
    assert!(server
        .audit_actions(&alice, hidden)
        .await
        .contains(&"guild_tag_delete".to_string()));
    let (status, _) = server.delete(&reset, &admin).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    server.finish().await;
}

#[tokio::test]
async fn cosmetic_ids_colors_and_server_overrides_are_validated_and_exported() {
    let server = spawn_server("cosmetics").await;
    let alice = server.register("alice_look").await;
    let bob = server.register("bob_look").await;
    let (soiree, code) = server.guild(&alice, "Soirée", &[&bob]).await;
    let own = "/users/@me/profile";

    let (status, legacy) = server
        .patch(
            own,
            &bob,
            json!({
                "avatar_decoration": "kitsune",
                "profile_effect": "fireflies",
                "nameplate": "koi",
                "theme": { "primary": "#FFFFFF", "accent": "#FFFF00" }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{legacy}");
    assert_eq!(legacy["avatar_decoration"], "kitsune");
    let (status, fresh) = server
        .patch(
            own,
            &bob,
            json!({
                "avatar_decoration": "orbit",
                "profile_effect": "confetti",
                "profile_frame": "gilded",
                "display_name_style": { "font": "serif", "color": "#FFFFFF", "gradient": "#FFFF00" }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{fresh}");
    assert_eq!(fresh["profile_frame"], "gilded");
    assert_eq!(fresh["display_name_style"]["font"], "serif");
    assert_eq!(fresh["display_name_style"]["gradient"], 0xFFFF00);
    assert_eq!(fresh["nameplate"], "koi");
    for body in [
        json!({ "avatar_decoration": "dragonfly" }),
        json!({ "profile_effect": "lava" }),
        json!({ "nameplate": "Koi" }),
        json!({ "profile_frame": "lace" }),
        json!({ "display_name_style": { "font": "comic" } }),
        json!({ "display_name_style": { "font": "mono", "color": "white" } }),
        json!({ "display_name_style": { "font": "mono", "color": "#FFF" } }),
        json!({ "display_name_style": { "font": "mono", "gradient": "#FFFF00" } }),
        json!({ "custom_decoration_id": "77" }),
    ] {
        let (status, refused) = server.patch(own, &bob, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body} {refused}");
    }
    let (status, refused) = server
        .patch(
            own,
            &bob,
            json!({ "theme": { "primary": "#GGGGGG", "accent": "#000000" } }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let (status, kept) = server.patch(own, &bob, json!({ "pronouns": "il" })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kept["profile_frame"], "gilded");
    let (status, reset) = server
        .patch(
            own,
            &bob,
            json!({ "profile_frame": null, "display_name_style": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(reset["profile_frame"].is_null() && reset["display_name_style"].is_null());
    assert_eq!(reset["avatar_decoration"], "orbit");

    let local = format!("/guilds/{soiree}/members/@me");
    let (status, overridden) = server
        .patch(
            &local,
            &bob,
            json!({
                "theme": { "primary": 1118481, "accent": 16711680 },
                "avatar_decoration": "laurel",
                "entrance_sound": { "builtin": "tada" }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{overridden}");
    assert_eq!(overridden["avatar_decoration"], "laurel");
    assert_eq!(overridden["entrance_sound"]["builtin"], "tada");
    let (status, global) = server.get(own, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(global["avatar_decoration"], "orbit");
    assert_eq!(global["theme"]["primary"], 0xFFFFFF);
    let (status, listed) = server
        .get(&format!("/guilds/{soiree}/member-profiles"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let seen = listed
        .as_array()
        .expect("profiles")
        .iter()
        .find(|profile| profile["user_id"] == bob.id.to_string())
        .expect("bob profile");
    assert_eq!(seen["avatar_decoration"], "laurel");
    assert!(seen.get("entrance_sound").is_none_or(Value::is_null));

    let response = server
        .client
        .get(format!("{}/users/@me/export", server.api()))
        .bearer_auth(&bob.token)
        .send()
        .await
        .expect("export");
    assert_eq!(response.status(), StatusCode::OK);
    let export: Value = response.json().await.expect("export json");
    let exported = export["guilds"]
        .as_array()
        .expect("exported guilds")
        .iter()
        .find(|guild| guild["name"] == "Soirée")
        .expect("soirée exported");
    assert_eq!(exported["server_profile"]["avatar_decoration"], "laurel");
    assert_eq!(
        exported["server_profile"]["entrance_sound"]["builtin"],
        "tada"
    );
    assert_eq!(export["showcase"]["avatar_decoration"], "orbit");

    let (status, _) = server
        .delete(&format!("/guilds/{soiree}/members/me"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    server.accept(&code, &bob).await;
    let (status, fresh_member) = server.get(&local, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        fresh_member["avatar_decoration"].is_null(),
        "{fresh_member}"
    );
    assert!(fresh_member["theme"].is_null());
    assert!(fresh_member
        .get("entrance_sound")
        .is_none_or(Value::is_null));
    server.finish().await;
}

#[tokio::test]
async fn admin_decorations_check_magic_bytes_size_rights_and_release_wearers() {
    let server = spawn_server("decorations").await;
    let alice = server.register("alice_deco").await;
    let bob = server.register("bob_deco").await;
    let admin = server.admin("root_deco").await;
    let upload = |name: &str, filename: &str, kind: &str, bytes: &[u8]| {
        multipart(&[("name", name)], Some((filename, kind, bytes)))
    };
    let moving = animation(96, 3);

    let (status, _) = server
        .form(
            "/admin/decorations",
            &bob,
            upload("Lune", "lune.gif", "image/gif", &moving),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let mut forged_gif = b"GIF89a".to_vec();
    forged_gif.extend_from_slice(&[16, 0, 16, 0]);
    forged_gif.extend_from_slice(b"<script>alert(1)</script>");
    for (filename, kind, bytes) in [
        ("faux.png", "image/png", b"<svg onload=alert(1)>".to_vec()),
        ("faux.gif", "image/gif", forged_gif),
        (
            "photo.png",
            "image/png",
            vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3],
        ),
        ("large.png", "image/png", png(600, 20)),
    ] {
        let (status, refused) = server
            .form(
                "/admin/decorations",
                &admin,
                upload("Faux", filename, kind, &bytes),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{filename} {refused}");
    }
    let mut heavy = b"\x89PNG\r\n\x1a\n".to_vec();
    heavy.resize(DECORATION_MAX_BYTES + 1, 7);
    let (status, _) = server
        .form(
            "/admin/decorations",
            &admin,
            upload("Lourd", "lourd.png", "image/png", &heavy),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    let (status, created) = server
        .form(
            "/admin/decorations",
            &admin,
            upload("Lune", "lune.gif", "image/gif", &moving),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["animated"], true);
    let decoration_id = id_of(&created["id"]);
    let image_url = created["url"].as_str().expect("url").to_string();
    let still_url = created["still_url"].as_str().expect("still").to_string();
    let (status, content_type, sniffing) = server.public(&image_url).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "image/gif");
    assert_eq!(sniffing, "nosniff");
    let (status, content_type, sniffing) = server.public(&still_url).await;
    assert_eq!(
        (status, content_type.as_str()),
        (StatusCode::OK, "image/png")
    );
    assert_eq!(sniffing, "nosniff");
    let (status, catalogue) = server.get("/decorations", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(catalogue.as_array().map(Vec::len), Some(1));
    let stored = server
        .files
        .join("emojis")
        .join(format!("deco{decoration_id}_gif"));
    assert!(stored.exists());

    let mut bob_socket = connect_as(&server, &bob).await;
    let (status, both) = server
        .patch(
            "/users/@me/profile",
            &bob,
            json!({ "avatar_decoration": "orbit", "custom_decoration_id": decoration_id }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{both}");
    let (status, _) = server
        .patch(
            "/users/@me/profile",
            &bob,
            json!({ "avatar_decoration": "orbit" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, worn) = server
        .patch(
            "/users/@me/profile",
            &bob,
            json!({ "custom_decoration_id": decoration_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{worn}");
    assert!(worn["avatar_decoration"].is_null());
    assert_eq!(worn["custom_decoration"]["url"], image_url);
    dispatch_where(&mut bob_socket, "USER_UPDATE", |data| {
        is_user(data, &bob) && data["cosmetics"]["custom_decoration"]["url"] == image_url
    })
    .await;

    let removal = format!("/admin/decorations/{decoration_id}");
    let (status, _) = server.delete(&removal, &alice).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.delete(&removal, &admin).await;
    assert_eq!(status, StatusCode::OK);
    dispatch_where(&mut bob_socket, "USER_UPDATE", |data| {
        is_user(data, &bob) && data["cosmetics"]["custom_decoration"].is_null()
    })
    .await;
    assert!(!stored.exists());
    let (status, _, _) = server.public(&image_url).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, log) = server.get("/admin/security-log", &admin).await;
    assert_eq!(status, StatusCode::OK, "{log}");
    let routes = log.to_string();
    assert!(routes.contains("/admin/decorations"), "{routes}");
    server.finish().await;
}

#[tokio::test]
async fn entrance_sounds_need_the_soundboard_right_their_own_sound_and_a_quiet_moment() {
    let server = spawn_server("entrance").await;
    let alice = server.register("alice_enter").await;
    let bob = server.register("bob_enter").await;
    let carol = server.register("carol_enter").await;
    let dave = server.register("dave_enter").await;
    let erin = server.register("erin_enter").await;
    let frank = server.register("frank_enter").await;
    let (salon, _) = server
        .guild(&alice, "Salon", &[&bob, &carol, &dave, &erin, &frank])
        .await;
    let (ailleurs, _) = server.guild(&frank, "Ailleurs", &[]).await;
    let voice = server.voice_channel(&alice, salon).await;
    let clip = wav(900);
    let (status, gong) = server
        .form(
            &format!("/guilds/{salon}/sounds"),
            &alice,
            multipart(
                &[("name", "Gong"), ("volume", "0.8")],
                Some(("gong.wav", "audio/wav", &clip)),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{gong}");
    let gong_id = id_of(&gong["id"]);
    let (status, secret) = server
        .form(
            &format!("/guilds/{ailleurs}/sounds"),
            &frank,
            multipart(
                &[("name", "Secret")],
                Some(("secret.wav", "audio/wav", &clip)),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{secret}");
    let secret_id = id_of(&secret["id"]);

    let own = "/users/@me/profile";
    for body in [
        json!({ "entrance_sound": { "sound_id": secret_id } }),
        json!({ "entrance_sound": { "builtin": "vuvuzela" } }),
        json!({ "entrance_sound": { "builtin": "chime", "sound_id": gong_id } }),
        json!({ "entrance_sound": {} }),
    ] {
        let (status, refused) = server.patch(own, &bob, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body} {refused}");
    }
    let local = format!("/guilds/{salon}/members/@me");
    let (status, refused) = server
        .patch(
            &local,
            &bob,
            json!({ "entrance_sound": { "sound_id": secret_id } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, global) = server
        .patch(
            own,
            &bob,
            json!({ "entrance_sound": { "builtin": "chime" } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{global}");
    assert_eq!(global["entrance_sound"]["builtin"], "chime");
    let (status, local_sound) = server
        .patch(
            &local,
            &bob,
            json!({ "entrance_sound": { "sound_id": gong_id } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{local_sound}");
    assert_eq!(local_sound["entrance_sound"]["name"], "Gong");
    let (status, seen) = server
        .get(&format!("/users/{}/profile", bob.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(seen["details"]
        .get("entrance_sound")
        .is_none_or(Value::is_null));
    for account in [&carol, &dave, &erin] {
        let (status, _) = server
            .patch(
                own,
                account,
                json!({ "entrance_sound": { "builtin": "tada" } }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }
    for (target, denied) in [(&carol, USE_SOUNDBOARD), (&dave, SPEAK)] {
        let (status, overwrite) = server
            .put(
                &format!("/channels/{voice}/permissions/{}", target.id),
                &alice,
                json!({ "type": 1, "allow": 0, "deny": denied }),
            )
            .await;
        assert!(status.is_success(), "{overwrite}");
    }

    let mut alice_socket = connect_as(&server, &alice).await;
    let mut frank_socket = connect_as(&server, &frank).await;
    server.join_voice(&alice, salon, voice).await;
    server.join_voice(&bob, salon, voice).await;
    let entrance = dispatch_where(&mut alice_socket, VOICE_SOUNDBOARD, |_| true).await;
    assert_eq!(entrance["entrance"], true);
    assert_eq!(entrance["user_id"], bob.id.to_string());
    assert_eq!(entrance["sound_id"], gong_id.to_string());
    let volume = entrance["volume"].as_f64().expect("volume");
    assert!((volume - 0.4).abs() < 1e-9, "{volume}");

    let (status, _) = server.post("/voice/leave", &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    server.join_voice(&bob, salon, voice).await;
    let (status, played) = server
        .post("/voice/soundboard", &bob, json!({ "builtin": "applause" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{played}");
    let next = dispatch_where(&mut alice_socket, VOICE_SOUNDBOARD, |_| true).await;
    assert_eq!(next["builtin"], "applause");
    assert!(next.get("entrance").is_none_or(|flag| flag == false));
    let outside = dispatch_where(&mut frank_socket, VOICE_SOUNDBOARD, |_| true).await;
    assert_eq!(outside["builtin"], "applause");

    server.join_voice(&carol, salon, voice).await;
    let (status, _) = server
        .post("/voice/soundboard", &carol, json!({ "builtin": "tada" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    server.join_voice(&dave, salon, voice).await;
    server.join_voice(&erin, salon, voice).await;
    let next = dispatch_where(&mut alice_socket, VOICE_SOUNDBOARD, |_| true).await;
    assert_eq!(next["entrance"], true);
    assert_eq!(next["user_id"], erin.id.to_string());
    assert_eq!(next["builtin"], "tada");
    assert!((next["volume"].as_f64().expect("volume") - 0.5).abs() < 1e-9);
    server.finish().await;
}

#[tokio::test]
async fn badge_order_and_visibility_persist_while_locked_badges_stay_first() {
    let server = spawn_server("badges").await;
    let alice = server.register("alice_badge").await;
    let bob = server.register("bob_badge").await;
    let (_, _) = server.guild(&alice, "Atelier", &[&bob]).await;
    rcord_db::repos::instance::set_admin_by_username(&server.state.db.pool, "bob_badge", true)
        .await
        .expect("promotion");
    let own = "/users/@me/profile";
    for layout in [
        json!({ "order": [], "hidden": ["instance_admin"] }),
        json!({ "order": ["bot"], "hidden": [] }),
        json!({ "order": ["pioneer", "pioneer"], "hidden": [] }),
        json!({ "order": ["sparkles"], "hidden": [] }),
    ] {
        let (status, refused) = server
            .patch(own, &bob, json!({ "badge_layout": layout.clone() }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{layout} {refused}");
    }
    let (status, before) = server
        .get(&format!("/users/{}/profile", bob.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let badges = |value: &Value| -> Vec<String> {
        value["details"]["badges"]
            .as_array()
            .expect("badges")
            .iter()
            .filter_map(|badge| badge.as_str().map(str::to_string))
            .collect()
    };
    assert!(badges(&before).contains(&"pioneer".to_string()), "{before}");
    let layout = json!({ "order": ["seniority", "pioneer"], "hidden": ["pioneer"] });
    let (status, saved) = server
        .patch(own, &bob, json!({ "badge_layout": layout.clone() }))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["badge_layout"], layout);
    let shown: Vec<&str> = saved["badges"]
        .as_array()
        .expect("own badges")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(shown.first(), Some(&"instance_admin"));
    assert!(shown.contains(&"pioneer"));
    let (status, after) = server
        .get(&format!("/users/{}/profile", bob.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let seen = badges(&after);
    assert!(!seen.contains(&"pioneer".to_string()), "{after}");
    assert_eq!(seen.first().map(String::as_str), Some("instance_admin"));
    assert!(after["details"]
        .get("badge_layout")
        .is_none_or(Value::is_null));
    let (status, reloaded) = server.get(own, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reloaded["badge_layout"], layout);
    let (status, cleared) = server
        .patch(
            own,
            &bob,
            json!({ "badge_layout": { "order": [], "hidden": [] } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(cleared["badge_layout"]["hidden"]
        .as_array()
        .is_some_and(Vec::is_empty));
    let (status, restored) = server
        .get(&format!("/users/{}/profile", bob.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(badges(&restored).contains(&"pioneer".to_string()));
    server.finish().await;
}
