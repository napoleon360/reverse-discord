use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{GuildId, Snowflake, SnowflakeGenerator, UserId};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

use crate::common;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const TOTP_KEY: &str = "j47d security remediation administrator sealing key 0123456789";
const PASSWORD: &str = "j47d correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const MANAGE_MESSAGES: u64 = 1 << 2;
const CONNECT: u64 = 1 << 3;
const SPEAK: u64 = 1 << 4;
const MANAGE_CHANNELS: u64 = 1 << 7;
const MANAGE_ROLES: u64 = 1 << 22;
const MANAGE_GUILD: u64 = 1 << 8;
const KICK_MEMBERS: u64 = 1 << 9;
const BAN_MEMBERS: u64 = 1 << 10;
const ADMINISTRATOR: u64 = 1 << 11;
const ATTACH_FILES: u64 = 1 << 12;
const ADD_REACTIONS: u64 = 1 << 13;
const MODERATE_MEMBERS: u64 = 1 << 17;
const MANAGE_WEBHOOKS: u64 = 1 << 20;
const EVERYONE: u64 = VIEW_CHANNEL | SEND_MESSAGES | CONNECT | SPEAK | ATTACH_FILES | ADD_REACTIONS;
const TIMED_OUT_CODE: i64 = 40035;
const MANAGED_ROLE_CODE: i64 = 40097;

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
    pool: SqlitePool,
}

#[derive(Clone)]
struct Account {
    authorization: String,
    token: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j47d-unused");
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

async fn spawn_with(prepare: impl FnOnce(&mut AppState)) -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let pool = db.pool.clone();
    let mut state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    state.totp_vault = std::sync::Arc::new(rcord_server::auth::vault::TotpVault::from_sources(&[
        TOTP_KEY,
    ]));
    let worker = crate::common::next_worker();
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    prepare(&mut state);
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
        pool,
    }
}

async fn spawn_server() -> TestServer {
    spawn_with(|_| {}).await
}

