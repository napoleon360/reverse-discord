use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::application::Intents;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::sharding::{shard_index, Shard};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
type Closed = (u16, String);

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const EVERY_INTENT: u64 = Intents::all().bits();
const OP_HEARTBEAT: u64 = 1;
const OP_IDENTIFY: u64 = 2;
const OP_PRESENCE: u64 = 3;
const OP_VOICE: u64 = 4;
const OP_RESUME: u64 = 6;
const OP_INVALID_SESSION: u64 = 9;
const OP_HELLO: u64 = 10;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const CONNECT: u64 = 1 << 3;
const SPEAK: u64 = 1 << 4;
const PASSWORD: &str = "j67b correct horse battery";
const TOTP_KEY: &str = "j67b sharding administrator totp sealing key 0123456789abcdef";
const TOO_MANY_SESSIONS: u16 = 4014;
const BACKOFF: u16 = 4013;
const SESSION_LATE: u16 = 4010;
const SHARD_REFUSED: u16 = 4015;
const SHARD_REPLACED: u16 = 4016;
const SHARD_CONFLICT: u16 = 4017;
const TRY_AGAIN_LATER: u16 = 1013;
const OFFLINE: i64 = 40041;
const WRONG_SHARD: i64 = 40203;
const LAYOUT: u64 = 32_768;

struct TestServer {
    http: String,
    ws: String,
    client: Client,
    state: AppState,
}

#[derive(Clone)]
struct Account {
    token: String,
    authorization: String,
    id: Snowflake,
}

#[derive(Clone)]
struct Bot {
    account: Account,
    application_id: Snowflake,
}

#[derive(Clone, Copy, Debug)]
struct Home {
    guild: Snowflake,
    room: Snowflake,
    voice: Snowflake,
}

impl Home {
    fn shard(&self, count: u32) -> u32 {
        shard_index(self.guild, count)
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("an identifier")
}

async fn spawn_server(max_ws_connections: usize) -> TestServer {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j67b-unused");
    let config = Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections,
        voice_token_secret: SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    };
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    let worker = crate::common::next_worker();
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    state.bots.set_start_interval(Duration::ZERO);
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
        ws: format!("ws://{addr}/gateway"),
        client: Client::new(),
        state,
    }
}

impl TestServer {
    async fn send(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.raw(method, path, Some(&account.authorization), body)
            .await
    }

    async fn admin(&self, username: &str) -> Account {
        let account = self.register(username).await;
        rcord_db::repos::instance::set_admin_by_username(&self.state.db.pool, username, true)
            .await
            .expect("promotion")
            .expect("a known account");
        let api = format!("{}/api/v1", self.http);
        crate::common::arm_admin(&self.client, &api, &account.token, PASSWORD).await;
        account
    }

