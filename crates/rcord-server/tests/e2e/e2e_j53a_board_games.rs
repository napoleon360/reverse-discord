use crate::common;
use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::activity::ACTIVITY_PAYLOAD_MAX_BYTES;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::gateway::activities::{self, ActivityHub};
use rcord_server::state::AppState;
use reqwest::header::AUTHORIZATION;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j53a correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_RESUME: u64 = 6;
const OP_HELLO: u64 = 10;
const OP_ACTIVITY_ACTION: u64 = 15;
const OP_ACTIVITY_STATE_PATCH: u64 = 16;
const CONNECT4: &str = "rcord:connect4";
const CHESS: &str = "rcord:chess";
const FULL: i64 = 40116;
const GAME_IN_PROGRESS: i64 = 40122;
const GAME_STATE: &str = "ACTIVITY_GAME_STATE";
const REJECTED: &str = "ACTIVITY_REJECTED";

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
    state: AppState,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j53a-unused");
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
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

async fn spawn_server() -> TestServer {
    spawn_server_with(None).await
}

async fn spawn_server_with(grace: Option<Duration>) -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    if let Some(grace) = grace {
        state.activities = Arc::new(ActivityHub::with_grace(grace));
    }
    *state.ids.lock().await = SnowflakeGenerator::new(common::next_worker());
    let app = rcord_server::app::router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    let addr = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    tokio::spawn(activities::run(state.clone()));
    TestServer {
        http: format!("http://{addr}"),
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        state,
    }
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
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
            .request(method, self.url(path))
            .header(AUTHORIZATION, format!("Bearer {}", account.token));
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

    async fn guild_with_text(&self, owner: &Account, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": "Jeux" })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for guest in guests {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK);
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].snowflake())
            .expect("a text channel")
    }

    async fn voice_room(&self, owner: &Account, guests: &[&Account]) -> (Snowflake, Snowflake) {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Vocal" }))
            .await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for guest in guests {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK);
        let voice = channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .and_then(|channel| channel["id"].snowflake())
            .expect("a voice channel");
        for account in std::iter::once(owner).chain(guests.iter().copied()) {
            let (status, body) = self
                .post(
                    "/voice/join",
                    account,
                    json!({ "guild_id": guild_id, "channel_id": voice }),
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
        }
        (guild_id, voice)
    }

    async fn launch(
        &self,
        channel_id: Snowflake,
        host: &Account,
        activity: &str,
        settings: Value,
    ) -> Snowflake {
        let (status, launched) = self
            .post(
                &format!("/channels/{channel_id}/activities"),
                host,
                json!({ "activity_id": activity, "settings": settings }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{launched}");
        launched["session"]["session_id"]
            .snowflake()
            .expect("session id")
    }

    async fn join(
        &self,
        session_id: Snowflake,
        account: &Account,
        role: &str,
    ) -> (StatusCode, Value) {
        self.post(
            &format!("/activities/{session_id}/join"),
            account,
            json!({ "role": role }),
        )
        .await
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

async fn frame_where(socket: &mut Socket, event: &str, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
            return frame;
        }
    }
}

async fn dispatch_where(socket: &mut Socket, event: &str, check: impl Fn(&Value) -> bool) -> Value {
    frame_where(socket, event, check).await["d"].clone()
}

async fn game_where(socket: &mut Socket, check: impl Fn(&Value) -> bool) -> Value {
    dispatch_where(socket, GAME_STATE, |data| check(&data["game"])).await["game"].clone()
}

async fn quiet(socket: &mut Socket, events: &[&str]) -> bool {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return true;
        }
        match tokio::time::timeout(remaining, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if events.iter().any(|event| frame["t"] == *event) {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(_) => return true,
        }
    }
}

async fn send_op(socket: &mut Socket, op: u64, data: Value) {
    let frame = json!({ "op": op, "d": data });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("gateway send");
}

async fn act(socket: &mut Socket, session_id: Snowflake, payload: Value) {
    send_op(
        socket,
        OP_ACTIVITY_ACTION,
        json!({ "session_id": session_id, "payload": payload }),
    )
    .await;
}

async fn connect_ready(server: &TestServer, account: &Account) -> (Socket, String) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    let session_id = ready["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    (socket, session_id)
}

fn journal_len(game: &Value) -> usize {
    game["journal"]["entries"].as_array().map_or(0, Vec::len)
}

async fn rejection(socket: &mut Socket) -> Value {
    dispatch_where(socket, REJECTED, |_| true).await
}

async fn result_card(socket: &mut Socket, channel_id: Snowflake) -> (Snowflake, Value) {
    let message = dispatch_where(socket, "MESSAGE_CREATE", |data| {
        data["channel_id"].snowflake() == Some(channel_id)
            && data["content"]
                .as_str()
                .is_some_and(|content| content.starts_with("rcord://game/"))
    })
    .await;
    let result_id = message["content"]
        .as_str()
        .and_then(|content| content.strip_prefix("rcord://game/"))
        .and_then(Snowflake::parse_decimal)
        .expect("result id");
    (result_id, message)
}

#[tokio::test]
async fn connect_four_is_played_to_a_win_watched_live_scored_in_the_channel_and_rematched() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let erin = server.register("erin").await;
    let channel_id = server.guild_with_text(&alice, &[&bob, &carol]).await;
    let (mut alice_ws, _) = connect_ready(&server, &alice).await;
    let (mut bob_ws, _) = connect_ready(&server, &bob).await;
    let (mut carol_ws, _) = connect_ready(&server, &carol).await;

    let session_id = server
        .launch(
            channel_id,
            &alice,
            CONNECT4,
            json!({ "series": "single", "opening": "host", "rules": { "turn_s": 30 } }),
        )
        .await;
    let lobby = game_where(&mut alice_ws, |game| game["phase"] == "lobby").await;
    assert_eq!(lobby["kind"], "connect4");
    assert_eq!(lobby["options"]["rules"]["turn_s"], 30);
    let (status, joined) = server.join(session_id, &bob, "player").await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, watching) = server.join(session_id, &carol, "spectator").await;
    assert_eq!(status, StatusCode::OK, "{watching}");
    let seen = game_where(&mut carol_ws, |game| game["phase"] == "lobby").await;
    assert!(seen["you"].is_null(), "a spectator has no seat");

    act(&mut bob_ws, session_id, json!({ "type": "start" })).await;
    let refused = rejection(&mut bob_ws).await;
    assert_eq!(refused["reason"], "game");
    assert_eq!(refused["error"], "not_host");

    act(&mut alice_ws, session_id, json!({ "type": "start" })).await;
    for socket in [&mut alice_ws, &mut bob_ws, &mut carol_ws] {
        let started = game_where(socket, |game| game["phase"] == "playing").await;
        assert_eq!(started["starter"], 0);
        assert_eq!(started["board"]["turn"], 0);
        assert_eq!(
            started["board"]["timer_ms"].as_u64().map(|ms| ms > 25_000),
            Some(true)
        );
    }
    act(
        &mut bob_ws,
        session_id,
        json!({ "type": "drop", "column": 3 }),
    )
    .await;
    assert_eq!(rejection(&mut bob_ws).await["error"], "not_your_turn");
    act(
        &mut carol_ws,
        session_id,
        json!({ "type": "drop", "column": 3 }),
    )
    .await;
    assert_eq!(rejection(&mut carol_ws).await["error"], "not_a_player");

    let plays = [(0, 0), (1, 6), (0, 1), (1, 6), (0, 2), (1, 6), (0, 3)];
    let mut over = Value::Null;
    for (index, (seat, column)) in plays.into_iter().enumerate() {
        let socket = if seat == 0 {
            &mut alice_ws
        } else {
            &mut bob_ws
        };
        act(
            socket,
            session_id,
            json!({ "type": "drop", "column": column }),
        )
        .await;
        let landed = game_where(&mut carol_ws, |game| game["board"]["moves"] == index + 1).await;
        assert_eq!(journal_len(&landed), 1, "only the new disc travels");
        assert_eq!(landed["journal"]["entries"][0]["column"], column);
        over = landed;
    }
    assert_eq!(over["phase"], "match_over");
    assert_eq!(
        over["board"]["winning"],
        json!([[0, 0], [1, 0], [2, 0], [3, 0]])
    );
    assert_eq!(over["concluded"]["winner"], 0);
    assert_eq!(over["score"], json!([2, 0]));
    let (status, session) = server
        .get(&format!("/activities/{session_id}"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["session"]["state"], "finished");

    let (result_id, card) = result_card(&mut carol_ws, channel_id).await;
    assert_eq!(card["author_id"].snowflake(), Some(alice.id));
    let (status, shown) = server
        .get(&format!("/activities/results/{result_id}"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["live"], true);
    assert_eq!(shown["result"]["activity_id"], CONNECT4);
    assert_eq!(
        shown["result"]["summary"]["winner"].snowflake(),
        Some(alice.id)
    );
    assert_eq!(shown["result"]["summary"]["reason"], "four_in_a_row");
    assert_eq!(shown["result"]["summary"]["moves"], 7);
    let (status, hidden) = server
        .get(&format!("/activities/results/{result_id}"), &erin)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(hidden["result"].is_null(), "an outsider sees nothing");

    act(&mut bob_ws, session_id, json!({ "type": "rematch" })).await;
    let asked = game_where(&mut alice_ws, |game| {
        game["rematch"] == json!([false, true])
    })
    .await;
    assert_eq!(asked["phase"], "match_over");
    act(&mut alice_ws, session_id, json!({ "type": "rematch" })).await;
    let again = game_where(&mut carol_ws, |game| game["phase"] == "playing").await;
    assert_eq!(again["starter"], 1, "the rematch hands the first move over");
    assert_eq!(again["match"], 2);
    assert_eq!(again["score"], json!([0, 0]));
    assert_eq!(journal_len(&again), 0);
}

#[tokio::test]
async fn chess_is_played_to_mate_with_a_private_premove_a_resume_and_a_pgn() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let channel_id = server.guild_with_text(&alice, &[&bob, &carol]).await;
    let (mut alice_ws, alice_gateway) = connect_ready(&server, &alice).await;
    let (mut bob_ws, _) = connect_ready(&server, &bob).await;
    let (mut carol_ws, _) = connect_ready(&server, &carol).await;

    let session_id = server
        .launch(
            channel_id,
            &alice,
            CHESS,
            json!({ "opening": "host", "rules": { "base_s": 300, "increment_s": 2 } }),
        )
        .await;
    server.join(session_id, &bob, "player").await;
    server.join(session_id, &carol, "spectator").await;
    act(&mut alice_ws, session_id, json!({ "type": "start" })).await;
    let started = game_where(&mut bob_ws, |game| game["phase"] == "playing").await;
    assert_eq!(started["board"]["turn"], "white");
    assert_eq!(started["board"]["white"], 0);
    assert_eq!(started["board"]["legal"], json!([]), "black waits");
    assert_eq!(started["board"]["clock"]["white_ms"], 300_000);
    let mine = game_where(&mut alice_ws, |game| game["phase"] == "playing").await;
    assert_eq!(mine["board"]["legal"].as_array().map(Vec::len), Some(20));

    act(
        &mut alice_ws,
        session_id,
        json!({ "type": "move", "uci": "e2e4" }),
    )
    .await;
    game_where(&mut carol_ws, |game| journal_len(game) == 1).await;
    game_where(&mut bob_ws, |game| journal_len(game) == 1).await;
    game_where(&mut alice_ws, |game| journal_len(game) == 1).await;

    act(
        &mut alice_ws,
        session_id,
        json!({ "type": "premove", "uci": "f1c4" }),
    )
    .await;
    let queued = game_where(&mut alice_ws, |game| {
        game["board"]["premoves"] == json!(["f1c4"])
    })
    .await;
    assert_eq!(queued["board"]["turn"], "black");
    assert!(
        quiet(&mut bob_ws, &[GAME_STATE]).await,
        "the opponent hears nothing"
    );
    assert!(
        quiet(&mut carol_ws, &[GAME_STATE]).await,
        "the spectator hears nothing"
    );
    let (status, bob_view) = server.get("/activities/active", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!bob_view.to_string().contains("f1c4"), "{bob_view}");
    let (status, carol_view) = server.get("/activities/active", &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!carol_view.to_string().contains("f1c4"));
    let (status, alice_view) = server.get("/activities/active", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        alice_view["games"][0]["game"]["board"]["premoves"],
        json!(["f1c4"])
    );

    act(
        &mut bob_ws,
        session_id,
        json!({ "type": "move", "uci": "e7e5" }),
    )
    .await;
    let replied = game_where(&mut carol_ws, |game| {
        journal_len(game) >= 1 && game["board"]["plies"] == 3
    })
    .await;
    let entries = replied["journal"]["entries"].as_array().expect("entries");
    assert_eq!(
        entries.last().map(|entry| entry["san"].clone()),
        Some(json!("Bc4"))
    );
    assert_eq!(
        entries.last().map(|entry| entry["premove"].clone()),
        Some(json!(true))
    );
    let last_seq = frame_where(&mut alice_ws, GAME_STATE, |data| {
        data["game"]["board"]["plies"] == 3
    })
    .await["s"]
        .as_u64()
        .expect("sequence");

    let _ = alice_ws.close(None).await;
    drop(alice_ws);
    for _ in 0..100 {
        let lost = server
            .state
            .activities
            .get(session_id)
            .and_then(|session| {
                session
                    .participants
                    .iter()
                    .find(|seat| seat.user_id == alice.id)
                    .map(|seat| !seat.connected)
            })
            .unwrap_or(false);
        if lost {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    act(
        &mut bob_ws,
        session_id,
        json!({ "type": "move", "uci": "b8c6" }),
    )
    .await;
    game_where(&mut carol_ws, |game| game["board"]["plies"] == 4).await;

    let (mut resumed, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut resumed).await["op"], OP_HELLO);
    send_op(
        &mut resumed,
        OP_RESUME,
        json!({ "token": alice.token, "session_id": alice_gateway, "seq": last_seq }),
    )
    .await;
    dispatch_where(&mut resumed, "RESUMED", |_| true).await;
    let restored = game_where(&mut resumed, |game| {
        game["journal"]["from"] == 0 && journal_len(game) == 4
    })
    .await;
    let sans: Vec<&str> = restored["journal"]["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter_map(|entry| entry["san"].as_str())
        .collect();
    assert_eq!(sans, ["e4", "e5", "Bc4", "Nc6"]);
    assert_eq!(restored["board"]["turn"], "white");
    assert_eq!(restored["board"]["clock"]["running"], "white");
    assert!(restored["board"]["clock"]["white_ms"]
        .as_u64()
        .is_some_and(|ms| ms <= 302_000));
    assert_eq!(
        restored["board"]["legal"]
            .as_array()
            .map(|legal| legal.is_empty()),
        Some(false)
    );
    let mut alice_ws = resumed;

    let (status, pgn) = server
        .get(&format!("/activities/{session_id}/pgn"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{pgn}");
    let pgn = pgn["pgn"].as_str().expect("pgn text").to_string();
    assert!(
        pgn.contains("[White \"alice\"]") && pgn.contains("[Black \"bob\"]"),
        "{pgn}"
    );
    assert!(
        pgn.contains("[Result \"*\"]") && pgn.contains("[TimeControl \"300+2\"]"),
        "{pgn}"
    );

    act(
        &mut alice_ws,
        session_id,
        json!({ "type": "move", "uci": "d1h5" }),
    )
    .await;
    game_where(&mut bob_ws, |game| game["board"]["plies"] == 5).await;
    act(
        &mut bob_ws,
        session_id,
        json!({ "type": "move", "uci": "g8f6" }),
    )
    .await;
    game_where(&mut alice_ws, |game| game["board"]["plies"] == 6).await;
    act(
        &mut alice_ws,
        session_id,
        json!({ "type": "move", "uci": "h5f7" }),
    )
    .await;
    let mate = game_where(&mut carol_ws, |game| game["phase"] == "match_over").await;
    assert_eq!(mate["board"]["termination"], "checkmate");
    assert_eq!(mate["board"]["check"], "e8");
    assert_eq!(mate["concluded"]["winner"], 0);

    let (result_id, _) = result_card(&mut bob_ws, channel_id).await;
    let (status, shown) = server
        .get(&format!("/activities/results/{result_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let summary = &shown["result"]["summary"];
    assert_eq!(summary["reason"], "checkmate");
    assert_eq!(summary["winner"].snowflake(), Some(alice.id));
    let stored = summary["pgn"].as_str().expect("pgn kept with the result");
    assert!(stored.contains("[Result \"1-0\"]"), "{stored}");
    assert!(
        stored.contains("[Termination \"alice won by checkmate\"]"),
        "{stored}"
    );
    assert!(stored.contains("Qxf7#"), "{stored}");

    let (status, reloaded) = server.get("/activities/active", &bob).await;
    assert_eq!(status, StatusCode::OK);
    let game = &reloaded["games"][0]["game"];
    assert_eq!(game["phase"], "match_over");
    assert_eq!(journal_len(game), 7, "a reload gets the whole history");
}

#[tokio::test]
async fn a_table_in_a_voice_channel_posts_its_score_card_in_that_voice_channel() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let (_, voice) = server.voice_room(&alice, &[&bob]).await;
    let (mut alice_ws, _) = connect_ready(&server, &alice).await;
    let (mut bob_ws, _) = connect_ready(&server, &bob).await;

    let session_id = server
        .launch(
            voice,
            &alice,
            CONNECT4,
            json!({ "opening": "guest", "rules": { "turn_s": 0 } }),
        )
        .await;
    let (status, joined) = server.join(session_id, &bob, "player").await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    game_where(&mut alice_ws, |game| {
        game["phase"] == "lobby" && game["options"]["opening"] == "guest"
    })
    .await;
    act(&mut alice_ws, session_id, json!({ "type": "start" })).await;
    let started = game_where(&mut bob_ws, |game| game["phase"] == "playing").await;
    assert_eq!(started["board"]["turn"], 1, "the guest opens");
    act(&mut bob_ws, session_id, json!({ "type": "resign" })).await;
    let over = game_where(&mut alice_ws, |game| game["phase"] == "match_over").await;
    assert_eq!(over["concluded"]["winner"], 0);
    assert_eq!(over["concluded"]["reason"], "resignation");

    let (result_id, message) = result_card(&mut bob_ws, voice).await;
    assert_eq!(message["author_id"].snowflake(), Some(alice.id));
    let (status, history) = server
        .get(&format!("/channels/{voice}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert!(history.as_array().is_some_and(|messages| messages
        .iter()
        .any(|entry| entry["content"] == format!("rcord://game/{result_id}"))));
    let (status, card) = server
        .get(&format!("/activities/results/{result_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{card}");
    assert_eq!(card["live"], true);
    assert_eq!(card["result"]["channel_id"].snowflake(), Some(voice));
    assert_eq!(card["result"]["summary"]["reason"], "resignation");
    let (status, refused) = server
        .get(&format!("/activities/{session_id}/pgn"), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
}

#[tokio::test]
async fn a_game_session_refuses_tampering_and_scores_a_departure_as_abandon() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let channel_id = server.guild_with_text(&alice, &[&bob, &carol]).await;
    let (mut alice_ws, _) = connect_ready(&server, &alice).await;
    let (mut bob_ws, _) = connect_ready(&server, &bob).await;

    let session_id = server
        .launch(
            channel_id,
            &alice,
            CHESS,
            json!({ "opening": "guest", "rules": { "base_s": 0 } }),
        )
        .await;
    server.join(session_id, &bob, "player").await;
    let (status, refused) = server
        .call(
            Method::PATCH,
            &format!("/activities/{session_id}/settings"),
            &alice,
            Some(json!({ "settings": { "rules": { "base_s": 60 } } })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], GAME_IN_PROGRESS);

    send_op(
        &mut alice_ws,
        OP_ACTIVITY_STATE_PATCH,
        json!({ "session_id": session_id, "set": { "board": "forged" } }),
    )
    .await;
    let patch = rejection(&mut alice_ws).await;
    assert_eq!(patch["reason"], "game");

    act(
        &mut alice_ws,
        session_id,
        json!({ "type": "configure", "options": { "rules": { "base_s": 5 } } }),
    )
    .await;
    assert_eq!(rejection(&mut alice_ws).await["error"], "invalid_options");
    act(&mut alice_ws, session_id, json!({ "type": "configure", "options": { "opening": "guest", "rules": { "base_s": 0, "takeback": true } } })).await;
    let configured = game_where(&mut bob_ws, |game| {
        game["options"]["rules"]["takeback"] == true
    })
    .await;
    assert_eq!(configured["phase"], "lobby");
    let (status, session) = server.get(&format!("/activities/{session_id}"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(session["session"]["state"], "lobby");

    act(&mut alice_ws, session_id, json!({ "type": "start" })).await;
    let started = game_where(&mut bob_ws, |game| game["phase"] == "playing").await;
    assert_eq!(started["board"]["white"], 1, "the guest opens");
    assert_eq!(
        started["board"]["clock"],
        Value::Null,
        "no clock in a friendly game"
    );

    let (status, swap) = server.join(session_id, &bob, "spectator").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{swap}");
    assert_eq!(swap["code"], GAME_IN_PROGRESS);
    let (status, crowd) = server.join(session_id, &carol, "player").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{crowd}");
    assert_eq!(crowd["code"], FULL);

    act(
        &mut bob_ws,
        session_id,
        json!({ "type": "move", "uci": "e2e5" }),
    )
    .await;
    assert_eq!(rejection(&mut bob_ws).await["error"], "illegal_move");
    act(&mut bob_ws, session_id, json!({ "type": "move" })).await;
    assert_eq!(rejection(&mut bob_ws).await["error"], "malformed");
    act(&mut alice_ws, session_id, json!({ "type": "takeback" })).await;
    assert_eq!(rejection(&mut alice_ws).await["error"], "nothing_pending");
    act(
        &mut bob_ws,
        session_id,
        json!({ "type": "move", "pad": "x".repeat(ACTIVITY_PAYLOAD_MAX_BYTES) }),
    )
    .await;
    assert_eq!(rejection(&mut bob_ws).await["reason"], "payload_too_large");

    act(
        &mut bob_ws,
        session_id,
        json!({ "type": "move", "uci": "e2e4" }),
    )
    .await;
    game_where(&mut alice_ws, |game| game["board"]["plies"] == 1).await;
    act(&mut bob_ws, session_id, json!({ "type": "takeback" })).await;
    let asked = game_where(&mut alice_ws, |game| game["board"]["takeback"] == "white").await;
    assert_eq!(asked["board"]["plies"], 1);
    act(
        &mut alice_ws,
        session_id,
        json!({ "type": "takeback_accept" }),
    )
    .await;
    let undone = game_where(&mut bob_ws, |game| game["board"]["plies"] == 0).await;
    assert_eq!(undone["journal"]["from"], 0);
    assert_eq!(journal_len(&undone), 0);
    act(
        &mut bob_ws,
        session_id,
        json!({ "type": "move", "uci": "d2d4" }),
    )
    .await;
    game_where(&mut alice_ws, |game| game["board"]["plies"] == 1).await;

    let (status, left) = server
        .post(&format!("/activities/{session_id}/leave"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{left}");
    let abandoned = game_where(&mut alice_ws, |game| game["phase"] == "match_over").await;
    assert_eq!(abandoned["concluded"]["reason"], "abandon");
    assert_eq!(abandoned["concluded"]["winner"], 0, "the host keeps seat 0");
    let (result_id, _) = result_card(&mut alice_ws, channel_id).await;
    let (status, shown) = server
        .get(&format!("/activities/results/{result_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        shown["result"]["summary"]["winner"].snowflake(),
        Some(alice.id)
    );
    assert_eq!(shown["result"]["summary"]["reason"], "abandon");
}

fn seat_of(active: &Value, session_id: Snowflake, user: &Account) -> Option<Value> {
    active["sessions"]
        .as_array()?
        .iter()
        .find(|session| session["session_id"].snowflake() == Some(session_id))?["participants"]
        .as_array()?
        .iter()
        .find(|seat| seat["user_id"].snowflake() == Some(user.id))
        .cloned()
}

#[tokio::test]
async fn a_player_who_reloads_during_a_voice_game_keeps_the_seat_past_the_grace() {
    let server = spawn_server_with(Some(Duration::from_millis(500))).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let (guild_id, voice) = server.voice_room(&alice, &[&bob]).await;
    let (mut alice_ws, _) = connect_ready(&server, &alice).await;
    let (bob_ws, _) = connect_ready(&server, &bob).await;

    let session_id = server
        .launch(
            voice,
            &alice,
            CONNECT4,
            json!({ "opening": "host", "rules": { "turn_s": 0 } }),
        )
        .await;
    let (status, joined) = server.join(session_id, &bob, "player").await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    act(&mut alice_ws, session_id, json!({ "type": "start" })).await;
    game_where(&mut alice_ws, |game| game["phase"] == "playing").await;
    act(
        &mut alice_ws,
        session_id,
        json!({ "type": "drop", "column": 3 }),
    )
    .await;
    game_where(&mut alice_ws, |game| game["board"]["moves"] == 1).await;

    drop(bob_ws);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (mut bob_ws, _) = connect_ready(&server, &bob).await;
    let (status, reloaded) = server.get("/activities/active", &bob).await;
    assert_eq!(status, StatusCode::OK, "{reloaded}");
    let restored = reloaded["games"]
        .as_array()
        .and_then(|games| {
            games
                .iter()
                .find(|entry| entry["session_id"].snowflake() == Some(session_id))
        })
        .map(|entry| entry["game"].clone())
        .expect("the reloaded page reads its game");
    assert_eq!(restored["you"], 1, "{restored}");
    assert_eq!(restored["board"]["moves"], 1, "{restored}");
    tokio::time::sleep(Duration::from_millis(1_500)).await;

    let (status, active) = server.get("/activities/active", &bob).await;
    assert_eq!(status, StatusCode::OK, "{active}");
    let seat = seat_of(&active, session_id, &bob).expect("bob keeps his seat after the grace");
    assert_eq!(seat["role"], "player", "{seat}");
    assert_eq!(seat["connected"], true, "{seat}");
    let (_, seen) = server.get("/activities/active", &alice).await;
    assert_eq!(
        seat_of(&seen, session_id, &bob).map(|seat| seat["connected"].clone()),
        Some(json!(true)),
        "{seen}"
    );

    act(
        &mut bob_ws,
        session_id,
        json!({ "type": "drop", "column": 3 }),
    )
    .await;
    let after = game_where(&mut alice_ws, |game| game["board"]["moves"] == 2).await;
    assert_eq!(after["phase"], "playing", "{after}");

    let (status, left) = server
        .post(
            "/voice/join",
            &alice,
            json!({ "guild_id": guild_id, "channel_id": voice }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{left}");
    let (_, still) = server.get("/activities/active", &bob).await;
    assert_eq!(
        seat_of(&still, session_id, &bob).map(|seat| seat["connected"].clone()),
        Some(json!(true)),
        "a later voice event does not unseat a player who is out of the voice channel: {still}"
    );
}
