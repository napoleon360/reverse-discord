use crate::common::{connect_async, GatewaySocket};
use crate::e2e_security::capture_logs;
use rcord_db::repos::insights as stored;
use rcord_db::Db;
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, SnowflakeGenerator, UserId};
use rcord_proto::insights::{day_of, UpdateInsightsRequest, DAY_SECS};
use rcord_proto::Permissions;
use rcord_server::config::Config;
use rcord_server::insights;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const PASSWORD: &str = "j65a chiffres sans personne";
const TIMED_OUT: i64 = 40035;
const CHANGED: i64 = 40183;
const UPDATE: &str = "GUILD_INSIGHTS_UPDATE";
const AWKWARD: &str = "=cmd|' /C calc'!A1;\"gras\"\nsuite";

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

struct Place {
    server: TestServer,
    owner: Account,
    guild: Snowflake,
    room: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j65a-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        .expect("clock")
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
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    rcord_server::system::ensure(&state)
        .await
        .expect("system account");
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

fn total(insights: &Value, field: &str) -> i64 {
    insights["days"]
        .as_array()
        .expect("days")
        .iter()
        .filter_map(|day| day[field].as_i64())
        .sum()
}

fn names(insights: &Value) -> Vec<String> {
    insights["channels"]
        .as_array()
        .expect("channels")
        .iter()
        .filter_map(|room| room["name"].as_str().map(str::to_string))
        .collect()
}

fn read_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').expect("byte order mark");
    let mut rows = vec![vec![String::new()]];
    let mut quoted = false;
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        let row = rows.last_mut().expect("row");
        let field = row.last_mut().expect("field");
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ';' if !quoted => row.push(String::new()),
            '\r' if !quoted => {
                assert_eq!(letters.next(), Some('\n'), "a row ends with CRLF");
                rows.push(vec![String::new()]);
            }
            other => field.push(other),
        }
    }
    assert!(!quoted, "every quote is closed");
    assert_eq!(rows.pop(), Some(vec![String::new()]), "the file ends a row");
    rows
}

impl TestServer {
    async fn raw(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, String) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http))
            .bearer_auth(&account.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        (status, response.text().await.expect("api body"))
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, text) = self.raw(method, path, account, body).await;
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

    async fn status(&self, path: &str, account: &Account) -> StatusCode {
        self.raw(Method::GET, path, account, None).await.0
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
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn register(&self, username: &str) -> Account {
        self.register_as(username, false).await
    }

    async fn say(&self, author: &Account, channel: Snowflake, content: &str) -> Snowflake {
        id_of(
            &self
                .post(
                    &format!("/channels/{channel}/messages"),
                    author,
                    json!({ "content": content }),
                )
                .await["id"],
        )
    }

    async fn connect(&self, account: &Account) -> GatewaySocket {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        until(&mut socket, "READY").await;
        socket
    }

    async fn run(&self, sql: &str) {
        sqlx::raw_sql(sql)
            .execute(&self.state.db.pool)
            .await
            .expect(sql);
    }

    async fn number(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&self.state.db.pool)
            .await
            .expect(sql)
    }
}

async fn until(socket: &mut GatewaySocket, event: &str) -> Vec<(String, Value)> {
    let mut heard = Vec::new();
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .unwrap_or_else(|_| panic!("{event} before timeout"))
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            if frame["op"] == OP_DISPATCH {
                let name = frame["t"].as_str().unwrap_or_default().to_string();
                heard.push((name.clone(), frame["d"].clone()));
                if name == event {
                    return heard;
                }
            }
        }
    }
}

impl Place {
    async fn new(label: &str) -> Self {
        let server = spawn_server(label).await;
        let owner = server.register(&format!("owner_{label}")).await;
        let guild = id_of(
            &server
                .post("/guilds", &owner, json!({ "name": "Atelier" }))
                .await["id"],
        );
        let rooms = server
            .get(&format!("/guilds/{guild}/channels"), &owner)
            .await;
        let room = rooms
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .map(|channel| id_of(&channel["id"]))
            .expect("text channel");
        Self {
            server,
            owner,
            guild,
            room,
        }
    }

