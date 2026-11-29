use futures_util::{SinkExt, StreamExt};
use rcord_db::repos::{echo as echo_repo, users};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator, UserId};
use rcord_proto::permissions::Permissions;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j44 echo third wave passphrase";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;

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

    fn user(&self) -> UserId {
        UserId::from_u64(self.id.as_u64())
    }
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j44-unused");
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

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn guild_with(&self, owner: &Account, guests: &[&Account]) -> (String, String) {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Salle J44" }))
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

    async fn channel(&self, owner: &Account, guild_id: &str, name: &str) -> String {
        let (status, created) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": "text" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        created["id"].as_str().expect("channel id").to_string()
    }

    async fn hide(&self, owner: &Account, guild_id: &str, channel_id: &str) {
        let (status, hidden) = self
            .put(
                &format!("/channels/{channel_id}/overwrites/{guild_id}"),
                owner,
                json!({ "target_kind": "role", "deny": Permissions::VIEW_CHANNEL.bits() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{hidden}");
    }

    async fn say(&self, author: &Account, channel_id: &str, content: &str) -> String {
        let (status, posted) = self
            .post(
                &format!("/channels/{channel_id}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{posted}");
        posted["id"].as_str().expect("message id").to_string()
    }

    async fn dm(&self, from: &Account, to: &Account) -> String {
        let (status, opened) = self
            .post(
                "/dms",
                from,
                json!({ "recipient_ids": [to.id.to_string()] }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{opened}");
        opened["id"].as_str().expect("dm id").to_string()
    }

    async fn presence(&self, account: &Account) -> String {
        users::presence_status(&self.db.pool, account.user())
            .await
            .expect("presence")
            .as_str()
            .to_string()
    }

    async fn mentions_settled(&self, account: &Account, expected: usize) {
        let deadline = Instant::now() + FRAME_TIMEOUT;
        loop {
            let stored = echo_repo::mentions_of(&self.db.pool, account.user())
                .await
                .expect("stored mentions");
            if stored.len() >= expected {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "only {} mention(s) recorded",
                stored.len()
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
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

async fn connect(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": account.token() } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

#[tokio::test]
async fn an_absence_keeps_its_duration_and_ends_before_the_returning_message_is_answered() {
    let server = spawn_server().await;
    let alice = server.register("alice_j44").await;
    let bob = server.register("bob_j44").await;
    let (_, channel_id) = server.guild_with(&alice, &[&bob]).await;
    let (status, refused) = server
        .put(
            "/users/@me/afk",
            &alice,
            json!({ "reason": "Déjeuner", "duration_secs": 30 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, afk) = server
        .put(
            "/users/@me/afk",
            &alice,
            json!({ "reason": "Déjeuner", "duration_secs": 1800 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{afk}");
    let since = afk["since"].as_i64().expect("since");
    assert_eq!(afk["until"].as_i64(), Some(since + 1800));
    assert_eq!(server.presence(&alice).await, "idle");
    let (status, shown) = server.get("/users/@me/afk", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["until"], afk["until"]);

    let mut bob_socket = connect(&server, &bob).await;
    let mut alice_socket = connect(&server, &alice).await;
    let asked = server
        .say(&bob, &channel_id, &format!("<@{}> tu viens ?", alice.id))
        .await;
    let notice = dispatch_where(&mut bob_socket, "AFK_NOTICE", |_| true).await;
    assert_eq!(notice["message_id"], asked.as_str());
    assert_eq!(notice["users"][0]["until"], afk["until"]);
    server.mentions_settled(&alice, 1).await;

    server.say(&alice, &channel_id, "Me revoilà").await;
    let (status, current) = server.get("/users/@me/afk", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(current.is_null(), "absence still open: {current}");
    assert_eq!(server.presence(&alice).await, "online");
    assert!(!server.state.afk.contains(alice.user()));
    let back = dispatch_where(&mut alice_socket, "AFK_RETURN", |_| true).await;
    assert_eq!(back["reason"], "Déjeuner");
    assert_eq!(back["since"], since);
    assert_eq!(back["mentions"], 1);
    assert_eq!(back["missed"], 0);
    assert_eq!(back["channel_id"], channel_id.as_str());

    let (status, recap) = server.get("/users/@me/afk/mentions", &alice).await;
    assert_eq!(status, StatusCode::OK, "{recap}");
    assert!(recap.get("absence").is_none());
    assert_eq!(recap["mentions"][0]["message_id"], asked.as_str());
    assert_eq!(recap["mentions"][0]["author_id"], bob.id.to_string());
    assert!(recap["mentions"][0]["excerpt"]
        .as_str()
        .expect("excerpt")
        .ends_with("tu viens ?"));
    let (status, _) = server.delete("/users/@me/afk/mentions", &alice).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, emptied) = server.get("/users/@me/afk/mentions", &alice).await;
    assert_eq!(emptied["mentions"].as_array().map(Vec::len), Some(0));
    let (status, _) = server.delete("/users/@me/afk", &alice).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn an_absence_never_reveals_an_invisible_member_nor_lifts_do_not_disturb() {
    let server = spawn_server().await;
    let carol = server.register("carol_j44").await;
    let dave = server.register("dave_j44").await;
    for (account, chosen) in [(&carol, "offline"), (&dave, "dnd")] {
        let (status, set) = server
            .put("/users/@me/status", account, json!({ "status": chosen }))
            .await;
        assert_eq!(status, StatusCode::OK, "{set}");
        assert_eq!(server.presence(account).await, chosen);
        let (status, afk) = server
            .put("/users/@me/afk", account, json!({ "reason": "Ailleurs" }))
            .await;
        assert_eq!(status, StatusCode::OK, "{afk}");
        assert_eq!(server.presence(account).await, chosen);
        let (status, _) = server.delete("/users/@me/afk", account).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(server.presence(account).await, chosen);
    }
}

#[tokio::test]
async fn the_mention_recap_rechecks_access_and_counts_private_messages() {
    let server = spawn_server().await;
    let alice = server.register("alice_recap").await;
    let bob = server.register("bob_recap").await;
    let (guild_id, general) = server.guild_with(&bob, &[&alice]).await;
    let staff = server.channel(&bob, &guild_id, "équipe").await;
    let (status, _) = server
        .put("/users/@me/afk", &alice, json!({ "reason": "Train" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let mention = format!("<@{}> regarde ça", alice.id);
    let kept = server.say(&bob, &general, &mention).await;
    server.say(&bob, &staff, &mention).await;
    let erased = server.say(&bob, &general, &mention).await;
    let dm_id = server.dm(&bob, &alice).await;
    let (status, direct) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &bob,
            json!({ "content": "Tu as vu mon message ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{direct}");
    server.mentions_settled(&alice, 4).await;
    let (status, _) = server
        .delete(&format!("/channels/{general}/messages/{erased}"), &bob)
        .await;
    assert!(status.is_success(), "delete {status}");
    server.hide(&bob, &guild_id, &staff).await;

    let (status, saved) = server
        .post("/users/@me/saved-channel", &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let saved_id = saved["id"].as_str().expect("saved id");
    let (status, note) = server
        .post(
            &format!("/dms/{saved_id}/messages"),
            &alice,
            json!({ "content": "Penser au billet" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{note}");
    assert!(
        server.state.afk.contains(alice.user()),
        "a note to oneself does not end the absence"
    );

    let (status, recap) = server.get("/users/@me/afk/mentions", &alice).await;
    assert_eq!(status, StatusCode::OK, "{recap}");
    assert_eq!(recap["absence"]["reason"], "Train");
    let listed = recap["mentions"].as_array().expect("mentions");
    assert_eq!(listed.len(), 2, "{recap}");
    assert_eq!(listed[0]["message_id"], kept.as_str());
    assert_eq!(listed[0]["channel_id"], general.as_str());
    assert_eq!(listed[1]["dm_id"], dm_id.as_str());
    assert_eq!(listed[1]["excerpt"], "Tu as vu mon message ?");

    let (status, export) = server.get("/users/@me/export", &alice).await;
    assert_eq!(status, StatusCode::OK);
    let exported = export["echo"]["afk_mentions"]
        .as_array()
        .expect("exported mentions");
    assert_eq!(exported.len(), 2, "the export hides what the recap hides");
    assert!(exported.iter().all(
        |entry| entry["channel_id"] != staff.as_str() && entry["message_id"] != erased.as_str()
    ));
    assert_eq!(export["echo"]["afk"]["reason"], "Train");
    let (status, _) = server.delete("/users/@me/afk/mentions", &alice).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, still) = server.get("/users/@me/afk/mentions", &alice).await;
    assert_eq!(
        still["mentions"].as_array().map(Vec::len),
        Some(2),
        "the running absence keeps its recap"
    );
    let mut alice_socket = connect(&server, &alice).await;
    let (status, _) = server.delete("/users/@me/afk", &alice).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let back = dispatch_where(&mut alice_socket, "AFK_RETURN", |_| true).await;
    assert_eq!(
        back["mentions"], 2,
        "the return counts only what the recap can still show"
    );
    assert!(back.get("channel_id").is_none() && back.get("dm_id").is_none());
    let (_, closed) = server.get("/users/@me/afk/mentions", &alice).await;
    assert!(closed.get("absence").is_none());
    assert_eq!(closed["mentions"].as_array().map(Vec::len), Some(2));
    let (status, _) = server.delete("/users/@me/afk/mentions", &alice).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, cleared) = server.get("/users/@me/afk/mentions", &alice).await;
    assert_eq!(cleared["mentions"].as_array().map(Vec::len), Some(0));
}

#[tokio::test]
async fn racing_absences_and_messages_leave_the_book_and_the_database_agreeing() {
    let server = spawn_server().await;
    let alice = server.register("alice_race").await;
    let bob = server.register("bob_race").await;
    let (_, channel_id) = server.guild_with(&bob, &[&alice]).await;
    for round in 0..6 {
        let afk_path = "/users/@me/afk";
        let message_path = format!("/channels/{channel_id}/messages");
        let away = server.put(
            afk_path,
            &alice,
            json!({ "reason": format!("tour {round}") }),
        );
        let talk = server.post(
            &message_path,
            &alice,
            json!({ "content": format!("message {round}") }),
        );
        let ((away_status, _), (talk_status, _)) = tokio::join!(away, talk);
        assert_eq!(away_status, StatusCode::OK);
        assert_eq!(talk_status, StatusCode::OK);
        let stored = echo_repo::afk_of(&server.db.pool, alice.user())
            .await
            .expect("stored");
        assert_eq!(
            stored.is_some(),
            server.state.afk.contains(alice.user()),
            "round {round}: book and database disagree"
        );
        let (_, shown) = server.get(afk_path, &alice).await;
        assert_eq!(shown.is_null(), stored.is_none(), "round {round}");
        let presence = server.presence(&alice).await;
        assert_eq!(
            presence,
            if stored.is_some() { "idle" } else { "online" },
            "round {round}"
        );
        if stored.is_some() {
            server
                .say(&alice, &channel_id, &format!("retour {round}"))
                .await;
            assert!(!server.state.afk.contains(alice.user()), "round {round}");
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let (status, _) = server
        .put("/users/@me/afk", &alice, json!({ "reason": "dernier" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    server.say(&alice, &channel_id, "un").await;
    server.say(&alice, &channel_id, "deux").await;
    assert!(!server.state.afk.contains(alice.user()));
    assert!(echo_repo::afk_of(&server.db.pool, alice.user())
        .await
        .expect("stored")
        .is_none());
}

#[tokio::test]
async fn channel_and_server_statistics_count_only_what_the_reader_can_see() {
    let server = spawn_server().await;
    let owner = server.register("owner_stats").await;
    let reader = server.register("reader_stats").await;
    let stranger = server.register("stranger_stats").await;
    let (guild_id, general) = server.guild_with(&owner, &[&reader]).await;
    let staff = server.channel(&owner, &guild_id, "équipe").await;
    server.hide(&owner, &guild_id, &staff).await;
    for index in 0..3 {
        server
            .say(&owner, &general, &format!("annonce {index}"))
            .await;
    }
    server.say(&reader, &general, "merci").await;
    for index in 0..5 {
        server.say(&owner, &staff, &format!("secret {index}")).await;
    }

    let (status, channel) = server
        .get(&format!("/channels/{general}/echo-stats"), &reader)
        .await;
    assert_eq!(status, StatusCode::OK, "{channel}");
    assert_eq!(channel["messages"], 4);
    assert_eq!(channel["messages_week"], 4);
    assert_eq!(channel["authors"], 2);
    assert_eq!(channel["mine"], 1);
    assert_eq!(channel["window_days"], 30);
    assert_eq!(channel["top_authors"][0]["user_id"], owner.id.to_string());
    assert_eq!(channel["top_authors"][0]["messages"], 3);
    assert_eq!(channel["hours_utc"].as_array().map(Vec::len), Some(24));
    assert!(channel["first_message_at"].as_i64().is_some());

    let (status, hidden) = server
        .get(&format!("/channels/{staff}/echo-stats"), &reader)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{hidden}");
    let (status, owner_view) = server
        .get(&format!("/channels/{staff}/echo-stats"), &owner)
        .await;
    assert_eq!(status, StatusCode::OK, "{owner_view}");
    assert_eq!(owner_view["messages"], 5);

    let (status, guild) = server
        .get(&format!("/guilds/{guild_id}/echo-stats"), &reader)
        .await;
    assert_eq!(status, StatusCode::OK, "{guild}");
    assert_eq!(guild["messages"], 4, "the hidden channel is left out");
    assert_eq!(guild["members"], 2);
    assert_eq!(guild["new_members_week"], 2);
    assert!(guild["joined_at"].as_i64().is_some());
    assert_eq!(
        guild["visible_channels"].as_i64(),
        Some(2),
        "the text channel and the voice channel chat"
    );
    assert_eq!(
        guild["top_channels"].as_array().map(Vec::len),
        Some(1),
        "{guild}"
    );
    assert_eq!(guild["top_channels"][0]["channel_id"], general.as_str());
    let (status, owner_guild) = server
        .get(&format!("/guilds/{guild_id}/echo-stats"), &owner)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(owner_guild["messages"], 9);
    assert_eq!(owner_guild["top_channels"][0]["channel_id"], staff.as_str());

    let (status, _) = server
        .get(&format!("/guilds/{guild_id}/echo-stats"), &stranger)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .get(&format!("/channels/{general}/echo-stats"), &stranger)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_local_ai_stays_unreachable_while_it_is_switched_off() {
    let server = spawn_server().await;
    let alice = server.register("alice_noai").await;
    let (_, channel_id) = server.guild_with(&alice, &[]).await;
    let (status, companion) = server.get("/companion/status", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(companion["ask_enabled"], false);
    let (status, _) = server
        .post("/companion/ask", &alice, json!({ "question": "" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "404 before any validation");
    let (status, _) = server
        .post(
            "/companion/recap",
            &alice,
            json!({ "channel_id": channel_id, "count": 30 }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "404 before any validation");
}
