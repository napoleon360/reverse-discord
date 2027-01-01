use crate::common::{connect_async, GatewaySocket};
use axum::extract::State;
use rcord_db::repos::instance;
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::instance_ai::InstanceAiSettings;
use rcord_proto::Permissions;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use rcord_server::summaries::{now_ms, tick, SETTLE_MS};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_tungstenite::tungstenite::Message;

const PASSWORD: &str = "lot6 restes du lot";
const SETTINGS_CHANGED: i64 = 40183;
const PROTECTED: i64 = 40170;
const PACED: i64 = 40192;
const BURST: usize = 10;

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    state: AppState,
    files: PathBuf,
}

struct Account {
    authorization: String,
    identify: String,
    id: Snowflake,
}

#[derive(Clone)]
struct FakeAi {
    seen: Arc<Mutex<Vec<String>>>,
    gate: Arc<Semaphore>,
}

impl FakeAi {
    async fn start() -> (Self, String) {
        let ai = Self {
            seen: Arc::new(Mutex::new(Vec::new())),
            gate: Arc::new(Semaphore::new(1_000)),
        };
        let app = axum::Router::new()
            .route("/v1/chat/completions", axum::routing::post(answer))
            .with_state(ai.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("ai port");
        let addr = listener.local_addr().expect("ai address");
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (ai, format!("http://{addr}"))
    }

    fn calls(&self) -> usize {
        self.seen.lock().expect("seen").len()
    }

    fn read(&self, word: &str) -> bool {
        self.seen
            .lock()
            .expect("seen")
            .iter()
            .any(|body| body.contains(word))
    }

    async fn called(&self, times: usize) {
        for _ in 0..500 {
            if self.calls() >= times {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{} calls for {times}", self.calls());
    }
}

async fn answer(
    State(ai): State<FakeAi>,
    axum::Json(body): axum::Json<Value>,
) -> axum::Json<Value> {
    ai.seen.lock().expect("seen").push(body.to_string());
    ai.gate.acquire().await.expect("gate").forget();
    let content = json!({ "topic": "Sortie", "summary": "Une sortie samedi." }).to_string();
    axum::Json(json!({ "choices": [{ "message": { "content": content } }] }))
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-lot6-{label}-{}-{stamp}",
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
    let state = AppState::new(db, config);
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
        files,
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
        for _ in 0..200 {
            let (status, answer) = self
                .call(Method::POST, path, account, Some(body.clone()))
                .await;
            if status != StatusCode::TOO_MANY_REQUESTS {
                assert_eq!(status, StatusCode::OK, "{path}: {answer}");
                return answer;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        panic!("{path} stays limited");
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

    async fn patch(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::PATCH, path, account, Some(body)).await
    }

    async fn register(&self, username: &str) -> Account {
        self.register_as(username, false).await
    }

    async fn adult(&self, username: &str) -> Account {
        let account = self.register(username).await;
        let confirmed = json!({ "age_confirmed": true });
        self.patch("/users/@me/safety", &account, confirmed).await;
        account
    }

    async fn guild(&self, owner: &Account, members: &[&Account]) -> Snowflake {
        let guild = self
            .post("/guilds", owner, json!({ "name": "Atelier" }))
            .await;
        let guild = id_of(&guild["id"]);
        let invite = self
            .post(&format!("/guilds/{guild}/invites"), owner, json!({}))
            .await;
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            self.post(&format!("/invites/{code}"), member, json!({}))
                .await;
        }
        guild
    }

    async fn room(&self, owner: &Account, guild: Snowflake, name: &str) -> Snowflake {
        let body = json!({ "name": name, "kind": "text" });
        let created = self
            .post(&format!("/guilds/{guild}/channels"), owner, body)
            .await;
        id_of(&created["id"])
    }

    async fn role(&self, owner: &Account, guild: Snowflake, rights: Permissions) -> Snowflake {
        let body = json!({ "name": "Équipe", "permissions": rights });
        let created = self
            .post(&format!("/guilds/{guild}/roles"), owner, body)
            .await;
        id_of(&created["id"])
    }

    async fn trusted(
        &self,
        owner: &Account,
        guild: Snowflake,
        member: &Account,
        rights: Permissions,
    ) {
        let role = self.role(owner, guild, rights).await;
        let path = format!("/guilds/{guild}/members/{}/roles/{role}", member.id);
        let (status, answer) = self.call(Method::PUT, &path, owner, None).await;
        assert!(status.is_success(), "{status} {answer}");
    }

    async fn robot(&self, owner: &Account, guild: Snowflake) -> Account {
        let body = json!({ "name": "Lecteur", "description": "Lit un salon" });
        let created = self.post("/applications", owner, body).await;
        let application = &created["application"];
        let token = created["token"].as_str().expect("bot token").to_string();
        let robot = Account {
            authorization: format!("Bot {token}"),
            identify: token,
            id: id_of(&application["bot"]["id"]),
        };
        let path = format!("/applications/{}/install", id_of(&application["id"]));
        let body = json!({ "guild_id": guild, "permissions": Permissions::VIEW_CHANNEL });
        self.post(&path, owner, body).await;
        robot
    }

    async fn webhook(&self, owner: &Account, guild: Snowflake, room: Snowflake) -> Snowflake {
        let body = json!({ "channel_id": room, "name": "Relais" });
        let created = self
            .post(&format!("/guilds/{guild}/webhooks"), owner, body)
            .await;
        id_of(&created["id"])
    }

    async fn talk(&self, author: &Account, room: Snowflake, word: &str) {
        for index in 0..=BURST {
            let body = json!({ "content": format!("{word} numéro {index}") });
            self.post(&format!("/channels/{room}/messages"), author, body)
                .await;
        }
    }

    async fn topics(&self, reader: &Account, room: Snowflake) -> (String, usize) {
        let read = self
            .get(&format!("/channels/{room}/summaries"), reader)
            .await;
        (
            read["state"].as_str().expect("state").to_string(),
            read["topics"].as_array().expect("topics").len(),
        )
    }

    async fn mark(&self, owner: &Account, room: Snowflake, adult: bool) {
        self.patch(
            &format!("/channels/{room}"),
            owner,
            json!({ "nsfw": adult }),
        )
        .await;
    }

    async fn summarized(&self, owner: &Account, guild: Snowflake, ai: &str) {
        instance::save_ai_settings(
            &self.state.db.pool,
            &InstanceAiSettings {
                enabled: true,
                endpoint: Some(ai.into()),
                model: Some("llama3.2".into()),
                summary_burst_messages: BURST as u32,
                ..InstanceAiSettings::default()
            },
        )
        .await
        .expect("instance ai settings");
        self.patch(
            &format!("/guilds/{guild}/summaries"),
            owner,
            json!({ "enabled": true }),
        )
        .await;
    }

    async fn pass(&self) -> usize {
        tick(&self.state, now_ms() + SETTLE_MS + 1_000).await.stored as usize
    }

    async fn erase_until_paced(&self, paths: &[String], account: &Account) -> (usize, u64, Value) {
        let started = Instant::now();
        for (passed, path) in paths.iter().enumerate() {
            let (status, wait, answer) = self.erase(path, account).await;
            if status == StatusCode::TOO_MANY_REQUESTS {
                let most = 21 + started.elapsed().as_secs() as usize / 2;
                assert!((20..=most).contains(&passed), "{passed} passed: {answer}");
                return (passed, wait.expect("a delay"), answer);
            }
            assert!(status.is_success(), "{path}: {status} {answer}");
        }
        panic!("{} deletions in a row", paths.len());
    }

    async fn erase(&self, path: &str, account: &Account) -> (StatusCode, Option<u64>, Value) {
        let response = self
            .client
            .delete(format!("{}/api/v1{path}", self.http))
            .header("authorization", &account.authorization)
            .send()
            .await
            .expect("deletion");
        let status = response.status();
        let wait = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok()?.parse().ok());
        let text = response.text().await.expect("body");
        (
            status,
            wait,
            serde_json::from_str(&text).unwrap_or_default(),
        )
    }

    async fn connect(&self, account: &Account) -> GatewaySocket {
        self.greeted(account).await.0
    }

    async fn greeted(&self, account: &Account) -> (GatewaySocket, Vec<(String, Value)>) {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let identify = json!({ "op": 2, "d": { "token": account.identify } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        let greeting = heard(&mut socket).await;
        (socket, greeting)
    }

    async fn summarizes_adults(&self, reader: &Account, guild: Snowflake) -> Vec<Snowflake> {
        let rooms = self.get(&format!("/guilds/{guild}/channels"), reader).await;
        rooms
            .as_array()
            .expect("rooms")
            .iter()
            .filter(|room| room["adult_summaries"] == true)
            .map(|room| id_of(&room["id"]))
            .collect()
    }

    async fn cleanup(self) {
        self.state.db.pool.close().await;
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

#[tokio::test]
async fn an_adult_room_is_summarized_only_with_the_box_and_only_from_then_on() {
    let server = spawn_server("case").await;
    let (ai, address) = FakeAi::start().await;
    let owner = server.adult("owner_lot6_case").await;
    let reader = server.adult("reader_lot6_case").await;
    let unsure = server.register("unsure_lot6_case").await;
    let youth = server.register_as("lea_lot6_case", true).await;
    let guild = server.guild(&owner, &[&reader, &unsure, &youth]).await;
    server
        .trusted(&owner, guild, &youth, Permissions::MANAGE_GUILD)
        .await;
    let adult = server.room(&owner, guild, "adulte").await;
    server.mark(&owner, adult, true).await;
    server.summarized(&owner, guild, &address).await;
    let settings = format!("/guilds/{guild}/summaries");

    server.talk(&reader, adult, "avant").await;
    assert_eq!(server.pass().await, 0);
    assert_eq!(ai.calls(), 0, "nothing of an adult room is sent");
    assert_eq!(
        server.topics(&reader, adult).await,
        ("channel_off".to_string(), 0)
    );

    let read = server.get(&settings, &owner).await;
    assert_eq!(read["adult_rooms"], false);
    let wanted =
        |on: bool, read: &Value| json!({ "adult_rooms": on, "updated_at": read["updated_at"] });
    for (account, code) in [(&reader, 0), (&youth, PROTECTED)] {
        let (status, refused) = server
            .call(Method::PUT, &settings, account, Some(wanted(true, &read)))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
        assert!(code == 0 || refused["code"] == code, "{refused}");
    }
    assert_eq!(
        server.call(Method::GET, &settings, &reader, None).await.0,
        StatusCode::FORBIDDEN
    );
    let on = server
        .ok(Method::PUT, &settings, &owner, Some(wanted(true, &read)))
        .await;
    assert_eq!(on["adult_rooms"], true);
    assert_eq!(server.summarizes_adults(&reader, guild).await, [adult]);
    let (status, late) = server
        .call(Method::PUT, &settings, &owner, Some(wanted(false, &read)))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{late}");
    assert_eq!(late["code"], SETTINGS_CHANGED);

    assert_eq!(server.pass().await, 0);
    assert_eq!(ai.calls(), 0, "what was said before the box stays here");
    server.talk(&reader, adult, "apres").await;
    assert_eq!(server.pass().await, 1);
    assert!(ai.read("apres") && !ai.read("avant"));
    assert_eq!(
        server.topics(&reader, adult).await,
        ("active".to_string(), 1)
    );
    for account in [&unsure, &youth] {
        let path = format!("/channels/{adult}/summaries");
        let (status, refused) = server.call(Method::GET, &path, account, None).await;
        assert!(!status.is_success(), "{refused}");
        assert!(!refused.to_string().contains("Sortie"), "{refused}");
    }

    let off = server
        .ok(Method::PUT, &settings, &owner, Some(wanted(false, &on)))
        .await;
    assert_eq!(off["adult_rooms"], false);
    assert!(server.summarizes_adults(&reader, guild).await.is_empty());
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM channel_summaries")
        .fetch_one(&server.state.db.pool)
        .await
        .expect("summaries");
    assert_eq!(left, 0);
    let journal = server
        .get(&format!("/guilds/{guild}/audit-logs"), &owner)
        .await
        .to_string();
    assert_eq!(
        journal.matches("summaries_adult_rooms").count(),
        2,
        "{journal}"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_protected_manager_learns_nothing_of_the_summaries_of_adult_rooms() {
    let server = spawn_server("silence").await;
    let (_ai, address) = FakeAi::start().await;
    let owner = server.adult("owner_lot6_silence").await;
    let reader = server.adult("reader_lot6_silence").await;
    let youth = server.register_as("lea_lot6_silence", true).await;
    let guild = server.guild(&owner, &[&reader, &youth]).await;
    let rights = Permissions::MANAGE_GUILD | Permissions::VIEW_AUDIT_LOG;
    server.trusted(&owner, guild, &youth, rights).await;
    let adult = server.room(&owner, guild, "adulte").await;
    let plain = server.room(&owner, guild, "ordinaire").await;
    server.mark(&owner, adult, true).await;
    server.summarized(&owner, guild, &address).await;
    let settings = format!("/guilds/{guild}/summaries");

    let mut read = server.get(&settings, &owner).await;
    for on in [true, false] {
        let mut young_ears = server.connect(&youth).await;
        let mut grown_ears = server.connect(&reader).await;
        let wanted = json!({ "adult_rooms": on, "updated_at": read["updated_at"] });
        read = server
            .ok(Method::PUT, &settings, &owner, Some(wanted))
            .await;
        if on {
            server.talk(&reader, adult, "apres").await;
            assert_eq!(server.pass().await, 1);
        }
        let told = heard(&mut grown_ears).await;
        assert!(
            told.iter().any(|(name, data)| name == "CHANNEL_UPDATE"
                && data["id"] == json!(adult)
                && (data["adult_summaries"] == true) == on),
            "{told:#?}"
        );
        assert!(
            told.iter()
                .any(|(name, data)| name == "CHANNEL_SUMMARIES_UPDATE"
                    && data["channel_id"] == json!(adult)),
            "{told:#?}"
        );
        let mut reached = heard(&mut young_ears).await;
        reached.extend(server.greeted(&youth).await.1);
        for path in [
            "/guilds".to_string(),
            format!("/guilds/{guild}"),
            format!("/guilds/{guild}/channels"),
            format!("/guilds/{guild}/audit-logs"),
        ] {
            reached.push((path.clone(), server.get(&path, &youth).await));
        }
        assert!(reached.iter().any(|(name, _)| name == "READY"));
        let text = format!("{reached:?}");
        assert!(text.contains(&plain.to_string()), "{text}");
        for trace in ["adult_summaries", "adult_rooms", &adult.to_string()] {
            assert!(!text.contains(trace), "{trace}: {text}");
        }
        let seen = if on { vec![adult] } else { Vec::new() };
        assert_eq!(server.summarizes_adults(&reader, guild).await, seen);
        let (_, greeting) = server.greeted(&reader).await;
        assert_eq!(
            format!("{greeting:?}").contains("adult_summaries"),
            on,
            "{greeting:?}"
        );
        for (method, body) in [
            (Method::GET, None),
            (
                Method::PUT,
                Some(json!({ "adult_rooms": !on, "updated_at": read["updated_at"] })),
            ),
        ] {
            let (status, refused) = server.call(method, &settings, &youth, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
            assert_eq!(refused["code"], PROTECTED, "{refused}");
        }
    }

    let wanted = json!({ "adult_rooms": true, "updated_at": read["updated_at"] });
    server
        .ok(Method::PUT, &settings, &owner, Some(wanted))
        .await;
    server
        .patch(&settings, &owner, json!({ "enabled": false }))
        .await;
    assert!(server.summarizes_adults(&reader, guild).await.is_empty());
    server.cleanup().await;
}

#[tokio::test]
async fn a_room_that_becomes_adult_during_a_pass_is_neither_sent_nor_written() {
    let server = spawn_server("pendant").await;
    let (ai, address) = FakeAi::start().await;
    let owner = server.adult("owner_lot6_pendant").await;
    let guild = server.guild(&owner, &[]).await;
    let first = server.room(&owner, guild, "premier").await;
    let second = server.room(&owner, guild, "second").await;
    server.summarized(&owner, guild, &address).await;
    server.talk(&owner, first, "alpha").await;
    server.talk(&owner, second, "beta").await;

    ai.gate.forget_permits(usize::MAX >> 4);
    let state = server.state.clone();
    let pass = tokio::spawn(async move { tick(&state, now_ms() + SETTLE_MS + 1_000).await.stored });
    ai.called(1).await;
    let word = if ai.read("alpha") { "beta" } else { "alpha" };
    server.mark(&owner, first, true).await;
    server.mark(&owner, second, true).await;
    ai.gate.add_permits(1_000);
    assert_eq!(pass.await.expect("pass"), 0, "nothing is written");
    assert_eq!(ai.calls(), 1);
    assert!(!ai.read(word), "the room that waited was never sent");

    server.mark(&owner, first, false).await;
    assert_eq!(server.pass().await, 0);
    assert_eq!(
        ai.calls(),
        1,
        "what was said before is never taken up again"
    );
    server.talk(&owner, first, "gamma").await;
    assert_eq!(server.pass().await, 1);
    assert!(ai.read("gamma"));
    assert_eq!(
        server.topics(&owner, first).await,
        ("active".to_string(), 1)
    );
    server.mark(&owner, first, true).await;
    assert_eq!(
        server.topics(&owner, first).await,
        ("channel_off".to_string(), 0)
    );
    let template = server
        .get(&format!("/guilds/{guild}/template"), &owner)
        .await
        .to_string();
    assert!(!template.contains("adult_rooms"), "{template}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_room_that_is_no_longer_adult_keeps_its_past_whatever_the_order() {
    let server = spawn_server("ordre").await;
    let (ai, address) = FakeAi::start().await;
    let owner = server.adult("owner_lot6_ordre").await;
    let guild = server.guild(&owner, &[]).await;
    let quiet = server.room(&owner, guild, "discret").await;
    let paused = server.room(&owner, guild, "pause").await;
    server.summarized(&owner, guild, &address).await;
    for (room, word) in [(quiet, "intime"), (paused, "prive")] {
        server.mark(&owner, room, true).await;
        server.talk(&owner, room, word).await;
    }

    let path = format!("/channels/{quiet}");
    server
        .patch(&path, &owner, json!({ "summaries_disabled": true }))
        .await;
    server.mark(&owner, quiet, false).await;
    server
        .patch(&path, &owner, json!({ "summaries_disabled": false }))
        .await;
    assert_eq!(server.pass().await, 0);

    let path = format!("/guilds/{guild}/summaries");
    server
        .patch(&path, &owner, json!({ "enabled": false }))
        .await;
    server.mark(&owner, paused, false).await;
    server
        .patch(&path, &owner, json!({ "enabled": true }))
        .await;
    assert_eq!(server.pass().await, 0);
    assert_eq!(ai.calls(), 0, "nothing said in an adult room is sent later");

    for (room, word) in [(quiet, "marche"), (paused, "jardin")] {
        server.talk(&owner, room, word).await;
    }
    assert_eq!(server.pass().await, 2);
    assert!(ai.read("marche") && ai.read("jardin"));

    let robot = server.robot(&owner, guild).await;
    let ordinary = server.room(&owner, guild, "ordinaire").await;
    let path = format!("/channels/{quiet}");
    let shown = server.get(&path, &robot).await;
    assert_eq!(shown["name"], "discret");
    let history = server.get(&format!("{path}/messages"), &owner).await;
    let last = history
        .as_array()
        .expect("history")
        .iter()
        .filter(|said| said["content"].as_str().expect("text").contains("intime"))
        .map(|said| id_of(&said["id"]))
        .max_by_key(|id| id.as_u64())
        .expect("what was said before");
    assert_eq!(id_of(&shown["adult_until"]), last);
    for (path, account) in [(path, &owner), (format!("/channels/{ordinary}"), &robot)] {
        let shown = server.get(&path, account).await;
        assert!(shown["adult_until"].is_null(), "{shown}");
    }
    assert!(!ai.read("intime") && !ai.read("prive"));
    server.cleanup().await;
}

#[tokio::test]
async fn twenty_deletions_pass_in_a_row_and_the_next_one_waits_without_harm() {
    let server = spawn_server("suppressions").await;
    let owner = server.register("owner_lot6_suppr").await;
    let second = server.register("second_lot6_suppr").await;
    let guild = server.guild(&owner, &[&second]).await;
    let rights = Permissions::MANAGE_CHANNELS | Permissions::MANAGE_ROLES;
    server.trusted(&owner, guild, &second, rights).await;
    let host = server.room(&owner, guild, "accueil").await;
    let hidden = server.room(&owner, guild, "direction").await;
    let deny =
        json!({ "type": 0, "allow": Permissions::empty(), "deny": Permissions::VIEW_CHANNEL });
    let path = format!("/channels/{hidden}/permissions/{guild}");
    let (status, answer) = server.call(Method::PUT, &path, &owner, Some(deny)).await;
    assert!(status.is_success(), "{status} {answer}");

    let mut waiting = Vec::new();
    for index in 0..10 {
        let room = server.room(&owner, guild, &format!("salon-{index}")).await;
        waiting.push(format!("/channels/{room}"));
        let role = server.role(&owner, guild, Permissions::empty()).await;
        waiting.push(format!("/guilds/{guild}/roles/{role}"));
        let hook = server.webhook(&owner, guild, host).await;
        waiting.push(format!("/webhooks/{hook}"));
    }
    let elsewhere = server.guild(&owner, &[]).await;
    let abroad = server.room(&owner, elsewhere, "ailleurs").await;
    let (passed, wait, refused) = server.erase_until_paced(&waiting, &owner).await;
    let abroad = format!("/channels/{abroad}");
    let (status, _, answer) = server.erase(&abroad, &owner).await;
    assert!(status.is_success(), "one server counts alone: {answer}");
    assert_eq!(refused["code"], PACED);
    assert!((1..=2).contains(&wait), "{wait}");
    assert_eq!(refused["retry_after"], wait);
    let held = &waiting[passed];
    let kept = held.rsplit('/').next().expect("id");
    let roles = server.get(&format!("/guilds/{guild}/roles"), &owner).await;
    let rooms = server
        .get(&format!("/guilds/{guild}/channels"), &owner)
        .await;
    let hooks = server
        .get(&format!("/guilds/{guild}/webhooks"), &owner)
        .await;
    let left = format!("{roles}{rooms}{hooks}");
    assert!(left.contains(kept), "nothing is half deleted");
    for gone in &waiting[..passed] {
        let id = gone.rsplit('/').next().expect("id");
        assert!(!left.contains(id), "{gone} is deleted");
    }

    let unseen = format!("/channels/{hidden}");
    let (before, _, _) = server.erase(&unseen, &second).await;
    assert!(before == StatusCode::NOT_FOUND || before == StatusCode::FORBIDDEN);
    let mut others = Vec::new();
    for index in 0..30_i64 {
        sqlx::query(
            "INSERT INTO channels (id, guild_id, name, kind, position) VALUES (?, ?, 'autre', 'text', 50)",
        )
        .bind(900_000 + index)
        .bind(guild.as_u64() as i64)
        .execute(&server.state.db.pool)
        .await
        .expect("room");
        others.push(format!("/channels/{}", 900_000 + index));
    }
    server.erase_until_paced(&others, &second).await;
    let (after, _, _) = server.erase(&unseen, &second).await;
    assert_eq!(after, before, "a full count tells nothing of a hidden room");
    let changes = format!("role-change:{}", second.id);
    let minute = Duration::from_secs(60);
    while server.state.throttle(&changes, 60, minute).is_ok() {}
    let seen = others.last().expect("a room that stays");
    let (hurried, _, answer) = server.erase(seen, &second).await;
    assert_eq!(hurried, StatusCode::TOO_MANY_REQUESTS);
    assert_ne!(answer["code"], PACED, "{answer}");
    let absent = server.erase("/channels/1", &second).await;
    assert_eq!(absent.0, StatusCode::NOT_FOUND);
    assert_eq!(server.erase(&unseen, &second).await, absent);

    tokio::time::sleep(Duration::from_secs(wait)).await;
    let (status, _, answer) = server.erase(held, &owner).await;
    assert!(status.is_success(), "{answer}");
    server.cleanup().await;
}

async fn heard(socket: &mut GatewaySocket) -> Vec<(String, Value)> {
    let deadline = tokio::time::Instant::now() + Duration::from_millis(1_200);
    let mut frames = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return frames,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == 0 {
                    let name = frame["t"].as_str().unwrap_or_default();
                    frames.push((name.to_string(), frame["d"].clone()));
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => panic!("the gateway closed"),
        }
    }
}

#[tokio::test]
async fn a_conference_and_an_activity_empty_themselves_when_their_room_becomes_adult() {
    let server = spawn_server("conference").await;
    let owner = server.adult("owner_lot6_conf").await;
    let grown = server.adult("grown_lot6_conf").await;
    let unsure = server.register("unsure_lot6_conf").await;
    let youth = server.register_as("lea_lot6_conf", true).await;
    let guild = server.guild(&owner, &[&grown, &unsure, &youth]).await;
    let stage = server
        .post(
            &format!("/guilds/{guild}/channels"),
            &owner,
            json!({ "name": "Conférence", "kind": "stage" }),
        )
        .await;
    let stage = id_of(&stage["id"]);
    let table = server.room(&owner, guild, "tableau").await;
    let mut sockets = Vec::new();
    for account in [&owner, &grown, &unsure, &youth] {
        let socket = server.connect(account).await;
        server
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": guild, "channel_id": stage }),
            )
            .await;
        sockets.push(socket);
    }
    let launched = server
        .post(
            &format!("/channels/{table}/activities"),
            &youth,
            json!({ "activity_id": "rcord:whiteboard" }),
        )
        .await;
    let session = id_of(&launched["session"]["session_id"]);
    for account in [&unsure, &grown] {
        server
            .post(
                &format!("/activities/{session}/join"),
                account,
                json!({ "role": "player" }),
            )
            .await;
    }
    for room in [stage, table] {
        server.mark(&owner, room, true).await;
    }
    for account in [&unsure, &youth] {
        for _ in 0..50 {
            if server.state.voice.get(account.id).is_none()
                && server.state.activities.sessions_of(account.id).is_empty()
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(server.state.voice.get(account.id).is_none(), "on stage");
        assert!(
            server.state.activities.sessions_of(account.id).is_empty(),
            "still at the table"
        );
    }
    assert!(server.state.voice.get(grown.id).is_some());
    assert_eq!(server.state.activities.sessions_of(grown.id).len(), 1);
    let mut grown_socket = sockets.remove(1);
    let mut outside: Vec<GatewaySocket> = sockets.split_off(1);
    for socket in outside.iter_mut() {
        heard(socket).await;
    }
    heard(&mut grown_socket).await;
    server
        .post(
            &format!("/activities/{session}/join"),
            &owner,
            json!({ "role": "spectator" }),
        )
        .await;
    server.post("/voice/leave", &owner, json!({})).await;
    server
        .patch(
            &format!("/channels/{stage}/stage"),
            &owner,
            json!({ "topic": "Entre adultes" }),
        )
        .await;
    let rooms = [stage.to_string(), table.to_string()];
    for (name, socket) in ["unsure", "youth"].iter().zip(outside.iter_mut()) {
        let told: Vec<(String, Value)> = heard(socket)
            .await
            .into_iter()
            .filter(|(_, data)| {
                let text = data.to_string();
                rooms.iter().any(|room| text.contains(room.as_str()))
            })
            .collect();
        assert!(told.is_empty(), "{name}: {told:#?}");
    }
    let path = format!("/activities/{session}");
    for account in [&unsure, &youth] {
        let (status, shown) = server.call(Method::GET, &path, account, None).await;
        assert_eq!(status, StatusCode::OK, "{shown}");
        assert!(shown["session"].is_null(), "{shown}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_cut_session_learns_at_its_return_that_its_rooms_are_gone() {
    let server = spawn_server("reprise").await;
    let owner = server.adult("owner_lot6_reprise").await;
    let youth = server.register_as("noe_lot6_reprise", true).await;
    let guild = server.guild(&owner, &[&youth]).await;
    let erased = server.room(&owner, guild, "supprime").await;
    let hidden = server.room(&owner, guild, "masque").await;
    let adult = server.room(&owner, guild, "adulte").await;
    let (mut socket, _) = connect_async(&server.gateway).await.expect("gateway");
    let identify = json!({ "op": 2, "d": { "token": youth.identify } });
    socket
        .send(Message::Text(identify.to_string().into()))
        .await
        .expect("identify");
    let mut session = String::new();
    let mut seq = 0;
    while session.is_empty() {
        let frame = socket.next().await.expect("open").expect("frame");
        if let Message::Text(text) = frame {
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            if frame["t"] == "READY" {
                session = frame["d"]["session_id"].as_str().expect("id").to_string();
                seq = frame["s"].as_u64().expect("sequence");
            }
        }
    }
    drop(socket);

    let (status, _, answer) = server.erase(&format!("/channels/{erased}"), &owner).await;
    assert!(status.is_success(), "{answer}");
    let deny =
        json!({ "type": 0, "allow": Permissions::empty(), "deny": Permissions::VIEW_CHANNEL });
    let path = format!("/channels/{hidden}/permissions/{guild}");
    let (status, answer) = server.call(Method::PUT, &path, &owner, Some(deny)).await;
    assert!(status.is_success(), "{status} {answer}");
    server.mark(&owner, adult, true).await;
    for room in [hidden, adult] {
        let said = json!({ "content": "après son départ" });
        server
            .post(&format!("/channels/{room}/messages"), &owner, said)
            .await;
    }

    let (mut back, _) = connect_async(&server.gateway).await.expect("gateway");
    let resume = json!({
        "op": 6,
        "d": { "token": youth.identify, "session_id": session, "seq": seq },
    });
    back.send(Message::Text(resume.to_string().into()))
        .await
        .expect("resume");
    let frames = heard(&mut back).await;
    assert!(
        frames.iter().any(|(name, _)| name == "RESUMED"),
        "{frames:?}"
    );
    for (room, event, field) in [
        (erased, "CHANNEL_DELETE", "id"),
        (hidden, "CHANNEL_OVERWRITE_UPDATE", "channel_id"),
        (adult, "CHANNEL_DELETE", "id"),
    ] {
        assert!(
            frames
                .iter()
                .any(|(name, data)| name == event && data[field] == json!(room)),
            "{room} stays on the screen: {frames:#?}"
        );
    }
    let rooms = server
        .get(&format!("/guilds/{guild}/channels"), &youth)
        .await;
    for room in [erased, hidden, adult] {
        assert!(!rooms.to_string().contains(&room.to_string()), "{rooms}");
    }
    let text = format!("{frames:?}");
    assert!(!text.contains("après son départ"), "{text}");
    server.cleanup().await;
}

impl TestServer {
    async fn roles(&self, reader: &Account, guild: Snowflake) -> usize {
        let listed = self.get(&format!("/guilds/{guild}/roles"), reader).await;
        listed.as_array().expect("roles").len()
    }

    async fn upload(&self, author: &Account, id: u64, name: &str, about: &str) -> Snowflake {
        let id = Snowflake::from_u64(id);
        let stored_name = format!("fichier-{id}");
        std::fs::write(self.files.join("attachments").join(&stored_name), b"image")
            .expect("a stored file");
        sqlx::query(
            "INSERT INTO attachments (id, uploader_id, filename, stored_name, content_type, size_bytes, description)
             VALUES (?, ?, ?, ?, 'image/png', 5, ?)",
        )
        .bind(id.as_u64() as i64)
        .bind(author.id.as_u64() as i64)
        .bind(name)
        .bind(&stored_name)
        .bind(Some(about).filter(|about| !about.is_empty()))
        .execute(&self.state.db.pool)
        .await
        .expect("a pending file");
        id
    }

    async fn count(&self, sql: &str, id: Snowflake) -> i64 {
        sqlx::query_scalar(sql)
            .bind(id.as_u64() as i64)
            .fetch_one(&self.state.db.pool)
            .await
            .expect(sql)
    }
}

#[tokio::test]
async fn a_large_room_is_gone_at_once_and_its_messages_and_files_follow() {
    let server = spawn_server("large-room").await;
    let owner = server.register("olga_grand_salon").await;
    let member = server.register("marc_grand_salon").await;
    let guild = server.guild(&owner, &[&member]).await;
    let room = server.room(&owner, guild, "archives").await;
    let kept = server.room(&owner, guild, "accueil").await;
    let picture = server.upload(&member, 7_001, "vacances.png", "").await;
    let sent = json!({ "content": "avec une image", "attachment_ids": [picture] });
    server
        .post(&format!("/channels/{room}/messages"), &member, sent)
        .await;
    sqlx::query(
        "WITH RECURSIVE line(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM line WHERE n < 1700)
         INSERT INTO messages (id, channel_id, author_id, content)
         SELECT 900000 + n, ?, ?, 'ancienne archive ' || n FROM line",
    )
    .bind(room.as_u64() as i64)
    .bind(member.id.as_u64() as i64)
    .execute(&server.state.db.pool)
    .await
    .expect("old messages");
    let file = server
        .files
        .join("attachments")
        .join(format!("fichier-{picture}"));
    assert!(file.exists());
    let (status, answer) = server
        .call(Method::DELETE, &format!("/channels/{room}"), &owner, None)
        .await;
    assert!(status.is_success(), "{answer}");
    for path in [
        format!("/channels/{room}/messages"),
        format!("/channels/{room}/messages/900001"),
        format!("/channels/{room}/pins"),
    ] {
        let (status, answer) = server.call(Method::GET, &path, &member, None).await;
        assert!(!status.is_success(), "{path}: {answer}");
        assert!(!answer.to_string().contains("archive"), "{path}: {answer}");
    }
    let said = json!({ "content": "encore là" });
    server
        .post(&format!("/channels/{kept}/messages"), &member, said)
        .await;
    let found = server
        .get(&format!("/guilds/{guild}/search?q=archive"), &member)
        .await;
    assert!(!found.to_string().contains("ancienne"), "{found}");
    for _ in 0..200 {
        let left = server
            .count("SELECT COUNT(*) FROM channels WHERE id = ?", room)
            .await;
        if left == 0 && !file.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    for sql in [
        "SELECT COUNT(*) FROM channels WHERE id = ?",
        "SELECT COUNT(*) FROM messages WHERE channel_id = ?",
    ] {
        assert_eq!(server.count(sql, room).await, 0, "{sql}");
    }
    assert!(!file.exists(), "the file leaves with its message");
    assert_eq!(
        server
            .count("SELECT COUNT(*) FROM messages WHERE channel_id = ?", kept)
            .await,
        1
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_report_of_a_robot_carries_everything_its_message_shows() {
    let server = spawn_server("robot-report").await;
    let owner = server.register("olga_signale").await;
    let member = server.register("marc_signale").await;
    let guild = server.guild(&owner, &[&member]).await;
    let room = server.room(&owner, guild, "robots").await;
    let robot = server.robot(&owner, guild).await;
    let rich = json!({
        "content": "",
        "embeds": [{ "title": "Titre suspect", "description": "Corps suspect" }],
        "components": [{ "components": [{
            "type": "button", "style": "link", "label": "Cliquez ici", "url": "https://piege.example/x",
        }] }],
    });
    let laid = json!({
        "flags": 32_768,
        "components": [
            { "type": "text_display", "content": "Texte de la mise en page" },
            { "type": "container", "spoiler": true, "components": [
                { "type": "text_display", "content": "Texte caché" },
            ] },
        ],
    });
    let plain = json!({ "content": "Bonjour à tous" });
    for (sent, expected, veiled) in [
        (
            rich,
            vec![
                "Titre suspect",
                "Corps suspect",
                "Cliquez ici",
                "https://piege.example/x",
            ],
            false,
        ),
        (laid, vec!["Texte de la mise en page", "Texte caché"], true),
        (plain, vec!["Bonjour à tous"], false),
    ] {
        let message = server
            .post(&format!("/channels/{room}/messages"), &robot, sent)
            .await;
        let body = json!({ "target_message_id": message["id"], "reason": "trompeur" });
        let filed = server
            .post(&format!("/guilds/{guild}/reports"), &member, body)
            .await;
        let read = server
            .get(&format!("/guilds/{guild}/reports?status=open"), &owner)
            .await;
        let report = read
            .as_array()
            .expect("reports")
            .iter()
            .find(|report| report["id"] == filed["id"])
            .expect("the report");
        let text = report["message_content"].as_str().expect("content");
        for part in expected {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert_eq!(report["message_spoiler"] == true, veiled, "{report}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn the_name_and_the_description_of_a_file_are_read_by_the_filters() {
    let server = spawn_server("file-words").await;
    let owner = server.register("olga_filtre").await;
    let member = server.register("marc_filtre").await;
    let guild = server.guild(&owner, &[&member]).await;
    let room = server.room(&owner, guild, "images").await;
    let robot = server.robot(&owner, guild).await;
    for (name, trigger, metadata) in [
        ("Mots", "keyword", json!({ "keywords": ["arnaque"] })),
        ("Liens", "link", json!({ "allow_list": [] })),
    ] {
        let rule = json!({
            "name": name,
            "trigger_type": trigger,
            "trigger_metadata": metadata,
            "actions": [{ "type": "block_message" }],
        });
        server
            .post(&format!("/guilds/{guild}/automod/rules"), &owner, rule)
            .await;
    }
    let mut id = 7_100;
    for author in [&member, &robot] {
        for (name, about, passes) in [
            ("grosse_arnaque.png", "", false),
            ("photo.png", "une arnaque connue", false),
            ("photo.png", "voir https://piege.example/x", false),
            ("www.vacances.png", "la plage", true),
        ] {
            id += 1;
            let file = server.upload(author, id, name, about).await;
            let sent = json!({ "content": "", "attachment_ids": [file] });
            let (status, answer) = server
                .call(
                    Method::POST,
                    &format!("/channels/{room}/messages"),
                    author,
                    Some(sent),
                )
                .await;
            assert_eq!(status.is_success(), passes, "{name} {about}: {answer}");
            if !passes {
                assert_eq!(answer["code"], 40_034, "{answer}");
            }
        }
    }
    let kept = server
        .upload(&owner, 7_190, "grosse_arnaque.png", "une arnaque connue")
        .await;
    let (status, answer) = server
        .call(
            Method::POST,
            &format!("/channels/{room}/messages"),
            &member,
            Some(json!({ "content": "", "attachment_ids": [kept] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert_ne!(
        answer["code"], 40_034,
        "a file of someone else says nothing: {answer}"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_robot_that_changed_since_it_was_shown_is_read_again_and_leaves_no_role() {
    let server = spawn_server("robot-shown").await;
    let owner = server.register("olga_accord").await;
    let guild = server.guild(&owner, &[]).await;
    let created = server
        .post("/applications", &owner, json!({ "name": "Lecteur" }))
        .await;
    let application = id_of(&created["application"]["id"]);
    let install = format!("/applications/{application}/install");
    let seen = server.get(&install, &owner).await;
    assert_eq!(seen["verified"], false);
    let asked = |name: &str, verified: bool| {
        json!({
            "guild_id": guild,
            "permissions": Permissions::VIEW_CHANNEL,
            "shown": { "name": name, "icon_url": seen["icon_url"], "verified": verified },
        })
    };
    let before = server.roles(&owner, guild).await;
    for (name, verified) in [("Banque", false), ("Lecteur", true)] {
        let (status, answer) = server
            .call(Method::POST, &install, &owner, Some(asked(name, verified)))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
        assert_eq!(answer["code"], SETTINGS_CHANGED);
        assert_eq!(server.roles(&owner, guild).await, before);
    }
    let added = server.post(&install, &owner, asked("Lecteur", false)).await;
    assert_eq!(added["installed"], true, "{added}");
    assert_eq!(server.roles(&owner, guild).await, before + 1);
    server.post(&install, &owner, asked("Lecteur", false)).await;
    assert_eq!(server.roles(&owner, guild).await, before + 1);
    server.cleanup().await;
}
