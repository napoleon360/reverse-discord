use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::gateway::dispatcher::GatewayEvent;
use rcord_server::gateway::voice_state;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j61b correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const CHANGES_PER_MINUTE: usize = 120;
const REFILL: Duration = Duration::from_secs(1);
const UPDATE: &str = "VOICE_STATE_UPDATE";
const FLAG: &str = "allow_stream_clips";
const AGREEMENTS: &str = "VOICE_AGREEMENTS";

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

struct Account {
    token: String,
    id: Snowflake,
}

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    state: AppState,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j61b-unused");
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 16,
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
    let state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    *state.ids.lock().await = SnowflakeGenerator::new(crate::common::next_worker());
    let app = rcord_server::app::router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    let address = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    TestServer {
        http: format!("http://{address}"),
        gateway: format!("ws://{address}/gateway"),
        client: Client::new(),
        state,
    }
}

impl TestServer {
    async fn authenticate(&self, action: &str, username: &str) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/{action}", self.http))
            .json(&json!({ "username": username, "password": PASSWORD }))
            .send()
            .await
            .expect("authentication request");
        assert_eq!(response.status(), StatusCode::OK, "{action} {username}");
        let body: Value = response.json().await.expect("authentication body");
        Account {
            token: body["token"].as_str().expect("token").to_owned(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http))
            .bearer_auth(&account.token)
            .json(&body)
            .send()
            .await
            .expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn done(&self, method: Method, path: &str, account: &Account, body: Value) -> Value {
        let (status, answer) = self.call(method, path, account, body).await;
        assert!(status.is_success(), "{path}: {status} {answer}");
        answer
    }

    async fn guild(&self, owner: &Account, guests: &[&Account]) -> Snowflake {
        let guild = self
            .done(Method::POST, "/guilds", owner, json!({ "name": "Clips" }))
            .await;
        let guild_id = guild["id"].snowflake().expect("guild id");
        let path = format!("/guilds/{guild_id}/invites");
        let invite = self.done(Method::POST, &path, owner, json!({})).await;
        let code = invite["code"].as_str().expect("invite code");
        for guest in guests {
            self.done(Method::POST, &format!("/invites/{code}"), guest, json!({}))
                .await;
        }
        guild_id
    }

    async fn voice_channel(&self, owner: &Account, guild_id: Snowflake, name: &str) -> Snowflake {
        self.done(
            Method::POST,
            &format!("/guilds/{guild_id}/channels"),
            owner,
            json!({ "name": name, "kind": "voice" }),
        )
        .await["id"]
            .snowflake()
            .expect("channel id")
    }

    async fn join(&self, account: &Account, guild_id: Snowflake, channel_id: Snowflake) {
        let target = json!({ "guild_id": guild_id, "channel_id": channel_id });
        self.done(Method::POST, "/voice/join", account, target)
            .await;
    }

    async fn allows(&self, account: &Account, allowed: Value) -> (StatusCode, Value) {
        self.call(
            Method::PATCH,
            "/voice/state",
            account,
            json!({ FLAG: allowed }),
        )
        .await
    }

    async fn connect(&self, account: &Account) -> (Socket, Value) {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway upgrade");
        assert_eq!(next_frame(&mut socket).await["op"], 10);
        send(
            &mut socket,
            json!({ "op": 2, "d": { "token": account.token } }),
        )
        .await;
        let ready = dispatch_where(&mut socket, "READY", |_| true).await;
        (socket, ready)
    }
}

