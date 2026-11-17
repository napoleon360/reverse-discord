use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "correct horse battery";
const BOUNDARY: &str = "rcordcollectionsboundary";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(200);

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
}

struct Account {
    token: String,
    id: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-e2e-collections-{label}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("attachments")).expect("scratch directory");
    directory
}

fn test_config(root: &Path) -> Config {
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
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(label: &str) -> TestServer {
    let files = scratch(label);
    let config = test_config(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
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

fn multipart(fields: &[(&str, &str)], file: (&str, &str, &[u8])) -> Vec<u8> {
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
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

impl TestServer {
    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/register", self.http))
            .json(&json!({ "username": username, "password": PASSWORD }))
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
            .request(method, format!("{}/api/v1{path}", self.http))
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

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, Some(body)).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn upload(&self, account: &Account, dm_id: Snowflake, bytes: &[u8]) -> Value {
        let dm = dm_id.to_string();
        let response = self
            .client
            .post(format!("{}/api/v1/uploads", self.http))
            .bearer_auth(&account.token)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(multipart(
                &[("dm_id", dm.as_str())],
                ("plan.txt", "text/plain", bytes),
            ))
            .send()
            .await
            .expect("upload request");
        assert_eq!(response.status(), StatusCode::OK, "upload");
        response.json().await.expect("upload body")
    }

    async fn guild(&self, owner: &Account, members: &[&Account]) -> (Snowflake, Snowflake, String) {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": "HQ" })).await;
        assert_eq!(status, StatusCode::OK, "guild: {guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "invite: {invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "join: {joined}");
        }
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "channels: {channels}");
        let text = channels
            .as_array()
            .expect("channel list")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].snowflake())
            .expect("text channel");
        (guild_id, text, code)
    }

    async fn open_dm(&self, owner: &Account, other: &Account) -> Snowflake {
        let (status, channel) = self
            .post("/dms", owner, json!({ "recipient_ids": [other.id] }))
            .await;
        assert_eq!(status, StatusCode::OK, "dm: {channel}");
        channel["id"].snowflake().expect("dm id")
    }

    async fn say(&self, account: &Account, path: &str, body: Value) -> Value {
        let (status, message) = self.post(path, account, body).await;
        assert_eq!(status, StatusCode::OK, "message: {message}");
        message
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.files);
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

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(identify.to_string().into()))
        .await
        .expect("identify");
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    (socket, ready)
}

