use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const MEDIA_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const THUMBS_UP: &str = "%F0%9F%91%8D";

static NEXT_WORKER: AtomicU8 = AtomicU8::new(140);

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
    state: AppState,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

async fn spawn_sfu() -> SocketAddr {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let control = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("control socket");
    let control_addr = control.local_addr().expect("control address");
    tokio::spawn(rcord_voice::sfu::serve(
        media,
        control,
        Engine::new(SECRET, candidate),
        SECRET.to_owned(),
    ));
    control_addr
}

fn test_config(voice_control_addr: Option<SocketAddr>) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j27-unused");
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 16,
        voice_token_secret: SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: voice_control_addr.map(|addr| addr.to_string()),
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(voice_control_addr: Option<SocketAddr>) -> TestServer {
    let config = test_config(voice_control_addr);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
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
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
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
            .json(&json!({ "username": username, "password": "j27 correct horse battery" }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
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
            .bearer_auth(&account.token);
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

    async fn put(&self, path: &str, account: &Account, body: Option<Value>) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, body).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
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
        if !guests.is_empty() {
            let code = self.invite(owner, guild_id).await;
            for guest in guests {
                let (status, joined) = self
                    .post(&format!("/invites/{code}"), guest, json!({}))
                    .await;
                assert_eq!(status, StatusCode::OK, "{joined}");
            }
        }
        guild_id
    }

    async fn channel_of(&self, account: &Account, guild_id: Snowflake, kind: &str) -> Snowflake {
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
            .expect("channel of that kind")
    }

    async fn create_channel(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        kind: &str,
    ) -> Value {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": kind }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{channel}");
        channel
    }

    async fn role(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        permissions: Permissions,
        position: i32,
    ) -> Snowflake {
        let (status, role) = self
            .post(
                &format!("/guilds/{guild_id}/roles"),
                owner,
                json!({ "name": name, "permissions": permissions.bits(), "position": position }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{role}");
        role["id"].snowflake().expect("role id")
    }

    async fn grant(&self, owner: &Account, guild_id: Snowflake, member: &Account, role: Snowflake) {
        let (status, body) = self
            .put(
                &format!("/guilds/{guild_id}/members/{}/roles/{role}", member.id),
                owner,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn say(
        &self,
        account: &Account,
        channel_id: Snowflake,
        content: &str,
    ) -> (StatusCode, Value) {
        self.post(
            &format!("/channels/{channel_id}/messages"),
            account,
            json!({ "content": content }),
        )
        .await
    }

    async fn timeout(
        &self,
        actor: &Account,
        guild_id: Snowflake,
        target: &Account,
        duration: Option<u32>,
    ) -> (StatusCode, Value) {
        self.patch(
            &format!("/guilds/{guild_id}/members/{}/timeout", target.id),
            actor,
            json!({ "duration_secs": duration }),
        )
        .await
    }

    async fn audit(&self, actor: &Account, guild_id: Snowflake, query: &str) -> Vec<Value> {
        let (status, page) = self
            .get(&format!("/guilds/{guild_id}/audit-logs?{query}"), actor)
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page["entries"].as_array().cloned().unwrap_or_default()
    }

    async fn audit_actions(&self, actor: &Account, guild_id: Snowflake) -> Vec<String> {
        self.audit(actor, guild_id, "limit=100")
            .await
            .iter()
            .filter_map(|entry| entry["action_type"].as_str().map(str::to_string))
            .collect()
    }

    async fn voice(
        &self,
        actor: &Account,
        guild_id: Snowflake,
        target: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.patch(
            &format!("/guilds/{guild_id}/members/{}/voice", target.id),
            actor,
            body,
        )
        .await
    }

    async fn join_voice(
        &self,
        account: &Account,
        guild_id: Snowflake,
        channel_id: Snowflake,
    ) -> (StatusCode, Value) {
        self.post(
            "/voice/join",
            account,
            json!({ "guild_id": guild_id, "channel_id": channel_id }),
        )
        .await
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

async fn next_dispatch(socket: &mut Socket, event: &str) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event {
            return frame;
        }
    }
}

async fn dispatch_where(socket: &mut Socket, event: &str, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let frame = next_dispatch(socket, event).await;
        if check(&frame["d"]) {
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

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    let ready = next_dispatch(&mut socket, "READY").await;
    (socket, ready)
}

fn ids_of(posts: &Value) -> Vec<Snowflake> {
    posts["posts"]
        .as_array()
        .map(|posts| {
            posts
                .iter()
                .filter_map(|post| post["thread"]["id"].snowflake())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn guild_folders_sync_through_preferences_and_ready() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let games = server.create_guild(&alice, "Jeux", &[]).await;
    let friends = server.create_guild(&bob, "Amis", &[&alice]).await;
    let work = server.create_guild(&alice, "Travail", &[]).await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;

    let folders = json!([
        { "id": 7, "name": "  Loisirs ", "color": 5_793_266, "guild_ids": [games, friends] },
        { "id": null, "guild_ids": [work] }
    ]);
    let (status, saved) = server
        .patch(
            "/users/@me/preferences",
            &alice,
            json!({ "ui": { "guild_folders": folders } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let stored = &saved["ui"]["guild_folders"];
    assert_eq!(stored[0]["name"], "Loisirs");
    assert_eq!(stored[0]["guild_ids"], json!([games, friends]));
    assert!(stored[1]["id"].is_null());
    let update = next_dispatch(&mut alice_ws, "USER_SETTINGS_UPDATE").await;
    assert_eq!(update["d"]["ui"]["guild_folders"], *stored);
    let (status, listed) = server.get("/users/@me/settings", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["ui"]["guild_folders"], *stored);

    for (label, refused) in [
        (
            "duplicate guild",
            json!([{ "id": 1, "guild_ids": [games] }, { "id": null, "guild_ids": [games] }]),
        ),
        (
            "loose pair",
            json!([{ "id": null, "guild_ids": [games, work] }]),
        ),
        ("empty folder", json!([{ "id": 2, "guild_ids": [] }])),
        (
            "long name",
            json!([{ "id": 3, "name": "x".repeat(33), "guild_ids": [games] }]),
        ),
        (
            "bad color",
            json!([{ "id": 4, "color": 16_777_216, "guild_ids": [games] }]),
        ),
    ] {
        let (status, body) = server
            .patch(
                "/users/@me/preferences",
                &alice,
                json!({ "ui": { "guild_folders": refused } }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{label}: {body}");
    }

    let (_, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["d"]["settings"]["ui"]["guild_folders"], *stored);

    let (status, _) = server
        .delete(&format!("/guilds/{friends}/members/me"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, after) = server.get("/users/@me/preferences", &alice).await;
    assert_eq!(after["ui"]["guild_folders"][0]["guild_ids"], json!([games]));
    let (status, theme) = server
        .patch(
            "/users/@me/preferences",
            &alice,
            json!({ "ui": { "theme": "light" } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(theme["ui"]["guild_folders"][1]["guild_ids"], json!([work]));
}

#[tokio::test]
async fn forum_channels_take_tagged_posts_that_filter_sort_lock_and_archive() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, "Entraide", &[&bob]).await;
    let forum = server
        .create_channel(&alice, guild_id, "questions", "forum")
        .await;
    assert_eq!(forum["kind"], "forum");
    let forum_id = forum["id"].snowflake().expect("forum id");
    let (_, listed) = server
        .get(&format!("/guilds/{guild_id}/channels"), &bob)
        .await;
    assert!(listed
        .as_array()
        .expect("channels")
        .iter()
        .any(|channel| channel["id"].snowflake() == Some(forum_id) && channel["kind"] == "forum"));
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let (status, info) = server
        .get(&format!("/channels/{forum_id}/forum"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(info["auto_archive_secs"], 259_200);
    let (status, _) = server
        .post(
            &format!("/channels/{forum_id}/forum/tags"),
            &bob,
            json!({ "name": "Bug" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, bug) = server
        .post(
            &format!("/channels/{forum_id}/forum/tags"),
            &alice,
            json!({ "name": "Bug", "emoji": "🐛" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{bug}");
    let bug_id = bug["id"].snowflake().expect("tag id");
    let forum_update = next_dispatch(&mut bob_ws, "FORUM_UPDATE").await;
    assert_eq!(forum_update["d"]["tags"][0]["name"], "Bug");
    let (status, staff) = server
        .post(
            &format!("/channels/{forum_id}/forum/tags"),
            &alice,
            json!({ "name": "Annonce", "moderated": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let staff_id = staff["id"].snowflake().expect("staff tag");
    let (status, _) = server
        .post(
            &format!("/channels/{forum_id}/forum/tags"),
            &alice,
            json!({ "name": "Bug" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, renamed) = server
        .patch(
            &format!("/channels/{forum_id}/forum/tags/{bug_id}"),
            &alice,
            json!({ "name": "Bogue" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["name"], "Bogue");

    let (status, refused) = server.say(&bob, forum_id, "directement").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, _) = server
        .post(
            &format!("/channels/{forum_id}/forum/posts"),
            &bob,
            json!({ "title": "Réservé", "content": "?", "tag_ids": [staff_id] }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, install) = server
        .post(
            &format!("/channels/{forum_id}/forum/posts"),
            &bob,
            json!({ "title": "Installation sur Pi", "content": "Comment installer rcord ?", "tag_ids": [bug_id] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{install}");
    let install_id = install["thread"]["id"].snowflake().expect("post id");
    assert_eq!(install["preview"], "Comment installer rcord ?");
    assert_eq!(install["tag_ids"], json!([bug_id]));
    let announced = dispatch_where(&mut bob_ws, "FORUM_POST_UPDATE", |data| {
        data["post"]["thread"]["id"].snowflake() == Some(install_id)
    })
    .await;
    assert_eq!(announced["channel_id"].snowflake(), Some(forum_id));
    let (status, rules) = server
        .post(
            &format!("/channels/{forum_id}/forum/posts"),
            &alice,
            json!({ "title": "Règles du forum", "content": "Soyez courtois", "tag_ids": [staff_id] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rules}");
    let rules_id = rules["thread"]["id"].snowflake().expect("rules id");

    let (status, reply) = server
        .post(
            &format!("/threads/{install_id}/messages"),
            &alice,
            json!({ "content": "Suivez le guide" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    let (_, post) = server
        .get(
            &format!("/channels/{forum_id}/forum/posts/{install_id}"),
            &bob,
        )
        .await;
    assert_eq!(post["thread"]["message_count"], 1);

    let (_, by_activity) = server
        .get(&format!("/channels/{forum_id}/forum/posts"), &bob)
        .await;
    assert_eq!(by_activity["total"], 2);
    assert_eq!(ids_of(&by_activity), vec![install_id, rules_id]);
    let (_, by_creation) = server
        .get(
            &format!("/channels/{forum_id}/forum/posts?sort=created"),
            &bob,
        )
        .await;
    assert_eq!(ids_of(&by_creation), vec![rules_id, install_id]);
    let (_, tagged) = server
        .get(
            &format!("/channels/{forum_id}/forum/posts?tags={staff_id}"),
            &bob,
        )
        .await;
    assert_eq!(ids_of(&tagged), vec![rules_id]);
    let (_, searched) = server
        .get(
            &format!("/channels/{forum_id}/forum/posts?q=installation"),
            &bob,
        )
        .await;
    assert_eq!(ids_of(&searched), vec![install_id]);
    let (_, paged) = server
        .get(&format!("/channels/{forum_id}/forum/posts?limit=1"), &bob)
        .await;
    assert_eq!(paged["has_more"], true);

    let (status, _) = server
        .patch(
            &format!("/channels/{forum_id}/forum/posts/{rules_id}"),
            &bob,
            json!({ "pinned": true }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, pinned) = server
        .patch(
            &format!("/channels/{forum_id}/forum/posts/{rules_id}"),
            &alice,
            json!({ "pinned": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pinned["pinned"], true);
    let (_, first) = server
        .get(&format!("/channels/{forum_id}/forum/posts"), &bob)
        .await;
    assert_eq!(ids_of(&first)[0], rules_id);
    let (status, retitled) = server
        .patch(
            &format!("/channels/{forum_id}/forum/posts/{install_id}"),
            &bob,
            json!({ "title": "Installation sur Raspberry Pi" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{retitled}");
    let (status, _) = server
        .post(
            &format!("/guilds/{guild_id}/automod/rules"),
            &alice,
            json!({
                "name": "Titres",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["interdit"] },
                "actions": [{ "type": "block_message" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    for path in [
        format!("/channels/{forum_id}/forum/posts/{install_id}"),
        format!("/threads/{install_id}"),
    ] {
        let body = if path.starts_with("/threads") {
            json!({ "name": "Sujet interdit" })
        } else {
            json!({ "title": "Sujet interdit" })
        };
        let (status, blocked) = server.patch(&path, &bob, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {blocked}");
        assert_eq!(blocked["code"], 40034);
    }
    let (status, locked) = server
        .patch(
            &format!("/channels/{forum_id}/forum/posts/{install_id}"),
            &alice,
            json!({ "locked": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(locked["locked"], true);
    for (path, body) in [
        (
            format!("/threads/{install_id}"),
            json!({ "name": "Renommé" }),
        ),
        (
            format!("/threads/{install_id}"),
            json!({ "archived": true }),
        ),
        (
            format!("/channels/{forum_id}/forum/posts/{install_id}"),
            json!({ "title": "Renommé" }),
        ),
    ] {
        let (status, refused) = server.patch(&path, &bob, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {refused}");
    }
    let (status, closed) = server
        .post(
            &format!("/threads/{install_id}/messages"),
            &bob,
            json!({ "content": "encore une question" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(closed["code"], 40036);
    let (status, _) = server
        .patch(
            &format!("/channels/{forum_id}/forum/posts/{install_id}"),
            &alice,
            json!({ "locked": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, configured) = server
        .patch(
            &format!("/channels/{forum_id}/forum"),
            &alice,
            json!({ "auto_archive_secs": 86_400 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(configured["auto_archive_secs"], 86_400);
    let (status, _) = server
        .patch(
            &format!("/channels/{forum_id}/forum"),
            &alice,
            json!({ "auto_archive_secs": 3_600 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    sqlx::query("UPDATE forum_posts SET last_activity_at = ? WHERE thread_id = ?")
        .bind(now_secs() - 86_401)
        .bind(install_id.as_u64() as i64)
        .execute(&server.state.db.pool)
        .await
        .expect("idle post");
    sqlx::query("UPDATE forum_posts SET last_activity_at = ? WHERE thread_id = ?")
        .bind(now_secs() - 86_401)
        .bind(rules_id.as_u64() as i64)
        .execute(&server.state.db.pool)
        .await
        .expect("idle pinned post");
    let archived = rcord_server::api::forums::archive_idle_posts(&server.state, now_secs())
        .await
        .expect("archive sweep");
    assert_eq!(archived, 1);
    let swept = dispatch_where(&mut bob_ws, "FORUM_POST_UPDATE", |data| {
        data["post"]["thread"]["id"].snowflake() == Some(install_id)
            && data["post"]["thread"]["archived"] == true
    })
    .await;
    assert_eq!(swept["post"]["thread"]["archived"], true);
    let (_, active) = server
        .get(
            &format!("/channels/{forum_id}/forum/posts?archived=false"),
            &bob,
        )
        .await;
    assert_eq!(ids_of(&active), vec![rules_id]);
    let (status, reopened) = server
        .patch(
            &format!("/threads/{install_id}"),
            &bob,
            json!({ "archived": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reopened}");
    assert_eq!(reopened["archived"], false);
    dispatch_where(&mut bob_ws, "FORUM_POST_UPDATE", |data| {
        data["post"]["thread"]["id"].snowflake() == Some(install_id)
            && data["post"]["thread"]["archived"] == false
    })
    .await;
    assert_eq!(
        rcord_server::api::forums::archive_idle_posts(&server.state, now_secs())
            .await
            .expect("second sweep"),
        0
    );
    let (status, _) = server
        .patch(
            &format!("/channels/{forum_id}/forum/posts/{install_id}"),
            &alice,
            json!({ "archived": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, revived) = server
        .post(
            &format!("/threads/{install_id}/messages"),
            &bob,
            json!({ "content": "je relance" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{revived}");
    let (_, back) = server
        .get(
            &format!("/channels/{forum_id}/forum/posts/{install_id}"),
            &bob,
        )
        .await;
    assert_eq!(back["thread"]["archived"], false);
    assert_eq!(back["thread"]["message_count"], 2);

    let (status, _) = server.timeout(&alice, guild_id, &bob, Some(60)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, refused) = server
        .post(
            &format!("/channels/{forum_id}/forum/posts"),
            &bob,
            json!({ "title": "Pendant l'exclusion", "content": "?" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["code"], 40035);

    let actions = server.audit_actions(&alice, guild_id).await;
    for expected in [
        "forum_tag_create",
        "forum_tag_update",
        "forum_post_update",
        "channel_create",
    ] {
        assert!(
            actions.iter().any(|action| action == expected),
            "{expected}: {actions:?}"
        );
    }
    let (status, _) = server
        .delete(
            &format!("/channels/{forum_id}/forum/tags/{staff_id}"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, untagged) = server
        .get(
            &format!("/channels/{forum_id}/forum/posts/{rules_id}"),
            &bob,
        )
        .await;
    assert_eq!(untagged["tag_ids"], json!([]));
}

#[tokio::test]
async fn timeouts_block_messages_reactions_threads_and_voice_and_every_action_is_audited() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server
        .create_guild(&alice, "Modération", &[&bob, &carol, &dave])
        .await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let lobby = server.channel_of(&alice, guild_id, "voice").await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (status, first) = server.say(&bob, general, "avant l'exclusion").await;
    assert_eq!(status, StatusCode::OK);
    let first_id = first["id"].snowflake().expect("message id");
    let (status, joined) = server.join_voice(&bob, guild_id, lobby).await;
    assert_eq!(status, StatusCode::OK, "{joined}");

    let (status, _) = server.timeout(&bob, guild_id, &carol, Some(60)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, odd) = server.timeout(&alice, guild_id, &bob, Some(300)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{odd}");
    let (status, _) = server.timeout(&alice, guild_id, &alice, Some(60)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, applied) = server.timeout(&alice, guild_id, &bob, Some(600)).await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let until = applied["communication_disabled_until"]
        .as_i64()
        .expect("until");
    assert!((until - now_secs() - 600).abs() <= 5);
    let member_update = dispatch_where(&mut bob_ws, "GUILD_MEMBER_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id)
    })
    .await;
    assert_eq!(member_update["communication_disabled_until"], until);
    dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && data["channel_id"].is_null()
    })
    .await;

    let (status, refused) = server.say(&bob, general, "pendant").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["code"], 40035);
    let (status, _) = server
        .put(
            &format!("/channels/{general}/messages/{first_id}/reactions/{THUMBS_UP}"),
            &bob,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .post(
            &format!("/channels/{general}/messages/{first_id}/threads"),
            &bob,
            json!({ "name": "fil" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, voice) = server.join_voice(&bob, guild_id, lobby).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{voice}");
    assert_eq!(voice["code"], 40035);
    let (status, list) = server
        .get(&format!("/guilds/{guild_id}/timeouts"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list[0]["user_id"].snowflake(), Some(bob.id));

    let (status, lifted) = server.timeout(&alice, guild_id, &bob, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(lifted.get("communication_disabled_until").is_none());
    let (status, _) = server.say(&bob, general, "de retour").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.join_voice(&bob, guild_id, lobby).await;
    assert_eq!(status, StatusCode::OK);

    let renamed = server
        .create_channel(&alice, guild_id, "brouillon", "text")
        .await;
    let renamed_id = renamed["id"].snowflake().expect("channel id");
    let (status, _) = server
        .patch(
            &format!("/channels/{renamed_id}"),
            &alice,
            json!({ "name": "propre" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .delete(&format!("/channels/{renamed_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let role = server
        .role(&alice, guild_id, "Équipe", Permissions::empty(), 2)
        .await;
    let (status, _) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{role}"),
            &alice,
            json!({ "name": "Équipe A" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .delete(&format!("/channels/{general}/messages/{first_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .delete(&format!("/guilds/{guild_id}/members/{}", dave.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(
            &format!("/guilds/{guild_id}/bans/{}", carol.id),
            &alice,
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let actions = server.audit_actions(&alice, guild_id).await;
    for expected in [
        "channel_create",
        "channel_update",
        "channel_delete",
        "role_create",
        "role_update",
        "message_delete",
        "member_kick",
        "member_ban_add",
        "member_timeout",
    ] {
        assert!(
            actions.iter().any(|action| action == expected),
            "{expected}: {actions:?}"
        );
    }
    let timeouts = server
        .audit(
            &alice,
            guild_id,
            &format!("action_type=member_timeout&actor_id={}", alice.id),
        )
        .await;
    assert_eq!(timeouts.len(), 2);
    assert!(timeouts
        .iter()
        .all(|entry| entry["target_id"].snowflake() == Some(bob.id)));
    let (status, _) = server
        .get(&format!("/guilds/{guild_id}/audit-logs"), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn automod_rules_block_alert_time_out_and_respect_exemptions() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server
        .create_guild(&alice, "AutoMod", &[&bob, &carol, &dave])
        .await;
    let other_guild = server.create_guild(&carol, "Ailleurs", &[]).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let logs = server
        .create_channel(&alice, guild_id, "mod-logs", "text")
        .await;
    let logs_id = logs["id"].snowflake().expect("logs id");
    let free = server
        .create_channel(&alice, guild_id, "libre", "text")
        .await;
    let free_id = free["id"].snowflake().expect("free id");
    let trusted = server
        .role(&alice, guild_id, "Confiance", Permissions::empty(), 1)
        .await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let rules_path = format!("/guilds/{guild_id}/automod/rules");
    let (status, _) = server.get(&rules_path, &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for (label, refused) in [
        (
            "no keyword",
            json!({ "name": "Vide", "trigger_type": "keyword", "actions": [{ "type": "block_message" }] }),
        ),
        (
            "no action",
            json!({ "name": "Sans", "trigger_type": "invite", "actions": [] }),
        ),
        (
            "odd timeout",
            json!({ "name": "Long", "trigger_type": "invite", "actions": [{ "type": "timeout", "duration_secs": 5 }] }),
        ),
        (
            "foreign alert",
            json!({ "name": "Ailleurs", "trigger_type": "invite", "actions": [{ "type": "send_alert", "channel_id": Snowflake::from_u64(1) }] }),
        ),
    ] {
        let (status, body) = server.post(&rules_path, &alice, refused).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{label}: {body}");
    }
    let (status, words) = server
        .post(
            &rules_path,
            &alice,
            json!({
                "name": "Mots interdits",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["arnaque", "carte bleue"] },
                "actions": [
                    { "type": "block_message" },
                    { "type": "send_alert", "channel_id": logs_id },
                    { "type": "timeout", "duration_secs": 60 }
                ],
                "exempt_role_ids": [trusted],
                "exempt_channel_ids": [free_id]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{words}");
    let words_id = words["id"].snowflake().expect("rule id");
    let (status, _) = server
        .post(
            &rules_path,
            &alice,
            json!({
                "name": "Liens externes",
                "trigger_type": "link",
                "trigger_metadata": { "allow_list": ["example.org"] },
                "actions": [{ "type": "block_message" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .post(
            &rules_path,
            &alice,
            json!({ "name": "Invitations", "trigger_type": "invite", "actions": [{ "type": "block_message" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, mentions) = server
        .post(
            &rules_path,
            &alice,
            json!({
                "name": "Mentions",
                "trigger_type": "mention_spam",
                "trigger_metadata": { "mention_limit": 2 },
                "actions": [{ "type": "block_message" }, { "type": "send_alert", "channel_id": logs_id }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{mentions}");
    let (_, listed) = server.get(&rules_path, &alice).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(4));

    let (status, blocked) = server
        .say(&bob, general, "Une belle ARNAQUE, vraiment")
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(blocked["code"], 40034);
    assert!(blocked["message"]
        .as_str()
        .expect("message")
        .contains("Mots interdits"));
    let alert = dispatch_where(&mut alice_ws, "MESSAGE_CREATE", |data| {
        data["channel_id"].snowflake() == Some(logs_id)
    })
    .await;
    assert_eq!(alert["author_id"].snowflake(), Some(bob.id));
    assert_eq!(alert["automod"]["rule_name"], "Mots interdits");
    assert_eq!(alert["automod"]["matched"], "arnaque");
    assert_eq!(alert["automod"]["blocked"], true);
    assert_eq!(alert["automod"]["channel_id"].snowflake(), Some(general));
    let timed = dispatch_where(&mut bob_ws, "GUILD_MEMBER_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && data["communication_disabled_until"].is_i64()
    })
    .await;
    assert!(
        timed["communication_disabled_until"]
            .as_i64()
            .expect("until")
            > now_secs()
    );
    let (status, silenced) = server.say(&bob, general, "bonjour").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(silenced["code"], 40035);
    let (_, history) = server
        .get(&format!("/channels/{logs_id}/messages"), &alice)
        .await;
    assert_eq!(history[0]["automod"]["rule_name"], "Mots interdits");
    let alert_id = alert["id"].snowflake().expect("alert id");
    let (status, _) = server.timeout(&alice, guild_id, &bob, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .patch(
            &format!("/channels/{logs_id}/messages/{alert_id}"),
            &bob,
            json!({ "content": "effacé" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .delete(&format!("/channels/{logs_id}/messages/{alert_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let manager = server
        .role(&alice, guild_id, "Gestion", Permissions::MANAGE_GUILD, 2)
        .await;
    server.grant(&alice, guild_id, &dave, manager).await;
    let (status, _) = server
        .say(&dave, general, "un gestionnaire parle d'arnaque")
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = server.say(&bob, free_id, "pas d'arnaque ici").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .say(&alice, general, "le propriétaire parle d'arnaque")
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, links) = server.say(&bob, general, "voir https://evil.test/x").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(links["code"], 40034);
    let (status, _) = server
        .say(&bob, general, "doc : https://docs.example.org/guide")
        .await;
    assert_eq!(status, StatusCode::OK);
    let foreign_code = server.invite(&carol, other_guild).await;
    let (status, invite) = server
        .say(
            &bob,
            general,
            &format!("viens http://127.0.0.1/invite/{foreign_code}"),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{invite}");
    let own_code = server.invite(&alice, guild_id).await;
    let (status, _) = server
        .say(
            &bob,
            general,
            &format!("partage http://127.0.0.1/invite/{own_code}"),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, spam) = server
        .say(
            &bob,
            general,
            &format!("<@{}> <@{}> <@{}>", alice.id, carol.id, dave.id),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{spam}");
    let spam_alert = dispatch_where(&mut alice_ws, "MESSAGE_CREATE", |data| {
        data["channel_id"].snowflake() == Some(logs_id)
            && data["automod"]["rule_name"] == "Mentions"
    })
    .await;
    assert_eq!(spam_alert["automod"]["trigger_type"], "mention_spam");
    let (status, _) = server
        .say(&bob, general, &format!("<@{}> <@{}>", alice.id, carol.id))
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, clean) = server.say(&bob, general, "message propre").await;
    assert_eq!(status, StatusCode::OK);
    let clean_id = clean["id"].snowflake().expect("clean id");
    let (status, edited) = server
        .patch(
            &format!("/channels/{general}/messages/{clean_id}"),
            &bob,
            json!({ "content": "devenu une carte   bleue" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{edited}");
    let (status, _) = server.timeout(&alice, guild_id, &bob, None).await;
    assert_eq!(status, StatusCode::OK);

    server.grant(&alice, guild_id, &bob, trusted).await;
    let (status, _) = server
        .say(&bob, general, "arnaque permise au rôle de confiance")
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, disabled) = server
        .patch(
            &format!("{rules_path}/{words_id}"),
            &alice,
            json!({ "enabled": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disabled["enabled"], false);
    let (status, _) = server.say(&carol, general, "arnaque, règle coupée").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .delete(&format!("{rules_path}/{words_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .get(&format!("{rules_path}/{words_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let created = server
        .audit(
            &alice,
            guild_id,
            &format!("action_type=automod_rule_create&actor_id={}", alice.id),
        )
        .await;
    assert_eq!(created.len(), 4);
    let actions = server.audit_actions(&alice, guild_id).await;
    for expected in [
        "automod_rule_update",
        "automod_rule_delete",
        "automod_block_message",
    ] {
        assert!(
            actions.iter().any(|action| action == expected),
            "{expected}: {actions:?}"
        );
    }
    let blocks = server
        .audit(&alice, guild_id, "action_type=automod_block_message")
        .await;
    assert!(blocks.iter().all(|entry| entry["actor_id"].is_null()));
    assert!(blocks
        .iter()
        .any(|entry| entry["target_id"].snowflake() == Some(bob.id)));
    let system_timeouts = server
        .audit(&alice, guild_id, "action_type=member_timeout")
        .await;
    assert!(system_timeouts
        .iter()
        .any(|entry| entry["actor_id"].is_null()));
    let (status, _) = server
        .put(
            &format!("/guilds/{guild_id}/bans/{}", bob.id),
            &alice,
            Some(json!({ "delete_message_seconds": 3_600 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, kept) = server
        .get(&format!("/channels/{logs_id}/messages"), &alice)
        .await;
    assert!(kept
        .as_array()
        .expect("logs history")
        .iter()
        .any(|message| message["id"].snowflake() == Some(alert_id)
            && message["automod"]["rule_name"] == "Mots interdits"));
    let (_, purged) = server
        .get(&format!("/channels/{free_id}/messages"), &alice)
        .await;
    assert!(purged
        .as_array()
        .expect("free history")
        .iter()
        .all(|message| message["author_id"].snowflake() != Some(bob.id)));
}

struct Speaker {
    client: SfuClient,
    socket: UdpSocket,
    session: Option<String>,
}

impl Speaker {
    async fn bind(user_id: Snowflake) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("client socket");
        let local = socket.local_addr().expect("client address");
        Self {
            client: SfuClient::new(user_id, local, Instant::now()),
            socket,
            session: None,
        }
    }

    fn service(&mut self) {
        let mut buf = [0u8; 2048];
        loop {
            let now = Instant::now();
            if self.client.next_timeout() <= now {
                self.client.timeout(now);
            }
            let socket = &self.socket;
            self.client.drain(&mut |destination, payload| {
                let _ = socket.try_send_to(payload, destination);
            });
            match self.socket.try_recv_from(&mut buf) {
                Ok((len, source)) => {
                    self.client.handle(Instant::now(), source, &buf[..len]);
                }
                Err(_) => return,
            }
        }
    }

    fn speak(&mut self, payload: &[u8]) -> bool {
        let sent = self.client.send_frame(Instant::now(), payload);
        self.service();
        sent
    }
}

async fn settle(speakers: &mut [&mut Speaker], until: impl Fn(&[&mut Speaker]) -> bool) -> bool {
    let deadline = Instant::now() + MEDIA_TIMEOUT;
    while Instant::now() < deadline {
        for speaker in speakers.iter_mut() {
            speaker.service();
        }
        if until(speakers) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    until(speakers)
}

async fn idle(speakers: &mut [&mut Speaker], period: Duration) {
    let deadline = Instant::now() + period;
    while Instant::now() < deadline {
        for speaker in speakers.iter_mut() {
            speaker.service();
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

async fn negotiate(
    server: &TestServer,
    account: &Account,
    speaker: &mut Speaker,
    token: Option<&str>,
    sources: &[Snowflake],
) -> (StatusCode, Value) {
    let Some((sdp, subscriptions)) = speaker.client.offer(sources) else {
        return (StatusCode::OK, Value::Null);
    };
    let body = json!({
        "token": token,
        "session": if token.is_some() { None } else { speaker.session.clone() },
        "sdp": sdp,
        "subscriptions": serde_json::to_value(&subscriptions).expect("subscriptions"),
    });
    let (status, answer) = server.post("/voice/sfu", account, body).await;
    if status == StatusCode::OK {
        assert!(speaker
            .client
            .accept(answer["sdp"].as_str().expect("answer sdp")));
        speaker.session = answer["session"].as_str().map(str::to_owned);
    }
    (status, answer)
}

async fn enter(
    server: &TestServer,
    account: &Account,
    speaker: &mut Speaker,
    guild_id: Snowflake,
    channel_id: Snowflake,
    sources: &[Snowflake],
) {
    let (status, joined) = server.join_voice(account, guild_id, channel_id).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["mode"], "sfu", "{joined}");
    let token = joined["token"].as_str().expect("voice token").to_owned();
    let (status, answer) = negotiate(server, account, speaker, Some(&token), sources).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
}

async fn hears(
    listener: &mut Speaker,
    others: &mut [&mut Speaker],
    from: Snowflake,
    before: u64,
) -> bool {
    let mut all: Vec<&mut Speaker> = others.iter_mut().map(|speaker| &mut **speaker).collect();
    all.push(listener);
    let index = all.len() - 1;
    settle(&mut all, |speakers| {
        speakers[index].client.frames_from(from) > before
    })
    .await
}

#[tokio::test]
async fn voice_admin_moves_mutes_and_deafens_with_sfu_enforcement_and_priority_speaking() {
    let control = spawn_sfu().await;
    let server = spawn_server(Some(control)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server
        .create_guild(&alice, "Vocal", &[&bob, &carol, &dave])
        .await;
    let lobby = server.channel_of(&alice, guild_id, "voice").await;
    let annex = server
        .create_channel(&alice, guild_id, "Annexe", "voice")
        .await;
    let annex_id = annex["id"].snowflake().expect("annex id");
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (_bob_ws, _) = connect_as(&server, &bob).await;
    let (_carol_ws, _) = connect_as(&server, &carol).await;
    let (_dave_ws, _) = connect_as(&server, &dave).await;

    let mut a = Speaker::bind(alice.id).await;
    let mut b = Speaker::bind(bob.id).await;
    let mut c = Speaker::bind(carol.id).await;
    enter(&server, &alice, &mut a, guild_id, lobby, &[]).await;
    enter(&server, &bob, &mut b, guild_id, lobby, &[alice.id]).await;
    enter(
        &server,
        &carol,
        &mut c,
        guild_id,
        lobby,
        &[alice.id, bob.id],
    )
    .await;
    let (status, _) = negotiate(&server, &alice, &mut a, None, &[bob.id, carol.id]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        settle(&mut [&mut a, &mut b, &mut c], |speakers| speakers
            .iter()
            .all(|speaker| speaker.client.connected()))
        .await
    );
    b.speak(b"bob in the lobby");
    assert!(hears(&mut a, &mut [&mut b, &mut c], bob.id, 0).await);
    a.speak(b"alice in the lobby");
    assert!(hears(&mut c, &mut [&mut a, &mut b], alice.id, 0).await);

    let (status, _) = server
        .voice(&carol, guild_id, &bob, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .voice(&carol, guild_id, &bob, json!({ "channel_id": annex_id }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, muted) = server
        .voice(&alice, guild_id, &bob, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{muted}");
    assert_eq!(muted["server_mute"], true);
    dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && data["server_mute"] == true
    })
    .await;
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    let alice_heard = a.client.frames_from(bob.id);
    for _ in 0..5 {
        b.speak(b"muted by the server");
    }
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    assert_eq!(a.client.frames_from(bob.id), alice_heard);

    let (status, deafened) = server
        .voice(&alice, guild_id, &carol, json!({ "server_deaf": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{deafened}");
    assert_eq!(deafened["server_deaf"], true);
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    let carol_heard = c.client.frames_from(alice.id);
    for _ in 0..5 {
        a.speak(b"carol hears nothing");
    }
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    assert_eq!(c.client.frames_from(alice.id), carol_heard);
    let (status, _) = server
        .voice(&alice, guild_id, &carol, json!({ "server_deaf": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    a.speak(b"carol hears again");
    assert!(hears(&mut c, &mut [&mut a, &mut b], alice.id, carol_heard).await);

    let (status, moved) = server
        .voice(&alice, guild_id, &bob, json!({ "channel_id": annex_id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["channel_id"].snowflake(), Some(annex_id));
    assert_eq!(moved["server_mute"], true);
    dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id)
            && data["channel_id"].snowflake() == Some(annex_id)
    })
    .await;
    let mut b2 = Speaker::bind(bob.id).await;
    let mut d = Speaker::bind(dave.id).await;
    enter(&server, &bob, &mut b2, guild_id, annex_id, &[]).await;
    enter(&server, &dave, &mut d, guild_id, annex_id, &[bob.id]).await;
    let (status, _) = negotiate(&server, &bob, &mut b2, None, &[dave.id]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        settle(&mut [&mut b2, &mut d], |speakers| speakers
            .iter()
            .all(|speaker| speaker.client.connected()))
        .await
    );
    for _ in 0..5 {
        b2.speak(b"still muted after the move");
    }
    idle(&mut [&mut b2, &mut d], QUIET).await;
    assert_eq!(d.client.frames_from(bob.id), 0);
    let (status, _) = server
        .voice(&alice, guild_id, &bob, json!({ "server_mute": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    b2.speak(b"bob speaks in the annex");
    assert!(hears(&mut d, &mut [&mut b2], bob.id, 0).await);

    let (status, refused) = server
        .patch("/voice/state", &bob, json!({ "priority_speaking": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let speakers = server
        .role(
            &alice,
            guild_id,
            "Orateurs",
            Permissions::PRIORITY_SPEAKER,
            1,
        )
        .await;
    server.grant(&alice, guild_id, &bob, speakers).await;
    let (status, prioritized) = server
        .patch("/voice/state", &bob, json!({ "priority_speaking": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{prioritized}");
    assert_eq!(prioritized["priority_speaking"], true);
    dispatch_where(&mut alice_ws, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && data["priority_speaking"] == true
    })
    .await;
    let (status, silenced) = server
        .voice(&alice, guild_id, &bob, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(silenced.get("priority_speaking").is_none());
    let (status, _) = server
        .patch("/voice/state", &bob, json!({ "priority_speaking": true }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .voice(&alice, guild_id, &bob, json!({ "server_mute": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .patch("/voice/state", &bob, json!({ "priority_speaking": true }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, back) = server
        .voice(&alice, guild_id, &bob, json!({ "channel_id": lobby }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(back.get("priority_speaking").is_none());
    let (status, owner) = server
        .patch("/voice/state", &alice, json!({ "priority_speaking": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{owner}");
    assert_eq!(owner["priority_speaking"], true);
    let (status, plain) = server
        .patch(
            "/voice/state",
            &alice,
            json!({ "priority_speaking": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(plain.get("priority_speaking").is_none());

    let (status, _) = server
        .voice(&alice, guild_id, &dave, json!({ "disconnect": true }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let actions = server.audit_actions(&alice, guild_id).await;
    for expected in [
        "member_server_mute",
        "member_server_deafen",
        "member_move",
        "member_disconnect",
    ] {
        assert!(
            actions.iter().any(|action| action == expected),
            "{expected}: {actions:?}"
        );
    }
    let moves = server
        .audit(&alice, guild_id, "action_type=member_move")
        .await;
    assert_eq!(moves.len(), 2);
    assert!(moves
        .iter()
        .all(|entry| entry["target_id"].snowflake() == Some(bob.id)));
}