async fn send(socket: &mut Socket, frame: Value) {
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("gateway send");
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
        if frame["op"] == 0 && frame["t"] == event && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

async fn state_of(socket: &mut Socket, account: &Account) -> Value {
    dispatch_where(socket, UPDATE, |data| {
        data["user_id"].snowflake() == Some(account.id)
    })
    .await
}

async fn hears_nothing_more_of(socket: &mut Socket, account: &Account) -> bool {
    let deadline = tokio::time::Instant::now() + QUIET;
    while let Ok(Some(Ok(message))) = tokio::time::timeout_at(deadline, socket.next()).await {
        if let Message::Text(text) = message {
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            if frame["t"] == UPDATE && frame["d"]["user_id"].snowflake() == Some(account.id) {
                return false;
            }
        }
    }
    true
}

fn allowed(data: &Value) -> bool {
    match data.get(FLAG) {
        None => false,
        Some(flag) => {
            assert_eq!(flag, true, "a refusal is never sent as false: {data}");
            true
        }
    }
}

fn seat_in(ready: &Value, account: &Account) -> Value {
    ready["voice_states"]
        .as_array()
        .expect("voice states")
        .iter()
        .find(|state| state["user_id"].snowflake() == Some(account.id))
        .cloned()
        .expect("a seat in the snapshot")
}

#[tokio::test]
async fn the_clip_consent_is_off_by_default_announced_apart_from_the_replay_and_withdrawn() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    let carol = server.authenticate("register", "carol").await;
    let guild_id = server.guild(&alice, &[&bob, &carol]).await;
    let lounge = server.voice_channel(&alice, guild_id, "Salon").await;
    let (mut bob_ws, _) = server.connect(&bob).await;

    let (status, outside) = server.allows(&alice, json!(true)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outside}");
    server.join(&alice, guild_id, lounge).await;
    assert!(!allowed(&state_of(&mut bob_ws, &alice).await));
    let (status, malformed) = server.allows(&alice, json!("oui")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{malformed}");

    let (status, granted) = server.allows(&alice, json!(true)).await;
    assert_eq!(status, StatusCode::OK, "{granted}");
    assert!(allowed(&granted));
    assert!(granted.get("allow_voice_replay").is_none(), "{granted}");
    let announced = state_of(&mut bob_ws, &alice).await;
    assert!(allowed(&announced));
    assert!(announced.get("allow_voice_replay").is_none(), "{announced}");

    assert_eq!(server.allows(&alice, json!(true)).await.0, StatusCode::OK);
    assert!(hears_nothing_more_of(&mut bob_ws, &alice).await);

    let (_carol_ws, ready) = server.connect(&carol).await;
    assert!(allowed(&seat_in(&ready, &alice)), "{ready}");

    let shares = json!({ "self_stream": true });
    server
        .done(Method::PATCH, "/voice/state", &alice, shares)
        .await;
    let sharing = state_of(&mut bob_ws, &alice).await;
    assert!(
        sharing["self_stream"] == true && allowed(&sharing),
        "{sharing}"
    );

    let replays = json!({ "allow_voice_replay": true });
    server
        .done(Method::PATCH, "/voice/state", &alice, replays)
        .await;
    let both = state_of(&mut bob_ws, &alice).await;
    assert!(allowed(&both) && both["allow_voice_replay"] == true);

    let (status, withdrawn) = server.allows(&alice, json!(false)).await;
    assert_eq!(status, StatusCode::OK, "{withdrawn}");
    let revoked = state_of(&mut bob_ws, &alice).await;
    assert!(!allowed(&withdrawn) && !allowed(&revoked));
    assert_eq!(revoked["allow_voice_replay"], true, "{revoked}");
    assert_eq!(revoked["self_stream"], true, "{revoked}");
}

#[tokio::test]
async fn the_clip_consent_falls_with_a_departure_a_change_of_channel_a_move_and_another_device() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    let guild_id = server.guild(&alice, &[&bob]).await;
    let lounge = server.voice_channel(&alice, guild_id, "Salon").await;
    let annex = server.voice_channel(&alice, guild_id, "Annexe").await;
    let (mut heard, _) = server.connect(&alice).await;
    server.join(&bob, guild_id, lounge).await;
    assert!(!allowed(&state_of(&mut heard, &bob).await));

    server.allows(&bob, json!(true)).await;
    assert!(allowed(&state_of(&mut heard, &bob).await));
    server.join(&bob, guild_id, annex).await;
    let switched = dispatch_where(&mut heard, UPDATE, |data| {
        data["channel_id"].snowflake() == Some(annex)
    })
    .await;
    assert!(!allowed(&switched), "{switched}");

    server.allows(&bob, json!(true)).await;
    assert!(allowed(&state_of(&mut heard, &bob).await));
    server
        .done(
            Method::PATCH,
            &format!("/guilds/{guild_id}/members/{}/voice", bob.id),
            &alice,
            json!({ "channel_id": lounge }),
        )
        .await;
    let moved = dispatch_where(&mut heard, UPDATE, |data| {
        data["channel_id"].snowflake() == Some(lounge)
    })
    .await;
    assert!(!allowed(&moved), "{moved}");

    server.allows(&bob, json!(true)).await;
    assert!(allowed(&state_of(&mut heard, &bob).await));
    server
        .done(Method::POST, "/voice/leave", &bob, json!({}))
        .await;
    let departed = state_of(&mut heard, &bob).await;
    assert!(
        departed["channel_id"].is_null() && !allowed(&departed),
        "{departed}"
    );
    server.join(&bob, guild_id, lounge).await;
    assert!(!allowed(&state_of(&mut heard, &bob).await));

    server.allows(&bob, json!(true)).await;
    assert!(allowed(&state_of(&mut heard, &bob).await));
    let phone = server.authenticate("login", "bob").await;
    server.join(&phone, guild_id, lounge).await;
    let taken = state_of(&mut heard, &bob).await;
    assert!(taken["channel_id"].is_null() && !allowed(&taken), "{taken}");
    let seated = state_of(&mut heard, &bob).await;
    assert_eq!(seated["channel_id"].snowflake(), Some(lounge));
    assert!(!allowed(&seated), "{seated}");
}

