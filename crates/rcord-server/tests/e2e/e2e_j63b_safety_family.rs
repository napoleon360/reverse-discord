use crate::common::{connect_async, GatewaySocket};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::Config;
use rcord_server::maintenance;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(900);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const PASSWORD: &str = "j63b salons proteges";
const TOTP_KEY: &str = "j63b family totp sealing key 0123456789abcdef";
const AGE_CODE: i64 = 40169;
const PROTECTED_CODE: i64 = 40170;
const LOCKED_CODE: i64 = 40171;
const CODE_INVALID: i64 = 40172;
const LINK_REFUSED: i64 = 40173;
const BOUNDARY: &str = "rcord-j63b-boundary";
const SECRET_TEXT: &str = "phrase que personne ne doit lire";

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    state: AppState,
}

struct Account {
    authorization: String,
    identify: String,
    id: Snowflake,
}

struct Room {
    guild: Snowflake,
    general: Snowflake,
    adult: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j63b-{label}-{}-{stamp}",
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

async fn spawn_server(label: &str) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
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

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

impl TestServer {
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
            .header("authorization", &account.authorization);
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

    async fn ok(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> Value {
        let (status, answer) = self.call(method, path, account, body).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    async fn get(&self, path: &str, account: &Account) -> Value {
        self.ok(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::POST, path, account, Some(body)).await
    }

    async fn register_as(&self, username: &str, protected: bool) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/register", self.http))
            .json(&json!({ "username": username, "password": PASSWORD, "protected": protected }))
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

    async fn register(&self, username: &str) -> Account {
        self.register_as(username, false).await
    }

    async fn robot(&self, owner: &Account, guild: Snowflake) -> Account {
        let created = self
            .post(
                "/applications",
                owner,
                json!({ "name": "Facteur", "description": "Robot communautaire" }),
            )
            .await;
        let application = id_of(&created["application"]["id"]);
        self.post(
            &format!("/applications/{application}/install"),
            owner,
            json!({ "guild_id": guild, "permissions": 3 }),
        )
        .await;
        let token = created["token"].as_str().expect("bot token").to_string();
        Account {
            authorization: format!("Bot {token}"),
            identify: format!("Bot {token}"),
            id: id_of(&created["application"]["bot"]["id"]),
        }
    }

    async fn befriend(&self, left: &Account, right: &Account) {
        self.post("/friends", left, json!({ "user_id": right.id }))
            .await;
        self.ok(
            Method::PUT,
            &format!("/friends/{}", left.id),
            right,
            Some(json!({})),
        )
        .await;
    }

    async fn enter(&self, owner: &Account, guild: Snowflake, member: &Account) {
        let invite = self
            .post(&format!("/guilds/{guild}/invites"), owner, json!({}))
            .await;
        let code = invite["code"].as_str().expect("invite code").to_string();
        self.post(&format!("/invites/{code}"), member, json!({}))
            .await;
    }

    async fn room(&self, owner: &Account, kind: &str, members: &[&Account]) -> Room {
        let guild = self
            .post("/guilds", owner, json!({ "name": "Atelier" }))
            .await;
        let guild = id_of(&guild["id"]);
        for member in members {
            self.enter(owner, guild, member).await;
        }
        let general = self
            .get(&format!("/guilds/{guild}/channels"), owner)
            .await
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .map(|channel| id_of(&channel["id"]))
            .expect("text channel");
        let adult = self
            .post(
                &format!("/guilds/{guild}/channels"),
                owner,
                json!({ "name": "salon-adulte", "kind": kind }),
            )
            .await;
        Room {
            guild,
            general,
            adult: id_of(&adult["id"]),
        }
    }

    async fn mark(&self, actor: &Account, channel: Snowflake, nsfw: bool) -> Value {
        self.ok(
            Method::PATCH,
            &format!("/channels/{channel}"),
            actor,
            Some(json!({ "nsfw": nsfw })),
        )
        .await
    }

    async fn safety(&self, account: &Account, patch: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, "/users/@me/safety", account, Some(patch))
            .await
    }

    async fn settle(&self, account: &Account, patch: Value) -> Value {
        let (status, answer) = self.safety(account, patch).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }

    async fn say(&self, author: &Account, channel: Snowflake, content: &str) -> Snowflake {
        let message = self
            .post(
                &format!("/channels/{channel}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        id_of(&message["id"])
    }

    async fn upload(&self, author: &Account, channel: Snowflake) -> Value {
        let form = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"channel_id\"\r\n\r\n{channel}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"note.txt\"\r\nContent-Type: text/plain\r\n\r\nbonjour\r\n--{BOUNDARY}--\r\n"
        );
        let response = self
            .client
            .post(format!("{}/api/v1/uploads", self.http))
            .header("authorization", &author.authorization)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(form)
            .send()
            .await
            .expect("upload request");
        assert_eq!(response.status(), StatusCode::OK);
        response.json().await.expect("upload body")
    }

    async fn names(&self, account: &Account, guild: Snowflake) -> Vec<Snowflake> {
        self.get(&format!("/guilds/{guild}/channels"), account)
            .await
            .as_array()
            .expect("channels")
            .iter()
            .map(|channel| id_of(&channel["id"]))
            .collect()
    }

    async fn links(&self, account: &Account) -> Vec<Value> {
        self.get("/family/links", account)
            .await
            .as_array()
            .expect("links")
            .clone()
    }

    async fn code(&self, youth: &Account) -> String {
        let issued = self.post("/family/code", youth, json!({})).await;
        issued["code"].as_str().expect("code").to_string()
    }

    async fn join(&self, parent: &Account, code: &str) -> (StatusCode, Value) {
        self.call(
            Method::POST,
            "/family/links",
            parent,
            Some(json!({ "code": code })),
        )
        .await
    }

    async fn accept(&self, youth: &Account, link: Snowflake) -> StatusCode {
        self.call(
            Method::POST,
            &format!("/family/links/{link}/accept"),
            youth,
            None,
        )
        .await
        .0
    }

    async fn relate(&self, parent: &Account, youth: &Account) -> Snowflake {
        let code = self.code(youth).await;
        let (status, refused) = self.join(parent, &code).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{refused}");
        let link = id_of(&self.links(youth).await[0]["id"]);
        assert_eq!(self.accept(youth, link).await, StatusCode::NO_CONTENT);
        link
    }

    async fn raw_view(&self, account: &Account, link: Snowflake) -> (StatusCode, String, Vec<u8>) {
        let response = self
            .client
            .get(format!("{}/api/v1/family/links/{link}/overview", self.http))
            .header("authorization", &account.authorization)
            .send()
            .await
            .expect("overview request");
        let kept = response
            .headers()
            .get("cache-control")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let status = response.status();
        (
            status,
            kept,
            response.bytes().await.expect("overview").to_vec(),
        )
    }

    async fn witnessed(
        &self,
        account: &Account,
        link: Snowflake,
        check: fn(&Value) -> bool,
    ) -> Value {
        for _ in 0..100 {
            let (status, _, bytes) = self.raw_view(account, link).await;
            assert_eq!(status, StatusCode::OK);
            let view: Value = serde_json::from_slice(&bytes).expect("view");
            if check(&view) {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the shared view never showed what happened");
    }

    async fn connect(&self, account: &Account) -> (GatewaySocket, Value) {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.identify } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        let ready = dispatched(&mut socket, "READY").await;
        (socket, ready)
    }

    async fn cleanup(self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

async fn dispatched(socket: &mut GatewaySocket, event: &str) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .unwrap_or_else(|_| panic!("{event} before timeout"))
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            if frame["op"] == OP_DISPATCH && frame["t"] == event {
                return frame["d"].clone();
            }
        }
    }
}

async fn heard(socket: &mut GatewaySocket) -> Vec<(String, Value)> {
    let deadline = tokio::time::Instant::now() + QUIET;
    let mut frames = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return frames;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return frames,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH {
                    frames.push((
                        frame["t"].as_str().unwrap_or_default().to_string(),
                        frame["d"].clone(),
                    ));
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => panic!("the gateway closed"),
        }
    }
}

fn names(frames: &[(String, Value)]) -> Vec<&str> {
    frames.iter().map(|(name, _)| name.as_str()).collect()
}

fn lists(ready: &Value, channel: Snowflake) -> bool {
    let wanted = json!(channel);
    ready["channels"]
        .as_array()
        .expect("channels")
        .iter()
        .any(|listed| listed["id"] == wanted)
}

#[tokio::test]
async fn nothing_changes_for_an_account_or_a_server_that_asked_for_nothing() {
    let server = spawn_server("rien").await;
    let alice = server.register("alice_j63b_rien").await;
    let room = server.room(&alice, "text", &[]).await;
    let settings = server.get("/users/@me/safety", &alice).await;
    assert_eq!(
        settings,
        json!({
            "protected": false,
            "age_confirmed": false,
            "sensitive_media": "flagged",
            "locked": false,
            "linked_parents": 0,
        })
    );
    let shown = server
        .get(&format!("/channels/{}", room.adult), &alice)
        .await;
    assert!(shown.get("nsfw").is_none());
    server.say(&alice, room.adult, "bonjour").await;
    let file = server.upload(&alice, room.general).await;
    assert!(file.get("sensitive").is_none());
    assert!(server.links(&alice).await.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn an_adult_room_stays_listed_but_its_content_waits_for_the_age() {
    let server = spawn_server("age").await;
    let owner = server.register("owner_j63b_age").await;
    let bob = server.register("bob_j63b_age").await;
    let room = server.room(&owner, "text", &[&bob]).await;
    let robot = server.robot(&owner, room.guild).await;
    server
        .settle(&owner, json!({ "age_confirmed": true }))
        .await;
    let old = server.say(&bob, room.adult, SECRET_TEXT).await;
    let (mut socket, _) = server.connect(&bob).await;
    let (mut machine, _) = server.connect(&robot).await;
    assert_eq!(server.mark(&owner, room.adult, true).await["nsfw"], true);
    let update = dispatched(&mut socket, "CHANNEL_UPDATE").await;
    assert_eq!(update["nsfw"], true);
    heard(&mut socket).await;
    server
        .say(
            &owner,
            room.adult,
            &format!("<@{}> {SECRET_TEXT} bis", bob.id),
        )
        .await;
    assert_eq!(
        dispatched(&mut machine, "MESSAGE_CREATE").await["channel_id"],
        json!(room.adult)
    );
    let frames = heard(&mut socket).await;
    assert!(
        !frames
            .iter()
            .any(|(_, data)| data.to_string().contains(SECRET_TEXT)),
        "{:?}",
        names(&frames)
    );
    assert!(server.names(&bob, room.guild).await.contains(&room.adult));
    let messages = format!("/channels/{}/messages", room.adult);
    for (method, path, body) in [
        (Method::GET, messages.clone(), None),
        (Method::GET, format!("{messages}/{old}"), None),
        (Method::GET, format!("/channels/{}/pins", room.adult), None),
        (
            Method::GET,
            format!("/channels/{}/threads", room.adult),
            None,
        ),
        (
            Method::POST,
            messages.clone(),
            Some(json!({ "content": "essai" })),
        ),
        (
            Method::PUT,
            format!("{messages}/{old}/reactions/%F0%9F%91%8D"),
            None,
        ),
    ] {
        let (status, refused) = server.call(method, &path, &bob, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {refused}");
        assert_eq!(refused["code"], AGE_CODE, "{path}");
    }
    for path in [
        format!("/guilds/{}/search?q=phrase", room.guild),
        "/users/@me/mentions".to_string(),
        "/users/@me/inbox/unread".to_string(),
    ] {
        let (_, found) = server.call(Method::GET, &path, &bob, None).await;
        assert!(!found.to_string().contains(SECRET_TEXT), "{path}: {found}");
    }
    let (status, _) = server.call(Method::GET, &messages, &robot, None).await;
    assert_eq!(status, StatusCode::OK, "a robot has no age to confirm");

    let settings = server.settle(&bob, json!({ "age_confirmed": true })).await;
    assert_eq!(settings["age_confirmed"], true);
    dispatched(&mut socket, "USER_SAFETY_UPDATE").await;
    assert!(server
        .get(&messages, &bob)
        .await
        .to_string()
        .contains(SECRET_TEXT));
    server.say(&owner, room.adult, "visible").await;
    assert_eq!(
        dispatched(&mut socket, "MESSAGE_CREATE").await["content"],
        "visible"
    );
    server.settle(&bob, json!({ "age_confirmed": false })).await;
    dispatched(&mut socket, "USER_SAFETY_UPDATE").await;
    server.say(&owner, room.adult, SECRET_TEXT).await;
    let frames = heard(&mut socket).await;
    assert!(!names(&frames).contains(&"MESSAGE_CREATE"));
    let (status, refused) = server.call(Method::GET, &messages, &bob, None).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::FORBIDDEN, &json!(AGE_CODE))
    );
    server.cleanup().await;
}

#[tokio::test]
async fn an_adult_room_does_not_exist_for_a_protected_account_even_as_owner_or_administrator() {
    let server = spawn_server("protege").await;
    let owner = server.register("owner_j63b_pro").await;
    let admin = server.register("admin_j63b_pro").await;
    let young = server.register_as("young_j63b_pro", true).await;
    let room = server.room(&owner, "voice", &[&admin, &young]).await;
    let boss = server
        .post(
            &format!("/guilds/{}/roles", room.guild),
            &owner,
            json!({ "name": "Chefs", "permissions": 1u64 << 11 }),
        )
        .await;
    for member in [&admin, &young] {
        server
            .ok(
                Method::PUT,
                &format!(
                    "/guilds/{}/members/{}/roles/{}",
                    room.guild,
                    member.id,
                    id_of(&boss["id"])
                ),
                &owner,
                None,
            )
            .await;
    }
    server
        .settle(&admin, json!({ "age_confirmed": true }))
        .await;
    let (mut socket, ready) = server.connect(&young).await;
    assert_eq!(ready["safety"]["protected"], true);
    assert!(lists(&ready, room.adult));
    server
        .post(
            "/voice/join",
            &young,
            json!({ "guild_id": room.guild, "channel_id": room.adult }),
        )
        .await;
    heard(&mut socket).await;
    server.mark(&admin, room.adult, true).await;
    let gone = dispatched(&mut socket, "CHANNEL_DELETE").await;
    assert_eq!(gone["id"], json!(room.adult));
    for _ in 0..50 {
        if server.state.voice.get(young.id).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(server.state.voice.get(young.id).is_none(), "still in voice");
    assert!(!server.names(&young, room.guild).await.contains(&room.adult));
    for (method, path, body) in [
        (Method::GET, format!("/channels/{}", room.adult), None),
        (
            Method::GET,
            format!("/channels/{}/messages", room.adult),
            None,
        ),
        (
            Method::PATCH,
            format!("/channels/{}", room.adult),
            Some(json!({ "nsfw": false })),
        ),
        (
            Method::POST,
            "/voice/join".to_string(),
            Some(json!({ "guild_id": room.guild, "channel_id": room.adult })),
        ),
    ] {
        let (status, refused) = server.call(method, &path, &young, body).await;
        assert!(
            matches!(status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND),
            "{path}: {status} {refused}"
        );
        assert_ne!(refused["code"], AGE_CODE, "{path} tells the room exists");
    }
    let (status, refused) = server
        .safety(&young, json!({ "age_confirmed": true }))
        .await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::FORBIDDEN, &json!(PROTECTED_CODE))
    );
    let (status, refused) = server
        .call(
            Method::PATCH,
            &format!("/channels/{}", room.general),
            &young,
            Some(json!({ "nsfw": true })),
        )
        .await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::FORBIDDEN, &json!(PROTECTED_CODE))
    );

