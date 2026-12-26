use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::voice::{SfuCommand, SfuReply};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use rcord_voice::engine::Engine;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const BOUNDARY: &str = "rcord-j50-boundary";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_VOICE_STATE_UPDATE: u64 = 4;
const OP_HELLO: u64 = 10;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const MANAGE_MESSAGES: u64 = 1 << 2;
const CONNECT: u64 = 1 << 3;
const SPEAK: u64 = 1 << 4;
const MUTE_MEMBERS: u64 = 1 << 5;
const MANAGE_CHANNELS: u64 = 1 << 7;
const KICK_MEMBERS: u64 = 1 << 9;
const BAN_MEMBERS: u64 = 1 << 10;
const ADMINISTRATOR: u64 = 1 << 11;
const ATTACH_FILES: u64 = 1 << 12;
const ADD_REACTIONS: u64 = 1 << 13;
const MODERATE_MEMBERS: u64 = 1 << 17;
const VIEW_AUDIT_LOG: u64 = 1 << 18;
const MANAGE_ROLES: u64 = 1 << 22;
const EVERYONE: u64 = VIEW_CHANNEL | SEND_MESSAGES | CONNECT | SPEAK | ATTACH_FILES | ADD_REACTIONS;
const INTENT_GUILDS: u64 = 1;
const INTENT_GUILD_VOICE_STATES: u64 = 1 << 7;
const INTENT_GUILD_MESSAGES: u64 = 1 << 9;
const INTENT_DIRECT_MESSAGES: u64 = 1 << 12;
const OPUS_20MS: [u8; 6] = [0xF8, 0xFF, 0xFE, 0x10, 0x20, 0x30];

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
    ws: String,
    client: Client,
    state: AppState,
    data_dir: PathBuf,
}

#[derive(Clone)]
struct Account {
    authorization: String,
    token: String,
    id: Snowflake,
}

struct Bot {
    account: Account,
    application_id: Snowflake,
}

fn test_config(name: &str, worker: u8, voice_control_addr: Option<SocketAddr>) -> Config {
    let data_dir = std::env::temp_dir().join(format!(
        "rcord-e2e-j50-{name}-{}-{worker}",
        std::process::id()
    ));
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: voice_control_addr.map(|addr| addr.to_string()),
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_sfu() -> SocketAddr {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let control = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("control socket");
    let control_addr = control.local_addr().expect("control address");
    tokio::spawn(rcord_voice::sfu::serve(
        media,
        control,
        Engine::new(SECRET, candidate),
        SECRET.to_owned(),
    ));
    control_addr
}

async fn spawn_server(name: &str, voice_control_addr: Option<SocketAddr>) -> TestServer {
    let worker = crate::common::next_worker();
    let config = test_config(name, worker, voice_control_addr);
    let data_dir = config.data_dir.clone();
    std::fs::create_dir_all(&config.attachment_dir).expect("attachment directory");
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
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
        ws: format!("ws://{addr}"),
        client: Client::new(),
        state,
        data_dir,
    }
}

