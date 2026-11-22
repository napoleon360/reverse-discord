use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
use reqwest::header::CONTENT_TYPE;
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
const QUIET: Duration = Duration::from_millis(400);
const TICK: Duration = Duration::from_millis(150);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j23 correct horse battery";
const SECRET: &str = "0123456789abcdef0123456789abcdef";
const BOUNDARY: &str = "rcordj23boundary";
const UNKNOWN_ID: u64 = 4_242_424_242;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(70);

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
    dm: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j23-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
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
        voice_token_secret: SECRET.into(),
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

fn multipart(fields: &[(&str, String)], file: (&str, &str, &[u8])) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    let (filename, content_type, bytes) = file;
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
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

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, Some(&account.token), None)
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

    async fn room(&self, owner: &Account, members: &[&Account], partner: &Account) -> Room {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": "HQ" })).await;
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
        let (status, dm) = self
            .post("/dms", owner, json!({ "recipient_ids": [partner.id] }))
            .await;
        assert_eq!(status, StatusCode::OK, "{dm}");
        Room {
            guild: guild_id,
            general,
            dm: id_of(&dm["id"]),
        }
    }

    async fn said(&self, account: &Account, channel: Snowflake, body: Value) -> Value {
        let (status, message) = self
            .post(&format!("/channels/{channel}/messages"), account, body)
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        message
    }

    async fn whispered(&self, account: &Account, dm: Snowflake, body: Value) -> Value {
        let (status, message) = self
            .post(&format!("/dms/{dm}/messages"), account, body)
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        message
    }

    async fn uploaded(&self, account: &Account, target: (&str, Snowflake)) -> Snowflake {
        let fields = [(target.0, target.1.to_string())];
        let response = self
            .client
            .post(self.url("/uploads"))
            .bearer_auth(&account.token)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(multipart(
                &fields,
                ("note.txt", "text/plain", b"contenu ephemere"),
            ))
            .send()
            .await
            .expect("upload request");
        assert_eq!(response.status(), StatusCode::OK);
        let attachment: Value = response.json().await.expect("upload body");
        id_of(&attachment["id"])
    }

    async fn scalar(&self, sql: &str, id: Snowflake) -> Option<String> {
        sqlx::query_as::<_, (String,)>(sql)
            .bind(id.as_u64() as i64)
            .fetch_optional(&self.state.db.pool)
            .await
            .expect(sql)
            .map(|(value,)| value)
    }

    async fn back_date(&self, table: &str, id: Snowflake) {
        let statement = format!("UPDATE {table} SET expires_at = ? WHERE id = ?");
        let done = sqlx::query(&statement)
            .bind(now_secs() - 1)
            .bind(id.as_u64() as i64)
            .execute(&self.state.db.pool)
            .await
            .expect("back-dated expiry")
            .rows_affected();
        assert_eq!(done, 1, "{table} {id}");
    }

    fn tick(&self) {
        tokio::spawn(rcord_server::timers::run_every(
            self.state.clone(),
            TICK,
            TICK,
        ));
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

async fn never_dispatched(socket: &mut Socket, event: &str) {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        match tokio::time::timeout_at(deadline, socket.next()).await {
            Err(_) => return,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                assert!(
                    !(frame["op"] == OP_DISPATCH && frame["t"] == event),
                    "unexpected {event}: {frame}"
                );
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

fn listed_ids(listed: &Value) -> Vec<Snowflake> {
    listed
        .as_array()
        .expect("message list")
        .iter()
        .map(|message| id_of(&message["id"]))
        .collect()
}

#[tokio::test]
async fn silent_messages_are_flagged_everywhere_and_still_count_as_unread() {
    let server = spawn_server("silent").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let silent = server.register("silent").await;
    let room = server.room(&alice, &[&bob, &silent], &bob).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let prefixed = server
        .said(
            &alice,
            room.general,
            json!({ "content": "@silent chut tout le monde" }),
        )
        .await;
    assert_eq!(prefixed["content"], "chut tout le monde");
    assert_eq!(prefixed["silent"], true);
    assert_eq!(prefixed["mentions"], json!([]));
    let created = next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    assert_eq!(created["id"], prefixed["id"]);
    assert_eq!(created["silent"], true);
    assert_eq!(created["content"], "chut tout le monde");
    assert!(created.get("expires_at").is_none());

    let flagged = server
        .said(
            &alice,
            room.general,
            json!({ "content": format!("<@{}> en douce", bob.id), "silent": true }),
        )
        .await;
    assert_eq!(flagged["silent"], true);
    let created = next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    assert_eq!(created["silent"], true);
    assert_eq!(created["mentions"][0]["id"], bob.id.to_string());

    let loud = server
        .said(&alice, room.general, json!({ "content": "à voix haute" }))
        .await;
    assert!(loud.get("silent").is_none());
    let created = next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    assert!(created.get("silent").is_none());

    let (status, listed) = server
        .get(&format!("/channels/{}/messages", room.general), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let history = listed.as_array().expect("history");
    assert_eq!(
        history
            .iter()
            .filter(|message| message["silent"] == true)
            .count(),
        2
    );
    let (status, marks) = server.get("/read-states", &bob).await;
    assert_eq!(status, StatusCode::OK, "{marks}");
    let mark = marks
        .as_array()
        .expect("read states")
        .iter()
        .find(|mark| id_of(&mark["channel_id"]) == room.general)
        .expect("general read state")
        .clone();
    assert_eq!(mark["mention_count"], 1);
    assert_eq!(mark["last_message_id"], loud["id"]);

    let quiet_dm = server
        .whispered(&alice, room.dm, json!({ "content": "@SILENT  psst" }))
        .await;
    assert_eq!(quiet_dm["content"], "psst");
    assert_eq!(quiet_dm["silent"], true);
    let event = next_dispatch(&mut bob_ws, "DM_MESSAGE_CREATE").await;
    assert_eq!(event["message"]["silent"], true);
    assert_eq!(event["message"]["content"], "psst");
    let flagged_dm = server
        .whispered(
            &alice,
            room.dm,
            json!({ "content": "chut", "silent": true }),
        )
        .await;
    assert_eq!(flagged_dm["silent"], true);
    let event = next_dispatch(&mut bob_ws, "DM_MESSAGE_CREATE").await;
    assert_eq!(event["message"]["silent"], true);
    let (status, marks) = server.get("/read-states", &bob).await;
    assert_eq!(status, StatusCode::OK);
    let dm_mark = marks
        .as_array()
        .expect("read states")
        .iter()
        .find(|mark| id_of(&mark["channel_id"]) == room.dm)
        .expect("direct read state")
        .clone();
    assert_eq!(dm_mark["unread_count"], 2);

    let (status, page) = server.get("/users/@me/mentions", &bob).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let mentions = page["mentions"].as_array().expect("mentions");
    assert_eq!(mentions.len(), 1, "{page}");
    assert_eq!(mentions[0]["reason"], "user");
    assert_eq!(mentions[0]["kind"], "channel");
    assert_eq!(mentions[0]["guild_id"], room.guild.to_string());
    assert_eq!(mentions[0]["message"]["id"], flagged["id"]);
    assert_eq!(mentions[0]["message"]["silent"], true);
    assert!(page.get("next_before").is_none());

    for refused in [
        json!({ "content": "x", "ttl_secs": 60 }),
        json!({ "content": "@silent" }),
    ] {
        let (status, body) = server
            .post(
                &format!("/channels/{}/messages", room.general),
                &alice,
                refused,
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    let (status, body) = server
        .post(
            &format!("/dms/{}/messages", room.dm),
            &alice,
            json!({ "content": "x", "ttl_secs": 7_200 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, thread) = server
        .post(
            &format!(
                "/channels/{}/messages/{}/threads",
                room.general,
                id_of(&loud["id"])
            ),
            &alice,
            json!({ "name": "fil" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{thread}");
    let thread_id = id_of(&thread["id"]);
    let (status, body) = server
        .post(
            &format!("/threads/{thread_id}/messages"),
            &alice,
            json!({ "content": "éphémère", "ttl_secs": 300 }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, quiet_reply) = server
        .post(
            &format!("/threads/{thread_id}/messages"),
            &alice,
            json!({ "content": "@silent dans le fil" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{quiet_reply}");
    assert_eq!(quiet_reply["silent"], true);
    assert_eq!(quiet_reply["content"], "dans le fil");
    server.cleanup().await;
}

#[tokio::test]
async fn disappearing_messages_really_expire_with_their_files_and_are_announced_in_bulk() {
    let server = spawn_server("ephemeral").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, &[&bob], &bob).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let attachment = server.uploaded(&alice, ("channel_id", room.general)).await;
    let before = now_secs();
    let fleeting = server
        .said(
            &alice,
            room.general,
            json!({ "content": "dans cinq minutes", "ttl_secs": 300, "attachment_ids": [attachment] }),
        )
        .await;
    let fleeting_id = id_of(&fleeting["id"]);
    let expires = fleeting["expires_at"].as_i64().expect("expiry");
    assert!(
        (before + 300..=now_secs() + 300).contains(&expires),
        "{expires}"
    );
    let created = next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    assert_eq!(created["expires_at"], expires);
    let lasting = server
        .said(
            &alice,
            room.general,
            json!({ "content": "pour demain", "ttl_secs": 86_400 }),
        )
        .await;
    next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    let stored = server
        .scalar(
            "SELECT stored_name FROM attachments WHERE message_id = ?",
            fleeting_id,
        )
        .await
        .expect("stored attachment");
    let on_disk = server.files.join("attachments").join(&stored);
    assert!(on_disk.exists(), "{}", on_disk.display());

    let private = server
        .whispered(
            &bob,
            room.dm,
            json!({ "content": "secret d'une heure", "ttl_secs": 3_600 }),
        )
        .await;
    let private_id = id_of(&private["id"]);
    let dm_expiry = private["expires_at"].as_i64().expect("direct expiry");
    assert!((before + 3_600..=now_secs() + 3_600).contains(&dm_expiry));
    next_dispatch(&mut bob_ws, "DM_MESSAGE_CREATE").await;

    server.tick();
    never_dispatched(&mut bob_ws, "MESSAGE_DELETE_BULK").await;
    server.back_date("messages", fleeting_id).await;
    let bulk = next_dispatch(&mut bob_ws, "MESSAGE_DELETE_BULK").await;
    assert_eq!(
        bulk,
        json!({
            "ids": [fleeting_id.to_string()],
            "channel_id": room.general.to_string(),
            "guild_id": room.guild.to_string(),
        })
    );
    server.back_date("dm_messages", private_id).await;
    let bulk = next_dispatch(&mut bob_ws, "MESSAGE_DELETE_BULK").await;
    assert_eq!(
        bulk,
        json!({ "ids": [private_id.to_string()], "dm_id": room.dm.to_string() })
    );

    let (status, listed) = server
        .get(&format!("/channels/{}/messages", room.general), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let kept = listed_ids(&listed);
    assert!(!kept.contains(&fleeting_id));
    assert!(kept.contains(&id_of(&lasting["id"])));
    let (status, listed) = server
        .get(&format!("/dms/{}/messages", room.dm), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!listed_ids(&listed).contains(&private_id));
    assert_eq!(
        server
            .scalar(
                "SELECT content FROM messages WHERE id = ? AND deleted = 1",
                fleeting_id
            )
            .await,
        Some(String::new())
    );
    assert_eq!(
        server
            .scalar(
                "SELECT content FROM dm_messages WHERE id = ? AND deleted = 1",
                private_id
            )
            .await,
        Some(String::new())
    );
    assert_eq!(
        server
            .scalar(
                "SELECT stored_name FROM attachments WHERE message_id = ?",
                fleeting_id
            )
            .await,
        None
    );
    assert!(!on_disk.exists());
    let (status, _) = server
        .get(
            &format!("/channels/{}/messages?around={fleeting_id}", room.general),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    never_dispatched(&mut bob_ws, "MESSAGE_DELETE_BULK").await;
    server.cleanup().await;
}

#[tokio::test]
async fn reminders_are_created_listed_triggered_exported_and_deleted() {
    let server = spawn_server("reminders").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, &[&bob], &bob).await;
    let topic = server
        .said(
            &bob,
            room.general,
            json!({ "content": "relis   ce\npoint demain" }),
        )
        .await;
    let topic_id = id_of(&topic["id"]);
    let private = server
        .whispered(&bob, room.dm, json!({ "content": "rappelle-toi" }))
        .await;
    let private_id = id_of(&private["id"]);
    let (mut alice_ws, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["reminders"], json!([]));
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let now = now_secs();
    for (who, body, expected) in [
        (
            &alice,
            json!({ "channel_id": room.general, "message_id": topic_id, "remind_at": now - 5 }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &alice,
            json!({ "channel_id": room.general, "message_id": topic_id, "remind_at": now + 400 * 86_400 }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &alice,
            json!({ "channel_id": room.general, "dm_id": room.dm, "message_id": topic_id, "remind_at": now + 60 }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &alice,
            json!({ "channel_id": room.general, "message_id": topic_id, "remind_at": now + 60, "note": "é".repeat(257) }),
            StatusCode::BAD_REQUEST,
        ),
        (
            &alice,
            json!({ "channel_id": room.general, "message_id": UNKNOWN_ID, "remind_at": now + 60 }),
            StatusCode::NOT_FOUND,
        ),
        (
            &alice,
            json!({ "channel_id": room.general, "message_id": private_id, "remind_at": now + 60 }),
            StatusCode::NOT_FOUND,
        ),
        (
            &carol,
            json!({ "channel_id": room.general, "message_id": topic_id, "remind_at": now + 60 }),
            StatusCode::NOT_FOUND,
        ),
        (
            &carol,
            json!({ "dm_id": room.dm, "message_id": private_id, "remind_at": now + 60 }),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (status, body) = server.post("/users/@me/reminders", who, body).await;
        assert_eq!(status, expected, "{body}");
    }

    let (status, soon) = server
        .post(
            "/users/@me/reminders",
            &alice,
            json!({ "channel_id": room.general, "message_id": topic_id, "remind_at": now + 2, "note": "  relire  " }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{soon}");
    assert_eq!(soon["note"], "relire");
    assert_eq!(soon["fired"], false);
    assert_eq!(soon["guild_id"], room.guild.to_string());
    assert_eq!(soon["channel_id"], room.general.to_string());
    assert!(soon.get("dm_id").is_none());
    assert_eq!(soon["preview"]["author_id"], bob.id.to_string());
    assert_eq!(soon["preview"]["excerpt"], "relis ce point demain");
    let soon_id = id_of(&soon["id"]);
    let created = next_dispatch(&mut alice_ws, "REMINDER_CREATE").await;
    assert_eq!(created, soon);
    never_dispatched(&mut bob_ws, "REMINDER_CREATE").await;

    let (status, later) = server
        .post(
            "/users/@me/reminders",
            &alice,
            json!({ "dm_id": room.dm, "message_id": private_id, "remind_at": now + 3_600 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{later}");
    assert_eq!(later["dm_id"], room.dm.to_string());
    assert!(later.get("note").is_none());
    assert!(later.get("guild_id").is_none());
    let later_id = id_of(&later["id"]);
    next_dispatch(&mut alice_ws, "REMINDER_CREATE").await;

    let (status, listed) = server.get("/users/@me/reminders", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed_ids(&listed), [soon_id, later_id]);
    assert_eq!(listed[1]["preview"]["excerpt"], "rappelle-toi");
    let (status, listed) = server.get("/users/@me/reminders", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, json!([]));
    let (_, ready) = connect_as(&server, &alice).await;
    assert_eq!(listed_ids(&ready["reminders"]), [soon_id, later_id]);

    server.tick();
    let triggered = next_dispatch(&mut alice_ws, "REMINDER_TRIGGERED").await;
    assert_eq!(id_of(&triggered["id"]), soon_id);
    assert_eq!(triggered["fired"], true);
    assert_eq!(triggered["message_id"], topic_id.to_string());
    assert_eq!(triggered["note"], "relire");
    assert!(triggered.get("preview").is_none());
    never_dispatched(&mut bob_ws, "REMINDER_TRIGGERED").await;
    never_dispatched(&mut alice_ws, "REMINDER_TRIGGERED").await;
    let (_, listed) = server.get("/users/@me/reminders", &alice).await;
    assert_eq!(listed[0]["fired"], true);
    assert_eq!(listed[1]["fired"], false);

    let (status, export) = server.get("/users/@me/export", &alice).await;
    assert_eq!(status, StatusCode::OK, "{export}");
    let exported = export["reminders"].as_array().expect("exported reminders");
    assert_eq!(exported.len(), 2);
    assert_eq!(exported[0]["fired"], true);
    assert_eq!(exported[0]["note"], "relire");
    assert_eq!(exported[1]["dm_id"], room.dm.to_string());

    let (status, _) = server
        .delete(&format!("/users/@me/reminders/{later_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .delete(&format!("/users/@me/reminders/{later_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let deleted = next_dispatch(&mut alice_ws, "REMINDER_DELETE").await;
    assert_eq!(
        deleted,
        json!({ "id": later_id.to_string(), "message_id": private_id.to_string() })
    );
    let (status, _) = server
        .delete(&format!("/users/@me/reminders/{later_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = server
        .delete(
            &format!("/channels/{}/messages/{topic_id}", room.general),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, listed) = server.get("/users/@me/reminders", &alice).await;
    assert_eq!(listed, json!([]));
    server.cleanup().await;
}
