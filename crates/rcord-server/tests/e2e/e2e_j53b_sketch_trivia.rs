use crate::common;
use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::activity::QUIZ_IMPORT_MAX_BYTES;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::activities::games::bots::stockfish::{EngineCommand, Stockfish};
use rcord_server::activities::games::bots::BotService;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::gateway::activities;
use rcord_server::state::AppState;
use reqwest::header::AUTHORIZATION;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j53b correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(15);
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const OP_ACTIVITY_ACTION: u64 = 15;
const SKETCH: &str = "rcord:sketch";
const TRIVIA: &str = "rcord:trivia";
const CHESS: &str = "rcord:chess";
const CONNECT4: &str = "rcord:connect4";
const GAME_IN_PROGRESS: i64 = 40122;
const GAME_STATE: &str = "ACTIVITY_GAME_STATE";
const REJECTED: &str = "ACTIVITY_REJECTED";
const WORDS: &str = "zorglub, kwyjibo, flibustier";
const STROKE_POINTS: usize = 256;
const OPS_PER_BATCH: usize = 4;
const DRAW_BATCHES: usize = 29;
const BATCH_BURST: usize = 9;
const DOUBLE_VAR: &str = "RCORD_UCI_DOUBLE";
const LOG_VAR: &str = "RCORD_UCI_LOG";
const DOUBLE_TEST: &str = "e2e_j53b_sketch_trivia::uci_double";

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
}

struct Account {
    token: String,
    id: Snowflake,
}