#[tokio::test]
async fn a_share_cut_for_lack_of_right_leaves_the_channel_with_nothing_to_clip() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    let guild_id = server.guild(&alice, &[&bob]).await;
    let lounge = server.voice_channel(&alice, guild_id, "Salon").await;
    let overwrite = format!("/channels/{lounge}/overwrites/{}", bob.id);
    let stream = rcord_proto::Permissions::STREAM.bits();
    server
        .done(
            Method::PUT,
            &overwrite,
            &alice,
            json!({ "target_kind": "member", "allow": stream, "deny": 0 }),
        )
        .await;
    let (mut heard, _) = server.connect(&alice).await;
    server.join(&bob, guild_id, lounge).await;
    server
        .done(
            Method::PATCH,
            "/voice/state",
            &bob,
            json!({ "self_stream": true, FLAG: true }),
        )
        .await;
    dispatch_where(&mut heard, UPDATE, |data| {
        data["self_stream"] == true && allowed(data)
    })
    .await;
    server
        .done(
            Method::PUT,
            &overwrite,
            &alice,
            json!({ "target_kind": "member", "allow": 0, "deny": stream }),
        )
        .await;
    let cut = dispatch_where(&mut heard, UPDATE, |data| data["self_stream"] == false).await;
    assert_eq!(cut["user_id"].snowflake(), Some(bob.id), "{cut}");
}

#[tokio::test]
async fn a_private_call_carries_the_clip_consent_and_its_withdrawal() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    server.guild(&alice, &[&bob]).await;
    let dm = server
        .done(
            Method::POST,
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id] }),
        )
        .await;
    let dm_id = dm["id"].snowflake().expect("dm id");
    let (mut bob_ws, _) = server.connect(&bob).await;
    for person in [&alice, &bob] {
        let call = json!({ "dm_id": dm_id });
        server.done(Method::POST, "/voice/join", person, call).await;
    }
    for wanted in [true, false] {
        let (status, answer) = server.allows(&alice, json!(wanted)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(allowed(&answer), wanted);
        dispatch_where(&mut bob_ws, "CALL_UPDATE", |data| {
            data["participants"].as_array().is_some_and(|people| {
                people.iter().any(|person| {
                    person["user_id"].snowflake() == Some(alice.id) && allowed(person) == wanted
                })
            })
        })
        .await;
        let (status, refused) = server.asks(&bob, "call").await;
        assert_eq!(status, StatusCode::ACCEPTED, "{refused}");
        let told = dispatch_where(&mut bob_ws, AGREEMENTS, |_| true).await;
        for place in ["dm_id", "channel_id"] {
            assert_eq!(told[place].snowflake(), Some(dm_id), "{told}");
        }
        let agreeing: Vec<_> = wanted.then_some(Some(alice.id)).into_iter().collect();
        assert_eq!(people(&told, "stream_clips"), agreeing, "{told}");
    }
}

