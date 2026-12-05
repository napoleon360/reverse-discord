use futures_util::{SinkExt, StreamExt};
use rcord_db::repos::official_bot as official_repo;
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::official_bot;
use rcord_server::state::AppState;
use rcord_server::supervisor::{self, Plan, Supervisor};
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const BOUNDARY: &str = "rcord-j51d-boundary";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const MANAGE_MESSAGES: u64 = 1 << 2;
const ADMINISTRATOR: u64 = 1 << 11;
const ATTACH_FILES: u64 = 1 << 12;
const ADD_REACTIONS: u64 = 1 << 13;
const OFFICIAL_ROLE: u64 = VIEW_CHANNEL | SEND_MESSAGES | ATTACH_FILES | ADD_REACTIONS;
const INTENT_GUILDS: u64 = 1;
const INTENT_DIRECT_MESSAGES: u64 = 1 << 12;
const PLAIN_TEXT_ONLY: &str = "an application sends plain text in a direct message";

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
    ws: String,
    client: Client,
    state: AppState,
    config: Config,
    root: PathBuf,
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

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j51d-{name}-{}-{stamp}",
        std::process::id()
    ))
}

fn test_config(root: &Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: format!(
            "sqlite://{}?mode=rwc",
            root.join("rcord.db").to_string_lossy().replace('\\', "/")
        ),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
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

async fn spawn_server(name: &str) -> TestServer {
    let root = scratch(name);
    let config = test_config(&root);
    std::fs::create_dir_all(&config.attachment_dir).expect("attachment directory");
    let db = Db::connect(&config.database_url)
        .await
        .expect("file database");
    let state = AppState::new(db, config.clone());
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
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
        ws: format!("ws://{addr}"),
        client: Client::new(),
        state,
        config,
        root,
    }
}

