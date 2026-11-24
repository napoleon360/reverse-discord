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
const QUIET: Duration = Duration::from_millis(1_500);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const SEND_MESSAGES: u64 = 1 << 1;
const MANAGE_GUILD: u64 = 1 << 8;
const ADMINISTRATOR: u64 = 1 << 11;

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
    db: Db,
}

#[derive(Clone)]
struct Account {
    authorization: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j32-unused");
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
            .json(&json!({ "username": username, "password": "j32 correct horse battery" }))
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

    async fn call(
        &self,
        method: Method,
        path: &str,
        authorization: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, self.url(path))
            .header("Authorization", authorization);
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
        self.call(Method::GET, path, &account.authorization, None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, &account.authorization, Some(body))
            .await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, &account.authorization, Some(body))
            .await
    }

    async fn put(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::PUT, path, &account.authorization, Some(json!({})))
            .await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, &account.authorization, None)
            .await
    }

    async fn create_guild(&self, owner: &Account, name: &str) -> (Snowflake, String) {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        (
            guild_id,
            invite["code"].as_str().expect("invite code").to_string(),
        )
    }

    async fn join(&self, guest: &Account, code: &str) {
        let (status, joined) = self
            .post(&format!("/invites/{code}"), guest, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        assert_eq!(joined["joined"], true, "{joined}");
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

    async fn role(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        permissions: u64,
        position: i32,
    ) -> Snowflake {
        let (status, role) = self
            .post(
                &format!("/guilds/{guild_id}/roles"),
                owner,
                json!({ "name": name, "permissions": permissions, "position": position }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{role}");
        role["id"].snowflake().expect("role id")
    }

    async fn automation(
        &self,
        account: &Account,
        guild_id: Snowflake,
        body: Value,
    ) -> (StatusCode, Value) {
        self.post(&format!("/guilds/{guild_id}/automations"), account, body)
            .await
    }

    async fn member_roles(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        user: Snowflake,
    ) -> Vec<Snowflake> {
        let (status, listed) = self
            .get(&format!("/guilds/{guild_id}/member-roles"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed
            .as_array()
            .expect("member roles")
            .iter()
            .find(|entry| entry["user_id"].snowflake() == Some(user))
            .map(|entry| {
                entry["role_ids"]
                    .as_array()
                    .map(|ids| ids.iter().filter_map(JsonId::snowflake).collect())
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    }

    async fn audit_runs(&self, owner: &Account, guild_id: Snowflake) -> Vec<Value> {
        let (status, page) = self
            .get(&format!("/guilds/{guild_id}/audit-logs"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .filter(|entry| entry["action_type"] == "automation_run")
            .cloned()
            .collect()
    }

    async fn runs_eventually(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        expected: usize,
    ) -> Vec<Value> {
        for _ in 0..50 {
            let runs = self.audit_runs(owner, guild_id).await;
            if runs.len() >= expected {
                return runs;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        self.audit_runs(owner, guild_id).await
    }

    async fn authored_by(&self, author: Snowflake, channel_id: Snowflake) -> Vec<String> {
        sqlx::query_scalar::<_, String>(
            "SELECT content FROM messages WHERE author_id = ? AND channel_id = ? ORDER BY id",
        )
        .bind(author.as_u64() as i64)
        .bind(channel_id.as_u64() as i64)
        .fetch_all(&self.db.pool)
        .await
        .expect("authored messages")
    }

    async fn identity(&self, guild_id: Snowflake) -> Snowflake {
        let raw: i64 =
            sqlx::query_scalar("SELECT user_id FROM automation_identities WHERE guild_id = ?")
                .bind(guild_id.as_u64() as i64)
                .fetch_one(&self.db.pool)
                .await
                .expect("automation identity");
        Snowflake::from_u64(raw as u64)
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

async fn none_within(socket: &mut Socket, event: &str, check: impl Fn(&Value) -> bool) -> bool {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(_) => return true,
        }
    }
}

async fn connect(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let token = account
        .authorization
        .strip_prefix("Bearer ")
        .expect("bearer token");
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": token } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

#[tokio::test]
async fn a_new_member_gets_the_role_the_welcome_message_and_a_direct_message() {
    let server = spawn_server().await;
    let alice = server.register("alice_j32").await;
    let bob = server.register("bob_j32").await;
    let (guild_id, code) = server.create_guild(&alice, "Atelier J32").await;
    let channel_id = server.text_channel(&alice, guild_id).await;
    let member_role = server.role(&alice, guild_id, "Membre", 0, 1).await;
    let mut watcher = connect(&server, &alice).await;
    let (status, refused) = server
        .automation(
            &bob,
            guild_id,
            json!({ "name": "Intrus", "trigger": { "type": "member_join" }, "actions": [{ "type": "assign_role", "role_id": member_role }] }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, created) = server
        .automation(
            &alice,
            guild_id,
            json!({
                "name": "Bienvenue + Auto-rôle",
                "trigger": { "type": "member_join" },
                "actions": [
                    { "type": "assign_role", "role_id": member_role },
                    { "type": "send_message", "channel_id": channel_id, "content": "Bienvenue {user} sur {server} ! Nous sommes {member_count}. ({username})" },
                    { "type": "send_welcome_dm", "content": "Bonjour {username}, lisez les règles de {server}." }
                ]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    assert_eq!(created["cooldown_secs"], 0);
    assert_eq!(created["enabled"], true);
    let update = dispatch_where(&mut watcher, "GUILD_AUTOMATIONS_UPDATE", |_| true).await;
    assert_eq!(update["guild_id"].snowflake(), Some(guild_id));
    let identity = server.identity(guild_id).await;
    let (status, listed) = server
        .get(&format!("/guilds/{guild_id}/automations"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    assert_eq!(listed[0]["actions"][2]["type"], "send_welcome_dm");

    server.join(&bob, &code).await;
    let granted = dispatch_where(&mut watcher, "GUILD_MEMBER_UPDATE", |update| {
        update["user_id"].snowflake() == Some(bob.id)
    })
    .await;
    assert!(granted["role_ids"]
        .as_array()
        .expect("role ids")
        .iter()
        .any(|id| id.snowflake() == Some(member_role)));
    let welcome = dispatch_where(&mut watcher, "MESSAGE_CREATE", |message| {
        message["author_id"].snowflake() == Some(identity)
    })
    .await;
    assert_eq!(welcome["channel_id"].snowflake(), Some(channel_id));
    assert_eq!(
        welcome["content"],
        format!(
            "Bienvenue <@{}> sur Atelier J32 ! Nous sommes 2. (bob_j32)",
            bob.id
        )
    );
    assert_eq!(welcome["author_bot"], true);
    assert_eq!(
        welcome["app"]["automation_id"].snowflake(),
        created["id"].snowflake()
    );
    assert_eq!(welcome["app"]["author_name"], "Automatisations");
    assert_eq!(
        welcome["mentions"][0]["id"].snowflake(),
        Some(bob.id),
        "{welcome}"
    );
    let runs = server.runs_eventually(&alice, guild_id, 1).await;
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["target_id"].snowflake(), Some(bob.id));
    assert_eq!(
        runs[0]["changes"]["actions"],
        json!(["assign_role", "send_message", "send_welcome_dm"])
    );
    assert!(server
        .member_roles(&alice, guild_id, bob.id)
        .await
        .contains(&member_role));
    let (status, dms) = server.get("/dms", &bob).await;
    assert_eq!(status, StatusCode::OK, "{dms}");
    let letter = dms
        .as_array()
        .expect("dms")
        .iter()
        .find(|dm| {
            dm["recipients"].as_array().is_some_and(|people| {
                people
                    .iter()
                    .any(|user| user["id"].snowflake() == Some(identity))
            })
        })
        .cloned()
        .expect("welcome conversation");
    let dm_id = letter["id"].snowflake().expect("dm id");
    let (status, history) = server.get(&format!("/dms/{dm_id}/messages"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert_eq!(
        history[0]["content"],
        "Bonjour bob_j32, lisez les règles de Atelier J32."
    );
    let (status, reply) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &bob,
            json!({ "content": "merci" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{reply}");
    assert_eq!(reply["code"], 40048);
}

#[tokio::test]
async fn a_slash_command_answers_without_a_bot_and_respects_its_cooldown() {
    let server = spawn_server().await;
    let alice = server.register("alice_slash").await;
    let bob = server.register("bob_slash").await;
    let carol = server.register("carol_slash").await;
    let (guild_id, code) = server.create_guild(&alice, "Règles J32").await;
    server.join(&bob, &code).await;
    server.join(&carol, &code).await;
    let channel_id = server.text_channel(&alice, guild_id).await;
    let (status, created) = server
        .automation(
            &alice,
            guild_id,
            json!({
                "name": "Commande /regles",
                "trigger": { "type": "slash_command", "name": "regles", "description": "Affiche les règles du serveur" },
                "actions": [{ "type": "reply_ephemeral", "content": "1. Soyez courtois, {username}.\n2. Pas de spam sur {server}." }],
                "cooldown_secs": 30
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let rule_id = created["id"].snowflake().expect("rule id");
    let (status, taken) = server
        .automation(
            &alice,
            guild_id,
            json!({
                "name": "Doublon",
                "trigger": { "type": "slash_command", "name": "regles", "description": "Encore" },
                "actions": [{ "type": "reply_ephemeral", "content": "x" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{taken}");
    assert_eq!(taken["code"], 40052);
    let (status, commands) = server
        .get(&format!("/guilds/{guild_id}/commands"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{commands}");
    let listed = commands
        .as_array()
        .expect("commands")
        .iter()
        .find(|command| command["name"] == "regles")
        .cloned()
        .expect("automation command listed");
    assert_eq!(listed["automation_id"].snowflake(), Some(rule_id));
    assert_eq!(listed["id"].snowflake(), Some(rule_id));
    assert_eq!(listed["application_name"], "Automatisations");
    assert_eq!(listed["description"], "Affiche les règles du serveur");

    let mut invoker = connect(&server, &bob).await;
    let mut bystander = connect(&server, &carol).await;
    let (status, accepted) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": rule_id }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    assert_eq!(accepted["completed"], true);
    assert_eq!(accepted["automation_id"].snowflake(), Some(rule_id));
    let interaction_id = accepted["id"].snowflake().expect("interaction id");
    let reply = dispatch_where(&mut invoker, "MESSAGE_CREATE", |message| {
        message["app"]["interaction"]["id"].snowflake() == Some(interaction_id)
    })
    .await;
    assert_eq!(reply["app"]["ephemeral"], true);
    assert_eq!(reply["app"]["interaction"]["name"], "regles");
    assert_eq!(
        reply["app"]["interaction"]["user_id"].snowflake(),
        Some(bob.id)
    );
    assert_eq!(
        reply["content"],
        "1. Soyez courtois, bob_slash.\n2. Pas de spam sur Règles J32."
    );
    assert!(
        none_within(&mut bystander, "MESSAGE_CREATE", |message| {
            message["app"]["interaction"]["id"].snowflake() == Some(interaction_id)
        })
        .await,
        "an ephemeral reply reaches its invoker only"
    );
    let identity = server.identity(guild_id).await;
    assert!(
        server.authored_by(identity, channel_id).await.is_empty(),
        "an ephemeral reply is never stored"
    );
    let (status, cooling) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": rule_id }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{cooling}");
    assert_eq!(cooling["code"], 40053);
    let (status, other) = server
        .post(
            "/interactions",
            &carol,
            json!({ "type": "command", "channel_id": channel_id, "command_id": rule_id }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::ACCEPTED,
        "the cooldown is per member: {other}"
    );

    let (status, public) = server
        .patch(
            &format!("/guilds/{guild_id}/automations/{rule_id}"),
            &alice,
            json!({ "actions": [{ "type": "send_embed", "title": "Règles de {server}", "description": "Soyez courtois.", "color": 5793266 }], "cooldown_secs": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{public}");
    let (status, accepted) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": rule_id }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let interaction_id = accepted["id"].snowflake().expect("interaction id");
    let shown = dispatch_where(&mut bystander, "MESSAGE_CREATE", |message| {
        message["app"]["interaction"]["id"].snowflake() == Some(interaction_id)
    })
    .await;
    assert_eq!(shown["app"]["embeds"][0]["title"], "Règles de Règles J32");
    assert_eq!(shown["app"]["embeds"][0]["color"], 5_793_266);
    assert!(shown["app"].get("ephemeral").is_none());

    let (status, _) = server
        .patch(
            &format!("/guilds/{guild_id}/automations/{rule_id}"),
            &alice,
            json!({ "enabled": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, commands) = server
        .get(&format!("/guilds/{guild_id}/commands"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!commands
        .as_array()
        .expect("commands")
        .iter()
        .any(|command| command["name"] == "regles"));
    let (status, _) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": channel_id, "command_id": rule_id }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .delete(&format!("/guilds/{guild_id}/automations/{rule_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, page) = server
        .get(&format!("/guilds/{guild_id}/audit-logs"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let kinds: Vec<&str> = page["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter_map(|entry| entry["action_type"].as_str())
        .collect();
    for kind in [
        "automation_create",
        "automation_update",
        "automation_delete",
        "automation_run",
    ] {
        assert!(kinds.contains(&kind), "{kind} in {kinds:?}");
    }
}

#[tokio::test]
async fn reaction_roles_follow_the_reaction_and_keyword_rules_never_loop() {
    let server = spawn_server().await;
    let alice = server.register("alice_react").await;
    let bob = server.register("bob_react").await;
    let (guild_id, code) = server.create_guild(&alice, "Réactions J32").await;
    server.join(&bob, &code).await;
    let channel_id = server.text_channel(&alice, guild_id).await;
    let gamer = server.role(&alice, guild_id, "Joueur", 0, 1).await;
    let (status, prompt) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &alice,
            json!({ "content": "Réagissez avec ✅ pour obtenir le rôle Joueur." }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{prompt}");
    let prompt_id = prompt["id"].snowflake().expect("prompt id");
    let (status, rule) = server
        .automation(
            &alice,
            guild_id,
            json!({
                "name": "Rôles par réaction",
                "trigger": { "type": "reaction_add", "channel_id": channel_id, "message_id": prompt_id, "emoji": "✅" },
                "actions": [{ "type": "assign_role", "role_id": gamer }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    assert_eq!(rule["trigger"]["remove_on_unreact"], true);
    let mut watcher = connect(&server, &alice).await;
    let reaction = format!("/channels/{channel_id}/messages/{prompt_id}/reactions/%E2%9C%85");
    let (status, _) = server.put(&reaction, &bob).await;
    assert_eq!(status, StatusCode::OK);
    let granted = dispatch_where(&mut watcher, "GUILD_MEMBER_UPDATE", |update| {
        update["user_id"].snowflake() == Some(bob.id)
    })
    .await;
    assert!(granted["role_ids"]
        .as_array()
        .expect("roles")
        .iter()
        .any(|id| id.snowflake() == Some(gamer)));
    let (status, _) = server
        .put(
            &format!("/channels/{channel_id}/messages/{prompt_id}/reactions/%F0%9F%91%8D"),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.delete(&reaction, &bob).await;
    assert_eq!(status, StatusCode::OK);
    let withdrawn = dispatch_where(&mut watcher, "GUILD_MEMBER_UPDATE", |update| {
        update["user_id"].snowflake() == Some(bob.id)
    })
    .await;
    assert!(!withdrawn["role_ids"]
        .as_array()
        .expect("roles")
        .iter()
        .any(|id| id.snowflake() == Some(gamer)));
    assert!(!server
        .member_roles(&alice, guild_id, bob.id)
        .await
        .contains(&gamer));

    let (status, echo) = server
        .automation(
            &alice,
            guild_id,
            json!({
                "name": "Aide",
                "trigger": { "type": "keyword_match", "channel_id": channel_id, "keywords": ["Aide"] },
                "actions": [{ "type": "send_message", "content": "Besoin d'aide, {username} ? Un modérateur est disponible." }],
                "cooldown_secs": 5
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{echo}");
    assert_eq!(echo["trigger"]["keywords"], json!(["aide"]));
    let (status, chain) = server
        .automation(
            &alice,
            guild_id,
            json!({
                "name": "Disponible",
                "trigger": { "type": "keyword_match", "keywords": ["disponible"] },
                "actions": [{ "type": "send_message", "content": "Chaîne déclenchée." }],
                "cooldown_secs": 5
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{chain}");
    let (status, too_fast) = server
        .automation(
            &alice,
            guild_id,
            json!({ "name": "Trop vite", "trigger": { "type": "keyword_match", "keywords": ["x"] }, "actions": [{ "type": "send_message", "content": "x" }], "cooldown_secs": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{too_fast}");
    let identity = server.identity(guild_id).await;
    for text in ["J'ai besoin d'aide !", "aide encore"] {
        let (status, posted) = server
            .post(
                &format!("/channels/{channel_id}/messages"),
                &bob,
                json!({ "content": text }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{posted}");
    }
    let answer = dispatch_where(&mut watcher, "MESSAGE_CREATE", |message| {
        message["author_id"].snowflake() == Some(identity)
    })
    .await;
    assert_eq!(
        answer["content"],
        "Besoin d'aide, bob_react ? Un modérateur est disponible."
    );
    assert!(
        none_within(&mut watcher, "MESSAGE_CREATE", |message| {
            message["author_id"].snowflake() == Some(identity)
        })
        .await,
        "neither the cooldown nor the automation's own words fire again"
    );
    assert_eq!(
        server.authored_by(identity, channel_id).await,
        vec!["Besoin d'aide, bob_react ? Un modérateur est disponible.".to_string()]
    );
    let (status, bot) = server
        .post("/applications", &alice, json!({ "name": "Perroquet" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{bot}");
    let application_id = bot["application"]["id"].snowflake().expect("application");
    let bot_auth = format!("Bot {}", bot["token"].as_str().expect("bot token"));
    let (status, installed) = server
        .post(
            &format!("/applications/{application_id}/install"),
            &alice,
            json!({ "guild_id": guild_id, "permissions": SEND_MESSAGES | 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let (status, robot) = server
        .call(
            Method::POST,
            &format!("/channels/{channel_id}/messages"),
            &bot_auth,
            Some(json!({ "content": "Tout est disponible ici." })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{robot}");
    assert!(
        none_within(&mut watcher, "MESSAGE_CREATE", |message| {
            message["author_id"].snowflake() == Some(identity)
        })
        .await,
        "a bot never triggers a keyword rule"
    );
    let (status, _) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &alice,
            json!({ "content": "Le salon est disponible." }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let chained = dispatch_where(&mut watcher, "MESSAGE_CREATE", |message| {
        message["author_id"].snowflake() == Some(identity)
    })
    .await;
    assert_eq!(chained["content"], "Chaîne déclenchée.");
    assert_eq!(server.authored_by(identity, channel_id).await.len(), 2);
}

#[tokio::test]
async fn automations_never_hand_out_a_role_above_their_author() {
    let server = spawn_server().await;
    let alice = server.register("alice_rank").await;
    let carol = server.register("carol_rank").await;
    let dave = server.register("dave_rank").await;
    let (guild_id, code) = server.create_guild(&alice, "Hiérarchie J32").await;
    server.join(&carol, &code).await;
    let channel_id = server.text_channel(&alice, guild_id).await;
    let admin = server
        .role(&alice, guild_id, "Admin", ADMINISTRATOR, 1)
        .await;
    let senior = server.role(&alice, guild_id, "Ancien", 0, 6).await;
    let moderator = server.role(&alice, guild_id, "Modo", MANAGE_GUILD, 5).await;
    let member = server.role(&alice, guild_id, "Membre", 0, 2).await;
    let (status, _) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{moderator}", carol.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let join = |role: Snowflake| {
        json!({
            "name": "Auto-rôle",
            "trigger": { "type": "member_join" },
            "actions": [
                { "type": "assign_role", "role_id": role },
                { "type": "send_message", "channel_id": channel_id, "content": "Bienvenue {user}" }
            ]
        })
    };
    for refused in [senior, admin, moderator, guild_id] {
        let (status, body) = server.automation(&carol, guild_id, join(refused)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["code"], 40051, "{body}");
    }
    let (status, owned) = server.automation(&alice, guild_id, join(admin)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the owner may delegate any role: {owned}"
    );
    let owned_id = owned["id"].snowflake().expect("owned rule");
    let (status, toggled) = server
        .patch(
            &format!("/guilds/{guild_id}/automations/{owned_id}"),
            &carol,
            json!({ "enabled": false }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a manager may switch off a rule above her: {toggled}"
    );
    assert_eq!(toggled["enabled"], false);
    assert_eq!(
        toggled["created_by"].snowflake(),
        Some(alice.id),
        "a mere toggle keeps the author"
    );
    let (status, reshaped) = server
        .patch(
            &format!("/guilds/{guild_id}/automations/{owned_id}"),
            &carol,
            json!({ "actions": [{ "type": "assign_role", "role_id": admin }] }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{reshaped}");
    assert_eq!(reshaped["code"], 40051);
    let (status, _) = server
        .delete(
            &format!("/guilds/{guild_id}/automations/{owned_id}"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, created) = server.automation(&carol, guild_id, join(member)).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let (status, moved) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{member}"),
            &alice,
            json!({ "position": 8 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    let mut watcher = connect(&server, &alice).await;
    server.join(&dave, &code).await;
    let identity = server.identity(guild_id).await;
    let welcome = dispatch_where(&mut watcher, "MESSAGE_CREATE", |message| {
        message["author_id"].snowflake() == Some(identity)
    })
    .await;
    assert_eq!(welcome["content"], format!("Bienvenue <@{}>", dave.id));
    let runs = server.runs_eventually(&alice, guild_id, 1).await;
    assert!(server
        .member_roles(&alice, guild_id, dave.id)
        .await
        .is_empty());
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["changes"]["actions"], json!(["send_message"]));
    let skipped = runs[0]["changes"]["skipped"][0]
        .as_str()
        .unwrap_or_default();
    assert!(
        skipped.starts_with("assign_role: role Membre is above"),
        "{skipped}"
    );
}

#[tokio::test]
async fn automations_are_reserved_to_managers_and_capped_at_twenty_five() {
    let server = spawn_server().await;
    let alice = server.register("alice_cap").await;
    let bob = server.register("bob_cap").await;
    let (guild_id, code) = server.create_guild(&alice, "Plafond J32").await;
    server.join(&bob, &code).await;
    let channel_id = server.text_channel(&alice, guild_id).await;
    let rule = |index: usize| {
        json!({
            "name": format!("Accueil {index}"),
            "trigger": { "type": "member_join" },
            "actions": [{ "type": "send_message", "channel_id": channel_id, "content": "Bienvenue {user}" }]
        })
    };
    let (status, refused) = server.automation(&bob, guild_id, rule(0)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, _) = server
        .get(&format!("/guilds/{guild_id}/automations"), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for index in 1..=25 {
        let (status, created) = server.automation(&alice, guild_id, rule(index)).await;
        assert_eq!(status, StatusCode::OK, "rule {index}: {created}");
    }
    let (status, capped) = server.automation(&alice, guild_id, rule(26)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{capped}");
    assert_eq!(capped["code"], 40050);
    let (status, listed) = server
        .get(&format!("/guilds/{guild_id}/automations"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(25));
}
