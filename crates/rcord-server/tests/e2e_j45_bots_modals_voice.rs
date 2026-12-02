use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::relay::RelayDownlink;
use rcord_proto::voice::{SfuCommand, SfuReply};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const MEDIA_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_VOICE_STATE_UPDATE: u64 = 4;
const OP_HELLO: u64 = 10;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const CONNECT: u64 = 1 << 3;
const SPEAK: u64 = 1 << 4;
const MANAGE_CHANNELS: u64 = 1 << 7;
const MANAGE_GUILD: u64 = 1 << 8;
const MANAGE_ROLES: u64 = 1 << 22;
const KICK_MEMBERS: u64 = 1 << 9;
const BAN_MEMBERS: u64 = 1 << 10;
const ADMINISTRATOR: u64 = 1 << 11;
const MODERATE_MEMBERS: u64 = 1 << 17;
const INTENT_GUILDS: u64 = 1;
const INTENT_GUILD_VOICE_STATES: u64 = 1 << 7;
const INTENT_GUILD_MESSAGES: u64 = 1 << 9;
const OPUS_20MS: [u8; 6] = [0xF8, 0xFF, 0xFE, 0x10, 0x20, 0x30];
const OPUS_40MS: [u8; 4] = [0x50, 0x01, 0x02, 0x03];

static NEXT_WORKER: AtomicU8 = AtomicU8::new(210);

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

fn test_config(voice_control_addr: Option<SocketAddr>) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j45-unused");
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

