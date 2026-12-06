use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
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
const OP_PRESENCE: u64 = 3;
const OP_HELLO: u64 = 10;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const INTENT_GUILDS: u64 = 1;
const INTENT_GUILD_MESSAGES: u64 = 1 << 9;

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
    db: Db,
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
        ws: format!("ws://{addr}"),
        client: Client::new(),
        db,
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
async fn a_mentionable_menu_takes_members_and_roles_of_the_server_only() {
    let server = spawn_server().await;
    let alice = server.register("alice_j51e").await;
    let bob = server.register("bob_j51e").await;
    let outsider = server.register("carol_j51e").await;
    let guild_id = server.create_guild(&alice, "Mentions J51e", &[&bob]).await;
    let text_id = server.channel_of(&alice, guild_id, "text").await;
    let (status, role) = server
        .post(
            &format!("/guilds/{guild_id}/roles"),
            &alice,
            json!({ "name": "Équipe" }),
        )
        .await;
    assert!(status.is_success(), "{role}");
    let role_id = role["id"].snowflake().expect("role id");
    let bot = server.create_bot(&alice, "Nex").await;
    server
        .install(&alice, &bot, guild_id, VIEW_CHANNEL | SEND_MESSAGES)
        .await;
    server
        .intents(&alice, &bot, INTENT_GUILDS | INTENT_GUILD_MESSAGES)
        .await;
    let mut gateway = open_gateway(&server, &bot.account.token, None).await;

    let panel = json!({ "content": "Qui prévenir ?", "components": [
        { "components": [{ "type": "mentionable_select", "custom_id": "cibles", "min_values": 1,
            "max_values": 3, "placeholder": "Membres ou rôles" }] }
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
    let stored = &posted["app"]["components"][0]["components"][0];
    assert_eq!(stored["type"], "mentionable_select");
    assert_eq!(stored["max_values"], 3);

    let both = [bob.id.to_string(), role_id.to_string()];
    let (status, picked) = press(&server, &bob, text_id, panel_id, "cibles", &both).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{picked}");
    let chosen = interaction_for(&mut gateway, "component").await;
    assert_eq!(chosen["data"]["custom_id"], "cibles");
    assert_eq!(chosen["data"]["component_type"], "mentionable_select");
    assert_eq!(chosen["data"]["values"], json!(both));

    for (label, values) in [
        ("a stranger to the server", vec![outsider.id.to_string()]),
        ("a channel", vec![text_id.to_string()]),
        ("a word", vec!["everyone".to_string()]),
        ("nothing", Vec::new()),
        (
            "the same member twice",
            vec![bob.id.to_string(), bob.id.to_string()],
        ),
        (
            "four values",
            vec![
                alice.id.to_string(),
                bob.id.to_string(),
                role_id.to_string(),
                bot.account.id.to_string(),
            ],
        ),
    ] {
        let (status, body) = press(&server, &bob, text_id, panel_id, "cibles", &values).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{label}: {body}");
    }

    let (status, refused) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &bot.account,
            json!({ "content": "x", "components": [{ "components": [
                { "type": "mentionable_select", "custom_id": "m", "channel_types": ["text"] }
            ] }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
}

#[tokio::test]
async fn guild_counts_give_members_and_visible_presences_to_members_only() {
    let server = spawn_server().await;
    let alice = server.register("alice_j51e_counts").await;
    let bob = server.register("bob_j51e_counts").await;
    let outsider = server.register("carol_j51e_counts").await;
    let guild_id = server.create_guild(&alice, "Compteurs J51e", &[&bob]).await;
    let bot = server.create_bot(&alice, "Nex").await;
    server
        .install(&alice, &bot, guild_id, VIEW_CHANNEL | SEND_MESSAGES)
        .await;
    let path = format!("/guilds/{guild_id}/counts");

    let (status, quiet) = server.get(&path, &bot.account).await;
    assert_eq!(status, StatusCode::OK, "{quiet}");
    assert_eq!(quiet, json!({ "member_count": 3, "online_count": 0 }));

    let _alice_socket = open_gateway(&server, &alice.token, None).await;
    let bob_socket = open_gateway(&server, &bob.token, None).await;
    let (_, busy) = server.get(&path, &bot.account).await;
    assert_eq!(busy["online_count"], 2, "{busy}");
    let (status, same) = server.get(&path, &bob).await;
    assert_eq!(status, StatusCode::OK, "{same}");
    assert_eq!(same, busy);

    let (status, hidden) = server
        .put("/users/@me/status", &bob, json!({ "status": "offline" }))
        .await;
    assert!(status.is_success(), "{hidden}");
    let (_, discreet) = server.get(&path, &bot.account).await;
    assert_eq!(discreet["online_count"], 1, "{discreet}");
    assert_eq!(discreet["member_count"], 3);
    assert!(discreet.as_object().is_some_and(|fields| fields.len() == 2));

    drop(bob_socket);
    let (status, body) = server.get(&path, &outsider).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = server.raw(Method::GET, &path, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
}

async fn shown_activities(server: &TestServer, viewer: &Account, path: &str) -> Vec<String> {
    let (status, body) = server.get(path, viewer).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.as_object().is_some_and(|fields| fields.len() == 1));
    body["activities"]
        .as_array()
        .expect("a list of activities")
        .iter()
        .filter_map(|activity| activity["name"].as_str().map(str::to_string))
        .collect()
}

async fn activities_become(
    server: &TestServer,
    viewer: &Account,
    path: &str,
    wanted: &[&str],
) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..40 {
        seen = shown_activities(server, viewer, path).await;
        if seen == wanted {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    seen
}

#[tokio::test]
async fn the_official_bot_reads_only_the_activity_a_member_shares_with_servers() {
    let server = spawn_server().await;
    let alice = server.register("alice_j51e_game").await;
    let bob = server.register("bob_j51e_game").await;
    let outsider = server.register("carol_j51e_game").await;
    let guild_id = server.create_guild(&alice, "Jeux J51e", &[&bob]).await;
    let nex = server.create_bot(&alice, "Nex").await;
    let third = server.create_bot(&bob, "Curieux").await;
    for bot in [&nex, &third] {
        server
            .install(&alice, bot, guild_id, VIEW_CHANNEL | SEND_MESSAGES)
            .await;
    }
    let designated = rcord_db::repos::official_bot::designate(
        &server.db.pool,
        rcord_proto::ids::ApplicationId::from_u64(nex.application_id.as_u64()),
    )
    .await
    .expect("designation");
    assert!(designated.is_some());
    let path = format!("/guilds/{guild_id}/members/{}/activities", alice.id);
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis() as u64
        - 60_000;
    let game = json!({ "kind": "playing", "name": "Hades", "started_at": started });

    assert!(shown_activities(&server, &nex.account, &path)
        .await
        .is_empty());
    let mut alice_socket = open_gateway(&server, &alice.token, None).await;
    send_op(
        &mut alice_socket,
        OP_PRESENCE,
        json!({ "activities": [game.clone()] }),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        shown_activities(&server, &nex.account, &path)
            .await
            .is_empty(),
        "an activity kept for friends is not given to the official bot"
    );

    send_op(
        &mut alice_socket,
        OP_PRESENCE,
        json!({ "activities": [game.clone()], "activities_in_guilds": true }),
    )
    .await;
    assert_eq!(
        activities_become(&server, &nex.account, &path, &["Hades"]).await,
        ["Hades"]
    );
    assert_eq!(shown_activities(&server, &bob, &path).await, ["Hades"]);

    let (status, refused) = server.get(&path, &third.account).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, hidden) = server.get(&path, &outsider).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{hidden}");
    let (status, body) = server
        .get(
            &format!("/guilds/{guild_id}/members/{}/activities", outsider.id),
            &nex.account,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = server.raw(Method::GET, &path, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let (status, body) = server
        .get(&format!("/users/{}", alice.id), &nex.account)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");

    let (status, invisible) = server
        .put("/users/@me/status", &alice, json!({ "status": "offline" }))
        .await;
    assert!(status.is_success(), "{invisible}");
    assert!(activities_become(&server, &nex.account, &path, &[])
        .await
        .is_empty());
}
