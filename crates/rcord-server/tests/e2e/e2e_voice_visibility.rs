use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::application::Intents;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_IDENTIFY: u64 = 2;
const OP_RESUME: u64 = 6;
const OP_VOICE_SPEAKING: u64 = 13;
const PASSWORD: &str = "qui se trouve dans ce salon";
const STATE: &str = "VOICE_STATE_UPDATE";

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
}

#[derive(Clone)]
struct Account {
    authorization: String,
    token: String,
    id: Snowflake,
}

struct House {
    guild: Snowflake,
    general: Snowflake,
    lobby: Snowflake,
    office: Snowflake,
}

struct Feed {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    session: String,
    seq: u64,
    ready: Value,
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

async fn spawn_server(label: &str) -> TestServer {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let name = format!("rcord-e2e-sight-{label}-{}-{stamp}", std::process::id());
    let files = std::env::temp_dir().join(name);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: files.join("attachments"),
        data_dir: files.clone(),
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
    };
    let db = Db::connect(&config.database_url).await.expect("database");
    let mut state = AppState::new(db, config);
    state.http = Arc::new(HttpPolicy::default());
    *state.ids.lock().await = SnowflakeGenerator::new(crate::common::next_worker());
    let app = rcord_server::app::router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("port");
    let addr = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    TestServer {
        http: format!("http://{addr}/api/v1"),
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        files,
    }
}