async fn spawn_server(voice_control_addr: Option<SocketAddr>) -> TestServer {
    let config = test_config(voice_control_addr);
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
        ws: format!("ws://{addr}"),
        client: Client::new(),
    }
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "j45 correct horse battery" }))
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
        self.raw(method, path, Some(&account.authorization), body)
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

    async fn public(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.raw(method, path, None, body).await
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

    async fn install(
        &self,
        installer: &Account,
        bot: &Bot,
        guild_id: Snowflake,
        permissions: u64,
    ) -> Value {
        let (status, installed) = self
            .post(
                &format!("/applications/{}/install", bot.application_id),
                installer,
                json!({ "guild_id": guild_id, "permissions": permissions }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{installed}");
        installed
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

async fn absent(socket: &mut Socket, event: &str, period: Duration) -> bool {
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
                if frame["op"] == OP_DISPATCH && frame["t"] == event {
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

async fn open_gateway(server: &TestServer, token: &str, intents: Option<u64>) -> Socket {
    let (mut socket, _) = connect_async(format!("{}/gateway", server.ws))
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let mut identify = json!({ "token": token });
    if let Some(intents) = intents {
        identify["intents"] = json!(intents);
    }
    send_op(&mut socket, OP_IDENTIFY, identify).await;
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

async fn interaction_for(bot: &mut Socket, kind: &str) -> Value {
    dispatch_where(bot, "INTERACTION_CREATE", |data| {
        data["data"]["type"] == kind
    })
    .await
}

async fn answer(server: &TestServer, interaction: &Value, body: Value) -> (StatusCode, Value) {
    let id = interaction["id"].as_str().expect("interaction id");
    let token = interaction["token"].as_str().expect("interaction token");
    server
        .public(
            Method::POST,
            &format!("/interactions/{id}/{token}/callback"),
            Some(body),
        )
        .await
}

fn interaction_path(interaction: &Value, rest: &str) -> String {
    format!(
        "/interactions/{}/{}/{rest}",
        interaction["id"].as_str().expect("interaction id"),
        interaction["token"].as_str().expect("interaction token")
    )
}

async fn register_commands(server: &TestServer, bot: &Bot, guild_id: Snowflake) -> Value {
    let (status, registered) = server
        .put(
            &format!(
                "/applications/{}/commands?guild_id={guild_id}",
                bot.application_id
            ),
            &bot.account,
            json!([
                {
                    "name": "ticket",
                    "description": "Gérer les tickets",
                    "options": [
                        { "name": "open", "description": "Ouvrir", "type": "subcommand", "options": [
                            { "name": "topic", "description": "Sujet", "type": "string", "required": true,
                              "choices": [{ "name": "Aide", "value": "aide" }, { "name": "Signalement", "value": "report" }] }
                        ] },
                        { "name": "close", "description": "Fermer", "type": "subcommand" }
                    ]
                },
                {
                    "name": "play",
                    "description": "Lancer un titre",
                    "options": [
                        { "name": "song", "description": "Titre", "type": "string", "required": true, "autocomplete": true },
                        { "name": "volume", "description": "Volume", "type": "integer", "min_value": 0, "max_value": 100 }
                    ]
                }
            ]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    registered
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
async fn a_slash_command_button_modal_and_submission_open_a_ticket_through_a_bot() {
    let server = spawn_server(None).await;
    let alice = server.register("alice_j45").await;
    let bob = server.register("bob_j45").await;
    let guild_id = server.create_guild(&alice, "Tickets J45", &[&bob]).await;
    let channel_id = server.channel_of(&alice, guild_id, "text").await;
    let bot = server.create_bot(&alice, "Guichet").await;
    let installed = server
        .install(
            &alice,
            &bot,
            guild_id,
            VIEW_CHANNEL | SEND_MESSAGES | MANAGE_CHANNELS | MANAGE_ROLES,
        )
        .await;
    let bot_role = installed["role_id"].snowflake().expect("bot role");
    server
        .intents(&alice, &bot, INTENT_GUILDS | INTENT_GUILD_MESSAGES)
        .await;
    let registered = register_commands(&server, &bot, guild_id).await;
    let ticket = command_id(&registered, "ticket");
    let play = command_id(&registered, "play");
    let (status, broken) = server
        .put(
            &format!("/applications/{}/commands", bot.application_id),
            &bot.account,
            json!([{ "name": "x", "description": "X", "options": [
                { "name": "a", "description": "A", "type": "subcommand" },
                { "name": "b", "description": "B", "type": "string" }
            ] }]),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{broken}");
    let mut gateway = open_gateway(&server, &bot.account.token, None).await;
    let mut bob_socket = open_gateway(&server, &bob.token, None).await;
    let mut alice_socket = open_gateway(&server, &alice.token, None).await;

    let (status, refused) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": ticket,
                    "options": [{ "name": "open", "options": [{ "name": "topic", "value": "autre" }] }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, accepted) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": ticket,
                    "options": [{ "name": "open", "options": [{ "name": "topic", "value": "aide" }] }] }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let command = interaction_for(&mut gateway, "command").await;
    assert_eq!(command["data"]["options"][0]["name"], "open");
    assert_eq!(command["data"]["options"][0]["type"], "subcommand");
    assert_eq!(command["data"]["options"][0]["options"][0]["value"], "aide");
    let granted = command["app_permissions"]
        .as_u64()
        .expect("bot permissions");
    assert_eq!(granted & SEND_MESSAGES, SEND_MESSAGES);
    let (status, panel) = answer(
        &server,
        &command,
        json!({ "type": "channel_message", "data": {
            "content": "Besoin d'aide ?",
            "embeds": [{
                "title": "Support",
                "author": { "name": "Équipe support", "url": "https://example.org/support" },
                "timestamp": 1_795_000_000_000_i64,
                "footer": { "text": "rcord" }
            }],
            "components": [{ "components": [
                { "type": "button", "style": "primary", "label": "Ouvrir un ticket", "custom_id": "open_form" }
            ] }]
        } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{panel}");
    let panel_id = panel["id"].snowflake().expect("panel id");
    assert_eq!(
        panel["app"]["embeds"][0]["author"]["name"],
        "Équipe support"
    );
    assert_eq!(
        panel["app"]["embeds"][0]["timestamp"],
        1_795_000_000_000_i64
    );

    let (status, clicked) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "component", "channel_id": channel_id, "message_id": panel_id, "custom_id": "open_form" }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{clicked}");
    let click = interaction_for(&mut gateway, "component").await;
    let (status, shown) = answer(
        &server,
        &click,
        json!({ "type": "modal", "data": {
            "custom_id": "ticket_form",
            "title": "Nouveau ticket",
            "components": [
                { "custom_id": "subject", "label": "Sujet", "style": "short", "min_length": 3, "max_length": 40 },
                { "custom_id": "details", "label": "Détails", "style": "paragraph", "required": false, "placeholder": "Décrivez" }
            ]
        } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let modal = dispatch_where(&mut bob_socket, "INTERACTION_MODAL_CREATE", |_| true).await;
    assert_eq!(modal["interaction_id"], click["id"]);
    assert_eq!(modal["title"], "Nouveau ticket");
    assert_eq!(modal["application_name"], "Guichet");
    assert_eq!(modal["components"].as_array().map(Vec::len), Some(2));
    let modal_id = modal["id"].snowflake().expect("modal id");
    assert!(
        absent(
            &mut alice_socket,
            "INTERACTION_MODAL_CREATE",
            Duration::from_millis(300)
        )
        .await
    );

    let (status, stolen) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "modal_submit", "modal_id": modal_id, "values": [{ "custom_id": "subject", "value": "Vol" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{stolen}");
    let (status, long) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "modal_submit", "modal_id": modal_id, "values": [{ "custom_id": "subject", "value": "x".repeat(41) }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{long}");
    assert_eq!(long["code"], 40090);
    let (status, missing) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "modal_submit", "modal_id": modal_id, "values": [{ "custom_id": "details", "value": "rien" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{missing}");
    let (status, submitted) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "modal_submit", "modal_id": modal_id, "values": [
                { "custom_id": "subject", "value": "Remboursement" },
                { "custom_id": "details", "value": "Commande 42\nreçue abîmée" }
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{submitted}");
    let (status, again) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "modal_submit", "modal_id": modal_id, "values": [{ "custom_id": "subject", "value": "Encore" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{again}");
    let submission = interaction_for(&mut gateway, "modal_submit").await;
    assert_eq!(submission["data"]["custom_id"], "ticket_form");
    assert_eq!(submission["data"]["fields"][0]["value"], "Remboursement");
    assert_eq!(
        submission["data"]["fields"][1]["value"],
        "Commande 42\nreçue abîmée"
    );
    let (status, reopened) = answer(
        &server,
        &submission,
        json!({ "type": "modal", "data": { "custom_id": "x", "title": "X", "components": [{ "custom_id": "a", "label": "A" }] } }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{reopened}");
    let (status, thinking) = answer(
        &server,
        &submission,
        json!({ "type": "deferred_channel_message" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{thinking}");
    assert_eq!(thinking["app"]["interaction"]["deferred"], true);
    assert_eq!(thinking["content"], "");
    let thinking_id = thinking["id"].snowflake().expect("placeholder id");
    let shown = dispatch_where(&mut alice_socket, "MESSAGE_CREATE", |data| {
        data["id"].snowflake() == Some(thinking_id)
    })
    .await;
    assert_eq!(shown["app"]["interaction"]["deferred"], true);

    let ticket_channel = {
        let (status, created) = server
            .post(
                &format!("/guilds/{guild_id}/channels"),
                &bot.account,
                json!({ "name": "ticket-bob", "kind": "text" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        created["id"].snowflake().expect("ticket channel")
    };
    let (status, kept) = server
        .put(
            &format!("/channels/{ticket_channel}/overwrites/{bot_role}"),
            &bot.account,
            json!({ "target_kind": "role", "allow": VIEW_CHANNEL | SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    let (status, hidden) = server
        .put(
            &format!("/channels/{ticket_channel}/overwrites/{guild_id}"),
            &bot.account,
            json!({ "target_kind": "role", "deny": VIEW_CHANNEL }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    let (status, opened) = server
        .put(
            &format!("/channels/{ticket_channel}/overwrites/{}", bob.id),
            &bot.account,
            json!({ "target_kind": "member", "allow": VIEW_CHANNEL | SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{opened}");
    let (status, peek) = server
        .get(&format!("/channels/{ticket_channel}"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{peek}");
    let (status, filled) = server
        .patch(
            &interaction_path(&submission, "messages/@original"),
            &bot.account,
            json!({ "content": format!("Ticket ouvert : <#{ticket_channel}>"), "embeds": [{ "title": "Remboursement", "description": "Commande 42" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{filled}");
    assert!(
        filled["app"]["interaction"].get("deferred").is_none(),
        "{filled}"
    );
    assert_eq!(filled["edited"], false);
    assert_eq!(filled["id"].snowflake(), Some(thinking_id));
    let updated = dispatch_where(&mut alice_socket, "MESSAGE_UPDATE", |data| {
        data["id"].snowflake() == Some(thinking_id)
    })
    .await;
    assert!(updated["content"]
        .as_str()
        .is_some_and(|text| text.starts_with("Ticket ouvert")));

    let (status, secret) = server
        .public(
            Method::POST,
            &interaction_path(&submission, "followups"),
            Some(json!({ "content": "Seul toi vois ceci", "ephemeral": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{secret}");
    let secret_id = secret["id"].snowflake().expect("followup id");
    let whispered = dispatch_where(&mut bob_socket, "MESSAGE_CREATE", |data| {
        data["id"].snowflake() == Some(secret_id)
    })
    .await;
    assert_eq!(whispered["app"]["ephemeral"], true);
    assert!(
        absent(
            &mut alice_socket,
            "MESSAGE_CREATE",
            Duration::from_millis(300)
        )
        .await
    );
    let (status, erased) = server
        .public(
            Method::DELETE,
            &interaction_path(&submission, &format!("messages/{secret_id}")),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{erased}");
    dispatch_where(&mut bob_socket, "MESSAGE_DELETE", |data| {
        data["id"].snowflake() == Some(secret_id)
    })
    .await;
    let (status, foreign) = server
        .public(
            Method::DELETE,
            &interaction_path(&submission, &format!("messages/{panel_id}")),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{foreign}");
    let (status, early) = server
        .public(
            Method::POST,
            &interaction_path(&click, "followups"),
            Some(json!({ "content": "trop tard ?" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{early}");

    let (status, picker) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &bot.account,
            json!({ "content": "Qui prend le ticket ?", "components": [{ "components": [
                { "type": "user_select", "custom_id": "assignee", "placeholder": "Membre" }
            ] }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{picker}");
    let picker_id = picker["id"].snowflake().expect("picker id");
    let (status, stranger) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "component", "channel_id": channel_id, "message_id": picker_id,
                    "custom_id": "assignee", "values": ["123456789"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{stranger}");
    let (status, picked) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "component", "channel_id": channel_id, "message_id": picker_id,
                    "custom_id": "assignee", "values": [alice.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{picked}");
    let selection = interaction_for(&mut gateway, "component").await;
    assert_eq!(selection["data"]["component_type"], "user_select");
    assert_eq!(selection["data"]["values"][0], alice.id.to_string());
    let (status, acknowledged) = answer(
        &server,
        &selection,
        json!({ "type": "deferred_update_message" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{acknowledged}");
    let (status, revised) = server
        .public(
            Method::PATCH,
            &interaction_path(&selection, "messages/@original"),
            Some(
                json!({ "content": format!("Ticket pris par <@{}>", alice.id), "components": [] }),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{revised}");
    assert_eq!(revised["id"].snowflake(), Some(picker_id));
    assert_eq!(revised["edited"], true);
    let (status, refreshed) = server
        .patch(
            &format!("/channels/{channel_id}/messages/{panel_id}"),
            &bot.account,
            json!({ "components": [{ "components": [
                { "type": "button", "style": "secondary", "label": "Fermé", "custom_id": "open_form", "disabled": true }
            ] }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    assert_eq!(
        refreshed["app"]["components"][0]["components"][0]["disabled"],
        true
    );
    assert_eq!(refreshed["app"]["embeds"][0]["title"], "Support");
    assert_eq!(refreshed["content"], "Besoin d'aide ?");
    let (status, forged) = server
        .patch(
            &format!("/channels/{channel_id}/messages/{panel_id}"),
            &alice,
            json!({ "embeds": [{ "title": "Faux" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{forged}");
    assert_eq!(forged["code"], 40044);
    let (status, disabled) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "component", "channel_id": channel_id, "message_id": panel_id, "custom_id": "open_form" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{disabled}");

    let typing = server.post(
        "/interactions",
        &bob,
        json!({ "type": "autocomplete", "channel_id": channel_id, "command_id": play,
                "options": [{ "name": "song", "value": "bea" }], "focused": "song" }),
    );
    let suggest = async {
        let typed = interaction_for(&mut gateway, "autocomplete").await;
        assert_eq!(typed["data"]["options"][0]["focused"], true);
        assert_eq!(typed["data"]["options"][0]["value"], "bea");
        answer(
            &server,
            &typed,
            json!({ "type": "autocomplete_result", "data": { "choices": [
                { "name": "Beatles — Help!", "value": "help" },
                { "name": "Beach Boys — Kokomo", "value": "kokomo" }
            ] } }),
        )
        .await
    };
    let ((status, choices), (answered, _)) = tokio::join!(typing, suggest);
    assert_eq!(answered, StatusCode::OK);
    assert_eq!(status, StatusCode::OK, "{choices}");
    assert_eq!(choices["choices"].as_array().map(Vec::len), Some(2));
    assert_eq!(choices["choices"][0]["value"], "help");
    let (status, wrong_focus) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "autocomplete", "channel_id": channel_id, "command_id": play,
                    "options": [], "focused": "volume" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong_focus}");
    let (status, bounded) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": play,
                    "options": [{ "name": "song", "value": "help" }, { "name": "volume", "value": 101 }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{bounded}");
}

#[tokio::test]
async fn bots_moderate_only_below_their_role_see_only_their_channels_and_never_escalate() {
    let server = spawn_server(None).await;
    let alice = server.register("alice_mod_j45").await;
    let bob = server.register("bob_mod_j45").await;
    let carol = server.register("carol_mod_j45").await;
    let guild_id = server
        .create_guild(&alice, "Modération J45", &[&bob, &carol])
        .await;
    let channel_id = server.channel_of(&alice, guild_id, "text").await;
    let bot = server.create_bot(&alice, "Sentinelle").await;
    let installed = server
        .install(
            &alice,
            &bot,
            guild_id,
            VIEW_CHANNEL
                | SEND_MESSAGES
                | MANAGE_CHANNELS
                | MANAGE_GUILD
                | KICK_MEMBERS
                | BAN_MEMBERS
                | MODERATE_MEMBERS,
        )
        .await;
    let bot_role = installed["role_id"].snowflake().expect("bot role");
    let (status, moved) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{bot_role}"),
            &alice,
            json!({ "position": 5 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    let member = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Membre", "position": 2, "permissions": 0 }),
        )
        .await;
    let admins = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Admins", "position": 3, "permissions": ADMINISTRATOR }),
        )
        .await;
    let chief = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Chef", "position": 9, "permissions": 0 }),
        )
        .await;
    let (status, given) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{member}", bob.id),
            &bot.account,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{given}");
    let (status, escalated) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{admins}", bob.id),
            &bot.account,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{escalated}");
    let (status, above) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{chief}", bob.id),
            &bot.account,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{above}");
    let (status, detail) = server
        .get(
            &format!("/guilds/{guild_id}/members/{}", bob.id),
            &bot.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["user"]["id"].snowflake(), Some(bob.id));
    assert!(detail["role_ids"]
        .as_array()
        .is_some_and(|listed| listed.iter().any(|role| role.snowflake() == Some(member))));
    let (status, removed) = server
        .delete(
            &format!("/guilds/{guild_id}/members/{}/roles/{member}", bob.id),
            &bot.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");

    let (status, owner) = server
        .delete(
            &format!("/guilds/{guild_id}/members/{}", alice.id),
            &bot.account,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{owner}");
    let (status, silenced) = server
        .patch(
            &format!("/guilds/{guild_id}/members/{}/timeout", carol.id),
            &bot.account,
            json!({ "duration_secs": 600, "reason": "spam" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{silenced}");
    let (status, timed) = server
        .get(
            &format!("/guilds/{guild_id}/members/{}", carol.id),
            &bot.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{timed}");
    assert!(timed["timed_out_until"].as_i64().is_some(), "{timed}");
    let (status, chief_carol) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{chief}", carol.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{chief_carol}");
    let (status, protected) = server
        .delete(
            &format!("/guilds/{guild_id}/members/{}", carol.id),
            &bot.account,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{protected}");
    let (status, kicked) = server
        .delete(
            &format!("/guilds/{guild_id}/members/{}", bob.id),
            &bot.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kicked}");
    let (status, banned) = server
        .put(
            &format!("/guilds/{guild_id}/bans/{}", bob.id),
            &bot.account,
            json!({ "reason": "récidive" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{banned}");
    let (status, bans) = server
        .get(&format!("/guilds/{guild_id}/bans"), &bot.account)
        .await;
    assert_eq!(status, StatusCode::OK, "{bans}");
    assert_eq!(bans.as_array().map(Vec::len), Some(1));

    let staff = server
        .create_channel(&alice, guild_id, "staff", "text")
        .await;
    let (status, closed) = server
        .put(
            &format!("/channels/{staff}/overwrites/{guild_id}"),
            &alice,
            json!({ "target_kind": "role", "deny": VIEW_CHANNEL }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    let (status, sneaking) = server
        .put(
            &format!("/channels/{staff}/overwrites/{bot_role}"),
            &bot.account,
            json!({ "target_kind": "role", "allow": VIEW_CHANNEL }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{sneaking}");
    let (status, renamed) = server
        .patch(
            &format!("/channels/{staff}"),
            &bot.account,
            json!({ "name": "pris" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{renamed}");
    let (status, unseen) = server
        .get(&format!("/channels/{staff}"), &bot.account)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{unseen}");

    tokio::time::sleep(Duration::from_secs(10)).await;
    let (status, plain) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &alice,
            json!({ "content": "Réunion secrète à 18h" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{plain}");
    let plain_id = plain["id"].snowflake().expect("message id");
    let (status, mention) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &alice,
            json!({ "content": format!("<@{}> fais le ménage", bot.account.id) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{mention}");
    let (status, history) = server
        .get(&format!("/channels/{channel_id}/messages"), &bot.account)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    let listed = history.as_array().expect("history");
    let hidden = listed
        .iter()
        .find(|message| message["id"].snowflake() == Some(plain_id))
        .expect("plain message");
    assert_eq!(hidden["content"], "");
    assert!(listed.iter().any(|message| message["content"]
        .as_str()
        .is_some_and(|text| text.contains("fais le ménage"))));
    let (status, single) = server
        .get(
            &format!("/channels/{channel_id}/messages/{plain_id}"),
            &bot.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{single}");
    assert_eq!(single["content"], "");
    let (status, read) = server
        .get(
            &format!("/channels/{channel_id}/messages/{plain_id}"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["content"], "Réunion secrète à 18h");
    let (status, pinned) = server
        .put(
            &format!("/channels/{channel_id}/pins/{plain_id}"),
            &bot.account,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{pinned}");
    let (status, reacted) = server
        .put(
            &format!("/channels/{channel_id}/messages/{plain_id}/reactions/%E2%9C%85"),
            &bot.account,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reacted}");
    let (status, hook) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &bot.account,
            json!({ "channel_id": channel_id, "name": "Journal" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hook}");
    assert!(hook["token"].as_str().is_some());
    let (status, gone) = server
        .delete(
            &format!("/webhooks/{}", hook["id"].as_str().expect("webhook id")),
            &bot.account,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{gone}");

    for (method, path, body) in [
        (
            Method::POST,
            "/guilds".to_string(),
            Some(json!({ "name": "Volé" })),
        ),
        (Method::DELETE, format!("/guilds/{guild_id}"), None),
        (
            Method::PUT,
            format!("/guilds/{guild_id}/owner"),
            Some(json!({ "user_id": bot.account.id })),
        ),
        (Method::GET, "/users/@me/settings".to_string(), None),
        (
            Method::POST,
            "/dms".to_string(),
            Some(json!({ "recipient_id": alice.id })),
        ),
    ] {
        let (status, refused) = server.call(method, &path, &bot.account, body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}: {refused}");
    }
}

async fn wait_voice(socket: &mut Socket, user_id: Snowflake, present: bool) -> Value {
    dispatch_where(socket, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(user_id) && data["channel_id"].is_null() != present
    })
    .await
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

async fn send_frames(socket: &mut Socket, payload: &[u8], count: usize) {
    for _ in 0..count {
        socket
            .send(Message::Binary(payload.to_vec().into()))
            .await
            .expect("frame");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn closed(socket: &mut Socket) -> bool {
    let deadline = tokio::time::Instant::now() + MEDIA_TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return false,
            Ok(None) | Ok(Some(Err(_))) | Ok(Some(Ok(Message::Close(_)))) => return true,
            Ok(Some(Ok(_))) => {}
        }
    }
}

struct Listener {
    client: SfuClient,
    socket: UdpSocket,
}

impl Listener {
    async fn bind(user_id: Snowflake) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("client socket");
        let local = socket.local_addr().expect("client address");
        Self {
            client: SfuClient::new(user_id, local, Instant::now()),
            socket,
        }
    }

    fn service(&mut self) {
        let mut buf = [0u8; 2048];
        loop {
            let now = Instant::now();
            if self.client.next_timeout() <= now {
                self.client.timeout(now);
            }
            let socket = &self.socket;
            self.client.drain(&mut |destination, payload| {
                let _ = socket.try_send_to(payload, destination);
            });
            match self.socket.try_recv_from(&mut buf) {
                Ok((len, source)) => {
                    self.client.handle(Instant::now(), source, &buf[..len]);
                }
                Err(_) => return,
            }
        }
    }

    async fn settle(&mut self, until: impl Fn(&SfuClient) -> bool) -> bool {
        let deadline = Instant::now() + MEDIA_TIMEOUT;
        while Instant::now() < deadline {
            self.service();
            if until(&self.client) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        until(&self.client)
    }

    async fn idle(&mut self, period: Duration) {
        let deadline = Instant::now() + period;
        while Instant::now() < deadline {
            self.service();
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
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

async fn join_bot_voice(gateway: &mut Socket, guild_id: Snowflake, channel_id: Snowflake) -> Value {
    send_op(
        gateway,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": channel_id, "self_mute": false, "self_deaf": false }),
    )
    .await;
    dispatch_where(gateway, "VOICE_SERVER_UPDATE", |data| {
        data["channel_id"].snowflake() == Some(channel_id)
    })
    .await
}

#[tokio::test]
async fn a_bot_joins_voice_streams_opus_through_the_sfu_and_is_cleaned_up() {
    let control = spawn_sfu().await;
    let server = spawn_server(Some(control)).await;
    let alice = server.register("alice_voice_j45").await;
    let bob = server.register("bob_voice_j45").await;
    let guild_id = server.create_guild(&alice, "Radio J45", &[&bob]).await;
    let voice_channel = server.channel_of(&alice, guild_id, "voice").await;
    let bot = server.create_bot(&alice, "Juke").await;
    server
        .install(
            &alice,
            &bot,
            guild_id,
            VIEW_CHANNEL | SEND_MESSAGES | CONNECT | SPEAK,
        )
        .await;
    server
        .intents(&alice, &bot, INTENT_GUILDS | INTENT_GUILD_VOICE_STATES)
        .await;
    let mut gateway = open_gateway(&server, &bot.account.token, None).await;
    let mut bob_socket = open_gateway(&server, &bob.token, None).await;

    let (status, joined) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id, "channel_id": voice_channel }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["mode"], "sfu");
    let mut listener = Listener::bind(bob.id).await;
    let (sdp, subscriptions) = listener.client.offer(&[bot.account.id]).expect("offer");
    let (status, answer) = server
        .post(
            "/voice/sfu",
            &bob,
            json!({
                "token": joined["token"],
                "sdp": sdp,
                "subscriptions": serde_json::to_value(&subscriptions).expect("subscriptions"),
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(listener
        .client
        .accept(answer["sdp"].as_str().expect("answer sdp")));
    assert!(listener.settle(SfuClient::connected).await);

    let update = join_bot_voice(&mut gateway, guild_id, voice_channel).await;
    assert_eq!(update["mode"], "sfu");
    assert_eq!(update["endpoint"], "/api/v1/voice/bot");
    assert_eq!(update["packet_max_bytes"], 1_276);
    let arrived = wait_voice(&mut bob_socket, bot.account.id, true).await;
    assert_eq!(arrived["bot"], true);
    let ticket = update["ticket"].as_str().expect("ticket").to_string();
    let (_, swapped) = bot_voice(&server, &format!("Bearer {}", bob.token), &ticket).await;
    assert_eq!(swapped["op"], "error");
    let (_, forged) = bot_voice(&server, &bot.account.token, &"0".repeat(64)).await;
    assert_eq!(forged["op"], "error");
    let (_, reused) = bot_voice(&server, &bot.account.token, &ticket).await;
    assert_eq!(reused["op"], "error");
    let update = join_bot_voice(&mut gateway, guild_id, voice_channel).await;
    let ticket = update["ticket"].as_str().expect("ticket").to_string();
    let (mut media, ready) = bot_voice(&server, &bot.account.token, &ticket).await;
    assert_eq!(ready["op"], "ready", "{ready}");
    assert_eq!(ready["mode"], "sfu");

    send_frames(&mut media, &OPUS_20MS, 5).await;
    assert!(
        listener
            .settle(|client| client.frames_from(bot.account.id) >= 3)
            .await
    );
    assert_eq!(
        listener.client.last_payload_from(bot.account.id),
        Some(OPUS_20MS.as_slice())
    );
    dispatch_where(&mut bob_socket, "VOICE_SPEAKING", |data| {
        data["user_id"].snowflake() == Some(bot.account.id) && data["speaking"] == true
    })
    .await;
    let mut injected = sfu_injected(control).await;
    for _ in 0..50 {
        if injected.first().is_some_and(|entry| entry.frames_in >= 5) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        injected = sfu_injected(control).await;
    }
    assert_eq!(injected.len(), 1);
    assert_eq!(injected[0].user_id, bot.account.id);
    let counted = injected[0].frames_in;
    assert_eq!(counted, 5);
    send_frames(&mut media, &OPUS_40MS, 3).await;
    send_frames(&mut media, &[0xF8; 1_300], 2).await;
    listener.idle(Duration::from_millis(200)).await;
    assert_eq!(sfu_injected(control).await[0].frames_in, counted);

    let (status, muted) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bot.account.id),
            &alice,
            json!({ "server_mute": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{muted}");
    listener.idle(Duration::from_millis(150)).await;
    let before = listener.client.frames_from(bot.account.id);
    send_frames(&mut media, &OPUS_20MS, 5).await;
    listener.idle(Duration::from_millis(200)).await;
    assert_eq!(listener.client.frames_from(bot.account.id), before);
    let (status, unmuted) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bot.account.id),
            &alice,
            json!({ "server_mute": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{unmuted}");

    let (status, gagged) = server
        .put(
            &format!("/channels/{voice_channel}/overwrites/{}", bot.account.id),
            &alice,
            json!({ "target_kind": "member", "deny": SPEAK }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{gagged}");
    wait_voice(&mut bob_socket, bot.account.id, false).await;
    assert!(closed(&mut media).await);
    assert!(sfu_injected(control).await.is_empty());
    send_op(
        &mut gateway,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": voice_channel }),
    )
    .await;
    let refusal = dispatch_where(&mut gateway, "VOICE_STATE_REFUSED", |_| true).await;
    assert_eq!(refusal["code"], 40087);
    let (status, restored) = server
        .delete(
            &format!("/channels/{voice_channel}/overwrites/{}", bot.account.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{restored}");

    let update = join_bot_voice(&mut gateway, guild_id, voice_channel).await;
    let ticket = update["ticket"].as_str().expect("ticket").to_string();
    let (mut media, ready) = bot_voice(&server, &bot.account.token, &ticket).await;
    assert_eq!(ready["op"], "ready", "{ready}");
    send_frames(&mut media, &OPUS_20MS, 3).await;
    let mut injected_again = false;
    for _ in 0..50 {
        if !sfu_injected(control).await.is_empty() {
            injected_again = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(injected_again);
    let (status, selfish) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bot.account.id),
            &bot.account,
            json!({ "server_mute": false }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{selfish}");
    let (status, kicked) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bot.account.id),
            &alice,
            json!({ "disconnect": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kicked}");
    wait_voice(&mut bob_socket, bot.account.id, false).await;
    assert!(closed(&mut media).await);
    let mut cleared = false;
    for _ in 0..100 {
        if sfu_injected(control).await.is_empty() {
            cleared = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(cleared);
    let update = join_bot_voice(&mut gateway, guild_id, voice_channel).await;
    let ticket = update["ticket"].as_str().expect("ticket").to_string();
    let (mut media, ready) = bot_voice(&server, &bot.account.token, &ticket).await;
    assert_eq!(ready["op"], "ready", "{ready}");
    send_frames(&mut media, &OPUS_20MS, 3).await;
    drop(gateway);
    wait_voice(&mut bob_socket, bot.account.id, false).await;
    assert!(closed(&mut media).await);
    let mut emptied = false;
    for _ in 0..100 {
        if sfu_injected(control).await.is_empty() {
            emptied = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(emptied);
}

#[tokio::test]
async fn in_peer_to_peer_mode_bot_audio_reaches_listeners_over_the_relay_only() {
    let server = spawn_server(None).await;
    let alice = server.register("alice_relay_j45").await;
    let bob = server.register("bob_relay_j45").await;
    let guild_id = server.create_guild(&alice, "Salon J45", &[&bob]).await;
    let voice_channel = server.channel_of(&alice, guild_id, "voice").await;
    let stage = server
        .create_channel(&alice, guild_id, "Scène", "stage")
        .await;
    let bots = [
        server.create_bot(&alice, "Juke Un").await,
        server.create_bot(&alice, "Juke Deux").await,
        server.create_bot(&alice, "Juke Trois").await,
    ];
    for bot in &bots {
        server
            .install(
                &alice,
                bot,
                guild_id,
                VIEW_CHANNEL | SEND_MESSAGES | CONNECT | SPEAK,
            )
            .await;
    }
    let mut first = open_gateway(&server, &bots[0].account.token, None).await;
    let (status, joined) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id, "channel_id": voice_channel }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["mode"], "p2p");
    let mut bob_gateway = open_gateway(&server, &bob.token, None).await;
    let (mut relay, _) = connect_async(format!("{}/api/v1/voice/relay", server.ws))
        .await
        .expect("relay upgrade");
    relay
        .send(Message::Text(
            json!({ "op": "hello", "token": bob.token })
                .to_string()
                .into(),
        ))
        .await
        .expect("relay hello");

    send_op(
        &mut first,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": stage }),
    )
    .await;
    let refusal = dispatch_where(&mut first, "VOICE_STATE_REFUSED", |_| true).await;
    assert_eq!(refusal["code"], 40087);
    send_op(
        &mut first,
        OP_VOICE_STATE_UPDATE,
        json!({ "dm_id": alice.id }),
    )
    .await;
    let refusal = dispatch_where(&mut first, "VOICE_STATE_REFUSED", |_| true).await;
    assert_eq!(refusal["code"], 40087);

    let update = join_bot_voice(&mut first, guild_id, voice_channel).await;
    assert_eq!(update["mode"], "p2p");
    let ticket = update["ticket"].as_str().expect("ticket").to_string();
    let (mut media, ready) = bot_voice(&server, &bots[0].account.token, &ticket).await;
    assert_eq!(ready["op"], "ready", "{ready}");
    assert_eq!(ready["mode"], "p2p");
    send_frames(&mut media, &OPUS_20MS, 4).await;
    let heard = loop {
        let message = tokio::time::timeout(MEDIA_TIMEOUT, relay.next())
            .await
            .expect("relay frame")
            .and_then(Result::ok)
            .expect("relay open");
        if let Message::Binary(bytes) = message {
            break bytes.to_vec();
        }
    };
    let frame = RelayDownlink::parse(&heard).expect("downlink");
    assert_eq!(frame.sender, bots[0].account.id);
    assert_eq!(frame.payload, OPUS_20MS.as_slice());
    let uplink = {
        let mut bytes = vec![1u8, 0];
        bytes.extend_from_slice(&7u64.to_be_bytes());
        bytes.extend_from_slice(&[9, 9, 9]);
        bytes
    };
    relay
        .send(Message::Binary(uplink.into()))
        .await
        .expect("bob speaks");
    let silent = tokio::time::timeout(Duration::from_millis(300), async {
        loop {
            match media.next().await {
                Some(Ok(Message::Binary(_))) => return false,
                Some(Ok(_)) => {}
                _ => return true,
            }
        }
    })
    .await
    .unwrap_or(true);
    assert!(silent);

    let mut second = open_gateway(&server, &bots[1].account.token, None).await;
    join_bot_voice(&mut second, guild_id, voice_channel).await;
    let mut third = open_gateway(&server, &bots[2].account.token, None).await;
    send_op(
        &mut third,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": voice_channel }),
    )
    .await;
    let crowded = dispatch_where(&mut third, "VOICE_STATE_REFUSED", |_| true).await;
    assert_eq!(crowded["code"], 40088);

    let (status, reset) = server
        .post(
            &format!("/applications/{}/bot/reset-token", bots[0].application_id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    wait_voice(&mut bob_gateway, bots[0].account.id, false).await;
    assert!(closed(&mut media).await);
    let (_, stale) = bot_voice(&server, &bots[0].account.token, &ticket).await;
    assert_eq!(stale["op"], "error");
    let (status, removed) = server
        .delete(&format!("/applications/{}", bots[1].application_id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    wait_voice(&mut bob_gateway, bots[1].account.id, false).await;
    send_op(
        &mut third,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": voice_channel }),
    )
    .await;
    let admitted = dispatch_where(&mut third, "VOICE_SERVER_UPDATE", |data| {
        data["channel_id"].snowflake() == Some(voice_channel)
    })
    .await;
    assert_eq!(admitted["mode"], "p2p");
    send_op(
        &mut third,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": Value::Null }),
    )
    .await;
    wait_voice(&mut bob_gateway, bots[2].account.id, false).await;
}