fn code_of(body: &Value) -> i64 {
    body["code"].as_i64().unwrap_or_default()
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .public(
                Method::POST,
                "/auth/register",
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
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

    async fn public(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.raw(method, path, None, body).await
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

    async fn admin(&self, username: &str) -> Account {
        let account = self.register(username).await;
        rcord_db::repos::instance::set_admin_by_username(&self.pool, username, true)
            .await
            .expect("promotion");
        common::arm_admin(
            &self.client,
            &format!("{}/api/v1", self.http),
            &account.token,
            PASSWORD,
        )
        .await;
        account
    }

    async fn invite(&self, owner: &Account, guild_id: Snowflake) -> String {
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        invite["code"].as_str().expect("invite code").to_string()
    }

    async fn create_guild(&self, owner: &Account, name: &str, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let code = self.invite(owner, guild_id).await;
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

    async fn role(&self, owner: &Account, guild_id: Snowflake, spec: Value) -> Snowflake {
        let (status, role) = self
            .post(&format!("/guilds/{guild_id}/roles"), owner, spec)
            .await;
        assert_eq!(status, StatusCode::OK, "{role}");
        role["id"].snowflake().expect("role id")
    }

    async fn grant(&self, owner: &Account, guild_id: Snowflake, member: &Account, role: Snowflake) {
        let (status, body) = self
            .put(
                &format!("/guilds/{guild_id}/members/{}/roles/{role}", member.id),
                owner,
                json!({}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn hide(&self, owner: &Account, guild_id: Snowflake, channel_id: Snowflake) {
        let (status, body) = self
            .put(
                &format!("/channels/{channel_id}/overwrites/{guild_id}"),
                owner,
                json!({ "target_kind": "role", "allow": 0, "deny": VIEW_CHANNEL }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn say(&self, author: &Account, channel_id: Snowflake, content: &str) -> Snowflake {
        let (status, message) = self
            .post(
                &format!("/channels/{channel_id}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        message["id"].snowflake().expect("message id")
    }

    async fn time_out(&self, actor: &Account, guild_id: Snowflake, target: &Account) {
        let (status, body) = self
            .patch(
                &format!("/guilds/{guild_id}/members/{}/timeout", target.id),
                actor,
                json!({ "duration_secs": 3_600 }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}

fn timed_out(status: StatusCode, body: &Value) -> bool {
    status == StatusCode::FORBIDDEN && code_of(body) == TIMED_OUT_CODE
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

async fn open_gateway(server: &TestServer, token: &str) -> Socket {
    let (mut socket, _) = connect_async(format!("{}/gateway", server.ws))
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": token })).await;
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

#[tokio::test]
async fn channel_managers_cannot_reach_channels_hidden_from_them() {
    let server = spawn_server().await;
    let alice = server.register("alice47d").await;
    let bob = server.register("bob47d").await;
    let guild_id = server.create_guild(&alice, "Cachettes", &[&bob]).await;
    let managers = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Gestion", "permissions": EVERYONE | MANAGE_CHANNELS | MANAGE_ROLES, "position": 3 }),
        )
        .await;
    server.grant(&alice, guild_id, &bob, managers).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let staff = server
        .create_channel(&alice, guild_id, "staff", "text")
        .await;
    let lobby = server
        .create_channel(&alice, guild_id, "Public", "category")
        .await;
    server.hide(&alice, guild_id, staff).await;
    server.say(&alice, staff, "réunion du staff").await;

    let (status, _) = server
        .get(&format!("/channels/{staff}/messages?limit=10"), &bob)
        .await;
    assert_ne!(status, StatusCode::OK, "bob cannot read the staff room");

    let (status, body) = server
        .put(
            &format!("/channels/{staff}/overwrites/{}", bob.id),
            &bob,
            json!({ "target_kind": "member", "allow": VIEW_CHANNEL, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "overwrite: {body}");
    let (status, body) = server
        .delete(&format!("/channels/{staff}/overwrites/{guild_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "overwrite removal: {body}");
    let (status, body) = server
        .post(
            &format!("/channels/{staff}/sync-permissions"),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "sync: {body}");
    let (status, body) = server
        .patch(
            &format!("/channels/{staff}"),
            &bob,
            json!({ "parent_id": lobby.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "reparent: {body}");
    let (status, body) = server
        .patch(
            &format!("/guilds/{guild_id}/channels"),
            &bob,
            json!([{ "id": staff.to_string(), "position": 0, "parent_id": lobby.to_string() }]),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "reorder: {body}");
    let (status, body) = server.delete(&format!("/channels/{staff}"), &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "delete: {body}");
    let (status, messages) = server
        .get(&format!("/channels/{staff}/messages?limit=10"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{messages}");
    assert_eq!(messages.as_array().map(Vec::len), Some(1));

    let (status, body) = server
        .put(
            &format!("/channels/{general}/overwrites/{}", bob.id),
            &bob,
            json!({ "target_kind": "member", "allow": MANAGE_MESSAGES, "deny": 0 }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "grant beyond the channel: {body}"
    );
    let others = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Autres", "permissions": EVERYONE, "position": 1 }),
        )
        .await;
    let (status, body) = server
        .put(
            &format!("/channels/{general}/overwrites/{others}"),
            &alice,
            json!({ "target_kind": "role", "allow": MANAGE_MESSAGES, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .put(
            &format!("/channels/{general}/overwrites/{guild_id}"),
            &bob,
            json!({ "target_kind": "role", "allow": 0, "deny": ADD_REACTIONS }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .put(
            &format!("/channels/{general}/overwrites/{guild_id}"),
            &bob,
            json!({ "target_kind": "role", "allow": 0, "deny": ADD_REACTIONS | KICK_MEMBERS }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = server
        .put(
            &format!("/channels/{general}/overwrites/{others}"),
            &bob,
            json!({ "target_kind": "role", "allow": MANAGE_MESSAGES, "deny": CONNECT }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "the delta alone is checked: {body}");
    let (status, body) = server
        .delete(&format!("/channels/{general}/overwrites/{others}"), &bob)
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "removal withdraws a bit bob lacks: {body}"
    );
    let (status, body) = server
        .put(
            &format!("/channels/{staff}/overwrites/{}", bob.id),
            &alice,
            json!({ "target_kind": "member", "allow": VIEW_CHANNEL, "deny": 0 }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the owner keeps every channel: {body}"
    );
    let (status, body) = server
        .patch(
            &format!("/channels/{staff}"),
            &bob,
            json!({ "name": "staff-ouvert" }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "once shown, the manager manages: {body}"
    );

    let quiet = server
        .create_channel(&alice, guild_id, "Lecture seule", "category")
        .await;
    let (status, body) = server
        .put(
            &format!("/channels/{quiet}/overwrites/{guild_id}"),
            &alice,
            json!({ "target_kind": "role", "allow": 0, "deny": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, notices) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "consignes", "kind": "text", "parent_id": quiet.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{notices}");
    let notices = notices["id"].snowflake().expect("notices id");
    let (status, body) = server
        .patch(
            &format!("/channels/{notices}"),
            &bob,
            json!({ "parent_id": null }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "leaving a read-only category: {body}"
    );
    let (status, body) = server
        .patch(
            &format!("/guilds/{guild_id}/channels"),
            &bob,
            json!([{ "id": notices.to_string(), "position": 0, "parent_id": lobby.to_string() }]),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "same through a reorder: {body}"
    );
    let (status, body) = server
        .patch(
            &format!("/channels/{notices}"),
            &alice,
            json!({ "parent_id": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn guild_managers_cannot_hand_themselves_the_role_of_an_installed_bot() {
    let server = spawn_server().await;
    let alice = server.register("alice47e").await;
    let bob = server.register("bob47e").await;
    let guild_id = server.create_guild(&alice, "Robots", &[&bob]).await;
    let managers = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Gestion", "permissions": EVERYONE | MANAGE_GUILD, "position": 5 }),
        )
        .await;
    server.grant(&alice, guild_id, &bob, managers).await;
    let (status, created) = server
        .post(
            "/applications",
            &alice,
            json!({ "name": "Gardien", "description": "Robot puissant" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let application_id = created["application"]["id"].snowflake().expect("app id");
    let (status, installed) = server
        .post(
            &format!("/applications/{application_id}/install"),
            &alice,
            json!({ "guild_id": guild_id, "permissions": ADMINISTRATOR }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let (status, roles) = server.get(&format!("/guilds/{guild_id}/roles"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{roles}");
    let bot_role = roles
        .as_array()
        .expect("roles")
        .iter()
        .find(|role| role["name"] == "Gardien")
        .and_then(|role| role["id"].snowflake())
        .expect("bot role");

    let path = format!("/guilds/{guild_id}/members/{}/roles/{bot_role}", bob.id);
    let (status, body) = server.put(&path, &bob, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(code_of(&body), MANAGED_ROLE_CODE, "{body}");
    let (status, body) = server.put(&path, &alice, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "even the owner: {body}");
    assert_eq!(code_of(&body), MANAGED_ROLE_CODE, "{body}");

    let bans = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Bannisseurs", "permissions": BAN_MEMBERS, "position": 1 }),
        )
        .await;
    let (status, body) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{bans}", bob.id),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "cannot grant what one lacks: {body}"
    );
    let quiet = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Discrets", "permissions": SEND_MESSAGES, "position": 1 }),
        )
        .await;
    let (status, body) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{quiet}", bob.id),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, permissions) = server
        .get(
            &format!(
                "/channels/{}/permissions",
                server.channel_of(&bob, guild_id, "text").await
            ),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{permissions}");
    assert_eq!(
        permissions["permissions"].as_u64().unwrap_or_default() & ADMINISTRATOR,
        0
    );
}

#[tokio::test]
async fn timeouts_and_server_mutes_survive_leaving_and_rejoining() {
    let server = spawn_server().await;
    let alice = server.register("alice47f").await;
    let bob = server.register("bob47f").await;
    let guild_id = server.create_guild(&alice, "Mémoire", &[&bob]).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    server.time_out(&alice, guild_id, &bob).await;
    let (status, body) = server
        .patch(
            &format!("/guilds/{guild_id}/members/{}/voice", bob.id),
            &alice,
            json!({ "server_mute": true, "server_deaf": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .post(&format!("/guilds/{guild_id}/invites"), &bob, json!({}))
        .await;
    assert!(
        timed_out(status, &body),
        "no invite while timed out: {body}"
    );

    let (status, body) = server
        .delete(&format!("/guilds/{guild_id}/members/me"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let code = server.invite(&alice, guild_id).await;
    let mut watcher = open_gateway(&server, &alice.token).await;
    let (status, body) = server
        .post(&format!("/invites/{code}"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let update = dispatch_where(&mut watcher, "GUILD_MEMBER_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id)
    })
    .await;
    assert!(
        update["communication_disabled_until"].as_i64().is_some(),
        "the kept timeout is announced again: {update}"
    );

    let (status, body) = server
        .post(
            &format!("/channels/{general}/messages"),
            &bob,
            json!({ "content": "je suis revenu" }),
        )
        .await;
    assert!(timed_out(status, &body), "{body}");
    let (status, timeouts) = server
        .get(&format!("/guilds/{guild_id}/timeouts"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{timeouts}");
    assert!(timeouts
        .as_array()
        .expect("timeouts")
        .iter()
        .any(|entry| entry["user_id"].snowflake() == Some(bob.id)));
    let kept = rcord_db::repos::voice::moderation(
        &server.pool,
        GuildId::from_u64(guild_id.as_u64()),
        UserId::from_u64(bob.id.as_u64()),
    )
    .await
    .expect("moderation read")
    .expect("bob is a member again");
    assert!(kept.server_mute && kept.server_deaf, "{kept:?}");

    let (status, body) = server
        .patch(
            &format!("/guilds/{guild_id}/members/{}/timeout", bob.id),
            &alice,
            json!({ "duration_secs": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    server.say(&bob, general, "merci").await;
    let (status, body) = server
        .patch(
            &format!("/guilds/{guild_id}/members/{}/voice", bob.id),
            &alice,
            json!({ "server_mute": false, "server_deaf": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (rows,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM guild_member_sanctions WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(bob.id.as_u64() as i64)
    .fetch_one(&server.pool)
    .await
    .expect("sanction rows");
    assert_eq!(rows, 0, "a lifted sanction leaves no row behind");
}

#[tokio::test]
async fn timed_out_moderators_lose_every_write_route_but_keep_reading() {
    let server = spawn_server().await;
    let alice = server.register("alice47g").await;
    let bob = server.register("bob47g").await;
    let carol = server.register("carol47g").await;
    let guild_id = server
        .create_guild(&alice, "Tribunal", &[&bob, &carol])
        .await;
    let moderators = server
        .role(
            &alice,
            guild_id,
            json!({
                "name": "Modération",
                "permissions": EVERYONE | MANAGE_WEBHOOKS | MANAGE_GUILD | KICK_MEMBERS | BAN_MEMBERS
                    | MANAGE_MESSAGES | MODERATE_MEMBERS | MANAGE_CHANNELS,
                "position": 5
            }),
        )
        .await;
    server.grant(&alice, guild_id, &bob, moderators).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let from_carol = server.say(&carol, general, "message de carol").await;
    let from_bob = server.say(&bob, general, "message de bob").await;
    let (status, thread) = server
        .post(
            &format!("/channels/{general}/messages/{from_bob}/threads"),
            &bob,
            json!({ "name": "discussion" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{thread}");
    let thread_id = thread["id"].snowflake().expect("thread id");
    server.time_out(&alice, guild_id, &bob).await;

    let attempts: Vec<(Method, String, Option<Value>)> = vec![
        (
            Method::POST,
            format!("/guilds/{guild_id}/webhooks"),
            Some(json!({ "name": "Annonces", "channel_id": general.to_string() })),
        ),
        (
            Method::POST,
            format!("/guilds/{guild_id}/invites"),
            Some(json!({})),
        ),
        (
            Method::DELETE,
            format!("/guilds/{guild_id}/members/{}", carol.id),
            None,
        ),
        (
            Method::PUT,
            format!("/guilds/{guild_id}/bans/{}", carol.id),
            Some(json!({})),
        ),
        (
            Method::PATCH,
            format!("/guilds/{guild_id}/members/{}/timeout", carol.id),
            Some(json!({ "duration_secs": 60 })),
        ),
        (
            Method::POST,
            format!("/channels/{general}/messages/bulk-delete"),
            Some(json!({ "messages": [from_carol.to_string(), from_bob.to_string()] })),
        ),
        (
            Method::PUT,
            format!("/channels/{general}/pins/{from_carol}"),
            Some(json!({})),
        ),
        (
            Method::DELETE,
            format!("/channels/{general}/messages/{from_carol}"),
            None,
        ),
        (
            Method::PATCH,
            format!("/guilds/{guild_id}/members/@me"),
            Some(json!({ "nick": "Juge" })),
        ),
        (
            Method::PATCH,
            format!("/threads/{thread_id}"),
            Some(json!({ "name": "renommé" })),
        ),
        (
            Method::PATCH,
            format!("/channels/{general}"),
            Some(json!({ "name": "general-bis" })),
        ),
        (
            Method::PATCH,
            format!("/guilds/{guild_id}/members/{}/voice", carol.id),
            Some(json!({ "server_mute": true })),
        ),
        (
            Method::POST,
            format!("/guilds/{guild_id}/roles"),
            Some(json!({ "name": "Nouveau", "permissions": 0 })),
        ),
        (
            Method::PATCH,
            format!("/guilds/{guild_id}"),
            Some(json!({ "name": "Tribunal bis" })),
        ),
        (
            Method::POST,
            format!("/guilds/{guild_id}/automod/rules"),
            Some(json!({
                "name": "mots",
                "enabled": true,
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["interdit"] },
                "actions": [{ "type": "block_message" }]
            })),
        ),
        (
            Method::POST,
            format!("/guilds/{guild_id}/channels"),
            Some(json!({ "name": "nouveau", "kind": "text" })),
        ),
        (
            Method::PUT,
            format!("/channels/{general}/overwrites/{guild_id}"),
            Some(json!({ "target_kind": "role", "allow": 0, "deny": ADD_REACTIONS })),
        ),
    ];
    for (method, path, body) in attempts {
        let (status, answer) = server.call(method.clone(), &path, &bob, body).await;
        assert!(
            timed_out(status, &answer),
            "{method} {path} must answer 40035, got {status} {answer}"
        );
    }
    let (status, messages) = server
        .get(&format!("/channels/{general}/messages?limit=10"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "reading stays open: {messages}");
    let (status, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{members}");
    let (status, body) = server
        .get(&format!("/guilds/{guild_id}/members/{}", carol.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "carol is still there: {body}");

    let dave = server.register("dave47g").await;
    let (status, body) = server
        .put(
            &format!("/guilds/{guild_id}/screening"),
            &alice,
            json!({ "enabled": true, "description": "Règles", "rules": ["Soyez courtois"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let code = server.invite(&alice, guild_id).await;
    let (status, body) = server
        .post(&format!("/invites/{code}"), &dave, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .post(&format!("/guilds/{guild_id}/invites"), &dave, json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        code_of(&body),
        40079,
        "pending screening keeps its own code: {body}"
    );
    let (status, body) = server
        .post(
            &format!("/guilds/{guild_id}/screening/accept"),
            &dave,
            json!({}),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "accepting the rules stays open: {body}"
    );
    let (status, body) = server
        .post(&format!("/guilds/{guild_id}/invites"), &dave, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn webhooks_follow_the_channel_permissions_of_their_manager() {
    let server = spawn_server().await;
    let alice = server.register("alice47i").await;
    let bob = server.register("bob47i").await;
    let guild_id = server.create_guild(&alice, "Crochets", &[&bob]).await;
    let hooks = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Intégrations", "permissions": EVERYONE | MANAGE_WEBHOOKS, "position": 3 }),
        )
        .await;
    server.grant(&alice, guild_id, &bob, hooks).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let staff = server
        .create_channel(&alice, guild_id, "staff", "text")
        .await;
    let news = server
        .create_channel(&alice, guild_id, "annonces", "text")
        .await;
    server.hide(&alice, guild_id, staff).await;
    let (status, body) = server
        .put(
            &format!("/channels/{news}/overwrites/{guild_id}"),
            &alice,
            json!({ "target_kind": "role", "allow": 0, "deny": SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, hidden) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &alice,
            json!({ "name": "Staff", "channel_id": staff.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    let (status, body) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &bob,
            json!({ "name": "Espion", "channel_id": staff.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "hidden channel: {body}");
    let (status, body) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &bob,
            json!({ "name": "Faux admin", "channel_id": news.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "read-only channel: {body}");
    let (status, own) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &bob,
            json!({ "name": "CI", "channel_id": general.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    let (status, listed) = server
        .get(&format!("/guilds/{guild_id}/webhooks"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let names: Vec<&str> = listed
        .as_array()
        .expect("webhooks")
        .iter()
        .filter_map(|hook| hook["name"].as_str())
        .collect();
    assert_eq!(names, vec!["CI"], "the staff webhook stays out of sight");
    let hidden_id = hidden["id"].snowflake().expect("hidden id");
    let (status, body) = server.delete(&format!("/webhooks/{hidden_id}"), &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test]
async fn temporary_channel_hosts_only_receive_what_the_generator_already_grants() {
    let server = spawn_server().await;
    let alice = server.register("alice47h").await;
    let bob = server.register("bob47h").await;
    let guild_id = server.create_guild(&alice, "Salons", &[&bob]).await;
    let generator = server
        .create_channel(&alice, guild_id, "Créer un salon", "voice")
        .await;
    let (status, body) = server
        .patch(
            &format!("/channels/{generator}"),
            &alice,
            json!({ "is_temp_voice_generator": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, joined) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id.to_string(), "channel_id": generator.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let spawned = joined["channel_id"].snowflake().expect("spawned channel");
    assert_ne!(spawned, generator);
    let (status, granted) = server
        .get(&format!("/channels/{spawned}/permissions"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{granted}");
    let bits = granted["permissions"].as_u64().unwrap_or_default();
    const STREAM: u64 = 1 << 14;
    const MOVE_MEMBERS: u64 = 1 << 6;
    const PRIORITY_SPEAKER: u64 = 1 << 19;
    assert_eq!(
        bits & STREAM,
        0,
        "no screen sharing the server never granted"
    );
    assert_eq!(bits & PRIORITY_SPEAKER, 0);
    assert_ne!(bits & MOVE_MEMBERS, 0, "the host still clears his own room");
    assert_ne!(bits & SPEAK, 0);

    let carol = server.register("carol47h").await;
    let code = server.invite(&alice, guild_id).await;
    let (status, body) = server
        .post(&format!("/invites/{code}"), &carol, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .put(
            &format!("/channels/{spawned}/overwrites/{}", carol.id),
            &bob,
            json!({ "target_kind": "member", "allow": MOVE_MEMBERS, "deny": 0 }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "the host cannot hand out his own powers: {body}"
    );
    let (status, body) = server
        .put(
            &format!("/channels/{spawned}/overwrites/{}", carol.id),
            &bob,
            json!({ "target_kind": "member", "allow": CONNECT, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, joined) = server
        .post(
            "/voice/join",
            &carol,
            json!({ "guild_id": guild_id.to_string(), "channel_id": spawned.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    server.time_out(&alice, guild_id, &bob).await;
    let (status, body) = server
        .patch(
            &format!("/channels/{spawned}"),
            &bob,
            json!({ "name": "Salle de Bob" }),
        )
        .await;
    assert!(
        timed_out(status, &body),
        "a timed out host loses his room before the permission check: {status} {body}"
    );
}

async fn login_attempt(server: &TestServer, username: &str, password: &str) -> (StatusCode, Value) {
    server
        .public(
            Method::POST,
            "/auth/login",
            Some(json!({ "username": username, "password": password })),
        )
        .await
}

#[tokio::test]
async fn unicode_twins_are_refused_and_never_reset_another_account_lockout() {
    let server = spawn_server().await;
    let kevin = server.register("kevin47").await;
    let (status, body) = server
        .public(
            Method::POST,
            "/auth/register",
            Some(json!({ "username": "\u{212A}evin47", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["message"], "username already taken");
    let (status, body) = server
        .public(
            Method::POST,
            "/auth/register",
            Some(json!({ "username": "KEVIN47", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    sqlx::query(
        "INSERT INTO users (id, username, username_canonical, password_hash)
         SELECT 9047, ?, NULL, password_hash FROM users WHERE id = ?",
    )
    .bind("\u{212A}evin47")
    .bind(kevin.id.as_u64() as i64)
    .execute(&server.pool)
    .await
    .expect("a twin left over from before the migration");
    for attempt in 0..4 {
        let (status, body) = login_attempt(&server, "kevin47", &format!("mauvais-{attempt}")).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    }
    let (status, body) = login_attempt(&server, "\u{212A}evin47", PASSWORD).await;
    assert_eq!(status, StatusCode::OK, "the twin signs in: {body}");
    let (status, body) = login_attempt(&server, "kevin47", "mauvais-final").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let (status, body) = login_attempt(&server, "kevin47", PASSWORD).await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "the fifth failure locked kevin despite the twin: {body}"
    );
    assert_eq!(code_of(&body), 40064);
}

#[tokio::test]
async fn invite_only_registration_checks_the_code_before_the_name_or_any_hash() {
    let server = spawn_server().await;
    let alice = server.register("alice47j").await;
    let mut settings = rcord_db::repos::instance::settings(&server.pool)
        .await
        .expect("settings");
    settings.registration_mode = rcord_proto::admin::RegistrationMode::InviteOnly;
    rcord_db::repos::instance::save_settings(&server.pool, &settings)
        .await
        .expect("invite only");
    rcord_db::repos::instance::create_invite(
        &server.pool,
        "bienvenue47",
        Some(rcord_proto::ids::UserId::from_u64(alice.id.as_u64())),
        Some(5),
        None,
    )
    .await
    .expect("instance invite");
    for (username, code) in [("alice47j", "inconnu"), ("nouveau47", "inconnu")] {
        let (status, body) = server
            .public(
                Method::POST,
                "/auth/register",
                Some(json!({ "username": username, "password": PASSWORD, "invite_code": code })),
            )
            .await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "an invalid code answers alike for {username}: {body}"
        );
    }
    let (status, body) = server
        .public(
            Method::POST,
            "/auth/register",
            Some(json!({ "username": "alice47j", "password": PASSWORD, "invite_code": "bienvenue47" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = server
        .public(
            Method::POST,
            "/auth/register",
            Some(json!({ "username": "nouveau47", "password": PASSWORD, "invite_code": "bienvenue47" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn the_current_password_check_shares_the_sudo_lockout() {
    let server = spawn_server().await;
    let alice = server.register("alice47k").await;
    for attempt in 0..5 {
        let (status, body) = server
            .post(
                "/auth/totp/setup",
                &alice,
                json!({ "password": format!("mauvais-{attempt}") }),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    let (status, body) = server
        .post("/auth/sudo", &alice, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(code_of(&body), 40064);
    let (status, body) = server
        .post("/auth/totp/setup", &alice, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
}

#[tokio::test]
async fn parallel_guesses_never_exceed_the_lockout_threshold() {
    let server = spawn_server().await;
    server.register("alice47l").await;
    let guesses = (0..10).map(|attempt| {
        let password = format!("mauvais-{attempt}");
        let server = &server;
        async move { login_attempt(server, "alice47l", &password).await }
    });
    let answers = futures_util::future::join_all(guesses).await;
    let verified = answers
        .iter()
        .filter(|(status, _)| *status == StatusCode::UNAUTHORIZED)
        .count();
    let refused = answers
        .iter()
        .filter(|(status, _)| {
            *status == StatusCode::TOO_MANY_REQUESTS || *status == StatusCode::SERVICE_UNAVAILABLE
        })
        .count();
    assert!(
        verified <= 5,
        "{verified} guesses were checked: {answers:?}"
    );
    assert_eq!(verified + refused, 10, "{answers:?}");
}

#[tokio::test]
async fn trusted_devices_are_forgotten_when_the_password_changes() {
    let server = spawn_server().await;
    let (status, registered) = server
        .public(
            Method::POST,
            "/auth/register",
            Some(json!({ "username": "alice47m", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    let old_device = registered["device_token"]
        .as_str()
        .expect("device")
        .to_string();
    let alice = Account {
        authorization: format!("Bearer {}", registered["token"].as_str().expect("token")),
        token: registered["token"].as_str().expect("token").to_string(),
        id: registered["user"]["id"].snowflake().expect("id"),
    };
    let fresh_password = "j47d another correct horse";
    let (status, changed) = server
        .post(
            "/auth/password",
            &alice,
            json!({ "current_password": PASSWORD, "new_password": fresh_password }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let renewed = changed["device_token"]
        .as_str()
        .expect("renewed device")
        .to_string();
    assert_ne!(renewed, old_device);
    let (status, stale) = server
        .public(
            Method::POST,
            "/auth/login",
            Some(json!({ "username": "alice47m", "password": fresh_password, "device_token": old_device })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stale}");
    assert_ne!(
        stale["device_token"].as_str(),
        Some(old_device.as_str()),
        "the old device is not trusted anymore"
    );
    let (status, kept) = server
        .public(
            Method::POST,
            "/auth/login",
            Some(json!({ "username": "alice47m", "password": fresh_password, "device_token": renewed })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    assert_eq!(kept["device_token"].as_str(), Some(renewed.as_str()));
}

#[tokio::test]
async fn the_bots_of_a_suspended_owner_stop_at_once_and_return_on_reactivation() {
    let server = spawn_server().await;
    let admin = server.admin("gerant47").await;
    let mallory = server.register("mallory47").await;
    let (status, created) = server
        .post(
            "/applications",
            &mallory,
            json!({ "name": "Spammeur", "description": "Robot de mallory" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let bot = Account {
        authorization: format!("Bot {}", created["token"].as_str().expect("bot token")),
        token: format!("Bot {}", created["token"].as_str().expect("bot token")),
        id: created["application"]["bot"]["id"]
            .snowflake()
            .expect("bot id"),
    };
    let (status, me) = server.get("/users/@me", &bot).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    let mut gateway = open_gateway(&server, &bot.token).await;

    let (status, body) = server
        .patch(
            &format!("/admin/users/{}", mallory.id),
            &admin,
            json!({ "is_disabled": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server.get("/users/@me", &bot).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let mut closed = false;
    for _ in 0..20 {
        match tokio::time::timeout(Duration::from_millis(500), gateway.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == 9 {
                    closed = true;
                    break;
                }
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => {
                closed = true;
                break;
            }
            _ => {}
        }
    }
    assert!(closed, "the bot gateway is cut off with its owner");

    let (status, body) = server
        .patch(
            &format!("/admin/users/{}", mallory.id),
            &admin,
            json!({ "is_disabled": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, me) = server.get("/users/@me", &bot).await;
    assert_eq!(status, StatusCode::OK, "the same token works again: {me}");
}

#[tokio::test]
async fn every_mutating_administration_route_needs_a_fresh_sudo() {
    let server = spawn_server().await;
    let admin = server.admin("gerant47b").await;
    let (status, body) = server
        .post("/admin/invites", &admin, json!({ "max_uses": 2 }))
        .await;
    assert_eq!(status, StatusCode::OK, "with sudo: {body}");
    sqlx::query("UPDATE sessions SET sudo_until = NULL WHERE user_id = ?")
        .bind(admin.id.as_u64() as i64)
        .execute(&server.pool)
        .await
        .expect("sudo window closed");
    let (status, overview) = server.get("/admin/overview", &admin).await;
    assert_eq!(status, StatusCode::OK, "reading stays open: {overview}");
    for (method, path, body) in [
        (
            Method::POST,
            "/admin/invites".to_string(),
            Some(json!({ "max_uses": 2 })),
        ),
        (Method::POST, "/admin/backup".to_string(), Some(json!({}))),
        (
            Method::POST,
            "/admin/system-announcements".to_string(),
            Some(json!({ "title": "Faux", "body": "Hameçonnage" })),
        ),
        (
            Method::PATCH,
            "/admin/discovery/guilds/1".to_string(),
            Some(json!({ "verified": true })),
        ),
    ] {
        let (status, answer) = server.call(method.clone(), &path, &admin, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {answer}");
        assert_eq!(code_of(&answer), 40058, "{method} {path}: {answer}");
    }
}

async fn open_direct(server: &TestServer, from: &Account, to: &Account) -> Snowflake {
    let (status, dm) = server
        .post(
            "/dms",
            from,
            json!({ "recipient_ids": [to.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    dm["id"].snowflake().expect("dm id")
}

async fn dm_say(
    server: &TestServer,
    author: &Account,
    dm_id: Snowflake,
    content: &str,
) -> Snowflake {
    let (status, message) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            author,
            json!({ "content": content }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{message}");
    message["id"].snowflake().expect("message id")
}

#[tokio::test]
async fn a_blocked_correspondent_can_no_longer_edit_react_or_pin_in_the_conversation() {
    let server = spawn_server().await;
    let alice = server.register("alice47n").await;
    let bob = server.register("bob47n").await;
    server.create_guild(&alice, "Voisins", &[&bob]).await;
    let dm_id = open_direct(&server, &bob, &alice).await;
    let from_bob = dm_say(&server, &bob, dm_id, "salut").await;
    let from_alice = dm_say(&server, &alice, dm_id, "bonjour").await;
    let thumbs = "%F0%9F%91%8D";
    let (status, body) = server
        .put(
            &format!("/dms/{dm_id}/messages/{from_alice}/reactions/{thumbs}"),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .put(&format!("/friends/{}/block", bob.id), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body) = server
        .patch(
            &format!("/dms/{dm_id}/messages/{from_bob}"),
            &bob,
            json!({ "content": "réécrit <@{}>" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "edit: {body}");
    let (status, body) = server
        .put(
            &format!("/dms/{dm_id}/messages/{from_alice}/reactions/%E2%9D%A4%EF%B8%8F"),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "react: {body}");
    let (status, body) = server
        .put(&format!("/dms/{dm_id}/pins/{from_alice}"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "pin: {body}");
    let (status, body) = server
        .post(&format!("/dms/{dm_id}/whiteboard"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "whiteboard: {body}");

    let (status, body) = server
        .delete(
            &format!("/dms/{dm_id}/messages/{from_alice}/reactions/{thumbs}"),
            &bob,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "taking back a reaction stays possible: {body}"
    );
    let (status, body) = server
        .delete(&format!("/dms/{dm_id}/messages/{from_bob}"), &bob)
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "deleting one's own words stays possible: {body}"
    );
}

#[tokio::test]
async fn whiteboard_seats_end_with_bans_timeouts_lost_access_and_blocks() {
    let server = spawn_server().await;
    let alice = server.register("alice47o").await;
    let bob = server.register("bob47o").await;
    let carol = server.register("carol47o").await;
    let guild_id = server
        .create_guild(&alice, "Atelier", &[&bob, &carol])
        .await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let viewers = |snapshot: &Value| -> Vec<Snowflake> {
        snapshot["viewers"]
            .as_array()
            .map(|list| list.iter().filter_map(JsonId::snowflake).collect())
            .unwrap_or_default()
    };
    for account in [&alice, &bob, &carol] {
        let (status, joined) = server
            .post(
                &format!("/channels/{general}/whiteboard"),
                account,
                json!({}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
    }
    let (status, body) = server
        .put(
            &format!("/guilds/{guild_id}/bans/{}", bob.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, snapshot) = server
        .get(&format!("/channels/{general}/whiteboard"), &alice)
        .await;
    assert!(!viewers(&snapshot).contains(&bob.id), "{snapshot}");
    assert!(viewers(&snapshot).contains(&carol.id));

    server.time_out(&alice, guild_id, &carol).await;
    let (_, snapshot) = server
        .get(&format!("/channels/{general}/whiteboard"), &alice)
        .await;
    assert!(!viewers(&snapshot).contains(&carol.id), "{snapshot}");
    let (status, rejoined) = server
        .post(
            &format!("/channels/{general}/whiteboard"),
            &carol,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rejoined}");
    assert_eq!(
        rejoined["can_draw"], false,
        "a timed out member only watches"
    );
    let (status, body) = server
        .patch(
            &format!("/guilds/{guild_id}/members/{}/timeout", carol.id),
            &alice,
            json!({ "duration_secs": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .put(
            &format!("/channels/{general}/overwrites/{}", carol.id),
            &alice,
            json!({ "target_kind": "member", "allow": 0, "deny": VIEW_CHANNEL }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, snapshot) = server
        .get(&format!("/channels/{general}/whiteboard"), &alice)
        .await;
    assert!(
        !viewers(&snapshot).contains(&carol.id),
        "lost sight: {snapshot}"
    );

    let dave = server.register("dave47o").await;
    let erin = server.register("erin47o").await;
    server.create_guild(&dave, "Ailleurs", &[&erin]).await;
    let dm_id = open_direct(&server, &dave, &erin).await;
    for account in [&dave, &erin] {
        let (status, joined) = server
            .post(&format!("/dms/{dm_id}/whiteboard"), account, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
    }
    let (status, body) = server
        .put(&format!("/friends/{}/block", erin.id), &dave, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server.get(&format!("/dms/{dm_id}/whiteboard"), &erin).await;
    assert!(
        status != StatusCode::OK || !viewers(&body).contains(&erin.id),
        "the blocked correspondent loses the shared board: {status} {body}"
    );
}

async fn keyword_rule(
    server: &TestServer,
    author: &Account,
    guild_id: Snowflake,
    word: &str,
    actions: Value,
) -> (StatusCode, Value) {
    server
        .post(
            &format!("/guilds/{guild_id}/automod/rules"),
            author,
            json!({
                "name": format!("filtre {word}"),
                "enabled": true,
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": [word] },
                "actions": actions
            }),
        )
        .await
}

#[tokio::test]
async fn automod_reads_forwarded_text_and_thread_names() {
    let server = spawn_server().await;
    let alice = server.register("alice47p").await;
    let bob = server.register("bob47p").await;
    let guarded = server.create_guild(&alice, "Gardé", &[&bob]).await;
    let open = server.create_guild(&bob, "Libre", &[]).await;
    let (status, body) = keyword_rule(
        &server,
        &alice,
        guarded,
        "arnaque",
        json!([{ "type": "block_message" }]),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let target = server.channel_of(&alice, guarded, "text").await;
    let elsewhere = server.channel_of(&bob, open, "text").await;
    let source = server.say(&bob, elsewhere, "une belle arnaque").await;
    let (status, body) = server
        .post(
            &format!("/channels/{elsewhere}/messages/{source}/forward"),
            &bob,
            json!({ "channel_id": target.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        code_of(&body),
        40034,
        "the forwarded text is screened: {body}"
    );
    for split in ["arn\u{C}aque", "arn\raque"] {
        let (status, body) = server
            .post(
                &format!("/channels/{target}/messages"),
                &bob,
                json!({ "content": split }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{split:?}: {body}");
        assert_eq!(code_of(&body), 40034, "{split:?}: {body}");
    }
    let clean = server.say(&bob, target, "bonjour à tous").await;
    let (status, body) = server
        .post(
            &format!("/channels/{target}/messages/{clean}/threads"),
            &bob,
            json!({ "name": "arn\u{200B}aque" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(code_of(&body), 40034, "{body}");
    let (status, thread) = server
        .post(
            &format!("/channels/{target}/messages/{clean}/threads"),
            &bob,
            json!({ "name": "discussion" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{thread}");
    let thread_id = thread["id"].snowflake().expect("thread");
    let (status, body) = server
        .patch(
            &format!("/threads/{thread_id}"),
            &bob,
            json!({ "name": "ARNAQUE" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(code_of(&body), 40034, "{body}");
}

#[tokio::test]
async fn automod_timeouts_need_a_moderator_who_outranks_the_member() {
    let server = spawn_server().await;
    let alice = server.register("alice47q").await;
    let bob = server.register("bob47q").await;
    let carol = server.register("carol47q").await;
    let dave = server.register("dave47q").await;
    let guild_id = server
        .create_guild(&alice, "Hiérarchie", &[&bob, &carol, &dave])
        .await;
    let managers = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Gestion", "permissions": EVERYONE | MANAGE_GUILD, "position": 2 }),
        )
        .await;
    let moderators = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Modération", "permissions": EVERYONE | MANAGE_GUILD | MODERATE_MEMBERS, "position": 3 }),
        )
        .await;
    let seniors = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Anciens", "permissions": EVERYONE, "position": 5 }),
        )
        .await;
    server.grant(&alice, guild_id, &bob, managers).await;
    server.grant(&alice, guild_id, &carol, moderators).await;
    server.grant(&alice, guild_id, &dave, seniors).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let (status, body) = keyword_rule(
        &server,
        &bob,
        guild_id,
        "interdit",
        json!([{ "type": "timeout", "duration_secs": 60 }]),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "manage guild alone cannot time out: {body}"
    );
    let (status, body) = keyword_rule(
        &server,
        &carol,
        guild_id,
        "interdit",
        json!([{ "type": "timeout", "duration_secs": 60 }]),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    server.say(&dave, general, "c'est interdit").await;
    let (status, timeouts) = server
        .get(&format!("/guilds/{guild_id}/timeouts"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{timeouts}");
    assert!(
        timeouts.as_array().is_some_and(Vec::is_empty),
        "the rule author does not outrank dave: {timeouts}"
    );
    let eve = server.register("eve47q").await;
    let code = server.invite(&alice, guild_id).await;
    let (status, body) = server
        .post(&format!("/invites/{code}"), &eve, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    server.say(&eve, general, "toujours interdit").await;
    let (_, timeouts) = server
        .get(&format!("/guilds/{guild_id}/timeouts"), &alice)
        .await;
    assert!(
        timeouts
            .as_array()
            .expect("timeouts")
            .iter()
            .any(|entry| entry["user_id"].snowflake() == Some(eve.id)),
        "a plain member is timed out under the moderator's authority: {timeouts}"
    );
}

#[tokio::test]
async fn automod_alerts_hide_the_excerpt_from_rooms_that_cannot_read_the_source() {
    let server = spawn_server().await;
    let alice = server.register("alice47r2").await;
    let bob = server.register("bob47r2").await;
    let carol = server.register("carol47r2").await;
    let guild_id = server
        .create_guild(&alice, "Journal", &[&bob, &carol])
        .await;
    let managers = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Gestion", "permissions": EVERYONE | MANAGE_GUILD, "position": 3 }),
        )
        .await;
    server.grant(&alice, guild_id, &bob, managers).await;
    let staff = server
        .create_channel(&alice, guild_id, "staff", "text")
        .await;
    server.hide(&alice, guild_id, staff).await;
    let (status, body) = server
        .put(
            &format!("/channels/{staff}/overwrites/{}", carol.id),
            &alice,
            json!({ "target_kind": "member", "allow": VIEW_CHANNEL, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let log = server
        .create_channel(&alice, guild_id, "journal", "text")
        .await;
    let (status, body) = keyword_rule(
        &server,
        &bob,
        guild_id,
        "secret",
        json!([{ "type": "send_alert", "channel_id": log.to_string() }]),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    server.say(&carol, staff, "le code secret du coffre").await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    server.say(&carol, general, "un secret public").await;
    let (status, alerts) = server
        .get(&format!("/channels/{log}/messages?limit=10"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{alerts}");
    let alerts = alerts.as_array().expect("alerts");
    assert_eq!(alerts.len(), 2, "{alerts:?}");
    let contents: Vec<&str> = alerts
        .iter()
        .filter_map(|alert| alert["content"].as_str())
        .collect();
    assert!(
        contents.contains(&""),
        "the hidden room leaves no excerpt: {contents:?}"
    );
    assert!(contents
        .iter()
        .any(|content| content.contains("un secret public")));
    assert!(!contents.iter().any(|content| content.contains("coffre")));
}

#[tokio::test]
async fn hidden_rooms_stay_hidden_from_reports_stages_follows_and_automations() {
    let server = spawn_server().await;
    let alice = server.register("alice47s").await;
    let bob = server.register("bob47s").await;
    let carol = server.register("carol47s").await;
    let guild_id = server
        .create_guild(&alice, "Coulisses", &[&bob, &carol])
        .await;
    let moderators = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Modération", "permissions": EVERYONE | MANAGE_MESSAGES | MANAGE_GUILD, "position": 3 }),
        )
        .await;
    server.grant(&alice, guild_id, &bob, moderators).await;
    let staff = server
        .create_channel(&alice, guild_id, "staff", "text")
        .await;
    server.hide(&alice, guild_id, staff).await;
    let (status, body) = server
        .put(
            &format!("/channels/{staff}/overwrites/{}", carol.id),
            &alice,
            json!({ "target_kind": "member", "allow": VIEW_CHANNEL | SEND_MESSAGES, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let whispered = server.say(&carol, staff, "le mot de passe du coffre").await;
    let (status, body) = server
        .post(
            &format!("/guilds/{guild_id}/reports"),
            &alice,
            json!({
                "target_message_id": whispered.to_string(),
                "channel_id": staff.to_string(),
                "reason": "fuite"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, reports) = server
        .get(&format!("/guilds/{guild_id}/reports"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{reports}");
    assert!(
        reports
            .as_array()
            .expect("reports")
            .iter()
            .all(|report| report["message_content"].is_null()),
        "the moderator who cannot see the room reads no excerpt: {reports}"
    );
    let (_, owner_view) = server
        .get(&format!("/guilds/{guild_id}/reports"), &alice)
        .await;
    assert!(owner_view.to_string().contains("coffre"));

    let stage = server
        .create_channel(&alice, guild_id, "conférence", "stage")
        .await;
    server.hide(&alice, guild_id, stage).await;
    let mut watcher = open_gateway(&server, &carol.token).await;
    let (status, body) = server
        .patch(
            &format!("/channels/{stage}/stage"),
            &alice,
            json!({ "topic": "Plan secret" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let general = server.channel_of(&alice, guild_id, "text").await;
    server.say(&alice, general, "repère").await;
    loop {
        let frame = next_frame(&mut watcher).await;
        assert_ne!(
            frame["t"], "STAGE_STATE_UPDATE",
            "a hidden stage stays silent: {frame}"
        );
        if frame["t"] == "MESSAGE_CREATE" && frame["d"]["content"] == "repère" {
            break;
        }
    }

    let (status, body) = server
        .post(
            &format!("/guilds/{guild_id}/automations"),
            &bob,
            json!({
                "name": "Écho",
                "trigger": { "type": "keyword_match", "keywords": ["coffre"] },
                "actions": [{ "type": "send_message", "content": "lien piégé" }],
                "cooldown_secs": 5
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    server.say(&carol, staff, "encore le coffre").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (status, history) = server
        .get(&format!("/channels/{staff}/messages?limit=20"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert!(
        !history.to_string().contains("lien piégé"),
        "an automation never writes where its author cannot: {history}"
    );
}

#[tokio::test]
async fn announcement_follows_stop_once_their_author_loses_the_source() {
    let server = spawn_server().await;
    let alice = server.register("alice47t2").await;
    let bob = server.register("bob47t2").await;
    let source_guild = server.create_guild(&alice, "Source", &[&bob]).await;
    let target_guild = server.create_guild(&bob, "Cible", &[]).await;
    let news = server
        .create_channel(&alice, source_guild, "nouvelles", "text")
        .await;
    let (status, body) = server
        .patch(
            &format!("/channels/{news}"),
            &alice,
            json!({ "is_announcement": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let landing = server.channel_of(&bob, target_guild, "text").await;
    let (status, followed) = server
        .post(
            &format!("/channels/{news}/followers"),
            &bob,
            json!({ "target_channel_id": landing.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{followed}");
    let first = server.say(&alice, news, "première annonce").await;
    let (status, body) = server
        .post(
            &format!("/channels/{news}/messages/{first}/crosspost"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .put(
            &format!("/guilds/{source_guild}/bans/{}", bob.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let second = server
        .say(&alice, news, "annonce après le bannissement")
        .await;
    let (status, body) = server
        .post(
            &format!("/channels/{news}/messages/{second}/crosspost"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, landed) = server
        .get(&format!("/channels/{landing}/messages?limit=20"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{landed}");
    let text = landed.to_string();
    assert!(text.contains("première annonce"), "{text}");
    assert!(!text.contains("après le bannissement"), "{text}");
}

fn raw_gif(width: u16, height: u16, frames: usize) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend(width.to_le_bytes());
    out.extend(height.to_le_bytes());
    out.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    for _ in 0..frames {
        out.push(0x2C);
        out.extend([0, 0, 0, 0]);
        out.extend(width.to_le_bytes());
        out.extend(height.to_le_bytes());
        out.extend([0, 2, 3, 0xFF, 0xFF, 0xFF, 0]);
    }
    out.push(0x3B);
    out
}

async fn send_banner(server: &TestServer, account: &Account, bytes: &[u8]) -> (StatusCode, Value) {
    let boundary = "j47dmediaboundary";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"banner.gif\"\r\nContent-Type: image/gif\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = server
        .client
        .post(server.url("/users/@me/banner"))
        .header("Authorization", &account.authorization)
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .expect("banner upload");
    let status = response.status();
    let text = response.text().await.expect("banner body");
    (
        status,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

#[tokio::test]
async fn profile_images_are_refused_with_stable_codes_and_bombs_never_reach_the_decoder() {
    let server = spawn_server().await;
    let alice = server.register("alice_media").await;
    let started = std::time::Instant::now();
    let (status, body) = send_banner(&server, &alice, &raw_gif(6_000, 6_000, 400)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(code_of(&body), 40098, "{body}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "refused in {:?}",
        started.elapsed()
    );
    let (status, body) = send_banner(&server, &alice, &raw_gif(20_000, 20_000, 1)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(code_of(&body), 40099, "{body}");
    let mut broken = b"GIF89a".to_vec();
    broken.extend([0xFF; 3]);
    let (status, body) = send_banner(&server, &alice, &broken).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(code_of(&body), 40100, "{body}");
    let (status, me) = server.get("/users/@me", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(me["banner_url"].is_null(), "{me}");
}

async fn send_upload(
    server: &TestServer,
    account: &Account,
    channel_id: Snowflake,
    bytes: &[u8],
) -> (StatusCode, Value) {
    let boundary = "j47duploadboundary";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"channel_id\"\r\n\r\n{channel_id}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"notes.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = server
        .client
        .post(server.url("/uploads"))
        .header("Authorization", &account.authorization)
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .expect("upload");
    let status = response.status();
    let text = response.text().await.expect("upload body");
    (
        status,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

#[tokio::test]
async fn two_simultaneous_uploads_cannot_both_spend_the_last_of_a_quota() {
    let server = spawn_server().await;
    let alice = server.register("alice_quota").await;
    let guild_id = server.create_guild(&alice, "Quota", &[]).await;
    let channel_id = server.channel_of(&alice, guild_id, "text").await;
    sqlx::query("UPDATE users SET storage_quota_bytes = 1000 WHERE id = ?")
        .bind(alice.id.as_u64() as i64)
        .execute(&server.pool)
        .await
        .expect("personal quota");
    for round in 0..3u8 {
        let first = vec![round; 600];
        let second = vec![round.wrapping_add(100); 600];
        let (left, right) = tokio::join!(
            send_upload(&server, &alice, channel_id, &first),
            send_upload(&server, &alice, channel_id, &second),
        );
        let accepted = [&left, &right]
            .iter()
            .filter(|(status, _)| *status == StatusCode::OK)
            .count();
        assert_eq!(accepted, 1, "round {round}: {left:?} {right:?}");
        let refused = if left.0 == StatusCode::OK {
            &right
        } else {
            &left
        };
        assert_eq!(refused.0, StatusCode::PAYLOAD_TOO_LARGE, "{refused:?}");
        assert!(
            matches!(code_of(&refused.1), 40063 | 40013),
            "quota reservation or allowance: {refused:?}"
        );
        let kept = if left.0 == StatusCode::OK {
            &left
        } else {
            &right
        };
        let id = kept.1["id"].as_str().expect("attachment id").to_string();
        let (status, _) = server
            .call(Method::DELETE, &format!("/uploads/{id}"), &alice, None)
            .await;
        assert!(status.is_success(), "{status}");
    }
}

fn hd_banner() -> Vec<u8> {
    let palette = [20u8, 30, 40, 200, 210, 220, 90, 10, 160];
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, 1_280, 720, &palette).expect("gif encoder");
        encoder.set_repeat(gif::Repeat::Infinite).expect("repeat");
        for index in 0..135u16 {
            let (width, height) = if index == 0 { (1_280, 720) } else { (64, 36) };
            let shade = u8::try_from(index % 3).expect("palette index");
            let frame = gif::Frame {
                left: if index == 0 { 0 } else { (index * 9) % 1_200 },
                top: if index == 0 { 0 } else { (index * 5) % 680 },
                width,
                height,
                delay: 4,
                buffer: std::borrow::Cow::Owned(vec![
                    shade;
                    usize::from(width) * usize::from(height)
                ]),
                ..gif::Frame::default()
            };
            encoder.write_frame(&frame).expect("frame");
        }
    }
    out
}

#[tokio::test]
async fn an_hd_animated_banner_is_accepted_and_served_subsampled() {
    let server = spawn_server().await;
    let alice = server.register("alice_banner").await;
    let (status, user) = send_banner(&server, &alice, &hd_banner()).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    let banner_url = user["banner_url"].as_str().expect("banner url").to_string();
    let served = server
        .client
        .get(format!("{}{banner_url}_gif", server.http))
        .send()
        .await
        .expect("animation");
    assert_eq!(served.status(), StatusCode::OK);
    let bytes = served.bytes().await.expect("animation bytes");
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    let mut decoder = options.read_info(&bytes[..]).expect("served gif");
    let mut frames = 0usize;
    let mut shown = 0u32;
    while let Some(frame) = decoder.read_next_frame().expect("frame") {
        assert_eq!((frame.width, frame.height), (960, 540));
        frames += 1;
        shown += u32::from(frame.delay);
    }
    assert_eq!(frames, 68);
    assert_eq!(shown, 135 * 4);
}

#[tokio::test]
async fn a_new_name_never_looks_like_someone_else_and_no_existing_account_is_touched() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let marc = server.register("marc").await;
    let register = |name: &'static str| {
        server.public(
            Method::POST,
            "/auth/register",
            Some(json!({ "username": name, "password": PASSWORD })),
        )
    };
    for (name, code) in [
        ("aIice", 40167),
        ("a1ice", 40167),
        ("\u{FF41}l\u{0131}ce", 40167),
        ("\u{0430}lice", 40168),
        ("p\u{03B1}ul", 40168),
        ("c1yde", 40056),
        ("adm\u{0131}n", 40056),
    ] {
        let (status, body) = register(name).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name}: {body}");
        assert_eq!(body["code"], code, "{name}: {body}");
        assert!(!body.to_string().contains("alice"), "{body}");
    }
    for name in [
        "\u{00C9}lo\u{00EF}se",
        "\u{0418}\u{0432}\u{0430}\u{043D}",
        "\u{0391}\u{03BB}\u{03AD}\u{03BE}\u{03B7}\u{03C2}",
        "\u{0645}\u{062D}\u{0645}\u{062F}",
        "\u{3055}\u{304F}\u{3089}",
        "alicia",
    ] {
        let (status, body) = register(name).await;
        assert_eq!(status, StatusCode::OK, "{name}: {body}");
    }

    sqlx::query("UPDATE users SET username = ?, username_canonical = ? WHERE id = ?")
        .bind("\u{0430}lice")
        .bind("\u{0430}lice")
        .bind(marc.id.as_u64() as i64)
        .execute(&server.pool)
        .await
        .expect("a twin from an older version");
    let (status, session) = server
        .public(
            Method::POST,
            "/auth/login",
            Some(json!({ "username": "\u{0430}lice", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let (status, changed) = server
        .patch("/users/me", &marc, json!({ "display_name": "Marc" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let rename = |name: &'static str| {
        server.patch(
            "/users/@me/username",
            &marc,
            json!({ "username": name, "password": PASSWORD }),
        )
    };
    let (status, body) = rename("aIice").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], 40167, "{body}");
    let (status, body) = rename("\u{0410}lice").await;
    assert_eq!(status, StatusCode::OK, "only the case moves: {body}");

    let robot = |name: &'static str| {
        server.post(
            "/applications",
            &marc,
            json!({ "name": name, "description": "Robot" }),
        )
    };
    for (name, code) in [("aIice", 40167), ("\u{0430}lice", 40168)] {
        let (status, body) = robot(name).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name}: {body}");
        assert_eq!(body["code"], code, "{name}: {body}");
    }
    let (status, body) = robot("Gardien").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = register("GardIen").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], 40167, "{body}");
    let (status, me) = server.get("/users/me", &alice).await;
    assert_eq!((status, &me["username"]), (StatusCode::OK, &json!("alice")));
}

async fn listed_twins(config: &Config) -> anyhow::Result<String> {
    let asked = ["rcord-cli", "admin", "lookalikes"];
    let parsed = <rcord_cli::Cli as clap::Parser>::try_parse_from(asked)?;
    let mut out = Vec::new();
    rcord_cli::execute(parsed, Some(config.clone()), &mut out).await?;
    Ok(String::from_utf8(out)?)
}

async fn database_stopped_at(config: &Config, version: i64) -> SqlitePool {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../rcord-db/migrations");
    let every = sqlx::migrate::Migrator::new(std::path::Path::new(folder))
        .await
        .expect("migrations");
    let older = sqlx::migrate::Migrator {
        migrations: every
            .iter()
            .filter(|migration| migration.version <= version)
            .cloned()
            .collect(),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    let options: sqlx::sqlite::SqliteConnectOptions =
        config.database_url.parse().expect("database url");
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options.journal_mode(sqlx::sqlite::SqliteJournalMode::Wal))
        .await
        .expect("an older database");
    older.run(&pool).await.expect("older schema");
    pool
}

async fn reached(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations")
        .fetch_one(pool)
        .await
        .expect("schema version")
}

#[tokio::test]
async fn listing_the_twin_names_reads_an_older_database_without_changing_it() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let root = std::env::temp_dir().join(format!("rcord-s5-twins-{}-{stamp}", std::process::id()));
    for (version, readable) in [(74, true), (5, false)] {
        let folder = root.join(version.to_string());
        std::fs::create_dir_all(&folder).expect("scratch");
        let file = folder.join("rcord.db");
        let mut config = test_config();
        config.database_url = format!(
            "sqlite://{}?mode=rwc",
            file.to_string_lossy().replace('\\', "/")
        );
        config.data_dir = folder.clone();
        let refused = listed_twins(&config).await.expect_err("no database yet");
        assert!(
            refused.to_string().contains("impossible de lire la base"),
            "{refused}"
        );
        assert!(!file.exists(), "nothing is created");

        let server = database_stopped_at(&config, version).await;
        sqlx::raw_sql(
            "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'h');
             INSERT INTO users (id, username, password_hash) VALUES (2, '\u{0430}lice', 'h');",
        )
        .execute(&server)
        .await
        .expect("two names that look alike");
        let check = |answer: anyhow::Result<String>| match answer {
            Ok(listed) => {
                assert!(readable, "{listed}");
                assert_eq!(listed, "compte 1 alice | compte 2 \\u{430}lice\npaires=1\n");
            }
            Err(refusal) => {
                assert!(!readable, "{refusal}");
                assert!(refusal.to_string().contains("trop ancienne"), "{refusal}");
            }
        };
        check(listed_twins(&config).await);
        assert_eq!(reached(&server).await, version, "beside a running server");
        server.close().await;

        let before = std::fs::read(&file).expect("the database");
        check(listed_twins(&config).await);
        assert!(
            before == std::fs::read(&file).expect("the database"),
            "the file keeps every byte"
        );
        let beside: Vec<String> = std::fs::read_dir(&folder)
            .expect("folder")
            .map(|entry| entry.expect("entry").file_name().to_string_lossy().into())
            .collect();
        assert_eq!(beside, ["rcord.db"], "no other file appears");
        let server = database_stopped_at(&config, version).await;
        assert_eq!(reached(&server).await, version);
        server.close().await;
    }
    for _ in 0..50 {
        if std::fs::remove_dir_all(&root).is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the scratch directory is still in use");
}