    let (status, refused) = server
        .safety(&owner, json!({ "protected": true, "age_confirmed": true }))
        .await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::FORBIDDEN, &json!(PROTECTED_CODE))
    );
    let kept = server.get("/users/@me/safety", &owner).await;
    assert_eq!(kept["protected"], false, "a refusal writes nothing");

    let (mut chief, before) = server.connect(&owner).await;
    assert!(lists(&before, room.adult));
    server.settle(&owner, json!({ "protected": true })).await;
    assert_eq!(
        dispatched(&mut chief, "CHANNEL_DELETE").await["id"],
        json!(room.adult)
    );
    assert!(!server.names(&owner, room.guild).await.contains(&room.adult));
    let (_, after) = server.connect(&owner).await;
    assert!(!lists(&after, room.adult));
    server.settle(&owner, json!({ "protected": false })).await;
    assert_eq!(
        dispatched(&mut chief, "CHANNEL_CREATE").await["id"],
        json!(room.adult)
    );
    server.mark(&admin, room.adult, false).await;
    assert_eq!(
        dispatched(&mut socket, "CHANNEL_CREATE").await["id"],
        json!(room.adult)
    );
    server.cleanup().await;
}

#[tokio::test]
async fn the_posts_of_an_adult_forum_follow_their_room() {
    let server = spawn_server("forum").await;
    let owner = server.register("owner_j63b_for").await;
    let bob = server.register("bob_j63b_for").await;
    let young = server.register_as("young_j63b_for", true).await;
    let room = server.room(&owner, "forum", &[&bob, &young]).await;
    server
        .settle(&owner, json!({ "age_confirmed": true }))
        .await;
    server.mark(&owner, room.adult, true).await;
    let file = server.upload(&owner, room.adult).await;
    let posts = format!("/channels/{}/forum/posts", room.adult);
    let post = server
        .post(
            &posts,
            &owner,
            json!({ "title": SECRET_TEXT, "content": SECRET_TEXT }),
        )
        .await;
    let thread = id_of(&post["thread"]["id"]);
    let replies = format!("/threads/{thread}/messages");
    let (mut waiting, _) = server.connect(&bob).await;
    let (mut hidden, _) = server.connect(&young).await;
    let reply = server
        .post(
            &replies,
            &owner,
            json!({ "content": SECRET_TEXT, "attachment_ids": [file["id"]] }),
        )
        .await;
    assert_eq!(reply["attachments"][0]["sensitive"], true);
    assert!(server
        .get(&replies, &owner)
        .await
        .to_string()
        .contains(SECRET_TEXT));
    for socket in [&mut waiting, &mut hidden] {
        let frames = heard(socket).await;
        assert!(
            !frames
                .iter()
                .any(|(_, data)| data.to_string().contains(SECRET_TEXT)),
            "{:?}",
            names(&frames)
        );
    }
    let shown = format!("{posts}/{thread}");
    let alone = format!("/threads/{thread}");
    for path in [&posts, &shown, &alone, &replies] {
        let (status, refused) = server.call(Method::GET, path, &bob, None).await;
        assert_eq!(
            (status, &refused["code"]),
            (StatusCode::FORBIDDEN, &json!(AGE_CODE)),
            "{path}"
        );
        let (status, refused) = server.call(Method::GET, path, &young, None).await;
        assert!(
            matches!(status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND),
            "{path}: {status} {refused}"
        );
        assert_ne!(refused["code"], AGE_CODE, "{path}");
    }
    server
        .ok(
            Method::DELETE,
            &format!("/channels/{}", room.adult),
            &owner,
            None,
        )
        .await;
    assert_eq!(
        dispatched(&mut waiting, "CHANNEL_DELETE").await["id"],
        json!(room.adult)
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_file_is_marked_when_sent_by_a_moderator_or_by_its_room() {
    let server = spawn_server("media").await;
    let owner = server.register("owner_j63b_med").await;
    let bob = server.register("bob_j63b_med").await;
    let room = server.room(&owner, "text", &[&bob]).await;
    for account in [&owner, &bob] {
        server
            .settle(account, json!({ "age_confirmed": true }))
            .await;
    }
    let post = |file: Value, channel: Snowflake| {
        let server = &server;
        let bob = &bob;
        async move {
            server
                .post(
                    &format!("/channels/{channel}/messages"),
                    bob,
                    json!({ "content": "", "attachment_ids": [file["id"]] }),
                )
                .await
        }
    };
    let chosen = server.upload(&bob, room.general).await;
    server
        .ok(
            Method::PATCH,
            &format!("/uploads/{}", id_of(&chosen["id"])),
            &bob,
            Some(json!({ "sensitive": true })),
        )
        .await;
    let sent = post(chosen, room.general).await;
    assert_eq!(sent["attachments"][0]["sensitive"], true);

    let plain = post(server.upload(&bob, room.general).await, room.general).await;
    assert!(plain["attachments"][0].get("sensitive").is_none());
    let route = format!(
        "/channels/{}/messages/{}/sensitive",
        room.general,
        id_of(&plain["id"])
    );
    let wanted = Some(json!({ "sensitive": true }));
    let (status, _) = server.call(Method::PUT, &route, &bob, wanted.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (mut socket, _) = server.connect(&bob).await;
    let marked = server.ok(Method::PUT, &route, &owner, wanted).await;
    assert_eq!(marked["attachments"][0]["sensitive"], true);
    assert_eq!(
        dispatched(&mut socket, "MESSAGE_UPDATE").await["attachments"][0]["sensitive"],
        true
    );
    let audit = server
        .get(&format!("/guilds/{}/audit-logs", room.guild), &owner)
        .await
        .to_string();
    assert!(audit.contains("message_sensitive_update"));
    assert!(!audit.contains("note.txt"));

    server.mark(&owner, room.adult, true).await;
    let adult = post(server.upload(&bob, room.adult).await, room.adult).await;
    assert_eq!(adult["attachments"][0]["sensitive"], true);
    let served = adult["attachments"][0]["url"].as_str().expect("file url");
    let file = served.strip_prefix("/api/v1").expect("api file");
    assert_eq!(server.get(file, &bob).await, "bonjour");
    server.settle(&bob, json!({ "age_confirmed": false })).await;
    let (status, refused) = server.call(Method::GET, file, &bob, None).await;
    assert_ne!(status, StatusCode::OK, "{refused}");
    assert_ne!(refused, "bonjour");
    server.settle(&bob, json!({ "age_confirmed": true })).await;
    server.mark(&owner, room.adult, false).await;
    let kept = server
        .get(
            &format!("/channels/{}/messages/{}", room.adult, id_of(&adult["id"])),
            &owner,
        )
        .await;
    assert_eq!(kept["attachments"][0]["sensitive"], true);
    server.cleanup().await;
}

#[tokio::test]
async fn a_protected_account_receives_strangers_as_requests_and_keeps_its_activity_from_them() {
    let server = spawn_server("sobre").await;
    let owner = server.register("owner_j63b_sob").await;
    let young = server.register("young_j63b_sob").await;
    let friend = server.register("friend_j63b_sob").await;
    server.room(&owner, "text", &[&young, &friend]).await;
    server.befriend(&young, &friend).await;
    server
        .ok(
            Method::PATCH,
            "/users/@me/settings",
            &young,
            Some(json!({ "ui": { "dm_privacy": "everyone" } })),
        )
        .await;
    let (mut stranger, _) = server.connect(&owner).await;
    let (mut close, _) = server.connect(&friend).await;
    server.settle(&young, json!({ "protected": true })).await;
    let (mut socket, _) = server.connect(&young).await;
    let activity = json!({
        "op": 3,
        "d": { "status": "online", "activities": [{ "kind": "playing", "name": "Echecs" }] }
    });
    socket
        .send(Message::Text(activity.to_string().into()))
        .await
        .expect("activity");
    let told = |frames: &[(String, Value)]| {
        frames
            .iter()
            .any(|(name, data)| name == "PRESENCE_UPDATE" && data.to_string().contains("Echecs"))
    };
    assert!(told(&heard(&mut close).await), "a friend still sees it");
    assert!(!told(&heard(&mut stranger).await), "a stranger must not");
    let channel = server
        .post("/dms", &owner, json!({ "recipient_ids": [young.id] }))
        .await;
    server
        .post(
            &format!("/dms/{}/messages", id_of(&channel["id"])),
            &owner,
            json!({ "content": "bonjour" }),
        )
        .await;
    let waiting = server.get("/users/@me/message-requests", &young).await;
    assert_eq!(waiting.as_array().map(Vec::len), Some(1));
    server.cleanup().await;
}

#[tokio::test]
async fn both_sides_of_a_family_link_read_the_same_bytes_and_never_a_message() {
    let server = spawn_server("famille").await;
    let parent = server.register("parent_j63b_fam").await;
    let youth = server.register_as("youth_j63b_fam", true).await;
    let friend = server.register("friend_j63b_fam").await;
    let early = server.register("early_j63b_fam").await;
    let outsider = server.register("outsider_j63b_fam").await;
    server.befriend(&youth, &early).await;

    let (capture, capturing) = crate::e2e_security::capture_logs().await;
    let code = server.code(&youth).await;
    let stored: Vec<(String,)> = sqlx::query_as("SELECT code_hash FROM family_codes")
        .fetch_all(&server.state.db.pool)
        .await
        .expect("codes");
    assert!(stored.len() == 1 && stored[0].0 != code);
    let (status, _) = server.join(&parent, &code).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, refused) = server.join(&outsider, &code).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::FORBIDDEN, &json!(CODE_INVALID)),
        "a code works once"
    );
    drop(capturing);
    let journal = capture.text();
    assert!(journal.contains("/family/links"), "nothing was captured");
    assert!(!journal.contains(&code) && !journal.contains(&stored[0].0));
    let link = id_of(&server.links(&youth).await[0]["id"]);
    for account in [&parent, &youth, &outsider] {
        assert_eq!(
            server.raw_view(account, link).await.0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(server.accept(&parent, link).await, StatusCode::FORBIDDEN);
    let (mut watcher, _) = server.connect(&parent).await;
    let (mut young, _) = server.connect(&youth).await;
    assert_eq!(server.accept(&youth, link).await, StatusCode::NO_CONTENT);
    dispatched(&mut watcher, "FAMILY_UPDATE").await;
    assert_eq!(
        dispatched(&mut young, "USER_SAFETY_UPDATE").await["linked_parents"],
        1
    );

    server.befriend(&youth, &friend).await;
    let room = server.room(&friend, "text", &[&youth]).await;
    server.say(&youth, room.general, SECRET_TEXT).await;
    let dm = server
        .post("/dms", &youth, json!({ "recipient_ids": [friend.id] }))
        .await;
    let dm_id = id_of(&dm["id"]);
    server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &youth,
            json!({ "content": SECRET_TEXT }),
        )
        .await;
    server
        .post("/voice/join", &youth, json!({ "dm_id": dm_id }))
        .await;
    server
        .ok(
            Method::PATCH,
            "/users/@me/settings",
            &youth,
            Some(json!({ "ui": { "dm_privacy": "friends_only" } })),
        )
        .await;
    let counted = |kind: &'static str| {
        let pool = server.state.db.pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM family_events WHERE kind = ?")
                .bind(kind)
                .fetch_one(&pool)
                .await
                .expect("moments")
        }
    };
    let today = server
        .witnessed(&parent, link, |view| {
            view["setting_changes"][0]["setting"] == "privacy"
        })
        .await;
    assert_eq!(counted("voice_call").await, 1);
    assert_eq!(today["voice_calls"], 0, "a call waits for the next day");
    assert!(!names(&heard(&mut watcher).await).contains(&"FAMILY_UPDATE"));
    server
        .ok(
            Method::PATCH,
            "/voice/state",
            &youth,
            Some(json!({ "self_video": true })),
        )
        .await;
    assert_eq!(counted("video_call").await, 1);
    let (_, _, bytes) = server.raw_view(&parent, link).await;
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).expect("view"),
        today
    );
    sqlx::query("UPDATE family_events SET happened_at = happened_at - 86400")
        .execute(&server.state.db.pool)
        .await
        .expect("a day later");
    let view = server
        .witnessed(&parent, link, |view| view["video_calls"] == 1)
        .await;
    assert_eq!(view["voice_calls"], 0);
    let shared = view["new_friends"][0]["day"].as_str().expect("a day");
    assert_eq!(shared.len(), "2027-01-15".len(), "no hour: {shared}");
    assert_eq!(view["new_friends"][0]["name"], "friend_j63b_fam");
    assert_eq!(view["new_friends"].as_array().map(Vec::len), Some(1));
    assert_eq!(view["new_guilds"][0]["name"], "Atelier");
    let (_, kept, seen) = server.raw_view(&parent, link).await;
    let (_, _, own) = server.raw_view(&youth, link).await;
    assert_eq!(seen, own);
    assert_eq!(kept, "private, no-store");
    let text = String::from_utf8(seen).expect("text");
    for hidden in [
        SECRET_TEXT.to_string(),
        "general".to_string(),
        "early_j63b_fam".to_string(),
        dm_id.to_string(),
        friend.id.to_string(),
        room.general.to_string(),
    ] {
        assert!(!text.contains(&hidden), "{hidden} in {text}");
    }
    assert_eq!(
        server.raw_view(&outsider, link).await.0,
        StatusCode::FORBIDDEN
    );

    server
        .call(
            Method::PUT,
            &format!("/family/links/{link}"),
            &parent,
            Some(json!({ "locked": true })),
        )
        .await;
    let (status, refused) = server.safety(&youth, json!({ "protected": false })).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::FORBIDDEN, &json!(LOCKED_CODE))
    );
    let (status, _) = server
        .call(
            Method::PUT,
            &format!("/family/links/{link}"),
            &youth,
            Some(json!({ "locked": false })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    heard(&mut watcher).await;
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/family/links/{link}"),
            &youth,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let ended = dispatched(&mut watcher, "FAMILY_UPDATE").await;
    assert_eq!(ended["ended"], true);
    for account in [&parent, &youth] {
        assert_eq!(
            server.raw_view(account, link).await.0,
            StatusCode::FORBIDDEN
        );
        assert!(server.links(account).await.is_empty());
    }
    let (events,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM family_events")
        .fetch_one(&server.state.db.pool)
        .await
        .expect("events");
    assert_eq!(events, 0);
    server.settle(&youth, json!({ "protected": false })).await;
    heard(&mut watcher).await;
    server.befriend(&youth, &outsider).await;
    assert!(!names(&heard(&mut watcher).await).contains(&"FAMILY_UPDATE"));

    let again = server.relate(&parent, &youth).await;
    let (_, _, bytes) = server.raw_view(&parent, again).await;
    let fresh: Value = serde_json::from_slice(&bytes).expect("fresh view");
    assert_eq!(fresh["new_friends"], json!([]));
    assert_eq!(fresh["new_guilds"], json!([]));
    assert_eq!(fresh["voice_calls"], 0);
    server.cleanup().await;
}

#[tokio::test]
async fn a_family_link_refuses_a_wrong_or_late_code_a_protected_parent_and_a_chain() {
    let server = spawn_server("refus").await;
    let parent = server.register("parent_j63b_ref").await;
    let youth = server.register("youth_j63b_ref").await;
    let sheltered = server.register_as("shelter_j63b_ref", true).await;
    let third = server.register("third_j63b_ref").await;
    let invalid = |(status, refused): (StatusCode, Value)| {
        assert_eq!(
            (status, &refused["code"]),
            (StatusCode::FORBIDDEN, &json!(CODE_INVALID))
        );
        refused
    };
    let unknown = invalid(server.join(&parent, &"0".repeat(64)).await);
    invalid(server.join(&parent, "bonjour").await);
    let late = server.code(&youth).await;
    sqlx::query("UPDATE family_codes SET expires_at = 1")
        .execute(&server.state.db.pool)
        .await
        .expect("late code");
    assert_eq!(invalid(server.join(&parent, &late).await), unknown);
    let own = server.code(&youth).await;
    assert_eq!(invalid(server.join(&youth, &own).await), unknown);
    let code = server.code(&youth).await;
    let (_, refused) = server.join(&sheltered, &code).await;
    assert_eq!(refused["code"], LINK_REFUSED);
    let (status, _) = server.join(&parent, &code).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "a refusal keeps the code");
    let (status, refused) = server.safety(&parent, json!({ "protected": true })).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::FORBIDDEN, &json!(LINK_REFUSED))
    );
    let (_, refused) = server
        .call(Method::POST, "/family/code", &parent, Some(json!({})))
        .await;
    assert_eq!(refused["code"], LINK_REFUSED);
    let other = server.code(&third).await;
    let (_, refused) = server.join(&youth, &other).await;
    assert_eq!(refused["code"], LINK_REFUSED);

    let mut answers = Vec::new();
    while answers.len() < 9 {
        answers.push(server.join(&sheltered, &"0".repeat(64)).await.0);
    }
    assert!(answers.contains(&StatusCode::TOO_MANY_REQUESTS));

    let link = id_of(&server.links(&youth).await[0]["id"]);
    assert_eq!(server.accept(&youth, link).await, StatusCode::NO_CONTENT);
    let (status, answer) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &parent,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(server.links(&youth).await.is_empty());
    assert_eq!(server.raw_view(&youth, link).await.0, StatusCode::FORBIDDEN);
    assert_eq!(
        server.get("/users/@me/safety", &youth).await["linked_parents"],
        0
    );
    server.cleanup().await;
}

