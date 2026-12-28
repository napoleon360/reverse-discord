use crate::common::{connect_async, GatewaySocket};
use rcord_db::repos::{admission, automod, guilds, moderation};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::vanity::RESERVED_SLUGS;
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::middleware::client_ip::{ProxySecret, PROXY_SECRET_HEADER};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(900);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const PASSWORD: &str = "j64a porte unique";
const TOTP_KEY: &str = "j64a applications totp sealing key 0123456789";
const PROXY_SECRET: &str = "j64a-e2e-applications-proxy-secret-0123456789";
const REQUIRED: i64 = 40174;
const COOLDOWN: i64 = 40175;
const SETTLED: i64 = 40177;
const TAKEN: i64 = 40179;
const RESERVED: i64 = 40180;
const UNFINISHED: i64 = 40181;
const CHANGED: i64 = 40183;
const TIMED_OUT: i64 = 40035;
const PAUSED: i64 = 40101;
const CONFIDENCE: &str = "confidence reservee a votre equipe";
const REASON: &str = "motif reserve au candidat";

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    state: AppState,
}

struct Account {
    authorization: String,
    identify: String,
    id: Snowflake,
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
        "rcord-e2e-j64a-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn config_in(root: &Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "chat.example.test".into(),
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

async fn spawn_server(label: &str) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    let mut policy = HttpPolicy::default();
    policy.trusted_proxies = policy
        .trusted_proxies
        .with_secret(ProxySecret::parse(PROXY_SECRET).expect("proxy secret"));
    state.http = Arc::new(policy);
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    rcord_server::system::ensure(&state)
        .await
        .expect("system account");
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

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

impl TestServer {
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
            .header("authorization", &account.authorization);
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

