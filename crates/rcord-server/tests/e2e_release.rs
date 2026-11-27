mod support;

use clap::Parser;
use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_PRESENCE: u64 = 3;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "correct horse battery";
const TOTP_KEY: &str = "j34 release administrator totp sealing key 0123456789abcdef";
const LONG_AGO: &str = "2019-03-01 10:00:00";

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

static NEXT_WORKER: AtomicU8 = AtomicU8::new(190);

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    database_url: String,
    state: AppState,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn config_in(root: &std::path::Path, database_url: &str) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: database_url.into(),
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

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-release-{label}-{}-{stamp}",
        std::process::id()
    ))
}

async fn remove_tree(path: &std::path::Path) {
    for _ in 0..50 {
        if std::fs::remove_dir_all(path).is_ok() || !path.exists() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn cleanup(servers: &[&TestServer]) {
    for server in servers {
        server.state.db.pool.close().await;
    }
    if let Some(server) = servers.first() {
        remove_tree(&server.files).await;
    }
}

fn file_url(path: &std::path::Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

async fn serve(files: PathBuf, database_url: String) -> TestServer {
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    let config = config_in(&files, &database_url);
    let db = Db::connect(&config.database_url).await.expect("database");
    let mut state = AppState::new(db, config);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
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
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        files,
        database_url,
        state,
    }
}

async fn spawn_server(label: &str) -> TestServer {
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let database_url = file_url(&files.join("rcord.db"));
    serve(files, database_url).await
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn send(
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
        self.send(Method::GET, path, Some(&account.token), None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.send(Method::POST, path, Some(&account.token), Some(body))
            .await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.send(Method::PATCH, path, Some(&account.token), Some(body))
            .await
    }

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.send(Method::PUT, path, Some(&account.token), Some(body))
            .await
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .send(
                Method::POST,
                "/auth/register",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn promote(&self, username: &str, account: &Account) {
        let promoted =
            rcord_db::repos::instance::set_admin_by_username(&self.state.db.pool, username, true)
                .await
                .expect("promotion");
        assert!(promoted.is_some(), "{username} promoted");
        support::arm_admin(
            &self.client,
            &format!("{}/api/v1", self.http),
            &account.token,
            PASSWORD,
        )
        .await;
    }

    async fn guild_with(&self, owner: &Account, name: &str, members: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "guild: {guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "invite: {invite}");
        let code = invite["code"].as_str().expect("invite code");
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "join: {joined}");
        }
        guild_id
    }

    async fn text_channel(&self, account: &Account, guild_id: Snowflake) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "channels: {channels}");
        channels
            .as_array()
            .expect("channel list")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].snowflake())
            .expect("text channel")
    }

    async fn said(&self, author: &Account, channel_id: Snowflake, content: &str) -> Snowflake {
        let (status, message) = self
            .post(
                &format!("/channels/{channel_id}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "message: {message}");
        message["id"].snowflake().expect("message id")
    }

    async fn history(&self, account: &Account, channel_id: Snowflake) -> Vec<Snowflake> {
        let (status, listed) = self
            .get(
                &format!("/channels/{channel_id}/messages?limit=50"),
                account,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "history: {listed}");
        let mut ids: Vec<Snowflake> = listed
            .as_array()
            .expect("message list")
            .iter()
            .filter_map(|message| message["id"].snowflake())
            .collect();
        ids.sort();
        ids
    }

    async fn count(&self, sql: &str) -> i64 {
        let (value,) = sqlx::query_as::<_, (i64,)>(sql)
            .fetch_one(&self.state.db.pool)
            .await
            .expect(sql);
        value
    }

    async fn cli(&self, args: &[&str]) -> String {
        let mut full = vec!["rcord-cli", "--url", self.http.as_str()];
        full.extend_from_slice(args);
        let parsed = rcord_cli::Cli::try_parse_from(full).expect("cli arguments");
        let mut out = Vec::new();
        rcord_cli::execute(
            parsed,
            Some(config_in(&self.files, &self.database_url)),
            &mut out,
        )
        .await
        .expect("cli command");
        String::from_utf8(out).expect("cli output")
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

async fn presence_update(socket: &mut Socket, user: Snowflake) -> Value {
    loop {
        let update = next_dispatch(socket, "PRESENCE_UPDATE").await;
        if update["user_id"].snowflake() == Some(user) {
            return update;
        }
    }
}

async fn quiet(socket: &mut Socket, user: Snowflake) {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        match tokio::time::timeout_at(deadline, socket.next()).await {
            Err(_) => return,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                let about_user = frame["op"] == OP_DISPATCH
                    && frame["t"] == "PRESENCE_UPDATE"
                    && frame["d"]["user_id"].snowflake() == Some(user);
                assert!(!about_user, "unexpected presence update: {frame}");
            }
            Ok(Some(Ok(_))) => {}
            Ok(other) => panic!("gateway closed while waiting: {other:?}"),
        }
    }
}

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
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
    let ready = next_dispatch(&mut socket, "READY").await;
    (socket, ready)
}