const ADULT_NAME: &str = "salon-adulte";

impl TestServer {
    async fn channel(&self, owner: &Account, guild: Snowflake, spec: Value) -> Snowflake {
        let created = self
            .post(&format!("/guilds/{guild}/channels"), owner, spec)
            .await;
        id_of(&created["id"])
    }

    async fn close_to_members(&self, owner: &Account, guild: Snowflake, channel: Snowflake) {
        self.ok(
            Method::PUT,
            &format!("/channels/{channel}/overwrites/{guild}"),
            owner,
            Some(json!({ "target_kind": "role", "allow": 0, "deny": 1 })),
        )
        .await;
    }

    async fn promote(
        &self,
        owner: &Account,
        guild: Snowflake,
        member: &Account,
        permissions: u64,
    ) -> Snowflake {
        let role = self
            .post(
                &format!("/guilds/{guild}/roles"),
                owner,
                json!({ "name": "Chefs", "permissions": permissions }),
            )
            .await;
        let role = id_of(&role["id"]);
        self.ok(
            Method::PUT,
            &format!("/guilds/{guild}/members/{}/roles/{role}", member.id),
            owner,
            None,
        )
        .await;
        role
    }

    async fn arm(&self, username: &str, account: &Account) {
        maintenance::set_instance_admin(&self.state.db.pool, username, true)
            .await
            .expect("promotion")
            .expect("a known account");
        crate::common::arm_admin(
            &self.client,
            &format!("{}/api/v1", self.http),
            &account.identify,
            PASSWORD,
        )
        .await;
    }
}

