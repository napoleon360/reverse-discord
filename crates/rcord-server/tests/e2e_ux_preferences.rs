use clap::Parser;
use futures_util::{SinkExt, StreamExt};
use rcord_client_core::api::ApiError;
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_PRESENCE: u64 = 3;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "correct horse battery";
const NEW_PASSWORD: &str = "nouveau mot de passe solide";

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

static NEXT_WORKER: AtomicU8 = AtomicU8::new(150);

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
        "rcord-e2e-j7-{label}-{}-{stamp}",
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

fn file_url(path: &std::path::Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

async fn spawn_server(file_database: bool) -> TestServer {
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    let files = scratch(&format!("w{worker}"));
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let database_url = if file_database {
        file_url(&files.join("rcord.db"))
    } else {
        "sqlite::memory:".to_string()
    };
    let config = config_in(&files, &database_url);
    let db = Db::connect(&config.database_url).await.expect("database");
    let state = AppState::new(db, config);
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

    async fn patch_settings(&self, account: &Account, body: Value) -> (StatusCode, Value) {
        self.send(
            Method::PATCH,
            "/users/@me/settings",
            Some(&account.token),
            Some(body),
        )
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

    async fn channel_named(&self, account: &Account, guild_id: Snowflake, name: &str) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "channels: {channels}");
        channels
            .as_array()
            .expect("channel list")
            .iter()
            .find(|channel| channel["name"] == name)
            .and_then(|channel| channel["id"].snowflake())
            .expect("channel by name")
    }

    async fn cli(&self, args: &[&str]) -> anyhow::Result<String> {
        let mut full = vec!["rcord-cli", "--url", self.http.as_str()];
        full.extend_from_slice(args);
        let parsed = rcord_cli::Cli::try_parse_from(full)?;
        let mut out = Vec::new();
        rcord_cli::execute(
            parsed,
            Some(config_in(&self.files, &self.database_url)),
            &mut out,
        )
        .await?;
        Ok(String::from_utf8(out)?)
    }

    async fn cli_ok(&self, args: &[&str]) -> String {
        match self.cli(args).await {
            Ok(output) => output,
            Err(error) => panic!("rcord-cli {args:?}: {error:#}"),
        }
    }

    async fn cli_status(&self, args: &[&str]) -> u16 {
        let error = self
            .cli(args)
            .await
            .expect_err("the command should be refused");
        error
            .downcast_ref::<ApiError>()
            .map(|refused| refused.status)
            .unwrap_or_else(|| panic!("an API error was expected, got {error:#}"))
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

async fn events_until(socket: &mut Socket, event: &str) -> Vec<String> {
    let mut seen = Vec::new();
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] != OP_DISPATCH {
            continue;
        }
        let name = frame["t"].as_str().unwrap_or_default().to_string();
        let done = name == event;
        seen.push(name);
        if done {
            return seen;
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

fn default_settings() -> Value {
    json!({
        "ui": {
            "theme": "dark",
            "font_scale": 100,
            "ptt_enabled": false,
            "ptt_key": "Backquote",
            "ptt_release_ms": 200,
            "vad_threshold": 0.02,
            "accent_color": null,
            "dm_privacy": "guild_members",
            "friend_request_privacy": "everyone",
            "dnd_allow_close_friends": true,
            "receive_system_announcements": true,
            "onboarding_completed": false,
            "data_saver_mode": false,
            "updated_at": null
        },
        "notifications": []
    })
}

fn scopes(settings: &Value) -> Vec<(String, Option<Snowflake>)> {
    settings["notifications"]
        .as_array()
        .expect("notifications")
        .iter()
        .map(|entry| {
            (
                entry["scope"].as_str().unwrap_or_default().to_string(),
                entry["scope_id"].snowflake(),
            )
        })
        .collect()
}

#[tokio::test]
async fn notification_and_interface_preferences_are_saved_validated_and_pushed() {
    let server = spawn_server(false).await;
    let alice = server.register("alice_j7").await;
    let bob = server.register("bob_j7").await;
    let guild_id = server.guild_with(&alice, "Finition", &[&bob]).await;
    let general = server.channel_named(&alice, guild_id, "general").await;
    let elsewhere = server.guild_with(&alice, "Ailleurs", &[]).await;
    let (status, category) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "Archives", "kind": "category" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "category: {category}");
    let category_id = category["id"].snowflake().expect("category id");
    let (status, secret) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "secret", "kind": "text" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "secret channel: {secret}");
    let secret_id = secret["id"].snowflake().expect("secret id");
    let (status, overwrite) = server
        .send(
            Method::PUT,
            &format!("/channels/{secret_id}/overwrites/{guild_id}"),
            Some(&alice.token),
            Some(json!({ "target_kind": "role", "deny": Permissions::VIEW_CHANNEL.bits() })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "overwrite: {overwrite}");

    let (status, unauthenticated) = server
        .send(Method::GET, "/users/@me/settings", None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{unauthenticated}");
    let (status, initial) = server.get("/users/@me/settings", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(initial, default_settings());

    let (mut bob_ws, ready) = connect_as(&server, &bob).await;
    assert_eq!(ready["settings"], default_settings());
    assert_eq!(ready["user"]["status"], "online");
    let (mut bob_other_ws, _) = connect_as(&server, &bob).await;
    let (mut alice_ws, alice_ready) = connect_as(&server, &alice).await;
    assert_eq!(alice_ready["settings"], default_settings());

    let muted_until = unix_now() + 3_600;
    let (status, saved) = server
        .patch_settings(
            &bob,
            json!({
                "ui": {
                    "theme": "light",
                    "font_scale": 125,
                    "ptt_enabled": true,
                    "ptt_key": "KeyV",
                    "ptt_release_ms": 300,
                    "vad_threshold": 0.05
                },
                "notifications": [
                    { "scope": "channel", "scope_id": general.to_string(), "level": "all" },
                    { "scope": "global", "level": "mentions", "suppress_everyone": true },
                    { "scope": "guild", "scope_id": guild_id.to_string(), "level": "nothing", "muted_until": muted_until }
                ]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "settings: {saved}");
    assert_eq!(saved["ui"]["theme"], "light");
    assert_eq!(saved["ui"]["font_scale"], 125);
    assert_eq!(saved["ui"]["ptt_enabled"], true);
    assert_eq!(saved["ui"]["ptt_key"], "KeyV");
    assert_eq!(saved["ui"]["ptt_release_ms"], 300);
    assert_eq!(saved["ui"]["vad_threshold"], 0.05);
    let first_saved_at = saved["ui"]["updated_at"].as_i64().expect("updated_at");
    assert!((first_saved_at - unix_now()).abs() <= 5);
    assert_eq!(
        scopes(&saved),
        [
            ("global".to_string(), None),
            ("guild".to_string(), Some(guild_id)),
            ("channel".to_string(), Some(general)),
        ]
    );
    assert_eq!(saved["notifications"][0]["suppress_everyone"], true);
    assert_eq!(saved["notifications"][1]["muted_until"], muted_until);
    assert_eq!(saved["notifications"][1]["level"], "nothing");
    assert_eq!(saved["notifications"][2]["muted_until"], Value::Null);
    assert_eq!(
        next_dispatch(&mut bob_ws, "USER_SETTINGS_UPDATE").await,
        saved
    );
    assert_eq!(
        next_dispatch(&mut bob_other_ws, "USER_SETTINGS_UPDATE").await,
        saved
    );
    let (status, _) = server
        .post(
            &format!("/channels/{general}/messages"),
            &alice,
            json!({ "content": "après les réglages de bob" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let alice_events = events_until(&mut alice_ws, "MESSAGE_CREATE").await;
    assert!(
        !alice_events
            .iter()
            .any(|name| name == "USER_SETTINGS_UPDATE"),
        "{alice_events:?}"
    );
    let (_, alice_settings) = server.get("/users/@me/settings", &alice).await;
    assert_eq!(alice_settings, default_settings());

    let (status, partial) = server
        .patch_settings(&bob, json!({ "ui": { "font_scale": 90 } }))
        .await;
    assert_eq!(status, StatusCode::OK, "partial: {partial}");
    assert_eq!(partial["ui"]["font_scale"], 90);
    assert_eq!(partial["ui"]["theme"], "light");
    assert_eq!(partial["ui"]["ptt_key"], "KeyV");
    assert_eq!(partial["notifications"].as_array().map(Vec::len), Some(3));

    let refused: Vec<(Value, StatusCode)> = vec![
        (
            json!({ "ui": { "font_scale": 105 } }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "ui": { "ptt_release_ms": 501 } }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "ui": { "ptt_key": "Key V" } }),
            StatusCode::BAD_REQUEST,
        ),
        (json!({ "ui": { "ptt_key": "" } }), StatusCode::BAD_REQUEST),
        (
            json!({ "ui": { "vad_threshold": 1.5 } }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "ui": { "theme": "sepia" } }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "ui": { "ptt_release_ms": -1 } }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "notifications": [{ "scope": "guild", "scope_id": guild_id.to_string(), "level": "loud" }] }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "notifications": [{ "scope": "global", "scope_id": guild_id.to_string(), "level": "all" }] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "notifications": [{ "scope": "guild", "level": "all" }] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "notifications": [{ "scope": "guild", "scope_id": elsewhere.to_string(), "level": "all" }] }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "notifications": [{ "scope": "channel", "scope_id": "123456789", "level": "all" }] }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "notifications": [{ "scope": "channel", "scope_id": category_id.to_string(), "level": "all" }] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "notifications": [{ "scope": "channel", "scope_id": secret_id.to_string(), "level": "all" }] }),
            StatusCode::FORBIDDEN,
        ),
        (
            json!({ "notifications": [{ "scope": "guild", "scope_id": guild_id.to_string(), "level": "all", "muted_until": -5 }] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({
                "notifications": [{ "scope": "channel", "scope_id": general.to_string(), "level": "all" }],
                "reset": [{ "scope": "channel", "scope_id": general.to_string() }]
            }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "reset": [{ "scope": "global", "scope_id": general.to_string() }] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "notifications": (0..101).map(|_| json!({ "scope": "global", "level": "all" })).collect::<Vec<_>>() }),
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (body, expected) in refused {
        let (status, answer) = server.patch_settings(&bob, body.clone()).await;
        assert_eq!(status, expected, "{body} -> {answer}");
    }
    let (_, unchanged) = server.get("/users/@me/settings", &bob).await;
    assert_eq!(unchanged, partial);

    let (status, reset) = server
        .patch_settings(
            &bob,
            json!({ "reset": [{ "scope": "channel", "scope_id": general.to_string() }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "reset: {reset}");
    assert_eq!(
        scopes(&reset),
        [
            ("global".to_string(), None),
            ("guild".to_string(), Some(guild_id)),
        ]
    );
    assert_eq!(reset["ui"], partial["ui"]);

    let presence = json!({ "op": OP_PRESENCE, "d": { "status": "dnd" } });
    bob_ws
        .send(Message::Text(presence.to_string().into()))
        .await
        .expect("presence update");
    let announced = next_dispatch(&mut alice_ws, "PRESENCE_UPDATE").await;
    assert_eq!(announced["status"], "dnd");
    drop(bob_ws);
    drop(bob_other_ws);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (mut bob_ws, ready) = connect_as(&server, &bob).await;
    assert_eq!(ready["user"]["status"], "dnd");
    assert_eq!(ready["settings"], reset);

    let (status, exported) = server.get("/users/@me/export", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(exported["settings"], reset);

    let (status, _) = server
        .send(
            Method::DELETE,
            &format!("/guilds/{guild_id}/members/me"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, after_leaving) = server.get("/users/@me/settings", &bob).await;
    assert_eq!(scopes(&after_leaving), [("global".to_string(), None)]);
    let _ = bob_ws.close(None).await;
    remove_tree(&server.files).await;
}

#[tokio::test]
async fn cli_commands_drive_preferences_moderation_accounts_and_the_instance() {
    let server = spawn_server(true).await;
    let alice_token = server
        .cli_ok(&["register", "alice_cli", PASSWORD])
        .await
        .trim()
        .to_string();
    let bob_token = server
        .cli_ok(&["register", "bob_cli", PASSWORD])
        .await
        .trim()
        .to_string();
    let carol_token = server
        .cli_ok(&["register", "carol_cli", PASSWORD])
        .await
        .trim()
        .to_string();
    let me = |token: &str| Account {
        token: token.to_string(),
        id: Snowflake::from_u64(0),
    };
    let (_, alice_profile) = server.get("/users/me", &me(&alice_token)).await;
    let (_, bob_profile) = server.get("/users/me", &me(&bob_token)).await;
    let (_, carol_profile) = server.get("/users/me", &me(&carol_token)).await;
    let alice = Account {
        token: alice_token.clone(),
        id: alice_profile["id"].snowflake().expect("alice id"),
    };
    let bob = Account {
        token: bob_token.clone(),
        id: bob_profile["id"].snowflake().expect("bob id"),
    };
    let carol = Account {
        token: carol_token.clone(),
        id: carol_profile["id"].snowflake().expect("carol id"),
    };

    let created = server.cli_ok(&["guild", &alice.token, "Atelier"]).await;
    let guild_id = created
        .split_whitespace()
        .next()
        .and_then(Snowflake::parse_decimal)
        .expect("guild id from the CLI");
    let code = server
        .cli_ok(&["invite", &alice.token, &guild_id.to_string()])
        .await
        .trim()
        .to_string();
    for member in [&bob, &carol] {
        let joined = server.cli_ok(&["join", &member.token, &code]).await;
        assert_eq!(joined.trim(), guild_id.to_string());
    }
    let guild = guild_id.to_string();

    let printed = server
        .cli_ok(&[
            "account",
            "settings",
            &bob.token,
            "--theme",
            "light",
            "--font-scale",
            "110",
            "--ptt",
            "true",
            "--ptt-key",
            "KeyV",
            "--ptt-release-ms",
            "150",
            "--notify",
            &format!("guild:{guild}=nothing,mute=600"),
            "--notify",
            "global=all,suppress-everyone",
        ])
        .await;
    let printed: Value = serde_json::from_str(&printed).expect("settings printed as JSON");
    let (status, stored) = server.get("/users/@me/settings", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(printed, stored);
    assert_eq!(stored["ui"]["theme"], "light");
    assert_eq!(stored["ui"]["font_scale"], 110);
    assert_eq!(stored["ui"]["ptt_enabled"], true);
    assert_eq!(stored["ui"]["ptt_key"], "KeyV");
    assert_eq!(stored["ui"]["ptt_release_ms"], 150);
    assert_eq!(
        scopes(&stored),
        [
            ("global".to_string(), None),
            ("guild".to_string(), Some(guild_id)),
        ]
    );
    assert_eq!(stored["notifications"][0]["suppress_everyone"], true);
    let muted_until = stored["notifications"][1]["muted_until"]
        .as_i64()
        .expect("muted_until");
    assert!((muted_until - unix_now() - 600).abs() <= 5);
    let shown: Value =
        serde_json::from_str(&server.cli_ok(&["account", "settings", &bob.token]).await)
            .expect("settings shown");
    assert_eq!(shown, stored);
    let reset: Value = serde_json::from_str(
        &server
            .cli_ok(&[
                "account",
                "settings",
                &bob.token,
                "--reset",
                &format!("guild:{guild}"),
            ])
            .await,
    )
    .expect("settings after reset");
    assert_eq!(scopes(&reset), [("global".to_string(), None)]);
    assert_eq!(
        server
            .cli_status(&["account", "settings", &bob.token, "--font-scale", "105"])
            .await,
        400
    );

    let account = server.cli_ok(&["account", "show", &bob.token]).await;
    assert!(account.starts_with(&format!(
        "{} bob_cli 0/unlimited admin=false totp=false",
        bob.id
    )));
    let second = server
        .cli_ok(&["login", "bob_cli", PASSWORD])
        .await
        .trim()
        .to_string();
    let sessions = server.cli_ok(&["account", "sessions", &bob.token]).await;
    assert_eq!(sessions.lines().count(), 2, "{sessions}");
    assert_eq!(
        sessions
            .lines()
            .filter(|line| line.split_whitespace().nth(1) == Some("current"))
            .count(),
        1
    );
    let revoked = server
        .cli_ok(&["account", "revoke", &bob.token, "--others"])
        .await;
    assert_eq!(revoked.trim(), "1");
    let (status, _) = server.get("/users/@me/settings", &me(&second)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(server
        .cli(&["account", "revoke", &bob.token])
        .await
        .is_err());
    let changed = server
        .cli_ok(&["account", "password", &bob.token, PASSWORD, NEW_PASSWORD])
        .await;
    assert_eq!(changed.trim(), "0");
    assert!(server.cli(&["login", "bob_cli", PASSWORD]).await.is_err());
    assert!(server
        .cli(&["login", "bob_cli", NEW_PASSWORD])
        .await
        .is_ok());
    let export_path = server.files.join("export-bob.json");
    let written = server
        .cli_ok(&[
            "account",
            "export",
            &bob.token,
            "--output",
            &export_path.to_string_lossy(),
        ])
        .await;
    assert_eq!(written.trim(), export_path.to_string_lossy());
    let exported: Value =
        serde_json::from_slice(&std::fs::read(&export_path).expect("export file")).expect("export");
    assert_eq!(exported["settings"]["ui"]["theme"], "light");
    assert!(!exported.to_string().contains(&bob.token));

    let timed = server
        .cli_ok(&[
            "mod",
            "timeout",
            &alice.token,
            &guild,
            &bob.id.to_string(),
            "600",
            "--reason",
            "calme",
        ])
        .await;
    let until: i64 = timed
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .expect("timeout end");
    assert!((until - unix_now() - 600).abs() <= 5);
    let (_, timeouts) = server
        .get(&format!("/guilds/{guild}/timeouts"), &alice)
        .await;
    assert_eq!(timeouts[0]["user_id"].snowflake(), Some(bob.id));
    let lifted = server
        .cli_ok(&[
            "mod",
            "timeout",
            &alice.token,
            &guild,
            &bob.id.to_string(),
            "0",
        ])
        .await;
    assert_eq!(lifted.trim(), format!("{} none", bob.id));
    let (_, timeouts) = server
        .get(&format!("/guilds/{guild}/timeouts"), &alice)
        .await;
    assert_eq!(timeouts, json!([]));

    assert_eq!(
        server
            .cli_status(&["mod", "kick", &bob.token, &guild, &carol.id.to_string()])
            .await,
        403
    );
    assert_eq!(
        server
            .cli_ok(&[
                "mod",
                "kick",
                &alice.token,
                &guild,
                &carol.id.to_string(),
                "--reason",
                "essai",
            ])
            .await
            .trim(),
        "ok"
    );
    let (_, members) = server
        .get(&format!("/guilds/{guild}/members"), &alice)
        .await;
    assert!(!members
        .as_array()
        .expect("members")
        .iter()
        .any(|member| member["id"].snowflake() == Some(carol.id)
            || member["user"]["id"].snowflake() == Some(carol.id)));
    let banned = server
        .cli_ok(&[
            "mod",
            "ban",
            &alice.token,
            &guild,
            &carol.id.to_string(),
            "--reason",
            "spam",
        ])
        .await;
    assert_eq!(banned.trim(), format!("{} carol_cli spam", carol.id));
    let bans = server.cli_ok(&["mod", "bans", &alice.token, &guild]).await;
    assert_eq!(bans.trim(), format!("{} carol_cli spam", carol.id));
    assert!(server.cli(&["join", &carol.token, &code]).await.is_err());
    assert_eq!(
        server
            .cli_ok(&["mod", "unban", &alice.token, &guild, &carol.id.to_string()])
            .await
            .trim(),
        "ok"
    );
    assert_eq!(
        server
            .cli_ok(&["mod", "bans", &alice.token, &guild])
            .await
            .trim(),
        ""
    );
    let kicks = server
        .cli_ok(&[
            "mod",
            "audit-log",
            &alice.token,
            &guild,
            "--action",
            "member_kick",
        ])
        .await;
    let kick_lines: Vec<&str> = kicks.lines().collect();
    assert_eq!(kick_lines.len(), 1, "{kicks}");
    let fields: Vec<&str> = kick_lines[0].split_whitespace().collect();
    assert_eq!(fields[1], "member_kick");
    assert_eq!(fields[2], alice.id.to_string());
    assert_eq!(fields[3], carol.id.to_string());
    assert!(server
        .cli(&[
            "mod",
            "audit-log",
            &alice.token,
            &guild,
            "--action",
            "unknown"
        ])
        .await
        .is_err());

    let promoted = server
        .cli_ok(&["admin", "promote", "bob_cli", "--yes"])
        .await;
    assert_eq!(promoted.trim(), format!("{} admin", bob.id));
    let (_, account) = server.get("/users/@me/account", &bob).await;
    assert_eq!(account["is_instance_admin"], true);
    let shown: Value =
        serde_json::from_str(&server.cli_ok(&["admin", "settings"]).await).expect("settings");
    assert_eq!(shown["registration_mode"], "open");
    let applied: Value = serde_json::from_str(
        &server
            .cli_ok(&[
                "admin",
                "settings",
                "--registration-mode",
                "closed",
                "--max-guilds-per-user",
                "2",
                "--default-quota-bytes",
                "1000000",
            ])
            .await,
    )
    .expect("applied settings");
    assert_eq!(applied["registration_mode"], "closed");
    assert_eq!(applied["max_guilds_per_user"], 2);
    assert_eq!(applied["default_storage_quota_bytes"], 1_000_000);
    let (status, instance) = server.send(Method::GET, "/instance", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(instance["registration_mode"], "closed");
    let (status, _) = server
        .send(
            Method::POST,
            "/auth/register",
            None,
            Some(json!({ "username": "dave_cli", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let unlimited: Value = serde_json::from_str(
        &server
            .cli_ok(&[
                "admin",
                "settings",
                "--registration-mode",
                "open",
                "--default-quota-bytes",
                "none",
                "--max-guilds-per-user",
                "none",
            ])
            .await,
    )
    .expect("reopened settings");
    assert_eq!(unlimited["registration_mode"], "open");
    assert_eq!(unlimited["default_storage_quota_bytes"], Value::Null);
    assert_eq!(unlimited["max_guilds_per_user"], Value::Null);
    assert!(server
        .cli(&["admin", "settings", "--max-file-bytes", "1"])
        .await
        .is_err());
    let purged = server.cli_ok(&["admin", "purge"]).await;
    let counts: Vec<(&str, u64)> = purged
        .split_whitespace()
        .map(|pair| {
            let (name, value) = pair.split_once('=').expect("name=value");
            (name, value.parse().expect("purge count"))
        })
        .collect();
    let names: Vec<&str> = counts.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        [
            "expired_sessions",
            "orphan_uploads",
            "stray_files",
            "expired_messages",
            "expired_attachments",
            "expired_audit_entries",
            "expired_link_previews"
        ]
    );
    assert!(counts[0].1 >= 1, "revoked sessions are purged: {purged}");
    let backup = server.cli_ok(&["admin", "backup"]).await;
    let directory = PathBuf::from(backup.split_whitespace().next().expect("backup directory"));
    assert!(directory.join("rcord.db").is_file());
    assert!(directory.join("manifest.json").is_file());
    let demoted = server
        .cli_ok(&["admin", "demote", "bob_cli", "--yes"])
        .await;
    assert_eq!(demoted.trim(), format!("{} member", bob.id));

    let deleted = server
        .cli_ok(&["account", "delete", &bob.token, NEW_PASSWORD])
        .await;
    assert_eq!(deleted.trim(), "ok");
    assert!(server
        .cli(&["login", "bob_cli", NEW_PASSWORD])
        .await
        .is_err());
    let (left,) = sqlx::query_as::<_, (i64,)>(
        "SELECT (SELECT COUNT(*) FROM user_ui_preferences WHERE user_id = ?1)
              + (SELECT COUNT(*) FROM user_notification_settings WHERE user_id = ?1)",
    )
    .bind(bob.id.as_u64() as i64)
    .fetch_one(&server.state.db.pool)
    .await
    .expect("remaining preferences");
    assert_eq!(left, 0);
    server.state.db.pool.close().await;
    remove_tree(&server.files).await;
}

#[tokio::test]
async fn per_user_volumes_follow_the_account_to_every_session_and_stay_bounded() {
    let server = spawn_server(false).await;
    let alice = server.register("alice_j29").await;
    let bob = server.register("bob_j29").await;
    let (_, first_ready) = connect_as(&server, &alice).await;
    assert!(first_ready["settings"]["ui"].get("user_volumes").is_none());
    let (mut other_ws, _) = connect_as(&server, &alice).await;
    let (status, saved) = server
        .patch_settings(
            &alice,
            json!({ "ui": { "user_volumes": { (bob.id.to_string()): 160, "424242": 100, "777": 0 } } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(
        saved["ui"]["user_volumes"],
        json!({ (bob.id.to_string()): 160, "777": 0 })
    );
    assert_eq!(
        next_dispatch(&mut other_ws, "USER_SETTINGS_UPDATE").await["ui"]["user_volumes"],
        saved["ui"]["user_volumes"]
    );
    let (_, later_ready) = connect_as(&server, &alice).await;
    assert_eq!(
        later_ready["settings"]["ui"]["user_volumes"],
        saved["ui"]["user_volumes"]
    );
    let (status, themed) = server
        .patch_settings(&alice, json!({ "ui": { "theme": "light" } }))
        .await;
    assert_eq!(status, StatusCode::OK, "{themed}");
    assert_eq!(themed["ui"]["user_volumes"], saved["ui"]["user_volumes"]);
    let (status, refused) = server
        .patch_settings(&alice, json!({ "ui": { "user_volumes": { "9": 201 } } }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let crowd: serde_json::Map<String, Value> = (1..=501u64)
        .map(|index| (index.to_string(), json!(50)))
        .collect();
    let (status, refused) = server
        .patch_settings(&alice, json!({ "ui": { "user_volumes": crowd } }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, refused) = server
        .patch_settings(
            &alice,
            json!({ "ui": { "user_volumes": { "pas-un-id": 50 } } }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let (status, cleared) = server
        .patch_settings(&alice, json!({ "ui": { "user_volumes": {} } }))
        .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert!(cleared["ui"].get("user_volumes").is_none());
    let (status, bob_view) = server.get("/users/@me/settings", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(bob_view["ui"].get("user_volumes").is_none());
}