fn png_bytes(shade: u8) -> Vec<u8> {
    let picture = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(8, 8, |x, y| {
        image::Rgb([(x * 30) as u8, (y * 30) as u8, shade])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, image::ImageFormat::Png)
        .expect("png");
    cursor.into_inner()
}

fn multipart(payload: &Value, filename: &str, bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{payload}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"{filename}\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "j51d correct horse battery" }))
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

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.raw(Method::GET, path, Some(&account.authorization), None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.raw(Method::POST, path, Some(&account.authorization), Some(body))
            .await
    }

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.raw(Method::PUT, path, Some(&account.authorization), Some(body))
            .await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.raw(Method::DELETE, path, Some(&account.authorization), None)
            .await
    }

    async fn upload(&self, path: &str, account: &Account, payload: &Value) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url(path))
            .header("Authorization", &account.authorization)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(multipart(payload, "carte.png", &png_bytes(90)))
            .send()
            .await
            .expect("multipart request");
        let status = response.status();
        let text = response.text().await.expect("multipart body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn create_guild(&self, owner: &Account, name: &str) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        guild["id"].snowflake().expect("guild id")
    }

    async fn create_bot(&self, owner: &Account, name: &str) -> Bot {
        let (status, created) = self
            .post(
                "/applications",
                owner,
                json!({ "name": name, "description": "Robot tiers" }),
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

    async fn provision(&self) -> Option<Bot> {
        let system_id = rcord_server::system::ensure(&self.state)
            .await
            .expect("system account");
        let official = official_bot::prepare(&self.state, system_id, true)
            .await
            .expect("official bot prepared")?;
        let token = official_bot::read_token(&self.config.data_dir).expect("token file");
        Some(Bot {
            account: Account {
                authorization: format!("Bot {token}"),
                token: format!("Bot {token}"),
                id: official.bot_user_id,
            },
            application_id: official.application_id,
        })
    }

    async fn bot_role_permissions(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        bot_id: Snowflake,
    ) -> Option<u64> {
        let (status, assigned) = self
            .get(&format!("/guilds/{guild_id}/member-roles"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{assigned}");
        let role_id = assigned
            .as_array()
            .expect("member roles")
            .iter()
            .find(|entry| entry["user_id"].snowflake() == Some(bot_id))
            .and_then(|entry| entry["role_ids"][0].snowflake())?;
        let (status, roles) = self.get(&format!("/guilds/{guild_id}/roles"), owner).await;
        assert_eq!(status, StatusCode::OK, "{roles}");
        roles
            .as_array()
            .expect("roles")
            .iter()
            .find(|role| role["id"].snowflake() == Some(role_id))
            .and_then(|role| role["permissions"].as_u64())
    }

    async fn cli(&self, args: &[&str]) -> anyhow::Result<Value> {
        use clap::Parser;
        let mut full = vec!["rcord-cli"];
        full.extend_from_slice(args);
        let parsed = rcord_cli::Cli::try_parse_from(full)?;
        let mut out = Vec::new();
        rcord_cli::execute(parsed, Some(self.config.clone()), &mut out).await?;
        Ok(serde_json::from_slice(&out)?)
    }

    async fn cleanup(self) {
        self.state.db.pool.close().await;
        let _ = tokio::fs::remove_dir_all(&self.root).await;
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

async fn open_gateway_ready(server: &TestServer, token: &str) -> (Socket, Value) {
    let (mut socket, _) = connect_async(format!("{}/gateway", server.ws))
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": token } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("gateway send");
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    (socket, ready)
}

fn interaction_path(interaction: &Value, rest: &str) -> String {
    format!(
        "/interactions/{}/{}/{rest}",
        interaction["id"].as_str().expect("interaction id"),
        interaction["token"].as_str().expect("interaction token")
    )
}

async fn answer(server: &TestServer, interaction: &Value, body: Value) -> (StatusCode, Value) {
    server
        .raw(
            Method::POST,
            &interaction_path(interaction, "callback"),
            None,
            Some(body),
        )
        .await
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

fn names(listed: &Value) -> Vec<String> {
    listed
        .as_array()
        .expect("list")
        .iter()
        .filter_map(|entry| entry["name"].as_str().map(str::to_string))
        .collect()
}

#[tokio::test]
async fn the_official_bot_is_provisioned_once_with_a_private_token_and_managed_from_the_cli() {
    let server = spawn_server("provision").await;
    let alice = server.register("alice_official_j51d").await;
    let early = server.create_guild(&alice, "Avant Nex").await;
    let nex = server.provision().await.expect("Nex provisioned");
    let first_token = std::fs::read_to_string(official_bot::token_path(&server.config.data_dir))
        .expect("token file");
    assert!(first_token.len() >= 32);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(official_bot::token_path(&server.config.data_dir))
            .expect("token metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert_eq!(
        server
            .bot_role_permissions(&alice, early, nex.account.id)
            .await,
        Some(OFFICIAL_ROLE),
        "a server created before the official bot receives it with the minimal role"
    );

    let again = server.provision().await.expect("Nex kept");
    assert_eq!(again.application_id, nex.application_id);
    assert_eq!(
        std::fs::read_to_string(official_bot::token_path(&server.config.data_dir))
            .expect("token file"),
        first_token,
        "a valid token is never rotated at start"
    );
    let (status, apps) = server
        .get(&format!("/guilds/{early}/applications"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{apps}");
    assert_eq!(apps.as_array().map(Vec::len), Some(1), "{apps}");

    let shown = server
        .cli(&["admin", "official-bot", "show"])
        .await
        .expect("show");
    assert_eq!(shown["designated"], true);
    assert_eq!(shown["application_id"], nex.application_id.to_string());
    assert_eq!(shown["token_file_present"], true);
    assert_eq!(shown["cleared"], false);
    assert!(shown["username"]
        .as_str()
        .is_some_and(|name| name.starts_with("Nex")));

    let rotated = server
        .cli(&["admin", "official-bot", "rotate-token"])
        .await
        .expect("rotate");
    assert_eq!(rotated["designated"], true);
    let (status, _) = server.get("/official-bot/ai", &nex.account).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "the previous token stops working"
    );
    let fresh = official_bot::read_token(&server.config.data_dir).expect("new token");
    assert_ne!(fresh, first_token.trim());
    let renewed = Account {
        authorization: format!("Bot {fresh}"),
        token: format!("Bot {fresh}"),
        id: nex.account.id,
    };
    let (status, _) = server.get("/official-bot/ai", &renewed).await;
    assert_eq!(status, StatusCode::OK);

    let cleared = server
        .cli(&["admin", "official-bot", "clear"])
        .await
        .expect("clear");
    assert_eq!(cleared["designated"], false);
    assert_eq!(cleared["cleared"], true);
    assert!(
        server.provision().await.is_none(),
        "a cleared designation is never provisioned again"
    );
    let (_, apps) = server
        .get(&format!("/guilds/{early}/applications"), &alice)
        .await;
    assert_eq!(apps.as_array().map(Vec::len), Some(1), "{apps}");

    assert!(server
        .cli(&["admin", "official-bot", "set", "123456789"])
        .await
        .is_err());
    let designated = server
        .cli(&[
            "admin",
            "official-bot",
            "set",
            &nex.application_id.to_string(),
        ])
        .await
        .expect("set");
    assert_eq!(designated["designated"], true);
    assert_eq!(designated["cleared"], false);
    let kept = server.provision().await.expect("designated again");
    assert_eq!(kept.application_id, nex.application_id);
    assert_eq!(
        official_bot::read_token(&server.config.data_dir).as_deref(),
        Some(fresh.as_str())
    );
    server.cleanup().await;
}

#[tokio::test]
async fn the_official_bot_is_badged_in_users_and_members() {
    let server = spawn_server("badge").await;
    let alice = server.register("alice_badge_j51d").await;
    let nex = server.provision().await.expect("Nex provisioned");
    let robot = server.create_bot(&alice, "Tiers").await;
    let guild_id = server.create_guild(&alice, "Badges").await;
    let (status, installed) = server
        .post(
            &format!("/applications/{}/install", robot.application_id),
            &alice,
            json!({ "guild_id": guild_id, "permissions": VIEW_CHANNEL | SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let (status, profile) = server
        .get(&format!("/users/{}/profile", nex.account.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{profile}");
    assert_eq!(profile["official"], true);
    assert_eq!(profile["bot"], true);
    assert_eq!(profile["details"]["badges"], json!(["official", "bot"]));
    let (status, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{members}");
    let listed = members.as_array().expect("members");
    let official_of = |id: Snowflake| {
        listed
            .iter()
            .find(|member| member["id"].snowflake() == Some(id))
            .map(|member| member.get("official").cloned())
    };
    assert_eq!(official_of(nex.account.id), Some(Some(json!(true))));
    assert_eq!(official_of(robot.account.id), Some(None));
    assert_eq!(official_of(alice.id), Some(None));
    let (_, third) = server
        .get(&format!("/users/{}/profile", robot.account.id), &alice)
        .await;
    assert_eq!(third["details"]["badges"], json!(["bot"]));

    server
        .cli(&["admin", "official-bot", "clear"])
        .await
        .expect("clear");
    let (_, profile) = server
        .get(&format!("/users/{}/profile", nex.account.id), &alice)
        .await;
    assert_eq!(profile.get("official"), None);
    assert_eq!(profile["details"]["badges"], json!(["bot"]));
    server
        .cli(&[
            "admin",
            "official-bot",
            "set",
            &robot.application_id.to_string(),
        ])
        .await
        .expect("set");
    let (_, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &alice)
        .await;
    let flagged: Vec<Snowflake> = members
        .as_array()
        .expect("members")
        .iter()
        .filter(|member| member["official"] == true)
        .filter_map(|member| member["id"].snowflake())
        .collect();
    assert_eq!(
        flagged,
        vec![robot.account.id],
        "one official bot at a time"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn only_the_official_bot_reads_the_instance_ai() {
    let server = spawn_server("ai").await;
    let alice = server.register("alice_ai_j51d").await;
    let nex = server.provision().await.expect("Nex provisioned");
    let (status, settings) = server.get("/official-bot/ai", &nex.account).await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["enabled"], false);
    assert_eq!(settings.get("key"), None);
    let (status, refused) = server.get("/official-bot/ai", &alice).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let robot = server.create_bot(&alice, "Tiers").await;
    let (status, refused) = server.get("/official-bot/ai", &robot.account).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, anonymous) = server
        .raw(Method::GET, "/official-bot/ai", None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{anonymous}");
    server
        .cli(&["admin", "official-bot", "clear"])
        .await
        .expect("clear");
    let (status, _) = server.get("/official-bot/ai", &nex.account).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a bot that lost the designation loses the settings"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_new_account_finds_the_official_bot_and_its_presence_without_a_shared_server() {
    let server = spawn_server("status").await;
    let alice = server.register("alice_status_j51d").await;
    let (status, nobody) = server.get("/official-bot", &alice).await;
    assert_eq!(status, StatusCode::OK, "{nobody}");
    assert_eq!(
        nobody["user"],
        Value::Null,
        "no 404 when no bot is designated"
    );
    assert_eq!(nobody["online"], false);
    let nex = server.provision().await.expect("Nex provisioned");
    let (status, offline) = server.get("/official-bot", &alice).await;
    assert_eq!(status, StatusCode::OK, "{offline}");
    assert_eq!(offline["user"]["id"].snowflake(), Some(nex.account.id));
    assert_eq!(offline["user"]["official"], true);
    assert_eq!(offline["user"]["bot"], true);
    assert_eq!(offline["online"], false);
    let (nex_socket, _) = open_gateway_ready(&server, &nex.account.token).await;
    let (_, online) = server.get("/official-bot", &alice).await;
    assert_eq!(online["online"], true, "{online}");
    let (status, opened) = server
        .post(
            "/users/@me/channels",
            &alice,
            json!({ "recipient_id": nex.account.id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{opened}");
    let (status, refused) = server.get("/official-bot", &nex.account).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{refused}");
    let (status, anonymous) = server.raw(Method::GET, "/official-bot", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{anonymous}");
    drop(nex_socket);
    let mut gone = false;
    for _ in 0..50 {
        let (_, seen) = server.get("/official-bot", &alice).await;
        if seen["online"] == false {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(gone, "the official bot is offline once its gateway closes");
    server
        .cli(&["admin", "official-bot", "clear"])
        .await
        .expect("clear");
    let (_, cleared) = server.get("/official-bot", &alice).await;
    assert_eq!(cleared["user"], Value::Null);
    server.cleanup().await;
}

#[tokio::test]
async fn the_companion_routes_are_gone_and_the_system_routes_remain() {
    let server = spawn_server("echo-gone").await;
    let alice = server.register("alice_gone_j51d").await;
    let bob = server.register("bob_gone_j51d").await;
    let guild_id = server.create_guild(&alice, "Sans compagnon").await;
    let (_, channels) = server
        .get(&format!("/guilds/{guild_id}/channels"), &alice)
        .await;
    let channel_id = channels
        .as_array()
        .expect("channels")
        .iter()
        .find(|channel| channel["kind"] == "text")
        .and_then(|channel| channel["id"].snowflake())
        .expect("text channel");
    for (method, path, body) in [
        (Method::GET, "/users/@me/afk".to_string(), None),
        (
            Method::PUT,
            "/users/@me/afk".to_string(),
            Some(json!({ "reason": "café" })),
        ),
        (Method::DELETE, "/users/@me/afk".to_string(), None),
        (Method::GET, "/users/@me/afk/mentions".to_string(), None),
        (Method::DELETE, "/users/@me/afk/mentions".to_string(), None),
        (Method::GET, "/users/@me/stats".to_string(), None),
        (
            Method::GET,
            format!("/channels/{channel_id}/echo-stats"),
            None,
        ),
        (Method::GET, format!("/guilds/{guild_id}/echo-stats"), None),
        (
            Method::POST,
            "/companion/ask".to_string(),
            Some(json!({ "question": "Bonjour ?" })),
        ),
        (
            Method::POST,
            "/companion/recap".to_string(),
            Some(json!({ "channel_id": channel_id })),
        ),
        (Method::GET, "/companion/status".to_string(), None),
        (Method::GET, "/admin/companion-ai".to_string(), None),
        (
            Method::PATCH,
            "/admin/companion-ai".to_string(),
            Some(json!({ "enabled": false })),
        ),
    ] {
        let (status, _) = server
            .raw(method.clone(), &path, Some(&alice.authorization), body)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let (status, instance) = server.get("/instance/status", &alice).await;
    assert_eq!(status, StatusCode::OK, "{instance}");
    assert_eq!(instance["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(instance["ask_enabled"], false);
    let (status, joined) = server
        .get(
            &format!("/guilds/{guild_id}/members/{}/joined", alice.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert!(joined["joined_at"].as_i64().is_some_and(|at| at > 0));
    let (status, changelog) = server.get("/system/changelog", &alice).await;
    assert_eq!(status, StatusCode::OK, "{changelog}");
    assert_eq!(changelog["current_version"], env!("CARGO_PKG_VERSION"));
    let (status, export) = server.get("/users/@me/export", &bob).await;
    assert_eq!(status, StatusCode::OK, "{export}");
    assert!(export.get("account").is_some(), "{export}");
    assert_eq!(
        export.get("echo"),
        None,
        "the export has no companion section"
    );
    let (status, sent) = server
        .post(
            &format!("/channels/{channel_id}/messages"),
            &alice,
            json!({ "content": format!("<@{}> bonjour", bob.id) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    for table in ["user_afk", "user_afk_mentions", "user_voice_stats"] {
        let present: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE name = ?")
            .bind(table)
            .fetch_one(&server.state.db.pool)
            .await
            .expect("sqlite_master");
        assert_eq!(present, 0, "{table}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn the_official_bot_joins_new_servers_with_minimal_rights_and_never_returns_after_removal() {
    let server = spawn_server("servers").await;
    let alice = server.register("alice_servers_j51d").await;
    let bob = server.register("bob_servers_j51d").await;
    let nex = server.provision().await.expect("Nex provisioned");
    let guild_id = server.create_guild(&alice, "Atelier").await;
    let permissions = server
        .bot_role_permissions(&alice, guild_id, nex.account.id)
        .await
        .expect("Nex joined a new server");
    assert_eq!(permissions, OFFICIAL_ROLE);
    assert_eq!(permissions & ADMINISTRATOR, 0);
    let (status, audit) = server
        .get(&format!("/guilds/{guild_id}/audit-logs"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert!(audit.to_string().contains(&nex.account.id.to_string()));

    let (status, kicked) = server
        .delete(
            &format!("/guilds/{guild_id}/members/{}", nex.account.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kicked}");
    assert!(official_repo::opted_out(&server.state.db.pool, guild_id)
        .await
        .expect("opt-out read"));
    assert!(server.provision().await.is_some());
    official_bot::welcome(&server.state, guild_id).await;
    assert_eq!(
        server
            .bot_role_permissions(&alice, guild_id, nex.account.id)
            .await,
        None,
        "a removed official bot is never added back on its own"
    );

    let other = server.create_guild(&bob, "Grenier").await;
    assert_eq!(
        server
            .bot_role_permissions(&bob, other, nex.account.id)
            .await,
        Some(OFFICIAL_ROLE),
        "an opt-out is kept per server"
    );

    let (status, reinstalled) = server
        .post(
            &format!("/applications/{}/install", nex.application_id),
            &alice,
            json!({ "guild_id": guild_id, "permissions": VIEW_CHANNEL | SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reinstalled}");
    assert!(!official_repo::opted_out(&server.state.db.pool, guild_id)
        .await
        .expect("opt-out read"));
    assert_eq!(
        server
            .bot_role_permissions(&alice, guild_id, nex.account.id)
            .await,
        Some(VIEW_CHANNEL | SEND_MESSAGES),
        "the owner chooses the rights of a manual reinstall"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn the_official_bot_answers_slash_commands_with_rich_replies_in_direct_messages() {
    let server = spawn_server("dms").await;
    let alice = server.register("alice_dms_j51d").await;
    let nex = server.provision().await.expect("Nex provisioned");
    let (mut nex_socket, nex_ready) = open_gateway_ready(&server, &nex.account.token).await;
    assert_eq!(nex_ready["user"]["official"], true, "{nex_ready}");
    assert_eq!(nex_ready["user"]["bot"], true);
    let (mut alice_socket, alice_ready) = open_gateway_ready(&server, &alice.token).await;
    assert!(
        alice_ready["user"].get("official").is_none(),
        "{alice_ready}"
    );
    let (status, opened) = server
        .post(
            "/users/@me/channels",
            &alice,
            json!({ "recipient_id": nex.account.id }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a member opens a conversation with the official bot without a shared server: {opened}"
    );
    let dm_id = opened["id"].snowflake().expect("dm id");

    let (status, registered) = server
        .put(
            &format!("/applications/{}/commands", nex.application_id),
            &nex.account,
            json!([
                { "name": "aide", "description": "Aide de Nex", "contexts": ["guild", "bot_dm"] },
                { "name": "serveur", "description": "Seulement dans un serveur" }
            ]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    let aide = command_id(&registered, "aide");
    let serveur = command_id(&registered, "serveur");
    let (status, listed) = server.get(&format!("/dms/{dm_id}/commands"), &alice).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(names(&listed), vec!["aide".to_string()]);

    let (status, said) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "bonjour Nex" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{said}");
    dispatch_where(&mut nex_socket, "DM_MESSAGE_CREATE", |data| {
        data["message"]["content"] == "bonjour Nex"
    })
    .await;

    let (status, refused) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "command", "channel_id": dm_id, "command_id": serveur }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, accepted) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "command", "channel_id": dm_id, "command_id": aide }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let created = dispatch_where(&mut nex_socket, "INTERACTION_CREATE", |data| {
        data["data"]["name"] == "aide"
    })
    .await;
    assert_eq!(created["context"], "bot_dm");
    assert_eq!(created["dm_id"].snowflake(), Some(dm_id));
    assert_eq!(created["channel_id"].snowflake(), Some(dm_id));
    assert_eq!(created.get("guild_id"), None);
    let (status, replied) = answer(
        &server,
        &created,
        json!({ "type": "channel_message", "data": {
            "content": "Voici l’aide.",
            "embeds": [{ "title": "Aide de Nex", "description": "Toutes les commandes" }],
            "components": [{ "components": [
                { "type": "button", "style": "primary", "label": "Suite", "custom_id": "suite" }
            ] }]
        } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{replied}");
    let delivered = dispatch_where(&mut alice_socket, "DM_MESSAGE_CREATE", |data| {
        data["message"]["content"] == "Voici l’aide."
    })
    .await;
    let help_id = delivered["message"]["id"].snowflake().expect("reply id");
    assert_eq!(
        delivered["message"]["app"]["embeds"][0]["title"],
        "Aide de Nex"
    );
    assert_eq!(
        delivered["message"]["app"]["components"][0]["components"][0]["custom_id"],
        "suite"
    );
    assert_eq!(delivered["message"]["app"]["interaction"]["name"], "aide");

    let (status, history) = server.get(&format!("/dms/{dm_id}/messages"), &alice).await;
    assert_eq!(status, StatusCode::OK, "{history}");
    let stored = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["id"].snowflake() == Some(help_id))
        .cloned()
        .expect("the rich reply survives a reload");
    assert_eq!(stored["app"]["embeds"][0]["title"], "Aide de Nex");

    let (status, pressed) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "component", "channel_id": dm_id, "message_id": help_id, "custom_id": "suite" }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{pressed}");
    let press = dispatch_where(&mut nex_socket, "INTERACTION_CREATE", |data| {
        data["data"]["custom_id"] == "suite"
    })
    .await;
    assert_eq!(press["context"], "bot_dm");
    let (status, modal) = answer(
        &server,
        &press,
        json!({ "type": "modal", "data": {
            "custom_id": "avis",
            "title": "Votre avis",
            "components": [{ "custom_id": "texte", "label": "Texte", "style": "short" }]
        } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{modal}");
    let shown = dispatch_where(&mut alice_socket, "INTERACTION_MODAL_CREATE", |data| {
        data["custom_id"] == "avis"
    })
    .await;
    assert_eq!(shown.get("guild_id"), None);
    let (status, submitted) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "modal_submit", "modal_id": shown["id"], "values": [
                { "custom_id": "texte", "value": "Très clair" }
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{submitted}");
    let submission = dispatch_where(&mut nex_socket, "INTERACTION_CREATE", |data| {
        data["data"]["type"] == "modal_submit"
    })
    .await;
    assert_eq!(submission["data"]["fields"][0]["value"], "Très clair");
    let (status, thanked) = answer(
        &server,
        &submission,
        json!({ "type": "channel_message", "data": { "content": "Merci, c’est noté.", "ephemeral": true } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{thanked}");
    let whisper = dispatch_where(&mut alice_socket, "DM_MESSAGE_CREATE", |data| {
        data["message"]["content"] == "Merci, c’est noté."
    })
    .await;
    assert_eq!(whisper["message"]["app"]["ephemeral"], true);

    let (status, _) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "command", "channel_id": dm_id, "command_id": aide }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let slow = dispatch_where(&mut nex_socket, "INTERACTION_CREATE", |data| {
        data["data"]["name"] == "aide"
    })
    .await;
    let (status, deferred) = answer(
        &server,
        &slow,
        json!({ "type": "deferred_channel_message" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{deferred}");
    let (status, edited) = server
        .raw(
            Method::PATCH,
            &interaction_path(&slow, "messages/@original"),
            None,
            Some(json!({ "content": "Résultat prêt", "embeds": [{ "title": "Fin" }] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    let update = dispatch_where(&mut alice_socket, "DM_MESSAGE_UPDATE", |data| {
        data["content"] == "Résultat prêt" || data["message"]["content"] == "Résultat prêt"
    })
    .await;
    assert!(update.to_string().contains("\"Fin\""), "{update}");

    let (status, sent) = server
        .upload(
            &format!("/dms/{dm_id}/messages"),
            &nex.account,
            &json!({
                "content": "Votre carte",
                "embeds": [{ "title": "Carte", "image": { "url": "attachment://carte.png" } }],
                "attachments": [{ "id": 0, "description": "Une carte de membre" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    assert_eq!(sent["attachments"][0]["filename"], "carte.png");
    assert_eq!(sent["app"]["embeds"][0]["title"], "Carte");
    server.cleanup().await;
}

#[tokio::test]
async fn third_party_bots_keep_plain_text_direct_messages_and_no_direct_commands() {
    let server = spawn_server("third").await;
    let alice = server.register("alice_third_j51d").await;
    let server_guild = server.create_guild(&alice, "Tiers").await;
    let robot = server.create_bot(&alice, "Messager").await;
    let (status, installed) = server
        .post(
            &format!("/applications/{}/install", robot.application_id),
            &alice,
            json!({ "guild_id": server_guild, "permissions": VIEW_CHANNEL | SEND_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let (status, _) = server
        .put(
            &format!("/applications/{}/intents", robot.application_id),
            &alice,
            json!({ "intents": INTENT_GUILDS | INTENT_DIRECT_MESSAGES }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, opened) = server
        .post(
            "/users/@me/channels",
            &robot.account,
            json!({ "recipient_id": alice.id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{opened}");
    let dm_id = opened["id"].snowflake().expect("dm id");
    let (status, rich) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &robot.account,
            json!({ "content": "Carte", "embeds": [{ "title": "Interdit" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{rich}");
    assert!(rich.to_string().contains(PLAIN_TEXT_ONLY), "{rich}");
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    let (status, plain) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &robot.account,
            json!({ "content": "Bonjour" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{plain}");
    let (status, replied) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "merci" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{replied}");
    assert_eq!(replied["code"], 40048);
    let (robot_socket, robot_ready) = open_gateway_ready(&server, &robot.account.token).await;
    assert_eq!(robot_ready["user"]["bot"], true);
    assert!(
        robot_ready["user"].get("official").is_none(),
        "{robot_ready}"
    );
    drop(robot_socket);
    let (status, direct) = server
        .put(
            &format!("/applications/{}/commands", robot.application_id),
            &robot.account,
            json!([{ "name": "aide", "description": "Aide", "contexts": ["bot_dm"] }]),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{direct}");
    assert_eq!(direct["code"], 40048);
    let (status, registered) = server
        .put(
            &format!(
                "/applications/{}/commands?guild_id={server_guild}",
                robot.application_id
            ),
            &robot.account,
            json!([{ "name": "ping", "description": "Pong" }]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    let ping = command_id(&registered, "ping");
    let (status, listed) = server.get(&format!("/dms/{dm_id}/commands"), &alice).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed, json!([]));
    let (status, refused) = server
        .post(
            "/interactions",
            &alice,
            json!({ "type": "command", "channel_id": dm_id, "command_id": ping }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], 40048);
    let (status, guild_scoped) = server
        .put(
            &format!(
                "/applications/{}/commands?guild_id={server_guild}",
                robot.application_id
            ),
            &robot.account,
            json!([{ "name": "ping", "description": "Pong", "contexts": ["guild", "bot_dm"] }]),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{guild_scoped}");
    server.cleanup().await;
}

#[tokio::test]
async fn the_error_counter_is_flushed_on_shutdown() {
    let server = spawn_server("flush").await;
    for _ in 0..3 {
        rcord_server::metrics::server_error();
    }
    rcord_server::app::wind_down(&server.state, None).await;
    let stored = rcord_db::repos::notices::take_server_errors(&server.state.db.pool)
        .await
        .expect("stored counter");
    assert!(stored >= 3, "{stored}");
    server.cleanup().await;
}

const FAKE_NEX: &str = r#"import os
import pathlib
import sys

here = pathlib.Path.cwd()
runs = here / "runs.txt"
count = len(runs.read_text().splitlines()) + 1 if runs.exists() else 1
expected = (here / "expected.txt").read_text()
line = " ".join([
    str(count),
    os.environ.get("RCORD_URL", "-"),
    str(os.environ.get("RCORD_BOT_TOKEN") == expected),
    os.environ.get("NEX_SUPERVISED", "-"),
    str(len(sys.argv)),
    str("RCORD_DATABASE_URL" in os.environ),
])
with runs.open("a") as handle:
    handle.write(line + "\n")
if count == 1:
    sys.exit(3)
sys.stdin.read()
(here / "stopped.txt").write_text("ok")
"#;

#[tokio::test]
async fn the_supervisor_restarts_the_bot_and_stops_it_cleanly() {
    let root = scratch("supervisor");
    let nex_dir = root.join("nex-rcord");
    let package = nex_dir.join("nex_rcord");
    std::fs::create_dir_all(&package).expect("package folder");
    std::fs::write(package.join("__init__.py"), "").expect("init");
    std::fs::write(package.join("__main__.py"), FAKE_NEX).expect("main");
    std::fs::write(nex_dir.join("expected.txt"), "jeton-officiel-de-test").expect("expected");
    official_bot::write_token(&root, "jeton-officiel-de-test").expect("token");
    assert_eq!(
        supervisor::nex_dir(Some(nex_dir.clone()), &root, None),
        Some(nex_dir.clone())
    );
    let python = supervisor::find_python(&nex_dir, None)
        .await
        .expect("a Python 3.11 or later is installed");
    let running = Supervisor::start(Plan {
        python,
        nex_dir: nex_dir.clone(),
        url: supervisor::local_url(SocketAddr::from(([0, 0, 0, 0], 8099))),
        data_dir: root.clone(),
    });
    let runs = nex_dir.join("runs.txt");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let lines = std::fs::read_to_string(&runs)
            .map(|text| text.lines().count())
            .unwrap_or_default();
        if lines >= 2 {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the bot was not restarted after its exit"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    running.stop().await;
    let lines: Vec<String> = std::fs::read_to_string(&runs)
        .expect("runs")
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    for (index, line) in lines.iter().enumerate() {
        assert_eq!(
            line,
            &format!("{} http://127.0.0.1:8099 True 1 1 False", index + 1),
            "the token travels only through the environment"
        );
    }
    assert_eq!(
        std::fs::read_to_string(nex_dir.join("stopped.txt")).ok(),
        Some("ok".to_string()),
        "the bot stops on its own when the server closes its input"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn the_official_bot_respects_blocks_and_closed_direct_messages() {
    let server = spawn_server("privacy").await;
    let bob = server.register("bob_privacy_j51d").await;
    let carol = server.register("carol_privacy_j51d").await;
    let nex = server.provision().await.expect("Nex provisioned");
    server.create_guild(&bob, "Salon de Bob").await;
    server.create_guild(&carol, "Salon de Carol").await;
    let (mut nex_socket, _) = open_gateway_ready(&server, &nex.account.token).await;
    let (status, registered) = server
        .put(
            &format!("/applications/{}/commands", nex.application_id),
            &nex.account,
            json!([{ "name": "calc", "description": "Calculatrice", "contexts": ["guild", "bot_dm"] }]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    let calc = command_id(&registered, "calc");

    let (status, closed) = server
        .raw(
            Method::PATCH,
            "/users/@me/settings",
            Some(&bob.authorization),
            Some(json!({ "ui": { "dm_privacy": "friends_only" } })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    let (status, refused) = server
        .post(
            "/users/@me/channels",
            &nex.account,
            json!({ "recipient_id": bob.id }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], 40108);
    let (status, opened) = server
        .post(
            "/users/@me/channels",
            &bob,
            json!({ "recipient_id": nex.account.id }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a member whose direct messages are closed still writes to the official bot: {opened}"
    );
    let bob_dm = opened["id"].snowflake().expect("dm id");
    let (status, unsolicited) = server
        .post(
            &format!("/dms/{bob_dm}/messages"),
            &nex.account,
            json!({ "content": "Votre minuteur a sonné" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{unsolicited}");
    assert_eq!(unsolicited["code"], 40108);
    let (status, accepted) = server
        .post(
            "/interactions",
            &bob,
            json!({ "type": "command", "channel_id": bob_dm, "command_id": calc }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let asked = dispatch_where(&mut nex_socket, "INTERACTION_CREATE", |data| {
        data["dm_id"].snowflake() == Some(bob_dm)
    })
    .await;
    let (status, replied) = answer(
        &server,
        &asked,
        json!({ "type": "channel_message", "data": { "content": "= 42" } }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the official bot still answers a command the member ran: {replied}"
    );

    let (status, carol_opened) = server
        .post(
            "/users/@me/channels",
            &carol,
            json!({ "recipient_id": nex.account.id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{carol_opened}");
    let carol_dm = carol_opened["id"].snowflake().expect("dm id");
    let (status, blocked) = server
        .raw(
            Method::PUT,
            &format!("/friends/{}/block", nex.account.id),
            Some(&carol.authorization),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{blocked}");
    let attempts = [
        server
            .post(
                &format!("/dms/{carol_dm}/messages"),
                &nex.account,
                json!({ "content": "Bonjour" }),
            )
            .await,
        server
            .post(
                "/users/@me/channels",
                &nex.account,
                json!({ "recipient_id": carol.id }),
            )
            .await,
        server
            .post(
                "/interactions",
                &carol,
                json!({ "type": "command", "channel_id": carol_dm, "command_id": calc }),
            )
            .await,
    ];
    for (index, (status, refused)) in attempts.into_iter().enumerate() {
        assert_eq!(status, StatusCode::FORBIDDEN, "{index}: {refused}");
        assert_eq!(refused["code"], 40107, "{index}: {refused}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn an_owner_raises_the_official_role_and_a_restart_keeps_it() {
    let server = spawn_server("raised").await;
    let alice = server.register("alice_raised_j51d").await;
    let nex = server.provision().await.expect("Nex provisioned");
    let guild_id = server.create_guild(&alice, "Atelier").await;
    let (status, assigned) = server
        .get(&format!("/guilds/{guild_id}/member-roles"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{assigned}");
    let role_id = assigned
        .as_array()
        .expect("member roles")
        .iter()
        .find(|entry| entry["user_id"].snowflake() == Some(nex.account.id))
        .and_then(|entry| entry["role_ids"][0].snowflake())
        .expect("Nex holds its dedicated role");
    let raised = OFFICIAL_ROLE | MANAGE_MESSAGES;
    let (status, updated) = server
        .raw(
            Method::PATCH,
            &format!("/guilds/{guild_id}/roles/{role_id}"),
            Some(&alice.authorization),
            Some(json!({ "permissions": raised })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert!(server.provision().await.is_some());
    official_bot::welcome(&server.state, guild_id).await;
    assert_eq!(
        server
            .bot_role_permissions(&alice, guild_id, nex.account.id)
            .await,
        Some(raised),
        "a restart never takes back the rights the owner granted"
    );
    server.cleanup().await;
}

const SIGNALLED_NEX: &str = r#"import os
import pathlib
import sys

here = pathlib.Path.cwd()
with (here / "runs.txt").open("a") as handle:
    handle.write(str(os.getpid()) + "\n")
sys.stdin.read()
(here / "stopped.txt").write_text("ok")
"#;

fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .expect("free port")
        .port()
}

#[cfg_attr(not(unix), allow(dead_code))]
async fn stopped_by_signal(signal: &str) {
    let root = scratch(&format!("signal-{}", signal.to_lowercase()));
    let nex_dir = root.join("nex-rcord");
    let package = nex_dir.join("nex_rcord");
    std::fs::create_dir_all(&package).expect("package folder");
    std::fs::write(package.join("__init__.py"), "").expect("init");
    std::fs::write(package.join("__main__.py"), SIGNALLED_NEX).expect("main");
    let log = root.join("server.log");
    let output = std::fs::File::create(&log).expect("server log");
    let errors = output.try_clone().expect("server log");
    let port = free_port();
    let mut server = std::process::Command::new(env!("CARGO_BIN_EXE_rcord-server"))
        .current_dir(&root)
        .env(
            "DATABASE_URL",
            format!(
                "sqlite://{}?mode=rwc",
                root.join("rcord.db").to_string_lossy().replace('\\', "/")
            ),
        )
        .env("RCORD_DATA_DIR", &root)
        .env("RCORD_HTTP_BIND", format!("127.0.0.1:{port}"))
        .env("RCORD_VOICE_TOKEN_SECRET", SECRET)
        .env("RCORD_VOICE_CONTROL_ADDR", "")
        .env("RCORD_OFFICIAL_BOT_PROVISION", "1")
        .env("RCORD_OFFICIAL_BOT_AUTOSTART", "1")
        .env("RCORD_NEX_DIR", &nex_dir)
        .env("RUST_LOG", "info")
        .env_remove("NEX_PYTHON")
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors)
        .spawn()
        .expect("rcord-server starts");
    let journal = || std::fs::read_to_string(&log).unwrap_or_default();
    let client = Client::new();
    let runs = nex_dir.join("runs.txt");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let healthy = client
            .get(format!("http://127.0.0.1:{port}/health"))
            .send()
            .await
            .is_ok_and(|response| response.status().is_success());
        if healthy && runs.is_file() {
            break;
        }
        assert!(
            server.try_wait().expect("server status").is_none(),
            "rcord-server exited early: {}",
            journal()
        );
        assert!(
            tokio::time::Instant::now() < deadline,
            "rcord-server did not launch its official bot: {}",
            journal()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let sent = std::process::Command::new("kill")
        .arg(format!("-{signal}"))
        .arg(server.id().to_string())
        .status()
        .expect("kill");
    assert!(sent.success());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let exit = loop {
        if let Some(exit) = server.try_wait().expect("server status") {
            break exit;
        }
        if tokio::time::Instant::now() >= deadline {
            let _ = server.kill();
            panic!("rcord-server ignored SIG{signal}: {}", journal());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(exit.success(), "{exit:?}: {}", journal());
    assert_eq!(
        std::fs::read_to_string(nex_dir.join("stopped.txt")).ok(),
        Some("ok".to_string()),
        "the official bot stops on its own when rcord-server stops: {}",
        journal()
    );
    assert_eq!(
        std::fs::read_to_string(&runs)
            .expect("runs")
            .lines()
            .count(),
        1,
        "the official bot is never relaunched while rcord-server stops: {}",
        journal()
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[tokio::test]
async fn rcord_server_stops_its_official_bot_cleanly_on_sigterm_and_sigint() {
    stopped_by_signal("TERM").await;
    stopped_by_signal("INT").await;
}