#[tokio::test]
async fn a_storm_of_agreements_is_refused_but_a_withdrawal_never_is() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    let guild_id = server.guild(&alice, &[&bob]).await;
    let lounge = server.voice_channel(&alice, guild_id, "Salon").await;
    let (mut heard, _) = server.connect(&bob).await;
    server.join(&alice, guild_id, lounge).await;
    assert!(!allowed(&state_of(&mut heard, &alice).await));
    let mut refused = None;
    for turn in 0..=CHANGES_PER_MINUTE {
        if turn % 50 == 49 || turn == CHANGES_PER_MINUTE {
            tokio::time::sleep(REFILL).await;
        }
        let (status, answer) = server.allows(&alice, json!(true)).await;
        if status != StatusCode::OK {
            refused = Some((turn, status, answer));
            break;
        }
    }
    let (turn, status, answer) = refused.expect("a refusal at the end of the storm");
    assert_eq!(turn, CHANGES_PER_MINUTE);
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{answer}");
    assert!(allowed(&state_of(&mut heard, &alice).await));
    assert!(hears_nothing_more_of(&mut heard, &alice).await);
    let (status, withdrawn) = server.allows(&alice, json!(false)).await;
    assert_eq!(status, StatusCode::OK, "{withdrawn}");
    assert!(!allowed(&withdrawn));
    assert!(!allowed(&state_of(&mut heard, &alice).await));
}

#[tokio::test]
async fn a_repeated_withdrawal_is_announced_again_within_a_limit() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    let guild_id = server.guild(&alice, &[&bob]).await;
    let lounge = server.voice_channel(&alice, guild_id, "Salon").await;
    let (mut heard, _) = server.connect(&bob).await;
    server.join(&alice, guild_id, lounge).await;
    assert!(!allowed(&state_of(&mut heard, &alice).await));
    for consent in [FLAG, "allow_voice_replay"] {
        let repeats = json!({ consent: false });
        server
            .done(Method::PATCH, "/voice/state", &alice, repeats)
            .await;
        assert!(!allowed(&state_of(&mut heard, &alice).await), "{consent}");
    }
    for turn in 0..CHANGES_PER_MINUTE {
        if turn % 50 == 49 {
            tokio::time::sleep(REFILL).await;
        }
        let (status, answer) = server.allows(&alice, json!(false)).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
    let mut announced = 0;
    while !hears_nothing_more_of(&mut heard, &alice).await {
        announced += 1;
    }
    assert!(announced < CHANGES_PER_MINUTE, "{announced}");
    server.allows(&alice, json!(true)).await;
    assert!(allowed(&state_of(&mut heard, &alice).await));
    let (status, withdrawn) = server.allows(&alice, json!(false)).await;
    assert_eq!(status, StatusCode::OK, "{withdrawn}");
    assert!(!allowed(&state_of(&mut heard, &alice).await));
}

#[tokio::test]
async fn the_clip_consent_falls_with_the_end_of_the_share() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    let guild_id = server.guild(&alice, &[&bob]).await;
    let lounge = server.voice_channel(&alice, guild_id, "Salon").await;
    let (mut heard, _) = server.connect(&bob).await;
    server.join(&alice, guild_id, lounge).await;
    let share = |on: bool| {
        server.done(
            Method::PATCH,
            "/voice/state",
            &alice,
            json!({ "self_stream": on }),
        )
    };
    share(true).await;
    server.allows(&alice, json!(true)).await;
    dispatch_where(&mut heard, UPDATE, |data| {
        data["self_stream"] == true && allowed(data)
    })
    .await;
    share(false).await;
    let stopped = state_of(&mut heard, &alice).await;
    assert!(
        stopped["self_stream"] != true && !allowed(&stopped),
        "{stopped}"
    );
    share(true).await;
    let again = state_of(&mut heard, &alice).await;
    assert!(again["self_stream"] == true && !allowed(&again), "{again}");
}