async fn set_status(socket: &mut Socket, status: &str) {
    let frame = json!({ "op": OP_PRESENCE, "d": { "status": status } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("presence update");
}

fn presence_of(ready: &Value, user: Snowflake) -> Option<String> {
    ready["presences"]
        .as_array()
        .expect("presences")
        .iter()
        .find(|entry| entry["user_id"].snowflake() == Some(user))
        .and_then(|entry| entry["status"].as_str())
        .map(str::to_string)
}

async fn stored_status(server: &TestServer, user: Snowflake) -> String {
    let (status,) =
        sqlx::query_as::<_, (String,)>("SELECT presence_status FROM users WHERE id = ?")
            .bind(user.as_u64() as i64)
            .fetch_one(&server.state.db.pool)
            .await
            .expect("stored status");
    status
}

#[tokio::test]
async fn the_chosen_presence_status_survives_disconnections_and_a_restart() {
    let server = spawn_server("presence").await;
    let alice = server.register("alice_presence").await;
    let bob = server.register("bob_presence").await;
    server.guild_with(&alice, "Présence", &[&bob]).await;

    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut alice_ws, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["user"]["status"], "online");
    let online = presence_update(&mut bob_ws, alice.id).await;
    assert_eq!(online["user_id"].snowflake(), Some(alice.id));
    assert_eq!(online["status"], "online");
    assert_eq!(stored_status(&server, alice.id).await, "online");

    set_status(&mut alice_ws, "dnd").await;
    let dnd = presence_update(&mut bob_ws, alice.id).await;
    assert_eq!(dnd["status"], "dnd");
    assert_eq!(stored_status(&server, alice.id).await, "dnd");
    assert_eq!(stored_status(&server, bob.id).await, "online");

    drop(alice_ws);
    let gone = presence_update(&mut bob_ws, alice.id).await;
    assert_eq!(gone["status"], "offline");
    assert_eq!(stored_status(&server, alice.id).await, "dnd");

    let (mut alice_ws, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["user"]["status"], "dnd");
    let back = presence_update(&mut bob_ws, alice.id).await;
    assert_eq!(back["status"], "dnd");

    set_status(&mut alice_ws, "offline").await;
    let hidden = presence_update(&mut bob_ws, alice.id).await;
    assert_eq!(hidden["status"], "offline");
    assert_eq!(stored_status(&server, alice.id).await, "offline");
    drop(alice_ws);
    quiet(&mut bob_ws, alice.id).await;
    drop(bob_ws);
    tokio::time::sleep(Duration::from_millis(200)).await;

    let restarted = serve(server.files.clone(), server.database_url.clone()).await;
    let (mut bob_ws, _) = connect_as(&restarted, &bob).await;
    let (mut alice_ws, ready) = connect_as(&restarted, &alice).await;
    assert_eq!(ready["user"]["status"], "offline");
    quiet(&mut bob_ws, alice.id).await;
    let (bob_second, bob_ready) = connect_as(&restarted, &bob).await;
    assert_eq!(presence_of(&bob_ready, alice.id), None);
    drop(bob_second);

    set_status(&mut alice_ws, "idle").await;
    let idle = presence_update(&mut bob_ws, alice.id).await;
    assert_eq!(idle["status"], "idle");
    drop(alice_ws);
    let gone = presence_update(&mut bob_ws, alice.id).await;
    assert_eq!(gone["status"], "offline");

    let again = serve(server.files.clone(), server.database_url.clone()).await;
    let (_alice_ws, ready) = connect_as(&again, &alice).await;
    assert_eq!(ready["user"]["status"], "idle");
    let (_bob_third, bob_ready) = connect_as(&again, &bob).await;
    assert_eq!(presence_of(&bob_ready, alice.id).as_deref(), Some("idle"));

    let (status, exported) = again.get("/users/@me/export", &alice).await;
    assert_eq!(status, StatusCode::OK, "export: {exported}");
    assert_eq!(exported["account"]["presence_status"], "idle");
    cleanup(&[&server, &restarted, &again]).await;
}

fn aged_file(server: &TestServer, name: &str) -> PathBuf {
    let path = server.files.join("attachments").join(name);
    std::fs::write(&path, b"contenu").expect("stored file");
    let file = std::fs::File::options()
        .write(true)
        .open(&path)
        .expect("stored file handle");
    file.set_modified(SystemTime::now() - Duration::from_secs(3 * 3_600))
        .expect("file date");
    path
}

#[tokio::test]
async fn retention_purges_only_what_the_instance_settings_cover() {
    let server = spawn_server("retention").await;
    let admin = server.register("gerante_retention").await;
    let member = server.register("membre_retention").await;
    server.promote("gerante_retention", &admin).await;
    let guild_id = server.guild_with(&admin, "Archives", &[&member]).await;
    let channel_id = server.text_channel(&admin, guild_id).await;

    let old_plain = server
        .said(&member, channel_id, "ancien souvenir zircon")
        .await;
    let old_with_file = server.said(&admin, channel_id, "ancien plan zircon").await;
    let recent = server
        .said(&admin, channel_id, "message récent zircon")
        .await;
    let recent_old_file = server
        .said(&member, channel_id, "récent avec vieux fichier")
        .await;
    let aged = format!(
        "UPDATE messages SET created_at = '{LONG_AGO}' WHERE id IN ({}, {})",
        old_plain.as_u64(),
        old_with_file.as_u64()
    );
    sqlx::raw_sql(&aged)
        .execute(&server.state.db.pool)
        .await
        .expect("aged messages");
    let old_file = aged_file(&server, "stored-old");
    let other_old_file = aged_file(&server, "stored-other-old");
    let recent_file = aged_file(&server, "stored-recent");
    let rows = format!(
        "INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes, created_at)
             VALUES (9001, {old}, {admin}, 'plan.png', 'stored-old', 7, '{LONG_AGO}');
         INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes, created_at)
             VALUES (9002, {mixed}, {member}, 'vieux.png', 'stored-other-old', 7, '{LONG_AGO}');
         INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes)
             VALUES (9003, {recent}, {admin}, 'neuf.png', 'stored-recent', 7);
         INSERT INTO audit_logs (id, guild_id, actor_id, action_type, created_at)
             VALUES (9101, {guild}, {admin}, 'guild_update', 1551434400);
         INSERT INTO audit_logs (id, guild_id, actor_id, action_type)
             VALUES (9102, {guild}, {admin}, 'guild_update');",
        old = old_with_file.as_u64(),
        mixed = recent_old_file.as_u64(),
        recent = recent.as_u64(),
        admin = admin.id.as_u64(),
        member = member.id.as_u64(),
        guild = guild_id.as_u64(),
    );
    sqlx::raw_sql(&rows)
        .execute(&server.state.db.pool)
        .await
        .expect("attachments and audit entries");

    let (status, defaults) = server.get("/admin/settings", &admin).await;
    assert_eq!(status, StatusCode::OK, "settings: {defaults}");
    for key in [
        "message_retention_days",
        "attachment_retention_days",
        "audit_log_retention_days",
    ] {
        assert_eq!(defaults[key], Value::Null, "{key} defaults to unlimited");
    }
    let (status, report) = server.post("/admin/purge", &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "purge: {report}");
    assert_eq!(report["expired_messages"], 0);
    assert_eq!(report["expired_attachments"], 0);
    assert_eq!(report["expired_audit_entries"], 0);
    assert_eq!(report["stray_files"], 0);
    assert_eq!(
        server.history(&admin, channel_id).await,
        [old_plain, old_with_file, recent, recent_old_file]
    );
    assert_eq!(server.count("SELECT COUNT(*) FROM attachments").await, 3);
    assert_eq!(
        server
            .count(&format!(
                "SELECT storage_used_bytes FROM users WHERE id = {}",
                admin.id.as_u64()
            ))
            .await,
        14
    );
    assert_eq!(
        server
            .count("SELECT COUNT(*) FROM audit_logs WHERE id IN (9101, 9102)")
            .await,
        2
    );
    assert!(old_file.exists() && other_old_file.exists() && recent_file.exists());

    for refused in [
        json!({ "message_retention_days": 0 }),
        json!({ "attachment_retention_days": -1 }),
        json!({ "audit_log_retention_days": 3_651 }),
    ] {
        let (status, body) = server
            .patch("/admin/settings", &admin, refused.clone())
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}: {body}");
    }
    let (status, _) = server
        .patch(
            "/admin/settings",
            &member,
            json!({ "message_retention_days": 30 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, saved) = server
        .patch(
            "/admin/settings",
            &admin,
            json!({ "attachment_retention_days": 30 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "settings: {saved}");
    assert_eq!(saved["attachment_retention_days"], 30);
    assert_eq!(saved["message_retention_days"], Value::Null);
    let (status, report) = server.post("/admin/purge", &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "purge: {report}");
    assert_eq!(report["expired_attachments"], 2);
    assert_eq!(report["expired_messages"], 0);
    assert_eq!(report["stray_files"], 2);
    assert_eq!(
        server
            .count(&format!(
                "SELECT storage_used_bytes FROM users WHERE id = {}",
                admin.id.as_u64()
            ))
            .await,
        7
    );
    assert_eq!(
        server
            .count(&format!(
                "SELECT storage_used_bytes FROM users WHERE id = {}",
                member.id.as_u64()
            ))
            .await,
        0
    );
    assert!(!old_file.exists() && !other_old_file.exists());
    assert!(recent_file.exists());
    assert_eq!(
        server.history(&admin, channel_id).await,
        [old_plain, old_with_file, recent, recent_old_file]
    );

    let (status, saved) = server
        .patch(
            "/admin/settings",
            &admin,
            json!({ "message_retention_days": 30, "audit_log_retention_days": 30 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "settings: {saved}");
    assert_eq!(saved["message_retention_days"], 30);
    assert_eq!(saved["audit_log_retention_days"], 30);
    assert_eq!(saved["attachment_retention_days"], 30);
    let (status, found) = server
        .get(&format!("/guilds/{guild_id}/search?q=zircon"), &admin)
        .await;
    assert_eq!(status, StatusCode::OK, "search: {found}");
    assert_eq!(found["total"], 3);
    let (status, report) = server.post("/admin/purge", &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "purge: {report}");
    assert_eq!(report["expired_messages"], 2);
    assert_eq!(report["expired_audit_entries"], 1);
    assert_eq!(report["expired_attachments"], 0);
    assert_eq!(
        server.history(&member, channel_id).await,
        [recent, recent_old_file]
    );
    let (status, found) = server
        .get(&format!("/guilds/{guild_id}/search?q=zircon"), &admin)
        .await;
    assert_eq!(status, StatusCode::OK, "search: {found}");
    assert_eq!(found["total"], 1);
    assert_eq!(found["hits"][0]["message"]["id"].snowflake(), Some(recent));
    assert_eq!(
        server
            .count("SELECT COUNT(*) FROM audit_logs WHERE id = 9101")
            .await,
        0
    );
    assert_eq!(
        server
            .count("SELECT COUNT(*) FROM audit_logs WHERE id = 9102")
            .await,
        1
    );
    assert_eq!(server.count("SELECT COUNT(*) FROM attachments").await, 1);
    assert!(recent_file.exists());

    let (status, cleared) = server
        .patch(
            "/admin/settings",
            &admin,
            json!({ "message_retention_days": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "settings: {cleared}");
    assert_eq!(cleared["message_retention_days"], Value::Null);
    assert_eq!(cleared["audit_log_retention_days"], 30);

    let by_cli: Value = serde_json::from_str(
        server
            .cli(&[
                "admin",
                "settings",
                "--message-retention-days",
                "90",
                "--audit-retention-days",
                "none",
            ])
            .await
            .trim(),
    )
    .expect("cli settings json");
    assert_eq!(by_cli["message_retention_days"], 90);
    assert_eq!(by_cli["audit_log_retention_days"], Value::Null);
    assert_eq!(by_cli["attachment_retention_days"], 30);
    let (_, relisted) = server.get("/admin/settings", &admin).await;
    assert_eq!(relisted["message_retention_days"], 90);
    cleanup(&[&server]).await;
}

#[tokio::test]
async fn the_privacy_notice_is_public_and_edited_by_instance_admins_only() {
    let server = spawn_server("privacy").await;
    let admin = server.register("gerante_privacy").await;
    let member = server.register("membre_privacy").await;
    server.promote("gerante_privacy", &admin).await;

    let (status, empty) = server
        .send(Method::GET, "/instance/privacy", None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "public notice: {empty}");
    assert_eq!(empty["policy"], "");
    assert_eq!(empty["updated_at"], Value::Null);
    assert_eq!(empty["message_retention_days"], Value::Null);
    assert_eq!(empty["attachment_retention_days"], Value::Null);
    assert_eq!(empty["audit_log_retention_days"], Value::Null);
    assert_eq!(empty["pending_upload_retention_hours"], 24);

    let text = json!({ "policy": "  Vos messages restent sur ce serveur.\n<b>Aucun</b> tiers.  " });
    let (status, _) = server
        .send(Method::PUT, "/admin/privacy", None, Some(text.clone()))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server.put("/admin/privacy", &member, text.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, refused) = server
        .put(
            "/admin/privacy",
            &admin,
            json!({ "policy": "é".repeat(20_001) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "too long: {refused}");
    let (status, accepted) = server
        .put(
            "/admin/privacy",
            &admin,
            json!({ "policy": "é".repeat(20_000) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "at the limit: {accepted}");

    let before = unix_now();
    let (status, saved) = server.put("/admin/privacy", &admin, text).await;
    assert_eq!(status, StatusCode::OK, "saved: {saved}");
    assert_eq!(
        saved["policy"],
        "Vos messages restent sur ce serveur.\n<b>Aucun</b> tiers."
    );
    assert!(saved["updated_at"].as_i64().expect("update time") >= before);

    let (status, _) = server
        .patch(
            "/admin/settings",
            &admin,
            json!({ "message_retention_days": 365, "attachment_retention_days": 90 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, public) = server
        .send(Method::GET, "/instance/privacy", None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "public notice: {public}");
    assert_eq!(public["policy"], saved["policy"]);
    assert_eq!(public["updated_at"], saved["updated_at"]);
    assert_eq!(public["message_retention_days"], 365);
    assert_eq!(public["attachment_retention_days"], 90);
    assert_eq!(public["audit_log_retention_days"], Value::Null);
    let (status, as_member) = server.get("/instance/privacy", &member).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(as_member, public);

    let (status, emptied) = server
        .put("/admin/privacy", &admin, json!({ "policy": "" }))
        .await;
    assert_eq!(status, StatusCode::OK, "emptied: {emptied}");
    assert_eq!(emptied["policy"], "");
    let (_, settings) = server.get("/admin/settings", &admin).await;
    assert_eq!(settings["message_retention_days"], 365);
    assert_eq!(settings["registration_mode"], "open");
    cleanup(&[&server]).await;
}