fn named(frames: &[(String, Value)], channel: Snowflake) -> Vec<&str> {
    let wanted = channel.to_string();
    frames
        .iter()
        .filter(|(_, data)| data.to_string().contains(&wanted))
        .map(|(name, _)| name.as_str())
        .collect()
}

#[tokio::test]
async fn a_protected_account_is_told_of_no_room_its_roles_kept_from_it() {
    let server = spawn_server("prive").await;
    let owner = server.register("owner_j63b_pri").await;
    let guest = server.register("guest_j63b_pri").await;
    let young = server.register("young_j63b_pri").await;
    let room = server.room(&owner, "voice", &[&guest, &young]).await;
    let secret = server
        .channel(
            &owner,
            room.guild,
            json!({ "name": "coulisses", "kind": "text" }),
        )
        .await;
    let later = server
        .channel(
            &owner,
            room.guild,
            json!({ "name": "reserve", "kind": "text" }),
        )
        .await;
    let open = server
        .channel(
            &owner,
            room.guild,
            json!({ "name": "ouvert", "kind": "text" }),
        )
        .await;
    for private in [secret, later] {
        server.close_to_members(&owner, room.guild, private).await;
    }
    server
        .settle(&guest, json!({ "age_confirmed": true }))
        .await;
    for channel in [room.adult, secret] {
        server.mark(&owner, channel, true).await;
    }
    server
        .post(
            "/voice/join",
            &guest,
            json!({ "guild_id": room.guild, "channel_id": room.adult }),
        )
        .await;
    let (mut socket, ready) = server.connect(&young).await;
    assert!(lists(&ready, room.adult) && !lists(&ready, secret));
    heard(&mut socket).await;

    server.settle(&young, json!({ "protected": true })).await;
    let frames = heard(&mut socket).await;
    assert_eq!(named(&frames, room.adult), ["CHANNEL_DELETE"]);
    assert_eq!(named(&frames, secret), [""; 0]);
    let seat = |frames: &[(String, Value)]| {
        frames
            .iter()
            .filter(|(name, data)| {
                name == "VOICE_STATE_UPDATE" && data["user_id"] == json!(guest.id)
            })
            .map(|(_, data)| data["channel_id"].clone())
            .collect::<Vec<Value>>()
    };
    assert_eq!(seat(&frames), [Value::Null], "the occupant leaves the view");

    server.mark(&owner, later, true).await;
    server.mark(&owner, open, true).await;
    let frames = heard(&mut socket).await;
    assert_eq!(named(&frames, open), ["CHANNEL_DELETE"]);
    assert_eq!(named(&frames, later), [""; 0]);

    server.settle(&young, json!({ "protected": false })).await;
    let frames = heard(&mut socket).await;
    assert!(named(&frames, room.adult).contains(&"CHANNEL_CREATE"));
    assert_eq!(named(&frames, open), ["CHANNEL_CREATE"]);
    assert_eq!(seat(&frames), [json!(room.adult)], "the occupant is back");
    for private in [secret, later] {
        assert_eq!(named(&frames, private), [""; 0]);
    }
    server.cleanup().await;
}