    async fn raw(
        &self,
        method: Method,
        path: &str,
        authorization: Option<&str>,
        body: Value,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http));
        if let Some(authorization) = authorization {
            request = request.header("Authorization", authorization);
        }
        if !body.is_null() {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn made(&self, method: Method, path: &str, account: &Account, body: Value) -> Value {
        let (status, value) = self.send(method.clone(), path, account, body).await;
        assert!(status.is_success(), "{method} {path}: {status} {value}");
        value
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .raw(
                Method::POST,
                "/auth/register",
                None,
                json!({ "username": username, "password": PASSWORD }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            token,
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn application(&self, dev: &Account, name: &str) -> Bot {
        let created = self
            .made(
                Method::POST,
                "/applications",
                dev,
                json!({ "name": name, "description": "Robot en plusieurs parts" }),
            )
            .await;
        let application_id = id_of(&created["application"]["id"]);
        self.made(
            Method::PUT,
            &format!("/applications/{application_id}/intents"),
            dev,
            json!({ "intents": EVERY_INTENT }),
        )
        .await;
        let token = format!("Bot {}", created["token"].as_str().expect("bot token"));
        Bot {
            account: Account {
                authorization: token.clone(),
                token,
                id: id_of(&created["application"]["bot"]["id"]),
            },
            application_id,
        }
    }

    async fn found(&self, owner: &Account, name: &str) -> Home {
        let guild = self
            .made(Method::POST, "/guilds", owner, json!({ "name": name }))
            .await;
        let guild = id_of(&guild["id"]);
        let rooms = self
            .made(
                Method::GET,
                &format!("/guilds/{guild}/channels"),
                owner,
                Value::Null,
            )
            .await;
        let room = |kind: &str| {
            rooms
                .as_array()
                .expect("channels")
                .iter()
                .find(|channel| channel["kind"] == kind)
                .map(|channel| id_of(&channel["id"]))
                .expect("a channel of that kind")
        };
        Home {
            guild,
            room: room("text"),
            voice: room("voice"),
        }
    }

    async fn install(&self, owner: &Account, bot: &Bot, home: &Home) {
        self.made(
            Method::POST,
            &format!("/applications/{}/install", bot.application_id),
            owner,
            json!({ "guild_id": home.guild,
                    "permissions": VIEW_CHANNEL | SEND_MESSAGES | CONNECT | SPEAK }),
        )
        .await;
    }

    async fn homes(&self, owner: &Account, bot: &Bot, count: u32) -> Vec<Home> {
        let mut homes: Vec<Option<Home>> = vec![None; count as usize];
        while homes.iter().any(Option::is_none) {
            let home = self.found(owner, "Maison").await;
            let slot = &mut homes[home.shard(count) as usize];
            if slot.is_none() {
                self.install(owner, bot, &home).await;
                *slot = Some(home);
            }
        }
        homes.into_iter().flatten().collect()
    }

    async fn invite(&self, owner: &Account, home: &Home, guest: &Account) {
        let invite = self
            .made(
                Method::POST,
                &format!("/guilds/{}/invites", home.guild),
                owner,
                json!({}),
            )
            .await;
        let code = invite["code"].as_str().expect("invite code");
        self.made(Method::POST, &format!("/invites/{code}"), guest, json!({}))
            .await;
    }

    async fn says(&self, account: &Account, home: &Home, content: &str) -> Snowflake {
        let posted = self
            .made(
                Method::POST,
                &format!("/channels/{}/messages", home.room),
                account,
                json!({ "content": content }),
            )
            .await;
        id_of(&posted["id"])
    }

    fn emits(&self, home: &Home, content: &str) {
        let event = rcord_server::gateway::dispatcher::GatewayEvent::channel(
            home.guild,
            home.room,
            "MESSAGE_CREATE",
            json!({ "guild_id": home.guild, "channel_id": home.room, "content": content }),
        );
        let _ = self.state.events.send(event);
    }

    async fn start_limit(&self, bot: &Bot) -> Value {
        self.made(Method::GET, "/gateway/bot", &bot.account, Value::Null)
            .await["session_start_limit"]
            .clone()
    }

    async fn knock(&self, op: u64, data: Value) -> Result<Link, Closed> {
        let (socket, _) = connect_async(&self.ws).await.expect("gateway upgrade");
        let mut link = Link {
            socket,
            seen: Vec::new(),
            ready: Value::Null,
            seq: 0,
        };
        assert_eq!(link.frame().await?["op"], OP_HELLO);
        link.send(op, data).await;
        Ok(link)
    }

    async fn identify(&self, data: Value) -> Result<Link, Closed> {
        let mut link = self.knock(OP_IDENTIFY, data).await?;
        loop {
            let frame = link.frame().await?;
            if frame["op"] == OP_INVALID_SESSION {
                return Err((0, "invalid session".into()));
            }
            if frame["t"] == "READY" {
                link.ready = frame["d"].clone();
                return Ok(link);
            }
        }
    }

    async fn shard(&self, bot: &Bot, id: u32, count: u32) -> Link {
        self.identify(json!({ "token": bot.account.token, "shard": [id, count] }))
            .await
            .expect("a shard")
    }

    async fn refused(&self, data: Value) -> Closed {
        match self.identify(data).await {
            Ok(link) => panic!("accepted: {}", link.ready["shard"]),
            Err(closed) => closed,
        }
    }

    async fn person(&self, account: &Account) -> Link {
        self.identify(json!({ "token": account.token }))
            .await
            .expect("a person")
    }

    async fn resume(&self, bot: &Bot, session: &str, seq: u64) -> Result<Link, Closed> {
        let data = json!({ "token": bot.account.token, "session_id": session, "seq": seq });
        let mut link = self.knock(OP_RESUME, data).await?;
        link.seq = seq;
        Ok(link)
    }

    async fn run(&self, person: &Account, room: Snowflake, command: &Value) -> (StatusCode, Value) {
        self.send(
            Method::POST,
            "/interactions",
            person,
            json!({ "type": "command", "channel_id": room, "command_id": command["id"], "options": [] }),
        )
        .await
    }

    async fn callback(&self, received: &Value, body: Value) {
        let path = format!(
            "/interactions/{}/{}/callback",
            received["id"].as_str().expect("interaction id"),
            received["token"].as_str().expect("interaction token")
        );
        let (status, answered) = self.raw(Method::POST, &path, None, body).await;
        assert!(status.is_success(), "{status} {answered}");
    }

    async fn gone(&self, bot: &Bot, shard: Shard) {
        until(|| !self.state.bots.holds_shard(bot.account.id, shard)).await;
    }
}

async fn until(reached: impl Fn() -> bool) {
    tokio::time::timeout(FRAME_TIMEOUT, async {
        while !reached() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the expected state before the timeout");
}

struct Link {
    socket: Socket,
    seen: Vec<Value>,
    ready: Value,
    seq: u64,
}

impl Link {
    async fn send(&mut self, op: u64, data: Value) {
        let frame = json!({ "op": op, "d": data });
        self.socket
            .send(Message::Text(frame.to_string().into()))
            .await
            .expect("gateway send");
    }

    async fn frame(&mut self) -> Result<Value, Closed> {
        loop {
            let message = tokio::time::timeout(FRAME_TIMEOUT, self.socket.next())
                .await
                .expect("gateway activity before the timeout");
            match message {
                Some(Ok(Message::Text(text))) => {
                    let frame: Value = serde_json::from_str(&text).expect("gateway json");
                    if let Some(seq) = frame["s"].as_u64() {
                        assert!(seq > self.seq || frame["t"] == "READY", "{frame}");
                        self.seq = seq;
                    }
                    self.seen.push(frame.clone());
                    return Ok(frame);
                }
                Some(Ok(Message::Close(Some(frame)))) => {
                    return Err((frame.code.into(), frame.reason.to_string()));
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => return Err((0, "lost".into())),
            }
        }
    }

    async fn event(&mut self, name: &str, check: impl Fn(&Value) -> bool) -> Value {
        loop {
            let frame = self.frame().await.expect("gateway still open");
            if frame["t"] == name && check(&frame["d"]) {
                return frame["d"].clone();
            }
        }
    }

    async fn told(&mut self, name: &str, check: impl Fn(&Value) -> bool) -> Value {
        let known = self
            .seen
            .iter()
            .find(|frame| frame["t"] == name && check(&frame["d"]));
        match known {
            Some(frame) => frame["d"].clone(),
            None => self.event(name, check).await,
        }
    }

    async fn message(&mut self, content: &str) -> Value {
        self.event("MESSAGE_CREATE", |data| data["content"] == content)
            .await
    }

    async fn closing(&mut self) -> Closed {
        loop {
            if let Err(closed) = self.frame().await {
                return closed;
            }
        }
    }

    async fn rejected(&mut self) {
        loop {
            match self.frame().await {
                Ok(frame) if frame["op"] == OP_INVALID_SESSION => return,
                Ok(_) => {}
                Err(closed) => panic!("closed without a word: {closed:?}"),
            }
        }
    }

    async fn leave(mut self) {
        let _ = self.socket.close(None).await;
        while self.frame().await.is_ok() {}
    }

    fn session(&self) -> String {
        self.ready["session_id"]
            .as_str()
            .expect("a session")
            .to_string()
    }

    fn contents(&self, prefix: &str) -> Vec<String> {
        self.seen
            .iter()
            .filter(|frame| frame["t"] == "MESSAGE_CREATE")
            .filter_map(|frame| frame["d"]["content"].as_str())
            .filter(|content| content.starts_with(prefix))
            .map(str::to_string)
            .collect()
    }

    fn times(&self, name: &str) -> usize {
        self.seen.iter().filter(|frame| frame["t"] == name).count()
    }
}

fn guilds_in(ready: &Value) -> Vec<Snowflake> {
    ready["guilds"]
        .as_array()
        .expect("guilds")
        .iter()
        .map(|guild| id_of(&guild["id"]))
        .collect()
}

fn numbered(prefix: &str, count: usize) -> Vec<String> {
    (0..count).map(|index| format!("{prefix}{index}")).collect()
}

#[tokio::test]
async fn a_robot_asks_for_its_gateway_and_a_person_cannot() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_adresse").await;
    let bot = server.application(&alice, "Adresse").await;
    server.homes(&alice, &bot, 1).await;
    let response = server
        .client
        .get(format!("{}/api/v1/gateway/bot", server.http))
        .header("Authorization", &bot.account.authorization)
        .send()
        .await
        .expect("gateway bot");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let advice: Value = response.json().await.expect("json");
    assert_eq!(
        advice,
        json!({ "url": "/gateway", "shards": 1, "session_start_limit":
                { "total": 1_000, "remaining": 1_000, "reset_after": 0, "max_concurrency": 2 } })
    );
    let (status, _) = server
        .send(Method::GET, "/gateway/bot", &alice, Value::Null)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .raw(Method::GET, "/gateway/bot", Some("Bot faux"), Value::Null)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let mut whole = server
        .identify(json!({ "token": bot.account.token }))
        .await
        .expect("a single connection");
    assert_eq!(server.start_limit(&bot).await["remaining"], 1_000);
    whole.socket.close(None).await.expect("close");
    until(|| server.state.bots.open_sessions(bot.application_id) == 0).await;

    let shard = server.shard(&bot, 0, 1).await;
    let limit = server.start_limit(&bot).await;
    assert_eq!(limit["remaining"], 999);
    let reset = limit["reset_after"].as_u64().expect("reset_after");
    assert!((86_000_000..=86_400_000).contains(&reset), "{reset}");
    let (session, seq) = (shard.session(), shard.seq);
    shard.leave().await;
    server.gone(&bot, Shard { id: 0, count: 1 }).await;
    let mut back = server.resume(&bot, &session, seq).await.expect("resumed");
    back.event("RESUMED", |_| true).await;
    let refused = json!({ "token": bot.account.token, "shard": [1, 1] });
    assert_eq!(server.refused(refused).await.0, SHARD_REFUSED);
    assert_eq!(server.start_limit(&bot).await["remaining"], 999);
}

#[tokio::test]
async fn a_shard_that_breaks_a_rule_is_refused_with_a_clear_sentence() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_refus").await;
    let bot = server.application(&alice, "Refus").await;
    let robot = &bot.account.token;
    for (sent, expected) in [
        (json!({ "token": robot, "shard": [2, 2] }), "lower than"),
        (
            json!({ "token": robot, "shard": [0, 65] }),
            "between 1 and 64",
        ),
        (
            json!({ "token": robot, "shard": [0, 0] }),
            "between 1 and 64",
        ),
        (
            json!({ "token": robot, "shard": "0,2" }),
            "two whole numbers",
        ),
        (
            json!({ "token": robot, "shard": [0, 1, 2] }),
            "two whole numbers",
        ),
        (
            json!({ "token": robot, "shard": [-1, 2] }),
            "two whole numbers",
        ),
        (
            json!({ "token": robot, "shard": [0, 2], "compress": true }),
            "compress",
        ),
        (
            json!({ "token": robot, "shard": [0, 2], "large_threshold": 50 }),
            "large_threshold",
        ),
        (
            json!({ "token": robot, "shard": [0, 2], "presence": { "status": "idle" } }),
            "presence",
        ),
        (
            json!({ "token": alice.token, "shard": [0, 1] }),
            "only a bot",
        ),
    ] {
        let (code, reason) = server.refused(sent.clone()).await;
        assert_eq!(code, SHARD_REFUSED, "{reason}");
        assert!(reason.contains(expected), "{reason}");
    }
    assert_eq!(server.start_limit(&bot).await["remaining"], 1_000);
    let (code, _) = server
        .refused(json!({ "token": "Bot faux", "shard": [9, 2] }))
        .await;
    assert_eq!(code, 0, "a wrong token is told before anything else");
    let plain = server
        .identify(json!({ "token": robot, "shard": null, "compress": true }))
        .await
        .expect("a single connection");
    assert!(plain.ready.get("shard").is_none());
}

#[tokio::test]
async fn every_server_event_is_received_once_by_the_shard_of_its_server() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_parts").await;
    let bot = server.application(&alice, "Parts").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let mut whole = server.application(&alice, "Entier").await;
    for home in &homes {
        server.install(&alice, &whole, home).await;
    }
    let mut single = server
        .identify(json!({ "token": whole.account.token }))
        .await
        .expect("a single connection");
    assert!(single.ready.get("shard").is_none());
    assert_eq!(guilds_in(&single.ready).len(), 2);
    whole.account.token.clear();
    let mut shards = [
        server.shard(&bot, 0, 2).await,
        server.shard(&bot, 1, 2).await,
    ];
    for (id, shard) in shards.iter().enumerate() {
        assert_eq!(shard.ready["shard"], json!([id, 2]));
        assert_eq!(guilds_in(&shard.ready), [homes[id].guild]);
        assert_eq!(shard.ready["application"]["sessions"], id + 1);
        for channel in shard.ready["channels"].as_array().expect("channels") {
            assert_eq!(id_of(&channel["guild_id"]), homes[id].guild);
        }
    }
    let laid = json!({ "flags": LAYOUT, "components": [{ "type": "text_display", "content": "Mise en page" }] });
    for home in &homes {
        server
            .made(
                Method::POST,
                &format!("/channels/{}/messages", home.room),
                &bot.account,
                laid.clone(),
            )
            .await;
    }
    for index in 0..6 {
        for home in &homes {
            let content = format!("s{}-{index}", home.shard(2));
            server.says(&alice, home, &content).await;
        }
    }
    for (id, shard) in shards.iter_mut().enumerate() {
        server.says(&alice, &homes[id], "fin").await;
        shard.message("fin").await;
        assert_eq!(shard.contents("s"), numbered(&format!("s{id}-"), 6));
        let layouts: Vec<&Value> = shard
            .seen
            .iter()
            .filter(|frame| frame["d"]["flags"] == LAYOUT)
            .collect();
        assert_eq!(layouts.len(), 1);
        assert_eq!(id_of(&layouts[0]["d"]["guild_id"]), homes[id].guild);
        assert!(shard.contents("fin").len() == 1);
    }
    single.message("fin").await;
    single.message("fin").await;
    assert_eq!(single.contents("s").len(), 12);
}

#[tokio::test]
async fn two_shards_with_other_intents_do_not_mix() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_intents").await;
    let bot = server.application(&alice, "Intents").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let quiet = (Intents::GUILDS | Intents::GUILD_MEMBERS).bits();
    let veiled = (Intents::GUILDS | Intents::GUILD_MESSAGES | Intents::GUILD_MEMBERS).bits();
    let open = |id: u32, intents: u64| json!({ "token": bot.account.token, "shard": [id, 2], "intents": intents });
    let mut first = server.identify(open(0, quiet)).await.expect("shard 0");
    let mut second = server.identify(open(1, veiled)).await.expect("shard 1");
    assert_eq!(first.ready["application"]["intents"], quiet);
    assert_eq!(second.ready["application"]["intents"], veiled);
    let guest = server.register("guest_intents").await;
    for home in &homes {
        server.says(&alice, home, "secret").await;
        server.invite(&alice, home, &guest).await;
    }
    first.event("GUILD_MEMBER_ADD", |_| true).await;
    second.event("GUILD_MEMBER_ADD", |_| true).await;
    assert_eq!(first.times("MESSAGE_CREATE"), 0);
    assert!(second
        .seen
        .iter()
        .any(|frame| frame["t"] == "MESSAGE_CREATE" && frame["d"]["content"] == ""));
    server
        .made(
            Method::PUT,
            &format!("/applications/{}/intents", bot.application_id),
            &alice,
            json!({ "intents": quiet }),
        )
        .await;
    let last = server.register("last_intents").await;
    server.says(&alice, &homes[1], "plus rien").await;
    server.invite(&alice, &homes[1], &last).await;
    let already = second.times("MESSAGE_CREATE");
    second
        .event("GUILD_MEMBER_ADD", |data| {
            data.to_string().contains(&last.id.to_string())
        })
        .await;
    assert_eq!(second.times("MESSAGE_CREATE"), already);
}

#[tokio::test]
async fn a_shard_taken_over_during_a_flood_loses_nothing_and_doubles_nothing() {
    const FLOOD: usize = 600;
    const TAKEOVERS: usize = 6;
    let server = spawn_server(16).await;
    let alice = server.register("alice_relais").await;
    let bot = server.application(&alice, "Relais").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let mut other = server.shard(&bot, 0, 2).await;
    let mut links = vec![server.shard(&bot, 1, 2).await];
    let bus = server.state.events.clone();
    let home = homes[1];
    let (started, mut underway) = tokio::sync::mpsc::channel::<()>(TAKEOVERS);
    let flood = tokio::spawn(async move {
        for index in 0..FLOOD {
            if index % (FLOOD / TAKEOVERS) == 0 {
                let _ = started.try_send(());
            }
            let event = rcord_server::gateway::dispatcher::GatewayEvent::channel(
                home.guild,
                home.room,
                "MESSAGE_CREATE",
                json!({ "guild_id": home.guild, "channel_id": home.room, "content": format!("flot{index}") }),
            );
            let _ = bus.send(event);
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    });
    let mut readers = Vec::new();
    for _ in 0..TAKEOVERS {
        underway.recv().await.expect("the flood goes on");
        let next = server.shard(&bot, 1, 2).await;
        let mut old = links.pop().expect("the previous connection");
        readers.push(tokio::spawn(async move {
            let closed = old.closing().await;
            (closed, old.contents("flot"))
        }));
        links.push(next);
    }
    flood.await.expect("the flood ends");
    server.emits(&home, "digue");
    server.emits(&homes[0], "digue");
    let mut last = links.pop().expect("the last connection");
    last.message("digue").await;
    let mut received = Vec::new();
    for reader in readers {
        let ((code, reason), contents) = reader.await.expect("an old connection");
        assert_eq!(code, SHARD_REPLACED, "{reason}");
        received.extend(contents);
    }
    received.extend(last.contents("flot"));
    assert_eq!(received, numbered("flot", FLOOD));
    other.message("digue").await;
    assert!(other.contents("flot").is_empty());
}

#[tokio::test]
async fn a_replaced_session_cannot_come_back() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_doublon").await;
    let bot = server.application(&alice, "Doublon").await;
    let homes = server.homes(&alice, &bot, 1).await;
    let mut old = server.shard(&bot, 0, 1).await;
    let mut new = server.shard(&bot, 0, 1).await;
    let (code, reason) = old.closing().await;
    assert_eq!(code, SHARD_REPLACED, "{reason}");
    assert!(reason.contains("do not reconnect"), "{reason}");
    let mut back = server
        .resume(&bot, &old.session(), old.seq)
        .await
        .expect("an answer");
    let (code, reason) = back.closing().await;
    assert_eq!(code, SHARD_REPLACED, "{reason}");
    server.says(&alice, &homes[0], "encore").await;
    new.message("encore").await;
    assert_eq!(new.contents("encore").len(), 1);
}

#[tokio::test]
async fn of_two_copies_the_one_that_comes_back_does_not_chase_the_one_that_runs() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_copies").await;
    let bot = server.application(&alice, "Copies").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let first = server.shard(&bot, 1, 2).await;
    let (lost, seq) = (first.session(), first.seq);
    first.leave().await;
    server.gone(&bot, Shard { id: 1, count: 2 }).await;
    let mut second = server.shard(&bot, 1, 2).await;
    for _ in 0..3 {
        let mut back = server.resume(&bot, &lost, seq).await.expect("an answer");
        assert_eq!(back.closing().await.0, SHARD_REPLACED);
    }
    server.says(&alice, &homes[1], "une seule copie").await;
    second.message("une seule copie").await;
    let (running, last) = (second.session(), second.seq);
    second.leave().await;
    server.gone(&bot, Shard { id: 1, count: 2 }).await;
    let mut alone = server.resume(&bot, &lost, seq).await.expect("an answer");
    alone.rejected().await;
    alone.seq = 0;
    alone
        .send(
            OP_IDENTIFY,
            json!({ "token": bot.account.token, "shard": [1, 2] }),
        )
        .await;
    alone.event("READY", |_| true).await;
    let mut late = server
        .resume(&bot, &running, last)
        .await
        .expect("an answer");
    assert_eq!(late.closing().await.0, SHARD_REPLACED);
    server.says(&alice, &homes[1], "la derniere").await;
    alone.message("la derniere").await;
}

#[tokio::test]
async fn a_connection_resumed_before_the_old_one_falls_keeps_presence_and_voice() {
    for shard in [None, Some([0, 1])] {
        let server = spawn_server(16).await;
        let alice = server.register("alice_relais_seul").await;
        let bot = server.application(&alice, "Relais seul").await;
        let homes = server.homes(&alice, &bot, 1).await;
        let mut watcher = server.person(&alice).await;
        let mut identify = json!({ "token": bot.account.token });
        if let Some(shard) = shard {
            identify["shard"] = json!(shard);
        }
        let mut link = server.identify(identify).await.expect("a robot");
        let session = link.session();
        link.send(
            OP_VOICE,
            json!({ "guild_id": homes[0].guild, "channel_id": homes[0].voice }),
        )
        .await;
        link.event("VOICE_SERVER_UPDATE", |_| true).await;
        for _ in 0..10 {
            let mut next = server
                .resume(&bot, &session, link.seq)
                .await
                .expect("resumed");
            next.event("RESUMED", |_| true).await;
            link.closing().await;
            until(|| {
                server.state.bots.open_sessions(bot.application_id)
                    + server.state.bots.open_shards(bot.application_id)
                    == 1
            })
            .await;
            link = next;
        }
        let kept = server.state.voice.get_in(bot.account.id, homes[0].guild);
        assert!(kept.is_some(), "{shard:?}: the place in voice was lost");
        server.says(&alice, &homes[0], "calme").await;
        watcher.message("calme").await;
        let told: Vec<&Value> = watcher
            .seen
            .iter()
            .filter(|frame| frame["t"] == "PRESENCE_UPDATE")
            .map(|frame| &frame["d"])
            .filter(|data| data["user_id"] == json!(bot.account.id))
            .map(|data| &data["status"])
            .collect();
        assert_eq!(told, ["online"], "{shard:?}");
    }
}

#[derive(Clone, Copy)]
enum Newcomer {
    Robot,
    Person,
}

#[tokio::test]
async fn a_robot_alone_misses_nothing_while_its_first_state_is_read() {
    nothing_is_missed_while_the_first_state_is_read(Newcomer::Robot).await;
}

#[tokio::test]
async fn a_person_misses_nothing_while_the_first_state_is_read() {
    nothing_is_missed_while_the_first_state_is_read(Newcomer::Person).await;
}

async fn nothing_is_missed_while_the_first_state_is_read(newcomer: Newcomer) {
    const ROUNDS: usize = 12;
    let server = Arc::new(spawn_server(16).await);
    let alice = server.register("alice_premier").await;
    let bot = server.application(&alice, "Premier etat").await;
    let mut homes = Vec::new();
    for _ in 0..10 {
        let home = server.found(&alice, "Maison").await;
        server.install(&alice, &bot, &home).await;
        homes.push(home);
    }
    let model = rcord_db::repos::channels::get(&server.state.db.pool, homes[0].room)
        .await
        .expect("a readable room")
        .expect("a room");
    let made = Arc::new(tokio::sync::Mutex::new(BTreeSet::new()));
    let over = Arc::new(AtomicBool::new(false));
    let building = {
        let (server, made, over) = (Arc::clone(&server), Arc::clone(&made), Arc::clone(&over));
        tokio::spawn(async move {
            while !over.load(Ordering::Acquire) {
                let mut made = made.lock().await;
                let id = server.state.next_id().await;
                let room = rcord_proto::rest::Channel {
                    id,
                    name: format!("piece-{}", made.len()),
                    ..model.clone()
                };
                rcord_db::repos::channels::insert(&server.state.db.pool, &room)
                    .await
                    .expect("a new room");
                let event = rcord_server::gateway::dispatcher::GatewayEvent::channel(
                    room.guild_id,
                    room.id,
                    "CHANNEL_CREATE",
                    json!(room),
                );
                let _ = server.state.events.send(event);
                made.insert(id);
                drop(made);
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
    };
    for round in 0..ROUNDS {
        server.state.bots.forget(bot.application_id);
        let mut link = match newcomer {
            Newcomer::Robot => server
                .identify(json!({ "token": bot.account.token }))
                .await
                .expect("a robot alone"),
            Newcomer::Person => server.person(&alice).await,
        };
        let known = {
            let made = made.lock().await;
            server.emits(&homes[0], &format!("repere{round}"));
            made.clone()
        };
        link.message(&format!("repere{round}")).await;
        let mut listed: BTreeSet<Snowflake> = link.ready["channels"]
            .as_array()
            .expect("channels")
            .iter()
            .map(|room| id_of(&room["id"]))
            .collect();
        let told: Vec<Snowflake> = link
            .seen
            .iter()
            .filter(|frame| frame["t"] == "CHANNEL_CREATE")
            .map(|frame| id_of(&frame["d"]["id"]))
            .collect();
        let once: BTreeSet<Snowflake> = told.iter().copied().collect();
        assert_eq!(once.len(), told.len(), "a room was told twice");
        listed.extend(once);
        let missing = known.difference(&listed).count();
        assert_eq!(missing, 0, "round {round}: {missing} of {}", known.len());
        link.leave().await;
        until(|| server.state.bots.open_sessions(bot.application_id) == 0).await;
    }
    over.store(true, Ordering::Release);
    building.await.expect("the rooms");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Noted {
    Message(Snowflake, u64),
    Joined(Snowflake),
    Left(Snowflake),
    Told,
}

#[derive(Clone, Copy)]
enum Accident {
    Cut,
    Overlap,
    Twin,
    Stall,
    Late,
}

struct Follower {
    server: Arc<TestServer>,
    bot: Bot,
    shard: [u32; 2],
    ticks: Arc<AtomicU64>,
    link: Link,
    session: String,
    noted: Vec<Noted>,
    ended: BTreeSet<Snowflake>,
    late: usize,
}

impl Follower {
    async fn start(
        server: &Arc<TestServer>,
        bot: &Bot,
        shard: [u32; 2],
        ticks: &Arc<AtomicU64>,
    ) -> Self {
        let link = server.shard(bot, shard[0], shard[1]).await;
        Self {
            server: Arc::clone(server),
            bot: bot.clone(),
            shard,
            ticks: Arc::clone(ticks),
            session: link.session(),
            link,
            noted: Vec::new(),
            ended: BTreeSet::new(),
            late: 0,
        }
    }

    fn note(&mut self, frame: &Value) {
        let data = &frame["d"];
        match frame["t"].as_str() {
            Some("READY") => {
                self.session = data["session_id"].as_str().expect("a session").into();
                self.noted.push(Noted::Told);
            }
            Some("GUILD_CREATE") => self.noted.push(Noted::Joined(id_of(&data["guild"]["id"]))),
            Some("GUILD_DELETE") => self.noted.push(Noted::Left(id_of(&data["id"]))),
            Some("MESSAGE_CREATE") => {
                let guild = id_of(&data["guild_id"]);
                match data["n"].as_u64() {
                    Some(n) => self.noted.push(Noted::Message(guild, n)),
                    None => {
                        self.ended.insert(guild);
                    }
                }
            }
            _ => {}
        }
    }

    async fn step(&mut self) {
        match self.link.frame().await {
            Ok(frame) => self.note(&frame),
            Err((code, reason)) => {
                assert_ne!(code, SHARD_REPLACED, "{reason}");
                self.late += usize::from(code == SESSION_LATE);
                self.back().await;
            }
        }
    }

    async fn back(&mut self) {
        let identify = json!({ "token": self.bot.account.token, "shard": self.shard });
        let mut link = self
            .server
            .resume(&self.bot, &self.session, self.link.seq)
            .await
            .expect("an answer");
        loop {
            let Ok(frame) = link.frame().await else {
                let (session, seq) = (self.session.clone(), link.seq);
                link = self
                    .server
                    .resume(&self.bot, &session, seq)
                    .await
                    .expect("an answer");
                continue;
            };
            if frame["op"] == OP_INVALID_SESSION {
                link.seq = 0;
                link.send(OP_IDENTIFY, identify.clone()).await;
                continue;
            }
            self.note(&frame);
            if frame["t"] == "RESUMED" || (frame["t"] == "READY" && frame["s"] == 1) {
                break;
            }
        }
        self.link = link;
    }

    async fn after(&self, ticks: u64) {
        let wanted = self.ticks.load(Ordering::Acquire) + ticks;
        until(|| self.ticks.load(Ordering::Acquire) >= wanted).await;
    }

    async fn read_for(&mut self, ticks: u64) {
        let wanted = self.ticks.load(Ordering::Acquire) + ticks;
        while self.ticks.load(Ordering::Acquire) < wanted {
            self.step().await;
        }
    }

    async fn level_with(&mut self, guild: Snowflake) {
        while self.late == 0 {
            self.step().await;
        }
        let wanted = self.ticks.load(Ordering::Acquire);
        while !matches!(self.noted.last(), Some(Noted::Message(from, n)) if *from == guild && *n >= wanted)
        {
            self.step().await;
        }
    }

    async fn suffer(&mut self, accident: Accident) {
        match accident {
            Accident::Cut => {
                let _ = self.link.socket.close(None).await;
                self.after(20).await;
                self.back().await;
            }
            Accident::Overlap => {
                let (socket, _) = connect_async(&self.server.ws).await.expect("a spare");
                let seq = self.link.seq;
                let spare = Link {
                    socket,
                    seen: Vec::new(),
                    ready: Value::Null,
                    seq,
                };
                let old = std::mem::replace(&mut self.link, spare);
                self.back().await;
                drop(old);
            }
            Accident::Twin => {
                let next = self.server.shard(&self.bot, self.shard[0], self.shard[1]);
                let next = next.await;
                loop {
                    match self.link.frame().await {
                        Ok(frame) => self.note(&frame),
                        Err((code, reason)) => {
                            assert_eq!(code, SHARD_REPLACED, "{reason}");
                            break;
                        }
                    }
                }
                self.session = next.session();
                self.link = next;
            }
            Accident::Stall => self.after(400).await,
            Accident::Late => {
                let _ = self.link.socket.close(None).await;
                self.after(300).await;
                self.back().await;
            }
        }
    }

    fn numbers(&self, guild: Snowflake) -> Vec<Option<u64>> {
        self.noted
            .iter()
            .filter_map(|noted| match noted {
                Noted::Message(from, n) if *from == guild => Some(Some(*n)),
                Noted::Told => Some(None),
                _ => None,
            })
            .collect()
    }
}

fn holes(numbers: &[Option<u64>]) -> Vec<(u64, u64)> {
    let (mut last, mut told, mut holes) = (None, false, Vec::new());
    for number in numbers {
        let Some(number) = *number else {
            told = true;
            continue;
        };
        if let Some(last) = last {
            assert!(number > last, "{number} came after {last}");
            if number != last + 1 && !told {
                holes.push((last, number));
            }
        }
        (last, told) = (Some(number), false);
    }
    holes
}

#[tokio::test]
async fn a_long_flood_is_counted_once_and_in_order_through_every_accident() {
    use Accident::{Cut, Late, Overlap, Stall, Twin};
    let server = Arc::new(spawn_server(16).await);
    let alice = server.register("alice_deluge").await;
    let bot = server.application(&alice, "Deluge").await;
    let homes = server.homes(&alice, &bot, 3).await;
    let guest = loop {
        let home = server.found(&alice, "Invitee").await;
        if home.shard(3) == 1 {
            break home;
        }
    };
    let ticks = Arc::new(AtomicU64::new(0));
    let over = Arc::new(AtomicBool::new(false));
    let burst = Arc::new(AtomicBool::new(false));
    let scripts = [
        vec![Cut, Overlap, Cut, Overlap, Overlap, Cut],
        vec![Twin, Cut, Twin, Overlap, Twin, Twin],
        vec![Stall, Cut, Late, Twin, Stall, Late],
    ];
    let mut followers = Vec::new();
    for id in 0..3 {
        followers.push(Follower::start(&server, &bot, [id, 3], &ticks).await);
    }
    let flood = {
        let bus = server.state.events.clone();
        let (ticks, over, burst) = (Arc::clone(&ticks), Arc::clone(&over), Arc::clone(&burst));
        let every = [homes[0], homes[1], homes[2], guest];
        let pad = "x".repeat(6_000);
        tokio::spawn(async move {
            let say = |home: &Home, n: u64| {
                let event = rcord_server::gateway::dispatcher::GatewayEvent::channel(
                    home.guild,
                    home.room,
                    "MESSAGE_CREATE",
                    json!({ "guild_id": home.guild, "channel_id": home.room, "content": "",
                            "n": n, "pad": pad }),
                );
                let _ = bus.send(event);
            };
            let mut n = 0;
            while !over.load(Ordering::Acquire) {
                let times = if burst.swap(false, Ordering::AcqRel) {
                    2_000
                } else {
                    4
                };
                for _ in 0..times {
                    for home in &every {
                        say(home, n);
                    }
                    n += 1;
                }
                ticks.store(n, Ordering::Release);
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
            n
        })
    };
    let mut running = Vec::new();
    let busy = Arc::new(AtomicU64::new(3));
    for (mut follower, script) in followers.into_iter().zip(scripts) {
        let busy = Arc::clone(&busy);
        running.push(tokio::spawn(async move {
            follower.read_for(20).await;
            for accident in script {
                follower.suffer(accident).await;
                follower.read_for(40).await;
            }
            busy.fetch_sub(1, Ordering::AcqRel);
            while busy.load(Ordering::Acquire) > 0 {
                follower.step().await;
            }
            follower
        }));
    }
    server.install(&alice, &bot, &guest).await;
    let mut followers = Vec::new();
    for follower in running {
        followers.push(follower.await.expect("a shard that goes on"));
    }
    for id in [0, 1] {
        let quiet = followers[id].numbers(homes[id].guild);
        assert!(
            quiet.iter().all(Option::is_some),
            "shard {id} started again"
        );
        assert_eq!(quiet.first(), Some(&Some(0)), "shard {id}");
        assert_eq!(holes(&quiet), []);
    }
    server
        .made(
            Method::DELETE,
            &format!("/guilds/{}/members/{}", guest.guild, bot.account.id),
            &alice,
            Value::Null,
        )
        .await;
    while !followers[1].noted.contains(&Noted::Left(guest.guild)) {
        followers[1].step().await;
    }
    burst.store(true, Ordering::Release);
    let settled = followers
        .iter_mut()
        .zip(&homes)
        .map(|(follower, home)| follower.level_with(home.guild));
    futures_util::future::join_all(settled).await;
    over.store(true, Ordering::Release);
    let total = flood.await.expect("the flood ends");
    for home in &homes {
        server.emits(home, "fin");
    }
    for (id, follower) in followers.iter_mut().enumerate() {
        while !follower.ended.contains(&homes[id].guild) {
            follower.step().await;
        }
        let numbers = follower.numbers(homes[id].guild);
        assert_eq!(holes(&numbers), [], "shard {id}");
        assert_eq!(numbers.last(), Some(&Some(total - 1)), "shard {id}");
        assert!(follower.late > 0, "shard {id} never fell behind");
        for (other, home) in homes.iter().enumerate().filter(|(other, _)| *other != id) {
            let strays = follower.numbers(home.guild);
            assert!(strays.iter().all(Option::is_none), "{other} reached {id}");
        }
        let visits = follower.noted.iter().filter(|noted| {
            matches!(noted, Noted::Joined(guild) | Noted::Left(guild) if *guild == guest.guild)
        });
        let expected: &[Noted] = if id == 1 {
            &[Noted::Joined(guest.guild), Noted::Left(guest.guild)]
        } else {
            &[]
        };
        assert!(visits.eq(expected), "shard {id}");
    }
    let guest_numbers = followers[1].numbers(guest.guild);
    assert!(guest_numbers.iter().flatten().count() > 0);
    assert_eq!(holes(&guest_numbers), []);
}

#[tokio::test]
async fn a_missing_shard_gets_what_it_missed_once_and_in_order() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_reprise").await;
    let bot = server.application(&alice, "Reprise").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let mut stays = server.shard(&bot, 0, 2).await;
    let mut leaves = server.shard(&bot, 1, 2).await;
    server.says(&alice, &homes[1], "avant").await;
    leaves.message("avant").await;
    let (session, seq) = (leaves.session(), leaves.seq);
    leaves.leave().await;
    server.gone(&bot, Shard { id: 1, count: 2 }).await;
    for index in 0..5 {
        server
            .says(&alice, &homes[1], &format!("absent{index}"))
            .await;
        server
            .says(&alice, &homes[0], &format!("present{index}"))
            .await;
    }
    stays.message("present4").await;
    assert_eq!(stays.contents("present"), numbered("present", 5));
    assert!(stays.contents("absent").is_empty());
    let mut back = server.resume(&bot, &session, seq).await.expect("resumed");
    back.event("RESUMED", |_| true).await;
    server.says(&alice, &homes[1], "apres").await;
    back.message("apres").await;
    assert_eq!(back.contents("absent"), numbered("absent", 5));
    assert!(back.contents("avant").is_empty());
    assert!(back.contents("present").is_empty());
    assert_eq!(back.times("READY"), 0);

    let mut twin = server
        .resume(&bot, &session, back.seq)
        .await
        .expect("resumed");
    twin.event("RESUMED", |_| true).await;
    assert_eq!(back.closing().await.0, SHARD_REPLACED);
    server.says(&alice, &homes[1], "jumeau").await;
    twin.message("jumeau").await;
    assert!(back.contents("jumeau").is_empty());
}

#[tokio::test]
async fn a_resume_that_comes_too_late_is_told_and_the_shard_starts_again() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_tard").await;
    let bot = server.application(&alice, "Tard").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let mut stays = server.shard(&bot, 0, 2).await;
    let leaves = server.shard(&bot, 1, 2).await;
    let (session, seq) = (leaves.session(), leaves.seq);
    leaves.leave().await;
    server.gone(&bot, Shard { id: 1, count: 2 }).await;
    for index in 0..300 {
        server.emits(&homes[1], &format!("trop{index}"));
    }
    let pumped = server.shard(&bot, 0, 2).await;
    stays.closing().await;
    drop(stays);
    let mut late = server.resume(&bot, &session, seq).await.expect("an answer");
    late.rejected().await;
    let shard = json!({ "token": bot.account.token, "shard": [1, 2] });
    late.send(OP_IDENTIFY, shard).await;
    late.seq = 0;
    let ready = late.event("READY", |_| true).await;
    assert_eq!(ready["shard"], json!([1, 2]));
    assert_eq!(guilds_in(&ready), [homes[1].guild]);
    server.says(&alice, &homes[1], "de retour").await;
    late.message("de retour").await;
    assert!(late.contents("trop").is_empty());
    let mut unknown = server.resume(&bot, "inconnue", 1).await.expect("an answer");
    unknown.rejected().await;
    drop(pumped);
}

#[tokio::test]
async fn another_number_of_shards_waits_until_the_old_connections_are_gone() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_nombre").await;
    let bot = server.application(&alice, "Nombre").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let single = json!({ "token": bot.account.token });
    let mut whole = server.identify(single.clone()).await.expect("a single");
    let part = |id: u32, count: u32| json!({ "token": bot.account.token, "shard": [id, count] });
    let (code, reason) = server.refused(part(0, 2)).await;
    assert_eq!(code, SHARD_CONFLICT);
    assert!(reason.contains("retry_after=5"), "{reason}");
    let (whole_session, whole_seq) = (whole.session(), whole.seq);
    whole.socket.close(None).await.expect("close");
    until(|| server.state.bots.open_sessions(bot.application_id) == 0).await;
    let mut old = [
        server.shard(&bot, 0, 2).await,
        server.shard(&bot, 1, 2).await,
    ];
    let mut back = server
        .resume(&bot, &whole_session, whole_seq)
        .await
        .expect("an answer");
    back.rejected().await;
    let (code, reason) = server.refused(single.clone()).await;
    assert_eq!(code, TOO_MANY_SESSIONS, "{reason}");
    assert!(reason.contains("shard"), "{reason}");
    let (code, reason) = server.refused(part(0, 3)).await;
    assert_eq!(code, SHARD_CONFLICT);
    assert!(
        reason.contains("2 connection(s) with num_shards=2"),
        "{reason}"
    );
    for (id, shard) in old.iter_mut().enumerate() {
        server.says(&alice, &homes[id], "toujours la").await;
        shard.message("toujours la").await;
    }
    let sessions: Vec<(String, u64)> = old.iter().map(|link| (link.session(), link.seq)).collect();
    for shard in old {
        shard.leave().await;
    }
    for id in 0..2 {
        server.gone(&bot, Shard { id, count: 2 }).await;
    }
    let mut first = server.shard(&bot, 0, 1).await;
    assert_eq!(guilds_in(&first.ready).len(), 2);
    for (session, seq) in sessions {
        let mut stale = server.resume(&bot, &session, seq).await.expect("an answer");
        stale.rejected().await;
    }
    for home in &homes {
        server.says(&alice, home, "tout ici").await;
        first.message("tout ici").await;
    }
    first.leave().await;
    server.gone(&bot, Shard { id: 0, count: 1 }).await;
    let mut whole = server.identify(single).await.expect("a single");
    server.says(&alice, &homes[0], "simple").await;
    whole.message("simple").await;
}

#[tokio::test]
async fn servers_joined_left_and_deleted_reach_their_shard_only() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_vie").await;
    let bot = server.application(&alice, "Vie").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let mut shards = [
        server.shard(&bot, 0, 2).await,
        server.shard(&bot, 1, 2).await,
    ];
    let mut fresh: Vec<Home> = Vec::new();
    while fresh.len() < 3 {
        let home = server.found(&alice, "Nouveau").await;
        server.install(&alice, &bot, &home).await;
        fresh.push(home);
    }
    for home in &fresh {
        let shard = &mut shards[home.shard(2) as usize];
        let told = shard
            .told("GUILD_CREATE", |data| {
                id_of(&data["guild"]["id"]) == home.guild
            })
            .await;
        assert!(!told["channels"].as_array().expect("channels").is_empty());
        server
            .says(&alice, home, &format!("neuf {}", home.guild))
            .await;
        shard.message(&format!("neuf {}", home.guild)).await;
    }
    let (left, deleted) = (fresh[0], fresh[1]);
    server
        .made(
            Method::DELETE,
            &format!("/guilds/{}/members/{}", left.guild, bot.account.id),
            &alice,
            Value::Null,
        )
        .await;
    server
        .made(
            Method::DELETE,
            &format!("/guilds/{}", deleted.guild),
            &alice,
            Value::Null,
        )
        .await;
    for home in [left, deleted] {
        shards[home.shard(2) as usize]
            .told("GUILD_DELETE", |data| id_of(&data["id"]) == home.guild)
            .await;
    }
    server.emits(&left, "interdit");
    for (id, shard) in shards.iter_mut().enumerate() {
        server.says(&alice, &homes[id], "bilan").await;
        shard.message("bilan").await;
        assert!(shard.contents("interdit").is_empty());
        let expected = fresh
            .iter()
            .filter(|home| home.shard(2) as usize == id)
            .count();
        assert_eq!(shard.times("GUILD_CREATE"), expected);
        for frame in &shard.seen {
            let data = &frame["d"];
            let named = data["guild_id"].as_str().or(data["guild"]["id"].as_str());
            if let Some(guild) = named.and_then(Snowflake::parse_decimal) {
                assert_eq!(shard_index(guild, 2) as usize, id, "{frame}");
            }
        }
    }
    let again = server.shard(&bot, left.shard(2), 2).await;
    assert!(!guilds_in(&again.ready).contains(&left.guild));
}

#[tokio::test]
async fn direct_messages_and_personal_commands_belong_to_the_first_shard() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_prive").await;
    let bob = server.register("bob_prive").await;
    let bot = server.application(&alice, "Prive").await;
    let homes = server.homes(&alice, &bot, 2).await;
    server.invite(&alice, &homes[1], &bob).await;
    let elsewhere = loop {
        let home = server.found(&bob, "Ailleurs").await;
        if home.shard(2) == 1 {
            break home;
        }
    };
    server
        .made(
            Method::PATCH,
            &format!("/applications/{}", bot.application_id),
            &alice,
            json!({ "integration_types": ["guild_install", "user_install"] }),
        )
        .await;
    let commands = server
        .made(
            Method::PUT,
            &format!("/applications/{}/commands", bot.application_id),
            &bot.account,
            json!([{ "name": "note", "description": "Note", "contexts": ["guild", "private_channel"] }]),
        )
        .await;
    let preview = server
        .made(
            Method::GET,
            &format!("/applications/{}/install", bot.application_id),
            &bob,
            Value::Null,
        )
        .await;
    server
        .made(
            Method::POST,
            "/users/@me/applications",
            &bob,
            json!({ "application_id": bot.application_id, "account_id": bob.id,
                    "shown": { "name": preview["name"], "icon_url": preview["icon_url"], "verified": false } }),
        )
        .await;
    let direct = server
        .made(
            Method::POST,
            "/users/@me/channels",
            &bot.account,
            json!({ "recipient_id": bob.id }),
        )
        .await;
    let direct = id_of(&direct["id"]);
    let mut first = server.shard(&bot, 0, 2).await;
    let mut second = server.shard(&bot, 1, 2).await;
    server
        .made(
            Method::POST,
            &format!("/dms/{direct}/messages"),
            &bot.account,
            json!({ "content": "bonjour" }),
        )
        .await;
    first
        .event("DM_MESSAGE_CREATE", |data| {
            data["message"]["content"] == "bonjour"
        })
        .await;
    let (status, accepted) = server.run(&bob, elsewhere.room, &commands[0]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let received = first.event("INTERACTION_CREATE", |_| true).await;
    assert_eq!(received["integration_type"], "user_install");
    assert_eq!(id_of(&received["guild_id"]), elsewhere.guild);
    server.says(&alice, &homes[1], "cloture").await;
    second.message("cloture").await;
    assert_eq!(second.times("DM_MESSAGE_CREATE"), 0);
    assert_eq!(second.times("INTERACTION_CREATE"), 0);

    let (session, seq) = (first.session(), first.seq);
    first.leave().await;
    server.gone(&bot, Shard { id: 0, count: 2 }).await;
    let (status, refused) = server.run(&bob, elsewhere.room, &commands[0]).await;
    assert!(status.is_client_error() || status.is_server_error());
    assert_eq!(refused["code"], OFFLINE, "{refused}");
    let told = rcord_server::gateway::dispatcher::GatewayEvent::user(
        bot.account.id,
        "DM_MESSAGE_CREATE",
        json!({ "message": { "content": "absent", "author_id": bot.account.id } }),
    );
    let _ = server.state.events.send(told);
    server.says(&alice, &homes[1], "cloture 2").await;
    second.message("cloture 2").await;
    assert_eq!(second.times("DM_MESSAGE_CREATE"), 0);
    let mut back = server.resume(&bot, &session, seq).await.expect("resumed");
    back.event("DM_MESSAGE_CREATE", |data| {
        data["message"]["content"] == "absent"
    })
    .await;
}

#[tokio::test]
async fn commands_forms_and_suggestions_follow_the_server() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_commandes").await;
    let bot = server.application(&alice, "Commandes").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let commands = server
        .made(
            Method::PUT,
            &format!("/applications/{}/commands", bot.application_id),
            &bot.account,
            json!([
                { "name": "bouton", "description": "Bouton" },
                { "name": "cherche", "description": "Cherche", "options": [
                    { "name": "mot", "description": "Mot", "type": "string", "autocomplete": true }
                ] }
            ]),
        )
        .await;
    let named = |name: &str| {
        commands
            .as_array()
            .expect("commands")
            .iter()
            .find(|command| command["name"] == name)
            .expect("a command")
    };
    let mut shards = [
        server.shard(&bot, 0, 2).await,
        server.shard(&bot, 1, 2).await,
    ];
    for (id, home) in homes.iter().enumerate() {
        let shard = &mut shards[id];
        let (status, accepted) = server.run(&alice, home.room, named("bouton")).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
        let received = shard
            .event("INTERACTION_CREATE", |data| data["id"] == accepted["id"])
            .await;
        let panel = json!({ "type": "channel_message", "data": { "content": "Panneau", "components": [
            { "components": [{ "type": "button", "style": "primary", "label": "Ouvrir", "custom_id": "ouvrir" }] }
        ] } });
        server.callback(&received, panel).await;
        let posted = shard.message("Panneau").await;
        let (status, pressed) = server
            .send(
                Method::POST,
                "/interactions",
                &alice,
                json!({ "type": "component", "channel_id": home.room,
                        "message_id": posted["id"], "custom_id": "ouvrir" }),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{pressed}");
        let clicked = shard
            .event("INTERACTION_CREATE", |data| data["id"] == pressed["id"])
            .await;
        let mut person = server.person(&alice).await;
        let form = json!({ "type": "modal", "data": { "custom_id": "fiche", "title": "Fiche", "components": [
            { "custom_id": "nom", "label": "Nom", "style": "short" }
        ] } });
        server.callback(&clicked, form).await;
        let shown = person.event("INTERACTION_MODAL_CREATE", |_| true).await;
        let modal = shown["id"].clone();
        assert!(!modal.is_null(), "{shown}");
        let (status, sent) = server
            .send(
                Method::POST,
                "/interactions",
                &alice,
                json!({ "type": "modal_submit", "modal_id": modal,
                        "values": [{ "custom_id": "nom", "value": "Ada" }] }),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{sent}");
        let submitted = shard
            .event("INTERACTION_CREATE", |data| data["id"] == sent["id"])
            .await;
        server
            .callback(&submitted, json!({ "type": "deferred_channel_message" }))
            .await;
        let search = server.send(
            Method::POST,
            "/interactions",
            &alice,
            json!({ "type": "autocomplete", "channel_id": home.room,
                    "command_id": named("cherche")["id"],
                    "options": [{ "name": "mot", "value": "a" }], "focused": "mot" }),
        );
        let suggest = async {
            let typed = shard
                .event("INTERACTION_CREATE", |data| {
                    data["data"]["type"] == "autocomplete"
                })
                .await;
            let choices = json!([{ "name": "Abricot", "value": "abricot" }]);
            server
                .callback(
                    &typed,
                    json!({ "type": "autocomplete_result", "data": { "choices": choices } }),
                )
                .await;
        };
        let ((status, listed), ()) = tokio::join!(search, suggest);
        assert_eq!(status, StatusCode::OK, "{listed}");
        assert!(listed.to_string().contains("Abricot"), "{listed}");
        person.leave().await;
    }
    for (id, shard) in shards.iter_mut().enumerate() {
        server.says(&alice, &homes[id], "compte").await;
        shard.message("compte").await;
        assert_eq!(shard.times("INTERACTION_CREATE"), 4);
    }
    let [first, mut second] = shards;
    first.leave().await;
    server.gone(&bot, Shard { id: 0, count: 2 }).await;
    let (_, refused) = server.run(&alice, homes[0].room, named("bouton")).await;
    assert_eq!(refused["code"], OFFLINE, "{refused}");
    let (status, accepted) = server.run(&alice, homes[1].room, named("bouton")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    second
        .event("INTERACTION_CREATE", |data| data["id"] == accepted["id"])
        .await;
}

#[tokio::test]
async fn voice_follows_the_server_and_falls_with_its_shard_only() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_voix").await;
    let bot = server.application(&alice, "Voix").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let mut shards = [
        server.shard(&bot, 0, 2).await,
        server.shard(&bot, 1, 2).await,
    ];
    let join = |home: &Home| json!({ "guild_id": home.guild, "channel_id": home.voice });
    shards[0].send(OP_VOICE, join(&homes[1])).await;
    let refused = shards[0].event("VOICE_STATE_REFUSED", |_| true).await;
    assert_eq!(refused["code"], WRONG_SHARD, "{refused}");
    for (id, home) in homes.iter().enumerate() {
        shards[id].send(OP_VOICE, join(home)).await;
        let ticket = shards[id].event("VOICE_SERVER_UPDATE", |_| true).await;
        assert_eq!(id_of(&ticket["guild_id"]), home.guild);
        shards[id]
            .told("VOICE_STATE_UPDATE", |data| {
                id_of(&data["user_id"]) == bot.account.id
            })
            .await;
    }
    let seated = |home: Home| {
        server
            .state
            .voice
            .get_in(bot.account.id, home.guild)
            .is_some()
    };
    assert!(seated(homes[0]) && seated(homes[1]));
    let mut watcher = server.person(&alice).await;
    let [first, mut second] = shards;
    first.leave().await;
    let gone = watcher
        .event("VOICE_STATE_UPDATE", |data| {
            id_of(&data["user_id"]) == bot.account.id && data["channel_id"].is_null()
        })
        .await;
    assert_eq!(id_of(&gone["guild_id"]), homes[0].guild);
    assert!(!seated(homes[0]) && seated(homes[1]));
    second
        .send(OP_VOICE, json!({ "guild_id": null, "channel_id": null }))
        .await;
    until(|| !seated(homes[1])).await;
    server.says(&alice, &homes[1], "silence").await;
    second.message("silence").await;
    assert_eq!(second.times("VOICE_STATE_REFUSED"), 0);
    assert_eq!(second.times("VOICE_SERVER_UPDATE"), 1);

    second.send(OP_VOICE, join(&homes[1])).await;
    second.event("VOICE_SERVER_UPDATE", |_| true).await;
    let heir = server.shard(&bot, 1, 2).await;
    second.closing().await;
    until(|| server.state.bots.open_shards(bot.application_id) == 1).await;
    assert!(
        seated(homes[1]),
        "a replaced shard keeps its place in voice"
    );
    heir.leave().await;
    until(|| !seated(homes[1])).await;
}

#[tokio::test]
async fn a_robot_is_online_once_while_one_of_its_shards_lives() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_presence").await;
    let bot = server.application(&alice, "Presence").await;
    let homes = server.homes(&alice, &bot, 2).await;
    let mut watcher = server.person(&alice).await;
    let mut links = Vec::new();
    for id in 0..2 {
        links.push(server.shard(&bot, id, 2).await);
    }
    let own = |data: &Value| data["user_id"] == json!(bot.account.id);
    watcher
        .event("PRESENCE_UPDATE", |data| {
            own(data) && data["status"] == "online"
        })
        .await;
    links[1]
        .send(OP_PRESENCE, json!({ "status": "idle" }))
        .await;
    watcher
        .event("PRESENCE_UPDATE", |data| {
            own(data) && data["status"] == "idle"
        })
        .await;
    let heir = server.shard(&bot, 0, 2).await;
    links[0].closing().await;
    links[0] = heir;
    let last = links.pop().expect("shard 1");
    last.leave().await;
    server.gone(&bot, Shard { id: 1, count: 2 }).await;
    server.says(&alice, &homes[0], "calme").await;
    watcher.message("calme").await;
    let told = |watcher: &Link| -> Vec<String> {
        watcher
            .seen
            .iter()
            .filter(|frame| frame["t"] == "PRESENCE_UPDATE" && own(&frame["d"]))
            .filter_map(|frame| frame["d"]["status"].as_str())
            .map(str::to_string)
            .collect()
    };
    assert_eq!(told(&watcher), ["online", "idle"]);
    links.pop().expect("shard 0").leave().await;
    watcher
        .event("PRESENCE_UPDATE", |data| {
            own(data) && data["status"] == "offline"
        })
        .await;
    assert_eq!(told(&watcher), ["online", "idle", "offline"]);
}

#[tokio::test]
async fn a_lost_right_closes_every_shard() {
    let server = spawn_server(16).await;
    let alice = server.register("alice_droits").await;
    let bot = server.application(&alice, "Droits").await;
    server.homes(&alice, &bot, 2).await;
    let mut shards = [
        server.shard(&bot, 0, 2).await,
        server.shard(&bot, 1, 2).await,
    ];
    let renewed = server
        .made(
            Method::POST,
            &format!("/applications/{}/bot/reset-token", bot.application_id),
            &alice,
            json!({}),
        )
        .await;
    for shard in &mut shards {
        shard.rejected().await;
    }
    let mut lost = server
        .resume(&bot, &shards[0].session(), shards[0].seq)
        .await
        .expect("an answer");
    lost.rejected().await;
    let token = format!("Bot {}", renewed["token"].as_str().expect("new token"));
    let bot = Bot {
        account: Account {
            token: token.clone(),
            authorization: token,
            id: bot.account.id,
        },
        application_id: bot.application_id,
    };
    until(|| server.state.bots.open_shards(bot.application_id) == 0).await;
    assert_eq!(server.start_limit(&bot).await["remaining"], 998);
    let owner = server.register("bruno_droits").await;
    let kept = server.application(&owner, "Suspendu").await;
    let mut held = [
        server.shard(&kept, 0, 2).await,
        server.shard(&kept, 1, 2).await,
    ];
    let boss = server.admin("chef_droits").await;
    let door = format!("/admin/users/{}", owner.id);
    server
        .made(Method::PATCH, &door, &boss, json!({ "is_disabled": true }))
        .await;
    for shard in &mut held {
        shard.rejected().await;
    }
    let (code, reason) = server
        .refused(json!({ "token": kept.account.token, "shard": [0, 2] }))
        .await;
    assert_eq!((code, reason.as_str()), (0, "invalid session"));
    let mut shards = [
        server.shard(&bot, 0, 2).await,
        server.shard(&bot, 1, 2).await,
    ];
    server
        .made(
            Method::DELETE,
            &format!("/applications/{}", bot.application_id),
            &alice,
            Value::Null,
        )
        .await;
    for shard in &mut shards {
        shard.rejected().await;
    }
}

#[tokio::test]
async fn starts_are_paced_and_the_places_of_the_others_are_kept() {
    let server = spawn_server(3).await;
    server.state.bots.set_start_interval(Duration::from_secs(5));
    server.state.bots.set_max_shards(4);
    let alice = server.register("alice_places").await;
    let bot = server.application(&alice, "Places").await;
    let part = |bot: &Bot, id: u32| json!({ "token": bot.account.token, "shard": [id, 4] });
    let first = server.shard(&bot, 0, 4).await;
    let second = server.shard(&bot, 1, 4).await;
    let (code, reason) = server.refused(part(&bot, 2)).await;
    assert_eq!(code, BACKOFF, "{reason}");
    let wait: u64 = reason
        .rsplit_once("retry_after=")
        .and_then(|(_, wait)| wait.parse().ok())
        .expect("a delay");
    assert!((1..=5).contains(&wait), "{reason}");
    assert_eq!(server.start_limit(&bot).await["remaining"], 998);
    server.state.bots.set_start_interval(Duration::ZERO);
    let mut held = vec![first, second];
    held.push(server.shard(&bot, 2, 4).await);
    held.push(server.shard(&bot, 3, 4).await);
    let sister = server.application(&alice, "Soeur").await;
    for id in 0..4 {
        held.push(server.shard(&sister, id, 4).await);
    }
    let cousin = server.application(&alice, "Cousine").await;
    let (code, reason) = server.refused(part(&cousin, 0)).await;
    assert_eq!(code, TRY_AGAIN_LATER, "{reason}");
    let bob = server.register("bob_places").await;
    let neighbour = server.application(&bob, "Voisin").await;
    held.push(server.shard(&neighbour, 0, 4).await);
    let mut people = Vec::new();
    for account in [&alice, &bob] {
        people.push(server.person(account).await);
    }
    let mut simple = server
        .identify(json!({ "token": cousin.account.token }))
        .await
        .expect("a single connection keeps its own places");
    simple.send(OP_HEARTBEAT, Value::Null).await;
    assert_eq!(simple.frame().await.expect("an answer")["op"], 11);
    let ids: BTreeSet<String> = held.iter().map(Link::session).collect();
    assert_eq!(ids.len(), 9);
}
