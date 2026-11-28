use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j40 boîte et sourdines";
const VIEW_CHANNEL: u64 = 1;
const FOREVER: i64 = 32_503_680_000;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(180);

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
        "rcord-e2e-j40-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn config_in(root: &Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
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

async fn spawn_server(label: &str) -> TestServer {
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.http = Arc::new(HttpPolicy::default());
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

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

fn now() -> i64 {
    rcord_server::api::messages::now_secs()
}

fn setting(scope: &str, scope_id: Snowflake, until: i64) -> Value {
    json!({
        "scope": scope,
        "scope_id": scope_id.to_string(),
        "level": "mentions",
        "muted_until": until,
        "suppress_everyone": false,
    })
}

fn muted_until(settings: &Value, scope: &str, scope_id: Snowflake) -> Option<Value> {
    settings["notifications"]
        .as_array()
        .expect("notifications")
        .iter()
        .find(|entry| entry["scope"] == scope && entry["scope_id"] == scope_id.to_string())
        .map(|entry| entry["muted_until"].clone())
}

fn entry_of(page: &Value, id: Snowflake) -> Option<Value> {
    page["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|entry| entry["channel_id"] == id.to_string())
        .cloned()
}

fn mention_ids(page: &Value) -> Vec<Snowflake> {
    page["mentions"]
        .as_array()
        .expect("mentions")
        .iter()
        .map(|entry| id_of(&entry["message"]["id"]))
        .collect()
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn call(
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
        self.call(Method::GET, path, Some(&account.token), None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(&account.token), Some(body))
            .await
    }

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, path, Some(&account.token), Some(body))
            .await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, Some(&account.token), Some(body))
            .await
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .call(
                Method::POST,
                "/auth/register",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn room(&self, owner: &Account, name: &str, members: &[&Account]) -> Room {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = id_of(&guild["id"]);
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        let (status, listed) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let general = listed
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .map(|channel| id_of(&channel["id"]))
            .expect("text channel");
        Room {
            guild: guild_id,
            general,
        }
    }

    async fn text_channel(&self, owner: &Account, guild: Snowflake, name: &str) -> Snowflake {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild}/channels"),
                owner,
                json!({ "name": name, "kind": "text" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{channel}");
        id_of(&channel["id"])
    }

    async fn say(&self, author: &Account, channel: Snowflake, content: &str) -> Snowflake {
        let (status, message) = self
            .post(
                &format!("/channels/{channel}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        id_of(&message["id"])
    }

    async fn open_dm(&self, account: &Account, recipients: &[&Account]) -> Snowflake {
        let ids: Vec<String> = recipients.iter().map(|peer| peer.id.to_string()).collect();
        let (status, dm) = self
            .post("/dms", account, json!({ "recipient_ids": ids }))
            .await;
        assert_eq!(status, StatusCode::OK, "{dm}");
        id_of(&dm["id"])
    }

    async fn whisper(&self, author: &Account, dm: Snowflake, content: &str) -> Snowflake {
        let (status, message) = self
            .post(
                &format!("/dms/{dm}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        id_of(&message["id"])
    }

    async fn deny(&self, owner: &Account, channel: Snowflake, member: &Account, deny: u64) {
        let (status, body) = self
            .put(
                &format!("/channels/{channel}/overwrites/{}", member.id),
                owner,
                json!({ "target_kind": "member", "allow": 0, "deny": deny }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn cleanup(&self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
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

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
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
    next_dispatch(&mut socket, "READY").await;
    socket
}

#[tokio::test]
async fn temporary_mutes_cover_guilds_channels_and_dms_and_expire_on_the_server() {
    let server = spawn_server("mutes").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, "Atelier", &[&bob, &carol]).await;
    let dm = server.open_dm(&alice, &[&bob]).await;
    let foreign = server.open_dm(&bob, &[&carol]).await;
    let start = now();

    let (status, refused) = server
        .patch(
            "/users/@me/settings",
            &alice,
            json!({ "notifications": [setting("dm", foreign, start + 60)] }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a dm outside the user: {refused}"
    );
    let (status, refused) = server
        .patch(
            "/users/@me/settings",
            &alice,
            json!({ "notifications": [{ "scope": "dm", "level": "mentions" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let (status, saved) = server
        .patch(
            "/users/@me/settings",
            &alice,
            json!({ "notifications": [
                setting("guild", room.guild, start + 900),
                setting("channel", room.general, start + 3_600),
                setting("dm", dm, start + 60),
            ] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(
        muted_until(&saved, "dm", dm),
        Some(json!(start + 60)),
        "{saved}"
    );
    let (_, shown) = server.get("/users/@me/settings", &alice).await;
    assert_eq!(
        muted_until(&shown, "guild", room.guild),
        Some(json!(start + 900))
    );
    assert_eq!(
        muted_until(&shown, "channel", room.general),
        Some(json!(start + 3_600))
    );
    assert_eq!(muted_until(&shown, "dm", dm), Some(json!(start + 60)));
    let (_, bobs) = server.get("/users/@me/settings", &bob).await;
    assert_eq!(
        muted_until(&bobs, "dm", dm),
        None,
        "a mute belongs to one user"
    );

    server.say(&bob, room.general, "bonjour l'atelier").await;
    server.whisper(&bob, dm, "tu es là ?").await;
    let (status, page) = server.get("/users/@me/inbox/unread", &alice).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let general = entry_of(&page, room.general).expect("muted channel listed");
    assert_eq!(general["kind"], "channel");
    assert_eq!(general["muted"], true);
    let direct = entry_of(&page, dm).expect("muted dm listed");
    assert_eq!(direct["kind"], "dm");
    assert_eq!(direct["muted"], true);

    let mut socket = connect_as(&server, &alice).await;
    let expired = rcord_server::timers::expire_mutes(&server.state, start + 61)
        .await
        .expect("sweep");
    assert_eq!(expired, 1, "one user woken");
    let update = next_dispatch(&mut socket, "USER_SETTINGS_UPDATE").await;
    assert_eq!(
        muted_until(&update, "dm", dm),
        Some(Value::Null),
        "{update}"
    );
    assert_eq!(
        muted_until(&update, "guild", room.guild),
        Some(json!(start + 900))
    );
    let (_, page) = server.get("/users/@me/inbox/unread", &alice).await;
    assert!(entry_of(&page, dm).expect("dm").get("muted").is_none());
    assert_eq!(
        entry_of(&page, room.general).expect("channel")["muted"],
        true
    );

    let expired = rcord_server::timers::expire_mutes(&server.state, start + 3_600)
        .await
        .expect("sweep");
    assert_eq!(expired, 1);
    let update = next_dispatch(&mut socket, "USER_SETTINGS_UPDATE").await;
    assert_eq!(muted_until(&update, "guild", room.guild), Some(Value::Null));
    assert_eq!(
        muted_until(&update, "channel", room.general),
        Some(Value::Null)
    );

    let (status, _) = server
        .patch(
            "/users/@me/settings",
            &alice,
            json!({ "notifications": [setting("dm", dm, FOREVER), setting("guild", room.guild, now() + 1)] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    next_dispatch(&mut socket, "USER_SETTINGS_UPDATE").await;
    tokio::spawn(rcord_server::timers::run_every(
        server.state.clone(),
        Duration::from_secs(60),
        Duration::from_millis(200),
    ));
    let woken = next_dispatch(&mut socket, "USER_SETTINGS_UPDATE").await;
    assert_eq!(
        muted_until(&woken, "guild", room.guild),
        Some(Value::Null),
        "the running server lifts a one-second mute by itself"
    );
    assert_eq!(
        muted_until(&woken, "dm", dm),
        Some(json!(FOREVER)),
        "a mute until reactivation never expires"
    );
    let (status, cleared) = server
        .patch(
            "/users/@me/settings",
            &alice,
            json!({ "reset": [{ "scope": "dm", "scope_id": dm.to_string() }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(muted_until(&cleared, "dm", dm), None);
    server.cleanup().await;
}

#[tokio::test]
async fn the_unified_inbox_lists_unread_and_mentions_and_acknowledges_within_permissions() {
    let server = spawn_server("inbox").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let room = server.room(&bob, "Quartier", &[&alice, &carol]).await;
    let other = server.room(&carol, "Ailleurs", &[&alice]).await;
    let lonely = server.room(&dave, "Seul", &[]).await;
    let secret = server.text_channel(&bob, room.guild, "secret").await;
    let dm = server.open_dm(&bob, &[&alice]).await;
    let foreign = server.open_dm(&bob, &[&carol]).await;

    let here = server
        .say(&bob, room.general, &format!("<@{}> regarde ça", alice.id))
        .await;
    let hidden = server
        .say(&bob, secret, &format!("<@{}> secret", alice.id))
        .await;
    let away = server
        .say(&carol, other.general, &format!("<@{}> ailleurs", alice.id))
        .await;
    let private = server.whisper(&bob, dm, "un mot privé").await;
    server.whisper(&bob, foreign, "pour carol").await;

    let (status, mentions) = server.get("/users/@me/mentions", &alice).await;
    assert_eq!(status, StatusCode::OK, "{mentions}");
    let listed = mention_ids(&mentions);
    assert!(listed.contains(&here) && listed.contains(&hidden) && listed.contains(&away));
    let (status, scoped) = server
        .get(
            &format!("/users/@me/mentions?guild_id={}", room.guild),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{scoped}");
    let scoped_ids = mention_ids(&scoped);
    assert!(scoped_ids.contains(&here) && scoped_ids.contains(&hidden));
    assert!(!scoped_ids.contains(&away), "another guild stays out");
    assert!(scoped["mentions"]
        .as_array()
        .expect("mentions")
        .iter()
        .all(|entry| entry["kind"] == "channel" && entry["guild_id"] == room.guild.to_string()));
    let (status, _) = server
        .get(
            &format!("/users/@me/mentions?guild_id={}", lonely.guild),
            &alice,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "no mentions of a foreign guild"
    );

    let (status, page) = server.get("/users/@me/inbox/unread", &alice).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(
        entry_of(&page, room.general).expect("general")["mention_count"],
        1
    );
    assert_eq!(entry_of(&page, secret).expect("secret")["mention_count"], 1);
    assert_eq!(entry_of(&page, dm).expect("dm")["unread_count"], 1);
    assert_eq!(
        id_of(&entry_of(&page, dm).expect("dm")["last_message_id"]),
        private
    );
    assert!(
        entry_of(&page, foreign).is_none(),
        "a foreign dm never shows"
    );
    assert_eq!(
        page["total"],
        page["entries"].as_array().expect("entries").len()
    );
    let (status, guild_page) = server
        .get(
            &format!("/users/@me/inbox/unread?guild_id={}", room.guild),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(entry_of(&guild_page, dm).is_none());
    assert!(entry_of(&guild_page, other.general).is_none());
    assert!(entry_of(&guild_page, room.general).is_some());
    let (status, _) = server
        .get(
            &format!("/users/@me/inbox/unread?guild_id={}", lonely.guild),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    server.deny(&bob, secret, &alice, VIEW_CHANNEL).await;
    let (_, mentions) = server.get("/users/@me/mentions", &alice).await;
    assert!(
        !mention_ids(&mentions).contains(&hidden),
        "a mention in a hidden channel disappears"
    );
    let (_, page) = server.get("/users/@me/inbox/unread", &alice).await;
    assert!(
        entry_of(&page, secret).is_none(),
        "hidden channel leaves the unread list"
    );

    for (body, expected) in [
        (json!({}), StatusCode::BAD_REQUEST),
        (
            json!({ "all": true, "channel_ids": [room.general.to_string()] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "channel_ids": [secret.to_string()] }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "dm_ids": [foreign.to_string()] }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "channel_ids": [lonely.general.to_string()] }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "channel_ids": [dm.to_string()] }),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (status, answer) = server
            .post("/users/@me/inbox/ack", &alice, body.clone())
            .await;
        assert_eq!(status, expected, "{body} -> {answer}");
    }
    let (_, page) = server.get("/users/@me/inbox/unread", &alice).await;
    assert!(
        entry_of(&page, room.general).is_some(),
        "refused requests change nothing"
    );

    let mut socket = connect_as(&server, &alice).await;
    let (status, acked) = server
        .post(
            "/users/@me/inbox/ack",
            &alice,
            json!({ "channel_ids": [room.general.to_string(), room.general.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{acked}");
    let states = acked["read_states"].as_array().expect("read states");
    assert_eq!(states.len(), 1);
    assert_eq!(states[0]["mention_count"], 0);
    assert_eq!(id_of(&states[0]["last_read_message_id"]), here);
    let announced = next_dispatch(&mut socket, "MESSAGE_ACK").await;
    assert_eq!(id_of(&announced["channel_id"]), room.general);
    let (_, page) = server.get("/users/@me/inbox/unread", &alice).await;
    assert!(entry_of(&page, room.general).is_none());
    assert!(entry_of(&page, dm).is_some());
    assert!(entry_of(&page, other.general).is_some());

    let (status, everything) = server
        .post("/users/@me/inbox/ack", &alice, json!({ "all": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{everything}");
    let states = everything["read_states"].as_array().expect("read states");
    assert!(states
        .iter()
        .any(|entry| entry["channel_id"] == dm.to_string() && entry["unread_count"] == 0));
    assert!(states
        .iter()
        .any(|entry| entry["channel_id"] == other.general.to_string()));
    assert!(states
        .iter()
        .all(|entry| entry["channel_id"] != secret.to_string()));
    let mut acked_places = Vec::new();
    for _ in 0..2 {
        let announced = next_dispatch(&mut socket, "MESSAGE_ACK").await;
        acked_places.push(id_of(&announced["channel_id"]));
    }
    assert!(acked_places.contains(&dm) && acked_places.contains(&other.general));
    let (_, page) = server.get("/users/@me/inbox/unread", &alice).await;
    assert_eq!(page["total"], 0, "{page}");
    let (_, carols) = server.get("/users/@me/inbox/unread", &carol).await;
    assert!(
        entry_of(&carols, foreign).is_some(),
        "another user's inbox is untouched"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn closing_a_direct_message_hides_it_until_the_next_message() {
    let server = spawn_server("close").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    server.room(&alice, "Salon", &[&bob, &carol]).await;
    for friend in [&bob, &carol] {
        let (status, asked) = server
            .post(
                "/friends",
                &alice,
                json!({ "user_id": friend.id.to_string() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{asked}");
        let (status, accepted) = server
            .put(&format!("/friends/{}", alice.id), friend, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{accepted}");
    }
    let dm = server.open_dm(&alice, &[&bob]).await;
    let group = server.open_dm(&alice, &[&bob, &carol]).await;
    server.whisper(&bob, dm, "premier").await;

    let mut socket = connect_as(&server, &alice).await;
    let (status, refused) = server
        .post(&format!("/dms/{group}/close"), &alice, json!({}))
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a group is left, not closed: {refused}"
    );
    let (status, _) = server
        .post(&format!("/dms/{dm}/close"), &carol, json!({}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, closed) = server
        .post(&format!("/dms/{dm}/close"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    let gone = next_dispatch(&mut socket, "DM_DELETE").await;
    assert_eq!(id_of(&gone["id"]), dm);
    let listed_ids = |list: &Value| -> Vec<Snowflake> {
        list.as_array()
            .expect("dms")
            .iter()
            .map(|entry| id_of(&entry["id"]))
            .collect()
    };
    let (_, list) = server.get("/dms", &alice).await;
    assert!(!listed_ids(&list).contains(&dm));
    assert!(listed_ids(&list).contains(&group));
    let (_, bobs) = server.get("/dms", &bob).await;
    assert!(listed_ids(&bobs).contains(&dm), "closing is personal");
    let (status, history) = server.get(&format!("/dms/{dm}/messages"), &alice).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the history stays readable: {history}"
    );

    server.whisper(&bob, dm, "tu es revenue ?").await;
    let back = next_dispatch(&mut socket, "DM_MESSAGE_CREATE").await;
    assert_eq!(id_of(&back["channel"]["id"]), dm);
    let (_, list) = server.get("/dms", &alice).await;
    assert!(listed_ids(&list).contains(&dm), "a new message reopens it");

    let (status, _) = server
        .post(&format!("/dms/{dm}/close"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let reopened = server.open_dm(&alice, &[&bob]).await;
    assert_eq!(reopened, dm);
    let (_, list) = server.get("/dms", &alice).await;
    assert!(
        listed_ids(&list).contains(&dm),
        "opening the conversation again reopens it"
    );
    server.cleanup().await;
}