#[tokio::test]
async fn the_report_of_an_adult_message_gives_its_text_only_to_who_may_read_it() {
    let server = spawn_server("signal").await;
    let owner = server.register("owner_j63b_sig").await;
    let bob = server.register("bob_j63b_sig").await;
    let warden = server.register("warden_j63b_sig").await;
    let room = server.room(&owner, "text", &[&bob, &warden]).await;
    server.promote(&owner, room.guild, &warden, 1 << 9).await;
    for account in [&owner, &bob] {
        server
            .settle(account, json!({ "age_confirmed": true }))
            .await;
    }
    server.mark(&owner, room.adult, true).await;
    let message = server.say(&owner, room.adult, SECRET_TEXT).await;
    let reports = format!("/guilds/{}/reports", room.guild);
    let filed = server
        .post(
            &reports,
            &bob,
            json!({ "target_message_id": message, "reason": "à relire" }),
        )
        .await;
    let one = format!("{reports}/{}", id_of(&filed["id"]));
    let treated = || Some(json!({ "status": "resolved" }));
    let listed = server.get(&reports, &warden).await;
    assert_eq!(listed[0]["reason"], "à relire");
    assert_eq!(listed[0]["message_content"], Value::Null);
    let answer = server.ok(Method::PATCH, &one, &warden, treated()).await;
    assert_eq!(answer["status"], "resolved");
    assert_eq!(answer["message_content"], Value::Null);
    server
        .settle(&warden, json!({ "age_confirmed": true }))
        .await;
    let answer = server.ok(Method::PATCH, &one, &warden, treated()).await;
    assert_eq!(answer["message_content"], SECRET_TEXT);

    server.arm("owner_j63b_sig", &owner).await;
    let shown = server.get("/admin/reports", &owner).await;
    assert_eq!(shown[0]["message_content"], SECRET_TEXT);
    server
        .settle(&owner, json!({ "age_confirmed": false }))
        .await;
    let shown = server.get("/admin/reports", &owner).await;
    assert_eq!(shown[0]["reason"], "à relire");
    assert_eq!(shown[0]["message_content"], Value::Null);
    server.cleanup().await;
}