fn png_bytes(shade: u8) -> Vec<u8> {
    let picture = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(8, 8, |x, y| {
        image::Rgb([(x * 30) as u8, (y * 30) as u8, shade])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, image::ImageFormat::Png)
        .expect("png");
    cursor.into_inner()
}

struct Part {
    name: String,
    filename: String,
    content_type: String,
    bytes: Vec<u8>,
}

fn part(index: usize, filename: &str, content_type: &str, bytes: Vec<u8>) -> Part {
    Part {
        name: format!("files[{index}]"),
        filename: filename.into(),
        content_type: content_type.into(),
        bytes,
    }
}

fn multipart(payload: &Value, parts: &[Part]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{payload}\r\n"
        )
        .as_bytes(),
    );
    for part in parts {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                part.name, part.filename, part.content_type
            )
            .as_bytes(),
        );
        body.extend_from_slice(&part.bytes);
        body.extend_from_slice(b"\r\n");
    }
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
            .json(&json!({ "username": username, "password": "j50 correct horse battery" }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            token,
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn raw(
        &self,
        method: Method,
        path: &str,
        authorization: Option<&str>,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(authorization) = authorization {
            request = request.header("Authorization", authorization);
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.raw(method, path, Some(&account.authorization), &[], body)
            .await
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

    async fn upload(
        &self,
        method: Method,
        path: &str,
        authorization: Option<&str>,
        payload: &Value,
        parts: &[Part],
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, self.url(path))
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(multipart(payload, parts));
        if let Some(authorization) = authorization {
            request = request.header("Authorization", authorization);
        }
        let response = request.send().await.expect("multipart request");
        let status = response.status();
        let text = response.text().await.expect("multipart body");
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

    async fn channel_of(&self, owner: &Account, guild_id: Snowflake, kind: &str) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{channels}");
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == kind)
            .and_then(|channel| channel["id"].snowflake())
            .expect("a channel of that kind")
    }

    async fn create_channel(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        kind: &str,
    ) -> Snowflake {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": kind }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{channel}");
        channel["id"].snowflake().expect("channel id")
    }

    async fn create_bot(&self, owner: &Account, name: &str) -> Bot {
        let (status, created) = self
            .post(
                "/applications",
                owner,
                json!({ "name": name, "description": "Robot communautaire" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        let token = created["token"].as_str().expect("bot token").to_string();
        Bot {
            account: Account {
                authorization: format!("Bot {token}"),
                token: format!("Bot {token}"),
                id: created["application"]["bot"]["id"]
                    .snowflake()
                    .expect("bot user id"),
            },
            application_id: created["application"]["id"]
                .snowflake()
                .expect("application id"),
        }
    }

    async fn install(&self, installer: &Account, bot: &Bot, guild_id: Snowflake, permissions: u64) {
        let (status, installed) = self
            .post(
                &format!("/applications/{}/install", bot.application_id),
                installer,
                json!({ "guild_id": guild_id, "permissions": permissions }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{installed}");
    }

    async fn intents(&self, owner: &Account, bot: &Bot, intents: u64) {
        let (status, updated) = self
            .put(
                &format!("/applications/{}/intents", bot.application_id),
                owner,
                json!({ "intents": intents }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{updated}");
    }

    async fn role(&self, owner: &Account, guild_id: Snowflake, spec: Value) -> Snowflake {
        let (status, role) = self
            .post(&format!("/guilds/{guild_id}/roles"), owner, spec)
            .await;
        assert_eq!(status, StatusCode::OK, "{role}");
        role["id"].snowflake().expect("role id")
    }

    async fn grant(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        member: Snowflake,
        role: Snowflake,
    ) {
        let (status, granted) = self
            .call(
                Method::PUT,
                &format!("/guilds/{guild_id}/members/{member}/roles/{role}"),
                owner,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{granted}");
    }

    async fn bot_role(&self, owner: &Account, guild_id: Snowflake, bot: &Bot) -> Snowflake {
        let (status, roles) = self
            .get(&format!("/guilds/{guild_id}/member-roles"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{roles}");
        roles
            .as_array()
            .expect("member roles")
            .iter()
            .find(|entry| entry["user_id"].snowflake() == Some(bot.account.id))
            .and_then(|entry| entry["role_ids"][0].snowflake())
            .expect("the managed role of the bot")
    }

    async fn cleanup(self) {
        let _ = tokio::fs::remove_dir_all(&self.data_dir).await;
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

async fn absent(
    socket: &mut Socket,
    event: &str,
    check: impl Fn(&Value) -> bool,
    period: Duration,
) -> bool {
    let deadline = tokio::time::Instant::now() + period;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return true;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => return true,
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

async fn open_gateway(server: &TestServer, token: &str) -> Socket {
    let (mut socket, _) = connect_async(format!("{}/gateway", server.ws))
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": token })).await;
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

fn interaction_path(interaction: &Value, rest: &str) -> String {
    format!(
        "/interactions/{}/{}/{rest}",
        interaction["id"].as_str().expect("interaction id"),
        interaction["token"].as_str().expect("interaction token")
    )
}

async fn answer(server: &TestServer, interaction: &Value, body: Value) -> (StatusCode, Value) {
    server
        .raw(
            Method::POST,
            &interaction_path(interaction, "callback"),
            None,
            &[],
            Some(body),
        )
        .await
}

fn command_id(registered: &Value, name: &str) -> Snowflake {
    registered
        .as_array()
        .expect("commands")
        .iter()
        .find(|command| command["name"] == name)
        .and_then(|command| command["id"].snowflake())
        .expect("command id")
}

#[tokio::test]
async fn user_and_message_menus_resolve_their_target_open_a_modal_and_respect_their_limits() {
    let server = spawn_server("menus", None).await;
    let alice = server.register("alice_menus_j50").await;
    let bob = server.register("bob_menus_j50").await;
    let carol = server.register("carol_menus_j50").await;
    let guild_id = server
        .create_guild(&alice, "Menus J50", &[&bob, &carol])
        .await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let bot = server.create_bot(&alice, "Sentinelle").await;
    server
        .install(
            &alice,
            &bot,
            guild_id,
            VIEW_CHANNEL | SEND_MESSAGES | ATTACH_FILES,
        )
        .await;
    server
        .intents(&alice, &bot, INTENT_GUILDS | INTENT_GUILD_MESSAGES)
        .await;
    let moderators = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Bannisseurs", "permissions": EVERYONE | BAN_MEMBERS, "position": 1 }),
        )
        .await;
    server.grant(&alice, guild_id, bob.id, moderators).await;
    let commands_path = format!(
        "/applications/{}/commands?guild_id={guild_id}",
        bot.application_id
    );
    let crowded: Vec<Value> = (0..6)
        .map(|index| json!({ "name": format!("Profil {index}"), "type": 2 }))
        .collect();
    let (status, refused) = server
        .put(&commands_path, &bot.account, Value::Array(crowded))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], 40105);
    let (status, described) = server
        .put(
            &commands_path,
            &bot.account,
            json!([{ "name": "Voir", "type": 2, "description": "interdit" }]),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{described}");
    let (status, registered) = server
        .put(
            &commands_path,
            &bot.account,
            json!([
                { "name": "Voir le profil", "type": 2 },
                { "name": "Bannir ce membre", "type": 2, "default_member_permissions": BAN_MEMBERS },
                { "name": "Citer", "type": 3 },
                { "name": "ping", "description": "Pong" },
                { "name": "ping", "type": 3 }
            ]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    let profile = command_id(&registered, "Voir le profil");
    let banish = command_id(&registered, "Bannir ce membre");
    let quote = command_id(&registered, "Citer");
    assert_eq!(
        registered
            .as_array()
            .expect("registered")
            .iter()
            .filter(|command| command["name"] == "ping")
            .count(),
        2,
        "a slash command and a message menu may share a name"
    );
    let (status, carol_view) = server
        .get(&format!("/guilds/{guild_id}/commands"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{carol_view}");
    let names: Vec<&str> = carol_view
        .as_array()
        .expect("commands")
        .iter()
        .filter_map(|command| command["name"].as_str())
        .collect();
    assert!(names.contains(&"Voir le profil"));
    assert!(!names.contains(&"Bannir ce membre"), "{names:?}");
    let (_, bob_view) = server
        .get(&format!("/guilds/{guild_id}/commands"), &bob)
        .await;
    assert!(bob_view
        .as_array()
        .expect("commands")
        .iter()
        .any(|command| command["name"] == "Bannir ce membre" && command["type"] == 2));
    let (status, hidden) = server
        .post(
            "/interactions",
            &carol,
            json!({ "type": "user_command", "channel_id": general, "command_id": banish, "target_id": bob.id }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{hidden}");
    let (status, slash_as_menu) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": general, "command_id": profile }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{slash_as_menu}");

    let mut gateway = open_gateway(&server, &bot.account.token).await;
    let mut bob_socket = open_gateway(&server, &bob.token).await;
    let (status, accepted) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "user_command", "channel_id": general, "command_id": profile, "target_id": carol.id }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    assert_eq!(accepted["deadline_ms"], 3000);
    let created = dispatch_where(&mut gateway, "INTERACTION_CREATE", |data| {
        data["data"]["type"] == "user_command"
    })
    .await;
    let carol_key = carol.id.to_string();
    assert_eq!(created["data"]["target_id"].snowflake(), Some(carol.id));
    assert_eq!(created["data"]["name"], "Voir le profil");
    assert_eq!(
        created["data"]["resolved"]["users"][&carol_key]["username"],
        "carol_menus_j50"
    );
    assert!(created["data"]["resolved"]["members"][&carol_key]["permissions"].is_u64());
    let (status, modal) = answer(
        &server,
        &created,
        json!({ "type": "modal", "data": {
            "custom_id": "note",
            "title": "Note de modération",
            "components": [
                { "custom_id": "raison", "label": "Raison", "style": "paragraph", "min_length": 3 }
            ]
        } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{modal}");
    let opened = dispatch_where(&mut bob_socket, "INTERACTION_MODAL_CREATE", |data| {
        data["custom_id"] == "note"
    })
    .await;
    let (status, submitted) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "modal_submit", "modal_id": opened["id"], "values": [
                { "custom_id": "raison", "value": "Pseudonyme à revoir" }
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{submitted}");
    let submission = dispatch_where(&mut gateway, "INTERACTION_CREATE", |data| {
        data["data"]["type"] == "modal_submit"
    })
    .await;
    assert_eq!(
        submission["data"]["fields"][0]["value"],
        "Pseudonyme à revoir"
    );
    let (status, nested) = answer(
        &server,
        &submission,
        json!({ "type": "modal", "data": {
            "custom_id": "encore",
            "title": "Encore",
            "components": [{ "custom_id": "x", "label": "X", "style": "short" }]
        } }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{nested}");
    let (status, thanked) = answer(
        &server,
        &submission,
        json!({ "type": "channel_message", "data": { "content": "Note enregistrée.", "ephemeral": true } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{thanked}");

    let (status, posted) = server
        .upload(
            Method::POST,
            &format!("/channels/{general}/messages"),
            Some(&bot.account.authorization),
            &json!({ "content": "Affiche du tournoi" }),
            &[part(0, "affiche.png", "image/png", png_bytes(40))],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let poster = posted["id"].snowflake().expect("message id");
    let (status, accepted) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "message_command", "channel_id": general, "command_id": quote, "target_id": poster }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let quoted = dispatch_where(&mut gateway, "INTERACTION_CREATE", |data| {
        data["data"]["type"] == "message_command"
    })
    .await;
    let poster_key = poster.to_string();
    let resolved = &quoted["data"]["resolved"];
    assert_eq!(
        resolved["messages"][&poster_key]["content"],
        "Affiche du tournoi"
    );
    assert_eq!(
        resolved["messages"][&poster_key]["attachments"][0]["filename"],
        "affiche.png"
    );
    assert_eq!(resolved["users"][bot.account.id.to_string()]["bot"], true);
    let (status, deferred) = answer(
        &server,
        &quoted,
        json!({ "type": "deferred_channel_message" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{deferred}");
    let (status, followed) = server
        .raw(
            Method::POST,
            &interaction_path(&quoted, "followups"),
            None,
            &[],
            Some(json!({ "content": "> Affiche du tournoi" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{followed}");

    let (status, _) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "message_command", "channel_id": general, "command_id": quote, "target_id": poster }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let late = dispatch_where(&mut gateway, "INTERACTION_CREATE", |data| {
        data["data"]["type"] == "message_command"
    })
    .await;
    tokio::time::sleep(Duration::from_millis(3_300)).await;
    let (status, expired) = answer(
        &server,
        &late,
        json!({ "type": "channel_message", "data": { "content": "trop tard" } }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{expired}");
    server.cleanup().await;
}

#[tokio::test]
async fn bots_send_files_with_alt_text_and_embeds_under_the_upload_rules() {
    let server = spawn_server("files", None).await;
    let alice = server.register("alice_files_j50").await;
    let bob = server.register("bob_files_j50").await;
    let guild_id = server.create_guild(&alice, "Fichiers J50", &[&bob]).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let bot = server.create_bot(&alice, "Galerie").await;
    server
        .install(
            &alice,
            &bot,
            guild_id,
            VIEW_CHANNEL | SEND_MESSAGES | ATTACH_FILES,
        )
        .await;
    let path = format!("/channels/{general}/messages");
    let (status, sent) = server
        .upload(
            Method::POST,
            &path,
            Some(&bot.account.authorization),
            &json!({
                "content": "Trois fichiers",
                "embeds": [{ "title": "Galerie", "image": { "url": "attachment://chat.png" } }],
                "attachments": [
                    { "id": 0, "description": "Un chat roux sur un coussin" },
                    { "id": 1, "filename": "renomme.png", "spoiler": true },
                    { "id": 2 }
                ]
            }),
            &[
                part(0, "chat.png", "image/png", png_bytes(10)),
                part(1, "../../etc/passwd.png", "image/png", png_bytes(200)),
                part(
                    2,
                    "notes.html",
                    "text/html",
                    b"<script>alert(1)</script>".to_vec(),
                ),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let files = sent["attachments"].as_array().expect("attachments");
    assert_eq!(files.len(), 3);
    let chat = files
        .iter()
        .find(|file| file["filename"] == "chat.png")
        .expect("chat");
    assert_eq!(chat["description"], "Un chat roux sur un coussin");
    assert_eq!(chat["content_type"], "image/png");
    assert!(chat["url"]
        .as_str()
        .expect("url")
        .starts_with("/api/v1/attachments/"));
    let renamed = files
        .iter()
        .find(|file| file["filename"] == "renomme.png")
        .expect("renamed");
    assert_eq!(renamed["spoiler"], true);
    let notes = files
        .iter()
        .find(|file| file["filename"] == "notes.html")
        .expect("notes");
    assert_ne!(
        notes["content_type"], "text/html",
        "the type comes from the bytes"
    );
    assert_eq!(sent["app"]["embeds"][0]["image"]["url"], chat["url"]);
    let (status, listed) = server.get(&format!("{path}?limit=5"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let seen = listed
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["id"] == sent["id"])
        .expect("posted message");
    let image_url = seen["app"]["embeds"][0]["image"]["url"]
        .as_str()
        .expect("embed image")
        .to_string();
    assert!(image_url.starts_with("/api/v1/attachments/"), "{image_url}");
    let downloaded = server
        .client
        .get(format!("{}{image_url}", server.http))
        .header("Authorization", &bob.authorization)
        .send()
        .await
        .expect("download");
    assert_eq!(downloaded.status(), StatusCode::OK);

    let (status, refused) = server
        .upload(
            Method::POST,
            &path,
            Some(&bot.account.authorization),
            &json!({ "embeds": [{ "image": { "url": "attachment://notes.html" } }] }),
            &[part(0, "notes.html", "text/html", b"<b>texte</b>".to_vec())],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], 40109);
    let (status, dangling) = server
        .post(
            &path,
            &bot.account,
            json!({ "embeds": [{ "image": { "url": "attachment://absent.png" } }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{dangling}");
    assert_eq!(dangling["code"], 40109);
    let eleven: Vec<Part> = (0..11)
        .map(|index| part(index, &format!("f{index}.txt"), "text/plain", b"x".to_vec()))
        .collect();
    let (status, crowded) = server
        .upload(
            Method::POST,
            &path,
            Some(&bot.account.authorization),
            &json!({ "content": "onze" }),
            &eleven,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{crowded}");
    assert_eq!(crowded["code"], 40110);
    let (status, human) = server
        .upload(
            Method::POST,
            &path,
            Some(&bob.authorization),
            &json!({ "content": "humain" }),
            &[part(0, "a.txt", "text/plain", b"a".to_vec())],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{human}");
    let (status, privileged) = server
        .upload(
            Method::POST,
            &path,
            Some(&bot.account.authorization),
            &json!({ "content": "élévation", "is_admin": true }),
            &[part(0, "a.txt", "text/plain", b"a".to_vec())],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{privileged}");
    assert_eq!(privileged["code"], 40060);

    let message_id = sent["id"].snowflake().expect("message id");
    let kept = chat["id"].as_str().expect("chat id").to_string();
    let mut watcher = open_gateway(&server, &bob.token).await;
    let (status, edited) = server
        .upload(
            Method::PATCH,
            &format!("{path}/{message_id}"),
            Some(&bot.account.authorization),
            &json!({
                "content": "Deux fichiers",
                "attachments": [{ "id": kept }, { "id": 0, "description": "Nouveau plan" }]
            }),
            &[part(0, "plan.png", "image/png", png_bytes(90))],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    let mut names: Vec<&str> = edited["attachments"]
        .as_array()
        .expect("edited attachments")
        .iter()
        .filter_map(|file| file["filename"].as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["chat.png", "plan.png"]);
    let wanted = message_id.to_string();
    let live = dispatch_where(&mut watcher, "MESSAGE_UPDATE", |data| {
        data["id"] == wanted.as_str()
    })
    .await;
    let mut shown: Vec<&str> = live["attachments"]
        .as_array()
        .expect("the update carries the files it changed")
        .iter()
        .filter_map(|file| file["filename"].as_str())
        .collect();
    shown.sort_unstable();
    assert_eq!(shown, ["chat.png", "plan.png"]);
    assert!(live["attachments"][0]["url"]
        .as_str()
        .is_some_and(|url| url.contains("sig=")));
    let (status, reworded) = server
        .patch(
            &format!("{path}/{message_id}"),
            &bot.account,
            json!({ "content": "Deux fichiers, texte revu" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reworded}");
    assert_eq!(
        reworded["attachments"].as_array().map(Vec::len),
        Some(2),
        "{reworded}"
    );
    let text_only = dispatch_where(&mut watcher, "MESSAGE_UPDATE", |data| {
        data["content"] == "Deux fichiers, texte revu"
    })
    .await;
    assert!(
        text_only.get("attachments").is_none(),
        "an edit that leaves the files alone does not resend them: {text_only}"
    );

    let (status, registered) = server
        .put(
            &format!(
                "/applications/{}/commands?guild_id={guild_id}",
                bot.application_id
            ),
            &bot.account,
            json!([{ "name": "photo", "description": "Envoie une photo" }]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    let photo = command_id(&registered, "photo");
    let mut gateway = open_gateway(&server, &bot.account.token).await;
    for ephemeral in [true, false] {
        let (status, accepted) = server
            .post(
                "/interactions",
                &bob,
                json!({ "type": "command", "channel_id": general, "command_id": photo }),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
        let created = dispatch_where(&mut gateway, "INTERACTION_CREATE", |data| {
            data["data"]["name"] == "photo"
        })
        .await;
        let (status, replied) = server
            .upload(
                Method::POST,
                &interaction_path(&created, "callback"),
                None,
                &json!({ "type": "channel_message", "data": { "content": "Voici", "ephemeral": ephemeral } }),
                &[part(0, "photo.png", "image/png", png_bytes(150))],
            )
            .await;
        if ephemeral {
            assert_eq!(status, StatusCode::BAD_REQUEST, "{replied}");
            assert_eq!(replied["code"], 40111);
        } else {
            assert_eq!(status, StatusCode::OK, "{replied}");
            assert_eq!(replied["attachments"][0]["filename"], "photo.png");
            assert_eq!(replied["app"]["interaction"]["name"], "photo");
        }
    }
    server.cleanup().await;
}

#[tokio::test]
async fn bots_open_direct_messages_only_where_members_allow_them() {
    let server = spawn_server("dms", None).await;
    let alice = server.register("alice_dms_j50").await;
    let bob = server.register("bob_dms_j50").await;
    let carol = server.register("carol_dms_j50").await;
    let dave = server.register("dave_dms_j50").await;
    let stranger = server.register("eve_dms_j50").await;
    let guild_id = server
        .create_guild(&alice, "MP J50", &[&bob, &carol, &dave])
        .await;
    let bot = server.create_bot(&alice, "Messager").await;
    server
        .install(&alice, &bot, guild_id, VIEW_CHANNEL | SEND_MESSAGES)
        .await;
    server
        .intents(&alice, &bot, INTENT_GUILDS | INTENT_DIRECT_MESSAGES)
        .await;
    let mut bob_socket = open_gateway(&server, &bob.token).await;
    let (status, opened) = server
        .post(
            "/users/@me/channels",
            &bot.account,
            json!({ "recipient_id": bob.id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{opened}");
    let dm_id = opened["id"].snowflake().expect("dm id");
    let (status, again) = server
        .post(
            "/users/@me/channels",
            &bot.account,
            json!({ "recipient_id": bob.id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(
        again["id"].snowflake(),
        Some(dm_id),
        "the conversation is reused"
    );
    let (status, sent) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &bot.account,
            json!({ "content": "Bienvenue sur le serveur !" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let delivered = dispatch_where(&mut bob_socket, "DM_MESSAGE_CREATE", |data| {
        data["message"]["content"] == "Bienvenue sur le serveur !"
    })
    .await;
    assert_eq!(
        delivered["message"]["author_id"].snowflake(),
        Some(bot.account.id)
    );
    assert!(delivered["channel"]["recipients"]
        .as_array()
        .expect("recipients")
        .iter()
        .any(
            |recipient| recipient["id"].snowflake() == Some(bot.account.id)
                && recipient["bot"] == true
        ));
    let (status, burst) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &bot.account,
            json!({ "content": "trop vite" }),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{burst}");
    let (status, replied) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &bob,
            json!({ "content": "merci" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{replied}");
    assert_eq!(replied["code"], 40048);

    let (status, foreign) = server
        .post(
            "/users/@me/channels",
            &bot.account,
            json!({ "recipient_id": stranger.id }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{foreign}");
    assert_eq!(foreign["code"], 40106);
    let (status, blocked) = server
        .call(
            Method::PUT,
            &format!("/friends/{}/block", bot.account.id),
            &carol,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{blocked}");
    let (status, refused) = server
        .post(
            "/users/@me/channels",
            &bot.account,
            json!({ "recipient_id": carol.id }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], 40107);
    let (status, closed) = server
        .patch(
            "/users/@me/settings",
            &dave,
            json!({ "ui": { "dm_privacy": "friends_only" } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    let (status, private) = server
        .post(
            "/users/@me/channels",
            &bot.account,
            json!({ "recipient_id": dave.id }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{private}");
    assert_eq!(private["code"], 40108);
    let (status, blocked_bob) = server
        .call(
            Method::PUT,
            &format!("/friends/{}/block", bot.account.id),
            &bob,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{blocked_bob}");
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    let (status, silenced) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &bot.account,
            json!({ "content": "encore moi" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{silenced}");
    assert_eq!(silenced["code"], 40107);
    let (status, limited) = server
        .post(
            "/users/@me/channels",
            &bot.account,
            json!({ "recipient_id": alice.id }),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{limited}");
    server.cleanup().await;
}

#[tokio::test]
async fn overwrites_follow_discord_anti_escalation_and_hide_the_channel_from_who_loses_it() {
    let server = spawn_server("overwrites", None).await;
    let alice = server.register("alice_perms_j50").await;
    let bob = server.register("bob_perms_j50").await;
    let guild_id = server.create_guild(&alice, "Salons J50", &[&bob]).await;
    let secret = server
        .create_channel(&alice, guild_id, "coulisses", "text")
        .await;
    let bot = server.create_bot(&alice, "Portier").await;
    server
        .install(
            &alice,
            &bot,
            guild_id,
            VIEW_CHANNEL | SEND_MESSAGES | MANAGE_ROLES | MANAGE_MESSAGES,
        )
        .await;
    let bot_role = server.bot_role(&alice, guild_id, &bot).await;
    let (status, raised) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{bot_role}"),
            &alice,
            json!({ "position": 5 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{raised}");
    let above = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Direction", "permissions": EVERYONE, "position": 9 }),
        )
        .await;
    let below = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Invités", "permissions": EVERYONE, "position": 1 }),
        )
        .await;
    let permissions = |target: Snowflake| format!("/channels/{secret}/permissions/{target}");
    let (status, not_held) = server
        .put(
            &permissions(below),
            &bot.account,
            json!({ "type": 0, "allow": MUTE_MEMBERS, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{not_held}");
    assert_eq!(not_held["code"], 40112);
    let (status, delegated) = server
        .put(
            &permissions(below),
            &bot.account,
            json!({ "type": 0, "allow": MANAGE_ROLES, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{delegated}");
    assert_eq!(delegated["code"], 40113);
    let (status, higher) = server
        .put(
            &permissions(above),
            &bot.account,
            json!({ "type": 0, "allow": 0, "deny": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{higher}");
    assert_eq!(higher["code"], 40114);
    let (status, kind) = server
        .put(
            &permissions(below),
            &bot.account,
            json!({ "type": 7, "allow": 0, "deny": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{kind}");
    let (status, muted) = server
        .put(
            &permissions(below),
            &bot.account,
            json!({ "type": 0, "allow": 0, "deny": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{muted}");
    assert_eq!(muted["type"], 0);
    assert_eq!(muted["deny"], SEND_MESSAGES);
    let (status, shown) = server.get(&format!("/channels/{secret}"), &alice).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert!(shown["permission_overwrites"]
        .as_array()
        .expect("overwrites in the channel object")
        .iter()
        .any(|overwrite| overwrite["id"].snowflake() == Some(below)
            && overwrite["deny"] == SEND_MESSAGES));

    let mut bob_socket = open_gateway(&server, &bob.token).await;
    let (_, before) = server
        .get(&format!("/guilds/{guild_id}/channels"), &bob)
        .await;
    assert!(before
        .as_array()
        .expect("channels")
        .iter()
        .any(|channel| channel["id"].snowflake() == Some(secret)));
    let (status, hidden) = server
        .raw(
            Method::PUT,
            &permissions(bob.id),
            Some(&bot.account.authorization),
            &[("X-Audit-Log-Reason", "Acc%C3%A8s%20retir%C3%A9")],
            Some(json!({ "type": 1, "allow": 0, "deny": VIEW_CHANNEL })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    dispatch_where(&mut bob_socket, "CHANNEL_OVERWRITE_UPDATE", |data| {
        data["channel_id"].snowflake() == Some(secret)
    })
    .await;
    let (_, after) = server
        .get(&format!("/guilds/{guild_id}/channels"), &bob)
        .await;
    assert!(
        !after
            .as_array()
            .expect("channels")
            .iter()
            .any(|channel| channel["id"].snowflake() == Some(secret)),
        "the channel leaves the list of whoever loses VIEW_CHANNEL"
    );
    let (status, _) = server
        .get(&format!("/channels/{secret}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, posted) = server
        .post(
            &format!("/channels/{secret}/messages"),
            &alice,
            json!({ "content": "réunion privée" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    assert!(
        absent(
            &mut bob_socket,
            "MESSAGE_CREATE",
            |data| data["channel_id"].snowflake() == Some(secret),
            Duration::from_millis(500)
        )
        .await
    );
    let (status, audit) = server
        .get(
            &format!("/guilds/{guild_id}/audit-logs?action_type=overwrite_create&limit=10"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    let entries = audit["entries"].as_array().expect("entries");
    assert!(entries.iter().any(|entry| entry["reason"] == "Accès retiré"
        && entry["actor_id"].snowflake() == Some(bot.account.id)));
    let (status, removed) = server.delete(&permissions(bob.id), &bot.account).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{removed}");
    let (_, restored) = server
        .get(&format!("/guilds/{guild_id}/channels"), &bob)
        .await;
    assert!(restored
        .as_array()
        .expect("channels")
        .iter()
        .any(|channel| channel["id"].snowflake() == Some(secret)));
    let (status, deleted) = server
        .get(
            &format!("/guilds/{guild_id}/audit-logs?action_type=overwrite_delete"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert_eq!(deleted["entries"].as_array().map(Vec::len), Some(1));

    let staff = server
        .create_channel(&alice, guild_id, "equipe", "text")
        .await;
    let (status, locked) = server
        .put(
            &format!("/channels/{staff}/permissions/{guild_id}"),
            &alice,
            json!({ "type": 0, "allow": 0, "deny": VIEW_CHANNEL }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{locked}");
    let carol = server.register("carol_perms_j50").await;
    let mut carol_socket = open_gateway(&server, &carol.token).await;
    let (status, invite) = server
        .post(&format!("/guilds/{guild_id}/invites"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{invite}");
    let code = invite["code"].as_str().expect("invite code").to_string();
    let (status, joined) = server
        .post(&format!("/invites/{code}"), &carol, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let created = dispatch_where(&mut carol_socket, "GUILD_CREATE", |data| {
        data["guild"]["id"].snowflake() == Some(guild_id)
    })
    .await;
    let arrived: Vec<Option<Snowflake>> = created["channels"]
        .as_array()
        .expect("channels of the new member")
        .iter()
        .map(|channel| channel["id"].snowflake())
        .collect();
    assert!(!arrived.is_empty());
    assert!(
        !arrived.contains(&Some(staff)),
        "a newcomer never receives a channel hidden from @everyone"
    );
    let (_, listed) = server
        .get(&format!("/guilds/{guild_id}/channels"), &carol)
        .await;
    assert!(listed
        .as_array()
        .expect("channels")
        .iter()
        .all(|channel| channel["id"].snowflake() != Some(staff)));
    server.cleanup().await;
}

#[tokio::test]
async fn timeouts_take_any_duration_up_to_28_days_and_spare_administrators() {
    let server = spawn_server("timeouts", None).await;
    let alice = server.register("alice_timeout_j50").await;
    let bob = server.register("bob_timeout_j50").await;
    let carol = server.register("carol_timeout_j50").await;
    let guild_id = server
        .create_guild(&alice, "Exclusions J50", &[&bob, &carol])
        .await;
    let bot = server.create_bot(&alice, "Arbitre").await;
    server
        .install(&alice, &bot, guild_id, VIEW_CHANNEL | MODERATE_MEMBERS)
        .await;
    let bot_role = server.bot_role(&alice, guild_id, &bot).await;
    let (status, raised) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{bot_role}"),
            &alice,
            json!({ "position": 5 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{raised}");
    let admins = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Admins", "permissions": ADMINISTRATOR, "position": 1 }),
        )
        .await;
    server.grant(&alice, guild_id, carol.id, admins).await;
    let timeout = |member: Snowflake| format!("/guilds/{guild_id}/members/{member}/timeout");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default();
    let (status, short) = server
        .patch(
            &timeout(bob.id),
            &bot.account,
            json!({ "duration_secs": 15 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{short}");
    let until = short["communication_disabled_until"]
        .as_i64()
        .expect("until");
    assert!((now + 14..=now + 17).contains(&until), "{short}");
    let (status, week) = server
        .patch(
            &timeout(bob.id),
            &bot.account,
            json!({ "duration_secs": 604_800, "reason": "Une semaine" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{week}");
    let until = week["communication_disabled_until"]
        .as_i64()
        .expect("until");
    assert!((now + 604_799..=now + 604_802).contains(&until), "{week}");
    let (status, too_long) = server
        .patch(
            &timeout(bob.id),
            &bot.account,
            json!({ "duration_secs": 2_419_201 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{too_long}");
    let (status, too_short) = server
        .patch(
            &timeout(bob.id),
            &bot.account,
            json!({ "duration_secs": 9 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{too_short}");
    let (status, lifted) = server
        .patch(
            &timeout(bob.id),
            &bot.account,
            json!({ "duration_secs": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{lifted}");
    assert!(lifted["communication_disabled_until"].is_null(), "{lifted}");
    let (status, admin) = server
        .patch(
            &timeout(carol.id),
            &bot.account,
            json!({ "duration_secs": 60 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{admin}");
    let (status, owner) = server
        .patch(
            &timeout(alice.id),
            &bot.account,
            json!({ "duration_secs": 60 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{owner}");
    let (status, max) = server
        .patch(
            &format!("/guilds/{guild_id}/members/{}", bob.id),
            &bot.account,
            json!({ "communication_disabled_until": now + 2_419_200 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{max}");
    server.cleanup().await;
}

#[tokio::test]
async fn bots_read_when_a_member_joined_the_server() {
    let server = spawn_server("joined", None).await;
    let alice = server.register("alice_joined_j51c").await;
    let bob = server.register("bob_joined_j51c").await;
    let carol = server.register("carol_joined_j51c").await;
    let guild_id = server
        .create_guild(&alice, "Anciennete J51c", &[&bob])
        .await;
    let member = server.create_bot(&alice, "Tirage").await;
    server
        .install(&alice, &member, guild_id, VIEW_CHANNEL)
        .await;
    let outsider = server.create_bot(&carol, "Ailleurs").await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default();
    let joined = |user: Snowflake| format!("/guilds/{guild_id}/members/{user}/joined");
    let (status, since) = server.get(&joined(bob.id), &member.account).await;
    assert_eq!(status, StatusCode::OK, "{since}");
    let at = since["joined_at"].as_i64().expect("joined_at");
    assert!((now - 120..=now + 5).contains(&at), "{since}");
    let (status, own) = server
        .get(&joined(member.account.id), &member.account)
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    let (status, stranger) = server.get(&joined(carol.id), &member.account).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{stranger}");
    let (status, foreign) = server.get(&joined(bob.id), &outsider.account).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{foreign}");
    let (status, person) = server.get(&joined(bob.id), &alice).await;
    assert_eq!(status, StatusCode::OK, "{person}");
    server.cleanup().await;
}

#[tokio::test]
async fn components_and_commands_work_in_the_chat_of_a_voice_channel_but_not_in_a_forum() {
    let server = spawn_server("voicechat", None).await;
    let alice = server.register("alice_voicechat_j51c").await;
    let bob = server.register("bob_voicechat_j51c").await;
    let carol = server.register("carol_voicechat_j51c").await;
    let guild_id = server.create_guild(&alice, "Vocaux J51c", &[&bob]).await;
    let voice = server
        .create_channel(&alice, guild_id, "Salon de Bob", "voice")
        .await;
    let forum = server
        .create_channel(&alice, guild_id, "Idees", "forum")
        .await;
    let bot = server.create_bot(&alice, "Vocaux").await;
    server
        .install(&alice, &bot, guild_id, VIEW_CHANNEL | SEND_MESSAGES)
        .await;
    server
        .intents(&alice, &bot, INTENT_GUILDS | INTENT_GUILD_MESSAGES)
        .await;
    let (status, registered) = server
        .put(
            &format!(
                "/applications/{}/commands?guild_id={guild_id}",
                bot.application_id
            ),
            &bot.account,
            json!([{ "name": "vocal", "description": "Panneau du salon" }]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    let vocal = command_id(&registered, "vocal");
    let (status, panel) = server
        .post(
            &format!("/channels/{voice}/messages"),
            &bot.account,
            json!({ "content": "Panneau", "components": [{ "components": [
                { "type": "button", "style": "secondary", "label": "Verrouiller", "custom_id": "lock" }
            ] }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{panel}");
    let panel_id = panel["id"].snowflake().expect("panel id");
    let mut gateway = open_gateway(&server, &bot.account.token).await;
    let (status, accepted) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "component", "channel_id": voice, "message_id": panel_id, "custom_id": "lock" }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let click = dispatch_where(&mut gateway, "INTERACTION_CREATE", |data| {
        data["data"]["type"] == "component"
    })
    .await;
    assert_eq!(click["channel_id"].snowflake(), Some(voice));
    let (status, updated) = answer(
        &server,
        &click,
        json!({ "type": "update_message", "data": { "components": [{ "components": [
            { "type": "button", "style": "secondary", "label": "Déverrouiller", "custom_id": "lock" }
        ] }] } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(
        updated["app"]["components"][0]["components"][0]["label"],
        "Déverrouiller"
    );
    let (status, command) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": voice, "command_id": vocal }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{command}");
    let (status, outsider) = server
        .post(
            "/interactions",
            &carol,
            json!({ "type": "component", "channel_id": voice, "message_id": panel_id, "custom_id": "lock" }),
        )
        .await;
    assert!(
        status == StatusCode::NOT_FOUND || status == StatusCode::FORBIDDEN,
        "{status} {outsider}"
    );
    let (status, refused) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": forum, "command_id": vocal }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    server.cleanup().await;
}

#[tokio::test]
async fn bots_read_the_audit_log_with_filters_and_record_header_reasons() {
    let server = spawn_server("audit", None).await;
    let alice = server.register("alice_audit_j50").await;
    let bob = server.register("bob_audit_j50").await;
    let carol = server.register("carol_audit_j50").await;
    let guild_id = server
        .create_guild(&alice, "Journal J50", &[&bob, &carol])
        .await;
    let reader = server.create_bot(&alice, "Archiviste").await;
    server
        .install(
            &alice,
            &reader,
            guild_id,
            VIEW_CHANNEL | VIEW_AUDIT_LOG | KICK_MEMBERS | MANAGE_CHANNELS,
        )
        .await;
    let blind = server.create_bot(&alice, "Aveugle").await;
    server.install(&alice, &blind, guild_id, VIEW_CHANNEL).await;
    let reader_role = server.bot_role(&alice, guild_id, &reader).await;
    let (status, raised) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{reader_role}"),
            &alice,
            json!({ "position": 5 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{raised}");
    let audit = format!("/guilds/{guild_id}/audit-logs");
    let (status, refused) = server.get(&audit, &blind.account).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, created) = server
        .raw(
            Method::POST,
            &format!("/guilds/{guild_id}/channels"),
            Some(&reader.account.authorization),
            &[(
                "X-Audit-Log-Reason",
                "Salon%20des%20annonces%20%C3%A9t%C3%A9",
            )],
            Some(json!({ "name": "annonces", "kind": "text" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let (status, kicked) = server
        .raw(
            Method::DELETE,
            &format!("/guilds/{guild_id}/members/{}", carol.id),
            Some(&reader.account.authorization),
            &[("X-Audit-Log-Reason", "Spam%20r%C3%A9p%C3%A9t%C3%A9")],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kicked}");
    let long = "a".repeat(513);
    let (status, overlong) = server
        .raw(
            Method::POST,
            &format!("/guilds/{guild_id}/channels"),
            Some(&reader.account.authorization),
            &[("X-Audit-Log-Reason", long.as_str())],
            Some(json!({ "name": "trop", "kind": "text" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{overlong}");
    let (status, broken) = server
        .raw(
            Method::POST,
            &format!("/guilds/{guild_id}/channels"),
            Some(&reader.account.authorization),
            &[("X-Audit-Log-Reason", "%C3%28")],
            Some(json!({ "name": "casse", "kind": "text" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{broken}");
    let (status, kicks) = server
        .get(
            &format!(
                "{audit}?action_type=member_kick&user_id={}",
                reader.account.id
            ),
            &reader.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kicks}");
    let entries = kicks["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["reason"], "Spam répété");
    assert_eq!(entries[0]["target_id"].snowflake(), Some(carol.id));
    let (status, mine) = server
        .get(
            &format!("{audit}?user_id={}&limit=1", reader.account.id),
            &reader.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    let newest = &mine["entries"][0];
    assert_eq!(newest["action_type"], "member_kick");
    let (status, oldest) = server
        .get(
            &format!("{audit}?user_id={}&after=0", reader.account.id),
            &reader.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{oldest}");
    let ascending = oldest["entries"].as_array().expect("entries");
    assert_eq!(ascending[0]["action_type"], "channel_create");
    assert_eq!(ascending[0]["reason"], "Salon des annonces été");
    let first = ascending[0]["id"].as_str().expect("id").to_string();
    let (status, later) = server
        .get(
            &format!("{audit}?user_id={}&after={first}", reader.account.id),
            &reader.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{later}");
    assert!(later["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .all(|entry| entry["id"].as_str() != Some(first.as_str())));
    let (status, before) = server
        .get(
            &format!(
                "{audit}?user_id={}&before={}",
                reader.account.id,
                newest["id"].as_str().expect("id")
            ),
            &reader.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{before}");
    assert!(before["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .all(|entry| entry["action_type"] != "member_kick"));
    server.cleanup().await;
}

async fn sfu_injected(control: SocketAddr) -> Vec<rcord_proto::voice::SfuParticipantStatus> {
    let reply = rcord_voice::sfu::request(control, SECRET, &SfuCommand::Status, FRAME_TIMEOUT)
        .await
        .expect("sfu status");
    let SfuReply::Status { participants, .. } = reply else {
        panic!("expected a status, got {reply:?}");
    };
    participants
        .into_iter()
        .filter(|participant| participant.injected)
        .collect()
}

async fn bot_voice(server: &TestServer, token: &str, ticket: &str) -> (Socket, Value) {
    let (mut socket, _) = connect_async(format!("{}/api/v1/voice/bot", server.ws))
        .await
        .expect("bot voice upgrade");
    let hello = json!({ "op": "hello", "token": token, "ticket": ticket });
    socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .expect("hello");
    let reply = loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("bot voice reply")
            .and_then(Result::ok)
            .expect("bot voice open");
        if let Message::Text(text) = message {
            break serde_json::from_str::<Value>(&text).expect("bot voice json");
        }
    };
    (socket, reply)
}

async fn send_frames(socket: &mut Socket, count: usize) {
    for _ in 0..count {
        socket
            .send(Message::Binary(OPUS_20MS.to_vec().into()))
            .await
            .expect("frame");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn closed(socket: &mut Socket) -> bool {
    let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return false,
            Ok(None) | Ok(Some(Err(_))) | Ok(Some(Ok(Message::Close(_)))) => return true,
            Ok(Some(Ok(_))) => {}
        }
    }
}

async fn join_voice(gateway: &mut Socket, guild_id: Snowflake, channel_id: Snowflake) {
    send_op(
        gateway,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": channel_id, "self_mute": false, "self_deaf": false }),
    )
    .await;
}

#[tokio::test]
async fn one_bot_speaks_in_two_guilds_at_once_until_the_global_cap() {
    let control = spawn_sfu().await;
    let server = spawn_server("voice", Some(control)).await;
    server.state.voice.set_bot_cap(2);
    let alice = server.register("alice_voice_j50").await;
    let bob = server.register("bob_voice_j50").await;
    let first = server.create_guild(&alice, "Radio Nord", &[&bob]).await;
    let second = server.create_guild(&alice, "Radio Sud", &[]).await;
    let third = server.create_guild(&alice, "Radio Est", &[]).await;
    let bot = server.create_bot(&alice, "Juke").await;
    for guild_id in [first, second, third] {
        server
            .install(
                &alice,
                &bot,
                guild_id,
                VIEW_CHANNEL | SEND_MESSAGES | CONNECT | SPEAK,
            )
            .await;
    }
    server
        .intents(&alice, &bot, INTENT_GUILDS | INTENT_GUILD_VOICE_STATES)
        .await;
    let north = server.channel_of(&alice, first, "voice").await;
    let south = server.channel_of(&alice, second, "voice").await;
    let east = server.channel_of(&alice, third, "voice").await;
    let mut gateway = open_gateway(&server, &bot.account.token).await;
    let mut bob_socket = open_gateway(&server, &bob.token).await;
    join_voice(&mut gateway, first, north).await;
    let north_update = dispatch_where(&mut gateway, "VOICE_SERVER_UPDATE", |data| {
        data["channel_id"].snowflake() == Some(north)
    })
    .await;
    join_voice(&mut gateway, second, south).await;
    let south_update = dispatch_where(&mut gateway, "VOICE_SERVER_UPDATE", |data| {
        data["channel_id"].snowflake() == Some(south)
    })
    .await;
    let (mut north_media, ready) = bot_voice(
        &server,
        &bot.account.token,
        north_update["ticket"].as_str().expect("ticket"),
    )
    .await;
    assert_eq!(ready["op"], "ready", "{ready}");
    let (mut south_media, ready) = bot_voice(
        &server,
        &bot.account.token,
        south_update["ticket"].as_str().expect("ticket"),
    )
    .await;
    assert_eq!(ready["op"], "ready", "{ready}");
    assert_eq!(
        server
            .state
            .voice
            .get_in(
                rcord_proto::ids::UserId::from_u64(bot.account.id.as_u64()),
                rcord_proto::ids::GuildId::from_u64(first.as_u64())
            )
            .map(|state| state.channel_id.as_u64()),
        Some(north.as_u64())
    );
    send_frames(&mut north_media, 5).await;
    send_frames(&mut south_media, 5).await;
    let mut injected = sfu_injected(control).await;
    for _ in 0..100 {
        if injected.len() == 2 && injected.iter().all(|entry| entry.frames_in >= 5) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        injected = sfu_injected(control).await;
    }
    assert_eq!(injected.len(), 2, "{injected:?}");
    let mut channels: Vec<u64> = injected
        .iter()
        .map(|entry| entry.channel_id.as_u64())
        .collect();
    channels.sort_unstable();
    let mut expected = vec![north.as_u64(), south.as_u64()];
    expected.sort_unstable();
    assert_eq!(channels, expected);
    assert!(injected
        .iter()
        .all(|entry| entry.user_id.as_u64() == bot.account.id.as_u64()));

    join_voice(&mut gateway, third, east).await;
    let refused = dispatch_where(&mut gateway, "VOICE_STATE_REFUSED", |data| {
        data["channel_id"].snowflake() == Some(east)
    })
    .await;
    assert_eq!(refused["code"], 40088, "{refused}");

    let (status, kicked) = server
        .delete(
            &format!("/guilds/{second}/members/{}", bot.account.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kicked}");
    assert!(
        closed(&mut south_media).await,
        "the second guild session closes"
    );
    send_frames(&mut north_media, 3).await;
    let mut still = sfu_injected(control).await;
    for _ in 0..100 {
        if still.len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        still = sfu_injected(control).await;
    }
    assert_eq!(still.len(), 1, "{still:?}");
    assert_eq!(still[0].channel_id.as_u64(), north.as_u64());
    let (status, disconnected) = server
        .patch(
            &format!("/guilds/{first}/voice-states/{}", bot.account.id),
            &alice,
            json!({ "disconnect": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{disconnected}");
    dispatch_where(&mut bob_socket, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bot.account.id) && data["channel_id"].is_null()
    })
    .await;
    assert!(
        closed(&mut north_media).await,
        "a moderator disconnect closes the session"
    );
    assert_eq!(server.state.voice.bot_seats(), 0);
    server.cleanup().await;
}

#[tokio::test]
async fn a_bot_lifts_the_lock_it_put_on_everyone_like_discord() {
    let server = spawn_server("overwrite-lock", None).await;
    let alice = server.register("alice_lock_j50b").await;
    let guild_id = server.create_guild(&alice, "Verrou J50b", &[]).await;
    let annonces = server
        .create_channel(&alice, guild_id, "annonces", "text")
        .await;
    let bot = server.create_bot(&alice, "Verrou").await;
    server
        .install(
            &alice,
            &bot,
            guild_id,
            VIEW_CHANNEL | SEND_MESSAGES | ADD_REACTIONS | MANAGE_ROLES,
        )
        .await;
    let bot_role = server.bot_role(&alice, guild_id, &bot).await;
    let (status, raised) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{bot_role}"),
            &alice,
            json!({ "position": 5 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{raised}");
    let moderators = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Modérateurs", "permissions": EVERYONE, "position": 2 }),
        )
        .await;
    let everyone = format!("/channels/{annonces}/permissions/{guild_id}");
    let (status, locked) = server
        .put(
            &everyone,
            &bot.account,
            json!({ "type": 0, "allow": 0, "deny": SEND_MESSAGES | ADD_REACTIONS }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{locked}");
    let (status, held) = server
        .get(&format!("/channels/{annonces}/permissions"), &bot.account)
        .await;
    assert_eq!(status, StatusCode::OK, "{held}");
    assert_eq!(
        held["permissions"].as_u64().unwrap_or_default() & SEND_MESSAGES,
        0,
        "the lock also applies to the bot in this channel"
    );
    let (status, granted) = server
        .put(
            &format!("/channels/{annonces}/permissions/{moderators}"),
            &bot.account,
            json!({ "type": 0, "allow": SEND_MESSAGES, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{granted}");
    let (status, eased) = server
        .put(
            &everyone,
            &bot.account,
            json!({ "type": 0, "allow": 0, "deny": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{eased}");
    let (status, lifted) = server.delete(&everyone, &bot.account).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{lifted}");
    let (status, not_held) = server
        .put(
            &format!("/channels/{annonces}/permissions/{moderators}"),
            &bot.account,
            json!({ "type": 0, "allow": MUTE_MEMBERS, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{not_held}");
    assert_eq!(not_held["code"], 40112);

    let (status, category) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "Événements", "kind": "category" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{category}");
    let category = category["id"].snowflake().expect("category id");
    let (status, ranged) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "programme", "kind": "text", "parent_id": category }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{ranged}");
    let ranged = ranged["id"].snowflake().expect("ranged channel id");
    let ranged_everyone = format!("/channels/{ranged}/permissions/{guild_id}");
    let (status, locked) = server
        .put(
            &ranged_everyone,
            &bot.account,
            json!({ "type": 0, "allow": 0, "deny": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{locked}");
    let (status, lifted) = server.delete(&ranged_everyone, &bot.account).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "a lock inside a category is lifted too: {lifted}"
    );

    let delegate = server.register("delegue_lock_j50b").await;
    let invite = server
        .post(&format!("/guilds/{guild_id}/invites"), &alice, json!({}))
        .await
        .1;
    let code = invite["code"].as_str().expect("invite code").to_owned();
    let (status, joined) = server
        .post(&format!("/invites/{code}"), &delegate, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let delegates = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Délégués", "permissions": EVERYONE, "position": 3 }),
        )
        .await;
    server.grant(&alice, guild_id, delegate.id, delegates).await;
    let (status, delegated) = server
        .put(
            &format!("/channels/{annonces}/permissions/{delegates}"),
            &alice,
            json!({ "type": 0, "allow": MANAGE_ROLES | MUTE_MEMBERS, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{delegated}");
    let (status, kept) = server
        .put(
            &format!("/channels/{annonces}/permissions/{moderators}"),
            &delegate,
            json!({ "type": 0, "allow": SEND_MESSAGES | MUTE_MEMBERS, "deny": 0 }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a bit held only through this channel stays delegable as in J50a: {kept}"
    );
    server.cleanup().await;
}
