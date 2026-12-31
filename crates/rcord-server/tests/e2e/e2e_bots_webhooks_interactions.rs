use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_INVALID_SESSION: u64 = 9;
const OP_HELLO: u64 = 10;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const MANAGE_GUILD: u64 = 1 << 8;
const ADMINISTRATOR: u64 = 1 << 11;
const ADD_REACTIONS: u64 = 1 << 13;
const MANAGE_WEBHOOKS: u64 = 1 << 20;
const INTENT_GUILDS: u64 = 1;
const INTENT_GUILD_MESSAGES: u64 = 1 << 9;
const INTENT_MESSAGE_CONTENT: u64 = 1 << 15;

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
    db: Db,
}

#[derive(Clone)]
struct Account {
    authorization: String,
    id: Snowflake,
}

struct Bot {
    account: Account,
    token: String,
    application_id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j31-unused");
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
    let state = AppState::new(db.clone(), config);
    let worker = crate::common::next_worker();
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
        db,
    }
}

fn sha256_hex(raw: &str) -> String {
    hex::encode(Sha256::digest(raw.as_bytes()))
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "j31 correct horse battery" }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        Account {
            authorization: format!("Bearer {}", body["token"].as_str().expect("token")),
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

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn public(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.raw(Method::POST, path, None, Some(body)).await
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

    async fn text_channel(&self, owner: &Account, guild_id: Snowflake) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{channels}");
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].snowflake())
            .expect("a text channel")
    }

    async fn create_bot(&self, owner: &Account, name: &str) -> Bot {
        let (status, created) = self
            .post(
                "/applications",
                owner,
                json!({ "name": name, "description": "Robot de test" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        let token = created["token"].as_str().expect("bot token").to_string();
        Bot {
            account: Account {
                authorization: format!("Bot {token}"),
                id: created["application"]["bot"]["id"]
                    .snowflake()
                    .expect("bot user id"),
            },
            token,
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

async fn next_dispatch(socket: &mut Socket) -> (String, Value) {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH {
            return (
                frame["t"].as_str().unwrap_or_default().to_string(),
                frame["d"].clone(),
            );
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

async fn open_gateway(server: &TestServer, token: &str, intents: Option<u64>) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let mut identify = json!({ "token": token });
    if let Some(intents) = intents {
        identify["intents"] = json!(intents);
    }
    send_op(&mut socket, OP_IDENTIFY, identify).await;
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    (socket, ready)
}

async fn connect_human(server: &TestServer, account: &Account) -> Socket {
    let token = account
        .authorization
        .strip_prefix("Bearer ")
        .expect("bearer token");
    open_gateway(server, token, None).await.0
}

async fn closing(socket: &mut Socket) -> (Option<u16>, String, Option<u64>) {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("gateway closes before timeout");
        match message {
            Some(Ok(Message::Close(Some(frame)))) => {
                return (Some(frame.code.into()), frame.reason.to_string(), None)
            }
            Some(Ok(Message::Text(text))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_INVALID_SESSION {
                    return (None, String::new(), Some(OP_INVALID_SESSION));
                }
            }
            Some(Ok(_)) => continue,
            _ => return (None, String::new(), None),
        }
    }
}

async fn drain(socket: &mut Socket) {
    while let Ok(Some(Ok(_))) = tokio::time::timeout(FRAME_TIMEOUT, socket.next()).await {}
}

async fn post_message(
    server: &TestServer,
    account: &Account,
    channel_id: Snowflake,
    body: Value,
) -> (StatusCode, Value) {
    server
        .post(&format!("/channels/{channel_id}/messages"), account, body)
        .await
}

#[tokio::test]
async fn incoming_webhooks_post_with_the_webhook_badge_and_are_rate_limited() {
    let server = spawn_server().await;
    let alice = server.register("alice_j31").await;
    let bob = server.register("bob_j31").await;
    let guild_id = server.create_guild(&alice, "Atelier J31", &[&bob]).await;
    let channel_id = server.text_channel(&alice, guild_id).await;
    let mut watcher = connect_human(&server, &alice).await;

    let (status, refused) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &bob,
            json!({ "channel_id": channel_id, "name": "Intrus" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, created) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &alice,
            json!({ "channel_id": channel_id, "name": "Pipeline CI" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let webhook_id = created["id"].snowflake().expect("webhook id");
    let token = created["token"]
        .as_str()
        .expect("token shown once")
        .to_string();
    let url = created["url"].as_str().expect("execution url").to_string();
    assert_eq!(url, format!("/api/v1/webhooks/{webhook_id}/{token}"));
    assert_eq!(token.len(), 64);
    let (status, listed) = server
        .get(&format!("/guilds/{guild_id}/webhooks"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    assert!(listed[0].get("token").is_none(), "{listed}");
    assert!(listed[0].get("url").is_none());
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM webhooks WHERE id = ?")
        .bind(webhook_id.as_u64() as i64)
        .fetch_one(&server.db.pool)
        .await
        .expect("stored hash");
    assert_eq!(stored, sha256_hex(&token));
    assert_ne!(stored, token);

    let execute = format!("/webhooks/{webhook_id}/{token}");
    let (status, posted) = server
        .public(
            &execute,
            json!({
                "content": "Build vert sur main",
                "username": "CI",
                "embeds": [{
                    "title": "Pipeline #42",
                    "description": "Tous les tests passent",
                    "color": 3066993,
                    "fields": [{ "name": "Durée", "value": "4 min", "inline": true }],
                    "footer": { "text": "rcord CI" }
                }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    assert_eq!(posted["author_bot"], true);
    assert_eq!(posted["author_id"].snowflake(), Some(webhook_id));
    assert_eq!(posted["app"]["webhook_id"].snowflake(), Some(webhook_id));
    assert_eq!(posted["app"]["author_name"], "CI");
    assert_eq!(posted["app"]["embeds"][0]["fields"][0]["inline"], true);
    let live = dispatch_where(&mut watcher, "MESSAGE_CREATE", |data| {
        data["content"] == "Build vert sur main"
    })
    .await;
    assert_eq!(live["author_bot"], true);
    assert_eq!(live["app"]["webhook_id"].snowflake(), Some(webhook_id));
    assert_eq!(live["app"]["embeds"][0]["title"], "Pipeline #42");

    let (status, history) = server
        .get(&format!("/channels/{channel_id}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let shown = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["content"] == "Build vert sur main")
        .expect("webhook message in history");
    assert_eq!(shown["author_bot"], true);
    assert_eq!(shown["app"]["author_name"], "CI");

    let (status, wrong) = server
        .public(
            &format!("/webhooks/{webhook_id}/{}", "0".repeat(64)),
            json!({ "content": "x" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{wrong}");
    let (status, local) = server
        .public(
            &execute,
            json!({ "content": "avatar local", "avatar_url": "/api/v1/avatars/123_abc.png" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{local}");
    assert_eq!(
        local["app"]["author_avatar_url"],
        "/api/v1/avatars/123_abc.png"
    );
    for hostile in [
        "https://127.0.0.1/avatar.png",
        "http://example.org/avatar.png",
    ] {
        let (status, refused) = server
            .public(&execute, json!({ "content": "x", "avatar_url": hostile }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{hostile}: {refused}");
        assert_eq!(refused["code"], 40046, "{hostile}");
    }
    let (status, fifth) = server
        .public(&execute, json!({ "content": "cinquième" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{fifth}");
    let (status, limited) = server
        .public(&execute, json!({ "content": "sixième" }))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{limited}");

    let (status, private_hook) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &alice,
            json!({ "channel_id": channel_id, "name": "Réseau interne", "avatar_url": "https://10.0.0.1/a.png" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{private_hook}");
    assert_eq!(private_hook["code"], 40046);

    let (status, _) = server
        .delete(&format!("/webhooks/{webhook_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .delete(&format!("/webhooks/{webhook_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(5_100)).await;
    let (status, _) = server.public(&execute, json!({ "content": "après" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, history) = server
        .get(&format!("/channels/{channel_id}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(history
        .as_array()
        .expect("history")
        .iter()
        .any(|message| message["app"]["author_name"] == "CI"));
    let (status, audit) = server
        .get(&format!("/guilds/{guild_id}/audit-logs"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    let actions: Vec<&str> = audit["entries"]
        .as_array()
        .or_else(|| audit.as_array())
        .expect("audit entries")
        .iter()
        .filter_map(|entry| entry["action_type"].as_str())
        .collect();
    assert!(actions.contains(&"webhook_create"), "{actions:?}");
    assert!(actions.contains(&"webhook_delete"), "{actions:?}");

    let (status, human_embed) = post_message(
        &server,
        &alice,
        channel_id,
        json!({ "content": "x", "embeds": [{ "title": "faux" }] }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{human_embed}");
    assert_eq!(human_embed["code"], 40044);

    let (status, role) = server
        .post(
            &format!("/guilds/{guild_id}/roles"),
            &alice,
            json!({ "name": "Intégrations", "permissions": VIEW_CHANNEL | SEND_MESSAGES | MANAGE_WEBHOOKS, "position": 3 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{role}");
    let role_id = role["id"].snowflake().expect("role id");
    let (status, _) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{role_id}", bob.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, delegated) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &bob,
            json!({ "channel_id": channel_id, "name": "Alertes" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{delegated}");
}

#[tokio::test]
async fn applications_hash_their_bot_token_and_install_with_a_clamped_dedicated_role() {
    let server = spawn_server().await;
    let alice = server.register("alice_apps").await;
    let bob = server.register("bob_apps").await;
    let carol = server.register("carol_apps").await;
    let guild_id = server.create_guild(&alice, "Usine", &[&bob]).await;
    let mut watcher = connect_human(&server, &alice).await;

    let echo = server.create_bot(&alice, "EchoBot").await;
    assert_eq!(echo.token.len(), 64);
    let stored: String = sqlx::query_scalar("SELECT bot_token_hash FROM applications WHERE id = ?")
        .bind(echo.application_id.as_u64() as i64)
        .fetch_one(&server.db.pool)
        .await
        .expect("stored token hash");
    assert_eq!(stored, sha256_hex(&echo.token));
    let (is_bot, password): (i64, String) =
        sqlx::query_as("SELECT is_bot, password_hash FROM users WHERE id = ?")
            .bind(echo.account.id.as_u64() as i64)
            .fetch_one(&server.db.pool)
            .await
            .expect("bot row");
    assert_eq!((is_bot, password.as_str()), (1, "!"));
    let (status, listed) = server.get("/applications", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    assert!(listed[0].get("token").is_none());
    assert_eq!(listed[0]["bot"]["bot"], true);
    assert_eq!(listed[0]["intents"], INTENT_GUILDS | INTENT_GUILD_MESSAGES);
    let username = listed[0]["bot"]["username"]
        .as_str()
        .expect("bot username")
        .to_string();
    assert!(username.contains('~'), "{username}");
    let (status, _) = server
        .raw(
            Method::POST,
            "/auth/login",
            None,
            Some(json!({ "username": username, "password": "!" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .get(&format!("/applications/{}", echo.application_id), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, me) = server.get("/users/me", &echo.account).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["bot"], true);
    let bearer = Account {
        authorization: format!("Bearer {}", echo.token),
        id: echo.account.id,
    };
    let (status, _) = server.get("/users/me", &bearer).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    for index in 0..10 {
        let (status, created) = server
            .post(
                "/applications",
                &carol,
                json!({ "name": format!("Robot {index}") }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{index}: {created}");
    }
    let (status, crowded) = server
        .post("/applications", &carol, json!({ "name": "Robot 10" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{crowded}");
    assert_eq!(crowded["code"], 40040);

    let (status, preview) = server
        .get(
            &format!("/applications/{}/install", echo.application_id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["name"], "EchoBot");
    assert_eq!(preview["reads_messages"], false);
    assert_eq!(preview["guilds"][0]["id"].snowflake(), Some(guild_id));
    assert_eq!(preview["guilds"][0]["installed"], false);
    let (status, bob_preview) = server
        .get(
            &format!("/applications/{}/install", echo.application_id),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bob_preview["guilds"].as_array().map(Vec::len), Some(0));
    let (status, refused) = server
        .post(
            &format!("/applications/{}/install", echo.application_id),
            &bob,
            json!({ "guild_id": guild_id, "permissions": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let wanted = VIEW_CHANNEL | SEND_MESSAGES | ADD_REACTIONS;
    let installed = server.install(&alice, &echo, guild_id, wanted).await;
    assert_eq!(installed["installed"], true);
    assert_eq!(installed["permissions"], wanted);
    let role_id = installed["role_id"].snowflake().expect("dedicated role");
    let arrival = dispatch_where(&mut watcher, "GUILD_MEMBER_ADD", |data| {
        data["user"]["id"].snowflake() == Some(echo.account.id)
    })
    .await;
    assert_eq!(arrival["user"]["bot"], true);
    let (status, roles) = server
        .get(&format!("/guilds/{guild_id}/roles"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let dedicated = roles
        .as_array()
        .expect("roles")
        .iter()
        .find(|role| role["id"].snowflake() == Some(role_id))
        .expect("role listed");
    assert_eq!(dedicated["name"], "EchoBot");
    assert_eq!(dedicated["position"], 1);
    let (status, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let bot_member = members
        .as_array()
        .expect("members")
        .iter()
        .find(|member| member["id"].snowflake() == Some(echo.account.id))
        .expect("bot member");
    assert_eq!(bot_member["bot"], true);
    assert!(members
        .as_array()
        .expect("members")
        .iter()
        .filter(|member| member["id"].snowflake() == Some(bob.id))
        .all(|member| member.get("bot").is_none()));
    let again = server.install(&alice, &echo, guild_id, ADMINISTRATOR).await;
    assert_eq!(again["role_id"].snowflake(), Some(role_id));
    assert_eq!(again["permissions"], wanted);
    let (status, profile) = server
        .get(&format!("/users/{}", echo.account.id), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{profile}");
    assert_eq!(profile["bot"], true);

    let (status, manager) = server
        .post(
            &format!("/guilds/{guild_id}/roles"),
            &alice,
            json!({ "name": "Gérance", "permissions": VIEW_CHANNEL | SEND_MESSAGES | MANAGE_GUILD, "position": 5 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{manager}");
    let manager_id = manager["id"].snowflake().expect("manager role");
    let (status, _) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{manager_id}", bob.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let spy = server.create_bot(&bob, "Spy").await;
    let clamped = server
        .install(
            &bob,
            &spy,
            guild_id,
            ADMINISTRATOR | SEND_MESSAGES | VIEW_CHANNEL,
        )
        .await;
    assert_eq!(clamped["permissions"], VIEW_CHANNEL | SEND_MESSAGES);
    let (status, audit) = server
        .get(&format!("/guilds/{guild_id}/audit-logs"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let entries = audit["entries"]
        .as_array()
        .or_else(|| audit.as_array())
        .expect("audit entries");
    assert!(entries
        .iter()
        .any(|entry| entry["action_type"] == "bot_add"));

    let (status, friend) = server
        .post("/friends", &alice, json!({ "user_id": echo.account.id }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{friend}");
    assert_eq!(friend["code"], 40048);
    let (status, dm) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [echo.account.id] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{dm}");
    assert_eq!(dm["code"], 40048);

    let (status, _) = server
        .delete(&format!("/guilds/{guild_id}/members/me"), &spy.account)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, roles) = server
        .get(&format!("/guilds/{guild_id}/roles"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!roles
        .as_array()
        .expect("roles")
        .iter()
        .any(|role| role["name"] == "Spy"));

    let (status, _) = server
        .delete(&format!("/applications/{}", echo.application_id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.get("/users/me", &echo.account).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    dispatch_where(&mut watcher, "GUILD_MEMBER_REMOVE", |data| {
        data["user_id"].snowflake() == Some(echo.account.id)
    })
    .await;
}

#[tokio::test]
async fn bot_gateway_filters_intents_and_slash_command_interactions_round_trip() {
    let server = spawn_server().await;
    let alice = server.register("alice_slash").await;
    let bob = server.register("bob_slash").await;
    let guild_id = server.create_guild(&alice, "Commandes", &[&bob]).await;
    let other_guild = server.create_guild(&bob, "Ailleurs", &[]).await;
    let channel_id = server.text_channel(&alice, guild_id).await;
    let echo = server.create_bot(&alice, "EchoBot").await;
    server
        .install(&alice, &echo, guild_id, VIEW_CHANNEL | SEND_MESSAGES)
        .await;
    let mut alice_socket = connect_human(&server, &alice).await;
    let mut bob_socket = connect_human(&server, &bob).await;

    let (mut bot, ready) = open_gateway(
        &server,
        &format!("Bot {}", echo.token),
        Some(INTENT_GUILDS | INTENT_GUILD_MESSAGES | INTENT_MESSAGE_CONTENT),
    )
    .await;
    assert_eq!(ready["user"]["bot"], true);
    assert_eq!(
        ready["application"]["id"].snowflake(),
        Some(echo.application_id)
    );
    assert_eq!(
        ready["application"]["intents"],
        INTENT_GUILDS | INTENT_GUILD_MESSAGES
    );
    assert!(ready["guilds"]
        .as_array()
        .expect("guilds")
        .iter()
        .any(|guild| guild["id"].snowflake() == Some(guild_id)));

    let (status, _) = post_message(
        &server,
        &alice,
        channel_id,
        json!({ "content": "réunion à 14 h" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (event, hidden) = next_dispatch(&mut bot).await;
    assert_eq!(event, "MESSAGE_CREATE");
    assert_eq!(hidden["content"], "");
    let (status, _) = post_message(
        &server,
        &alice,
        channel_id,
        json!({ "content": format!("<@{}> ping", echo.account.id) }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (event, mentioned) = next_dispatch(&mut bot).await;
    assert_eq!(event, "MESSAGE_CREATE");
    assert!(mentioned["content"]
        .as_str()
        .unwrap_or_default()
        .ends_with("ping"));

    let carol = server.register("carol_slash").await;
    let (status, invite) = server
        .post(&format!("/guilds/{guild_id}/invites"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let code = invite["code"].as_str().expect("code").to_string();
    let (status, _) = server
        .post(&format!("/invites/{code}"), &carol, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    dispatch_where(&mut alice_socket, "GUILD_MEMBER_ADD", |data| {
        data["user"]["id"].snowflake() == Some(carol.id)
    })
    .await;
    let (status, _) = server
        .put("/users/@me/status", &alice, json!({ "status": "idle" }))
        .await;
    assert!(status.is_success(), "{status}");
    let (status, intents) = server
        .put(
            &format!("/applications/{}/intents", echo.application_id),
            &alice,
            json!({ "intents": INTENT_GUILDS | INTENT_GUILD_MESSAGES | INTENT_MESSAGE_CONTENT }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{intents}");
    let (_, preview) = server
        .get(
            &format!("/applications/{}/install", echo.application_id),
            &alice,
        )
        .await;
    assert_eq!(preview["reads_messages"], true, "{preview}");
    let (status, _) = post_message(
        &server,
        &alice,
        channel_id,
        json!({ "content": "contenu visible" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (event, granted) = next_dispatch(&mut bot).await;
    assert_eq!(event, "MESSAGE_CREATE", "{granted}");
    assert_eq!(granted["content"], "contenu visible");

    let echo_spec = json!([{
        "name": "echo",
        "description": "Répète le texte",
        "options": [{ "name": "text", "description": "Texte à répéter", "type": "string", "required": true }]
    }]);
    let (status, refused) = server
        .put(
            &format!("/applications/{}/commands", echo.application_id),
            &bob,
            echo_spec.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let crowded: Vec<Value> = (0..51)
        .map(|index| json!({ "name": format!("c{index}"), "description": "trop" }))
        .collect();
    let (status, limited) = server
        .put(
            &format!("/applications/{}/commands", echo.application_id),
            &echo.account,
            Value::Array(crowded),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{limited}");
    assert_eq!(limited["code"], 40047);
    let (status, commands) = server
        .put(
            &format!("/applications/{}/commands", echo.application_id),
            &echo.account,
            echo_spec,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{commands}");
    let command_id = commands[0]["id"].snowflake().expect("command id");
    let update = dispatch_where(&mut bob_socket, "APPLICATION_COMMANDS_UPDATE", |_| true).await;
    assert_eq!(
        update["application_id"].snowflake(),
        Some(echo.application_id)
    );
    let (status, available) = server
        .get(&format!("/guilds/{guild_id}/commands"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(available[0]["name"], "echo");
    assert_eq!(available[0]["application_name"], "EchoBot");
    assert_eq!(available[0]["options"][0]["type"], "string");
    let (status, elsewhere) = server
        .get(&format!("/guilds/{other_guild}/commands"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(elsewhere.as_array().map(Vec::len), Some(0));

    let (status, missing) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": command_id, "options": [] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{missing}");
    let (status, accepted) = server
        .post(
            "/interactions",
            &bob,
            json!({
                "type": "command",
                "channel_id": channel_id,
                "command_id": command_id,
                "options": [{ "name": "text", "value": "bonjour" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    assert_eq!(accepted["deadline_ms"], 5000);
    let interaction = dispatch_where(&mut bot, "INTERACTION_CREATE", |_| true).await;
    assert_eq!(interaction["id"], accepted["id"]);
    assert_eq!(interaction["user"]["id"].snowflake(), Some(bob.id));
    assert_eq!(interaction["data"]["type"], "command");
    assert_eq!(interaction["data"]["name"], "echo");
    assert_eq!(interaction["data"]["options"][0]["value"], "bonjour");
    let interaction_id = interaction["id"].as_str().expect("id").to_string();
    let interaction_token = interaction["token"].as_str().expect("token").to_string();
    let callback = format!("/interactions/{interaction_id}/{interaction_token}/callback");
    let reply = json!({
        "type": "channel_message",
        "data": {
            "content": "bonjour",
            "embeds": [{
                "title": "Écho",
                "description": "bonjour",
                "color": 5793266,
                "fields": [{ "name": "Demandé par", "value": "bob_slash", "inline": true }],
                "footer": { "text": "EchoBot" }
            }],
            "components": [
                { "components": [
                    { "type": "button", "style": "primary", "label": "Encore", "custom_id": "again" },
                    { "type": "button", "style": "link", "label": "Doc", "url": "https://example.org/doc" }
                ] },
                { "components": [
                    { "type": "select", "custom_id": "color", "placeholder": "Couleur", "options": [
                        { "label": "Rouge", "value": "rouge" },
                        { "label": "Vert", "value": "vert" }
                    ] }
                ] }
            ]
        }
    });
    let (status, posted) = server.public(&callback, reply.clone()).await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    assert_eq!(posted["author_id"].snowflake(), Some(echo.account.id));
    assert_eq!(posted["author_bot"], true);
    assert_eq!(posted["app"]["interaction"]["name"], "echo");
    assert_eq!(
        posted["app"]["interaction"]["user_id"].snowflake(),
        Some(bob.id)
    );
    let message_id = posted["id"].snowflake().expect("message id");
    let live = dispatch_where(&mut bob_socket, "MESSAGE_CREATE", |data| {
        data["id"].snowflake() == Some(message_id)
    })
    .await;
    assert_eq!(live["app"]["embeds"][0]["fields"][0]["name"], "Demandé par");
    assert_eq!(
        live["app"]["components"][1]["components"][0]["type"],
        "select"
    );
    let (status, twice) = server.public(&callback, reply).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{twice}");
    assert_eq!(twice["code"], 40049);

    let (status, link) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "component", "channel_id": channel_id, "message_id": message_id, "custom_id": "nothing" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{link}");
    let (status, wrong_value) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "component", "channel_id": channel_id, "message_id": message_id, "custom_id": "color", "values": ["noir"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong_value}");
    let (status, clicked) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "component", "channel_id": channel_id, "message_id": message_id, "custom_id": "again" }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{clicked}");
    let press = dispatch_where(&mut bot, "INTERACTION_CREATE", |_| true).await;
    assert_eq!(press["data"]["type"], "component");
    assert_eq!(press["data"]["custom_id"], "again");
    assert_eq!(press["data"]["component_type"], "button");
    assert_eq!(press["message"]["id"].snowflake(), Some(message_id));
    let press_callback = format!(
        "/interactions/{}/{}/callback",
        press["id"].as_str().expect("id"),
        press["token"].as_str().expect("token")
    );
    let (status, whisper) = server
        .public(
            &press_callback,
            json!({
                "type": "channel_message",
                "data": {
                    "content": "Visible uniquement par toi",
                    "ephemeral": true,
                    "components": [{ "components": [
                        { "type": "button", "style": "success", "label": "Compris", "custom_id": "ok" }
                    ] }]
                }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{whisper}");
    assert_eq!(whisper["app"]["ephemeral"], true);
    assert_eq!(whisper["app"]["interaction"]["control"], "button");
    let ephemeral_id = whisper["id"].snowflake().expect("ephemeral id");
    let private = dispatch_where(&mut bob_socket, "MESSAGE_CREATE", |data| {
        data["id"].snowflake() == Some(ephemeral_id)
    })
    .await;
    assert_eq!(private["app"]["ephemeral"], true);
    assert_eq!(private["content"], "Visible uniquement par toi");
    let (status, _) = post_message(
        &server,
        &alice,
        channel_id,
        json!({ "content": "repère public" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let marker = dispatch_where(&mut alice_socket, "MESSAGE_CREATE", |data| {
        data["id"].snowflake() == Some(ephemeral_id) || data["content"] == "repère public"
    })
    .await;
    assert_eq!(
        marker["content"], "repère public",
        "the ephemeral reply leaked"
    );
    let (status, history) = server
        .get(&format!("/channels/{channel_id}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!history
        .as_array()
        .expect("history")
        .iter()
        .any(|message| message["id"].snowflake() == Some(ephemeral_id)));
    let (status, stolen) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "component", "channel_id": channel_id, "message_id": ephemeral_id, "custom_id": "ok" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{stolen}");
    let (status, _) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "component", "channel_id": channel_id, "message_id": ephemeral_id, "custom_id": "ok" }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let acknowledged = dispatch_where(&mut bot, "INTERACTION_CREATE", |_| true).await;
    assert_eq!(acknowledged["message"]["app"]["ephemeral"], true);
    let ack_callback = format!(
        "/interactions/{}/{}/callback",
        acknowledged["id"].as_str().expect("id"),
        acknowledged["token"].as_str().expect("token")
    );
    let (status, updated_ephemeral) = server
        .public(
            &ack_callback,
            json!({ "type": "update_message", "data": { "content": "Merci !" } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated_ephemeral}");
    let private_update = dispatch_where(&mut bob_socket, "MESSAGE_UPDATE", |data| {
        data["id"].snowflake() == Some(ephemeral_id)
    })
    .await;
    assert_eq!(private_update["content"], "Merci !");

    let (status, picked) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "component", "channel_id": channel_id, "message_id": message_id, "custom_id": "color", "values": ["vert"] }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{picked}");
    let chosen = dispatch_where(&mut bot, "INTERACTION_CREATE", |_| true).await;
    assert_eq!(chosen["data"]["component_type"], "select");
    assert_eq!(chosen["data"]["values"], json!(["vert"]));
    let chosen_callback = format!(
        "/interactions/{}/{}/callback",
        chosen["id"].as_str().expect("id"),
        chosen["token"].as_str().expect("token")
    );
    let (status, revised) = server
        .public(
            &chosen_callback,
            json!({
                "type": "update_message",
                "data": {
                    "content": "Couleur choisie : vert",
                    "embeds": [{ "title": "Vert", "color": 3066993 }]
                }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{revised}");
    let revision = dispatch_where(&mut bob_socket, "MESSAGE_UPDATE", |data| {
        data["id"].snowflake() == Some(message_id)
    })
    .await;
    assert_eq!(revision["content"], "Couleur choisie : vert");
    assert_eq!(revision["app"]["embeds"][0]["title"], "Vert");
    assert!(revision["app"].get("components").is_none(), "{revision}");

    let (status, _) = server
        .post(
            "/interactions",
            &alice,
            json!({
                "type": "command",
                "channel_id": channel_id,
                "command_id": command_id,
                "options": [{ "name": "text", "value": "seconde" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let second = dispatch_where(&mut bot, "INTERACTION_CREATE", |_| true).await;
    let (status, menu_message) = server
        .public(
            &format!(
                "/interactions/{}/{}/callback",
                second["id"].as_str().expect("id"),
                second["token"].as_str().expect("token")
            ),
            json!({
                "type": "channel_message",
                "data": {
                    "content": "Choisissez",
                    "components": [{ "components": [
                        { "type": "select", "custom_id": "tone", "options": [
                            { "label": "Calme", "value": "calme" },
                            { "label": "Vif", "value": "vif" }
                        ] }
                    ] }]
                }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{menu_message}");
    let menu_id = menu_message["id"].snowflake().expect("menu message");
    let (status, rule) = server
        .post(
            &format!("/guilds/{guild_id}/automod/rules"),
            &alice,
            json!({
                "name": "Mot interdit",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["interdit"] },
                "actions": [{ "type": "block_message" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    let pick = |value: &str| {
        json!({
            "type": "component",
            "channel_id": channel_id,
            "message_id": menu_id,
            "custom_id": "tone",
            "values": [value]
        })
    };
    let (status, _) = server.post("/interactions", &alice, pick("calme")).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let screened = dispatch_where(&mut bot, "INTERACTION_CREATE", |_| true).await;
    let (status, blocked) = server
        .public(
            &format!(
                "/interactions/{}/{}/callback",
                screened["id"].as_str().expect("id"),
                screened["token"].as_str().expect("token")
            ),
            json!({
                "type": "update_message",
                "data": { "content": "Choix", "embeds": [{ "title": "Ton interdit" }] }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{blocked}");
    assert_eq!(
        blocked["code"], 40034,
        "AutoMod reads the embed text of an update"
    );
    let (status, timeout) = server
        .call(
            Method::PATCH,
            &format!("/guilds/{guild_id}/members/{}/timeout", echo.account.id),
            &alice,
            Some(json!({ "duration_secs": 600 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{timeout}");
    let (status, _) = server.post("/interactions", &alice, pick("vif")).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let silenced = dispatch_where(&mut bot, "INTERACTION_CREATE", |_| true).await;
    let (status, refused) = server
        .public(
            &format!(
                "/interactions/{}/{}/callback",
                silenced["id"].as_str().expect("id"),
                silenced["token"].as_str().expect("token")
            ),
            json!({ "type": "update_message", "data": { "content": "Ton vif" } }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(
        refused["code"], 40035,
        "a timed out bot cannot rewrite its message"
    );
    let (status, untouched) = server
        .get(&format!("/channels/{channel_id}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(untouched
        .as_array()
        .expect("history")
        .iter()
        .any(|message| message["id"].snowflake() == Some(menu_id)
            && message["content"] == "Choisissez"));
    let (status, _) = server
        .call(
            Method::PATCH,
            &format!("/guilds/{guild_id}/members/{}/timeout", echo.account.id),
            &alice,
            Some(json!({ "duration_secs": null })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, owner) = server
        .put(
            &format!("/guilds/{guild_id}/owner"),
            &alice,
            json!({ "user_id": echo.account.id }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{owner}");
    assert_eq!(owner["code"], 40048);

    let (status, _) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": command_id, "options": [{ "name": "text", "value": "trop tard" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let late = dispatch_where(&mut bot, "INTERACTION_CREATE", |_| true).await;
    tokio::time::sleep(Duration::from_millis(5_300)).await;
    let (status, expired) = server
        .public(
            &format!(
                "/interactions/{}/{}/callback",
                late["id"].as_str().expect("id"),
                late["token"].as_str().expect("token")
            ),
            json!({ "type": "channel_message", "data": { "content": "trop tard" } }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{expired}");

    let (status, own_embed) = post_message(
        &server,
        &echo.account,
        channel_id,
        json!({ "content": "", "embeds": [{ "title": "Annonce du robot" }] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{own_embed}");
    assert_eq!(own_embed["app"]["embeds"][0]["title"], "Annonce du robot");
    assert_eq!(
        own_embed["app"]["application_id"].snowflake(),
        Some(echo.application_id)
    );
}

#[tokio::test]
async fn bots_are_rate_limited_isolated_and_held_to_human_permissions() {
    let server = spawn_server().await;
    let alice = server.register("alice_limits").await;
    let bob = server.register("bob_limits").await;
    let guild_id = server.create_guild(&alice, "Bastion", &[&bob]).await;
    let foreign_guild = server.create_guild(&bob, "Chez Bob", &[]).await;
    let foreign_channel = server.text_channel(&bob, foreign_guild).await;
    let channel_id = server.text_channel(&alice, guild_id).await;
    let echo = server.create_bot(&alice, "EchoBot").await;
    let spy = server.create_bot(&alice, "Spy").await;
    let relay = server.create_bot(&alice, "Relay").await;
    for bot in [&echo, &spy] {
        server
            .install(&alice, bot, guild_id, VIEW_CHANNEL | SEND_MESSAGES)
            .await;
    }

    for attempt in 0..20 {
        let (status, _) = server.get("/users/me", &spy.account).await;
        assert_eq!(status, StatusCode::OK, "request {attempt}");
    }
    let (status, limited) = server.get("/users/me", &spy.account).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{limited}");
    let (status, _) = server.get("/users/me", &echo.account).await;
    assert_eq!(status, StatusCode::OK, "another bot keeps its own budget");
    let (status, _) = server.get("/users/me", &alice).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = server
        .get(&format!("/guilds/{foreign_guild}/channels"), &echo.account)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post_message(
        &server,
        &echo.account,
        foreign_channel,
        json!({ "content": "intrusion" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for (method, path, body) in [
        (Method::GET, "/users/@me/settings", None),
        (Method::POST, "/guilds", Some(json!({ "name": "Robots" }))),
        (Method::GET, "/dms", None),
        (Method::GET, "/applications", None),
        (Method::GET, "/friends", None),
    ] {
        let (status, _) = server.call(method, path, &echo.account, body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }

    let (status, category) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "Staff", "kind": "category" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{category}");
    let category_id = category["id"].snowflake().expect("category id");
    let (status, staff) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "conseil", "kind": "text", "parent_id": category_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{staff}");
    let staff_id = staff["id"].snowflake().expect("staff channel");
    let (status, overwrite) = server
        .put(
            &format!("/channels/{category_id}/overwrites/{guild_id}"),
            &alice,
            json!({ "target_kind": "role", "allow": 0, "deny": VIEW_CHANNEL }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{overwrite}");
    let (status, _) = post_message(
        &server,
        &echo.account,
        staff_id,
        json!({ "content": "je vois tout" }),
    )
    .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status}"
    );
    let (status, _) = server
        .get(&format!("/channels/{staff_id}/messages"), &echo.account)
        .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status}"
    );
    let (status, _) = post_message(
        &server,
        &bob,
        staff_id,
        json!({ "content": "moi non plus" }),
    )
    .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "the bot is held to the same inheritance as a human"
    );

    let (status, intents) = server
        .put(
            &format!("/applications/{}/intents", echo.application_id),
            &alice,
            json!({ "intents": INTENT_GUILDS | INTENT_GUILD_MESSAGES | INTENT_MESSAGE_CONTENT }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{intents}");
    let (mut bot, ready) = open_gateway(
        &server,
        &format!("Bot {}", echo.token),
        Some(INTENT_GUILDS | INTENT_GUILD_MESSAGES | INTENT_MESSAGE_CONTENT),
    )
    .await;
    assert_eq!(
        ready["application"]["intents"],
        INTENT_GUILDS | INTENT_GUILD_MESSAGES | INTENT_MESSAGE_CONTENT
    );
    let (status, _) = post_message(
        &server,
        &alice,
        staff_id,
        json!({ "content": "secret du conseil" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_message(
        &server,
        &alice,
        channel_id,
        json!({ "content": "annonce publique" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (event, seen) = next_dispatch(&mut bot).await;
    assert_eq!(event, "MESSAGE_CREATE");
    assert_eq!(seen["content"], "annonce publique", "{seen}");

    let mut sessions = Vec::new();
    for expected in 1..=2u64 {
        let (socket, ready) = open_gateway(&server, &format!("Bot {}", relay.token), None).await;
        assert_eq!(ready["application"]["sessions"], expected, "{ready}");
        sessions.push(socket);
    }
    let (mut crowded, _) = connect_async(&server.gateway).await.expect("upgrade");
    assert_eq!(next_frame(&mut crowded).await["op"], OP_HELLO);
    send_op(
        &mut crowded,
        OP_IDENTIFY,
        json!({ "token": format!("Bot {}", relay.token) }),
    )
    .await;
    let (code, _, _) = closing(&mut crowded).await;
    assert_eq!(code, Some(4014));
    let (mut looping, _) = connect_async(&server.gateway).await.expect("upgrade");
    assert_eq!(next_frame(&mut looping).await["op"], OP_HELLO);
    send_op(
        &mut looping,
        OP_IDENTIFY,
        json!({ "token": format!("Bot {}", relay.token) }),
    )
    .await;
    let (code, reason, _) = closing(&mut looping).await;
    assert_eq!(code, Some(4013), "{reason}");
    assert!(reason.contains("retry_after="), "{reason}");
    drop(sessions);

    let (status, reset) = server
        .post(
            &format!("/applications/{}/bot/reset-token", echo.application_id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    let fresh = reset["token"].as_str().expect("new token").to_string();
    assert_ne!(fresh, echo.token);
    let (code, _, op) = closing(&mut bot).await;
    assert!(
        op == Some(OP_INVALID_SESSION) || code.is_some(),
        "the revoked bot session is closed"
    );
    drain(&mut bot).await;
    let (status, _) = server.get("/users/me", &echo.account).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let renewed = Account {
        authorization: format!("Bot {fresh}"),
        id: echo.account.id,
    };
    let (status, _) = server.get("/users/me", &renewed).await;
    assert_eq!(status, StatusCode::OK);

    let (status, commands) = server
        .put(
            &format!("/applications/{}/commands", echo.application_id),
            &renewed,
            json!([{ "name": "ping", "description": "Répond pong" }]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{commands}");
    let command_id = commands[0]["id"].snowflake().expect("command");
    let (status, offline) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": command_id }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{offline}");
    assert_eq!(offline["code"], 40041);
    let (status, hidden) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "command", "channel_id": staff_id, "command_id": command_id }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{hidden}");
    assert_eq!(hidden["code"], 40045);
}