struct Peer {
    socket: Socket,
    log: Vec<String>,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j53b-unused");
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

async fn spawn_server(engines: Option<BotService>) -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    if let Some(engines) = engines {
        state.engines = Arc::new(engines);
        state.activities.set_engines(state.engines.engines());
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
    tokio::spawn(activities::run(state));
    TestServer {
        http: format!("http://{addr}"),
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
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

    async fn upload_quiz(
        &self,
        session_id: Snowflake,
        account: &Account,
        body: Vec<u8>,
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .put(self.url(&format!("/activities/{session_id}/quiz")))
            .header(AUTHORIZATION, format!("Bearer {}", account.token))
            .body(body)
            .send()
            .await
            .expect("quiz upload");
        let status = response.status();
        let text = response.text().await.expect("quiz body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn text_channel(&self, owner: &Account, guests: &[&Account]) -> Snowflake {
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

    async fn join(&self, session_id: Snowflake, account: &Account, role: &str) {
        let (status, body) = self
            .post(
                &format!("/activities/{session_id}/join"),
                account,
                json!({ "role": role }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn connect(&self, account: &Account) -> Peer {
        let (socket, _) = connect_async(&self.gateway).await.expect("gateway upgrade");
        let mut peer = Peer {
            socket,
            log: Vec::new(),
        };
        assert_eq!(peer.next_frame().await["op"], OP_HELLO);
        peer.send_op(OP_IDENTIFY, json!({ "token": account.token }))
            .await;
        peer.dispatch_where("READY", |_| true).await;
        peer
    }

    async fn result(&self, result_id: Snowflake, account: &Account) -> Value {
        let (status, shown) = self
            .get(&format!("/activities/results/{result_id}"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "{shown}");
        shown["result"].clone()
    }
}

impl Peer {
    async fn next_frame(&mut self) -> Value {
        loop {
            let message = tokio::time::timeout(FRAME_TIMEOUT, self.socket.next())
                .await
                .expect("gateway activity before timeout")
                .and_then(Result::ok)
                .expect("gateway still open");
            if let Message::Text(text) = message {
                let text = text.to_string();
                let frame = serde_json::from_str(&text).expect("gateway json");
                self.log.push(text);
                return frame;
            }
        }
    }

    async fn dispatch_where(&mut self, event: &str, check: impl Fn(&Value) -> bool) -> Value {
        loop {
            let frame = self.next_frame().await;
            if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
                return frame["d"].clone();
            }
        }
    }

    async fn game_where(&mut self, check: impl Fn(&Value) -> bool) -> Value {
        self.dispatch_where(GAME_STATE, |data| check(&data["game"]))
            .await["game"]
            .clone()
    }

    async fn rejection(&mut self) -> Value {
        self.dispatch_where(REJECTED, |_| true).await
    }

    async fn quiet(&mut self, event: &str) -> bool {
        let deadline = tokio::time::Instant::now() + QUIET;
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return true;
            }
            match tokio::time::timeout(remaining, self.socket.next()).await {
                Err(_) => return true,
                Ok(Some(Ok(Message::Text(text)))) => {
                    let text = text.to_string();
                    let frame: Value = serde_json::from_str(&text).expect("gateway json");
                    self.log.push(text);
                    if frame["t"] == event {
                        return false;
                    }
                }
                Ok(Some(Ok(_))) => continue,
                Ok(_) => return true,
            }
        }
    }

    async fn drain(&mut self) {
        while let Ok(Some(Ok(message))) = tokio::time::timeout(QUIET, self.socket.next()).await {
            if let Message::Text(text) = message {
                self.log.push(text.to_string());
            }
        }
    }

    async fn send_op(&mut self, op: u64, data: Value) {
        let frame = json!({ "op": op, "d": data });
        self.socket
            .send(Message::Text(frame.to_string().into()))
            .await
            .expect("gateway send");
    }

    async fn act(&mut self, session_id: Snowflake, payload: Value) {
        self.send_op(
            OP_ACTIVITY_ACTION,
            json!({ "session_id": session_id, "payload": payload }),
        )
        .await;
    }

    async fn journal_until(&mut self, length: usize) -> Value {
        self.game_where(|game| {
            let from = game["journal"]["from"].as_u64().unwrap_or(0);
            let entries = game["journal"]["entries"].as_array().map_or(0, Vec::len);
            usize::try_from(from).unwrap_or(0) + entries >= length
        })
        .await
    }

    async fn result_card(&mut self, channel_id: Snowflake) -> Snowflake {
        let message = self
            .dispatch_where("MESSAGE_CREATE", |data| {
                data["channel_id"].snowflake() == Some(channel_id)
                    && data["content"]
                        .as_str()
                        .is_some_and(|content| content.starts_with("rcord://game/"))
            })
            .await;
        message["content"]
            .as_str()
            .and_then(|content| content.strip_prefix("rcord://game/"))
            .and_then(Snowflake::parse_decimal)
            .expect("result id")
    }

    fn seen(&self, needle: &str) -> bool {
        self.log.iter().any(|frame| frame.contains(needle))
    }
}

fn stroke(id: &str, salt: usize) -> Value {
    let points: Vec<[usize; 2]> = (0..STROKE_POINTS)
        .map(|index| [(index * 7 + salt) % 1_600, (index * 3 + salt) % 900])
        .collect();
    json!({ "kind": "stroke", "id": id, "tool": "pen", "color": "#112233", "width": 4, "points": points, "done": true })
}

fn entries_of(game: &Value) -> Vec<Value> {
    game["journal"]["entries"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn near(word: &str) -> String {
    let mut letters: Vec<char> = word.chars().collect();
    let last = letters.len() - 1;
    letters[last] = if letters[last] == 'q' { 'w' } else { 'q' };
    letters.into_iter().collect()
}

#[tokio::test]
async fn sketch_keeps_the_word_secret_resumes_a_full_canvas_and_posts_a_podium() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let channel_id = server.text_channel(&alice, &[&bob, &carol, &dave]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let mut carol_ws = server.connect(&carol).await;
    let mut dave_ws = server.connect(&dave).await;

    let session_id = server
        .launch(
            channel_id,
            &alice,
            SKETCH,
            json!({ "rounds": 2, "draw_s": 90, "hints": 0, "custom_only": true }),
        )
        .await;
    let lobby = alice_ws.game_where(|game| game["phase"] == "lobby").await;
    assert_eq!(lobby["kind"], "sketch");
    assert_eq!(lobby["options"]["custom_only"], true);
    server.join(session_id, &bob, "player").await;
    server.join(session_id, &carol, "player").await;
    server.join(session_id, &dave, "spectator").await;
    alice_ws
        .act(session_id, json!({ "type": "words", "words": WORDS }))
        .await;
    let ready = dave_ws
        .game_where(|game| game["options"]["custom_words"] == 3)
        .await;
    assert_eq!(ready["board"]["custom"], json!([]));
    bob_ws.act(session_id, json!({ "type": "start" })).await;
    assert_eq!(bob_ws.rejection().await["error"], "not_host");

    alice_ws.act(session_id, json!({ "type": "start" })).await;
    let choosing = alice_ws
        .game_where(|game| game["board"]["turn"]["stage"] == "choosing")
        .await;
    assert_eq!(
        choosing["board"]["turn"]["choices"]
            .as_array()
            .map(Vec::len),
        Some(3)
    );
    assert_eq!(
        choosing["board"]["turn"]["drawer"].snowflake(),
        Some(alice.id)
    );
    let guessing = bob_ws
        .game_where(|game| game["board"]["turn"]["stage"] == "choosing")
        .await;
    assert_eq!(guessing["board"]["turn"]["choices"], json!([]));
    bob_ws
        .act(session_id, json!({ "type": "choose", "index": 0 }))
        .await;
    assert_eq!(bob_ws.rejection().await["error"], "not_drawer");
    alice_ws
        .act(session_id, json!({ "type": "choose", "index": 0 }))
        .await;
    let drawing = alice_ws
        .game_where(|game| game["board"]["turn"]["stage"] == "drawing")
        .await;
    let word = drawing["board"]["turn"]["word"]
        .as_str()
        .expect("the drawer sees the word")
        .to_string();
    let hidden = carol_ws
        .game_where(|game| game["board"]["turn"]["stage"] == "drawing")
        .await;
    assert!(hidden["board"]["turn"]["word"].is_null());
    assert_eq!(
        hidden["board"]["turn"]["mask"].as_array().map(Vec::len),
        Some(word.chars().count())
    );

    for batch in 0..DRAW_BATCHES {
        if batch > 0 && batch % BATCH_BURST == 0 {
            for peer in [&mut alice_ws, &mut bob_ws, &mut carol_ws, &mut dave_ws] {
                peer.drain().await;
            }
            tokio::time::sleep(Duration::from_millis(1_100)).await;
        }
        let ops: Vec<Value> = (0..OPS_PER_BATCH)
            .map(|index| stroke(&format!("s{batch}-{index}"), batch * 13 + index))
            .collect();
        alice_ws
            .act(session_id, json!({ "type": "draw", "ops": ops }))
            .await;
    }
    let drawn = DRAW_BATCHES * OPS_PER_BATCH;
    alice_ws.drain().await;
    let live = dave_ws.journal_until(drawn).await;
    assert_eq!(live["delta"], true, "drawing travels as journal deltas");
    bob_ws.drain().await;
    carol_ws.drain().await;
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    alice_ws
        .act(
            session_id,
            json!({ "type": "draw", "ops": [stroke("over-1", 1), stroke("over-2", 2)] }),
        )
        .await;
    assert_eq!(alice_ws.rejection().await["error"], "canvas_full");

    let close = near(&word);
    bob_ws
        .act(session_id, json!({ "type": "guess", "text": close }))
        .await;
    let warmed = bob_ws.journal_until(drawn + 1).await;
    assert_eq!(
        entries_of(&warmed).last().map(|entry| entry["t"].clone()),
        Some(json!("close"))
    );
    let masked = carol_ws.journal_until(drawn + 1).await;
    assert_eq!(
        entries_of(&masked).last().map(|entry| entry["t"].clone()),
        Some(json!("hidden"))
    );
    bob_ws
        .act(
            session_id,
            json!({ "type": "guess", "text": "bonjour tout le monde" }),
        )
        .await;
    carol_ws.journal_until(drawn + 2).await;
    assert!(carol_ws.seen("bonjour tout le monde"));
    carol_ws
        .act(
            session_id,
            json!({ "type": "guess", "text": word.to_uppercase() }),
        )
        .await;
    let found = carol_ws
        .game_where(|game| game["board"]["turn"]["you_found"] == true)
        .await;
    assert_eq!(found["board"]["turn"]["word"], word.as_str());
    let others = dave_ws
        .game_where(|game| game["board"]["turn"]["found"].as_array().map(Vec::len) == Some(1))
        .await;
    assert!(others["board"]["turn"]["word"].is_null());
    carol_ws
        .act(
            session_id,
            json!({ "type": "guess", "text": "facile comme tout" }),
        )
        .await;
    alice_ws.journal_until(drawn + 4).await;
    assert!(alice_ws.seen("facile comme tout"));
    dave_ws.journal_until(drawn + 4).await;

    bob_ws.drain().await;
    let bob_before = std::mem::take(&mut bob_ws.log);
    bob_ws.socket.close(None).await.ok();
    let mut bob_ws = server.connect(&bob).await;
    bob_ws.act(session_id, json!({ "type": "sync" })).await;
    let resumed = bob_ws
        .game_where(|game| game["journal"]["from"] == 0 && entries_of(game).len() >= drawn + 4)
        .await;
    let entries = entries_of(&resumed);
    let ops = entries.iter().filter(|entry| entry["t"] == "op").count();
    assert_eq!(ops, drawn, "the whole canvas comes back");
    assert_eq!(entries[drawn]["t"], "close");
    assert_eq!(entries[drawn + 3]["t"], "hidden");
    assert!(
        resumed.to_string().len() > 200_000,
        "a near-full canvas fits in one frame"
    );
    assert_eq!(
        resumed["board"]["turn"]["points"],
        DRAW_BATCHES * OPS_PER_BATCH * STROKE_POINTS
    );

    bob_ws.drain().await;
    dave_ws.drain().await;
    carol_ws.drain().await;
    let bob_frames: Vec<String> = bob_before
        .iter()
        .chain(bob_ws.log.iter())
        .cloned()
        .collect();
    let dave_frames = dave_ws.log.clone();
    for (name, frames) in [("bob", &bob_frames), ("dave", &dave_frames)] {
        let seen = |needle: &str| frames.iter().any(|frame| frame.contains(needle));
        assert!(!seen(&word), "{name} saw the word");
        assert!(!seen(&word.to_uppercase()), "{name} saw the winning guess");
        assert!(!seen("facile comme tout"), "{name} saw the finders chat");
    }
    assert!(
        bob_before.iter().any(|frame| frame.contains(&close)),
        "bob sees his own close guess"
    );
    assert!(!carol_ws.seen(&close), "carol saw a close guess");
    assert!(!dave_ws.seen(&close), "dave saw a close guess");

    bob_ws
        .act(session_id, json!({ "type": "guess", "text": word }))
        .await;
    let recap = dave_ws
        .game_where(|game| game["board"]["turn"]["stage"] == "recap")
        .await;
    assert_eq!(recap["board"]["turn"]["word"], word.as_str());
    assert_eq!(recap["board"]["turn"]["ended"], "all_found");
    let ranking = recap["board"]["ranking"]
        .as_array()
        .cloned()
        .expect("ranking");
    assert_eq!(ranking[0]["user_id"].snowflake(), Some(carol.id));
    assert!(recap["board"]["turn"]["drawer_points"]
        .as_u64()
        .is_some_and(|points| points > 0));

    alice_ws.act(session_id, json!({ "type": "stop" })).await;
    let over = dave_ws
        .game_where(|game| game["phase"] == "match_over")
        .await;
    assert_eq!(over["board"]["words"][0]["word"], word.as_str());
    let result_id = dave_ws.result_card(channel_id).await;
    let result = server.result(result_id, &dave).await;
    assert_eq!(result["activity_id"], SKETCH);
    assert_eq!(result["summary"]["kind"], "sketch");
    assert_eq!(
        result["summary"]["ranking"].as_array().map(Vec::len),
        Some(3)
    );
    assert_eq!(
        result["summary"]["ranking"][0]["user_id"].snowflake(),
        Some(carol.id)
    );
}

fn quiz_file() -> Value {
    let questions: Vec<Value> = (1..=3)
        .map(|number| {
            json!({
                "question": format!("Question piège numéro {number} ?"),
                "choices": [format!("Faux {number}a"), format!("Bonne réponse {number}"), format!("Faux {number}b"), format!("Faux {number}c")],
                "answer": 1,
                "explanation": format!("Explication cachée {number}"),
                "source": format!("Source cachée {number}"),
            })
        })
        .collect();
    json!({ "title": "Quiz du salon", "questions": questions })
}

fn question_number(game: &Value) -> usize {
    game["board"]["question"]["text"]
        .as_str()
        .and_then(|text| text.chars().find(char::is_ascii_digit))
        .and_then(|digit| digit.to_digit(10))
        .and_then(|digit| usize::try_from(digit).ok())
        .expect("a numbered question")
}

fn right_index(game: &Value) -> usize {
    game["board"]["question"]["choices"]
        .as_array()
        .and_then(|choices| {
            choices.iter().position(|choice| {
                choice
                    .as_str()
                    .is_some_and(|text| text.starts_with("Bonne réponse"))
            })
        })
        .expect("the right choice is shown")
}

#[tokio::test]
async fn a_quiz_import_is_validated_then_played_by_three_with_the_answer_kept_until_the_reveal() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let channel_id = server.text_channel(&alice, &[&bob, &carol, &dave]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let mut carol_ws = server.connect(&carol).await;
    let mut dave_ws = server.connect(&dave).await;
    let session_id = server
        .launch(
            channel_id,
            &alice,
            TRIVIA,
            json!({ "count": 5, "answer_s": 20 }),
        )
        .await;
    let lobby = alice_ws.game_where(|game| game["phase"] == "lobby").await;
    assert_eq!(lobby["kind"], "trivia");
    assert_eq!(
        lobby["board"]["categories"].as_array().map(Vec::len),
        Some(6)
    );
    server.join(session_id, &bob, "player").await;
    server.join(session_id, &carol, "player").await;
    server.join(session_id, &dave, "spectator").await;

    let valid = quiz_file().to_string().into_bytes();
    let (status, _) = server.upload_quiz(session_id, &bob, valid.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let mut broken = quiz_file();
    broken["questions"][1]["choices"] = json!(["a", "b", "c"]);
    let (status, body) = server
        .upload_quiz(session_id, &alice, broken.to_string().into_bytes())
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["message"], "choices@2");
    let mut tagged = quiz_file();
    tagged["questions"][2]["question"] = json!("<script>alert(1)</script>");
    let (status, body) = server
        .upload_quiz(session_id, &alice, tagged.to_string().into_bytes())
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["message"], "html@3");
    let (status, body) = server
        .upload_quiz(session_id, &alice, vec![0xff, 0xfe, b'{'])
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["message"], "utf8");
    let (status, _) = server
        .upload_quiz(session_id, &alice, vec![b' '; QUIZ_IMPORT_MAX_BYTES + 64])
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, body) = server.upload_quiz(session_id, &alice, valid.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "title": "Quiz du salon", "count": 3 }));
    let imported = dave_ws
        .game_where(|game| game["options"]["import"]["count"] == 3)
        .await;
    assert_eq!(imported["options"]["source"], "import");
    for peer in [&bob_ws, &carol_ws, &dave_ws] {
        assert!(
            !peer.seen("Question piège"),
            "imported questions stay on the server"
        );
    }

    alice_ws.act(session_id, json!({ "type": "start" })).await;
    let mut open = alice_ws
        .game_where(|game| game["phase"] == "playing" && game["board"]["stage"] == "question")
        .await;
    let (status, body) = server.upload_quiz(session_id, &alice, valid).await;
    assert_ne!(status, StatusCode::OK);
    assert_eq!(body["code"], GAME_IN_PROGRESS);
    let mut asked = 0;
    loop {
        asked += 1;
        assert_eq!(open["board"]["question"]["number"], asked);
        let number = question_number(&open);
        let right = right_index(&open);
        assert_eq!(open["board"]["title"], "Quiz du salon");
        alice_ws
            .act(session_id, json!({ "type": "answer", "choice": right }))
            .await;
        bob_ws
            .act(
                session_id,
                json!({ "type": "answer", "choice": (right + 1) % 4 }),
            )
            .await;
        let counted = dave_ws
            .game_where(|game| game["board"]["question"]["answered"] == 2)
            .await;
        assert!(counted["board"]["question"]["reveal"].is_null());
        dave_ws
            .act(session_id, json!({ "type": "answer", "choice": right }))
            .await;
        let refused = dave_ws.rejection().await;
        assert_eq!(refused["reason"], "game");
        assert_eq!(refused["error"], "not_a_player");
        bob_ws
            .act(session_id, json!({ "type": "answer", "choice": right }))
            .await;
        assert_eq!(bob_ws.rejection().await["error"], "already_answered");
        if asked == 2 {
            carol_ws.socket.close(None).await.ok();
            carol_ws = server.connect(&carol).await;
            carol_ws.act(session_id, json!({ "type": "sync" })).await;
            let resumed = carol_ws
                .game_where(|game| game["board"]["question"]["number"] == 2)
                .await;
            assert_eq!(resumed["board"]["stage"], "question");
            assert!(resumed["board"]["question"]["your_choice"].is_null());
            assert_eq!(resumed["board"]["question"]["answered"], 2);
        }
        for peer in [&mut alice_ws, &mut bob_ws, &mut carol_ws, &mut dave_ws] {
            peer.drain().await;
            assert!(!peer.seen(&format!("Explication cachée {number}")));
            assert!(!peer.seen(&format!("Source cachée {number}")));
        }
        carol_ws
            .act(session_id, json!({ "type": "answer", "choice": right }))
            .await;
        let revealed = dave_ws
            .game_where(|game| game["board"]["stage"] == "reveal")
            .await;
        assert_eq!(revealed["board"]["question"]["reveal"]["answer"], right);
        assert_eq!(
            revealed["board"]["question"]["reveal"]["explanation"],
            format!("Explication cachée {number}")
        );
        assert_eq!(
            revealed["board"]["question"]["reveal"]["source"],
            format!("Source cachée {number}")
        );
        assert_eq!(revealed["board"]["question"]["reveal"]["counts"][right], 2);
        if asked == 3 {
            break;
        }
        alice_ws.act(session_id, json!({ "type": "next" })).await;
        dave_ws
            .game_where(|game| game["board"]["stage"] == "standings")
            .await;
        alice_ws.act(session_id, json!({ "type": "next" })).await;
        let following = asked + 1;
        open = alice_ws
            .game_where(|game| {
                game["board"]["stage"] == "question"
                    && game["board"]["question"]["number"] == following
            })
            .await;
    }
    alice_ws.act(session_id, json!({ "type": "next" })).await;
    let over = dave_ws
        .game_where(|game| game["phase"] == "match_over")
        .await;
    let ranking = over["board"]["ranking"]
        .as_array()
        .cloned()
        .expect("ranking");
    assert_eq!(ranking[0]["user_id"].snowflake(), Some(alice.id));
    assert_eq!(ranking[0]["correct"], 3);
    assert_eq!(ranking[0]["best_streak"], 3);
    let bob_row = ranking
        .iter()
        .find(|row| row["user_id"].snowflake() == Some(bob.id))
        .expect("bob is ranked");
    assert_eq!(bob_row["correct"], 0);
    assert_eq!(over["board"]["review"]["count"], 3);
    let result_id = dave_ws.result_card(channel_id).await;
    let result = server.result(result_id, &dave).await;
    assert_eq!(result["activity_id"], TRIVIA);
    assert_eq!(result["summary"]["source"], "import");
    assert_eq!(result["summary"]["title"], "Quiz du salon");
    assert_eq!(result["summary"]["questions"], 3);
}

#[tokio::test]
async fn a_quiz_and_a_drawing_session_are_playable_alone() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let quiz_channel = server.text_channel(&alice, &[]).await;
    let sketch_channel = server.text_channel(&alice, &[]).await;
    let mut alice_ws = server.connect(&alice).await;

    let quiz = server
        .launch(
            quiz_channel,
            &alice,
            TRIVIA,
            json!({ "count": 5, "answer_s": 15 }),
        )
        .await;
    alice_ws.act(quiz, json!({ "type": "start" })).await;
    for number in 1..=5 {
        let open = alice_ws
            .game_where(|game| {
                game["board"]["stage"] == "question"
                    && game["board"]["question"]["number"] == number
            })
            .await;
        assert_eq!(open["board"]["solo"], true);
        alice_ws
            .act(quiz, json!({ "type": "answer", "choice": number % 4 }))
            .await;
        let revealed = alice_ws
            .game_where(|game| game["board"]["stage"] == "reveal")
            .await;
        assert!(
            revealed["board"]["deadline_ms"].is_null(),
            "a solo reveal waits for the player"
        );
        assert!(revealed["board"]["question"]["reveal"]["explanation"].is_string());
        alice_ws.act(quiz, json!({ "type": "next" })).await;
    }
    alice_ws
        .game_where(|game| game["phase"] == "match_over")
        .await;
    let result_id = alice_ws.result_card(quiz_channel).await;
    let result = server.result(result_id, &alice).await;
    assert_eq!(result["summary"]["solo"], true);
    assert_eq!(result["summary"]["ranking"][0]["answered"], 5);

    let sketch = server
        .launch(sketch_channel, &alice, SKETCH, json!({ "solo_s": 0 }))
        .await;
    alice_ws.act(sketch, json!({ "type": "start" })).await;
    let choosing = alice_ws
        .game_where(|game| game["board"]["turn"]["stage"] == "choosing")
        .await;
    assert_eq!(choosing["board"]["solo"], true);
    alice_ws
        .act(sketch, json!({ "type": "choose", "index": 1 }))
        .await;
    let drawing = alice_ws
        .game_where(|game| game["board"]["turn"]["stage"] == "drawing")
        .await;
    assert!(
        drawing["board"]["turn"]["deadline_ms"].is_null(),
        "an untimed session"
    );
    alice_ws
        .act(
            sketch,
            json!({ "type": "draw", "ops": [stroke("solo", 3)] }),
        )
        .await;
    alice_ws.journal_until(1).await;
    alice_ws
        .act(sketch, json!({ "type": "guess", "text": "chat" }))
        .await;
    assert_eq!(alice_ws.rejection().await["error"], "wrong_phase");
    alice_ws.act(sketch, json!({ "type": "finish" })).await;
    let recap = alice_ws
        .game_where(|game| game["board"]["turn"]["stage"] == "recap")
        .await;
    assert_eq!(recap["board"]["turn"]["ended"], "finished");
    alice_ws.act(sketch, json!({ "type": "next" })).await;
    alice_ws
        .game_where(|game| {
            game["board"]["turn"]["stage"] == "choosing" && game["board"]["turn"]["number"] == 2
        })
        .await;
    alice_ws.act(sketch, json!({ "type": "stop" })).await;
    alice_ws
        .game_where(|game| game["phase"] == "match_over")
        .await;
    assert!(
        alice_ws.quiet("MESSAGE_CREATE").await,
        "a training session posts no card"
    );
}

#[tokio::test]
async fn chess_and_connect_four_can_be_played_alone_against_the_house_bots() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let novice_channel = server.text_channel(&alice, &[]).await;
    let beginner_channel = server.text_channel(&alice, &[]).await;
    let connect_channel = server.text_channel(&alice, &[]).await;
    let mut alice_ws = server.connect(&alice).await;