fn ids(list: &Value, path: &str) -> Vec<String> {
    list.as_array()
        .expect("array")
        .iter()
        .filter_map(|entry| {
            entry
                .pointer(path)
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

fn votes(poll: &Value) -> Vec<(u64, bool)> {
    poll["answers"]
        .as_array()
        .expect("answers")
        .iter()
        .map(|answer| {
            (
                answer["votes"].as_u64().expect("votes"),
                answer["me_voted"].as_bool().expect("me_voted"),
            )
        })
        .collect()
}

#[tokio::test]
async fn direct_message_search_is_limited_to_the_callers_conversations() {
    let server = spawn_server("search").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let (_, text, _) = server.guild(&alice, &[&bob, &carol]).await;
    let pair = server.open_dm(&alice, &bob).await;
    let foreign = server.open_dm(&bob, &carol).await;
    let morning = server
        .say(
            &alice,
            &format!("/dms/{pair}/messages"),
            json!({ "content": "lanterne du matin" }),
        )
        .await;
    let evening = server
        .say(
            &bob,
            &format!("/dms/{pair}/messages"),
            json!({ "content": "lanterne lanterne du soir" }),
        )
        .await;
    server
        .say(
            &bob,
            &format!("/dms/{foreign}/messages"),
            json!({ "content": "lanterne secrète" }),
        )
        .await;
    server
        .say(
            &alice,
            &format!("/channels/{text}/messages"),
            json!({ "content": "lanterne publique" }),
        )
        .await;

    let (status, dated) = server.get("/dms/search?q=lanterne&sort=date", &alice).await;
    assert_eq!(status, StatusCode::OK, "search: {dated}");
    assert_eq!(dated["total"], 2);
    assert_eq!(
        ids(&dated["hits"], "/message/id"),
        vec![
            evening["id"].as_str().expect("id").to_string(),
            morning["id"].as_str().expect("id").to_string()
        ]
    );
    assert!(dated["hits"]
        .as_array()
        .expect("hits")
        .iter()
        .all(|hit| hit["message"]["dm_id"] == json!(pair.to_string())));
    let (status, ranked) = server.get("/dms/search?q=lant", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ranked["hits"][0]["message"]["id"], evening["id"]);
    assert!(ranked["hits"][0]["score"].as_f64().expect("score") > 0.0);

    let (status, scoped) = server
        .get(
            &format!("/dms/search?q=lanterne&dm_id={pair}&limit=1&offset=1&sort=date"),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(scoped["total"], 2);
    assert_eq!(scoped["limit"], 1);
    assert_eq!(
        ids(&scoped["hits"], "/message/id"),
        vec![morning["id"].as_str().expect("id").to_string()]
    );
    let (status, _) = server
        .get(&format!("/dms/search?q=lanterne&dm_id={foreign}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.get("/dms/search?q=%20%20", &alice).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .get("/dms/search?q=lanterne&offset=5001", &alice)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, carol_view) = server.get("/dms/search?q=lanterne", &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(carol_view["total"], 1);
    let (status, numbers) = server.get(&format!("/dms/search?q={foreign}"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(numbers["total"], 0);

    let (status, channel) = server.get(&format!("/dms/{pair}"), &alice).await;
    assert_eq!(status, StatusCode::OK, "conversation route kept: {channel}");
    let (status, around) = server
        .get(
            &format!(
                "/dms/{pair}/messages?around={}",
                morning["id"].as_str().expect("id")
            ),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(ids(&around, "/id").contains(&morning["id"].as_str().expect("id").to_string()));

    let (status, _) = server
        .delete(
            &format!(
                "/dms/{pair}/messages/{}",
                morning["id"].as_str().expect("id")
            ),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, after) = server.get("/dms/search?q=matin", &alice).await;
    assert_eq!(after["total"], 0);
}

#[tokio::test]
async fn polls_are_created_voted_and_broadcast_in_channels_and_private_messages() {
    let server = spawn_server("polls").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let (guild_id, text, _) = server.guild(&alice, &[&bob, &carol]).await;
    let pair = server.open_dm(&alice, &bob).await;
    let (mut bob_socket, _) = connect_as(&server, &bob).await;

    let (status, refused) = server
        .post(
            &format!("/channels/{text}/messages"),
            &alice,
            json!({ "content": "", "poll": { "question": "Seul ?", "answers": ["oui"] } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "single answer: {refused}");
    let survey = server
        .say(
            &alice,
            &format!("/channels/{text}/messages"),
            json!({ "content": "", "poll": { "question": "Quel jour ?", "answers": ["Lundi", " Mardi ", "Jeudi"] } }),
        )
        .await;
    let survey_id = survey["id"].as_str().expect("id").to_string();
    assert_eq!(survey["poll"]["question"], "Quel jour ?");
    assert_eq!(survey["poll"]["answers"][1]["text"], "Mardi");
    assert_eq!(survey["poll"]["answers"][2]["answer_id"], 3);
    let created = dispatch_where(&mut bob_socket, "MESSAGE_CREATE", |data| {
        data["id"] == survey["id"]
    })
    .await;
    assert_eq!(created["poll"]["answers"][0]["text"], "Lundi");

    let votes_path = format!("/channels/{text}/messages/{survey_id}/poll/votes");
    let (status, poll) = server
        .put(&votes_path, &alice, json!({ "answer_ids": [2] }))
        .await;
    assert_eq!(status, StatusCode::OK, "vote: {poll}");
    assert_eq!(votes(&poll), vec![(0, false), (1, true), (0, false)]);
    assert_eq!(poll["voters"], 1);
    let update = dispatch_where(&mut bob_socket, "POLL_VOTE_UPDATE", |data| {
        data["message_id"] == survey["id"]
    })
    .await;
    assert_eq!(update["user_id"], json!(alice.id.to_string()));
    assert_eq!(update["answer_ids"], json!([2]));
    assert_eq!(update["channel_id"], json!(text.to_string()));
    assert_eq!(update["tallies"][1]["votes"], 1);
    for refused in [
        json!({ "answer_ids": [1, 2] }),
        json!({ "answer_ids": [4] }),
    ] {
        let (status, _) = server.put(&votes_path, &bob, refused).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = server
        .put(&votes_path, &dave, json!({ "answer_ids": [1] }))
        .await;
    assert!(status == StatusCode::NOT_FOUND || status == StatusCode::FORBIDDEN);
    server
        .put(&votes_path, &bob, json!({ "answer_ids": [2] }))
        .await;
    let (status, history) = server
        .get(&format!("/channels/{text}/messages"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);
    let seen = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["id"] == survey["id"])
        .expect("poll in history")
        .clone();
    assert_eq!(
        votes(&seen["poll"]),
        vec![(0, false), (2, false), (0, false)]
    );
    assert_eq!(seen["poll"]["voters"], 2);
    let (status, edited) = server
        .patch(
            &format!("/channels/{text}/messages/{survey_id}"),
            &alice,
            json!({ "content": "" }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "poll without text stays editable: {edited}"
    );
    assert_eq!(edited["poll"]["voters"], 2);
    let (status, withdrawn) = server.put(&votes_path, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(votes(&withdrawn), vec![(0, false), (1, false), (0, false)]);
    let until = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
        + 600;
    let (status, timed_out) = server
        .patch(
            &format!("/guilds/{guild_id}/members/{}", carol.id),
            &alice,
            json!({ "communication_disabled_until": until }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "timeout: {timed_out}");
    let (status, _) = server
        .put(&votes_path, &carol, json!({ "answer_ids": [1] }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let ballot = server
        .say(
            &bob,
            &format!("/dms/{pair}/messages"),
            json!({ "poll": { "question": "Menu ?", "answers": ["Pâtes", "Riz", "Soupe"], "allow_multiselect": true } }),
        )
        .await;
    let ballot_id = ballot["id"].as_str().expect("id").to_string();
    assert_eq!(ballot["poll"]["allow_multiselect"], true);
    let dm_votes = format!("/dms/{pair}/messages/{ballot_id}/poll/votes");
    let (status, poll) = server
        .put(&dm_votes, &alice, json!({ "answer_ids": [3, 1] }))
        .await;
    assert_eq!(status, StatusCode::OK, "multi vote: {poll}");
    assert_eq!(votes(&poll), vec![(1, true), (0, false), (1, true)]);
    let update = dispatch_where(&mut bob_socket, "POLL_VOTE_UPDATE", |data| {
        data["message_id"] == ballot["id"]
    })
    .await;
    assert_eq!(update["dm_id"], json!(pair.to_string()));
    assert_eq!(update["answer_ids"], json!([1, 3]));
    assert_eq!(update["voters"], 1);
    let (status, _) = server
        .put(&dm_votes, &carol, json!({ "answer_ids": [1] }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, plain) = server
        .post(
            &format!("/dms/{pair}/messages"),
            &alice,
            json!({ "content": "sans sondage" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(plain.get("poll").is_none());
    let (status, _) = server
        .put(
            &format!(
                "/dms/{pair}/messages/{}/poll/votes",
                plain["id"].as_str().expect("id")
            ),
            &alice,
            json!({ "answer_ids": [1] }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, export) = server.get("/users/@me/export", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(export["poll_votes"][0]["answer_ids"], json!([1, 3]));
    let (status, blocked) = server
        .put(&format!("/friends/{}/block", alice.id), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "block: {blocked}");
    let (status, _) = server
        .put(&dm_votes, &alice, json!({ "answer_ids": [2] }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn bookmarks_are_personal_synchronised_and_follow_access() {
    let server = spawn_server("bookmarks").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let (guild_id, text, code) = server.guild(&carol, &[&alice, &bob]).await;
    let pair = server.open_dm(&alice, &bob).await;
    let announcement = server
        .say(
            &carol,
            &format!("/channels/{text}/messages"),
            json!({ "content": "réunion lundi" }),
        )
        .await;
    let file = server.upload(&bob, pair, b"plan du projet").await;
    let shared = server
        .say(
            &bob,
            &format!("/dms/{pair}/messages"),
            json!({ "content": "le plan", "attachment_ids": [file["id"]] }),
        )
        .await;
    let (mut alice_socket, _) = connect_as(&server, &alice).await;

    let (status, saved) = server
        .post(
            "/users/@me/bookmarks",
            &alice,
            json!({ "channel_id": text.to_string(), "message_id": announcement["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "bookmark: {saved}");
    assert_eq!(saved["kind"], "channel");
    assert_eq!(saved["guild_id"], json!(guild_id.to_string()));
    assert_eq!(saved["message"]["content"], "réunion lundi");
    let created = dispatch_where(&mut alice_socket, "BOOKMARK_CREATE", |_| true).await;
    assert_eq!(created["id"], saved["id"]);
    let (status, again) = server
        .post(
            "/users/@me/bookmarks",
            &alice,
            json!({ "channel_id": text.to_string(), "message_id": announcement["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["id"], saved["id"]);

    let (status, kept_file) = server
        .post(
            "/users/@me/bookmarks",
            &alice,
            json!({ "dm_id": pair.to_string(), "message_id": shared["id"], "attachment_id": file["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "file bookmark: {kept_file}");
    assert_eq!(kept_file["kind"], "dm");
    assert_eq!(kept_file["attachment_id"], file["id"]);
    assert!(kept_file["message"]["attachments"][0]["url"]
        .as_str()
        .is_some_and(|url| !url.is_empty()));
    for refused in [
        json!({ "dm_id": pair.to_string(), "message_id": shared["id"], "attachment_id": "1" }),
        json!({ "dm_id": pair.to_string(), "channel_id": text.to_string(), "message_id": shared["id"] }),
        json!({ "message_id": shared["id"] }),
    ] {
        let (status, _) = server.post("/users/@me/bookmarks", &alice, refused).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = server
        .post(
            "/users/@me/bookmarks",
            &carol,
            json!({ "dm_id": pair.to_string(), "message_id": shared["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, ready) = connect_as(&server, &alice).await;
    let keys = ready["bookmarks"].as_array().expect("ready bookmarks");
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0]["id"], kept_file["id"]);
    assert_eq!(keys[0]["attachment_id"], file["id"]);

    let (status, listed) = server.get("/users/@me/bookmarks", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids(&listed, "/id"),
        vec![
            kept_file["id"].as_str().expect("id").to_string(),
            saved["id"].as_str().expect("id").to_string()
        ]
    );
    let (_, first) = server.get("/users/@me/bookmarks?limit=1", &alice).await;
    assert_eq!(first.as_array().expect("page").len(), 1);
    let (_, next) = server
        .get(
            &format!(
                "/users/@me/bookmarks?limit=1&before={}",
                first[0]["id"].as_str().expect("id")
            ),
            &alice,
        )
        .await;
    assert_eq!(next[0]["id"], saved["id"]);
    let (status, bob_list) = server.get("/users/@me/bookmarks", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(bob_list.as_array().expect("bob list").is_empty());
    let (status, _) = server
        .delete(
            &format!("/users/@me/bookmarks/{}", saved["id"].as_str().expect("id")),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = server
        .delete(&format!("/guilds/{guild_id}/members/me"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, outside) = server.get("/users/@me/bookmarks", &alice).await;
    assert_eq!(
        ids(&outside, "/id"),
        vec![kept_file["id"].as_str().expect("id").to_string()]
    );
    let (status, _) = server
        .post(&format!("/invites/{code}"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, back) = server.get("/users/@me/bookmarks", &alice).await;
    assert_eq!(back.as_array().expect("back").len(), 2);

    let (status, export) = server.get("/users/@me/export", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(export["bookmarks"].as_array().expect("exported").len(), 2);

    let (status, _) = server
        .delete(
            &format!(
                "/dms/{pair}/messages/{}",
                shared["id"].as_str().expect("id")
            ),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, remaining) = server.get("/users/@me/bookmarks", &alice).await;
    assert_eq!(
        ids(&remaining, "/id"),
        vec![saved["id"].as_str().expect("id").to_string()]
    );

    let (status, _) = server
        .delete(
            &format!("/users/@me/bookmarks/{}", saved["id"].as_str().expect("id")),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let removed = dispatch_where(&mut alice_socket, "BOOKMARK_DELETE", |_| true).await;
    assert_eq!(removed["id"], saved["id"]);
    assert_eq!(removed["message_id"], announcement["id"]);
    let (_, empty) = server.get("/users/@me/bookmarks", &alice).await;
    assert!(empty.as_array().expect("empty").is_empty());
}