#[tokio::test]
async fn mentions_counted_in_an_adult_room_wait_for_the_age_too() {
    let server = spawn_server("compte").await;
    let owner = server.register("owner_j63b_cpt").await;
    let bob = server.register("bob_j63b_cpt").await;
    let room = server.room(&owner, "text", &[&bob]).await;
    for account in [&owner, &bob] {
        server
            .settle(account, json!({ "age_confirmed": true }))
            .await;
    }
    server.mark(&owner, room.adult, true).await;
    server
        .say(&owner, room.adult, &format!("bonjour <@{}>", bob.id))
        .await;
    let counted = || async {
        server
            .get("/read-states", &bob)
            .await
            .as_array()
            .expect("read states")
            .iter()
            .find(|state| state["channel_id"] == json!(room.adult))
            .map(|state| state["mention_count"].clone())
            .expect("listed room")
    };
    assert_eq!(counted().await, 1);
    server.settle(&bob, json!({ "age_confirmed": false })).await;
    assert_eq!(counted().await, 0);
    server.settle(&bob, json!({ "age_confirmed": true })).await;
    assert_eq!(counted().await, 1, "nothing was lost");
    server.cleanup().await;
}

#[tokio::test]
async fn a_protected_administrator_manages_a_server_without_a_trace_of_its_adult_rooms() {
    let server = spawn_server("trace").await;
    let owner = server.register("owner_j63b_tra").await;
    let young = server.register_as("young_j63b_tra", true).await;
    let room = server.room(&owner, "text", &[&young]).await;
    let role = server.promote(&owner, room.guild, &young, 1 << 11).await;
    let news = server
        .channel(
            &owner,
            room.guild,
            json!({ "name": "nouvelles", "kind": "text" }),
        )
        .await;
    server
        .ok(
            Method::PATCH,
            &format!("/channels/{}", room.adult),
            &owner,
            Some(json!({ "is_announcement": true })),
        )
        .await;
    server
        .settle(&owner, json!({ "age_confirmed": true }))
        .await;
    server
        .post(
            &format!("/channels/{}/followers", room.adult),
            &owner,
            json!({ "target_channel_id": news }),
        )
        .await;
    let overwrites = format!("/channels/{}/overwrites", room.adult);
    server
        .ok(
            Method::PUT,
            &format!("{overwrites}/{role}"),
            &owner,
            Some(json!({ "target_kind": "role", "allow": 1, "deny": 0 })),
        )
        .await;
    let (mut socket, _) = server.connect(&young).await;
    heard(&mut socket).await;
    server.mark(&owner, room.adult, true).await;
    let frames = heard(&mut socket).await;
    assert_eq!(named(&frames, room.adult), ["CHANNEL_DELETE"]);
    assert_eq!(
        server.call(Method::GET, &overwrites, &young, None).await.0,
        StatusCode::NOT_FOUND
    );

    let template = format!("/guilds/{}/template", room.guild);
    let pages = [
        format!("/guilds/{}/audit-logs", room.guild),
        format!("/guilds/{}/follows", room.guild),
        format!("/guilds/{}/overwrites", room.guild),
        format!("/guilds/{}/roles/{role}/preview", room.guild),
        template.clone(),
    ];
    let traced = |page: &Value| {
        let text = page.to_string();
        text.contains(ADULT_NAME) || text.contains(&room.adult.to_string())
    };
    for page in &pages {
        assert!(traced(&server.get(page, &owner).await), "{page}");
        let shown = server.get(page, &young).await;
        assert!(!traced(&shown), "{page}: {shown}");
    }
    let journal = server.get(&pages[0], &young).await.to_string();
    assert!(journal.contains("nouvelles"), "the rest stays readable");

    let whole = server.get(&template, &owner).await;
    let import = "/guilds/from-template";
    let (status, refused) = server
        .call(Method::POST, import, &young, Some(whole.clone()))
        .await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::FORBIDDEN, &json!(PROTECTED_CODE))
    );
    server.post(import, &owner, whole).await;
    let own = server.get(&template, &young).await;
    server.post(import, &young, own).await;

    server
        .ok(
            Method::DELETE,
            &format!("/channels/{}", room.adult),
            &owner,
            None,
        )
        .await;
    assert!(
        !traced(&server.get(&pages[0], &young).await),
        "once deleted"
    );
    assert!(!names(&heard(&mut socket).await).contains(&"AUDIT_LOG_ENTRY_CREATE"));
    server
        .ok(
            Method::PATCH,
            &format!("/channels/{news}"),
            &owner,
            Some(json!({ "topic": "agenda" })),
        )
        .await;
    dispatched(&mut socket, "AUDIT_LOG_ENTRY_CREATE").await;
    server.cleanup().await;
}