    let novice = server
        .launch(
            novice_channel,
            &alice,
            CHESS,
            json!({ "opening": "host", "bot": "800", "rules": { "base_s": 300, "increment_s": 0 } }),
        )
        .await;
    let lobby = alice_ws.game_where(|game| game["phase"] == "lobby").await;
    let levels = lobby["bot_levels"].as_array().cloned().expect("bot levels");
    assert_eq!(levels.len(), 7);
    for level in &levels {
        let house = level["engine"] == "house";
        assert_eq!(level["available"], house, "{level}");
        if !house {
            assert_eq!(level["note"], "stockfish_missing");
        }
    }
    alice_ws
        .act(
            novice,
            json!({ "type": "configure", "options": { "bot": "1800" } }),
        )
        .await;
    assert_eq!(alice_ws.rejection().await["error"], "bot_unavailable");
    alice_ws.act(novice, json!({ "type": "start" })).await;
    let started = alice_ws.game_where(|game| game["phase"] == "playing").await;
    assert_eq!(started["bot"]["label"], "Bot rcord (800 Elo)");
    assert_eq!(started["bot"]["seat"], 1);
    alice_ws
        .act(novice, json!({ "type": "move", "uci": "e2e4" }))
        .await;
    let answered = alice_ws
        .game_where(|game| game["board"]["plies"] == 2)
        .await;
    assert_eq!(answered["board"]["turn"], "white");
    assert_eq!(answered["thinking"], false);
    let (status, pgn) = server
        .get(&format!("/activities/{novice}/pgn"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{pgn}");
    let text = pgn["pgn"].as_str().expect("pgn");
    assert!(text.contains("[Black \"Bot rcord (800 Elo)\"]"), "{text}");
    assert!(text.contains("[White \"alice\"]"), "{text}");
    alice_ws.act(novice, json!({ "type": "resign" })).await;
    alice_ws
        .game_where(|game| game["phase"] == "match_over")
        .await;
    let result_id = alice_ws.result_card(novice_channel).await;
    let result = server.result(result_id, &alice).await;
    assert_eq!(result["summary"]["bot"]["label"], "Bot rcord (800 Elo)");
    assert!(result["summary"]["pgn"]
        .as_str()
        .is_some_and(|pgn| pgn.contains("Bot rcord (800 Elo)")));

    let beginner = server
        .launch(
            beginner_channel,
            &alice,
            CHESS,
            json!({ "opening": "guest", "bot": "400", "rules": { "base_s": 300, "increment_s": 0 } }),
        )
        .await;
    alice_ws.act(beginner, json!({ "type": "start" })).await;
    let opened = alice_ws
        .game_where(|game| game["board"]["plies"] == 1)
        .await;
    assert_eq!(opened["board"]["turn"], "black", "the bot opens as white");
    let legal = opened["board"]["legal"]
        .as_array()
        .and_then(|legal| legal.first())
        .and_then(Value::as_str)
        .expect("a legal reply")
        .to_string();
    alice_ws
        .act(beginner, json!({ "type": "move", "uci": legal }))
        .await;
    alice_ws
        .game_where(|game| game["board"]["plies"] == 3)
        .await;

    let connect = server
        .launch(
            connect_channel,
            &alice,
            CONNECT4,
            json!({ "opening": "host", "bot": "master", "rules": { "turn_s": 30 } }),
        )
        .await;
    let lobby = alice_ws
        .game_where(|game| game["kind"] == "connect4" && game["phase"] == "lobby")
        .await;
    assert_eq!(lobby["bot_levels"].as_array().map(Vec::len), Some(4));
    alice_ws.act(connect, json!({ "type": "start" })).await;
    alice_ws
        .act(connect, json!({ "type": "drop", "column": 3 }))
        .await;
    let replied = alice_ws
        .game_where(|game| game["kind"] == "connect4" && game["board"]["moves"] == 2)
        .await;
    assert_eq!(replied["bot"]["label"], "Bot rcord (Maître)");
    assert_eq!(replied["board"]["turn"], 0);
}

fn double(mode: &str, log: &Path) -> EngineCommand {
    let exe = std::env::current_exe().expect("test binary");
    EngineCommand::new(exe)
        .arg(DOUBLE_TEST)
        .arg("--exact")
        .arg("--nocapture")
        .arg("--test-threads=1")
        .env(DOUBLE_VAR, mode)
        .env(LOG_VAR, log.display().to_string())
}

fn double_answers(mode: &str, line: &str) -> Vec<String> {
    let reply = mode.split(':').nth(1).unwrap_or("e7e5");
    match line.split_whitespace().next().unwrap_or("") {
        "uci" => vec![
            "id name Double UCI".to_string(),
            "option name UCI_LimitStrength type check default false".to_string(),
            "option name UCI_Elo type spin default 1320 min 1320 max 3190".to_string(),
            "uciok".to_string(),
        ],
        "isready" => vec!["readyok".to_string()],
        "go" => vec![
            format!("info depth 5 score cp 30 pv {reply}"),
            format!("bestmove {reply}"),
        ],
        _ => Vec::new(),
    }
}

#[test]
fn uci_double() {
    let Ok(mode) = std::env::var(DOUBLE_VAR) else {
        return;
    };
    let log = std::env::var(LOG_VAR).ok();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            break;
        };
        if let Some(path) = &log {
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(file, "{line}");
            }
        }
        if line.trim() == "quit" {
            break;
        }
        for answer in double_answers(&mode, line.trim()) {
            let _ = writeln!(out, "{answer}");
        }
        let _ = out.flush();
    }
    std::process::exit(0);
}