    fn path(&self) -> String {
        format!("/guilds/{}/insights", self.guild)
    }

    async fn code(&self) -> String {
        self.server
            .post(
                &format!("/guilds/{}/invites", self.guild),
                &self.owner,
                json!({}),
            )
            .await["code"]
            .as_str()
            .expect("invite code")
            .to_string()
    }

    async fn enter(&self, member: &Account, code: &str) {
        self.server
            .post(&format!("/invites/{code}"), member, json!({}))
            .await;
    }

    async fn member(&self, username: &str) -> Account {
        let account = self.server.register(username).await;
        self.enter(&account, &self.code().await).await;
        account
    }

    async fn choose(&self, enabled: bool, keep_days: i64) -> Value {
        let known = self.server.get(&self.path(), &self.owner).await;
        self.server
            .ok(
                Method::PUT,
                &self.path(),
                &self.owner,
                Some(json!({
                    "enabled": enabled,
                    "keep_days": keep_days,
                    "updated_at": known["settings"]["updated_at"],
                })),
            )
            .await
    }

    async fn role(&self, name: &str, permissions: Permissions, member: &Account) -> Snowflake {
        let role = self
            .server
            .post(
                &format!("/guilds/{}/roles", self.guild),
                &self.owner,
                json!({ "name": name, "permissions": permissions }),
            )
            .await;
        let role = id_of(&role["id"]);
        self.server
            .ok(
                Method::PUT,
                &format!("/guilds/{}/members/{}/roles/{role}", self.guild, member.id),
                &self.owner,
                None,
            )
            .await;
        role
    }

    async fn channel(&self, body: Value) -> Snowflake {
        id_of(
            &self
                .server
                .post(
                    &format!("/guilds/{}/channels", self.guild),
                    &self.owner,
                    body,
                )
                .await["id"],
        )
    }

    async fn hide(&self, channel: Snowflake) {
        self.server
            .ok(
                Method::PUT,
                &format!("/channels/{channel}/overwrites/{}", self.guild),
                &self.owner,
                Some(json!({
                    "target_kind": "role",
                    "allow": Permissions::empty(),
                    "deny": Permissions::VIEW_CHANNEL,
                })),
            )
            .await;
    }

    async fn written(&self) {
        insights::flush(&self.server.state, unix_now())
            .await
            .expect("flush");
    }

    async fn seen(&self, account: &Account) -> Value {
        self.server.get(&self.path(), account).await
    }

    async fn sheet(&self, account: &Account) -> Vec<Vec<String>> {
        let path = format!("{}/export.csv", self.path());
        let (status, text) = self.server.raw(Method::GET, &path, account, None).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        read_csv(&text)
    }

