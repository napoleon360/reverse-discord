mod support;

use axum::routing::post;
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use rcord_db::repos::{echo as echo_repo, users};
use rcord_db::Db;
use rcord_proto::ids::{
    ApplicationId, ChannelId, GuildId, InteractionId, Snowflake, SnowflakeGenerator, UserId,
};
use rcord_server::api::interactions::{Claim, Opening, Pending, PendingKind};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j34 echo second wave passphrase";
const TOTP_KEY: &str = "j34 echo v2 administrator totp key 0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const RECAP_ENCRYPTED: u64 = 40069;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(150);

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
    state: AppState,
}

#[derive(Clone)]
struct Account {
    authorization: String,
    id: Snowflake,
}

impl Account {
    fn token(&self) -> &str {
        self.authorization.trim_start_matches("Bearer ")
    }
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j34e-unused");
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

async fn spawn_server(version: &str) -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db.clone(), config);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    state.companion_timeout = Duration::from_secs(5);
    state.server_version = Arc::from(version);
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    rcord_server::system::ensure(&state)
        .await
        .expect("official account");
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
        db,
        state,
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
            .json(&json!({ "username": username, "password": PASSWORD }))
            .send()
            .await
            .expect("register request");
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            authorization: format!("Bearer {}", body["token"].as_str().expect("token")),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn login(&self, username: &str, agent: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/login"))
            .header("User-Agent", agent)
            .json(&json!({ "username": username, "password": PASSWORD }))
            .send()
            .await
            .expect("login request");
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        assert_eq!(status, StatusCode::OK, "login {username}: {body}");
        Account {
            authorization: format!("Bearer {}", body["token"].as_str().expect("token")),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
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
            .request(method, self.url(path))
            .header("Authorization", &account.authorization);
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

    async fn promote(&self, account: &Account) {
        sqlx::query("UPDATE users SET is_instance_admin = 1 WHERE id = ?")
            .bind(account.id.as_u64() as i64)
            .execute(&self.db.pool)
            .await
            .expect("promote");
        support::arm_admin(
            &self.client,
            &format!("{}/api/v1", self.http),
            account.token(),
            PASSWORD,
        )
        .await;
    }

    async fn official_cards(&self, account: &Account, kind: &str, count: usize) -> Vec<Value> {
        let deadline = Instant::now() + FRAME_TIMEOUT;
        loop {
            let cards = self.cards_now(account, kind).await;
            if cards.len() >= count {
                return cards;
            }
            assert!(
                Instant::now() < deadline,
                "only {} {kind} card(s) reached the official conversation",
                cards.len()
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn cards_now(&self, account: &Account, kind: &str) -> Vec<Value> {
        let (status, listed) = self.get("/dms", account).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let Some(channel) = listed
            .as_array()
            .expect("dms")
            .iter()
            .find(|channel| channel["is_system_dm"] == true)
        else {
            return Vec::new();
        };
        let id = channel["id"].as_str().expect("dm id");
        let (status, messages) = self.get(&format!("/dms/{id}/messages"), account).await;
        assert_eq!(status, StatusCode::OK, "{messages}");
        messages
            .as_array()
            .expect("messages")
            .iter()
            .filter(|message| message["system_card"]["kind"] == kind)
            .cloned()
            .collect()
    }

    async fn guild_with(&self, owner: &Account, guests: &[&Account]) -> (String, String) {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Salle J34" }))
            .await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].as_str().expect("guild id").to_string();
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("code").to_string();
        for guest in guests {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{channels}");
        let channel_id = channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].as_str())
            .expect("text channel")
            .to_string();
        (guild_id, channel_id)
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

async fn connect(server: &TestServer, account: &Account) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": account.token() } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    (socket, ready)
}

#[tokio::test]
async fn login_alert_buttons_acknowledge_and_revoke_only_for_their_owner() {
    let server = spawn_server("0.1.0").await;
    let alice = server.register("alice_j34e").await;
    let bob = server.register("bob_j34e").await;
    assert!(server.cards_now(&alice, "login_alert").await.is_empty());
    let (mut watcher, _) = connect(&server, &alice).await;

    let laptop = server.login("alice_j34e", "Portable de test").await;
    let first = server.official_cards(&alice, "login_alert", 1).await;
    let first_id = first[0]["id"].as_str().expect("message id").to_string();
    assert_eq!(first[0]["system_notice_kind"], "security");
    assert_eq!(first[0]["system_card"]["state"], "pending");
    let laptop_session = first[0]["system_card"]["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let (status, sessions) = server.get("/auth/sessions", &laptop).await;
    assert_eq!(status, StatusCode::OK, "{sessions}");
    assert!(
        sessions
            .as_array()
            .expect("sessions")
            .iter()
            .any(|session| session["id"] == laptop_session.as_str() && session["current"] == true),
        "{sessions}"
    );

    for action in ["acknowledge", "revoke-session"] {
        let (status, refused) = server
            .post(
                &format!("/system/notices/{first_id}/{action}"),
                &bob,
                json!({}),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{action}: {refused}");
    }
    let (status, _) = server
        .post("/system/notices/12345/acknowledge", &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, me) = server.get("/users/me", &laptop).await;
    assert_eq!(status, StatusCode::OK, "bob could not revoke: {me}");

    let (status, acknowledged) = server
        .post(
            &format!("/system/notices/{first_id}/acknowledge"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{acknowledged}");
    assert_eq!(acknowledged["card"]["state"], "acknowledged");
    assert_eq!(acknowledged["signed_out"], false);
    let pushed = dispatch_where(&mut watcher, "SYSTEM_CARD_UPDATE", |data| {
        data["message_id"] == first_id.as_str()
    })
    .await;
    assert_eq!(pushed["card"]["state"], "acknowledged");
    let (status, again) = server
        .post(
            &format!("/system/notices/{first_id}/acknowledge"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["card"]["state"], "acknowledged");

    let intruder = server.login("alice_j34e", "Appareil inconnu").await;
    let second = server.official_cards(&alice, "login_alert", 2).await;
    let second_id = second
        .iter()
        .find(|card| card["id"] != first_id.as_str())
        .and_then(|card| card["id"].as_str())
        .expect("second alert")
        .to_string();
    let (status, revoked) = server
        .post(
            &format!("/system/notices/{second_id}/revoke-session"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    assert_eq!(revoked["card"]["state"], "revoked");
    assert_eq!(revoked["signed_out"], false);
    let (status, _) = server.get("/users/me", &intruder).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server.get("/users/me", &laptop).await;
    assert_eq!(status, StatusCode::OK);
    let (status, dead) = server
        .post(
            &format!("/system/notices/{second_id}/revoke-session"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dead}");
    assert_eq!(dead["card"]["state"], "revoked");
    let after = server.cards_now(&alice, "login_alert").await;
    let states: Vec<&str> = after
        .iter()
        .map(|card| card["system_card"]["state"].as_str().unwrap_or_default())
        .collect();
    assert!(
        states.contains(&"acknowledged") && states.contains(&"revoked"),
        "{states:?}"
    );

    let (status, own) = server
        .post(
            &format!("/system/notices/{first_id}/revoke-session"),
            &laptop,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["signed_out"], true);
    let (status, _) = server.get("/users/me", &laptop).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn health_reports_reach_admins_only_and_follow_their_weekly_clock() {
    let server = spawn_server("0.1.0").await;
    let alice = server.register("alice_health").await;
    let bob = server.register("bob_health").await;
    server.promote(&alice).await;
    for (method, path) in [
        (Method::GET, "/admin/health-report"),
        (Method::POST, "/admin/health-report/send"),
    ] {
        let (status, _) = server.call(method, path, &bob, Some(json!({}))).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
    let (status, settings) = server.get("/admin/health-report", &alice).await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["enabled"], false);
    assert_eq!(settings["interval_days"], 7);
    let (status, refused) = server
        .patch(
            "/admin/health-report",
            &alice,
            json!({ "interval_days": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    echo_repo::add_server_errors(&server.db.pool, 2)
        .await
        .expect("recorded errors");
    let (status, sent) = server
        .post("/admin/health-report/send", &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    assert_eq!(sent["recipients"], 1);
    let report = &sent["report"];
    assert_eq!(report["window_days"], 7);
    assert!(
        report["new_accounts"]
            .as_i64()
            .is_some_and(|count| count >= 2),
        "{report}"
    );
    assert!(
        report["active_sessions"]
            .as_i64()
            .is_some_and(|count| count >= 2),
        "{report}"
    );
    assert!(
        report["server_errors"]
            .as_u64()
            .is_some_and(|count| count >= 2),
        "{report}"
    );
    assert!(
        report["disk_total_bytes"]
            .as_u64()
            .is_some_and(|total| total > 0),
        "{report}"
    );
    assert!(report["disk_free_bytes"].as_u64().is_some(), "{report}");
    let cards = server.official_cards(&alice, "health_report", 1).await;
    assert_eq!(cards[0]["system_notice_kind"], "announcement");
    assert!(cards[0]["content"]
        .as_str()
        .is_some_and(|text| text.contains("Rapport de santé")));
    assert!(server.cards_now(&bob, "health_report").await.is_empty());

    let (status, enabled) = server
        .patch("/admin/health-report", &alice, json!({ "enabled": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{enabled}");
    assert_eq!(enabled["enabled"], true);
    assert!(enabled["last_sent_at"].as_i64().is_some());
    assert!(rcord_server::health::run_if_due(&server.state)
        .await
        .expect("not due")
        .is_none());
    let week_ago = AppState::now_secs() as i64 - 8 * 86_400;
    echo_repo::mark_health_report_sent(&server.db.pool, week_ago)
        .await
        .expect("backdate");
    let weekly = rcord_server::health::run_if_due(&server.state)
        .await
        .expect("weekly")
        .expect("due report");
    assert_eq!(weekly.recipients, 1);
    assert_eq!(weekly.report.since, Some(week_ago));
    assert!(rcord_server::health::run_if_due(&server.state)
        .await
        .expect("again")
        .is_none());
    assert_eq!(
        server
            .official_cards(&alice, "health_report", 2)
            .await
            .len(),
        2
    );
}

async fn cli(config: &Config, args: &[&str]) -> anyhow::Result<String> {
    use clap::Parser;
    let mut full = vec!["rcord-cli"];
    full.extend_from_slice(args);
    let parsed = rcord_cli::Cli::try_parse_from(full)?;
    let mut out = Vec::new();
    rcord_cli::execute(parsed, Some(config.clone()), &mut out).await?;
    Ok(String::from_utf8(out)?)
}

#[tokio::test]
async fn the_cli_sends_the_health_report_from_the_database() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let root = std::env::temp_dir().join(format!("rcord-j34e-cli-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&root).expect("scratch");
    let mut config = test_config();
    config.database_url = format!(
        "sqlite://{}?mode=rwc",
        root.join("rcord.db").to_string_lossy().replace('\\', "/")
    );
    config.data_dir = root.clone();
    config.attachment_dir = root.join("attachments");
    let db = Db::connect(&config.database_url)
        .await
        .expect("file database");
    let mut ids = SnowflakeGenerator::new(13);
    let admin = ids.generate();
    let member = ids.generate();
    users::insert(&db.pool, admin, "admin_j34e", "!")
        .await
        .expect("admin");
    users::insert(&db.pool, member, "membre_j34e", "!")
        .await
        .expect("member");
    sqlx::query("UPDATE users SET is_instance_admin = 1 WHERE id = ?")
        .bind(admin.as_u64() as i64)
        .execute(&db.pool)
        .await
        .expect("promote");
    let printed = cli(&config, &["admin", "health-report"])
        .await
        .expect("health report");
    let sent: Value = serde_json::from_str(printed.trim()).expect("report json");
    assert_eq!(sent["recipients"], 1, "{sent}");
    assert!(sent["report"]["database_bytes"]
        .as_u64()
        .is_some_and(|bytes| bytes > 0));
    let stored: Vec<(i64, String)> = sqlx::query_as(
        "SELECT c.user_id, m.system_notice_kind FROM system_notice_cards c
         JOIN dm_messages m ON m.id = c.message_id WHERE c.kind = 'health_report'",
    )
    .fetch_all(&db.pool)
    .await
    .expect("cards");
    assert_eq!(
        stored,
        [(admin.as_u64() as i64, "announcement".to_string())]
    );
    assert!(echo_repo::health_report_settings(&db.pool)
        .await
        .expect("settings")
        .last_sent_at
        .is_some());
    db.pool.close().await;
    for _ in 0..50 {
        if std::fs::remove_dir_all(&root).is_ok() || !root.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn the_changelog_card_is_delivered_once_per_upgrade() {
    let server = spawn_server("0.2.0").await;
    let carol = server.register("carol_j34e").await;
    let (socket, _) = connect(&server, &carol).await;
    drop(socket);
    let deadline = Instant::now() + FRAME_TIMEOUT;
    while echo_repo::last_seen_server_version(&server.db.pool, carol.id)
        .await
        .expect("version")
        .is_none()
    {
        assert!(Instant::now() < deadline, "first version never recorded");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(server.cards_now(&carol, "changelog").await.is_empty());

    sqlx::query(
        "UPDATE user_ui_preferences SET last_seen_server_version = '0.0.9' WHERE user_id = ?",
    )
    .bind(carol.id.as_u64() as i64)
    .execute(&server.db.pool)
    .await
    .expect("older version");
    let (mut socket, _) = connect(&server, &carol).await;
    let created = dispatch_where(&mut socket, "DM_MESSAGE_CREATE", |data| {
        data["message"]["system_card"]["kind"] == "changelog"
    })
    .await;
    assert_eq!(created["message"]["system_card"]["version"], "0.2.0");
    assert_eq!(
        created["message"]["system_card"]["previous_version"],
        "0.0.9"
    );
    assert!(created["message"]["content"]
        .as_str()
        .is_some_and(|text| text.contains("v0.2.0")));
    drop(socket);
    for _ in 0..2 {
        let (socket, _) = connect(&server, &carol).await;
        drop(socket);
    }
    assert!(
        !rcord_server::echo::check_changelog(&server.state, carol.id)
            .await
            .expect("check")
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(server.official_cards(&carol, "changelog", 1).await.len(), 1);
    assert_eq!(
        echo_repo::last_seen_server_version(&server.db.pool, carol.id)
            .await
            .expect("version")
            .as_deref(),
        Some("0.2.0")
    );
    let (status, changelog) = server.get("/system/changelog?since=0.0.9", &carol).await;
    assert_eq!(status, StatusCode::OK, "{changelog}");
    assert_eq!(changelog["current_version"], "0.2.0");
    assert!(changelog["entries"]
        .as_array()
        .is_some_and(|entries| entries.iter().any(|entry| entry["version"] == "0.1.0")));
    let (status, none) = server.get("/system/changelog?since=0.2.0", &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(none["entries"], json!([]));

    sqlx::query("UPDATE user_ui_preferences SET last_seen_server_version = '0.1.0', receive_system_announcements = 0 WHERE user_id = ?")
        .bind(carol.id.as_u64() as i64)
        .execute(&server.db.pool)
        .await
        .expect("opt out");
    assert!(
        !rcord_server::echo::check_changelog(&server.state, carol.id)
            .await
            .expect("opted out")
    );
    assert_eq!(server.cards_now(&carol, "changelog").await.len(), 1);
}

#[tokio::test]
async fn stats_sum_the_last_week_and_are_cached_for_a_minute() {
    let server = spawn_server("0.1.0").await;
    let alice = server.register("alice_stats").await;
    let bob = server.register("bob_stats").await;
    let carol = server.register("carol_stats").await;
    let (guild_id, channel_id) = server.guild_with(&alice, &[&bob, &carol]).await;
    let (status, quiet) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "calme", "kind": "text" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{quiet}");
    let quiet_id = quiet["id"].as_str().expect("quiet id").to_string();
    for index in 0..3 {
        let (status, _) = server
            .post(
                &format!("/channels/{channel_id}/messages"),
                &alice,
                json!({ "content": format!("message {index}") }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _) = server
        .post(
            &format!("/channels/{quiet_id}/messages"),
            &alice,
            json!({ "content": "seul" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &bob,
            json!({ "content": "bob parle" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let today = rcord_proto::echo::stats_day(AppState::now_secs() as i64);
    let alice_id = UserId::from_u64(alice.id.as_u64());
    echo_repo::add_voice_seconds(
        &server.db.pool,
        &[
            (alice_id, today, 600),
            (alice_id, today - 1, 300),
            (alice_id, today - 9, 7_200),
        ],
    )
    .await
    .expect("voice time");

    let (status, stats) = server.get("/users/@me/stats", &alice).await;
    assert_eq!(status, StatusCode::OK, "{stats}");
    assert_eq!(stats["window_days"], 7);
    assert_eq!(stats["messages_sent"], 4);
    assert_eq!(stats["voice_secs"], 900);
    let top = stats["top_channels"].as_array().expect("top channels");
    assert_eq!(top.len(), 2, "{stats}");
    assert_eq!(top[0]["channel_id"], channel_id.as_str());
    assert_eq!(top[0]["messages"], 3);
    assert_eq!(top[0]["guild_name"], "Salle J34");
    assert_eq!(top[1]["channel_id"], quiet_id.as_str());

    let (status, _) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &alice,
            json!({ "content": "encore" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, cached) = server.get("/users/@me/stats", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cached["messages_sent"], 4, "served from the 60 s cache");
    assert_eq!(cached["generated_at"], stats["generated_at"]);
    let fresh = rcord_server::echo::user_stats(&server.state, alice_id)
        .await
        .expect("stats");
    assert_eq!(fresh.messages_sent, 4);

    let (status, bob_stats) = server.get("/users/@me/stats", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bob_stats["messages_sent"], 1);
    assert_eq!(bob_stats["voice_secs"], 0);

    let (status, lounge) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "salon vocal", "kind": "voice" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{lounge}");
    let (status, joined) = server
        .post(
            "/voice/join",
            &carol,
            json!({ "guild_id": guild_id, "channel_id": lounge["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let carol_id = UserId::from_u64(carol.id.as_u64());
    assert!(server
        .state
        .voice
        .participants()
        .iter()
        .any(|(user_id, _)| *user_id == carol_id));
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    let counted = rcord_server::echo::sample_voice(&server.state, Duration::from_secs(60))
        .await
        .expect("voice sample");
    assert_eq!(counted, 1);
    let (status, carol_stats) = server.get("/users/@me/stats", &carol).await;
    assert_eq!(status, StatusCode::OK);
    let voiced = carol_stats["voice_secs"].as_i64().expect("voice secs");
    assert!((1..=60).contains(&voiced), "{carol_stats}");
    let (status, _) = server.post("/voice/leave", &carol, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        rcord_server::echo::sample_voice(&server.state, Duration::from_secs(60))
            .await
            .expect("empty sample"),
        0
    );
}

#[tokio::test]
async fn afk_answers_mentioners_and_clears_on_the_next_message() {
    let server = spawn_server("0.1.0").await;
    let alice = server.register("alice_afk").await;
    let bob = server.register("bob_afk").await;
    let (_, channel_id) = server.guild_with(&alice, &[&bob]).await;
    let (status, refused) = server
        .put(
            "/users/@me/afk",
            &alice,
            json!({ "reason": "x".repeat(121) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, afk) = server
        .put(
            "/users/@me/afk",
            &alice,
            json!({ "reason": "  Pause\ncafé  " }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{afk}");
    assert_eq!(afk["reason"], "Pause café");
    let since = afk["since"].as_i64().expect("since");
    let alice_id = UserId::from_u64(alice.id.as_u64());
    assert_eq!(
        users::presence_status(&server.db.pool, alice_id)
            .await
            .expect("presence")
            .as_str(),
        "idle"
    );
    let (status, shown) = server.get("/users/@me/afk", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["since"], since);

    let (mut bob_socket, _) = connect(&server, &bob).await;
    let (status, posted) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &bob,
            json!({ "content": format!("Tu es là <@{}> ?", alice.id) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let notice = dispatch_where(&mut bob_socket, "AFK_NOTICE", |_| true).await;
    assert_eq!(notice["channel_id"], channel_id.as_str());
    assert_eq!(notice["message_id"], posted["id"]);
    assert_eq!(notice["users"][0]["user_id"], alice.id.to_string());
    assert_eq!(notice["users"][0]["reason"], "Pause café");
    assert_eq!(notice["users"][0]["since"], since);

    let (status, _) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &alice,
            json!({ "content": "Me revoilà" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let deadline = Instant::now() + FRAME_TIMEOUT;
    loop {
        let (status, current) = server.get("/users/@me/afk", &alice).await;
        assert_eq!(status, StatusCode::OK);
        let presence = users::presence_status(&server.db.pool, alice_id)
            .await
            .expect("presence");
        if current.is_null() && presence.as_str() == "online" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "afk never cleared or status never restored: {current} {}",
            presence.as_str()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (status, _) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &bob,
            json!({ "content": format!("Re <@{}>", alice.id) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let quiet = tokio::time::timeout(
        Duration::from_millis(400),
        dispatch_where(&mut bob_socket, "AFK_NOTICE", |_| true),
    )
    .await;
    assert!(quiet.is_err(), "no notice once alice is back");
    let (status, _) = server.delete("/users/@me/afk", &alice).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

async fn closed(socket: &mut Socket) {
    loop {
        match tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("gateway closed before timeout")
        {
            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
            Some(Ok(_)) => {}
        }
    }
}

#[tokio::test]
async fn deleting_an_account_clears_what_the_server_keeps_in_memory_for_it() {
    let server = spawn_server("0.1.0").await;
    let alice = server.register("alice_gone").await;
    let bob = server.register("bob_owner").await;
    let alice_id = UserId::from_u64(alice.id.as_u64());
    let bob_id = UserId::from_u64(bob.id.as_u64());
    let (guild_id, channel_id) = server.guild_with(&bob, &[&alice]).await;
    let farewell = json!({ "password": PASSWORD });

    let (status, afk) = server
        .put("/users/@me/afk", &bob, json!({ "reason": "Réunion" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{afk}");
    let (status, refused) = server
        .call(Method::DELETE, "/users/@me", &bob, Some(farewell.clone()))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert!(
        server.state.afk.contains(bob_id),
        "a refused deletion keeps the afk status"
    );

    let (mut socket, _) = connect(&server, &alice).await;
    let (status, afk) = server
        .put("/users/@me/afk", &alice, json!({ "reason": "Partie" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{afk}");
    let (status, stats) = server.get("/users/@me/stats", &alice).await;
    assert_eq!(status, StatusCode::OK, "{stats}");
    let (status, shared) = server
        .put(
            "/users/@me/status",
            &alice,
            json!({
                "activities": [{ "kind": "playing", "name": "Hades" }],
                "activities_in_guilds": true
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{shared}");
    let interaction = InteractionId::from_u64(alice.id.as_u64());
    assert_eq!(
        server.state.interactions.open(
            interaction,
            Pending {
                token: "jeton".into(),
                application_id: ApplicationId::from_u64(1),
                bot_user_id: bob_id,
                guild_id: Some(GuildId::from_u64(guild_id.parse().expect("guild id"))),
                channel_id: ChannelId::from_u64(channel_id.parse().expect("channel id")),
                user_id: alice_id,
                name: "ping".into(),
                message_id: None,
                kind: PendingKind::Command,
                opened: Instant::now(),
                deadline: Duration::from_secs(5),
                answered: false,
                original: None,
                followups: Vec::new(),
                reserved: 0,
            },
        ),
        Opening::Opened
    );
    let cache = Duration::from_secs(60);
    assert!(server.state.afk.contains(alice_id));
    assert!(server.state.stats.get(alice_id, cache).is_some());

    let (status, deleted) = server
        .call(Method::DELETE, "/users/@me", &alice, Some(farewell))
        .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    closed(&mut socket).await;
    let deadline = Instant::now() + Duration::from_secs(1);
    while Instant::now() < deadline {
        let (recorded,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM user_activity_history WHERE user_id = ?")
                .bind(alice.id.as_u64() as i64)
                .fetch_one(&server.db.pool)
                .await
                .expect("activity history");
        assert_eq!(recorded, 0, "a deleted account keeps no activity history");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!server.state.afk.contains(alice_id));
    assert!(server.state.stats.get(alice_id, cache).is_none());
    assert_eq!(
        server
            .state
            .interactions
            .peek(interaction, "jeton", Instant::now())
            .err(),
        Some(Claim::Unknown)
    );
    assert!(server.state.afk.contains(bob_id));
}

#[derive(Clone, Default)]
struct Engine {
    seen: Arc<StdMutex<Vec<Value>>>,
}

async fn spawn_engine() -> (String, Engine) {
    let engine = Engine::default();
    let recorder = engine.clone();
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |Json(body): Json<Value>| {
            let recorder = recorder.clone();
            async move {
                recorder.seen.lock().expect("seen").push(body);
                Json(json!({ "choices": [{ "message": { "content": "- Bob a dit bonjour\n- Alice prépare la sortie" } }] }))
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("engine port");
    let addr = listener.local_addr().expect("engine address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), engine)
}

#[tokio::test]
async fn recap_is_hidden_without_local_ai_and_never_reads_secret_conversations() {
    let server = spawn_server("0.1.0").await;
    let alice = server.register("alice_recap").await;
    let bob = server.register("bob_recap").await;
    let carol = server.register("carol_recap").await;
    let (_, channel_id) = server.guild_with(&alice, &[&bob]).await;
    for (account, text) in [
        (&bob, "Bonjour à tous"),
        (&alice, "On prépare la sortie de samedi"),
    ] {
        let (status, _) = server
            .post(
                &format!("/channels/{channel_id}/messages"),
                account,
                json!({ "content": text }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _) = server
        .post(
            "/companion/recap",
            &bob,
            json!({ "channel_id": channel_id, "count": 20 }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    server.promote(&alice).await;
    let (base, engine) = spawn_engine().await;
    let (status, saved) = server
        .patch(
            "/admin/companion-ai",
            &alice,
            json!({ "enabled": true, "endpoint": base, "model": "llama3.2" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");

    let (status, refused) = server
        .post(
            "/companion/recap",
            &bob,
            json!({ "channel_id": channel_id, "count": 30 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, _) = server
        .post(
            "/companion/recap",
            &carol,
            json!({ "channel_id": channel_id, "count": 20 }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "carol is not a member");

    let (status, summary) = server
        .post(
            "/companion/recap",
            &bob,
            json!({ "channel_id": channel_id, "count": 50 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    assert_eq!(summary["local"], true);
    assert_eq!(summary["model"], "llama3.2");
    assert_eq!(summary["message_count"], 2);
    assert!(summary["summary"]
        .as_str()
        .is_some_and(|text| text.contains("Bob a dit bonjour")));
    let transcript = {
        let seen = engine.seen.lock().expect("seen");
        assert_eq!(seen.len(), 1);
        seen[0]["messages"][1]["content"]
            .as_str()
            .expect("transcript")
            .to_string()
    };
    assert!(
        transcript.contains("bob_recap : Bonjour à tous"),
        "{transcript}"
    );
    assert!(transcript.contains("alice_recap : On prépare la sortie de samedi"));

    let (status, dm) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = dm["id"].as_str().expect("dm id").to_string();
    sqlx::query("UPDATE dm_channels SET is_encrypted = 1 WHERE id = ?")
        .bind(dm["id"].snowflake().expect("dm").as_u64() as i64)
        .execute(&server.db.pool)
        .await
        .expect("secret");
    let (status, secret) = server
        .post("/companion/recap", &alice, json!({ "dm_id": dm_id }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{secret}");
    assert_eq!(secret["code"].as_u64(), Some(RECAP_ENCRYPTED));
    let (status, _) = server
        .post("/companion/recap", &carol, json!({ "dm_id": dm_id }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, ambiguous) = server
        .post(
            "/companion/recap",
            &alice,
            json!({ "dm_id": dm_id, "channel_id": channel_id }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{ambiguous}");
    assert_eq!(engine.seen.lock().expect("seen").len(), 1);

    let (status, _) = server
        .patch("/admin/companion-ai", &alice, json!({ "enabled": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .post("/companion/recap", &alice, json!({ "dm_id": dm_id }))
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "404 before the secrecy check"
    );
}
