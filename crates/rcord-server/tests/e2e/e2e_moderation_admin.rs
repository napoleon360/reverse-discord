use crate::common;

use futures_util::{SinkExt, StreamExt};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use rcord_db::repos::instance;
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::instance_ai::InstanceAiSettings;
use rcord_proto::Permissions;
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::Config;
use rcord_server::maintenance;
use rcord_server::state::AppState;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_INVALID_SESSION: u64 = 9;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "correct horse battery";
const TOTP_KEY: &str = "j34 moderation admin totp sealing key 0123456789abcdef";
const BOUNDARY: &str = "rcord-j5-boundary-41c7";
const THUMBS_UP: &str = "👍";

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
    files: PathBuf,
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
        "rcord-e2e-j5-{label}-{}-{stamp}",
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

async fn spawn_server() -> TestServer {
    spawn_server_on(false).await
}

async fn spawn_server_on(file_database: bool) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(&format!("w{worker}"));
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let database_url = if file_database {
        file_url(&files.join("rcord.db"))
    } else {
        "sqlite::memory:".to_string()
    };
    let config = config_in(&files, &database_url);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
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
        state,
    }
}

fn multipart(fields: &[(&str, String)], file: Option<(&str, &str, &[u8])>) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        let part = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        );
        body.extend_from_slice(part.as_bytes());
    }
    if let Some((filename, content_type, bytes)) = file {
        let head = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        );
        body.extend_from_slice(head.as_bytes());
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let picture = DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        Rgb([(x % 256) as u8, (y % 256) as u8, 90])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, ImageFormat::Jpeg)
        .expect("jpeg");
    cursor.into_inner()
}

