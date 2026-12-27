use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{ImageFormat, Rgba, RgbaImage};
use rcord_db::Db;
use rcord_proto::e2ee::encode_base64url;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::api::embeds::EmbedService;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::gifs::GifProvider;
use rcord_server::state::AppState;
use rcord_server::storage::unfurl::{Network, Outbound};
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::io::Cursor;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j37 chat v2 et médias";
const BOUNDARY: &str = "rcord-j37-boundary";
const FORWARD_SEALED: i64 = 40077;
const STICKER_UNUSABLE: i64 = 40078;

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
}

struct Account {
    token: String,
    id: Snowflake,
    username: String,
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
        "rcord-e2e-j37-{label}-{}-{stamp}",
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

async fn spawn_server(label: &str, configure: impl FnOnce(&mut AppState)) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    state.http = Arc::new(HttpPolicy::default());
    state.embeds = Arc::new(EmbedService::new(Network::pinned([(
        "links.example",
        SocketAddr::from(([127, 0, 0, 1], 9)),
    )])));
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    configure(&mut state);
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
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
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

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, Some(&account.token), None)
            .await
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

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, Some(&account.token), None)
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
            username: username.to_string(),
        }
    }

    async fn room(&self, owner: &Account, members: &[&Account]) -> Room {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": "QG" })).await;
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

    async fn text_channel(&self, owner: &Account, guild: Snowflake, name: &str) -> Snowflake {
        let (status, created) = self
            .post(
                &format!("/guilds/{guild}/channels"),
                owner,
                json!({ "name": name, "kind": "text" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        id_of(&created["id"])
    }

    async fn befriend(&self, left: &Account, right: &Account) {
        let (status, asked) = self
            .post("/friends", left, json!({ "username": right.username }))
            .await;
        assert_eq!(status, StatusCode::OK, "{asked}");
        let (status, accepted) = self
            .put(&format!("/friends/{}", left.id), right, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{accepted}");
    }

    async fn dm(&self, from: &Account, to: &Account) -> Snowflake {
        let (status, opened) = self
            .post(
                "/dms",
                from,
                json!({ "recipient_ids": [to.id.to_string()] }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{opened}");
        id_of(&opened["id"])
    }

    async fn say(&self, account: &Account, channel: Snowflake, body: Value) -> Value {
        let (status, posted) = self
            .post(&format!("/channels/{channel}/messages"), account, body)
            .await;
        assert_eq!(status, StatusCode::OK, "{posted}");
        posted
    }

    async fn whisper(&self, account: &Account, dm: Snowflake, body: Value) -> Value {
        let (status, posted) = self
            .post(&format!("/dms/{dm}/messages"), account, body)
            .await;
        assert_eq!(status, StatusCode::OK, "{posted}");
        posted
    }

    async fn multipart_to(
        &self,
        path: &str,
        account: &Account,
        fields: &[(&str, String)],
        file: (&str, &str, &[u8]),
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url(path))
            .bearer_auth(&account.token)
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

    async fn public(&self, path: &str) -> (StatusCode, String, Vec<u8>) {
        let response = self
            .client
            .get(format!("{}{path}", self.http))
            .send()
            .await
            .expect("public request");
        let status = response.status();
        let kind = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let bytes = response.bytes().await.expect("public body").to_vec();
        (status, kind, bytes)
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

fn animation(width: u32, height: u32, frames: usize) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 30);
        encoder.set_repeat(Repeat::Infinite).expect("repeat");
        for index in 0..frames {
            let shade = u8::try_from(index * 70 % 256).expect("shade");
            let canvas = RgbaImage::from_fn(width, height, |x, _| {
                Rgba([shade, (x % 256) as u8, 90, 255])
            });
            encoder
                .encode_frame(image::Frame::from_parts(
                    canvas,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(80, 1),
                ))
                .expect("frame");
        }
    }
    out
}

fn still_png(width: u32, height: u32) -> Vec<u8> {
    let canvas = RgbaImage::from_fn(width, height, |x, y| Rgba([x as u8, y as u8, 120, 255]));
    let mut out = Cursor::new(Vec::new());
    canvas.write_to(&mut out, ImageFormat::Png).expect("png");
    out.into_inner()
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn animated_png(width: u32, height: u32) -> Vec<u8> {
    let still = still_png(width, height);
    let header_end = 8 + 8 + 13 + 4;
    let mut data = 1u32.to_be_bytes().to_vec();
    data.extend_from_slice(&0u32.to_be_bytes());
    let mut chunk = b"acTL".to_vec();
    chunk.extend_from_slice(&data);
    let mut out = still[..header_end].to_vec();
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&crc32(&chunk).to_be_bytes());
    out.extend_from_slice(&still[header_end..]);
    out
}

fn public_jwk(seed: u8) -> Value {
    json!({ "kty": "EC", "crv": "P-256", "x": encode_base64url(&[seed; 32]), "y": encode_base64url(&[seed.wrapping_add(1); 32]) })
}

#[tokio::test]
async fn reaction_details_list_every_reactor_and_only_moderators_clear_them() {
    let server = spawn_server("reactions", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, &[&bob, &carol]).await;
    let posted = server
        .say(
            &bob,
            room.general,
            json!({ "content": "qui aime les crêpes ?" }),
        )
        .await;
    let message = id_of(&posted["id"]);
    for (account, emoji) in [(&alice, "👍"), (&carol, "👍"), (&carol, "🎉")] {
        let (status, body) = server
            .put(
                &format!(
                    "/channels/{}/messages/{message}/reactions/{emoji}",
                    room.general
                ),
                account,
                json!({}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, details) = server
        .get(
            &format!("/channels/{}/messages/{message}/reactions", room.general),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{details}");
    let listed = details.as_array().expect("details");
    assert_eq!(listed.len(), 2);
    let thumbs = listed
        .iter()
        .find(|entry| entry["emoji"] == "👍")
        .expect("thumbs");
    assert_eq!(thumbs["count"], 2);
    let names: Vec<&str> = thumbs["users"]
        .as_array()
        .expect("users")
        .iter()
        .filter_map(|user| user["username"].as_str())
        .collect();
    assert!(
        names.contains(&"alice") && names.contains(&"carol"),
        "{names:?}"
    );
    let (status, frequent) = server.get("/users/@me/reactions/frequent", &carol).await;
    assert_eq!(status, StatusCode::OK, "{frequent}");
    assert_eq!(frequent["emojis"], json!(["🎉", "👍", "❤️"]));
    let (status, fresh) = server.get("/users/@me/reactions/frequent", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fresh["emojis"], json!(["👍", "❤️", "😂"]));

    let mut bob_ws = connect_as(&server, &bob).await;
    let (status, refused) = server
        .delete(
            &format!("/channels/{}/messages/{message}/reactions", room.general),
            &carol,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, cleared) = server
        .delete(
            &format!("/channels/{}/messages/{message}/reactions", room.general),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    let event = next_dispatch(&mut bob_ws, "MESSAGE_REACTION_REMOVE_ALL").await;
    assert_eq!(id_of(&event["message_id"]), message);
    assert_eq!(id_of(&event["channel_id"]), room.general);
    let (_, history) = server
        .get(&format!("/channels/{}/messages", room.general), &bob)
        .await;
    let shown = history
        .as_array()
        .expect("history")
        .iter()
        .find(|entry| id_of(&entry["id"]) == message)
        .expect("message");
    assert_eq!(shown["reactions"], json!([]));
    let (status, audit) = server
        .get(&format!("/guilds/{}/audit-logs", room.guild), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert!(
        audit.to_string().contains("message_reactions_clear"),
        "{audit}"
    );

    let dm = server.dm(&alice, &bob).await;
    let direct = server
        .whisper(&alice, dm, json!({ "content": "coucou" }))
        .await;
    let direct_id = id_of(&direct["id"]);
    let (status, _) = server
        .put(
            &format!("/dms/{dm}/messages/{direct_id}/reactions/🔥"),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, dm_details) = server
        .get(&format!("/dms/{dm}/messages/{direct_id}/reactions"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{dm_details}");
    assert_eq!(dm_details[0]["users"][0]["username"], "bob");
    let (status, _) = server
        .get(&format!("/dms/{dm}/messages/{direct_id}/reactions"), &carol)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    server.cleanup().await;
}

async fn mention_count(server: &TestServer, account: &Account, channel: Snowflake) -> i64 {
    let (status, states) = server.get("/read-states", account).await;
    assert_eq!(status, StatusCode::OK, "{states}");
    states
        .as_array()
        .expect("read states")
        .iter()
        .find(|entry| id_of(&entry["channel_id"]) == channel)
        .and_then(|entry| entry["mention_count"].as_i64())
        .unwrap_or(0)
}

#[tokio::test]
async fn replies_ping_their_author_only_when_asked() {
    let server = spawn_server("replies", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, &[&bob]).await;
    let original = server
        .say(
            &alice,
            room.general,
            json!({ "content": "réunion demain ?" }),
        )
        .await;
    let original_id = id_of(&original["id"]);
    let (status, _) = server
        .post(
            &format!("/channels/{}/ack", room.general),
            &alice,
            json!({ "message_id": original_id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let quiet = server
        .say(
            &bob,
            room.general,
            json!({ "content": "oui", "reply_to": original_id.to_string(), "mention_replied_user": false }),
        )
        .await;
    assert_eq!(quiet["mentions"], json!([]));
    assert_eq!(mention_count(&server, &alice, room.general).await, 0);
    let loud = server
        .say(
            &bob,
            room.general,
            json!({ "content": "à 10 h", "reply_to": original_id.to_string(), "mention_replied_user": true }),
        )
        .await;
    assert_eq!(loud["mentions"][0]["username"], "alice");
    assert_eq!(mention_count(&server, &alice, room.general).await, 1);
    let loud_id = id_of(&loud["id"]);
    let (status, edited) = server
        .patch(
            &format!("/channels/{}/messages/{loud_id}", room.general),
            &bob,
            json!({ "content": "à 11 h finalement" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["mentions"][0]["username"], "alice");
    let own = server
        .say(
            &alice,
            room.general,
            json!({ "content": "noté", "reply_to": original_id.to_string(), "mention_replied_user": true }),
        )
        .await;
    assert_eq!(own["mentions"], json!([]));

    let dm = server.dm(&alice, &bob).await;
    let first = server
        .whisper(&alice, dm, json!({ "content": "tu viens ?" }))
        .await;
    let first_id = id_of(&first["id"]);
    let quiet_dm = server
        .whisper(
            &bob,
            dm,
            json!({ "content": "peut-être", "reply_to": first_id.to_string() }),
        )
        .await;
    assert_eq!(quiet_dm["mentions"], json!([]));
    let loud_dm = server
        .whisper(
            &bob,
            dm,
            json!({ "content": "oui !", "reply_to": first_id.to_string(), "mention_replied_user": true }),
        )
        .await;
    assert_eq!(loud_dm["mentions"][0]["username"], "alice");
    server.cleanup().await;
}

#[tokio::test]
async fn forwards_reach_channels_and_dms_but_never_leave_or_enter_a_secret_conversation() {
    let server = spawn_server("forwards", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, &[&bob]).await;
    let other = server.text_channel(&alice, room.guild, "annonces").await;
    let source = server
        .say(
            &alice,
            room.general,
            json!({ "content": "rendez-vous @bob dans #general" }),
        )
        .await;
    let source_id = id_of(&source["id"]);
    let dm = server.dm(&bob, &alice).await;
    let (status, notes) = server
        .post("/users/@me/saved-channel", &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{notes}");
    let notes_id = id_of(&notes["id"]);
    let (status, targets) = server.get("/users/@me/forward-targets", &bob).await;
    assert_eq!(status, StatusCode::OK, "{targets}");
    let listed = targets.as_array().expect("targets");
    assert_eq!(listed[0]["saved_notes"], true);
    assert_eq!(id_of(&listed[0]["channel_id"]), notes_id);
    assert!(listed
        .iter()
        .any(|target| target["kind"] == "dm" && id_of(&target["channel_id"]) == dm));
    assert!(listed
        .iter()
        .any(|target| target["kind"] == "channel" && id_of(&target["channel_id"]) == other));

    let mut alice_ws = connect_as(&server, &alice).await;
    let (status, forwarded) = server
        .post(
            &format!("/channels/{}/messages/{source_id}/forward", room.general),
            &bob,
            json!({ "dm_id": dm.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{forwarded}");
    let delivered = &forwarded["dm_message"];
    assert_eq!(delivered["content"], "");
    assert_eq!(delivered["forwarded"]["kind"], "channel");
    assert_eq!(delivered["forwarded"]["author_name"], "alice");
    assert_eq!(
        delivered["forwarded"]["content"],
        "rendez-vous @bob dans #general"
    );
    assert_eq!(id_of(&delivered["forwarded"]["message_id"]), source_id);
    assert_eq!(delivered["mentions"], json!([]));
    let pushed = next_dispatch(&mut alice_ws, "DM_MESSAGE_CREATE").await;
    assert_eq!(pushed["message"]["forwarded"]["author_name"], "alice");
    let forwarded_id = id_of(&delivered["id"]);
    let (status, again) = server
        .post(
            &format!("/dms/{dm}/messages/{forwarded_id}/forward"),
            &alice,
            json!({ "channel_id": other.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["message"]["forwarded"]["kind"], "channel");
    assert_eq!(
        id_of(&again["message"]["forwarded"]["message_id"]),
        source_id
    );
    let (_, history) = server
        .get(&format!("/channels/{other}/messages"), &bob)
        .await;
    assert_eq!(
        history[0]["forwarded"]["content"],
        "rendez-vous @bob dans #general"
    );
    let (status, both) = server
        .post(
            &format!("/channels/{}/messages/{source_id}/forward", room.general),
            &bob,
            json!({ "dm_id": dm.to_string(), "channel_id": other.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{both}");
    let (status, padded) = server
        .post(
            &format!("/channels/{}/messages/{source_id}/forward", room.general),
            &bob,
            json!({ "channel_id": other.to_string(), "attachment_ids": ["123456"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{padded}");
    let fleeting = server
        .say(
            &alice,
            room.general,
            json!({ "content": "éphémère", "ttl_secs": 300 }),
        )
        .await;
    let (status, vanishing) = server
        .post(
            &format!(
                "/channels/{}/messages/{}/forward",
                room.general,
                id_of(&fleeting["id"])
            ),
            &bob,
            json!({ "channel_id": other.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{vanishing}");

    for (account, seed) in [(&alice, 3u8), (&bob, 5u8)] {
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
    let secret_id = id_of(&secret["id"]);
    let (status, out_of) = server
        .post(
            &format!("/dms/{secret_id}/messages/{source_id}/forward"),
            &alice,
            json!({ "channel_id": other.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{out_of}");
    assert_eq!(out_of["code"], FORWARD_SEALED);
    let (status, into) = server
        .post(
            &format!("/channels/{}/messages/{source_id}/forward", room.general),
            &alice,
            json!({ "dm_id": secret_id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{into}");
    assert_eq!(into["code"], FORWARD_SEALED);
    let (_, targets) = server.get("/users/@me/forward-targets", &alice).await;
    assert!(!targets
        .as_array()
        .expect("targets")
        .iter()
        .any(|target| id_of(&target["channel_id"]) == secret_id));
    server.cleanup().await;
}

#[tokio::test]
async fn marking_a_message_unread_rewinds_the_marker_and_tells_every_session() {
    let server = spawn_server("unread", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, &[&bob]).await;
    let mut ids = Vec::new();
    for text in ["un", "deux", "trois"] {
        let posted = server
            .say(&alice, room.general, json!({ "content": text }))
            .await;
        ids.push(id_of(&posted["id"]));
    }
    let (status, read) = server
        .post(&format!("/channels/{}/ack", room.general), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(id_of(&read["last_read_message_id"]), ids[2]);
    let mut bob_ws = connect_as(&server, &bob).await;
    let (status, rewound) = server
        .post(
            &format!("/channels/{}/messages/{}/unread", room.general, ids[1]),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rewound}");
    assert_eq!(rewound["manual"], true);
    assert_eq!(id_of(&rewound["last_read_message_id"]), ids[0]);
    let announced = next_dispatch(&mut bob_ws, "MESSAGE_ACK").await;
    assert_eq!(announced["manual"], true);
    assert_eq!(id_of(&announced["last_read_message_id"]), ids[0]);
    let (_, states) = server.get("/read-states", &bob).await;
    let state = states
        .as_array()
        .expect("states")
        .iter()
        .find(|entry| id_of(&entry["channel_id"]) == room.general)
        .expect("general state")
        .clone();
    assert_eq!(id_of(&state["last_read_message_id"]), ids[0]);
    assert!(state.get("manual").is_none());
    let (status, missing) = server
        .post(
            &format!("/channels/{}/messages/12345/unread", room.general),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");

    let dm = server.dm(&alice, &bob).await;
    let first = server.whisper(&alice, dm, json!({ "content": "a" })).await;
    server.whisper(&alice, dm, json!({ "content": "b" })).await;
    let (status, _) = server
        .post(&format!("/dms/{dm}/ack"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, unread) = server
        .post(
            &format!("/dms/{dm}/messages/{}/unread", id_of(&first["id"])),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{unread}");
    assert_eq!(unread["unread_count"], 2);
    assert_eq!(unread["manual"], true);
    server.cleanup().await;
}

#[tokio::test]
async fn server_stickers_follow_the_custom_emoji_rules() {
    let server = spawn_server("stickers", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, &[&bob]).await;
    server.befriend(&bob, &carol).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let path = format!("/guilds/{}/stickers", room.guild);
    let apng = animated_png(64, 64);
    let (status, created) = server
        .multipart_to(
            &path,
            &alice,
            &[
                ("name", "Chat content".into()),
                ("tags", "chat, joie".into()),
            ],
            ("chat.png", "image/png", &apng),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["format"], "apng");
    assert_eq!(created["tags"], "chat, joie");
    let sticker = id_of(&created["id"]);
    let update = next_dispatch(&mut bob_ws, "GUILD_STICKERS_UPDATE").await;
    assert_eq!(update["stickers"][0]["name"], "Chat content");
    let gif = animation(48, 48, 3);
    let (status, dancing) = server
        .multipart_to(
            &path,
            &alice,
            &[("name", "danse".into())],
            ("danse.gif", "image/gif", &gif),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{dancing}");
    assert_eq!(dancing["format"], "gif");
    let (status, refused) = server
        .multipart_to(
            &path,
            &bob,
            &[("name", "pirate".into())],
            ("p.gif", "image/gif", &gif),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let jpeg = [0xFF_u8, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F'];
    let (status, wrong) = server
        .multipart_to(
            &path,
            &alice,
            &[("name", "photo".into())],
            ("p.jpg", "image/jpeg", &jpeg),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
    let heavy = vec![0u8; 600 * 1024];
    let (status, _) = server
        .multipart_to(
            &path,
            &alice,
            &[("name", "lourd".into())],
            ("l.png", "image/png", &heavy),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, duplicate) = server
        .multipart_to(
            &path,
            &alice,
            &[("name", "CHAT content".into())],
            ("c.png", "image/png", &still_png(32, 32)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{duplicate}");

    let (status, served_kind, served) = server
        .public(&format!("/api/v1/stickers/{sticker}.png"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(served_kind, "image/png");
    assert_eq!(served, apng);
    let (status, _, _) = server
        .public(&format!("/api/v1/stickers/{sticker}.gif"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let posted = server
        .say(
            &bob,
            room.general,
            json!({ "content": "", "sticker_ids": [sticker.to_string()] }),
        )
        .await;
    assert_eq!(posted["stickers"][0]["name"], "Chat content");
    assert_eq!(
        posted["stickers"][0]["url"],
        format!("/api/v1/stickers/{sticker}.png")
    );
    let created_event = next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    assert_eq!(created_event["stickers"][0]["format"], "apng");
    let (status, too_many) = server
        .post(
            &format!("/channels/{}/messages", room.general),
            &bob,
            json!({ "content": "x", "sticker_ids": ["1", "2", "3", "4"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{too_many}");
    let with_carol = server.dm(&bob, &carol).await;
    let in_dm = server
        .whisper(
            &bob,
            with_carol,
            json!({ "sticker_ids": [sticker.to_string()] }),
        )
        .await;
    assert_eq!(in_dm["stickers"][0]["guild_id"], room.guild.to_string());
    let (status, outsider) = server
        .post(
            &format!("/dms/{with_carol}/messages"),
            &carol,
            json!({ "sticker_ids": [sticker.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outsider}");
    assert_eq!(outsider["code"], STICKER_UNUSABLE);
    let (status, mine) = server.get("/users/@me/stickers", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mine.as_array().map(Vec::len), Some(2));
    let (_, none) = server.get("/users/@me/stickers", &carol).await;
    assert_eq!(none, json!([]));
    let (status, renamed) = server
        .patch(
            &format!("{path}/{sticker}"),
            &alice,
            json!({ "name": "Chat ravi", "tags": "chat" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    assert_eq!(renamed["name"], "Chat ravi");
    let (status, _) = server
        .patch(
            &format!("{path}/{sticker}"),
            &bob,
            json!({ "name": "Autre" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.delete(&format!("{path}/{sticker}"), &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.delete(&format!("{path}/{sticker}"), &alice).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = server
        .public(&format!("/api/v1/stickers/{sticker}.png"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, history) = server
        .get(&format!("/channels/{}/messages", room.general), &bob)
        .await;
    assert!(history[0].get("stickers").is_none(), "{}", history[0]);
    let (_, audit) = server
        .get(&format!("/guilds/{}/audit-logs", room.guild), &alice)
        .await;
    let text = audit.to_string();
    assert!(
        text.contains("sticker_create")
            && text.contains("sticker_update")
            && text.contains("sticker_delete")
    );
    server.cleanup().await;
}

#[tokio::test]
async fn link_previews_are_skipped_in_angle_brackets_and_hidden_by_author_or_moderator() {
    let server = spawn_server("embeds", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, &[&bob, &carol]).await;
    let posted = server
        .say(
            &bob,
            room.general,
            json!({ "content": "regarde https://links.example/a et <https://links.example/b>" }),
        )
        .await;
    let message = id_of(&posted["id"]);
    let path = format!("/channels/{}/messages/{message}", room.general);
    let (status, refused) = server
        .patch(&path, &carol, json!({ "suppress_embeds": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, hidden) = server
        .patch(&path, &alice, json!({ "suppress_embeds": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden["embeds_suppressed"], true);
    let (status, shown) = server
        .patch(&path, &bob, json!({ "suppress_embeds": false }))
        .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert!(shown.get("embeds_suppressed").is_none());
    let (status, hidden) = server
        .patch(&path, &bob, json!({ "suppress_embeds": true }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(hidden["embeds_suppressed"], true);
    let (_, history) = server
        .get(&format!("/channels/{}/messages", room.general), &carol)
        .await;
    assert_eq!(history[0]["embeds_suppressed"], true);
    assert!(rcord_server::api::embeds::links_in(
        "regarde https://links.example/a et <https://links.example/b>",
        "127.0.0.1"
    )
    .iter()
    .all(|link| link.url.as_str() == "https://links.example/a"));
    server.cleanup().await;
}

async fn fake_giphy() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("giphy port");
    let addr = listener.local_addr().expect("giphy address");
    let clip = animation(20, 10, 2);
    let still = clip.clone();
    let app = Router::new()
        .route(
            "/v1/gifs/search",
            get(|| async {
                axum::Json(json!({
                    "data": [{
                        "id": "abc123",
                        "title": "Chat qui saute GIF",
                        "images": {
                            "original": { "url": "https://media0.giphy.com/media/abc123/giphy.gif", "width": "20", "height": "10" },
                            "fixed_width": { "url": "https://media0.giphy.com/media/abc123/200w.gif", "width": "20", "height": "10" }
                        }
                    }]
                }))
            }),
        )
        .route(
            "/media/abc123/giphy.gif",
            get(move || {
                let body = clip.clone();
                async move { ([(axum::http::header::CONTENT_TYPE, "image/gif")], body) }
            }),
        )
        .route(
            "/media/abc123/200w.gif",
            get(move || {
                let body = still.clone();
                async move { ([(axum::http::header::CONTENT_TYPE, "image/gif")], body) }
            }),
        );
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

#[tokio::test]
async fn gif_search_finds_shared_gifs_keeps_synced_favorites_and_proxies_the_provider() {
    let giphy = fake_giphy().await;
    let server = spawn_server("gifs", move |state| {
        state.outbound = Arc::new(Outbound::new(Network::pinned([
            ("api.giphy.com", giphy),
            ("media0.giphy.com", giphy),
        ])));
        state.gifs = Arc::new(GifProvider::giphy("cle-de-test"));
    })
    .await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, &[&bob]).await;
    let clip = animation(32, 24, 3);
    let (status, uploaded) = server
        .multipart_to(
            "/uploads",
            &alice,
            &[("channel_id", room.general.to_string())],
            ("chat-qui-danse.gif", "image/gif", &clip),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{uploaded}");
    let attachment = id_of(&uploaded["id"]);
    server
        .say(
            &alice,
            room.general,
            json!({ "content": "", "attachment_ids": [attachment.to_string()] }),
        )
        .await;
    let (status, found) = server.get("/gifs/search?q=danse", &bob).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["provider"], "giphy");
    let results = found["results"].as_array().expect("results");
    let shared = results
        .iter()
        .find(|entry| entry["source"] == "instance")
        .expect("instance gif");
    assert_eq!(id_of(&shared["attachment_id"]), attachment);
    assert_eq!(shared["title"], "chat-qui-danse");
    let provided = results
        .iter()
        .find(|entry| entry["source"] == "provider")
        .expect("provider gif");
    assert!(provided["url"]
        .as_str()
        .is_some_and(|url| url.starts_with("/api/v1/gifs/media/")));
    let (status, kind, bytes) = server
        .public(provided["url"].as_str().expect("proxy url"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kind, "image/gif");
    assert!(bytes.starts_with(b"GIF89a"));
    let (status, _, _) = server.public("/api/v1/gifs/media/00.00").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, hidden) = server.get("/gifs/search?q=danse", &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!hidden["results"]
        .as_array()
        .expect("carol results")
        .iter()
        .any(|entry| entry["source"] == "instance"));

    let mut bob_ws = connect_as(&server, &bob).await;
    let (status, added) = server
        .put(
            "/users/@me/gif-favorites",
            &bob,
            json!({ "attachment_id": attachment.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    assert_eq!(added[0]["available"], true);
    let synced = next_dispatch(&mut bob_ws, "GIF_FAVORITES_UPDATE").await;
    assert_eq!(synced["favorites"][0]["key"], format!("a{attachment}"));
    let (status, _) = server
        .put(
            "/users/@me/gif-favorites",
            &bob,
            json!({ "attachment_id": attachment.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(
            "/users/@me/gif-favorites",
            &carol,
            json!({ "attachment_id": attachment.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, with_provider) = server
        .put(
            "/users/@me/gif-favorites",
            &bob,
            json!({ "media": provided["media"], "title": "Chat qui saute", "width": 20, "height": 10 }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{with_provider}");
    let (status, forged) = server
        .put(
            "/users/@me/gif-favorites",
            &bob,
            json!({ "media": "68747470733a2f2f6576696c2e6578616d706c652f782e676966.00" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{forged}");
    let (status, listed) = server.get("/users/@me/gif-favorites", &bob).await;
    assert_eq!(status, StatusCode::OK);
    let entries = listed.as_array().expect("favorites");
    assert_eq!(entries.len(), 2);
    assert!(entries
        .iter()
        .any(|entry| entry["source"] == "provider" && entry["available"] == true));
    let (status, left) = server
        .delete(&format!("/users/@me/gif-favorites/a{attachment}"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{left}");
    assert_eq!(left.as_array().map(Vec::len), Some(1));
    let (status, _) = server
        .delete("/users/@me/gif-favorites/a1/../x", &bob)
        .await;
    assert_ne!(status, StatusCode::OK);
    server.cleanup().await;
}

#[tokio::test]
async fn a_forward_carries_the_files_of_its_source_and_no_other() {
    let server = spawn_server("fichiers", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, &[&bob]).await;
    let other = server.text_channel(&alice, room.guild, "annonces").await;
    let picture = |shade: u8| {
        let mut out = Cursor::new(Vec::new());
        RgbaImage::from_pixel(24, 16, Rgba([shade, 40, 90, 255]))
            .write_to(&mut out, ImageFormat::Png)
            .expect("a picture");
        out.into_inner()
    };
    let send = async |account: &Account, name: &str, kind: &str, bytes: &[u8]| {
        let fields = [("channel_id", room.general.to_string())];
        let (status, sent) = server
            .multipart_to("/uploads", account, &fields, (name, kind, bytes))
            .await;
        assert_eq!(status, StatusCode::OK, "{sent}");
        id_of(&sent["id"])
    };
    let text = b"le vrai texte".as_slice();
    let mine = [
        send(&alice, "vue.png", "image/png", &picture(200)).await,
        send(&alice, "note.txt", "text/plain", text).await,
    ];
    let source = server
        .say(
            &alice,
            room.general,
            json!({ "content": "deux fichiers", "attachment_ids": mine.map(|id| id.to_string()) }),
        )
        .await;
    let path = format!(
        "/channels/{}/messages/{}/forward",
        room.general,
        id_of(&source["id"])
    );
    for (name, bytes) in [
        ("faux.txt", text),
        ("note.txt", b"plus long que le vrai texte".as_slice()),
    ] {
        let foreign = send(&bob, name, "text/plain", bytes).await;
        let body =
            json!({ "channel_id": other.to_string(), "attachment_ids": [foreign.to_string()] });
        let (status, refused) = server.post(&path, &bob, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name}: {refused}");
    }
    let taken = json!({ "channel_id": other.to_string(), "attachment_ids": [mine[1].to_string()] });
    let (status, refused) = server.post(&path, &bob, taken).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let copies = [
        send(&bob, "vue.png", "image/png", &picture(10)).await,
        send(&bob, "note.txt", "text/plain", b"un faux texte").await,
    ];
    let body = json!({ "channel_id": other.to_string(), "attachment_ids": copies.map(|id| id.to_string()) });
    let (status, forwarded) = server.post(&path, &bob, body).await;
    assert_eq!(status, StatusCode::OK, "{forwarded}");
    let files = &forwarded["message"]["attachments"];
    assert_eq!(files.as_array().map(Vec::len), Some(2), "{files}");
    for place in ["url", "thumb_url"] {
        for index in 0..2 {
            let (Some(kept), Some(copied)) = (
                source["attachments"][index][place].as_str(),
                files[index][place].as_str(),
            ) else {
                continue;
            };
            let (_, _, expected) = server.public(kept).await;
            let (status, _, bytes) = server.public(copied).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(bytes, expected, "{place} of file {index}");
        }
    }
    let (status, _) = server
        .delete(
            &format!(
                "/channels/{}/messages/{}",
                room.general,
                id_of(&source["id"])
            ),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let kept = files[1]["url"].as_str().expect("a link");
    assert_eq!(server.public(kept).await.2, text, "the copy stays");
    server.cleanup().await;
}

#[tokio::test]
async fn a_signed_link_of_a_group_closes_when_someone_leaves_it() {
    let server = spawn_server("liens", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    for friend in [&bob, &carol] {
        server.befriend(&alice, friend).await;
    }
    let people = [bob.id.to_string(), carol.id.to_string()];
    let (status, group) = server
        .post("/dms", &alice, json!({ "recipient_ids": people }))
        .await;
    assert_eq!(status, StatusCode::OK, "{group}");
    let group = id_of(&group["id"]);
    let pair = server.dm(&alice, &bob).await;
    let mut links = Vec::new();
    for dm in [group, pair] {
        let (status, sent) = server
            .multipart_to(
                "/uploads",
                &alice,
                &[("dm_id", dm.to_string())],
                ("note.txt", "text/plain", b"pour nous"),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{sent}");
        let file = id_of(&sent["id"]).to_string();
        let message = server
            .whisper(
                &alice,
                dm,
                json!({ "content": "", "attachment_ids": [file] }),
            )
            .await;
        let link = message["attachments"][0]["url"].as_str().expect("a link");
        assert_eq!(server.public(link).await.0, StatusCode::OK);
        links.push(link.to_string());
    }
    let (status, gone) = server
        .delete(&format!("/dms/{group}/recipients/{}", carol.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    assert_ne!(server.public(&links[0]).await.0, StatusCode::OK);
    assert_eq!(server.public(&links[1]).await.0, StatusCode::OK);
    let (status, listed) = server.get(&format!("/dms/{group}/messages"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let fresh = listed
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|message| message["attachments"][0]["url"].as_str())
        .expect("a new link");
    assert_eq!(server.public(fresh).await.0, StatusCode::OK);
    server.cleanup().await;
}