#[tokio::test]
async fn a_stockfish_level_receives_only_the_fen_and_a_wrong_bestmove_ends_the_round() {
    let log: PathBuf = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("j53b-uci-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    let engine = Stockfish::probe(double("good:e7e5", &log))
        .await
        .expect("the UCI double answers the handshake");
    let server = spawn_server(Some(BotService::with_stockfish(engine))).await;
    let alice = server.register("alice").await;
    let channel_id = server.text_channel(&alice, &[]).await;
    let mut alice_ws = server.connect(&alice).await;
    let session_id = server
        .launch(
            channel_id,
            &alice,
            CHESS,
            json!({ "opening": "host", "bot": "1800", "rules": { "base_s": 300, "increment_s": 0 } }),
        )
        .await;
    let lobby = alice_ws.game_where(|game| game["phase"] == "lobby").await;
    let levels = lobby["bot_levels"].as_array().cloned().expect("levels");
    assert!(
        levels.iter().all(|level| level["available"] == true),
        "{levels:?}"
    );
    alice_ws.act(session_id, json!({ "type": "start" })).await;
    alice_ws.game_where(|game| game["phase"] == "playing").await;
    alice_ws
        .act(session_id, json!({ "type": "move", "uci": "e2e4" }))
        .await;
    let answered = alice_ws
        .game_where(|game| game["board"]["plies"] == 2)
        .await;
    assert_eq!(
        answered["journal"]["entries"]
            .as_array()
            .and_then(|entries| entries.last())
            .map(|entry| entry["san"].clone()),
        Some(json!("e5"))
    );
    alice_ws
        .act(session_id, json!({ "type": "move", "uci": "g1f3" }))
        .await;
    let failed = alice_ws
        .game_where(|game| {
            game["rounds"]
                .as_array()
                .is_some_and(|rounds| !rounds.is_empty())
        })
        .await;
    assert_eq!(failed["rounds"][0]["reason"], "engine_failure");
    assert_eq!(failed["rounds"][0]["aborted"], true);
    assert_eq!(
        failed["board"]["plies"], 3,
        "the illegal bestmove was never played"
    );
    assert!(
        alice_ws.quiet("MESSAGE_CREATE").await,
        "an engine failure posts no card"
    );

    let text = std::fs::read_to_string(&log).expect("the double logged its input");
    let _ = std::fs::remove_file(&log);
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines.contains(&"setoption name UCI_LimitStrength value true"),
        "{text}"
    );
    assert!(
        lines.contains(&"setoption name UCI_Elo value 1800"),
        "{text}"
    );
    assert!(lines.contains(&"setoption name Threads value 1"), "{text}");
    assert!(lines.contains(&"setoption name Hash value 16"), "{text}");
    let positions: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("position fen "))
        .collect();
    assert_eq!(
        positions.len(),
        3,
        "one search, then a retry, then nothing: {text}"
    );
    assert!(
        positions[0].starts_with("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq "),
        "{text}"
    );
    for fen in &positions {
        assert_eq!(fen.split(' ').count(), 6, "{fen}");
        assert!(fen
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '/' | ' ' | '-')));
    }
    for line in lines.iter().filter(|line| line.starts_with("go ")) {
        let movetime: u64 = line
            .strip_prefix("go movetime ")
            .and_then(|value| value.parse().ok())
            .expect("a movetime search");
        assert!((50..=500).contains(&movetime), "{line}");
    }
    assert!(
        lines.iter().all(|line| !line.contains("startpos")),
        "{text}"
    );
}