    async fn ok(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> Value {
        let (status, answer) = self.call(method, path, account, body).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    async fn get(&self, path: &str, account: &Account) -> Value {
        self.ok(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::POST, path, account, Some(body)).await
    }

    async fn register_as(&self, username: &str, protected: bool) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/register", self.http))
            .json(&json!({ "username": username, "password": PASSWORD, "protected": protected }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            identify: token,
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn register(&self, username: &str) -> Account {
        self.register_as(username, false).await
    }

    async fn robot(&self, owner: &Account, guild: Snowflake) -> Account {
        let created = self
            .post(
                "/applications",
                owner,
                json!({ "name": "Facteur", "description": "Robot communautaire" }),
            )
            .await;
        let application = id_of(&created["application"]["id"]);
        self.post(
            &format!("/applications/{application}/install"),
            owner,
            json!({ "guild_id": guild, "permissions": 3 }),
        )
        .await;
        let token = created["token"].as_str().expect("bot token").to_string();
        Account {
            authorization: format!("Bot {token}"),
            identify: format!("Bot {token}"),
            id: id_of(&created["application"]["bot"]["id"]),
        }
    }

    async fn enter(&self, owner: &Account, guild: Snowflake, member: &Account) {
        let invite = self
            .post(&format!("/guilds/{guild}/invites"), owner, json!({}))
            .await;
        let code = invite["code"].as_str().expect("invite code").to_string();
        self.post(&format!("/invites/{code}"), member, json!({}))
            .await;
    }

    async fn channels(&self, account: &Account, guild: Snowflake) -> Vec<Value> {
        self.get(&format!("/guilds/{guild}/channels"), account)
            .await
            .as_array()
            .expect("channels")
            .clone()
    }

    async fn room(&self, owner: &Account, members: &[&Account]) -> Room {
        let guild = self
            .post("/guilds", owner, json!({ "name": "Atelier" }))
            .await;
        let guild = id_of(&guild["id"]);
        for member in members {
            self.enter(owner, guild, member).await;
        }
        let general = self
            .channels(owner, guild)
            .await
            .iter()
            .find(|channel| channel["kind"] == "text")
            .map(|channel| id_of(&channel["id"]))
            .expect("text channel");
        Room { guild, general }
    }

    async fn channel(&self, owner: &Account, guild: Snowflake, name: &str) -> Snowflake {
        let made = self
            .post(
                &format!("/guilds/{guild}/channels"),
                owner,
                json!({ "name": name, "kind": "text" }),
            )
            .await;
        id_of(&made["id"])
    }

    async fn invite(&self, owner: &Account, guild: Snowflake, options: Value) -> String {
        let invite = self
            .post(&format!("/guilds/{guild}/invites"), owner, options)
            .await;
        invite["code"].as_str().expect("code").to_string()
    }

    async fn reviewer(&self, owner: &Account, guild: Snowflake, member: &Account) {
        let role = self
            .post(
                &format!("/guilds/{guild}/roles"),
                owner,
                json!({ "name": "Accueil" }),
            )
            .await;
        let role = id_of(&role["id"]);
        self.ok(
            Method::PATCH,
            &format!("/guilds/{guild}/roles/{role}"),
            owner,
            Some(json!({ "permissions": rcord_proto::Permissions::KICK_MEMBERS })),
        )
        .await;
        self.ok(
            Method::PUT,
            &format!("/guilds/{guild}/members/{}/roles/{role}", member.id),
            owner,
            None,
        )
        .await;
    }

    async fn review(&self, owner: &Account, guild: Snowflake, questions: Value) {
        self.ok(
            Method::PUT,
            &format!("/guilds/{guild}/admission"),
            owner,
            Some(json!({ "applications": true, "questions": questions })),
        )
        .await;
    }

    async fn refused(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
        code: i64,
    ) {
        let (status, answer) = self.call(method, path, account, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {answer}");
        assert_eq!(answer["code"], code, "{path}: {answer}");
    }

    async fn apply(&self, applicant: &Account, code: &str) -> Snowflake {
        let sent = self
            .post(
                &format!("/invites/{code}/application"),
                applicant,
                json!({ "answers": [] }),
            )
            .await;
        assert_eq!(sent["status"], "pending", "{sent}");
        id_of(&sent["id"])
    }

    async fn listed(&self, reviewer: &Account, guild: Snowflake, status: &str) -> Vec<Value> {
        self.get(
            &format!("/guilds/{guild}/member-applications?status={status}"),
            reviewer,
        )
        .await["applications"]
            .as_array()
            .expect("applications")
            .clone()
    }

    async fn is_member(&self, guild: Snowflake, account: &Account) -> bool {
        guilds::is_member(&self.state.db.pool, guild, account.id)
            .await
            .expect("membership")
    }

    async fn pause(&self, guild: Snowflake) {
        let now = i64::try_from(AppState::now_secs()).expect("clock");
        let lockdown = automod::Lockdown {
            rule_id: None,
            started_at: now,
            since: now - 60,
            until: now + 600,
            joins: 9,
            pause_invites: true,
            hold_newcomers: false,
        };
        assert!(
            automod::start_lockdown(&self.state.db.pool, guild, &lockdown, now)
                .await
                .expect("lockdown")
        );
    }

    async fn notified(&self, account: &Account, wanted: &str) -> String {
        for _ in 0..100 {
            let conversations = self.get("/dms", account).await;
            for conversation in conversations.as_array().expect("conversations") {
                let id = id_of(&conversation["id"]);
                let history = self.get(&format!("/dms/{id}/messages"), account).await;
                let text = history.to_string();
                if text.contains(wanted) {
                    return text;
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the notice never came: {wanted}");
    }

    async fn requested(&self, account: &Account) {
        for _ in 0..100 {
            let held = self.get("/users/@me/message-requests", account).await;
            if held.as_array().is_some_and(|held| !held.is_empty()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the request never came");
    }

    async fn manager(&self, owner: &Account, guild: Snowflake, member: &Account) {
        let role = self
            .post(
                &format!("/guilds/{guild}/roles"),
                owner,
                json!({ "name": "Gestion" }),
            )
            .await;
        let role = id_of(&role["id"]);
        self.ok(
            Method::PATCH,
            &format!("/guilds/{guild}/roles/{role}"),
            owner,
            Some(json!({ "permissions": rcord_proto::Permissions::MANAGE_GUILD })),
        )
        .await;
        self.ok(
            Method::PUT,
            &format!("/guilds/{guild}/members/{}/roles/{role}", member.id),
            owner,
            None,
        )
        .await;
    }

    async fn guide(&self, account: &Account, guild: Snowflake) -> Value {
        self.get(&format!("/guilds/{guild}/guide"), account).await
    }

    async fn connect(&self, account: &Account) -> (GatewaySocket, Value) {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.identify } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        let ready = dispatched(&mut socket, "READY").await;
        (socket, ready)
    }

    async fn cleanup(self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

async fn dispatched(socket: &mut GatewaySocket, event: &str) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .unwrap_or_else(|_| panic!("{event} before timeout"))
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            if frame["op"] == OP_DISPATCH && frame["t"] == event {
                return frame["d"].clone();
            }
        }
    }
}

async fn heard(socket: &mut GatewaySocket) -> Vec<(String, Value)> {
    let deadline = tokio::time::Instant::now() + QUIET;
    let mut frames = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return frames;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return frames,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH {
                    frames.push((
                        frame["t"].as_str().unwrap_or_default().to_string(),
                        frame["d"].clone(),
                    ));
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => panic!("the gateway closed"),
        }
    }
}

fn names(frames: &[(String, Value)]) -> Vec<&str> {
    frames.iter().map(|(name, _)| name.as_str()).collect()
}

fn questions() -> Value {
    json!([
        { "id": "pourquoi", "title": "Pourquoi venir ?", "kind": "paragraph", "required": true },
        { "id": "jeu", "title": "Votre jeu préféré ?", "kind": "short" },
        { "id": "soirs", "title": "Quels soirs ?", "kind": "choice", "multiple": true, "options": ["Lundi", "Jeudi"] }
    ])
}

fn answers() -> Value {
    json!({ "answers": [
        { "question_id": "pourquoi", "text": CONFIDENCE },
        { "question_id": "soirs", "choices": ["Jeudi"] }
    ] })
}

fn ids(tasks: &Value) -> Vec<String> {
    tasks
        .as_array()
        .expect("tasks")
        .iter()
        .map(|task| task["id"].as_str().expect("id").to_string())
        .collect()
}

fn done(guide: &Value) -> Vec<String> {
    guide["tasks"]
        .as_array()
        .expect("tasks")
        .iter()
        .filter(|task| task["done"] == true)
        .map(|task| task["id"].as_str().expect("id").to_string())
        .collect()
}

#[tokio::test]
async fn a_candidate_enters_only_when_accepted_and_receives_nothing_while_waiting() {
    let server = spawn_server("attente").await;
    let owner = server.register("owner_j64a_attente").await;
    let carol = server.register("carol_j64a_attente").await;
    let dave = server.register("dave_j64a_attente").await;
    let bob = server.register("bob_j64a_attente").await;
    let room = server.room(&owner, &[&carol, &dave]).await;
    let guild = room.guild;
    server.reviewer(&owner, guild, &carol).await;
    let admission_path = format!("/guilds/{guild}/admission");
    assert_eq!(
        server.get(&admission_path, &owner).await["applications"],
        false
    );
    let (status, _) = server
        .call(Method::GET, &admission_path, &carol, None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let six = Value::Array(
        ["a", "b", "c", "d", "e", "f"]
            .map(|id| json!({ "id": id, "title": id }))
            .to_vec(),
    );
    let (status, _) = server
        .call(
            Method::PUT,
            &admission_path,
            &owner,
            Some(json!({ "applications": true, "questions": six })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    server.review(&owner, guild, questions()).await;
    server
        .ok(
            Method::PATCH,
            &format!("/guilds/{guild}/discovery"),
            &owner,
            Some(json!({ "is_discoverable": true, "category": "gaming" })),
        )
        .await;
    let code = server.invite(&owner, guild, json!({ "max_uses": 1 })).await;

    let shown = server.get(&format!("/invites/{code}"), &bob).await;
    assert_eq!(shown["applications"], true);
    let browsed = server.get("/guilds/discover", &bob).await;
    assert_eq!(browsed[0]["applications"], true, "{browsed}");
    for path in [
        format!("/invites/{code}"),
        format!("/invites/{code}/accept"),
        format!("/guilds/{guild}/discover-join"),
    ] {
        server
            .refused(Method::POST, &path, &bob, Some(json!({})), REQUIRED)
            .await;
    }
    assert!(!server.is_member(guild, &bob).await);

    let form = server
        .get(&format!("/invites/{code}/application"), &bob)
        .await;
    assert_eq!(form["questions"].as_array().map(Vec::len), Some(3));
    assert_eq!(
        (&form["wait_days"], &form["keep_days"]),
        (&json!(30), &json!(30))
    );
    assert!(form.get("own").is_none());
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/invites/{code}/application"),
            &bob,
            Some(json!({ "answers": [{ "question_id": "jeu", "text": "Go" }] })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a required answer is missing"
    );

    let (mut candidate, ready) = server.connect(&bob).await;
    assert!(!ready.to_string().contains(&guild.to_string()));
    let (mut reviewer, _) = server.connect(&carol).await;
    let (mut member, _) = server.connect(&dave).await;
    let sent = server
        .post(&format!("/invites/{code}/application"), &bob, answers())
        .await;
    assert_eq!(sent["answers"][0]["text"], CONFIDENCE);
    assert_eq!(sent["answers"][2]["choices"], json!(["Jeudi"]));
    let application = id_of(&sent["id"]);
    let own = dispatched(&mut candidate, "MEMBER_APPLICATION_UPDATE").await;
    assert_eq!(own["status"], "pending");
    assert!(!own.to_string().contains(CONFIDENCE));
    let told = dispatched(&mut reviewer, "GUILD_APPLICATIONS_UPDATE").await;
    assert_eq!(told, json!({ "guild_id": guild, "pending": 1 }));

    let secret = server.channel(&owner, guild, "salle-du-conseil").await;
    server
        .post(
            &format!("/channels/{}/messages", room.general),
            &owner,
            json!({ "content": "bonjour à tous" }),
        )
        .await;
    assert!(heard(&mut candidate).await.is_empty());
    let around = heard(&mut member).await;
    assert!(!names(&around)
        .iter()
        .any(|name| name.contains("APPLICATION")));
    for path in [
        format!("/guilds/{guild}/channels"),
        format!("/guilds/{guild}/members"),
        format!("/guilds/{guild}/guide"),
        format!("/guilds/{guild}/member-applications"),
        format!("/channels/{}/messages", room.general),
        format!("/channels/{secret}"),
    ] {
        let (status, _) = server.call(Method::GET, &path, &bob, None).await;
        assert!(
            status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
            "{path}: {status}"
        );
    }
    assert_eq!(server.get("/guilds", &bob).await, json!([]));

    let list_path = format!("/guilds/{guild}/member-applications");
    let (status, _) = server.call(Method::GET, &list_path, &dave, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let listed = server.listed(&carol, guild, "pending").await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["answers"][0]["text"], CONFIDENCE);
    let person = listed[0]["applicant"].as_object().expect("applicant");
    assert!(person
        .keys()
        .all(|key| ["id", "username", "display_name", "avatar_url"].contains(&key.as_str())));
    assert!(server.listed(&carol, guild, "rejected").await.is_empty());

    let approve = format!("{list_path}/{application}/approve");
    let (status, _) = server.call(Method::POST, &approve, &dave, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    server.ok(Method::POST, &approve, &carol, None).await;
    assert!(server.is_member(guild, &bob).await);
    let entered = dispatched(&mut candidate, "GUILD_CREATE").await;
    assert!(entered.to_string().contains(&guild.to_string()));
    let own = dispatched(&mut candidate, "MEMBER_APPLICATION_UPDATE").await;
    assert_eq!(own["status"], "approved");
    dispatched(&mut member, "GUILD_MEMBER_ADD").await;
    server
        .refused(Method::POST, &approve, &owner, None, SETTLED)
        .await;
    let notice = server.notified(&bob, "Candidature acceptée").await;
    assert!(!notice.contains(CONFIDENCE) && !notice.contains("carol_j64a"));

    let journal = server
        .get(&format!("/guilds/{guild}/audit-logs"), &owner)
        .await
        .to_string();
    assert!(journal.contains("application_approve") && journal.contains("admission_update"));
    assert!(!journal.contains(CONFIDENCE));

    server
        .ok(
            Method::DELETE,
            &format!("/guilds/{guild}/members/{}", bob.id),
            &owner,
            None,
        )
        .await;
    let again = server.invite(&owner, guild, json!({})).await;
    server
        .refused(
            Method::POST,
            &format!("/invites/{again}"),
            &bob,
            Some(json!({})),
            REQUIRED,
        )
        .await;
    server.robot(&owner, guild).await;
    server.cleanup().await;
}

#[tokio::test]
async fn a_refusal_a_ban_a_withdrawal_and_an_alert_each_close_the_door_their_way() {
    let server = spawn_server("refus").await;
    let owner = server.register("owner_j64a_refus").await;
    let carol = server.register("carol_j64a_refus").await;
    let bob = server.register("bob_j64a_refus").await;
    let erin = server.register("erin_j64a_refus").await;
    let room = server.room(&owner, &[&carol]).await;
    let guild = room.guild;
    server.reviewer(&owner, guild, &carol).await;
    server.review(&owner, guild, json!([])).await;
    let code = server.invite(&owner, guild, json!({})).await;
    let list_path = format!("/guilds/{guild}/member-applications");

    let first = server.apply(&bob, &code).await;
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/users/@me/guild-applications/{first}"),
            &erin,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "someone else's application");
    server
        .ok(
            Method::DELETE,
            &format!("/users/@me/guild-applications/{first}"),
            &bob,
            None,
        )
        .await;
    server
        .refused(
            Method::POST,
            &format!("{list_path}/{first}/approve"),
            &carol,
            None,
            SETTLED,
        )
        .await;

    let second = server.apply(&bob, &code).await;
    server
        .post(
            &format!("{list_path}/{second}/reject"),
            &carol,
            json!({ "reason": REASON }),
        )
        .await;
    let own = server.get("/users/@me/guild-applications", &bob).await;
    assert_eq!(own[0]["status"], "rejected");
    assert_eq!(own[0]["note"], REASON);
    assert!(own[0]["reapply_at"].is_i64());
    let read = own.to_string();
    assert!(!read.contains(&carol.id.to_string()) && !read.contains("reviewer"));
    server
        .refused(
            Method::POST,
            &format!("/invites/{code}/application"),
            &bob,
            Some(json!({ "answers": [] })),
            COOLDOWN,
        )
        .await;
    let notice = server.notified(&bob, "Candidature refusée").await;
    assert!(!notice.contains(REASON) && !notice.contains("carol_j64a"));
    let journal = server
        .get(&format!("/guilds/{guild}/audit-logs"), &owner)
        .await
        .to_string();
    assert!(journal.contains("application_reject") && !journal.contains(REASON));

    let third = server.apply(&erin, &code).await;
    server.pause(guild).await;
    server
        .refused(
            Method::POST,
            &format!("{list_path}/{third}/approve"),
            &carol,
            None,
            PAUSED,
        )
        .await;
    let late = server.register("late_j64a_refus").await;
    server
        .refused(
            Method::POST,
            &format!("/invites/{code}/application"),
            &late,
            Some(json!({ "answers": [] })),
            PAUSED,
        )
        .await;
    let (mut candidate, _) = server.connect(&erin).await;
    server
        .ok(
            Method::PUT,
            &format!("/guilds/{guild}/bans/{}", erin.id),
            &owner,
            Some(json!({})),
        )
        .await;
    let own = dispatched(&mut candidate, "MEMBER_APPLICATION_UPDATE").await;
    assert_eq!(own["status"], "rejected");
    let (status, _) = server
        .call(
            Method::GET,
            &format!("/invites/{code}/application"),
            &erin,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(!server.is_member(guild, &erin).await);
    server.cleanup().await;
}

#[tokio::test]
async fn an_accepted_person_still_reads_the_rules_and_a_changed_mode_keeps_what_waits() {
    let server = spawn_server("regles").await;
    let owner = server.register("owner_j64a_regles").await;
    let bob = server.register("bob_j64a_regles").await;
    let erin = server.register("erin_j64a_regles").await;
    let room = server.room(&owner, &[]).await;
    let guild = room.guild;
    server
        .ok(
            Method::PUT,
            &format!("/guilds/{guild}/screening"),
            &owner,
            Some(json!({ "enabled": true, "description": "", "rules": ["Soyez aimable"] })),
        )
        .await;
    server.review(&owner, guild, json!([])).await;
    let admission = server
        .get(&format!("/guilds/{guild}/admission"), &owner)
        .await;
    assert_eq!(
        (&admission["applications"], &admission["rules"]),
        (&json!(true), &json!(true))
    );
    let code = server.invite(&owner, guild, json!({})).await;
    let first = server.apply(&bob, &code).await;
    let second = server.apply(&erin, &code).await;
    server
        .ok(
            Method::POST,
            &format!("/guilds/{guild}/member-applications/{first}/approve"),
            &owner,
            None,
        )
        .await;
    let rules = server
        .get(&format!("/guilds/{guild}/screening"), &bob)
        .await;
    assert_eq!(rules["pending"], true);

    server
        .ok(
            Method::PUT,
            &format!("/guilds/{guild}/admission"),
            &owner,
            Some(json!({ "applications": false, "questions": [] })),
        )
        .await;
    assert_eq!(server.listed(&owner, guild, "pending").await.len(), 1);
    server
        .post(&format!("/invites/{code}"), &erin, json!({}))
        .await;
    assert!(server.is_member(guild, &erin).await);
    server
        .refused(
            Method::POST,
            &format!("/guilds/{guild}/member-applications/{second}/approve"),
            &owner,
            None,
            SETTLED,
        )
        .await;
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/invites/{code}/application"),
            &erin,
            Some(json!({ "answers": [] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    server.cleanup().await;
}

#[tokio::test]
async fn writing_to_a_candidate_follows_their_rules_and_tells_the_team_nothing() {
    let server = spawn_server("contact").await;
    let owner = server.register("owner_j64a_contact").await;
    let open = server.register("open_j64a_contact").await;
    let blocking = server.register("blocking_j64a_contact").await;
    let friends_only = server.register("friends_j64a_contact").await;
    let youth = server.register_as("youth_j64a_contact", true).await;
    let room = server.room(&owner, &[]).await;
    let guild = room.guild;
    server.review(&owner, guild, json!([])).await;
    let code = server.invite(&owner, guild, json!({})).await;
    server
        .ok(
            Method::PUT,
            &format!("/friends/{}/block", owner.id),
            &blocking,
            None,
        )
        .await;
    server
        .ok(
            Method::PATCH,
            "/users/@me/settings",
            &friends_only,
            Some(json!({ "ui": { "dm_privacy": "friends_only" } })),
        )
        .await;
    let mut answers = Vec::new();
    let mut ids = Vec::new();
    for candidate in [&open, &blocking, &friends_only, &youth] {
        let id = server.apply(candidate, &code).await;
        ids.push(id);
        answers.push(
            server
                .call(
                    Method::POST,
                    &format!("/guilds/{guild}/member-applications/{id}/contact"),
                    &owner,
                    Some(json!({ "content": "Pouvez-vous préciser vos soirs ?" })),
                )
                .await,
        );
    }
    for id in ids.iter().take(2).cycle().take(8) {
        answers.push(
            server
                .call(
                    Method::POST,
                    &format!("/guilds/{guild}/member-applications/{id}/contact"),
                    &owner,
                    Some(json!({ "content": "Avez-vous lu mon message ?" })),
                )
                .await,
        );
    }
    assert!(answers.iter().all(|answer| *answer == answers[0]));
    assert_eq!(answers[0].0, StatusCode::OK);
    let listed = server.listed(&owner, guild, "pending").await;
    assert!(listed.iter().all(|it| it["contacted_at"].is_i64()));
    for candidate in [&open, &youth] {
        server.requested(candidate).await;
    }
    for (candidate, expected) in [(&open, 1), (&blocking, 0), (&friends_only, 0)] {
        let held = server.get("/users/@me/message-requests", candidate).await;
        assert_eq!(held.as_array().map(Vec::len), Some(expected), "{held}");
        if expected == 1 {
            assert!(held.to_string().contains("À propos de votre candidature"));
        }
    }
    let staff_side = server.get("/dms", &owner).await;
    for candidate in [&open, &blocking, &friends_only, &youth] {
        assert!(!staff_side.to_string().contains(&candidate.id.to_string()));
    }
    let request = server.get("/users/@me/message-requests", &open).await;
    let dm = id_of(&request[0]["dm_id"]);
    server
        .ok(
            Method::PUT,
            &format!("/users/@me/message-requests/{dm}"),
            &open,
            None,
        )
        .await;
    server
        .post(
            &format!("/dms/{dm}/messages"),
            &open,
            json!({ "content": "Le jeudi." }),
        )
        .await;
    let staff_side = server.get("/dms", &owner).await;
    assert!(staff_side.to_string().contains(&open.id.to_string()));
    server.cleanup().await;
}

#[tokio::test]
async fn answers_belong_to_their_author_and_leave_with_the_account() {
    let server = spawn_server("export").await;
    let owner = server.register("owner_j64a_export").await;
    let bob = server.register("bob_j64a_export").await;
    let room = server.room(&owner, &[]).await;
    server.review(&owner, room.guild, questions()).await;
    let code = server.invite(&owner, room.guild, json!({})).await;
    server
        .post(&format!("/invites/{code}/application"), &bob, answers())
        .await;
    let mine = server.get("/users/@me/export", &bob).await;
    assert_eq!(
        mine["guild_applications"][0]["answers"][0]["text"],
        CONFIDENCE
    );
    let theirs = server.get("/users/@me/export", &owner).await;
    assert!(!theirs.to_string().contains(CONFIDENCE));
    let template = server
        .call(
            Method::GET,
            &format!("/guilds/{}/template", room.guild),
            &owner,
            None,
        )
        .await;
    assert!(!template.1.to_string().contains(CONFIDENCE));
    let (mut team, _) = server.connect(&owner).await;
    server
        .ok(
            Method::DELETE,
            "/users/@me",
            &bob,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    let told = dispatched(&mut team, "GUILD_APPLICATIONS_UPDATE").await;
    assert_eq!(told["pending"], 0, "{told}");
    let page = server.listed(&owner, room.guild, "pending").await;
    assert!(page.is_empty());
    let left = admission::own(&server.state.db.pool, bob.id, None, 0)
        .await
        .expect("own");
    assert!(left.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn a_personal_address_opens_what_a_code_opens_and_nothing_more() {
    let server = spawn_server("adresse").await;
    let owner = server.register("owner_j64a_adresse").await;
    let rival = server.register("rival_j64a_adresse").await;
    let bob = server.register("bob_j64a_adresse").await;
    let banned = server.register("banned_j64a_adresse").await;
    let room = server.room(&owner, &[&bob]).await;
    let other = server.room(&rival, &[]).await;
    let guild = room.guild;
    let path = format!("/guilds/{guild}/vanity");
    let claim = |slug: &str| Some(json!({ "slug": slug }));
    let (status, _) = server
        .call(Method::PUT, &path, &bob, claim("les-amis"))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let set = server
        .ok(Method::PUT, &path, &owner, claim("Les-Amis"))
        .await;
    assert_eq!(set["slug"], "les-amis");
    for (slug, code) in [("admin", RESERVED), ("rcord-officiel", RESERVED)] {
        server
            .refused(Method::PUT, &path, &owner, claim(slug), code)
            .await;
    }
    let (status, _) = server.call(Method::PUT, &path, &owner, claim("é!")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    server
        .refused(
            Method::PUT,
            &format!("/guilds/{}/vanity", other.guild),
            &rival,
            claim("LES-amis"),
            TAKEN,
        )
        .await;

    let shown = server.get("/invites/LES-AMIS", &rival).await;
    assert_eq!(shown["code"], "les-amis");
    assert_eq!(shown["guild_name"], "Atelier");
    assert!(shown["inviter_name"].is_null() && shown["max_uses"].is_null());
    moderation::ban(&server.state.db.pool, guild, banned.id, owner.id, None)
        .await
        .expect("ban");
    let (status, _) = server
        .call(Method::POST, "/invites/les-amis", &banned, Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    server
        .post(
            &format!("/guilds/{}/automod/rules", other.guild),
            &rival,
            json!({ "name": "Invitations", "trigger_type": "invite", "actions": [{ "type": "block_message" }] }),
        )
        .await;
    server.enter(&rival, other.guild, &bob).await;
    let (status, blocked) = server
        .call(
            Method::POST,
            &format!("/channels/{}/messages", other.general),
            &bob,
            Some(json!({ "content": "venez : https://chat.example.test/invite/Les-Amis" })),
        )
        .await;
    assert_ne!(status, StatusCode::OK, "{blocked}");

    server.review(&owner, guild, json!([])).await;
    server
        .refused(
            Method::POST,
            "/invites/les-amis",
            &rival,
            Some(json!({})),
            REQUIRED,
        )
        .await;
    server.apply(&rival, "Les-Amis").await;
    assert_eq!(
        server.listed(&owner, guild, "pending").await[0]["source"],
        "vanity"
    );
    let late = server.register("late_j64a_adresse").await;
    server.pause(guild).await;
    server
        .refused(
            Method::POST,
            "/invites/les-amis",
            &late,
            Some(json!({})),
            PAUSED,
        )
        .await;

    let cut = server.ok(Method::DELETE, &path, &owner, None).await;
    assert!(cut["slug"].is_null());
    assert_eq!(cut["held"][0]["slug"], "les-amis");
    let (status, _) = server
        .call(Method::GET, "/invites/les-amis", &late, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    server
        .refused(
            Method::PUT,
            &format!("/guilds/{}/vanity", other.guild),
            &rival,
            claim("les-amis"),
            TAKEN,
        )
        .await;
    server
        .ok(Method::PUT, &path, &owner, claim("les-amis"))
        .await;
    let journal = server
        .get(
            &format!("/guilds/{guild}/audit-logs?action_type=vanity_update"),
            &owner,
        )
        .await;
    assert_eq!(
        journal["entries"].as_array().map(Vec::len),
        Some(3),
        "{journal}"
    );
    server.cleanup().await;
}

#[test]
fn every_first_word_of_a_real_address_is_reserved() {
    fn collect(directory: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(directory).expect("sources") {
            let path = entry.expect("a file").path();
            if path.is_dir() {
                collect(&path, found);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                let text = std::fs::read_to_string(&path).expect("a source");
                let served = text.split("#[cfg(test)]").next().unwrap_or_default();
                found.extend(
                    served
                        .split("\"/")
                        .skip(1)
                        .filter_map(|rest| rest.split('"').next())
                        .filter_map(|route| route.split('/').next())
                        .filter(|word| {
                            word.len() >= 3
                                && word.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                        })
                        .map(str::to_string),
                );
            }
        }
    }
    let mut found = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/api"),
        &mut found,
    );
    found.sort();
    found.dedup();
    assert!(found.contains(&"guilds".to_string()) && found.len() > 20);
    let free: Vec<&String> = found
        .iter()
        .filter(|word| !RESERVED_SLUGS.contains(&word.as_str()))
        .collect();
    assert!(free.is_empty(), "{free:?}");
}

#[tokio::test]
async fn the_guide_follows_each_member_and_names_only_what_they_see() {
    let server = spawn_server("guide").await;
    let owner = server.register("owner_j64a_guide").await;
    let carol = server.register("carol_j64a_guide").await;
    let bob = server.register("bob_j64a_guide").await;
    let youth = server.register_as("youth_j64a_guide", true).await;
    let room = server.room(&owner, &[&carol, &bob, &youth]).await;
    let guild = room.guild;
    server.reviewer(&owner, guild, &carol).await;
    let rules = server.channel(&owner, guild, "reglement").await;
    let adult = server.channel(&owner, guild, "salon-adulte").await;
    server
        .post(
            &format!("/channels/{rules}/messages"),
            &owner,
            json!({ "content": "Le règlement" }),
        )
        .await;
    server
        .ok(
            Method::PATCH,
            &format!("/channels/{adult}"),
            &owner,
            Some(json!({ "nsfw": true })),
        )
        .await;
    assert_eq!(server.guide(&bob, guild).await["enabled"], false);

    let config = format!("/guilds/{guild}/guide/config");
    let wanted = json!({
        "enabled": true,
        "welcome": "Bienvenue à l’Atelier !",
        "author_id": carol.id,
        "tasks": [
            { "id": "lire", "title": "Lire le règlement", "kind": "read_channel", "channel_id": rules },
            { "id": "dire", "title": "Dire bonjour", "kind": "post_message", "channel_id": room.general },
            { "id": "adulte", "title": "Lire la salle", "kind": "read_channel", "channel_id": adult },
            { "id": "profil", "title": "Remplir votre profil", "kind": "complete_profile" }
        ],
        "resources": [
            { "channel_id": rules, "title": "Règlement", "description": "À lire" },
            { "channel_id": adult, "title": "Salle", "description": CONFIDENCE }
        ]
    });
    let (status, _) = server
        .call(Method::PUT, &config, &bob, Some(wanted.clone()))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for (field, value) in [
        ("tasks", json!([])),
        ("author_id", json!(bob.id)),
        (
            "resources",
            json!([{ "channel_id": Snowflake::from_u64(1), "title": "Ailleurs" }]),
        ),
    ] {
        let mut wrong = wanted.clone();
        wrong[field] = value;
        let (status, _) = server.call(Method::PUT, &config, &owner, Some(wrong)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}");
    }
    let (mut socket, _) = server.connect(&bob).await;
    server
        .ok(Method::PUT, &config, &owner, Some(wanted.clone()))
        .await;
    assert_eq!(
        dispatched(&mut socket, "GUILD_GUIDE_UPDATE").await,
        json!({ "guild_id": guild })
    );

    let seen = server.guide(&bob, guild).await;
    assert_eq!(ids(&seen["tasks"]), ["lire", "dire", "adulte", "profil"]);
    assert!(done(&seen).is_empty());
    assert_eq!(seen["author"]["username"], "carol_j64a_guide");
    assert_eq!(seen["resources"][1]["closed"], true);
    assert!(!seen.to_string().contains(CONFIDENCE));
    let sheltered = server.guide(&youth, guild).await;
    assert_eq!(ids(&sheltered["tasks"]), ["lire", "dire", "profil"]);
    assert!(!sheltered.to_string().contains(&adult.to_string()));

    let hide = format!("/guilds/{guild}/guide/hidden");
    server
        .refused(
            Method::PUT,
            &hide,
            &youth,
            Some(json!({ "hidden": true })),
            UNFINISHED,
        )
        .await;
    server
        .post(
            &format!("/channels/{}/messages", room.general),
            &youth,
            json!({ "content": "bonjour" }),
        )
        .await;
    server
        .post(
            &format!("/channels/{}/messages", room.general),
            &bob,
            json!({ "content": "bonjour" }),
        )
        .await;
    assert_eq!(
        dispatched(&mut socket, "MEMBER_GUIDE_UPDATE").await,
        json!({ "guild_id": guild })
    );
    server
        .post(&format!("/channels/{rules}/ack"), &youth, json!({}))
        .await;
    server
        .ok(
            Method::PATCH,
            &format!("/guilds/{guild}/members/@me"),
            &youth,
            Some(json!({ "nick": "Jeune pousse" })),
        )
        .await;
    let finished = server.guide(&youth, guild).await;
    assert_eq!(finished["finished"], true, "{finished}");
    let hidden = server
        .ok(Method::PUT, &hide, &youth, Some(json!({ "hidden": true })))
        .await;
    assert_eq!(hidden["hidden"], true);
    assert_eq!(server.guide(&youth, guild).await["hidden"], true);

    server
        .ok(Method::DELETE, &format!("/channels/{rules}"), &owner, None)
        .await;
    let kept = server.guide(&youth, guild).await;
    assert_eq!(done(&kept), ["lire", "dire", "profil"]);
    assert!(!kept.to_string().contains(&rules.to_string()));
    let seen = server.guide(&bob, guild).await;
    assert_eq!(ids(&seen["tasks"]), ["dire", "adulte", "profil"]);
    assert!(!seen.to_string().contains(&rules.to_string()));
    server
        .ok(
            Method::DELETE,
            &format!("/guilds/{guild}/members/{}", carol.id),
            &owner,
            None,
        )
        .await;
    let unsigned = server.guide(&bob, guild).await;
    assert!(unsigned.get("author").is_none());
    assert_eq!(unsigned["welcome"], "Bienvenue à l’Atelier !");
    server.cleanup().await;
}

#[tokio::test]
async fn a_manager_never_reads_a_room_kept_from_them_and_never_erases_it() {
    let server = spawn_server("voile").await;
    let owner = server.register("owner_j64a_voile").await;
    let youth = server.register_as("youth_j64a_voile", true).await;
    let bob = server.register("bob_j64a_voile").await;
    let room = server.room(&owner, &[&youth, &bob]).await;
    let guild = room.guild;
    server.manager(&owner, guild, &youth).await;
    let adult = server.channel(&owner, guild, "salon-adulte").await;
    server
        .ok(
            Method::PATCH,
            &format!("/channels/{adult}"),
            &owner,
            Some(json!({ "nsfw": true })),
        )
        .await;
    let config = format!("/guilds/{guild}/guide/config");
    let guide = json!({
        "enabled": true,
        "welcome": "Bienvenue !",
        "author_id": owner.id,
        "tasks": [
            { "id": "dire", "title": "Dire bonjour", "kind": "post_message", "channel_id": room.general },
            { "id": "adulte", "title": CONFIDENCE, "kind": "read_channel", "channel_id": adult },
            { "id": "profil", "title": "Votre profil", "kind": "complete_profile" }
        ],
        "resources": [
            { "channel_id": adult, "title": CONFIDENCE, "description": CONFIDENCE },
            { "channel_id": room.general, "title": "Général" }
        ]
    });
    let whole = server.ok(Method::PUT, &config, &owner, Some(guide)).await;
    assert_eq!(
        whole["doubts"],
        json!([{ "task_id": "adulte", "reason": "empty_channel" }])
    );
    rcord_db::repos::guides::record(
        &server.state.db.pool,
        guild,
        bob.id,
        &["adulte".to_string()],
        5,
    )
    .await
    .expect("a step done");

    let mut seen = server.get(&config, &youth).await;
    let text = seen.to_string();
    assert!(!text.contains(&adult.to_string()) && !text.contains(CONFIDENCE));
    assert_eq!(seen["tasks"][1]["hidden"], true);
    assert_eq!(seen["resources"][0]["kept"], 0);
    assert!(seen.get("doubts").is_none(), "{seen}");
    seen["welcome"] = json!("Bonjour !");
    seen["author_id"] = json!(owner.id);
    let saved = server
        .ok(Method::PUT, &config, &youth, Some(seen.clone()))
        .await;
    assert!(!saved.to_string().contains(CONFIDENCE));
    let after = server.get(&config, &owner).await;
    assert_eq!(after["welcome"], "Bonjour !");
    assert_eq!(after["tasks"], whole["tasks"]);
    assert_eq!(after["resources"], whole["resources"]);
    assert_eq!(done(&server.guide(&bob, guild).await), ["adulte"]);
    let mut named = server.get(&config, &youth).await;
    let mut invented = named.clone();
    named["tasks"][0]["channel_id"] = json!(adult);
    invented["resources"][0]["kept"] = json!(6);
    for wrong in [named, invented] {
        let (status, answer) = server.call(Method::PUT, &config, &youth, Some(wrong)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    }

    let path = format!("/guilds/{guild}/onboarding");
    let welcome = json!({
        "enabled": true,
        "prompts": [{
            "id": "envies",
            "title": "Vos envies",
            "options": [
                { "id": "parler", "label": "Parler", "channel_ids": [room.general, adult] },
                { "id": "adultes", "label": CONFIDENCE, "description": CONFIDENCE, "channel_ids": [adult] }
            ]
        }],
        "default_channel_ids": [room.general, adult]
    });
    let whole = server.ok(Method::PUT, &path, &owner, Some(welcome)).await;
    let seen = server.get(&format!("{path}/config"), &youth).await;
    let text = seen.to_string();
    assert!(!text.contains(&adult.to_string()) && !text.contains(CONFIDENCE));
    let options = &seen["prompts"][0]["options"];
    assert_eq!(options[0]["hidden_channels"], 1);
    assert_eq!(options[1]["label"], "");
    assert_eq!(seen["hidden_default_channels"], 1);
    let mut named = seen.clone();
    named["prompts"][0]["options"][0]["channel_ids"] = json!([adult]);
    let (status, answer) = server.call(Method::PUT, &path, &youth, Some(named)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    let saved = server.ok(Method::PUT, &path, &youth, Some(seen)).await;
    assert!(!saved.to_string().contains(CONFIDENCE));
    let after = server.get(&format!("{path}/config"), &owner).await;
    assert_eq!(after["prompts"], whole["prompts"]);
    assert_eq!(after["default_channel_ids"], whole["default_channel_ids"]);
    server.cleanup().await;
}

#[tokio::test]
async fn two_managers_never_swap_nor_lose_what_one_of_them_cannot_see() {
    let server = spawn_server("croises").await;
    let owner = server.register("owner_j64a_croises").await;
    let youth = server.register_as("youth_j64a_croises", true).await;
    let room = server.room(&owner, &[&youth]).await;
    let guild = room.guild;
    server.manager(&owner, guild, &youth).await;
    let news = server.channel(&owner, guild, "nouvelles").await;
    let adult = server.channel(&owner, guild, "salon-adulte").await;
    let other = server.channel(&owner, guild, "autre-adulte").await;
    for hidden in [adult, other] {
        server
            .ok(
                Method::PATCH,
                &format!("/channels/{hidden}"),
                &owner,
                Some(json!({ "nsfw": true })),
            )
            .await;
    }
    let config = format!("/guilds/{guild}/guide/config");
    let page = |id: Snowflake, title: &str| json!({ "channel_id": id, "title": title });
    let guide =
        |pages: Value| json!({ "enabled": false, "welcome": "Bienvenue !", "resources": pages });
    server
        .ok(
            Method::PUT,
            &config,
            &owner,
            Some(guide(json!([
                page(adult, "Un"),
                page(room.general, "Deux")
            ]))),
        )
        .await;
    let late = server.get(&config, &youth).await;
    let moved = guide(json!([
        page(news, "Zéro"),
        page(adult, "Un"),
        page(other, "Trois")
    ]));
    server.ok(Method::PUT, &config, &owner, Some(moved)).await;
    let whole = server.get(&config, &owner).await;
    server
        .refused(Method::PUT, &config, &youth, Some(late), CHANGED)
        .await;
    let unsaid = guide(json!([page(news, "Zéro")]));
    server
        .refused(Method::PUT, &config, &youth, Some(unsaid), CHANGED)
        .await;
    assert_eq!(server.get(&config, &owner).await, whole);
    let read = server.get(&config, &youth).await;
    let mut first = read.clone();
    first["welcome"] = json!("Premier");
    let mut second = read;
    second["welcome"] = json!("Second");
    let (left, right) = tokio::join!(
        server.call(Method::PUT, &config, &youth, Some(first)),
        server.call(Method::PUT, &config, &youth, Some(second)),
    );
    let mut statuses = [left.0, right.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::FORBIDDEN]);
    assert_eq!(
        server.get(&config, &owner).await["resources"],
        whole["resources"]
    );

    let path = format!("/guilds/{guild}/onboarding");
    let settings = format!("{path}/config");
    let welcome = json!({
        "enabled": true,
        "prompts": [{
            "id": "envies",
            "title": "Vos envies",
            "options": [{ "id": "parler", "label": "Parler", "channel_ids": [room.general, adult] }]
        }],
        "default_channel_ids": [news, adult]
    });
    server
        .ok(Method::PUT, &path, &owner, Some(welcome.clone()))
        .await;
    let late = server.get(&settings, &youth).await;
    server.ok(Method::PUT, &path, &owner, Some(welcome)).await;
    let whole = server.get(&settings, &owner).await;
    let mut unsaid = late.clone();
    let fields = unsaid.as_object_mut().expect("settings");
    fields.remove("updated_at");
    fields.remove("hidden_default_channels");
    fields["prompts"][0]["options"][0]
        .as_object_mut()
        .expect("answer")
        .remove("hidden_channels");
    let mut miscounted = server.get(&settings, &youth).await;
    miscounted["hidden_default_channels"] = json!(2);
    for wrong in [late, unsaid, miscounted] {
        server
            .refused(Method::PUT, &path, &youth, Some(wrong), CHANGED)
            .await;
    }
    assert_eq!(server.get(&settings, &owner).await, whole);
    let mut removed = server.get(&settings, &youth).await;
    removed["hidden_default_channels"] = json!(0);
    server.ok(Method::PUT, &path, &youth, Some(removed)).await;
    let after = server.get(&settings, &owner).await;
    assert_eq!(after["default_channel_ids"], json!([news]));
    assert_eq!(after["prompts"], whole["prompts"]);
    server.cleanup().await;
}

#[tokio::test]
async fn a_reviewer_in_time_out_neither_reads_answers_nor_lets_anyone_in() {
    let server = spawn_server("exclu").await;
    let owner = server.register("owner_j64a_exclu").await;
    let carol = server.register("carol_j64a_exclu").await;
    let bob = server.register("bob_j64a_exclu").await;
    let room = server.room(&owner, &[&carol]).await;
    let guild = room.guild;
    server.reviewer(&owner, guild, &carol).await;
    server.review(&owner, guild, json!([])).await;
    let code = server.invite(&owner, guild, json!({})).await;
    let application = server.apply(&bob, &code).await;
    assert_eq!(server.listed(&carol, guild, "pending").await.len(), 1);
    let timeout = format!("/guilds/{guild}/members/{}/timeout", carol.id);
    server
        .ok(
            Method::PATCH,
            &timeout,
            &owner,
            Some(json!({ "duration_secs": 600 })),
        )
        .await;
    let team = format!("/guilds/{guild}/member-applications");
    let one = format!("{team}/{application}");
    for (method, path, body) in [
        (Method::GET, team.clone(), None),
        (Method::GET, format!("{team}/pending"), None),
        (Method::POST, format!("{one}/approve"), None),
        (
            Method::POST,
            format!("{one}/reject"),
            Some(json!({ "reason": "" })),
        ),
        (
            Method::POST,
            format!("{one}/contact"),
            Some(json!({ "content": "Bonjour" })),
        ),
    ] {
        server.refused(method, &path, &carol, body, TIMED_OUT).await;
    }
    assert!(!server.is_member(guild, &bob).await);
    server
        .ok(
            Method::PATCH,
            &timeout,
            &owner,
            Some(json!({ "duration_secs": null })),
        )
        .await;
    server
        .ok(Method::POST, &format!("{one}/approve"), &carol, None)
        .await;
    assert!(server.is_member(guild, &bob).await);
    server.cleanup().await;
}

#[tokio::test]
async fn a_step_that_cannot_be_done_is_left_out_and_told_to_the_team() {
    let server = spawn_server("impossible").await;
    let owner = server.register("owner_j64a_impossible").await;
    let bob = server.register("bob_j64a_impossible").await;
    let room = server.room(&owner, &[&bob]).await;
    let guild = room.guild;
    let empty = server.channel(&owner, guild, "vide").await;
    let quiet = server.channel(&owner, guild, "annonces").await;
    server
        .ok(
            Method::PUT,
            &format!("/channels/{quiet}/overwrites/{guild}"),
            &owner,
            Some(json!({
                "target_kind": "role",
                "allow": 0,
                "deny": rcord_proto::Permissions::SEND_MESSAGES
            })),
        )
        .await;
    let saved = server
        .ok(
            Method::PUT,
            &format!("/guilds/{guild}/guide/config"),
            &owner,
            Some(json!({
                "enabled": true,
                "welcome": "Bienvenue !",
                "tasks": [
                    { "id": "lire", "title": "Lire", "kind": "read_channel", "channel_id": empty },
                    { "id": "dire", "title": "Dire", "kind": "post_message", "channel_id": quiet },
                    { "id": "role", "title": "Choisir", "kind": "choose_role" },
                    { "id": "profil", "title": "Profil", "kind": "complete_profile" }
                ]
            })),
        )
        .await;
    assert_eq!(
        saved["doubts"],
        json!([
            { "task_id": "lire", "reason": "empty_channel" },
            { "task_id": "dire", "reason": "read_only_channel" },
            { "task_id": "role", "reason": "no_role_offered" }
        ])
    );
    assert_eq!(ids(&server.guide(&bob, guild).await["tasks"]), ["profil"]);
    server
        .post(
            &format!("/channels/{empty}/messages"),
            &owner,
            json!({ "content": "À lire" }),
        )
        .await;
    assert_eq!(
        ids(&server.guide(&bob, guild).await["tasks"]),
        ["lire", "profil"]
    );
    server.cleanup().await;
}

#[tokio::test]
async fn an_answer_never_lands_under_another_question_and_the_team_sees_a_count() {
    let server = spawn_server("intitule").await;
    let owner = server.register("owner_j64a_intitule").await;
    let carol = server.register("carol_j64a_intitule").await;
    let bob = server.register("bob_j64a_intitule").await;
    let room = server.room(&owner, &[&carol]).await;
    let guild = room.guild;
    server.reviewer(&owner, guild, &carol).await;
    server.review(&owner, guild, questions()).await;
    let code = server.invite(&owner, guild, json!({})).await;
    let form = format!("/invites/{code}/application");
    let sent = |title: &str| {
        json!({ "answers": [
            { "question_id": "pourquoi", "question": title, "text": CONFIDENCE }
        ] })
    };
    let (status, answer) = server
        .call(Method::POST, &form, &bob, Some(sent("Un autre intitulé")))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    let pending = format!("/guilds/{guild}/member-applications/pending");
    assert_eq!(server.get(&pending, &carol).await["pending"], 0);
    server.post(&form, &bob, sent("Pourquoi venir ?")).await;
    assert_eq!(
        server.get(&pending, &carol).await,
        json!({ "guild_id": guild, "pending": 1 })
    );
    let (status, _) = server.call(Method::GET, &pending, &bob, None).await;
    assert!(!status.is_success());
    server.cleanup().await;
}

#[tokio::test]
async fn former_addresses_are_few_and_the_refusal_says_until_when() {
    let server = spawn_server("reserve").await;
    let owner = server.register("owner_j64a_reserve").await;
    let room = server.room(&owner, &[]).await;
    let path = format!("/guilds/{}/vanity", room.guild);
    let claim = |slug: &str| Some(json!({ "slug": slug }));
    for slug in ["un-un", "deux", "trois", "quatre", "cinq", "six-six"] {
        server.ok(Method::PUT, &path, &owner, claim(slug)).await;
    }
    let held = server.get(&path, &owner).await;
    assert_eq!(held["held"].as_array().map(Vec::len), Some(5));
    let (status, answer) = server.call(Method::PUT, &path, &owner, claim("sept")).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(answer["code"], rcord_proto::vanity::VANITY_HOARDING_CODE);
    let until = held["held"][4]["until"].as_i64().expect("a date");
    assert!(answer.to_string().contains(&until.to_string()), "{answer}");
    server.ok(Method::PUT, &path, &owner, claim("un-un")).await;
    server.cleanup().await;
}

fn guild_routes() -> Vec<String> {
    fn collect(directory: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(directory).expect("sources") {
            let path = entry.expect("a file").path();
            if path.is_dir() {
                collect(&path, found);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                let text = std::fs::read_to_string(&path).expect("a source");
                found.extend(
                    text.split('"')
                        .filter(|piece| {
                            ["/guilds/{", "/channels/{"]
                                .iter()
                                .any(|start| piece.starts_with(start))
                                && !piece.contains(char::is_whitespace)
                        })
                        .map(str::to_string),
                );
            }
        }
    }
    let mut found = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/api"),
        &mut found,
    );
    found.sort();
    found.dedup();
    found
}

#[tokio::test]
async fn a_waiting_person_opens_no_route_of_the_server_they_wait_for() {
    let server = spawn_server("balayage").await;
    let owner = server.register("owner_j64a_balayage").await;
    let bob = server.register("bob_j64a_balayage").await;
    let room = server.room(&owner, &[]).await;
    let guild = room.guild;
    server.review(&owner, guild, json!([])).await;
    let code = server.invite(&owner, guild, json!({})).await;
    server.apply(&bob, &code).await;
    let filled = |route: &str| {
        route
            .split('/')
            .map(|part| {
                if part == "{guild_id}" {
                    guild.to_string()
                } else if part == "{user_id}" || part == "{member_id}" {
                    owner.id.to_string()
                } else if part.starts_with('{') {
                    room.general.to_string()
                } else {
                    part.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("/")
    };
    let routes = guild_routes();
    let mut opened = Vec::new();
    let mut useful = 0;
    let mut turn: u32 = 0;
    for route in &routes {
        for (account, method) in [
            (&owner, Method::GET),
            (&bob, Method::GET),
            (&bob, Method::POST),
            (&bob, Method::PUT),
            (&bob, Method::PATCH),
            (&bob, Method::DELETE),
        ] {
            turn += 1;
            let [_, high, middle, low] = turn.to_be_bytes();
            let mut request = server
                .client
                .request(
                    method.clone(),
                    format!("{}/api/v1{}", server.http, filled(route)),
                )
                .header("authorization", &account.authorization)
                .header("x-forwarded-for", format!("10.{high}.{middle}.{low}"))
                .header("x-forwarded-proto", "https")
                .header(PROXY_SECRET_HEADER, PROXY_SECRET);
            if method != Method::GET {
                request = request.json(&json!({}));
            }
            let status = request.send().await.expect("a route").status();
            if account.id == owner.id {
                useful += usize::from(status.is_success());
            } else if status.is_success() || status == StatusCode::TOO_MANY_REQUESTS {
                opened.push(format!("{method} {route} {status}"));
            }
        }
    }
    assert!(
        routes.len() > 100 && useful > 40,
        "{} routes, {useful} open to the owner",
        routes.len()
    );
    let leaving_a_board_nobody_opened = "DELETE /channels/{channel_id}/whiteboard 200 OK";
    assert_eq!(opened, [leaving_a_board_nobody_opened]);
    assert!(!server.is_member(guild, &bob).await);
    server.cleanup().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_waiting_person_writes_nothing_in_the_server_they_wait_for() {
    let server = spawn_server("ecritures").await;
    let owner = server.register("owner_j64a_ecritures").await;
    let bob = server.register("bob_j64a_ecritures").await;
    let room = server.room(&owner, &[]).await;
    let guild = room.guild;
    let hall = format!("/channels/{}", room.general);
    let here = format!("/guilds/{guild}");
    let said = server
        .post(
            &format!("{hall}/messages"),
            &owner,
            json!({ "content": "bonjour" }),
        )
        .await;
    let said = id_of(&said["id"]);
    let voice = server
        .post(
            &format!("{here}/channels"),
            &owner,
            json!({ "name": "Salle", "kind": "voice" }),
        )
        .await;
    server.review(&owner, guild, json!([])).await;
    let code = server.invite(&owner, guild, json!({})).await;
    server.apply(&bob, &code).await;
    let writes = [
        (
            Method::POST,
            format!("{hall}/messages"),
            json!({ "content": "je suis là" }),
        ),
        (Method::POST, format!("{hall}/typing"), json!({})),
        (
            Method::POST,
            format!("{hall}/ack"),
            json!({ "message_id": said.to_string() }),
        ),
        (
            Method::POST,
            format!("{hall}/messages/{said}/threads"),
            json!({ "name": "un fil" }),
        ),
        (
            Method::PUT,
            format!("{hall}/messages/{said}/reactions/%F0%9F%91%8D"),
            json!({}),
        ),
        (Method::PUT, format!("{hall}/pins/{said}"), json!({})),
        (Method::PATCH, hall.clone(), json!({ "name": "autre-nom" })),
        (
            Method::POST,
            format!("{here}/channels"),
            json!({ "name": "nouveau", "kind": "text" }),
        ),
        (
            Method::POST,
            format!("{here}/roles"),
            json!({ "name": "Nouveau" }),
        ),
        (Method::PATCH, here.clone(), json!({ "name": "Autre nom" })),
        (Method::POST, format!("{here}/invites"), json!({})),
        (
            Method::PATCH,
            format!("{here}/members/@me"),
            json!({ "nick": "Bobby" }),
        ),
        (
            Method::PUT,
            format!("{here}/guide/config"),
            json!({ "enabled": false, "welcome": "", "tasks": [], "resources": [] }),
        ),
        (
            Method::PUT,
            format!("{here}/onboarding"),
            json!({ "enabled": false, "prompts": [], "default_channel_ids": [] }),
        ),
        (
            Method::PUT,
            format!("{here}/vanity"),
            json!({ "slug": "ecritures" }),
        ),
        (
            Method::POST,
            "/voice/join".to_string(),
            json!({ "guild_id": guild.to_string(), "channel_id": voice["id"] }),
        ),
    ];
    for (account, welcome) in [(&bob, false), (&owner, true)] {
        let mut odd = Vec::new();
        for (method, path, body) in &writes {
            let (status, answer) = server
                .call(method.clone(), path, account, Some(body.clone()))
                .await;
            let expected = if welcome {
                status.is_success()
            } else {
                status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND
            };
            if !expected {
                odd.push(format!("{method} {path} {status} {answer}"));
            }
        }
        assert!(odd.is_empty(), "{odd:#?}");
    }
    assert!(!server.is_member(guild, &bob).await);
    server.cleanup().await;
}
