use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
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
    *state.ids.lock().await = SnowflakeGenerator::new(crate::common::next_worker());
    let app = rcord_server::app::router(state);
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
    server
        .done(
            Method::POST,
            "/voice/join",
            &alice,
            json!({ "dm_id": dm_id }),
        )
        .await;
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