fn percent_encoded(raw: &str) -> String {
    raw.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn anonymous(&self, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
        let response = self
            .client
            .request(method, self.url(path))
            .json(&body)
            .send()
            .await
            .expect("anonymous request");
        let status = response.status();
        let text = response.text().await.expect("anonymous body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn try_register(&self, username: &str, invite_code: Option<&str>) -> (StatusCode, Value) {
        let mut body = json!({ "username": username, "password": PASSWORD });
        if let Some(code) = invite_code {
            body["invite_code"] = json!(code);
        }
        self.anonymous(Method::POST, "/auth/register", body).await
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self.try_register(username, None).await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn login(&self, username: &str, password: &str) -> (StatusCode, Value) {
        self.anonymous(
            Method::POST,
            "/auth/login",
            json!({ "username": username, "password": password }),
        )
        .await
    }

    async fn session(&self, username: &str, id: Snowflake) -> Account {
        let (status, body) = self.login(username, PASSWORD).await;
        assert_eq!(status, StatusCode::OK, "login {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id,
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
            .bearer_auth(&account.token);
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
        self.call(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    async fn post_empty(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, None).await
    }

    async fn put(&self, path: &str, account: &Account, body: Option<Value>) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, body).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn delete(
        &self,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, body).await
    }

    async fn form(&self, path: &str, account: &Account, body: Vec<u8>) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url(path))
            .bearer_auth(&account.token)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(body)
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

    async fn upload(
        &self,
        account: &Account,
        channel_id: Snowflake,
        bytes: &[u8],
    ) -> (StatusCode, Value) {
        let fields = [("channel_id", channel_id.to_string())];
        self.form(
            "/uploads",
            account,
            multipart(
                &fields,
                Some(("notes.bin", "application/octet-stream", bytes)),
            ),
        )
        .await
    }

    async fn create_guild(&self, owner: &Account, name: &str) -> (Snowflake, String) {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "guild: {guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK);
        (guild_id, invite["code"].as_str().expect("code").to_string())
    }

    async fn join(&self, account: &Account, code: &str) -> StatusCode {
        self.post_empty(&format!("/invites/{code}"), account)
            .await
            .0
    }

    async fn channel_of_kind(
        &self,
        account: &Account,
        guild_id: Snowflake,
        kind: &str,
    ) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK);
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == kind)
            .and_then(|channel| channel["id"].snowflake())
            .expect("channel of kind")
    }

    async fn role(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        position: i32,
        permissions: Permissions,
        holders: &[&Account],
    ) -> Snowflake {
        let (status, role) = self
            .post(
                &format!("/guilds/{guild_id}/roles"),
                owner,
                json!({ "name": name, "position": position, "permissions": permissions.bits() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "role: {role}");
        let role_id = role["id"].snowflake().expect("role id");
        for holder in holders {
            let (status, _) = self
                .put(
                    &format!("/guilds/{guild_id}/members/{}/roles/{role_id}", holder.id),
                    owner,
                    None,
                )
                .await;
            assert_eq!(status, StatusCode::OK);
        }
        role_id
    }

    async fn say(
        &self,
        author: &Account,
        channel_id: Snowflake,
        content: &str,
    ) -> (StatusCode, Value) {
        self.post(
            &format!("/channels/{channel_id}/messages"),
            author,
            json!({ "content": content }),
        )
        .await
    }

    async fn said(&self, author: &Account, channel_id: Snowflake, content: &str) -> Snowflake {
        let (status, message) = self.say(author, channel_id, content).await;
        assert_eq!(status, StatusCode::OK, "message: {message}");
        message["id"].snowflake().expect("message id")
    }

    async fn audit(&self, account: &Account, guild_id: Snowflake, query: &str) -> Value {
        let (status, page) = self
            .get(&format!("/guilds/{guild_id}/audit-logs{query}"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "audit log: {page}");
        page
    }

    async fn promote(&self, username: &str, account: &Account) {
        let promoted = maintenance::set_instance_admin(&self.state.db.pool, username, true)
            .await
            .expect("promotion");
        assert!(promoted.is_some(), "{username} promoted");
        common::arm_admin(&self.client, &self.url(""), &account.token, PASSWORD).await;
    }

    fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.files);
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

async fn next_matching(socket: &mut Socket, event: &str, wanted: impl Fn(&Value) -> bool) -> Value {
    loop {
        let data = next_dispatch(socket, event).await;
        if wanted(&data) {
            return data;
        }
    }
}

async fn invalidated(socket: &mut Socket) {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_INVALID_SESSION {
            return;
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

fn actions(page: &Value) -> Vec<String> {
    page["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter_map(|entry| entry["action_type"].as_str().map(str::to_string))
        .collect()
}

fn message_ids(list: &Value) -> Vec<Snowflake> {
    list.as_array()
        .expect("messages")
        .iter()
        .filter_map(|message| message["id"].snowflake())
        .collect()
}

#[tokio::test]
async fn kicks_and_bans_follow_the_hierarchy_purge_messages_and_block_invites() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let (guild_id, code) = server.create_guild(&alice, "Quartier").await;
    for guest in [&bob, &carol, &dave] {
        assert_eq!(server.join(guest, &code).await, StatusCode::OK);
    }
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    server
        .role(
            &alice,
            guild_id,
            "Modération",
            2,
            Permissions::KICK_MEMBERS | Permissions::BAN_MEMBERS | Permissions::VIEW_AUDIT_LOG,
            &[&carol],
        )
        .await;
    let (mut alice_socket, _) = connect_as(&server, &alice).await;
    let (mut carol_socket, _) = connect_as(&server, &carol).await;
    let (mut dave_socket, _) = connect_as(&server, &dave).await;

    let kick = |target: Snowflake| format!("/guilds/{guild_id}/members/{target}");
    assert_eq!(
        server.delete(&kick(dave.id), &bob, None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server.delete(&kick(carol.id), &carol, None).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server.delete(&kick(alice.id), &carol, None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, body) = server
        .delete(
            &kick(dave.id),
            &carol,
            Some(json!({ "reason": "  hors sujet  " })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "kick: {body}");
    let gone = next_dispatch(&mut dave_socket, "GUILD_DELETE").await;
    assert_eq!(gone["id"].snowflake(), Some(guild_id));
    let removed = next_dispatch(&mut alice_socket, "GUILD_MEMBER_REMOVE").await;
    assert_eq!(removed["user_id"].snowflake(), Some(dave.id));
    let logged = next_matching(&mut carol_socket, "AUDIT_LOG_ENTRY_CREATE", |entry| {
        entry["action_type"] == "member_kick"
    })
    .await;
    assert_eq!(logged["target_id"].snowflake(), Some(dave.id));
    assert_eq!(logged["actor_id"].snowflake(), Some(carol.id));
    assert_eq!(logged["reason"], "hors sujet");
    let (_, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &alice)
        .await;
    assert!(!members.to_string().contains(&format!("\"{}\"", dave.id)));
    assert_eq!(
        server.delete(&kick(dave.id), &carol, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.join(&dave, &code).await, StatusCode::OK);

    let first = server.said(&bob, general, "pub 1").await;
    let second = server.said(&bob, general, "pub 2").await;
    let kept = server.said(&alice, general, "bienvenue").await;
    let ban = |target: Snowflake| format!("/guilds/{guild_id}/bans/{target}");
    assert_eq!(
        server
            .put(
                &ban(bob.id),
                &carol,
                Some(json!({ "delete_message_seconds": 604_801 }))
            )
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server.put(&ban(bob.id), &dave, None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server.put(&ban(alice.id), &carol, None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, banned) = server
        .put(
            &ban(bob.id),
            &carol,
            Some(json!({ "reason": "publicité", "delete_message_seconds": 3600 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "ban: {banned}");
    assert_eq!(banned["user"]["username"], "bob");
    assert_eq!(banned["moderator_id"].snowflake(), Some(carol.id));
    let bulk = next_dispatch(&mut alice_socket, "MESSAGE_DELETE_BULK").await;
    let mut purged: Vec<Snowflake> = bulk["ids"]
        .as_array()
        .expect("ids")
        .iter()
        .filter_map(JsonId::snowflake)
        .collect();
    purged.sort();
    assert_eq!(purged, [first, second]);
    let ban_event = next_dispatch(&mut alice_socket, "GUILD_BAN_ADD").await;
    assert_eq!(ban_event["user"]["id"].snowflake(), Some(bob.id));
    let (_, history) = server
        .get(&format!("/channels/{general}/messages"), &alice)
        .await;
    assert_eq!(message_ids(&history), [kept]);
    let (status, listed) = server
        .get(&format!("/guilds/{guild_id}/bans"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed[0]["reason"], "publicité");
    assert_eq!(
        server
            .get(&format!("/guilds/{guild_id}/bans"), &dave)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .get(&format!("/guilds/{guild_id}/bans"), &bob)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.join(&bob, &code).await, StatusCode::FORBIDDEN);
    assert_eq!(
        server
            .post_empty(&format!("/invites/{code}/accept"), &bob)
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    server
        .role(
            &alice,
            guild_id,
            "Ancien",
            5,
            Permissions::empty(),
            &[&dave],
        )
        .await;
    assert_eq!(
        server.put(&ban(dave.id), &carol, None).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, outsider) = server.put(&ban(erin.id), &carol, None).await;
    assert_eq!(status, StatusCode::OK, "outsider ban: {outsider}");
    assert_eq!(server.join(&erin, &code).await, StatusCode::FORBIDDEN);
    assert_eq!(
        server
            .put(&ban(Snowflake::from_u64(424_242)), &carol, None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let (status, _) = server
        .delete(
            &ban(bob.id),
            &carol,
            Some(json!({ "reason": "seconde chance" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let lifted = next_dispatch(&mut alice_socket, "GUILD_BAN_REMOVE").await;
    assert_eq!(lifted["user"]["id"].snowflake(), Some(bob.id));
    assert_eq!(
        server.delete(&ban(bob.id), &carol, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.join(&bob, &code).await, StatusCode::OK);

    let page = server.audit(&alice, guild_id, "").await;
    let listed = actions(&page);
    for expected in [
        "member_kick",
        "member_ban_add",
        "member_ban_remove",
        "role_create",
        "member_role_update",
    ] {
        assert!(
            listed.iter().any(|action| action == expected),
            "{expected} in {listed:?}"
        );
    }
    let bans = server
        .audit(&alice, guild_id, "?action_type=member_ban_add")
        .await;
    assert_eq!(actions(&bans), ["member_ban_add", "member_ban_add"]);
    let bob_ban = bans["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|entry| entry["target_id"].snowflake() == Some(bob.id))
        .expect("bob ban entry");
    assert_eq!(bob_ban["changes"]["deleted_messages"], 2);
    assert_eq!(bob_ban["reason"], "publicité");
    let by_carol = server
        .audit(&alice, guild_id, &format!("?actor_id={}", carol.id))
        .await;
    assert!(actions(&by_carol)
        .iter()
        .all(|action| action.starts_with("member_")));
    assert!(by_carol["users"].to_string().contains("\"bob\""));
    let newest = page["entries"][0]["id"]
        .as_str()
        .expect("newest id")
        .to_string();
    let older = server
        .audit(&alice, guild_id, &format!("?before={newest}&limit=2"))
        .await;
    assert_eq!(actions(&older).len(), 2);
    assert_eq!(
        server
            .get(&format!("/guilds/{guild_id}/audit-logs"), &dave)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    server.cleanup();
}

#[tokio::test]
async fn timeouts_silence_members_and_every_moderation_action_is_audited() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let (guild_id, code) = server.create_guild(&alice, "Atelier").await;
    for guest in [&bob, &carol] {
        assert_eq!(server.join(guest, &code).await, StatusCode::OK);
    }
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let lobby = server.channel_of_kind(&alice, guild_id, "voice").await;
    server
        .role(
            &alice,
            guild_id,
            "Garde",
            1,
            Permissions::MODERATE_MEMBERS,
            &[&carol],
        )
        .await;
    let message = server.said(&alice, general, "à réagir").await;
    let earlier = server.said(&bob, general, "avant l'exclusion").await;
    let (status, _) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id, "channel_id": lobby }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (mut alice_socket, _) = connect_as(&server, &alice).await;

    let member = |target: Snowflake| format!("/guilds/{guild_id}/members/{target}");
    let now = unix_now();
    for invalid in [
        json!({}),
        json!({ "communication_disabled_until": now - 10 }),
        json!({ "communication_disabled_until": now + 29 * 24 * 3600 }),
    ] {
        assert_eq!(
            server.patch(&member(bob.id), &carol, invalid).await.0,
            StatusCode::BAD_REQUEST
        );
    }
    let until = now + 600;
    assert_eq!(
        server
            .patch(
                &member(alice.id),
                &carol,
                json!({ "communication_disabled_until": until })
            )
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .patch(
                &member(carol.id),
                &carol,
                json!({ "communication_disabled_until": until })
            )
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server
            .patch(
                &member(carol.id),
                &bob,
                json!({ "communication_disabled_until": until })
            )
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, updated) = server
        .patch(
            &member(bob.id),
            &carol,
            json!({ "communication_disabled_until": until, "reason": "calme-toi" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "timeout: {updated}");
    assert_eq!(updated["communication_disabled_until"], until);
    let voice_left = next_matching(&mut alice_socket, "VOICE_STATE_UPDATE", |state| {
        state["user_id"].snowflake() == Some(bob.id) && state["channel_id"].is_null()
    })
    .await;
    assert_eq!(voice_left["guild_id"].snowflake(), Some(guild_id));
    let announced = next_matching(&mut alice_socket, "GUILD_MEMBER_UPDATE", |update| {
        update["user_id"].snowflake() == Some(bob.id)
    })
    .await;
    assert_eq!(announced["communication_disabled_until"], until);

    assert_eq!(
        server.say(&bob, general, "je parle").await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .patch(
                &format!("/channels/{general}/messages/{earlier}"),
                &bob,
                json!({ "content": "réécrit pendant l'exclusion" }),
            )
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let reaction = format!(
        "/channels/{general}/messages/{message}/reactions/{}",
        percent_encoded(THUMBS_UP)
    );
    assert_eq!(
        server.put(&reaction, &bob, None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .post_empty(&format!("/channels/{general}/typing"), &bob)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .post(
                "/voice/join",
                &bob,
                json!({ "guild_id": guild_id, "channel_id": lobby }),
            )
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server.upload(&bob, general, b"fichier").await.0,
        StatusCode::FORBIDDEN
    );
    let (status, timeouts) = server
        .get(&format!("/guilds/{guild_id}/timeouts"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(timeouts[0]["user_id"].snowflake(), Some(bob.id));
    assert_eq!(timeouts[0]["communication_disabled_until"], until);

    let (status, lifted) = server
        .patch(
            &member(bob.id),
            &carol,
            json!({ "communication_disabled_until": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(lifted.get("communication_disabled_until").is_none());
    let announced = next_matching(&mut alice_socket, "GUILD_MEMBER_UPDATE", |update| {
        update["user_id"].snowflake() == Some(bob.id)
    })
    .await;
    assert!(announced.get("communication_disabled_until").is_none());
    let bob_message = server.said(&bob, general, "merci").await;
    assert_eq!(server.put(&reaction, &bob, None).await.0, StatusCode::OK);
    let (status, _) = server
        .get(&format!("/guilds/{guild_id}/timeouts"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);

    assert_eq!(
        server
            .delete(
                &format!("/channels/{general}/messages/{bob_message}"),
                &alice,
                None
            )
            .await
            .0,
        StatusCode::OK
    );
    let (status, _) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id, "channel_id": lobby }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            json!({ "server_mute": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, created) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "annonces", "kind": "text", "parent_id": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let annonces = created["id"].snowflake().expect("channel id");
    assert_eq!(
        server
            .patch(
                &format!("/channels/{annonces}"),
                &alice,
                json!({ "name": "nouvelles" })
            )
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        server
            .put(
                &format!("/channels/{annonces}/overwrites/{}", bob.id),
                &alice,
                Some(json!({
                    "target_kind": "member",
                    "allow": 0,
                    "deny": Permissions::SEND_MESSAGES.bits()
                })),
            )
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        server
            .delete(
                &format!("/channels/{annonces}/overwrites/{}", bob.id),
                &alice,
                None
            )
            .await
            .0,
        StatusCode::OK
    );
    let batch = [
        server.said(&alice, annonces, "un").await,
        server.said(&alice, annonces, "deux").await,
        server.said(&alice, annonces, "trois").await,
    ];
    assert_eq!(
        server
            .post(
                &format!("/channels/{annonces}/messages/bulk-delete"),
                &alice,
                json!({ "messages": [batch[0]] }),
            )
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server
            .post(
                &format!("/channels/{annonces}/messages/bulk-delete"),
                &bob,
                json!({ "messages": [batch[0], batch[1]] }),
            )
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, deleted) = server
        .post(
            &format!("/channels/{annonces}/messages/bulk-delete"),
            &alice,
            json!({ "messages": [batch[0], batch[1]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deleted["ids"].as_array().map(Vec::len), Some(2));
    let bulk = next_dispatch(&mut alice_socket, "MESSAGE_DELETE_BULK").await;
    assert_eq!(bulk["channel_id"].snowflake(), Some(annonces));
    let (_, history) = server
        .get(&format!("/channels/{annonces}/messages"), &alice)
        .await;
    assert_eq!(message_ids(&history), [batch[2]]);
    assert_eq!(
        server
            .delete(&format!("/channels/{annonces}"), &alice, None)
            .await
            .0,
        StatusCode::OK
    );

    let page = server.audit(&alice, guild_id, "?limit=100").await;
    let listed = actions(&page);
    for expected in [
        "member_timeout",
        "message_delete",
        "member_server_mute",
        "channel_create",
        "channel_update",
        "overwrite_create",
        "overwrite_delete",
        "message_bulk_delete",
        "channel_delete",
    ] {
        assert!(
            listed.iter().any(|action| action == expected),
            "{expected} in {listed:?}"
        );
    }
    let timeouts = server
        .audit(&alice, guild_id, "?action_type=member_timeout")
        .await;
    assert_eq!(actions(&timeouts).len(), 2);
    assert_eq!(timeouts["entries"][1]["reason"], "calme-toi");
    assert_eq!(
        timeouts["entries"][1]["changes"]["communication_disabled_until"]["new"],
        until
    );
    let deletions = server
        .audit(&alice, guild_id, "?action_type=message_delete")
        .await;
    assert_eq!(
        deletions["entries"][0]["target_id"].snowflake(),
        Some(bob.id)
    );
    assert_eq!(
        server
            .get(&format!("/guilds/{guild_id}/audit-logs"), &carol)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    server.cleanup();
}

#[tokio::test]
async fn reports_reach_the_moderators_of_the_guild_and_the_administrator() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let (guild_id, code) = server.create_guild(&alice, "Club").await;
    for guest in [&bob, &carol] {
        assert_eq!(server.join(guest, &code).await, StatusCode::OK);
    }
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    server
        .role(
            &alice,
            guild_id,
            "Modos",
            1,
            Permissions::MANAGE_MESSAGES,
            &[&carol],
        )
        .await;
    let (status, hidden) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "staff", "kind": "text", "parent_id": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let staff = hidden["id"].snowflake().expect("staff channel");
    let (status, _) = server
        .put(
            &format!("/channels/{staff}/overwrites/{guild_id}"),
            &alice,
            Some(json!({ "target_kind": "role", "allow": 0, "deny": Permissions::VIEW_CHANNEL.bits() })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let secret = server.said(&alice, staff, "réservé").await;
    let insult = server.said(&alice, general, "propos douteux").await;
    let reports = format!("/guilds/{guild_id}/reports");

    for invalid in [
        json!({ "reason": "rien" }),
        json!({ "target_user_id": carol.id, "reason": "   " }),
        json!({ "target_user_id": bob.id, "reason": "moi" }),
        json!({ "target_message_id": insult, "target_user_id": carol.id, "reason": "mauvais auteur" }),
    ] {
        assert_eq!(
            server.post(&reports, &bob, invalid).await.0,
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        server
            .post(
                &reports,
                &bob,
                json!({ "target_message_id": secret, "reason": "caché" })
            )
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (status, on_message) = server
        .post(
            &reports,
            &bob,
            json!({ "target_message_id": insult, "channel_id": general, "reason": "insultant" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "report: {on_message}");
    assert_eq!(on_message["target_user_id"].snowflake(), Some(alice.id));
    assert_eq!(on_message["message_content"], "propos douteux");
    assert_eq!(on_message["status"], "open");
    let (status, on_user) = server
        .post(
            &reports,
            &bob,
            json!({ "target_user_id": carol.id, "reason": "harcèlement" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    assert_eq!(server.get(&reports, &bob).await.0, StatusCode::FORBIDDEN);
    let (status, listed) = server.get(&reports, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(2));
    let report_id = on_message["id"].as_str().expect("report id");
    let (status, resolved) = server
        .patch(
            &format!("{reports}/{report_id}"),
            &carol,
            json!({ "status": "resolved" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resolved["status"], "resolved");
    assert_eq!(resolved["resolved_by"].snowflake(), Some(carol.id));
    let (_, open) = server.get(&format!("{reports}?status=open"), &carol).await;
    assert_eq!(open.as_array().map(Vec::len), Some(1));
    assert_eq!(open[0]["id"], on_user["id"]);
    assert_eq!(
        server
            .patch(
                &format!("{reports}/{report_id}"),
                &bob,
                json!({ "status": "dismissed" })
            )
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .patch(
                &format!("{reports}/424242"),
                &carol,
                json!({ "status": "dismissed" })
            )
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    assert_eq!(
        server.get("/admin/reports", &alice).await.0,
        StatusCode::FORBIDDEN
    );
    server.promote("alice", &alice).await;
    let (status, everywhere) = server.get("/admin/reports?status=open", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(everywhere.as_array().map(Vec::len), Some(1));
    server.cleanup();
}

#[tokio::test]
async fn changing_the_password_revokes_every_other_session() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let second = server.session("alice", alice.id).await;
    let third = server.session("alice", alice.id).await;
    let (mut socket, _) = connect_as(&server, &second).await;

    assert_eq!(
        server
            .post(
                "/auth/password",
                &alice,
                json!({ "current_password": "pas le bon", "new_password": "un tout nouveau secret" }),
            )
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .post(
                "/auth/password",
                &alice,
                json!({ "current_password": PASSWORD, "new_password": "court" }),
            )
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let (status, changed) = server
        .post(
            "/auth/password",
            &alice,
            json!({ "current_password": PASSWORD, "new_password": "un tout nouveau secret" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "password change: {changed}");
    assert_eq!(changed["revoked_sessions"], 2);
    invalidated(&mut socket).await;
    assert_eq!(
        server.get("/users/@me", &second).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        server.get("/users/me", &third).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, me) = server.get("/users/@me", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "alice");
    assert_eq!(
        server.login("alice", PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        server.login("alice", "un tout nouveau secret").await.0,
        StatusCode::OK
    );
    server.cleanup();
}

#[tokio::test]
async fn deleting_an_account_anonymises_its_messages_and_frees_its_name() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let (guild_id, code) = server.create_guild(&alice, "Maison").await;
    assert_eq!(server.join(&bob, &code).await, StatusCode::OK);
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let (status, _) = server
        .post("/friends", &alice, json!({ "user_id": bob.id }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(&format!("/friends/{}", alice.id), &bob, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let kept = server.said(&bob, general, "souvenir").await;
    let (status, pending) = server.upload(&bob, general, b"brouillon").await;
    assert_eq!(status, StatusCode::OK, "upload: {pending}");
    let (mut alice_socket, _) = connect_as(&server, &alice).await;
    let (mut bob_socket, _) = connect_as(&server, &bob).await;

    assert_eq!(
        server
            .delete("/users/@me", &bob, Some(json!({ "password": "erreur" })))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server
            .delete("/users/@me", &alice, Some(json!({ "password": PASSWORD })))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let (status, body) = server
        .delete("/users/@me", &bob, Some(json!({ "password": PASSWORD })))
        .await;
    assert_eq!(status, StatusCode::OK, "deletion: {body}");
    invalidated(&mut bob_socket).await;
    let renamed = next_matching(&mut alice_socket, "USER_UPDATE", |user| {
        user["id"].snowflake() == Some(bob.id)
    })
    .await;
    assert_eq!(renamed["display_name"], "Utilisateur supprimé");
    let removed = next_dispatch(&mut alice_socket, "GUILD_MEMBER_REMOVE").await;
    assert_eq!(removed["user_id"].snowflake(), Some(bob.id));

    let (_, history) = server
        .get(&format!("/channels/{general}/messages"), &alice)
        .await;
    let message = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["id"].snowflake() == Some(kept))
        .expect("kept message");
    assert_eq!(message["author_id"].snowflake(), Some(bob.id));
    let (status, anonymous) = server.get(&format!("/users/{}", bob.id), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(anonymous["display_name"], "Utilisateur supprimé");
    assert_eq!(anonymous["username"], format!("deleted:{}", bob.id));
    assert!(anonymous["avatar_url"].is_null() && anonymous["bio"].is_null());
    let (_, friends) = server.get("/friends", &alice).await;
    assert!(!friends.to_string().contains(&bob.id.to_string()));
    let (_, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &alice)
        .await;
    assert_eq!(members.as_array().map(Vec::len), Some(1));
    assert_eq!(
        server.get("/users/@me", &bob).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        server.login("bob", PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
    let pending_file = server
        .files
        .join("attachments")
        .join(pending["id"].as_str().expect("pending id"));
    assert!(!pending_file.exists());
    let fresh = server.register("bob").await;
    assert_ne!(fresh.id, bob.id);
    server.cleanup();
}

#[tokio::test]
async fn avatars_are_reencoded_square_and_served_without_credentials() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let (_, code) = server.create_guild(&bob, "Galerie").await;
    assert_eq!(server.join(&alice, &code).await, StatusCode::OK);
    let (mut bob_socket, _) = connect_as(&server, &bob).await;
    let picture = jpeg(600, 300);
    let (status, user) = server
        .form(
            "/users/@me/avatar",
            &alice,
            multipart(&[], Some(("photo.jpg", "image/jpeg", &picture))),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "avatar: {user}");
    let first = user["avatar_url"].as_str().expect("avatar url").to_string();
    assert!(first.starts_with("/api/v1/avatars/"));
    let announced = next_matching(&mut bob_socket, "USER_UPDATE", |update| {
        update["id"].snowflake() == Some(alice.id)
    })
    .await;
    assert_eq!(announced["avatar_url"], first.as_str());
    let response = server
        .client
        .get(format!("{}{first}", server.http))
        .send()
        .await
        .expect("avatar download");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("image/png")
    );
    assert_eq!(
        response
            .headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    let bytes = response.bytes().await.expect("avatar bytes");
    let decoded = image::load_from_memory(&bytes).expect("png avatar");
    assert_eq!((decoded.width(), decoded.height()), (300, 300));

    let (status, again) = server
        .form(
            "/users/@me/avatar",
            &alice,
            multipart(&[], Some(("photo.jpg", "image/jpeg", &jpeg(64, 64)))),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let second = again["avatar_url"]
        .as_str()
        .expect("second url")
        .to_string();
    assert_ne!(first, second);
    let stale = server
        .client
        .get(format!("{}{first}", server.http))
        .send()
        .await
        .expect("stale download");
    assert_eq!(stale.status(), StatusCode::NOT_FOUND);
    let (status, _) = server
        .form(
            "/users/@me/avatar",
            &alice,
            multipart(
                &[],
                Some(("faux.png", "image/png", b"<html>pas une image</html>")),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let oversized = vec![0xFFu8; 8 * 1024 * 1024 + 16];
    let (status, _) = server
        .form(
            "/users/@me/avatar",
            &alice,
            multipart(&[], Some(("lourd.jpg", "image/jpeg", &oversized))),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, cleared) = server.delete("/users/@me/avatar", &alice, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(cleared["avatar_url"].is_null());
    let gone = server
        .client
        .get(format!("{}{second}", server.http))
        .send()
        .await
        .expect("removed download");
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
    let traversal = server
        .client
        .get(format!("{}/api/v1/avatars/..%2F..%2Fsecret", server.http))
        .send()
        .await
        .expect("traversal attempt");
    assert_eq!(traversal.status(), StatusCode::NOT_FOUND);
    server.cleanup();
}

#[tokio::test]
async fn registration_modes_quotas_and_account_administration() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    assert_eq!(
        server.get("/admin/overview", &alice).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        maintenance::set_instance_admin(&server.state.db.pool, "  ", true)
            .await
            .expect("no admin named"),
        None
    );
    assert_eq!(
        maintenance::set_instance_admin(&server.state.db.pool, "personne", true)
            .await
            .expect("unknown admin"),
        None
    );
    server.promote("ALICE", &alice).await;
    let (_, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["user"]["is_instance_admin"], true);
    let (mut bob_socket, bob_ready) = connect_as(&server, &bob).await;
    assert_eq!(bob_ready["user"]["is_instance_admin"], false);
    let (status, account) = server.get("/users/@me/account", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(account["is_instance_admin"], true);
    assert_eq!(account["max_file_bytes"], 10_485_760);
    assert_eq!(
        server.get("/admin/settings", &bob).await.0,
        StatusCode::FORBIDDEN
    );

    let (status, info) = server
        .anonymous(Method::GET, "/instance", json!(null))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(info["registration_mode"], "open");
    let (status, settings) = server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "registration_mode": "closed" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "settings: {settings}");
    assert_eq!(settings["registration_mode"], "closed");
    assert_eq!(
        server.try_register("carol", None).await.0,
        StatusCode::FORBIDDEN
    );
    let (_, info) = server
        .anonymous(Method::GET, "/instance", json!(null))
        .await;
    assert_eq!(info["registration_mode"], "closed");

    server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "registration_mode": "invite_only" }),
        )
        .await;
    let (status, invite) = server
        .post(
            "/admin/invites",
            &alice,
            json!({ "max_uses": 1, "ttl_secs": 3600 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "instance invite: {invite}");
    let invite_code = invite["code"].as_str().expect("instance code").to_string();
    assert_eq!(
        server.try_register("carol", None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        server.try_register("carol", Some("mauvais-code")).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, carol_session) = server.try_register("carol", Some(&invite_code)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "invited registration: {carol_session}"
    );
    assert_eq!(
        server.try_register("dave", Some(&invite_code)).await.0,
        StatusCode::FORBIDDEN
    );
    let (_, invites) = server.get("/admin/invites", &alice).await;
    assert_eq!(invites[0]["uses"], 1);
    assert_eq!(
        server
            .delete(&format!("/admin/invites/{invite_code}"), &alice, None)
            .await
            .0,
        StatusCode::OK
    );
    server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "registration_mode": "open" }),
        )
        .await;
    let dave = server.register("dave").await;
    for invalid in [
        json!({}),
        json!({ "max_file_bytes": 10 }),
        json!({ "max_file_bytes": 500 * 1024 * 1024 + 1 }),
        json!({ "pending_upload_retention_hours": 0 }),
        json!({ "default_storage_quota_bytes": -5 }),
        json!({ "registration_mode": "public" }),
    ] {
        let status = server.patch("/admin/settings", &alice, invalid).await.0;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::UNPROCESSABLE_ENTITY,
            "invalid settings answered {status}"
        );
    }

    let (guild_id, code) = server.create_guild(&alice, "Stockage").await;
    for guest in [&bob, &dave] {
        assert_eq!(server.join(guest, &code).await, StatusCode::OK);
    }
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let (status, quota) = server
        .patch(
            &format!("/admin/users/{}", bob.id),
            &alice,
            json!({ "storage_quota_bytes": 5_000 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "quota: {quota}");
    assert_eq!(quota["storage_quota_bytes"], 5_000);
    assert_eq!(
        server.upload(&bob, general, &[7u8; 4_000]).await.0,
        StatusCode::OK
    );
    assert_eq!(
        server.upload(&bob, general, &[7u8; 2_000]).await.0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let (_, bob_account) = server.get("/users/@me/account", &bob).await;
    assert_eq!(bob_account["storage_used_bytes"], 4_000);
    assert_eq!(bob_account["storage_quota_bytes"], 5_000);
    server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "default_storage_quota_bytes": 100 }),
        )
        .await;
    assert_eq!(
        server.upload(&dave, general, &[1u8; 200]).await.0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(
        server.upload(&dave, general, &[1u8; 80]).await.0,
        StatusCode::OK
    );
    server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "default_storage_quota_bytes": null, "max_file_bytes": 1_024 }),
        )
        .await;
    assert_eq!(
        server.upload(&alice, general, &[2u8; 2_000]).await.0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(
        server.upload(&alice, general, &[2u8; 1_000]).await.0,
        StatusCode::OK
    );
    let (_, info) = server
        .anonymous(Method::GET, "/instance", json!(null))
        .await;
    assert_eq!(info["max_file_bytes"], 1_024);
    server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "max_file_bytes": 10_485_760, "max_guilds_per_user": 1 }),
        )
        .await;
    let (status, own) = server
        .post("/guilds", &bob, json!({ "name": "Perso" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let bob_guild = own["id"].snowflake().expect("bob guild");
    assert_eq!(
        server
            .post("/guilds", &bob, json!({ "name": "Encore" }))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "max_guilds_per_user": null }),
        )
        .await;

    let (status, users) = server.get("/admin/users?query=bo", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(users.as_array().map(Vec::len), Some(1));
    assert_eq!(users[0]["storage_used_bytes"], 4_000);
    assert_eq!(users[0]["guilds_owned"], 1);
    assert_eq!(
        server
            .patch(
                &format!("/admin/users/{}", alice.id),
                &alice,
                json!({ "is_disabled": true }),
            )
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let (status, disabled) = server
        .patch(
            &format!("/admin/users/{}", bob.id),
            &alice,
            json!({ "is_disabled": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disabled["is_disabled"], true);
    invalidated(&mut bob_socket).await;
    assert_eq!(
        server.get("/users/@me", &bob).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(server.login("bob", PASSWORD).await.0, StatusCode::FORBIDDEN);
    assert_eq!(
        server.login("bob", "faux").await.0,
        StatusCode::UNAUTHORIZED
    );
    server
        .patch(
            &format!("/admin/users/{}", bob.id),
            &alice,
            json!({ "is_disabled": false }),
        )
        .await;
    let bob = server.session("bob", bob.id).await;
    let (status, reset) = server
        .post(
            &format!("/admin/users/{}/password", bob.id),
            &alice,
            json!({ "new_password": "remis par l'admin" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reset["revoked_sessions"], 1);
    assert_eq!(
        server.get("/users/@me", &bob).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, _) = server.login("bob", "remis par l'admin").await;
    assert_eq!(status, StatusCode::OK);
    let dave_second = server.session("dave", dave.id).await;
    let (status, revoked) = server
        .post_empty(&format!("/admin/users/{}/revoke-sessions", dave.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(revoked["revoked_sessions"], 2);
    assert_eq!(
        server.get("/users/@me", &dave_second).await.0,
        StatusCode::UNAUTHORIZED
    );

    let (status, guilds) = server.get("/admin/guilds", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(guilds.as_array().map(Vec::len), Some(2));
    assert_eq!(
        server
            .delete(&format!("/admin/guilds/{bob_guild}"), &alice, None)
            .await
            .0,
        StatusCode::OK
    );
    let (_, guilds) = server.get("/admin/guilds", &alice).await;
    assert_eq!(guilds.as_array().map(Vec::len), Some(1));
    assert_eq!(guilds[0]["members"], 3);
    let (status, overview) = server.get("/admin/overview", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["users"], 4);
    assert_eq!(overview["admins"], 1);
    assert_eq!(overview["guilds"], 1);
    assert_eq!(overview["attachments"], 3);
    assert!(overview["database_bytes"]
        .as_i64()
        .is_some_and(|bytes| bytes > 0));
    assert!(overview["files_on_disk_bytes"]
        .as_u64()
        .is_some_and(|bytes| bytes >= 5_080));
    assert_eq!(overview["registration_mode"], "open");
    server.cleanup();
}

#[tokio::test]
async fn purges_and_backups_keep_only_what_the_database_references() {
    let volatile = spawn_server().await;
    let root = volatile.register("root").await;
    volatile.promote("root", &root).await;
    assert_eq!(
        volatile.post_empty("/admin/backup", &root).await.0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    volatile.cleanup();
    let server = spawn_server_on(true).await;
    let alice = server.register("alice").await;
    server.promote("alice", &alice).await;
    let (guild_id, _) = server.create_guild(&alice, "Archives").await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let (status, kept) = server.upload(&alice, general, b"conserve").await;
    assert_eq!(status, StatusCode::OK);
    let kept_id = kept["id"].snowflake().expect("kept id");
    let (status, message) = server
        .post(
            &format!("/channels/{general}/messages"),
            &alice,
            json!({ "content": "", "attachment_ids": [kept_id] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "message: {message}");
    let (status, orphan) = server.upload(&alice, general, b"oublie").await;
    assert_eq!(status, StatusCode::OK);
    let orphan_id = orphan["id"].as_str().expect("orphan id").to_string();
    let picture = jpeg(80, 80);
    let (status, _) = server
        .form(
            "/users/@me/avatar",
            &alice,
            multipart(&[], Some(("a.jpg", "image/jpeg", &picture))),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let pool = &server.state.db.pool;
    sqlx::query("UPDATE attachments SET created_at = datetime('now', '-30 hours') WHERE id = ?")
        .bind(orphan_id.parse::<i64>().expect("orphan number"))
        .execute(pool)
        .await
        .expect("age the orphan");
    sqlx::query(
        "INSERT INTO sessions (id, token_hash, user_id, created_at, last_seen_at, expires_at)
         VALUES (1, lower(hex(randomblob(32))), ?, 946684800, 946684800, 946684800)",
    )
    .bind(alice.id.as_u64() as i64)
    .execute(pool)
    .await
    .expect("expired session");
    let attachments = server.files.join("attachments");
    let stray = attachments.join("999999");
    let fresh = attachments.join("999998");
    std::fs::write(&stray, b"perdu").expect("stray file");
    std::fs::write(&fresh, b"en cours").expect("fresh file");
    let two_hours_ago = SystemTime::now() - Duration::from_secs(7_200);
    std::fs::File::options()
        .write(true)
        .open(&stray)
        .expect("stray handle")
        .set_modified(two_hours_ago)
        .expect("age the stray file");
    let avatars = server.files.join("avatars");
    let stale_avatar = avatars.join("1_0000000000000000");
    std::fs::write(&stale_avatar, b"vieux").expect("stale avatar");
    std::fs::File::options()
        .write(true)
        .open(&stale_avatar)
        .expect("avatar handle")
        .set_modified(two_hours_ago)
        .expect("age the avatar");

    let (status, _) = server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "pending_upload_retention_hours": 48 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, report) = server.post_empty("/admin/purge", &alice).await;
    assert_eq!(status, StatusCode::OK, "purge: {report}");
    assert!(report["expired_sessions"].as_u64().is_some_and(|n| n >= 1));
    assert_eq!(report["orphan_uploads"], 0);
    assert_eq!(report["stray_files"], 2);
    assert!(!stray.exists() && !stale_avatar.exists());
    assert!(fresh.exists());
    assert!(attachments.join(&orphan_id).exists());
    let (status, _) = server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "pending_upload_retention_hours": 24 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, report) = server.post_empty("/admin/purge", &alice).await;
    assert_eq!(status, StatusCode::OK, "second purge: {report}");
    assert_eq!(report["expired_sessions"], 0);
    assert_eq!(report["orphan_uploads"], 1);
    assert_eq!(report["stray_files"], 0);
    assert!(!attachments.join(&orphan_id).exists());
    assert!(attachments.join(kept_id.to_string()).exists());
    assert_eq!(server.get("/users/@me", &alice).await.0, StatusCode::OK);
    std::fs::remove_file(&fresh).expect("remove fresh file");

    sqlx::raw_sql(
        "INSERT INTO public_web_guilds (guild_id, enabled, updated_at) SELECT id, 1, 1 FROM guilds LIMIT 1;
         INSERT INTO public_web_channels (channel_id, guild_id, opened_id, public_since)
             SELECT id, guild_id, 1, 1 FROM channels WHERE kind = 'text' LIMIT 1;
         INSERT INTO guild_summary_settings (guild_id, adult_rooms, updated_at) SELECT id, 1, 1 FROM guilds LIMIT 1;
         INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, intents, created_at)
             SELECT 30, id, 'Site', '', id, 'a', 0, 1 FROM users LIMIT 1;
         INSERT INTO oauth_grants (user_id, application_id, scopes, created_at, updated_at) SELECT id, 30, 1, 1, 1 FROM users LIMIT 1;
         INSERT INTO user_application_installs (user_id, application_id, installed_at) SELECT id, 30, 1 FROM users LIMIT 1;",
    )
    .execute(&server.state.db.pool)
    .await
    .expect("a public room");
    let agreed = InstanceAiSettings {
        enabled: true,
        endpoint: Some("http://127.0.0.1:9/v1/chat/completions".into()),
        model: Some("grand:cloud".into()),
        external_confirmed: true,
        external_epoch: 3,
        external_service: Some("https://ollama.com:443".into()),
        ..InstanceAiSettings::default()
    };
    instance::save_ai_settings(&server.state.db.pool, &agreed)
        .await
        .expect("an agreement");
    let (status, backup) = server.post_empty("/admin/backup", &alice).await;
    assert_eq!(status, StatusCode::OK, "backup: {backup}");
    let directory = PathBuf::from(backup["directory"].as_str().expect("backup directory"));
    assert!(directory.starts_with(server.files.join("backups")));
    assert!(directory.join("rcord.db").exists());
    assert!(directory.join("manifest.json").exists());
    assert_eq!(backup["files"], 2);
    assert!(backup["archive_bytes"]
        .as_u64()
        .is_some_and(|bytes| bytes >= 2_048));

    let target = scratch("restore");
    std::fs::create_dir_all(&target).expect("restore root");
    let url = file_url(&target.join("restored.db"));
    let restored_config = config_in(&target, &url);
    let restored = maintenance::restore(&restored_config, &directory)
        .await
        .expect("restore");
    assert_eq!(restored.files, 2);
    assert_eq!(restored.public_rooms_closed, 1);
    assert!(restored.external_ai_to_confirm);
    assert!(restored.adult_summaries_closed);
    assert_eq!(restored.site_accesses_closed, 1);
    assert_eq!(restored.personal_apps_removed, 1);
    assert!(target
        .join("attachments")
        .join(kept_id.to_string())
        .exists());
    let reopened = Db::connect(&url).await.expect("restored database");
    let kept = instance::ai_settings(&reopened.pool)
        .await
        .expect("restored AI settings");
    assert_eq!(
        kept,
        InstanceAiSettings {
            external_confirmed: false,
            ..agreed
        }
    );
    let (users,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM users")
        .fetch_one(&reopened.pool)
        .await
        .expect("restored users");
    assert_eq!(users, 1);
    let (messages,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM messages")
        .fetch_one(&reopened.pool)
        .await
        .expect("restored messages");
    assert_eq!(messages, 1);
    let (public_rooms,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM public_web_channels")
        .fetch_one(&reopened.pool)
        .await
        .expect("restored public rooms");
    assert_eq!(public_rooms, 0, "a restored server publishes nothing");
    let (adult_rooms,) =
        sqlx::query_as::<_, (i64,)>("SELECT SUM(adult_rooms) FROM guild_summary_settings")
            .fetch_one(&reopened.pool)
            .await
            .expect("restored summary settings");
    assert_eq!(adult_rooms, 0, "a restored server summarizes no 18+ room");
    reopened.pool.close().await;
    let in_memory = config_in(&target, "sqlite::memory:");
    assert!(maintenance::restore(&in_memory, &directory).await.is_err());
    assert!(maintenance::restore(&restored_config, &target)
        .await
        .is_err());
    remove_tree(&target).await;
    server.state.db.pool.close().await;
    remove_tree(&server.files).await;
}