#[tokio::test]
async fn the_clip_shortcut_is_kept_and_a_global_one_needs_a_modifier() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bind = |combo: &str| {
        json!({ "keybinds": [
            { "id": "clip", "action": "save-clip", "combo": combo, "global": true }
        ] })
    };
    let path = "/users/@me/keybinds";
    let kept = server
        .done(Method::PUT, path, &alice, bind("Ctrl+Alt+K"))
        .await;
    assert_eq!(kept["keybinds"][0]["action"], "save-clip", "{kept}");
    let (status, bare) = server.call(Method::PUT, path, &alice, bind("K")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{bare}");
    let read = server.done(Method::GET, path, &alice, json!({})).await;
    assert_eq!(read["keybinds"][0]["combo"], "Ctrl+Alt+K", "{read}");
    assert_eq!(read["keybinds"][0]["global"], true, "{read}");
}

impl TestServer {
    async fn asks(&self, account: &Account, nonce: &str) -> (StatusCode, Value) {
        let body = json!({ "nonce": nonce });
        self.call(Method::POST, "/voice/agreements", account, body)
            .await
    }

    async fn sharing_room(&self, owner: &Account, guests: &[&Account]) -> (Snowflake, Snowflake) {
        let guild_id = self.guild(owner, guests).await;
        let lounge = self.voice_channel(owner, guild_id, "Salon").await;
        self.join(owner, guild_id, lounge).await;
        for guest in guests {
            self.join(guest, guild_id, lounge).await;
        }
        let shares = json!({ "self_stream": true, FLAG: true, "allow_voice_replay": true });
        self.done(Method::PATCH, "/voice/state", owner, shares)
            .await;
        (guild_id, lounge)
    }
}

fn people(data: &Value, field: &str) -> Vec<Option<Snowflake>> {
    data[field]
        .as_array()
        .expect("list of people")
        .iter()
        .map(JsonId::snowflake)
        .collect()
}

#[tokio::test]
async fn the_answer_about_the_agreements_never_passes_a_withdrawal_already_made() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    let (guild_id, lounge) = server.sharing_room(&alice, &[&bob]).await;
    let (mut bob_ws, ready) = server.connect(&bob).await;
    assert!(allowed(&seat_in(&ready, &alice)), "{ready}");

    let pool = &server.state.db.pool;
    let mut busy = Vec::new();
    for _ in 0..pool.options().get_max_connections() {
        busy.push(pool.acquire().await.expect("connection"));
    }
    let unseen = Snowflake::from_u64(77);
    let _ = server.state.events.send(GatewayEvent::channel(
        guild_id,
        unseen,
        "MESSAGE_CREATE",
        json!({ "guild_id": guild_id, "channel_id": unseen }),
    ));
    voice_state::apply_stream_clips(&server.state, alice.id, lounge, false, true);
    voice_state::apply_stream_clips(&server.state, alice.id, lounge, true, false);
    let seat = server.state.voice.get(bob.id).expect("a seat for bob");
    voice_state::tell_agreements(&server.state, bob.id, &seat, "clip-1".into());
    send(&mut bob_ws, json!({ "op": 1, "d": 1 })).await;
    loop {
        let frame = next_frame(&mut bob_ws).await;
        if frame["op"] == 11 {
            break;
        }
        assert!(frame["t"] != UPDATE && frame["t"] != AGREEMENTS, "{frame}");
    }
    drop(busy);

    let mut order = Vec::new();
    while order.len() < 3 {
        let frame = next_frame(&mut bob_ws).await;
        match frame["t"].as_str() {
            Some(UPDATE) => order.push(if allowed(&frame["d"]) {
                "granted"
            } else {
                "withdrawn"
            }),
            Some(AGREEMENTS) => order.push("answer"),
            _ => {}
        }
    }
    assert_eq!(order, ["withdrawn", "granted", "answer"]);
}