impl TestServer {
    async fn call(
        &self,
        method: Method,
        path: &str,
        account: Option<&Account>,
        body: Value,
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, format!("{}{path}", self.http));
        if let Some(account) = account {
            request = request.header("authorization", &account.authorization);
        }
        if !body.is_null() {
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

    async fn done(&self, method: Method, path: &str, account: &Account, body: Value) -> Value {
        let (status, answer) = self.call(method.clone(), path, Some(account), body).await;
        assert_eq!(status, StatusCode::OK, "{method} {path}: {answer}");
        answer
    }

    async fn register(&self, username: &str) -> Account {
        let body = json!({ "username": username, "password": PASSWORD });
        let (status, body) = self.call(Method::POST, "/auth/register", None, body).await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            token,
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn admit(&self, owner: &Account, guild: Snowflake, member: &Account) {
        let path = format!("/guilds/{guild}/invites");
        let invite = self.done(Method::POST, &path, owner, json!({})).await;
        let code = invite["code"].as_str().expect("invite code");
        let path = format!("/invites/{code}");
        self.done(Method::POST, &path, member, json!({})).await;
    }

    async fn house(&self, owner: &Account, members: &[&Account]) -> House {
        let guild = json!({ "name": "Maison" });
        let guild = id_of(&self.done(Method::POST, "/guilds", owner, guild).await["id"]);
        for member in members {
            self.admit(owner, guild, member).await;
        }
        let path = format!("/guilds/{guild}/channels");
        let listed = self.done(Method::GET, &path, owner, Value::Null).await;
        let of_kind = |kind: &str| {
            let mut rooms = listed.as_array().expect("channels").iter();
            id_of(&rooms.find(|room| room["kind"] == kind).expect("room")["id"])
        };
        let office = json!({ "name": "Bureau", "kind": "voice" });
        let office = id_of(&self.done(Method::POST, &path, owner, office).await["id"]);
        let house = House {
            guild,
            general: of_kind("text"),
            lobby: of_kind("voice"),
            office,
        };
        self.sight(owner, &house, "role", guild, false).await;
        house
    }

    async fn sight(&self, owner: &Account, house: &House, kind: &str, id: Snowflake, sees: bool) {
        let view = Permissions::VIEW_CHANNEL.bits();
        let (allow, deny) = if sees { (view, 0) } else { (0, view) };
        self.done(
            Method::PUT,
            &format!("/channels/{}/overwrites/{id}", house.office),
            owner,
            json!({ "target_kind": kind, "allow": allow, "deny": deny }),
        )
        .await;
    }

    async fn appoint(&self, owner: &Account, house: &House, member: &Account, rights: u64) {
        let guild = house.guild;
        let role = json!({ "name": "Garde", "permissions": rights });
        let path = format!("/guilds/{guild}/roles");
        let role = id_of(&self.done(Method::POST, &path, owner, role).await["id"]);
        let path = format!("/guilds/{guild}/members/{}/roles/{role}", member.id);
        self.done(Method::PUT, &path, owner, Value::Null).await;
    }

    async fn enter(&self, account: &Account, house: &House, room: Snowflake) {
        let body = json!({ "guild_id": house.guild, "channel_id": room });
        self.done(Method::POST, "/voice/join", account, body).await;
    }

    async fn leave(&self, account: &Account) {
        self.done(Method::POST, "/voice/leave", account, json!({}))
            .await;
    }

    async fn order(
        &self,
        actor: &Account,
        house: &House,
        target: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        let path = format!("/guilds/{}/voice-states/{}", house.guild, target.id);
        self.call(Method::PATCH, &path, Some(actor), body).await
    }

    async fn feed(&self, account: &Account) -> Feed {
        let (socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let mut feed = Feed {
            socket,
            session: String::new(),
            seq: 0,
            ready: Value::Null,
        };
        let intents = Intents::all().bits();
        let token = &account.token;
        feed.send(OP_IDENTIFY, json!({ "token": token, "intents": intents }))
            .await;
        feed.ready = feed.until("READY").await.pop().expect("ready");
        feed.session = feed.ready["session_id"]
            .as_str()
            .expect("session")
            .to_string();
        feed
    }

    async fn marked(&self, owner: &Account, house: &House, feed: &mut Feed) -> Vec<Value> {
        let path = format!("/channels/{}/messages", house.general);
        let marker = json!({ "content": "repère" });
        let marker = self.done(Method::POST, &path, owner, marker).await;
        let mut seen = Vec::new();
        loop {
            seen.extend(feed.until("MESSAGE_CREATE").await);
            if seen.pop().expect("a message")["id"] == marker["id"] {
                return seen;
            }
        }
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

impl Feed {
    async fn send(&mut self, op: u64, data: Value) {
        let frame = json!({ "op": op, "d": data }).to_string();
        self.socket
            .send(Message::Text(frame.into()))
            .await
            .expect("gateway send");
    }

    async fn until(&mut self, last: &str) -> Vec<Value> {
        let mut seen = Vec::new();
        loop {
            let message = tokio::time::timeout(FRAME_TIMEOUT, self.socket.next())
                .await
                .expect("a frame in time")
                .expect("an open gateway")
                .expect("a gateway frame");
            let Message::Text(text) = message else {
                continue;
            };
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            let Some(name) = frame["t"].as_str().map(str::to_string) else {
                continue;
            };
            self.seq = frame["s"].as_u64().unwrap_or(self.seq);
            let mut data = frame["d"].clone();
            if name == last {
                seen.push(data);
                return seen;
            }
            if name.starts_with("VOICE_") || name.starts_with("GUILD_EVENT_") {
                data["event"] = json!(name);
                seen.push(data);
            }
        }
    }
}

fn places(seen: &[Value], who: &Account) -> Vec<Option<Snowflake>> {
    seen.iter()
        .filter(|data| data["event"] == STATE && id_of(&data["user_id"]) == who.id)
        .map(|data| (!data["channel_id"].is_null()).then(|| id_of(&data["channel_id"])))
        .collect()
}

fn listed(ready: &Value) -> Vec<Snowflake> {
    let seats = ready["voice_states"].as_array().expect("voice states");
    seats.iter().map(|seat| id_of(&seat["user_id"])).collect()
}

fn names(seen: &[Value], room: Snowflake) -> bool {
    let wanted = room.to_string();
    seen.iter().any(|data| data.to_string().contains(&wanted))
}

#[tokio::test]
async fn who_sits_in_a_room_is_told_only_to_those_who_see_the_room() {
    let server = spawn_server("rooms").await;
    let owner = server.register("odile").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let house = server.house(&owner, &[&alice, &bob]).await;
    server.sight(&owner, &house, "member", alice.id, true).await;
    let mut alice_feed = server.feed(&alice).await;
    let mut owner_feed = server.feed(&owner).await;
    let mut bob_feed = server.feed(&bob).await;

    server.enter(&alice, &house, house.office).await;
    alice_feed
        .send(OP_VOICE_SPEAKING, json!({ "speaking": true }))
        .await;
    let told = owner_feed.until("VOICE_SPEAKING").await;
    assert_eq!(places(&told, &alice), [Some(house.office)]);
    let muted = server
        .order(&owner, &house, &alice, json!({ "server_mute": true }))
        .await;
    assert_eq!(muted.0, StatusCode::OK, "{}", muted.1);
    let seen = server.marked(&owner, &house, &mut bob_feed).await;
    assert_eq!(seen, Vec::<Value>::new());
    assert_eq!(listed(&server.feed(&owner).await.ready), [alice.id]);
    assert_eq!(listed(&server.feed(&alice).await.ready), [alice.id]);
    assert_eq!(listed(&server.feed(&bob).await.ready), []);

    let carol = server.register("carol").await;
    let mut carol_feed = server.feed(&carol).await;
    server.admit(&owner, house.guild, &carol).await;
    let created = carol_feed.until("GUILD_CREATE").await.pop();
    assert_eq!(listed(&created.expect("the guild")), []);

    let lobby = json!({ "channel_id": house.lobby });
    let office = json!({ "channel_id": house.office });
    let (status, moved) = server.order(&owner, &house, &alice, lobby).await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    for feed in [&mut bob_feed, &mut carol_feed] {
        let seen = server.marked(&owner, &house, feed).await;
        assert_eq!(places(&seen, &alice), [Some(house.lobby)]);
    }
    let (status, moved) = server.order(&owner, &house, &alice, office).await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    let seen = server.marked(&owner, &house, &mut bob_feed).await;
    assert_eq!(places(&seen, &alice), [None], "{seen:?}");
    assert!(!names(&seen, house.office), "{seen:?}");
    server.leave(&alice).await;
    let seen = server.marked(&owner, &house, &mut bob_feed).await;
    assert_eq!(seen, Vec::<Value>::new());
    let seen = server.marked(&owner, &house, &mut owner_feed).await;
    assert_eq!(places(&seen, &alice).last(), Some(&None));
    server.cleanup().await;
}

#[tokio::test]
async fn winning_or_losing_the_sight_of_a_room_shows_or_hides_who_is_there() {
    let server = spawn_server("rights").await;
    let owner = server.register("odile").await;
    let bob = server.register("bob").await;
    let house = server.house(&owner, &[&bob]).await;
    let guild = house.guild;
    server.enter(&owner, &house, house.office).await;
    let mut bob_feed = server.feed(&bob).await;

    for sees in [true, false] {
        server.sight(&owner, &house, "member", bob.id, sees).await;
        let seen = server.marked(&owner, &house, &mut bob_feed).await;
        let expected = sees.then_some(house.office);
        assert_eq!(places(&seen, &owner), [expected], "{seen:?}");
    }
    let path = format!("/channels/{}/overwrites/{}", house.office, bob.id);
    server
        .done(Method::DELETE, &path, &owner, Value::Null)
        .await;
    let role = json!({ "name": "Équipe", "permissions": 0 });
    let path = format!("/guilds/{guild}/roles");
    let role = id_of(&server.done(Method::POST, &path, &owner, role).await["id"]);
    server.sight(&owner, &house, "role", role, true).await;
    let seen = server.marked(&owner, &house, &mut bob_feed).await;
    assert_eq!(places(&seen, &owner), []);
    let path = format!("/guilds/{guild}/members/{}/roles/{role}", bob.id);
    for (method, expected) in [(Method::PUT, Some(house.office)), (Method::DELETE, None)] {
        server.done(method, &path, &owner, Value::Null).await;
        let seen = server.marked(&owner, &house, &mut bob_feed).await;
        assert_eq!(places(&seen, &owner), [expected], "{seen:?}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_resumed_session_and_a_bot_follow_the_same_rule() {
    let server = spawn_server("resume").await;
    let owner = server.register("odile").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let house = server.house(&owner, &[&alice, &bob]).await;
    server.sight(&owner, &house, "member", alice.id, true).await;
    let created = json!({ "name": "Veilleur", "description": "Robot" });
    let created = server
        .done(Method::POST, "/applications", &owner, created)
        .await;
    let token = format!("Bot {}", created["token"].as_str().expect("bot token"));
    let bot = Account {
        authorization: token.clone(),
        token,
        id: id_of(&created["application"]["bot"]["id"]),
    };
    let path = format!(
        "/applications/{}",
        created["application"]["id"].as_str().expect("id")
    );
    let grant = json!({ "guild_id": house.guild, "permissions": 0 });
    server
        .done(Method::POST, &format!("{path}/install"), &owner, grant)
        .await;
    let every = json!({ "intents": Intents::all().bits() });
    server
        .done(Method::PUT, &format!("{path}/intents"), &owner, every)
        .await;

    server.enter(&alice, &house, house.lobby).await;
    let mut bot_feed = server.feed(&bot).await;
    let bob_feed = server.feed(&bob).await;
    assert_eq!(listed(&bot_feed.ready), [alice.id]);
    assert_eq!(listed(&bob_feed.ready), [alice.id]);
    let (session, seq) = (bob_feed.session.clone(), bob_feed.seq);
    drop(bob_feed);
    server.enter(&alice, &house, house.office).await;
    let seen = server.marked(&owner, &house, &mut bot_feed).await;
    assert_eq!(places(&seen, &alice), [None]);
    assert!(!names(&seen, house.office), "{seen:?}");

    let (socket, _) = connect_async(&server.gateway).await.expect("gateway");
    let mut resumed = Feed {
        socket,
        session: session.clone(),
        seq,
        ready: Value::Null,
    };
    let resume = json!({ "token": bob.token, "session_id": session, "seq": seq });
    resumed.send(OP_RESUME, resume).await;
    let seen = resumed.until("MESSAGE_CREATE").await;
    assert_eq!(places(&seen[..seen.len() - 1], &alice), [None]);
    assert!(!names(&seen, house.office), "{seen:?}");
    server.sight(&owner, &house, "member", bob.id, true).await;
    server.sight(&owner, &house, "member", bot.id, true).await;
    for feed in [&mut resumed, &mut bot_feed] {
        let seen = server.marked(&owner, &house, feed).await;
        assert_eq!(places(&seen, &alice), [Some(house.office)], "{seen:?}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn an_order_never_tells_that_someone_sits_in_a_room_the_moderator_cannot_see() {
    let server = spawn_server("orders").await;
    let owner = server.register("odile").await;
    let alice = server.register("alice").await;
    let away = server.register("absent").await;
    let guard = server.register("garde").await;
    let house = server.house(&owner, &[&alice, &away, &guard]).await;
    server.sight(&owner, &house, "member", alice.id, true).await;
    let rights = Permissions::MOVE_MEMBERS | Permissions::MUTE_MEMBERS;
    server.appoint(&owner, &house, &guard, rights.bits()).await;
    server.enter(&alice, &house, house.office).await;

    for body in [
        json!({ "disconnect": true }),
        json!({ "channel_id": house.lobby }),
        json!({ "server_mute": true }),
        json!({ "server_mute": false }),
    ] {
        let (status, mut hidden) = server.order(&guard, &house, &alice, body.clone()).await;
        let (expected, absent) = server.order(&guard, &house, &away, body.clone()).await;
        if hidden["user_id"].is_string() {
            hidden["user_id"] = json!(away.id);
        }
        assert_eq!((status, &hidden), (expected, &absent), "{body}");
    }
    assert_eq!(listed(&server.feed(&owner).await.ready), [alice.id]);
    let (status, moved) = server
        .order(&owner, &house, &alice, json!({ "channel_id": house.lobby }))
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    let (status, ended) = server
        .order(&guard, &house, &alice, json!({ "disconnect": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{ended}");
    server.cleanup().await;
}

#[tokio::test]
async fn an_event_names_its_room_only_to_those_who_see_it() {
    let server = spawn_server("events").await;
    let owner = server.register("odile").await;
    let bob = server.register("bob").await;
    let house = server.house(&owner, &[&bob]).await;
    let mut bob_feed = server.feed(&bob).await;
    let starts_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() + 3_600)
        .unwrap_or_default();
    let path = format!("/guilds/{}/events", house.guild);
    let body = |room: Snowflake| json!({ "name": "Réunion", "description": "", "channel_id": room, "starts_at": starts_at });
    let office = server
        .done(Method::POST, &path, &owner, body(house.office))
        .await;
    assert_eq!(id_of(&office["channel_id"]), house.office);
    server
        .done(Method::POST, &path, &owner, body(house.lobby))
        .await;
    let seen = server.marked(&owner, &house, &mut bob_feed).await;
    let rooms: Vec<&Value> = seen.iter().map(|event| &event["channel_id"]).collect();
    assert_eq!(rooms, [&Value::Null, &json!(house.lobby)]);
    let listed = server.done(Method::GET, &path, &bob, Value::Null).await;
    assert!(!names(std::slice::from_ref(&listed), house.office));
    assert!(names(std::slice::from_ref(&listed), house.lobby));
    let event = format!("{path}/{}", office["id"].as_str().expect("event id"));
    let wanted = server
        .done(Method::PUT, &format!("{event}/interested"), &bob, json!({}))
        .await;
    assert!(wanted["channel_id"].is_null(), "{wanted}");

    let rights = Permissions::MANAGE_GUILD.bits();
    server.appoint(&owner, &house, &bob, rights).await;
    let refused = server
        .call(Method::POST, &path, Some(&bob), body(house.office))
        .await;
    assert_eq!(refused.0, StatusCode::BAD_REQUEST, "{}", refused.1);
    let renamed = json!({ "name": "Grande réunion", "channel_id": null });
    let renamed = server.done(Method::PATCH, &event, &bob, renamed).await;
    assert_eq!(renamed["name"], "Grande réunion");
    assert!(renamed["channel_id"].is_null(), "{renamed}");
    let kept = server.done(Method::GET, &path, &owner, Value::Null).await;
    assert!(names(std::slice::from_ref(&kept), house.office), "{kept}");
    server.cleanup().await;
}

fn median(mut lengths: Vec<Duration>) -> Duration {
    lengths.sort_unstable();
    lengths[lengths.len() / 2]
}

#[tokio::test]
async fn moving_someone_to_a_room_out_of_sight_answers_as_if_it_did_not_exist() {
    let server = spawn_server("unseen").await;
    let owner = server.register("odile").await;
    let alice = server.register("alice").await;
    let guard = server.register("garde").await;
    let house = server.house(&owner, &[&alice, &guard]).await;
    let elsewhere = server.house(&owner, &[]).await;
    let rights = Permissions::MOVE_MEMBERS.bits();
    server.appoint(&owner, &house, &guard, rights).await;
    let rooms = format!("/guilds/{}/channels", house.guild);
    let mut made = Vec::new();
    for (name, kind) in [("archives", "text"), ("salle fermee", "voice")] {
        let room = json!({ "name": name, "kind": kind });
        made.push(id_of(
            &server.done(Method::POST, &rooms, &owner, room).await["id"],
        ));
    }
    let (archives, closed) = (made[0], made[1]);
    let view = Permissions::VIEW_CHANNEL.bits();
    for (room, denied) in [(archives, view), (closed, rights)] {
        server
            .done(
                Method::PUT,
                &format!("/channels/{room}/overwrites/{}", guard.id),
                &owner,
                json!({ "target_kind": "member", "allow": 0, "deny": denied }),
            )
            .await;
    }
    server.enter(&alice, &house, house.lobby).await;

    let missing = Snowflake::from_u64(house.guild.as_u64() + 7);
    let hidden = [house.office, archives, missing, elsewhere.lobby];
    let mut lengths = vec![Vec::new(); hidden.len()];
    let mut answers = Vec::new();
    for _ in 0..9 {
        for (index, room) in hidden.into_iter().enumerate() {
            let started = std::time::Instant::now();
            let answer = server
                .order(&guard, &house, &alice, json!({ "channel_id": room }))
                .await;
            lengths[index].push(started.elapsed());
            answers.push(answer);
        }
    }
    assert_eq!(answers[0].0, StatusCode::NOT_FOUND, "{}", answers[0].1);
    assert!(answers.iter().all(|answer| *answer == answers[0]));
    let medians: Vec<Duration> = lengths.into_iter().map(median).collect();
    println!("hidden voice, hidden text, missing, other server: {medians:?}");
    for length in &medians {
        assert!(length.abs_diff(medians[0]) < Duration::from_millis(50));
    }
    for (room, expected) in [
        (house.general, StatusCode::BAD_REQUEST),
        (closed, StatusCode::FORBIDDEN),
    ] {
        let (status, body) = server
            .order(&guard, &house, &alice, json!({ "channel_id": room }))
            .await;
        assert_eq!(status, expected, "{body}");
    }
    assert_eq!(listed(&server.feed(&owner).await.ready), [alice.id]);
    server.cleanup().await;
}

#[tokio::test]
async fn a_forwarded_text_never_names_a_room_its_reader_cannot_see() {
    let server = spawn_server("forwarded").await;
    let owner = server.register("odile").await;
    let bob = server.register("bob").await;
    let house = server.house(&owner, &[&bob]).await;
    let away = server.house(&bob, &[]).await;
    server
        .done(
            Method::PATCH,
            &format!("/channels/{}", house.office),
            &owner,
            json!({ "name": "Licenciements" }),
        )
        .await;
    server
        .done(
            Method::PATCH,
            &format!("/channels/{}", house.general),
            &owner,
            json!({ "is_announcement": true }),
        )
        .await;
    server
        .done(
            Method::POST,
            &format!("/channels/{}/followers", house.general),
            &bob,
            json!({ "target_channel_id": away.general }),
        )
        .await;
    let text = format!(
        "rendez-vous dans <#{}> puis <#{}>",
        house.office, house.lobby
    );
    let source = server
        .done(
            Method::POST,
            &format!("/channels/{}/messages", house.general),
            &owner,
            json!({ "content": text }),
        )
        .await;
    let source = id_of(&source["id"]);
    let from = format!("/channels/{}/messages/{source}", house.general);
    let direct = server
        .done(
            Method::POST,
            "/dms",
            &owner,
            json!({ "recipient_ids": [bob.id] }),
        )
        .await;
    let direct = id_of(&direct["id"]);
    let sent = server
        .done(
            Method::POST,
            &format!("{from}/forward"),
            &owner,
            json!({ "dm_id": direct }),
        )
        .await;
    assert_eq!(sent["dm_message"]["forwarded"]["content"], json!(text));
    let carried = id_of(&sent["dm_message"]["id"]);
    let again = server
        .done(
            Method::POST,
            &format!("/dms/{direct}/messages/{carried}/forward"),
            &bob,
            json!({ "channel_id": away.general }),
        )
        .await;
    assert_eq!(again["message"]["forwarded"]["content"], json!(text));
    let kept = id_of(&again["message"]["id"]);
    server
        .done(
            Method::PUT,
            &format!("/channels/{}/pins/{kept}", away.general),
            &bob,
            Value::Null,
        )
        .await;
    server
        .done(
            Method::POST,
            &format!("/channels/{}/messages", away.general),
            &bob,
            json!({ "content": "bien vu", "reply_to": kept }),
        )
        .await;
    let relayed = server
        .done(
            Method::POST,
            &format!("{from}/crosspost"),
            &owner,
            json!({}),
        )
        .await;
    assert_eq!(relayed["delivered"], 1);
    let mut copies = 0;
    for path in [
        format!("/dms/{direct}/messages"),
        format!("/channels/{}/messages", away.general),
        format!("/channels/{}/pins", away.general),
        format!("/guilds/{}/search?q=rendez", away.guild),
        format!("/guilds/{}/search?q=bien", away.guild),
        "/users/@me/export".to_string(),
    ] {
        let seen = server.done(Method::GET, &path, &bob, Value::Null).await;
        let seen = seen.to_string();
        assert!(!seen.contains("Licenciements"), "{path}: {seen}");
        copies += seen.matches(&house.office.to_string()).count();
    }
    assert!(copies >= 4, "the texts were read: {copies}");
    let ready = server.feed(&bob).await.ready.to_string();
    assert!(!ready.contains("Licenciements"), "{ready}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_moderator_fills_a_full_room_and_neither_a_block_nor_an_ignore_changes_the_answer() {
    let server = spawn_server("full").await;
    let owner = server.register("odile").await;
    let alice = server.register("alice").await;
    let bruno = server.register("bruno").await;
    let guard = server.register("garde").await;
    let house = server.house(&owner, &[&alice, &bruno, &guard]).await;
    let rights = Permissions::MOVE_MEMBERS.bits();
    server.appoint(&owner, &house, &guard, rights).await;
    let rooms = format!("/guilds/{}/channels", house.guild);
    let annexe = json!({ "name": "annexe", "kind": "voice" });
    let annexe = id_of(&server.done(Method::POST, &rooms, &owner, annexe).await["id"]);
    let lobby = format!("/channels/{}", house.lobby);
    let single = json!({ "user_limit": 1 });
    server.done(Method::PATCH, &lobby, &owner, single).await;

    server.enter(&bruno, &house, house.lobby).await;
    let body = json!({ "guild_id": house.guild, "channel_id": house.lobby });
    let (status, refused) = server
        .call(Method::POST, "/voice/join", Some(&alice), body)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], 40_032, "{refused}");

    let nothing = Value::Null;
    let blocks = format!("/friends/{}/block", guard.id);
    let ignores = format!("/users/@me/ignores/{}", guard.id);
    let mut answers = Vec::new();
    for relation in [None, Some(ignores), Some(blocks)] {
        if let Some(path) = relation {
            server
                .done(Method::PUT, &path, &alice, nothing.clone())
                .await;
        }
        server.enter(&alice, &house, annexe).await;
        let (status, moved) = server
            .order(&guard, &house, &alice, json!({ "channel_id": house.lobby }))
            .await;
        assert_eq!(status, StatusCode::OK, "{moved}");
        assert_eq!(id_of(&moved["channel_id"]), house.lobby);
        assert_eq!(
            listed(&server.feed(&guard).await.ready).len(),
            2,
            "both sit in the room for one"
        );
        answers.push(moved);
    }
    assert_eq!(answers[1], answers[0], "an ignore changes nothing");
    assert_eq!(answers[2], answers[0], "a block changes nothing");
    server.cleanup().await;
}
