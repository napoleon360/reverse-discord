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
const QUIET: Duration = Duration::from_millis(500);
const TICK: Duration = Duration::from_millis(150);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j28 correct horse battery";
const SECRET: &str = "0123456789abcdef0123456789abcdef";
const BOUNDARY: &str = "rcordj28boundary";
const LEAD_SECS: i64 = 15 * 60;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(90);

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
    voice: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j28-{label}-{}-{stamp}",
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

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, Some(&account.token), Some(body))
            .await
    }

    async fn put(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::PUT, path, Some(&account.token), Some(json!({})))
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

    async fn room(&self, owner: &Account, members: &[&Account]) -> Room {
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
        let channels = listed.as_array().expect("channels");
        let of_kind = |kind: &str| {
            channels
                .iter()
                .find(|channel| channel["kind"] == kind)
                .map(|channel| id_of(&channel["id"]))
                .expect("channel of kind")
        };
        Room {
            guild: guild_id,
            general: of_kind("text"),
            voice: of_kind("voice"),
        }
    }

    async fn upload(
        &self,
        account: &Account,
        target: (&str, Snowflake),
        filename: &str,
        extra: &[(&str, String)],
    ) -> (StatusCode, Value) {
        let mut fields = vec![(target.0, target.1.to_string())];
        fields.extend(extra.iter().cloned());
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
                (filename, "text/plain", b"contenu de la note"),
            ))
            .send()
            .await
            .expect("upload request");
        let status = response.status();
        let text = response.text().await.expect("upload body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn uploaded(
        &self,
        account: &Account,
        target: (&str, Snowflake),
        filename: &str,
        extra: &[(&str, String)],
    ) -> Value {
        let (status, attachment) = self.upload(account, target, filename, extra).await;
        assert_eq!(status, StatusCode::OK, "{attachment}");
        attachment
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

#[tokio::test]
async fn the_saved_messages_channel_is_private_synced_across_devices_searchable_and_callless() {
    let server = spawn_server("notes").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let (mut desktop, ready) = connect_as(&server, &alice).await;
    assert!(ready.get("saved_channel_id").is_none(), "{ready}");
    let (mut phone, _) = connect_as(&server, &alice).await;

    let (status, notes) = server
        .post("/users/@me/saved-channel", &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{notes}");
    assert_eq!(notes["saved_notes"], true);
    assert_eq!(notes["is_group"], false);
    assert_eq!(notes["owner_id"], alice.id.to_string());
    let recipients: Vec<Snowflake> = notes["recipients"]
        .as_array()
        .expect("recipients")
        .iter()
        .map(|user| id_of(&user["id"]))
        .collect();
    assert_eq!(recipients, vec![alice.id]);
    let notes_id = id_of(&notes["id"]);
    for socket in [&mut desktop, &mut phone] {
        let announced = next_dispatch(socket, "DM_UPDATE").await;
        assert_eq!(announced["id"], notes["id"]);
        assert_eq!(announced["saved_notes"], true);
    }
    let (status, again) = server
        .post("/users/@me/saved-channel", &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["id"], notes["id"]);
    never_dispatched(&mut desktop, "DM_UPDATE").await;

    let file = server
        .uploaded(
            &alice,
            ("dm_id", notes_id),
            "ticket.txt",
            &[("spoiler", "true".into())],
        )
        .await;
    assert_eq!(file["spoiler"], true);
    let (status, note) = server
        .post(
            &format!("/dms/{notes_id}/messages"),
            &alice,
            json!({
                "content": "||fin du film|| liste : tomates cerises\n```rust\nfn main() {}\n```",
                "attachment_ids": [file["id"]],
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{note}");
    for socket in [&mut desktop, &mut phone] {
        let created = next_dispatch(socket, "DM_MESSAGE_CREATE").await;
        assert_eq!(created["channel"]["saved_notes"], true);
        assert_eq!(created["message"]["id"], note["id"]);
        assert_eq!(created["message"]["attachments"][0]["spoiler"], true);
    }

    let (status, _) = server.get(&format!("/dms/{notes_id}"), &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .post(
            &format!("/dms/{notes_id}/messages"),
            &bob,
            json!({ "content": "intrus" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .upload(&bob, ("dm_id", notes_id), "intrus.txt", &[])
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.get(&format!("/dms/{notes_id}/messages"), &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, found) = server.get("/dms/search?q=cerises", &alice).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["total"], 1);
    assert_eq!(found["hits"][0]["message"]["id"], note["id"]);
    assert_eq!(found["hits"][0]["message"]["dm_id"], notes["id"]);
    let (status, scoped) = server
        .get(&format!("/dms/search?q=cerises&dm_id={notes_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{scoped}");
    assert_eq!(scoped["total"], 1);
    let (status, foreign) = server.get("/dms/search?q=cerises", &bob).await;
    assert_eq!(status, StatusCode::OK, "{foreign}");
    assert_eq!(foreign["total"], 0);

    let (status, refused) = server
        .post(&format!("/dms/{notes_id}/call/ring"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, refused) = server
        .post("/voice/join", &alice, json!({ "dm_id": notes_id }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, refused) = server
        .call(
            Method::PUT,
            &format!("/dms/{notes_id}/recipients/{}", bob.id),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let (status, own) = server
        .post("/dms", &alice, json!({ "recipient_ids": [alice.id] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{own}");
    let (status, listed) = server.get("/dms", &alice).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed[0]["id"], notes["id"]);
    let (status, bob_list) = server.get("/dms", &bob).await;
    assert_eq!(status, StatusCode::OK, "{bob_list}");
    assert!(bob_list
        .as_array()
        .expect("bob list")
        .iter()
        .all(|channel| channel["id"] != notes["id"]));

    let (_tablet, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["saved_channel_id"], notes["id"]);
    server.cleanup().await;
}

#[tokio::test]
async fn the_spoiler_flag_follows_the_field_the_prefix_and_the_pending_upload_patch() {
    let server = spawn_server("spoiler").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let room = server.room(&alice, &[&bob]).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let prefixed = server
        .uploaded(&alice, ("channel_id", room.general), "SPOILER_fin.txt", &[])
        .await;
    assert_eq!(prefixed["spoiler"], true);
    let plain = server
        .uploaded(&alice, ("channel_id", room.general), "plan.txt", &[])
        .await;
    assert!(plain.get("spoiler").is_none(), "{plain}");
    let (status, refused) = server
        .upload(
            &alice,
            ("channel_id", room.general),
            "bizarre.txt",
            &[("spoiler", "peut-être".into())],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let plain_id = id_of(&plain["id"]);
    let (status, foreign) = server
        .patch(
            &format!("/uploads/{plain_id}"),
            &bob,
            json!({ "spoiler": true }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{foreign}");
    let (status, veiled) = server
        .patch(
            &format!("/uploads/{plain_id}"),
            &alice,
            json!({ "spoiler": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{veiled}");
    assert_eq!(veiled["spoiler"], true);
    assert_eq!(veiled["filename"], "plan.txt");

    let (status, message) = server
        .post(
            &format!("/channels/{}/messages", room.general),
            &alice,
            json!({ "content": "deux surprises", "attachment_ids": [prefixed["id"], plain["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{message}");
    let created = next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    let flags: Vec<&Value> = created["attachments"]
        .as_array()
        .expect("attachments")
        .iter()
        .map(|file| &file["spoiler"])
        .collect();
    assert_eq!(flags, vec![&json!(true), &json!(true)]);
    let (status, history) = server
        .get(&format!("/channels/{}/messages", room.general), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert_eq!(history[0]["attachments"][1]["spoiler"], true);
    let (status, linked) = server
        .patch(
            &format!("/uploads/{plain_id}"),
            &alice,
            json!({ "spoiler": false }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{linked}");
    server.cleanup().await;
}

#[tokio::test]
async fn thread_messages_take_reactions_and_attachments_through_the_existing_routes() {
    let server = spawn_server("threads").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let outsider = server.register("outsider").await;
    let room = server.room(&alice, &[&bob]).await;
    let (status, starter) = server
        .post(
            &format!("/channels/{}/messages", room.general),
            &alice,
            json!({ "content": "on en parle ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{starter}");
    let (status, thread) = server
        .post(
            &format!(
                "/channels/{}/messages/{}/threads",
                room.general,
                id_of(&starter["id"])
            ),
            &alice,
            json!({ "name": "Discussion" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{thread}");
    let thread_id = id_of(&thread["id"]);
    let (mut alice_ws, _) = connect_as(&server, &alice).await;

    let file = server
        .uploaded(
            &bob,
            ("channel_id", room.general),
            "compte-rendu.txt",
            &[("spoiler", "1".into())],
        )
        .await;
    let (status, reply) = server
        .post(
            &format!("/threads/{thread_id}/messages"),
            &bob,
            json!({ "content": "voici le fichier", "attachment_ids": [file["id"]] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert_eq!(reply["thread_id"], thread["id"]);
    assert_eq!(reply["attachments"][0]["filename"], "compte-rendu.txt");
    assert_eq!(reply["attachments"][0]["spoiler"], true);
    let created = next_dispatch(&mut alice_ws, "MESSAGE_CREATE").await;
    assert_eq!(created["id"], reply["id"]);
    assert_eq!(created["thread_id"], thread["id"]);
    assert_eq!(created["attachments"][0]["id"], file["id"]);
    let reply_id = id_of(&reply["id"]);
    let download = server
        .client
        .get(format!(
            "{}{}",
            server.http,
            created["attachments"][0]["url"].as_str().expect("url")
        ))
        .send()
        .await
        .expect("download");
    assert_eq!(download.status(), StatusCode::OK);

    let (bob_socket, _) = connect_as(&server, &bob).await;
    let mut bob_ws = bob_socket;
    let reaction = format!(
        "/channels/{}/messages/{reply_id}/reactions/%F0%9F%91%8D",
        room.general
    );
    let (status, summary) = server.put(&reaction, &alice).await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    assert_eq!(summary[0]["count"], 1);
    assert_eq!(summary[0]["me"], true);
    let added = next_dispatch(&mut bob_ws, "REACTION_ADD").await;
    assert_eq!(added["message_id"], reply["id"]);
    assert_eq!(added["channel_id"], room.general.to_string());
    let (status, replies) = server
        .get(&format!("/threads/{thread_id}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{replies}");
    let listed = replies
        .as_array()
        .expect("replies")
        .iter()
        .find(|message| message["id"] == reply["id"])
        .expect("reply listed");
    assert_eq!(listed["reactions"][0]["count"], 1);
    assert_eq!(listed["reactions"][0]["me"], false);
    assert_eq!(listed["attachments"][0]["spoiler"], true);
    let (status, _) = server.put(&reaction, &outsider).await;
    assert!(
        status == StatusCode::NOT_FOUND || status == StatusCode::FORBIDDEN,
        "{status}"
    );
    let (status, cleared) = server.delete(&reaction, &alice).await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    let removed = next_dispatch(&mut bob_ws, "REACTION_REMOVE").await;
    assert_eq!(removed["message_id"], reply["id"]);
    server.cleanup().await;
}

#[tokio::test]
async fn interest_in_an_event_arms_a_reminder_that_fires_once_and_vanishes_when_withdrawn_or_canceled(
) {
    let server = spawn_server("events").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let room = server.room(&alice, &[&bob, &carol]).await;
    let events = format!("/guilds/{}/events", room.guild);
    let create = |name: &str, offset: i64| json!({ "name": name, "channel_id": room.voice, "starts_at": now_secs() + offset });

    let (status, evening) = server.post(&events, &alice, create("Soirée", 3_600)).await;
    assert_eq!(status, StatusCode::OK, "{evening}");
    let evening_id = id_of(&evening["id"]);
    let starts_at = evening["starts_at"].as_i64().expect("start");
    let (status, armed) = server
        .put(&format!("{events}/{evening_id}/interested"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{armed}");
    assert_eq!(armed["interested"], true);
    assert_eq!(armed["reminder_at"], starts_at - LEAD_SECS);
    let (status, seen) = server.get(&events, &bob).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen[0]["reminder_at"], starts_at - LEAD_SECS);
    let (status, owner_view) = server.get(&events, &alice).await;
    assert_eq!(status, StatusCode::OK, "{owner_view}");
    assert!(owner_view[0].get("reminder_at").is_none(), "{owner_view}");

    let (status, later) = server.post(&events, &alice, create("Atelier", 7_200)).await;
    assert_eq!(status, StatusCode::OK, "{later}");
    let later_id = id_of(&later["id"]);
    let (status, _) = server
        .put(&format!("{events}/{later_id}/interested"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, withdrawn) = server
        .delete(&format!("{events}/{later_id}/interested"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{withdrawn}");
    assert_eq!(withdrawn["interested"], false);
    assert!(withdrawn.get("reminder_at").is_none(), "{withdrawn}");

    let (status, canceled) = server.post(&events, &alice, create("Tournoi", 7_200)).await;
    assert_eq!(status, StatusCode::OK, "{canceled}");
    let canceled_id = id_of(&canceled["id"]);
    let (status, _) = server
        .put(&format!("{events}/{canceled_id}/interested"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, stopped) = server
        .patch(
            &format!("{events}/{canceled_id}"),
            &alice,
            json!({ "status": "canceled" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stopped}");

    let (status, soon) = server.post(&events, &alice, create("Apéro", 400)).await;
    assert_eq!(status, StatusCode::OK, "{soon}");
    let soon_id = id_of(&soon["id"]);
    let (status, late) = server
        .put(&format!("{events}/{soon_id}/interested"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{late}");
    assert_eq!(late["interested"], true);
    assert!(late.get("reminder_at").is_none(), "{late}");

    let (status, gone) = server.post(&events, &alice, create("Départ", 3_600)).await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    let gone_id = id_of(&gone["id"]);
    let (status, _) = server
        .put(&format!("{events}/{gone_id}/interested"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, left) = server
        .delete(&format!("/guilds/{}/members/me", room.guild), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{left}");

    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut carol_ws, _) = connect_as(&server, &carol).await;
    server.tick();
    never_dispatched(&mut bob_ws, "GUILD_EVENT_REMINDER").await;

    for (id, offset) in [
        (evening_id, 600),
        (later_id, 300),
        (canceled_id, 300),
        (gone_id, 300),
    ] {
        sqlx::query("UPDATE guild_events SET starts_at = ? WHERE id = ?")
            .bind(now_secs() + offset)
            .bind(id.as_u64() as i64)
            .execute(&server.state.db.pool)
            .await
            .expect("moved closer");
    }
    let reminder = next_dispatch(&mut bob_ws, "GUILD_EVENT_REMINDER").await;
    assert_eq!(reminder["guild_id"], room.guild.to_string());
    assert_eq!(reminder["event"]["id"], evening["id"]);
    assert_eq!(reminder["event"]["channel_id"], room.voice.to_string());
    assert_eq!(reminder["event"]["interested"], true);
    let starts_in = reminder["starts_in_secs"].as_i64().expect("countdown");
    assert!((1..=600).contains(&starts_in), "{starts_in}");
    never_dispatched(&mut bob_ws, "GUILD_EVENT_REMINDER").await;
    never_dispatched(&mut carol_ws, "GUILD_EVENT_REMINDER").await;
    let (status, after) = server.get(&events, &bob).await;
    assert_eq!(status, StatusCode::OK, "{after}");
    let fired = after
        .as_array()
        .expect("events")
        .iter()
        .find(|event| event["id"] == evening["id"])
        .expect("evening listed");
    assert_eq!(fired["interested"], true);
    assert!(fired.get("reminder_at").is_none(), "{fired}");

    let moved = now_secs() + 5_400;
    let (status, rescheduled) = server
        .patch(
            &format!("{events}/{evening_id}"),
            &alice,
            json!({ "starts_at": moved }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rescheduled}");
    let (status, rearmed) = server.get(&events, &bob).await;
    assert_eq!(status, StatusCode::OK, "{rearmed}");
    let rearmed = rearmed
        .as_array()
        .expect("events")
        .iter()
        .find(|event| event["id"] == evening["id"])
        .expect("evening still listed")
        .clone();
    assert_eq!(rearmed["reminder_at"], moved - LEAD_SECS);
    server.cleanup().await;
}
