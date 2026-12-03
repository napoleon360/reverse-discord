use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const INTENT_GUILDS: u64 = 1;
const INTENT_GUILD_MESSAGES: u64 = 1 << 9;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(60);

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

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j51-ui-unused");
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
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server() -> TestServer {
    let config = test_config();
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
            .json(&json!({ "username": username, "password": "j51 correct horse battery" }))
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

async fn press(
    server: &TestServer,
    member: &Account,
    channel_id: Snowflake,
    message_id: Snowflake,
    custom_id: &str,
    values: &[String],
) -> (StatusCode, Value) {
    server
        .post(
            "/interactions",
            member,
            json!({ "type": "component", "channel_id": channel_id, "message_id": message_id,
                    "custom_id": custom_id, "values": values }),
        )
        .await
}

#[tokio::test]
async fn menus_keep_option_emojis_restrict_channel_types_and_preselect_their_defaults() {
    let server = spawn_server().await;
    let alice = server.register("alice_j51ui").await;
    let bob = server.register("bob_j51ui").await;
    let guild_id = server.create_guild(&alice, "Panneaux J51", &[&bob]).await;
    let text_id = server.channel_of(&alice, guild_id, "text").await;
    let voice_id = server.channel_of(&alice, guild_id, "voice").await;
    let logs_id = server
        .create_channel(&alice, guild_id, "journal", "text")
        .await;
    let bot = server.create_bot(&alice, "Nex").await;
    server
        .install(&alice, &bot, guild_id, VIEW_CHANNEL | SEND_MESSAGES)
        .await;
    server
        .intents(&alice, &bot, INTENT_GUILDS | INTENT_GUILD_MESSAGES)
        .await;
    let mut gateway = open_gateway(&server, &bot.account.token, None).await;

    let panel = json!({ "content": "Réglages", "components": [
        { "components": [{ "type": "select", "custom_id": "categorie", "placeholder": "Catégorie", "options": [
            { "label": "Journal", "value": "logs", "emoji": "📋", "description": "Salon des sanctions", "default": true },
            { "label": "Langue", "value": "langue" }
        ] }] },
        { "components": [{ "type": "channel_select", "custom_id": "journal", "min_values": 0,
            "channel_types": ["text"], "default_values": [logs_id.to_string()] }] },
        { "components": [{ "type": "role_select", "custom_id": "roles", "max_values": 2,
            "default_values": [] }] },
        { "components": [{ "type": "user_select", "custom_id": "membre",
            "default_values": [alice.id.to_string()] }] }
    ] });
    let (status, posted) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &bot.account,
            panel,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let panel_id = posted["id"].snowflake().expect("panel id");
    let (status, history) = server
        .get(&format!("/channels/{text_id}/messages?limit=5"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    let stored = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["id"].snowflake() == Some(panel_id))
        .expect("panel in history");
    let rows = &stored["app"]["components"];
    assert_eq!(rows[0]["components"][0]["options"][0]["emoji"], "📋");
    assert_eq!(rows[0]["components"][0]["options"][0]["default"], true);
    assert!(rows[0]["components"][0]["options"][1]
        .get("emoji")
        .is_none());
    assert_eq!(rows[1]["components"][0]["channel_types"], json!(["text"]));
    assert_eq!(
        rows[1]["components"][0]["default_values"],
        json!([logs_id.to_string()])
    );
    assert!(rows[2]["components"][0].get("default_values").is_none());
    assert_eq!(
        rows[3]["components"][0]["default_values"],
        json!([alice.id.to_string()])
    );

    let (status, voice) = press(
        &server,
        &bob,
        text_id,
        panel_id,
        "journal",
        &[voice_id.to_string()],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{voice}");
    let (status, picked) = press(
        &server,
        &bob,
        text_id,
        panel_id,
        "journal",
        &[logs_id.to_string()],
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{picked}");
    let chosen = interaction_for(&mut gateway, "component").await;
    assert_eq!(chosen["data"]["custom_id"], "journal");
    assert_eq!(chosen["data"]["component_type"], "channel_select");
    assert_eq!(chosen["data"]["values"], json!([logs_id.to_string()]));

    for (label, components) in [
        (
            "channel types on a role menu",
            json!([{ "type": "role_select", "custom_id": "r", "channel_types": ["text"] }]),
        ),
        (
            "more defaults than max_values",
            json!([{ "type": "channel_select", "custom_id": "c",
                     "default_values": [logs_id.to_string(), text_id.to_string()] }]),
        ),
        (
            "a default that is not an identifier",
            json!([{ "type": "user_select", "custom_id": "u", "default_values": ["bob"] }]),
        ),
        (
            "a repeated channel type",
            json!([{ "type": "channel_select", "custom_id": "c", "channel_types": ["text", "text"] }]),
        ),
        (
            "an option emoji over 32 characters",
            json!([{ "type": "select", "custom_id": "s", "options": [
                { "label": "A", "value": "a", "emoji": "x".repeat(33) }
            ] }]),
        ),
    ] {
        let (status, refused) = server
            .post(
                &format!("/channels/{text_id}/messages"),
                &bot.account,
                json!({ "content": "Refus", "components": [{ "components": components }] }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{label}: {refused}");
    }
}
