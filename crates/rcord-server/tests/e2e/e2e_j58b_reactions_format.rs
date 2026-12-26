use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::header::AUTHORIZATION;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(500);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j58b super reactions et barre";
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const ADD_REACTIONS: u64 = 1 << 13;
const INTENT_GUILDS: u64 = 1;
const INTENT_GUILD_MESSAGES: u64 = 1 << 9;
const INTENT_GUILD_REACTIONS: u64 = 1 << 10;
const LIMIT_CODE: i64 = 40140;
const UNAVAILABLE_CODE: i64 = 40141;

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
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
        "rcord-e2e-j58b-{label}-{}-{stamp}",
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

async fn spawn_server(label: &str, per_hour: u32) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    state.super_reactions_per_hour = per_hour;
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
        files,
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

fn encoded(emoji: &str) -> String {
    emoji.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

fn reaction(channel: Snowflake, message: Snowflake, emoji: &str, burst: bool) -> String {
    let query = if burst { "?burst=true" } else { "" };
    format!(
        "/channels/{channel}/messages/{message}/reactions/{}{query}",
        encoded(emoji)
    )
}

fn dm_reaction(dm: Snowflake, message: Snowflake, emoji: &str, burst: bool) -> String {
    let query = if burst { "?burst=true" } else { "" };
    format!(
        "/dms/{dm}/messages/{message}/reactions/{}{query}",
        encoded(emoji)
    )
}

fn entry<'a>(summaries: &'a Value, emoji: &str) -> &'a Value {
    summaries
        .as_array()
        .unwrap_or_else(|| panic!("summaries in {summaries}"))
        .iter()
        .find(|summary| summary["emoji"] == emoji)
        .unwrap_or_else(|| panic!("{emoji} in {summaries}"))
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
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
            .header(AUTHORIZATION, &account.authorization);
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

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, Some(body)).await
    }

    async fn react(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, None).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": PASSWORD }))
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

    async fn reactions_seen(
        &self,
        account: &Account,
        channel: Snowflake,
        message: Snowflake,
    ) -> Value {
        let (status, listed) = self
            .get(&format!("/channels/{channel}/messages"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed
            .as_array()
            .expect("messages")
            .iter()
            .find(|entry| id_of(&entry["id"]) == message)
            .map(|entry| entry["reactions"].clone())
            .expect("the message in its channel")
    }

    async fn refused(&self, path: &str, account: &Account, status: StatusCode, code: i64) -> Value {
        let (got, body) = self.react(path, account).await;
        assert_eq!(got, status, "{path}: {body}");
        assert_eq!(body["code"], code, "{path}: {body}");
        body
    }

    async fn cleanup(self) {
        let _ = tokio::fs::remove_dir_all(&self.files).await;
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

async fn never_dispatched(socket: &mut Socket, needle: &str) {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                let name = frame["t"].as_str().unwrap_or_default();
                assert!(!name.contains(needle), "unexpected {name}: {frame}");
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => return,
        }
    }
}

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    let hello = next_frame(&mut socket).await;
    assert_eq!(hello["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": account.identify } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    next_dispatch(&mut socket, "READY").await;
    socket
}

#[tokio::test]
async fn a_normal_and_a_super_reaction_coexist_survive_a_reload_and_carry_burst() {
    let server = spawn_server("coexist", 20).await;
    let alice = server.register("alice_j58b").await;
    let bob = server.register("bob_j58b").await;
    let room = server.room(&alice, "Réactions", &[&bob]).await;
    let message = server.say(&alice, room.general, "Nouvelle version !").await;
    let mut alice_socket = connect_as(&server, &alice).await;

    let (status, first) = server
        .react(&reaction(room.general, message, "🔥", false), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let fire = entry(&first, "🔥");
    assert_eq!(fire["count"], 1);
    assert_eq!(fire["count_details"], json!({ "normal": 1, "burst": 0 }));
    assert_eq!(
        (fire["me"].clone(), fire["me_burst"].clone()),
        (json!(true), json!(false))
    );
    let normal = next_dispatch(&mut alice_socket, "REACTION_ADD").await;
    assert_eq!(normal["burst"], false, "{normal}");
    assert_eq!(normal["emoji"], "🔥");

    let (status, both) = server
        .react(&reaction(room.general, message, "🔥", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{both}");
    let fire = entry(&both, "🔥");
    assert_eq!(fire["count"], 2);
    assert_eq!(fire["count_details"], json!({ "normal": 1, "burst": 1 }));
    assert_eq!(
        (fire["me"].clone(), fire["me_burst"].clone()),
        (json!(true), json!(true))
    );
    let burst = next_dispatch(&mut alice_socket, "REACTION_ADD").await;
    assert_eq!(burst["burst"], true, "{burst}");
    assert_eq!(id_of(&burst["user_id"]), bob.id);
    assert_eq!(id_of(&burst["message_id"]), message);

    let (status, again) = server
        .react(&reaction(room.general, message, "🔥", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(entry(&again, "🔥")["count_details"]["burst"], 1);
    never_dispatched(&mut alice_socket, "REACTION_").await;

    let seen = server.reactions_seen(&alice, room.general, message).await;
    let fire = entry(&seen, "🔥");
    assert_eq!(fire["count"], 2);
    assert_eq!(fire["count_details"], json!({ "normal": 1, "burst": 1 }));
    assert_eq!(
        (fire["me"].clone(), fire["me_burst"].clone()),
        (json!(false), json!(false))
    );

    let (status, supers) = server
        .get(&reaction(room.general, message, "🔥", true), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{supers}");
    assert_eq!(supers["burst"], true);
    assert_eq!(supers["count"], 1);
    assert_eq!(id_of(&supers["users"][0]["id"]), bob.id);
    let (status, normals) = server
        .get(&reaction(room.general, message, "🔥", false), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{normals}");
    assert_eq!(normals["burst"], false);
    assert_eq!(normals["count"], 1);

    let (status, details) = server
        .get(
            &format!("/channels/{}/messages/{message}/reactions", room.general),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{details}");
    let kinds: Vec<(Value, Value)> = details
        .as_array()
        .expect("details")
        .iter()
        .map(|kind| (kind["emoji"].clone(), kind["burst"].clone()))
        .collect();
    assert_eq!(
        kinds,
        [(json!("🔥"), json!(false)), (json!("🔥"), json!(true))]
    );

    let (status, removed) = server
        .delete(&reaction(room.general, message, "🔥", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(
        entry(&removed, "🔥")["count_details"],
        json!({ "normal": 1, "burst": 0 })
    );
    let gone = next_dispatch(&mut alice_socket, "REACTION_REMOVE").await;
    assert_eq!(gone["burst"], true, "{gone}");
    let (status, twice) = server
        .delete(&reaction(room.general, message, "🔥", true), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{twice}");
    let reloaded = server.reactions_seen(&bob, room.general, message).await;
    let fire = entry(&reloaded, "🔥");
    assert_eq!(fire["count"], 1);
    assert_eq!(
        (fire["me"].clone(), fire["me_burst"].clone()),
        (json!(true), json!(false))
    );

    let (status, dm) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = id_of(&dm["id"]);
    let (status, private) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "Entre nous" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{private}");
    let private_id = id_of(&private["id"]);
    let (status, summary) = server
        .react(&dm_reaction(dm_id, private_id, "👍", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    assert_eq!(
        entry(&summary, "👍")["count_details"],
        json!({ "normal": 0, "burst": 1 })
    );
    let direct = next_dispatch(&mut alice_socket, "DM_REACTION_ADD").await;
    assert_eq!(direct["burst"], true, "{direct}");
    let (status, direct_users) = server
        .get(&dm_reaction(dm_id, private_id, "👍", true), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{direct_users}");
    assert_eq!(direct_users["burst"], true);
    assert_eq!(id_of(&direct_users["users"][0]["id"]), bob.id);
    let (status, direct_details) = server
        .get(
            &format!("/dms/{dm_id}/messages/{private_id}/reactions"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{direct_details}");
    assert_eq!(direct_details[0]["burst"], true, "{direct_details}");
    let (status, _) = server
        .delete(&dm_reaction(dm_id, private_id, "👍", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let direct_gone = next_dispatch(&mut alice_socket, "DM_REACTION_REMOVE").await;
    assert_eq!(direct_gone["burst"], true, "{direct_gone}");
    server.cleanup().await;
}

#[tokio::test]
async fn the_hourly_cap_refuses_clearly_and_a_server_can_only_lower_it() {
    let server = spawn_server("cap", 3).await;
    let alice = server.register("alice_cap").await;
    let bob = server.register("bob_cap").await;
    let carol = server.register("carol_cap").await;
    let stranger = server.register("dave_cap").await;
    let room = server.room(&alice, "Plafond", &[&bob, &carol]).await;
    let message = server.say(&alice, room.general, "Votez !").await;
    let setting = format!("/guilds/{}/super-reactions", room.guild);
    let mut bob_socket = connect_as(&server, &bob).await;

    let (status, shown) = server.get(&setting, &bob).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["per_hour"], Value::Null);
    assert_eq!(shown["instance_limit"], 3);
    assert_eq!(shown["effective"], 3);
    let (status, hidden) = server.get(&setting, &stranger).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{hidden}");
    let (status, denied) = server.put(&setting, &bob, json!({ "per_hour": 1 })).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");
    let (status, raised) = server.put(&setting, &alice, json!({ "per_hour": 4 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{raised}");
    let (status, lowered) = server.put(&setting, &alice, json!({ "per_hour": 2 })).await;
    assert_eq!(status, StatusCode::OK, "{lowered}");
    assert_eq!(lowered["per_hour"], 2);
    assert_eq!(lowered["effective"], 2);
    let announced = next_dispatch(&mut bob_socket, "GUILD_SUPER_REACTIONS_UPDATE").await;
    assert_eq!(announced["effective"], 2, "{announced}");
    assert_eq!(id_of(&announced["guild_id"]), room.guild);
    let (status, audit) = server
        .get(&format!("/guilds/{}/audit-logs", room.guild), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert!(
        audit.to_string().contains("super_reactions_per_hour"),
        "{audit}"
    );

    let quota_path = format!("/users/@me/super-reactions?guild_id={}", room.guild);
    let (status, quota) = server.get(&quota_path, &bob).await;
    assert_eq!(status, StatusCode::OK, "{quota}");
    assert_eq!(quota["scope"], "guild");
    assert_eq!(
        (quota["limit"].clone(), quota["remaining"].clone()),
        (json!(2), json!(2))
    );
    assert_eq!(quota["reset_at"], Value::Null);
    for emoji in ["😀", "😃"] {
        let (status, body) = server
            .react(&reaction(room.general, message, emoji, true), &bob)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let refusal = server
        .refused(
            &reaction(room.general, message, "😄", true),
            &bob,
            StatusCode::BAD_REQUEST,
            LIMIT_CODE,
        )
        .await;
    assert!(
        refusal["message"]
            .as_str()
            .is_some_and(|text| text.contains("limit")),
        "{refusal}"
    );
    let (status, normal) = server
        .react(&reaction(room.general, message, "😄", false), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{normal}");
    let (status, _) = server
        .delete(&reaction(room.general, message, "😃", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    server
        .refused(
            &reaction(room.general, message, "😃", true),
            &bob,
            StatusCode::BAD_REQUEST,
            LIMIT_CODE,
        )
        .await;
    let (status, spent) = server.get(&quota_path, &bob).await;
    assert_eq!(status, StatusCode::OK, "{spent}");
    assert_eq!(spent["remaining"], 0);
    assert!(spent["reset_at"].as_i64().is_some(), "{spent}");
    let seen = server.reactions_seen(&alice, room.general, message).await;
    assert_eq!(entry(&seen, "😄")["count_details"]["burst"], 0);

    let (status, dm) = server
        .post(
            "/dms",
            &bob,
            json!({ "recipient_ids": [alice.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = id_of(&dm["id"]);
    let (status, private) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "Et ici ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{private}");
    let private_id = id_of(&private["id"]);
    let (status, body) = server
        .react(&dm_reaction(dm_id, private_id, "🎉", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    server
        .refused(
            &dm_reaction(dm_id, private_id, "👍", true),
            &bob,
            StatusCode::BAD_REQUEST,
            LIMIT_CODE,
        )
        .await;
    let (status, instance) = server.get("/users/@me/super-reactions", &bob).await;
    assert_eq!(status, StatusCode::OK, "{instance}");
    assert_eq!(instance["scope"], "instance");
    assert_eq!(
        (instance["limit"].clone(), instance["remaining"].clone()),
        (json!(3), json!(0))
    );
    let (status, foreign) = server.get(&quota_path, &stranger).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{foreign}");

    let (status, closed) = server.put(&setting, &alice, json!({ "per_hour": 0 })).await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    assert_eq!(closed["effective"], 0);
    server
        .refused(
            &reaction(room.general, message, "🎉", true),
            &carol,
            StatusCode::FORBIDDEN,
            UNAVAILABLE_CODE,
        )
        .await;
    let (status, plain) = server
        .react(&reaction(room.general, message, "🎉", false), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{plain}");
    let (status, cleared) = server
        .put(&setting, &alice, json!({ "per_hour": null }))
        .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["effective"], 3);
    let (status, reopened) = server
        .react(&reaction(room.general, message, "🎉", true), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{reopened}");
    server.cleanup().await;

    let closed_instance = spawn_server("closed", 0).await;
    let erin = closed_instance.register("erin_cap").await;
    let frank = closed_instance.register("frank_cap").await;
    let room = closed_instance.room(&erin, "Fermé", &[&frank]).await;
    let message = closed_instance
        .say(&erin, room.general, "Rien de spécial")
        .await;
    closed_instance
        .refused(
            &reaction(room.general, message, "🔥", true),
            &frank,
            StatusCode::FORBIDDEN,
            UNAVAILABLE_CODE,
        )
        .await;
    let (status, refused) = closed_instance
        .put(
            &format!("/guilds/{}/super-reactions", room.guild),
            &erin,
            json!({ "per_hour": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, plain) = closed_instance
        .react(&reaction(room.general, message, "🔥", false), &frank)
        .await;
    assert_eq!(status, StatusCode::OK, "{plain}");
    closed_instance.cleanup().await;
}

#[tokio::test]
async fn a_bot_reads_super_reactions_but_cannot_send_one() {
    let server = spawn_server("bot", 20).await;
    let alice = server.register("alice_bot").await;
    let bob = server.register("bob_bot").await;
    let room = server.room(&alice, "Robots", &[&bob]).await;
    let message = server
        .say(&alice, room.general, "Les robots regardent")
        .await;
    let (status, created) = server
        .post(
            "/applications",
            &alice,
            json!({ "name": "Compteur", "description": "Compte les réactions" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let token = created["token"].as_str().expect("bot token");
    let application = id_of(&created["application"]["id"]);
    let robot = Account {
        authorization: format!("Bot {token}"),
        identify: format!("Bot {token}"),
        id: id_of(&created["application"]["bot"]["id"]),
    };
    let (status, installed) = server
        .post(
            &format!("/applications/{application}/install"),
            &alice,
            json!({ "guild_id": room.guild, "permissions": VIEW_CHANNEL | SEND_MESSAGES | ADD_REACTIONS }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let (status, intents) = server
        .put(
            &format!("/applications/{application}/intents"),
            &alice,
            json!({ "intents": INTENT_GUILDS | INTENT_GUILD_MESSAGES | INTENT_GUILD_REACTIONS }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{intents}");
    let mut robot_socket = connect_as(&server, &robot).await;

    let (status, _) = server
        .react(&reaction(room.general, message, "🚀", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let seen = next_dispatch(&mut robot_socket, "REACTION_ADD").await;
    assert_eq!(seen["burst"], true, "{seen}");
    assert_eq!(seen["emoji"], "🚀");
    let read = server.reactions_seen(&robot, room.general, message).await;
    assert_eq!(
        entry(&read, "🚀")["count_details"],
        json!({ "normal": 0, "burst": 1 })
    );
    let (status, users) = server
        .get(&reaction(room.general, message, "🚀", true), &robot)
        .await;
    assert_eq!(status, StatusCode::OK, "{users}");
    assert_eq!(users["burst"], true);
    assert_eq!(id_of(&users["users"][0]["id"]), bob.id);

    server
        .refused(
            &reaction(room.general, message, "🚀", true),
            &robot,
            StatusCode::FORBIDDEN,
            UNAVAILABLE_CODE,
        )
        .await;
    let (status, normal) = server
        .react(&reaction(room.general, message, "🚀", false), &robot)
        .await;
    assert_eq!(status, StatusCode::OK, "{normal}");
    let mine = next_dispatch(&mut robot_socket, "REACTION_ADD").await;
    assert_eq!(mine["burst"], false, "{mine}");
    assert_eq!(id_of(&mine["user_id"]), robot.id);
    let (status, quota) = server.get("/users/@me/super-reactions", &robot).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{quota}");
    let (status, setting) = server
        .put(
            &format!("/guilds/{}/super-reactions", room.guild),
            &robot,
            json!({ "per_hour": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{setting}");

    let (status, _) = server
        .put(
            &format!("/guilds/{}/super-reactions", room.guild),
            &alice,
            json!({ "per_hour": 5 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let update = next_dispatch(&mut robot_socket, "GUILD_SUPER_REACTIONS_UPDATE").await;
    assert_eq!(update["per_hour"], 5, "{update}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_reaction_role_stays_while_either_kind_of_the_emoji_remains() {
    let server = spawn_server("roles", 20).await;
    let alice = server.register("alice_role").await;
    let bob = server.register("bob_role").await;
    let room = server.room(&alice, "Rôles", &[&bob]).await;
    let role_message = server
        .say(
            &alice,
            room.general,
            "Réagissez avec ✅ pour le rôle Joueur.",
        )
        .await;
    let (status, role) = server
        .post(
            &format!("/guilds/{}/roles", room.guild),
            &alice,
            json!({ "name": "Joueur", "permissions": 0, "position": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{role}");
    let gamer = id_of(&role["id"]);
    let (status, rule) = server
        .post(
            &format!("/guilds/{}/automations", room.guild),
            &alice,
            json!({
                "name": "Rôles par réaction",
                "trigger": { "type": "reaction_add", "channel_id": room.general, "message_id": role_message, "emoji": "✅" },
                "actions": [{ "type": "assign_role", "role_id": gamer }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    let mut watcher = connect_as(&server, &alice).await;
    let holds = |update: &Value| {
        update["role_ids"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(&gamer.to_string())))
    };

    let (status, _) = server
        .react(&reaction(room.general, role_message, "✅", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let granted = next_dispatch(&mut watcher, "GUILD_MEMBER_UPDATE").await;
    assert!(holds(&granted), "{granted}");
    let (status, _) = server
        .react(&reaction(room.general, role_message, "✅", false), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    never_dispatched(&mut watcher, "GUILD_MEMBER_UPDATE").await;
    let (status, _) = server
        .delete(&reaction(room.general, role_message, "✅", true), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    never_dispatched(&mut watcher, "GUILD_MEMBER_UPDATE").await;
    let (status, members) = server
        .get(&format!("/guilds/{}/member-roles", room.guild), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{members}");
    let kept = members
        .as_array()
        .expect("member roles")
        .iter()
        .find(|entry| id_of(&entry["user_id"]) == bob.id)
        .expect("bob in the member roles");
    assert!(holds(kept), "{kept}");
    let (status, _) = server
        .delete(&reaction(room.general, role_message, "✅", false), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let withdrawn = next_dispatch(&mut watcher, "GUILD_MEMBER_UPDATE").await;
    assert!(!holds(&withdrawn), "{withdrawn}");
    server.cleanup().await;
}