#[tokio::test]
async fn the_journal_of_a_protected_administrator_skips_every_kind_of_entry_about_an_adult_room() {
    let server = spawn_server("journal").await;
    let owner = server.register("owner_j63b_jou").await;
    let bob = server.register("bob_j63b_jou").await;
    let young = server.register_as("young_j63b_jou", true).await;
    let room = server.room(&owner, "forum", &[&bob, &young]).await;
    server.promote(&owner, room.guild, &young, 1 << 11).await;
    let mut voices = Vec::new();
    for name in ["vocal-adulte", "vocal-ordinaire"] {
        let spec = json!({ "name": name, "kind": "voice" });
        voices.push(server.channel(&owner, room.guild, spec).await);
    }
    for account in [&owner, &bob] {
        server
            .settle(account, json!({ "age_confirmed": true }))
            .await;
    }
    for channel in [room.adult, voices[0]] {
        server.mark(&owner, channel, true).await;
    }
    let (mut socket, _) = server.connect(&young).await;

    let tags = format!("/channels/{}/forum/tags", room.adult);
    let tagged = server
        .post(&tags, &owner, json!({ "name": "tag-adulte" }))
        .await;
    let tag = format!("{tags}/{}", id_of(&tagged["id"]));
    server
        .ok(
            Method::PATCH,
            &tag,
            &owner,
            Some(json!({ "name": "tag-renomme" })),
        )
        .await;
    server.ok(Method::DELETE, &tag, &owner, None).await;
    let posts = format!("/channels/{}/forum/posts", room.adult);
    let post = server
        .post(
            &posts,
            &bob,
            json!({ "title": SECRET_TEXT, "content": "bonjour" }),
        )
        .await;
    let post = format!("{posts}/{}", id_of(&post["thread"]["id"]));
    server
        .ok(
            Method::PATCH,
            &post,
            &owner,
            Some(json!({ "locked": true })),
        )
        .await;
    server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": room.guild, "channel_id": voices[1] }),
        )
        .await;
    let seat = format!("/guilds/{}/members/{}/voice", room.guild, bob.id);
    for channel in [voices[0], voices[1]] {
        server
            .ok(
                Method::PATCH,
                &seat,
                &owner,
                Some(json!({ "channel_id": channel })),
            )
            .await;
    }

    let traces = [
        "tag-adulte".to_string(),
        "tag-renomme".to_string(),
        SECRET_TEXT.to_string(),
        room.adult.to_string(),
        voices[0].to_string(),
    ];
    let journal = format!("/guilds/{}/audit-logs?limit=100", room.guild);
    for (name, data) in heard(&mut socket).await {
        let entry = data.to_string();
        assert!(
            name != "AUDIT_LOG_ENTRY_CREATE" || !traces.iter().any(|trace| entry.contains(trace)),
            "{entry}"
        );
    }
    for gone in [false, true] {
        if gone {
            for channel in [room.adult, voices[0]] {
                let path = format!("/channels/{channel}");
                server.ok(Method::DELETE, &path, &owner, None).await;
            }
        }
        let whole = server.get(&journal, &owner).await.to_string();
        let shown = server.get(&journal, &young).await.to_string();
        assert!(shown.contains("vocal-ordinaire"), "{shown}");
        for trace in &traces {
            assert!(whole.contains(trace), "{trace}");
            assert!(!shown.contains(trace), "{trace}, deleted: {gone}: {shown}");
        }
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_disabled_account_loses_its_family_code_with_its_links() {
    let server = spawn_server("coupe").await;
    let chief = server.register("chief_j63b_cou").await;
    let parent = server.register("parent_j63b_cou").await;
    let youth = server.register_as("youth_j63b_cou", true).await;
    let link = server.relate(&parent, &youth).await;
    let code = server.code(&youth).await;
    server.arm("chief_j63b_cou", &chief).await;
    let path = format!("/admin/users/{}", youth.id);
    for disabled in [true, false] {
        server
            .ok(
                Method::PATCH,
                &path,
                &chief,
                Some(json!({ "is_disabled": disabled })),
            )
            .await;
    }
    assert_eq!(
        server.raw_view(&parent, link).await.0,
        StatusCode::FORBIDDEN
    );
    assert!(server.links(&parent).await.is_empty());
    let (status, refused) = server.join(&parent, &code).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::FORBIDDEN, &json!(CODE_INVALID))
    );
    server.cleanup().await;
}