#[tokio::test]
async fn the_agreements_are_read_where_they_are_held_and_told_only_to_the_seat_that_asks() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    let carol = server.authenticate("register", "carol").await;
    let (status, outside) = server.asks(&bob, "clip-0").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outside}");

    let (_, lounge) = server.sharing_room(&alice, &[&bob, &carol]).await;
    let (mut bob_ws, _) = server.connect(&bob).await;
    let (mut carol_ws, _) = server.connect(&carol).await;
    for malformed in ["", "clip 1", "clip-é", &"n".repeat(65)] {
        let (status, refused) = server.asks(&bob, malformed).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{malformed:?} {refused}");
    }
    let phone = server.authenticate("login", "bob").await;
    let (status, elsewhere) = server.asks(&phone, "clip-1").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{elsewhere}");

    assert_eq!(server.asks(&bob, "clip-2").await.0, StatusCode::ACCEPTED);
    let told = dispatch_where(&mut bob_ws, AGREEMENTS, |_| true).await;
    assert_eq!(told["nonce"], "clip-2", "{told}");
    assert_eq!(told["channel_id"].snowflake(), Some(lounge), "{told}");
    assert_eq!(people(&told, "stream_clips"), [Some(alice.id)]);
    assert_eq!(people(&told, "voice_replay"), [Some(alice.id)]);

    server.allows(&alice, json!(false)).await;
    assert_eq!(server.asks(&bob, "clip-3").await.0, StatusCode::ACCEPTED);
    let after = dispatch_where(&mut bob_ws, AGREEMENTS, |_| true).await;
    assert!(people(&after, "stream_clips").is_empty(), "{after}");
    assert_eq!(people(&after, "voice_replay"), [Some(alice.id)]);

    let mut refused = None;
    for turn in 2..=CHANGES_PER_MINUTE {
        if turn % 50 == 0 || turn == CHANGES_PER_MINUTE {
            tokio::time::sleep(REFILL).await;
        }
        let (status, _) = server.asks(&bob, "clip-4").await;
        if status != StatusCode::ACCEPTED {
            refused = Some((turn, status));
            break;
        }
    }
    let limit = (CHANGES_PER_MINUTE, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused, Some(limit));

    let deadline = tokio::time::Instant::now() + QUIET;
    while let Ok(Some(Ok(message))) = tokio::time::timeout_at(deadline, carol_ws.next()).await {
        if let Message::Text(text) = message {
            assert!(!text.contains(AGREEMENTS), "told to another person");
        }
    }
}

#[tokio::test]
async fn a_withdrawal_sent_with_a_new_share_is_seen_before_it_and_a_stop_wins_over_a_grant() {
    let server = spawn_server().await;
    let alice = server.authenticate("register", "alice").await;
    let bob = server.authenticate("register", "bob").await;
    let (status, outside) = server.allows(&alice, json!(false)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outside}");

    server.sharing_room(&alice, &[&bob]).await;
    let (mut heard, ready) = server.connect(&bob).await;
    assert!(allowed(&seat_in(&ready, &alice)), "{ready}");
    let patches = |body: Value| server.done(Method::PATCH, "/voice/state", &alice, body);

    let stopped = patches(json!({ "self_stream": false, FLAG: true })).await;
    assert!(!allowed(&stopped), "{stopped}");
    let stopped = dispatch_where(&mut heard, UPDATE, |data| data["self_stream"] == false).await;
    assert!(!allowed(&stopped), "{stopped}");

    let early = patches(json!({ FLAG: true })).await;
    assert!(allowed(&early), "{early}");
    assert!(allowed(&state_of(&mut heard, &alice).await));
    let shares = patches(json!({ "self_stream": true, FLAG: false })).await;
    assert!(!allowed(&shares), "{shares}");
    let first = state_of(&mut heard, &alice).await;
    assert!(!allowed(&first), "{first}");
    let second = state_of(&mut heard, &alice).await;
    assert!(
        second["self_stream"] == true && !allowed(&second),
        "{second}"
    );
}