    async fn end(self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.server.files).is_ok() || !self.server.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

#[tokio::test]
async fn nothing_is_counted_before_a_manager_asks_and_only_the_team_reads_the_figures() {
    let place = Place::new("acces").await;
    let server = &place.server;
    let auditor = place.member("auditor_j65a").await;
    let manager = place.member("manager_j65a").await;
    let plain = place.member("plain_j65a").await;
    let outsider = server.register("outsider_j65a").await;
    place
        .role("Journal", Permissions::VIEW_AUDIT_LOG, &auditor)
        .await;
    place
        .role("Gestion", Permissions::MANAGE_GUILD, &manager)
        .await;
    let export = format!("{}/export.csv", place.path());
    let notice = format!("{}/notice", place.path());
    for person in [&plain, &auditor, &place.owner] {
        assert_eq!(
            server.get(&notice, person).await,
            json!({ "enabled": false })
        );
    }

    server.say(&place.owner, place.room, "avant").await;
    place.written().await;
    let before = place.seen(&place.owner).await;
    assert_eq!(before["settings"]["enabled"], false);
    assert_eq!(before["settings"]["keep_days"], 180);
    assert_eq!(before["days"], json!([]));
    assert_eq!(before["others"]["messages"], 0);

    for path in [place.path(), export.clone()] {
        assert_eq!(server.status(&path, &auditor).await, StatusCode::OK);
        assert_eq!(server.status(&path, &manager).await, StatusCode::OK);
        assert_eq!(server.status(&path, &plain).await, StatusCode::FORBIDDEN);
        assert_eq!(server.status(&path, &outsider).await, StatusCode::NOT_FOUND);
    }
    assert_eq!(place.seen(&auditor).await["manages"], false);
    assert_eq!(place.seen(&manager).await["manages"], true);

    let ask = |keep_days: i64, updated_at: i64| {
        Some(json!({ "enabled": true, "keep_days": keep_days, "updated_at": updated_at }))
    };
    for reader in [&auditor, &plain] {
        let (status, _) = server
            .call(Method::PUT, &place.path(), reader, ask(90, 0))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let mut told = server.connect(&auditor).await;
    let mut untold = server.connect(&plain).await;
    let started = server
        .ok(Method::PUT, &place.path(), &manager, ask(90, 0))
        .await;
    assert_eq!(
        (&started["enabled"], &started["keep_days"]),
        (&json!(true), &json!(90))
    );
    let (_, event) = until(&mut told, UPDATE).await.pop().expect("event");
    assert_eq!(event, json!({ "guild_id": place.guild }));
    assert_eq!(
        server.get(&notice, &plain).await,
        json!({ "enabled": true, "keep_days": 90 }),
        "every member may know that the server counts, and nothing more"
    );
    assert_eq!(
        server.status(&notice, &outsider).await,
        StatusCode::NOT_FOUND
    );
    server.say(&place.owner, place.room, "après").await;
    let heard = until(&mut untold, "MESSAGE_CREATE").await;
    assert!(heard.iter().all(|(name, _)| name != UPDATE), "{heard:?}");

    let (status, late) = server
        .call(Method::PUT, &place.path(), &place.owner, ask(30, 0))
        .await;
    assert_eq!(
        (status, &late["code"]),
        (StatusCode::FORBIDDEN, &json!(CHANGED))
    );
    let version = started["updated_at"].as_i64().expect("version");
    let (status, _) = server
        .call(Method::PUT, &place.path(), &place.owner, ask(7, version))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    for wrong in ["?range=1d", "?offsets=9999", "?offsets=a"] {
        let path = format!("{}{wrong}", place.path());
        assert_eq!(
            server.status(&path, &manager).await,
            StatusCode::BAD_REQUEST,
            "{wrong}"
        );
    }
    let audit = format!(
        "/guilds/{}/audit-logs?action_type=insights_update",
        place.guild
    );
    let log = server.get(&audit, &place.owner).await.to_string();
    assert!(
        log.contains("insights_update") && log.contains("keep_days"),
        "{log}"
    );

    server
        .ok(
            Method::PATCH,
            &format!("/guilds/{}/members/{}/timeout", place.guild, manager.id),
            &place.owner,
            Some(json!({ "duration_secs": 3_600 })),
        )
        .await;
    for path in [place.path(), export] {
        let (status, answer) = server.call(Method::GET, &path, &manager, None).await;
        assert_eq!(
            (status, &answer["code"]),
            (StatusCode::FORBIDDEN, &json!(TIMED_OUT))
        );
    }
    let (_, answer) = server
        .call(Method::PUT, &place.path(), &manager, ask(30, version))
        .await;
    assert_eq!(answer["code"], TIMED_OUT);
    assert_eq!(server.get(&notice, &manager).await["enabled"], true);
    place.choose(false, 90).await;
    assert_eq!(
        server.get(&notice, &plain).await,
        json!({ "enabled": false })
    );
    place.end().await;
}

#[tokio::test]
async fn a_choice_the_memory_missed_is_heard_at_the_next_reading() {
    let place = Place::new("relecture").await;
    let server = &place.server;
    let pool = &server.state.db.pool;
    let guild = GuildId::from_u64(place.guild.as_u64());
    let now = unix_now();
    let choose = |enabled: bool, updated_at: i64| async move {
        let wanted = UpdateInsightsRequest {
            enabled,
            keep_days: 180,
            updated_at,
        };
        stored::save(pool, guild, &wanted, now)
            .await
            .expect("save")
            .expect("the version just read")
            .after
            .updated_at
    };
    let started = choose(true, 0).await;
    insights::tick(&server.state, now).await;
    server.say(&place.owner, place.room, "un").await;
    place.written().await;
    assert_eq!(total(&place.seen(&place.owner).await, "messages"), 1);

    let stopped = choose(false, started).await;
    choose(true, stopped).await;
    server.say(&place.owner, place.room, "deux").await;
    place.written().await;
    assert_eq!(
        total(&place.seen(&place.owner).await, "messages"),
        0,
        "what was heard for the count before the stop never enters the next one"
    );
    insights::tick(&server.state, now + insights::FLUSH_EVERY_SECS + DAY_SECS).await;
    server.say(&place.owner, place.room, "trois").await;
    place.written().await;
    assert_eq!(total(&place.seen(&place.owner).await, "messages"), 1);
    place.end().await;
}

#[tokio::test]
async fn messages_are_counted_by_room_and_hour_and_never_by_person() {
    let place = Place::new("messages").await;
    let server = &place.server;
    let mut people = Vec::new();
    for name in ["ana", "ben", "cleo", "dan"] {
        people.push(place.member(&format!("{name}_j65a")).await);
    }
    place.choose(true, 180).await;
    let (logs, guard) = capture_logs().await;
    let mut first = None;
    for author in &people {
        first = Some(server.say(author, place.room, "bonjour").await);
    }
    assert_eq!(
        total(&place.seen(&place.owner).await, "messages"),
        0,
        "not live"
    );
    place.written().await;
    let few = place.seen(&place.owner).await;
    assert_eq!(total(&few, "messages"), 4);
    assert!(few["days"]
        .as_array()
        .expect("days")
        .iter()
        .all(|day| day["active_authors"].is_null()));
    assert!(few["hours"]
        .as_array()
        .expect("hours")
        .iter()
        .all(|cell| cell == 0));

    let starter = first.expect("starter");
    let thread = server
        .post(
            &format!("/channels/{}/messages/{starter}/threads", place.room),
            &people[0],
            json!({ "name": "Fil" }),
        )
        .await;
    server
        .post(
            &format!("/threads/{}/messages", id_of(&thread["id"])),
            &place.owner,
            json!({ "content": "dans le fil" }),
        )
        .await;
    let hook = server
        .post(
            &format!("/guilds/{}/webhooks", place.guild),
            &place.owner,
            json!({ "name": "Annonces", "channel_id": place.room }),
        )
        .await;
    let url = hook["url"].as_str().expect("webhook url");
    let posted = server
        .client
        .post(format!("{}{url}", server.http))
        .json(&json!({ "content": "automatique" }))
        .send()
        .await
        .expect("webhook");
    assert!(posted.status().is_success());
    let dm = server
        .post(
            "/dms",
            &people[0],
            json!({ "recipient_ids": [people[1].id] }),
        )
        .await;
    server
        .call(
            Method::POST,
            &format!("/dms/{}/messages", id_of(&dm["id"])),
            &people[0],
            Some(json!({ "content": "en privé" })),
        )
        .await;
    insights::tick(&server.state, unix_now()).await;
    place.written().await;
    drop(guard);
    let said = logs.text();
    assert!(
        !said.contains("rcord_server::insights"),
        "the counters write no log"
    );

    let shown = place.seen(&place.owner).await;
    assert_eq!(
        total(&shown, "messages"),
        5,
        "a thread counts, a webhook and a private message do not"
    );
    assert_eq!(shown["channels"][0]["messages"], 5);
    assert_eq!(shown["others"]["messages"], 0);
    let day_authors = total(&shown, "active_authors");
    if shown["days"].as_array().expect("days").len() == 1 {
        assert_eq!(day_authors, 5);
        let cells: i64 = shown["hours"]
            .as_array()
            .expect("hours")
            .iter()
            .filter_map(Value::as_i64)
            .sum();
        assert!(
            cells == 5 || cells == 0,
            "rounded down to a multiple of five"
        );
    }
    let mut restarted = server.state.clone();
    restarted.insights = std::sync::Arc::default();
    insights::recall(&restarted).await.expect("recall");
    restarted.insights.message(
        GuildId::from_u64(place.guild.as_u64()),
        ChannelId::from_u64(place.room.as_u64()),
        UserId::from_u64(people[0].id.as_u64()),
        unix_now(),
    );
    insights::flush(&restarted, unix_now())
        .await
        .expect("flush after a restart");
    let after = place.seen(&place.owner).await;
    assert_eq!(total(&after, "messages"), 6, "a restart keeps counting");
    assert!(total(&after, "active_authors") >= day_authors);
    let text = shown.to_string();
    for person in people.iter().chain([&place.owner]) {
        assert!(!text.contains(&person.id.to_string()));
    }

    let template = server
        .get(&format!("/guilds/{}/template", place.guild), &place.owner)
        .await
        .to_string();
    assert!(!template.contains("insights") && !template.contains("arrivals"));

    place.choose(false, 180).await;
    server.say(&place.owner, place.room, "après l’arrêt").await;
    place.written().await;
    assert_eq!(place.seen(&place.owner).await["days"], json!([]));
    assert_eq!(
        server
            .number("SELECT COUNT(*) FROM guild_channel_daily_stats")
            .await,
        0
    );
    place.end().await;
}

#[tokio::test]
async fn the_week_grid_follows_the_clock_of_the_reader() {
    let place = Place::new("horloge").await;
    let server = &place.server;
    place.choose(true, 180).await;
    let day = day_of(unix_now()) - 1;
    server
        .run(&format!(
            "INSERT INTO guild_hourly_activity (guild_id, day, hour, messages) VALUES ({}, {day}, 23, 12)",
            place.guild
        ))
        .await;
    let weekday = usize::try_from((day + 3).rem_euclid(7)).expect("weekday");
    for (offset, shift) in [
        ("0", 0),
        ("60", 1),
        ("330", 6),
        ("345", 6),
        ("-210", 24 * 7 - 3),
        ("-300", 24 * 7 - 5),
    ] {
        let shown = server
            .get(
                &format!("{}?range=7d&offsets={offset}", place.path()),
                &place.owner,
            )
            .await;
        let hours = shown["hours"].as_array().expect("hours");
        assert_eq!(hours.len(), 168);
        let lit: Vec<usize> = (0..168).filter(|cell| hours[*cell] != 0).collect();
        assert_eq!(lit, [(weekday * 24 + 23 + shift) % 168], "{offset}");
        assert_eq!(hours[lit[0]], 10);
    }
    place.end().await;
}

#[tokio::test]
async fn a_room_out_of_sight_is_never_named_nor_told_apart() {
    let place = Place::new("cache").await;
    let server = &place.server;
    let auditor = place.member("lea_j65a").await;
    let role = place
        .role("Journal", Permissions::VIEW_AUDIT_LOG, &auditor)
        .await;
    place.choose(true, 180).await;
    server.say(&place.owner, place.room, "visible").await;
    place.written().await;
    let (without, silent, secret) = loop {
        let read_on = day_of(unix_now());
        let without = place.seen(&auditor).await;
        let secret = place
            .channel(json!({ "name": "projet-licorne", "kind": "text" }))
            .await;
        place.hide(secret).await;
        let silent = place.seen(&auditor).await;
        if day_of(unix_now()) == read_on {
            break (without, silent, secret);
        }
    };
    let same = |mut answer: Value| {
        answer["counted_at"] = Value::Null;
        answer
    };
    assert_eq!(
        same(silent),
        same(without),
        "a silent hidden room changes nothing"
    );
    server.say(&place.owner, secret, "un").await;
    server.say(&place.owner, secret, "deux").await;
    place.written().await;
    let hidden = place.seen(&auditor).await;
    assert_eq!(
        (total(&hidden, "messages"), &hidden["others"]["messages"]),
        (3, &json!(2))
    );
    assert!(!hidden.to_string().contains("licorne"));
    assert!(!hidden.to_string().contains(&secret.to_string()));
    let sheet = place.sheet(&auditor).await;
    assert!(sheet.iter().flatten().all(|cell| !cell.contains("licorne")));
    assert!(sheet
        .iter()
        .any(|row| row[0] == "Autres salons" && row[6] == "2"));
    assert!(names(&place.seen(&place.owner).await).contains(&"projet-licorne".to_string()));

    server
        .ok(
            Method::DELETE,
            &format!("/channels/{secret}"),
            &place.owner,
            None,
        )
        .await;
    let gone = place.seen(&place.owner).await;
    assert_eq!(
        (names(&gone).len(), &gone["others"]["messages"]),
        (1, &json!(2))
    );
    assert_eq!(
        gone["others"],
        place.seen(&auditor).await["others"],
        "a deleted room and a hidden room read the same"
    );
    place.hide(place.room).await;
    let blind = place.seen(&auditor).await;
    assert_eq!(
        (names(&blind).len(), &blind["others"]["messages"]),
        (0, &json!(3))
    );
    server
        .ok(
            Method::DELETE,
            &format!(
                "/guilds/{}/members/{}/roles/{role}",
                place.guild, auditor.id
            ),
            &place.owner,
            None,
        )
        .await;
    assert_eq!(
        server.status(&place.path(), &auditor).await,
        StatusCode::FORBIDDEN
    );
    place.end().await;
}

#[tokio::test]
async fn an_adult_room_joins_the_others_for_a_protected_or_unconfirmed_reader() {
    let place = Place::new("adulte").await;
    let server = &place.server;
    let young = server.register_as("young_j65a", true).await;
    place.enter(&young, &place.code().await).await;
    let adult = place.member("adult_j65a").await;
    for reader in [&young, &adult] {
        place
            .role("Journal", Permissions::VIEW_AUDIT_LOG, reader)
            .await;
    }
    place.choose(true, 180).await;
    server
        .ok(
            Method::PATCH,
            "/users/@me/safety",
            &place.owner,
            Some(json!({ "age_confirmed": true })),
        )
        .await;
    let room = place
        .channel(json!({ "name": "apres-minuit", "kind": "text" }))
        .await;
    server.say(&place.owner, room, "entre adultes").await;
    server
        .run(&format!("UPDATE channels SET nsfw = 1 WHERE id = {room}"))
        .await;
    place.written().await;
    for reader in [&young, &adult] {
        let shown = place.seen(reader).await;
        assert!(!shown.to_string().contains("apres-minuit"));
        assert_eq!(shown["others"]["messages"], 1);
    }
    server
        .ok(
            Method::PATCH,
            "/users/@me/safety",
            &adult,
            Some(json!({ "age_confirmed": true })),
        )
        .await;
    assert_eq!(names(&place.seen(&adult).await), ["apres-minuit"]);
    place.end().await;
}

#[tokio::test]
async fn arrivals_are_credited_to_their_code_which_only_managers_read() {
    let place = Place::new("codes").await;
    let server = &place.server;
    let auditor = place.member("lou_j65a").await;
    place
        .role("Journal", Permissions::VIEW_AUDIT_LOG, &auditor)
        .await;
    place.choose(true, 180).await;
    server
        .ok(
            Method::PUT,
            &format!("/guilds/{}/vanity", place.guild),
            &place.owner,
            Some(json!({ "slug": "atelier-j65a" })),
        )
        .await;
    let code = place.code().await;
    let mut people = Vec::new();
    for name in ["eva", "fox", "gus", "hal", "ivy"] {
        let person = server.register(&format!("{name}_j65a")).await;
        place.enter(&person, &code).await;
        people.push(person);
    }
    let visitor = server.register("jo_j65a").await;
    place.enter(&visitor, "Atelier-J65A").await;
    server
        .ok(
            Method::PUT,
            &format!("/guilds/{}/admission", place.guild),
            &place.owner,
            Some(json!({ "applications": true, "questions": [] })),
        )
        .await;
    let candidate = server.register("kim_j65a").await;
    let asked = server
        .post(
            &format!("/invites/{code}/application"),
            &candidate,
            json!({ "answers": [] }),
        )
        .await;
    let shown = place.seen(&place.owner).await;
    assert_eq!(
        total(&shown, "arrivals"),
        6,
        "an application is not an arrival"
    );
    assert_eq!(shown["invites"][0]["arrivals"], 5);
    server
        .ok(
            Method::POST,
            &format!(
                "/guilds/{}/member-applications/{}/approve",
                place.guild,
                id_of(&asked["id"])
            ),
            &place.owner,
            None,
        )
        .await;
    server
        .ok(
            Method::DELETE,
            &format!("/guilds/{}/members/me", place.guild),
            &people[0],
            None,
        )
        .await;
    let shown = place.seen(&place.owner).await;
    assert_eq!(
        (total(&shown, "arrivals"), total(&shown, "departures")),
        (7, 1)
    );
    assert_eq!(
        shown["invites"],
        json!([
            { "vanity": false, "code": code, "arrivals": 6, "kept_week_percent": null },
            { "vanity": true, "code": "atelier-j65a", "arrivals": null, "kept_week_percent": null },
        ])
    );
    let blind = place.seen(&auditor).await;
    assert_eq!(blind["invites"][0]["arrivals"], 6);
    for text in [
        blind.to_string(),
        format!("{:?}", place.sheet(&auditor).await),
    ] {
        assert!(
            !text.contains(&code) && !text.contains("atelier-j65a"),
            "{text}"
        );
    }
    let sheet = place.sheet(&auditor).await;
    let listed: Vec<(&str, &str)> = sheet
        .iter()
        .filter(|row| row[0] == "Invitation")
        .map(|row| (row[2].as_str(), row[4].as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ("Invitation 1", "6"),
            ("Adresse personnalisée", "moins de 5")
        ]
    );

    let mine = server.get("/users/@me/export", &people[1]).await;
    assert_eq!(mine["invite_waits"][0]["code"], json!(code));
    assert_eq!(
        server
            .number("SELECT COUNT(*) FROM guild_invite_waits")
            .await,
        6
    );
    let arrived = server
        .number("SELECT MAX(day) FROM guild_invite_waits")
        .await;
    insights::tick(&server.state, (arrived + 8) * DAY_SECS + 1).await;
    assert_eq!(
        server
            .number("SELECT COUNT(*) FROM guild_invite_waits")
            .await,
        0
    );
    let first = server
        .number("SELECT MIN(day) FROM guild_invite_stats")
        .await;
    if first == arrived {
        let kept = server
            .number("SELECT kept_d7 FROM guild_invite_stats WHERE vanity = 0")
            .await;
        assert_eq!(kept, 5);
    }
    place.end().await;
}

#[tokio::test]
async fn a_file_read_back_gives_the_same_names_and_starts_no_formula() {
    let place = Place::new("fichier").await;
    let server = &place.server;
    place.choose(true, 180).await;
    server.say(&place.owner, place.room, "un").await;
    place.written().await;
    sqlx::query("UPDATE channels SET name = ? WHERE id = ?")
        .bind(AWKWARD)
        .bind(i64::try_from(place.room.as_u64()).expect("id"))
        .execute(&server.state.db.pool)
        .await
        .expect("rename");
    let rows = place.sheet(&place.owner).await;
    assert!(rows.iter().all(|row| row.len() == 12), "{rows:?}");
    assert_eq!(rows[0][0], "Type");
    let room = rows.iter().find(|row| row[0] == "Salon").expect("room");
    assert_eq!(room[2], format!("'{AWKWARD}"));
    assert_eq!(room[6], "1");
    let day = rows.iter().rfind(|row| row[0] == "Jour").expect("day");
    assert_eq!((day[3].as_str(), day[7].as_str()), ("1", "moins de 5"));
    assert_eq!(rows.iter().filter(|row| row[0] == "Heure").count(), 168);
    for start in ['=', '+', '-', '@', '\t', '\r'] {
        assert!(rows.iter().flatten().all(|cell| !cell.starts_with(start)));
    }
    place.end().await;
}

#[tokio::test]
async fn time_in_a_voice_room_is_counted_with_a_given_clock() {
    let place = Place::new("vocal").await;
    let server = &place.server;
    let guest = place.member("max_j65a").await;
    place.choose(true, 180).await;
    let lobby = place
        .channel(json!({ "name": "Salon des voix", "kind": "voice" }))
        .await;
    let start = (day_of(unix_now()) - 1) * DAY_SECS + 3_600;
    insights::tick(&server.state, start).await;
    for person in [&place.owner, &guest] {
        server
            .post(
                "/voice/join",
                person,
                json!({ "guild_id": place.guild, "channel_id": lobby }),
            )
            .await;
    }
    insights::tick(&server.state, start + 15).await;
    for step in 2..=22 {
        insights::tick(&server.state, start + step * 15).await;
    }
    let shown = place.seen(&place.owner).await;
    let minutes = total(&shown, "voice_minutes");
    assert!((9..=11).contains(&minutes), "{minutes}");
    assert_eq!(shown["channels"][0]["name"], "Salon des voix");
    assert_eq!(
        total(&shown, "voice_users"),
        0,
        "two people stay under the threshold"
    );
    insights::wind_down(&server.state, start + 23 * 15).await;
    let after = total(&place.seen(&place.owner).await, "voice_minutes");
    assert!(after >= minutes);
    place.end().await;
}

#[tokio::test]
async fn a_room_named_after_its_owner_joins_the_others_and_people_are_given_by_fives() {
    let place = Place::new("prenom").await;
    let server = &place.server;
    let guest = place.member("lea_j65a").await;
    place.choose(true, 180).await;
    let generator = place
        .channel(json!({ "name": "Ouvrir un vocal", "kind": "voice" }))
        .await;
    server
        .ok(
            Method::PATCH,
            &format!("/channels/{generator}"),
            &place.owner,
            Some(json!({ "is_temp_voice_generator": true })),
        )
        .await;
    let start = (day_of(unix_now()) - 1) * DAY_SECS + 3_600;
    insights::tick(&server.state, start).await;
    let joined = server
        .post(
            "/voice/join",
            &guest,
            json!({ "guild_id": place.guild, "channel_id": generator }),
        )
        .await;
    assert_ne!(id_of(&joined["channel_id"]), generator);
    for step in 1..=21 {
        insights::tick(&server.state, start + step * 15).await;
    }
    server
        .run(&format!(
            "UPDATE guild_daily_stats SET active_authors = 8, voice_users = 14 WHERE day = {}",
            day_of(start)
        ))
        .await;
    let rooms = server
        .get(&format!("/guilds/{}/channels", place.guild), &place.owner)
        .await
        .to_string();
    assert!(rooms.contains("lea_j65a"), "the room is open and seen");

    let shown = place.seen(&place.owner).await;
    assert!(!shown.to_string().contains("lea_j65a"), "{shown}");
    assert!(shown["others"]["voice_minutes"].as_i64() >= Some(4));
    assert_eq!(
        (
            total(&shown, "active_authors"),
            total(&shown, "voice_users")
        ),
        (5, 10),
        "people are given by fives"
    );
    let rows = place.sheet(&place.owner).await;
    assert!(!rows.iter().flatten().any(|cell| cell.contains("lea_j65a")));
    assert!(rows
        .iter()
        .any(|row| row[0] == "Jour" && row[7] == "5 ou plus" && row[9] == "10 ou plus"));
    place.end().await;
}