#[tokio::test]
async fn what_was_kept_from_an_adult_room_closes_again_when_the_answer_is_taken_back() {
    let server = spawn_server("garde").await;
    let owner = server.register("owner_j63b_gar").await;
    let bob = server.register("bob_j63b_gar").await;
    let room = server.room(&owner, "text", &[&bob]).await;
    let loud = server
        .channel(
            &owner,
            room.guild,
            json!({ "name": "vocal-adulte", "kind": "voice" }),
        )
        .await;
    let news = server
        .channel(
            &owner,
            room.guild,
            json!({ "name": "nouvelles", "kind": "text" }),
        )
        .await;
    server
        .ok(
            Method::PATCH,
            &format!("/channels/{}", room.adult),
            &owner,
            Some(json!({ "is_announcement": true })),
        )
        .await;
    server
        .post(
            &format!("/channels/{}/followers", room.adult),
            &owner,
            json!({ "target_channel_id": news }),
        )
        .await;
    let publication =
        |message: Snowflake| format!("/channels/{}/messages/{message}/crosspost", room.adult);
    let plain = server.say(&owner, room.adult, "annonce ordinaire").await;
    let sent = server.post(&publication(plain), &owner, json!({})).await;
    assert_eq!(sent["delivered"], 1, "{sent}");

    for account in [&owner, &bob] {
        server
            .settle(account, json!({ "age_confirmed": true }))
            .await;
    }
    for channel in [room.adult, loud] {
        server.mark(&owner, channel, true).await;
    }
    let kept = server.say(&owner, room.adult, SECRET_TEXT).await;
    let place = json!({ "channel_id": room.adult, "message_id": kept });
    server.post("/users/@me/bookmarks", &bob, place).await;
    server
        .post(
            "/users/@me/reminders",
            &bob,
            json!({ "channel_id": room.adult, "message_id": kept, "remind_at": AppState::now_secs() + 3_600 }),
        )
        .await;
    server.settle(&bob, json!({ "age_confirmed": false })).await;
    for path in [
        "/users/@me/bookmarks",
        "/users/@me/reminders",
        "/users/@me/export",
    ] {
        let (_, page) = server.call(Method::GET, path, &bob, None).await;
        assert!(!page.to_string().contains(SECRET_TEXT), "{path}: {page}");
    }
    for (path, body) in [
        (
            format!("/channels/{}/messages/{kept}/forward", room.adult),
            json!({ "channel_id": room.general }),
        ),
        (
            "/voice/join".to_string(),
            json!({ "guild_id": room.guild, "channel_id": loud }),
        ),
    ] {
        let (status, refused) = server.call(Method::POST, &path, &bob, Some(body)).await;
        assert_eq!(
            (status, &refused["code"]),
            (StatusCode::FORBIDDEN, &json!(AGE_CODE)),
            "{path}"
        );
    }
    let sent = server.post(&publication(kept), &owner, json!({})).await;
    assert_eq!(sent["delivered"], 0, "{sent}");
    let followed = format!("/channels/{news}/messages");
    let relayed = server.get(&followed, &owner).await.to_string();
    assert!(relayed.contains("annonce ordinaire") && !relayed.contains(SECRET_TEXT));
    server.cleanup().await;
}
