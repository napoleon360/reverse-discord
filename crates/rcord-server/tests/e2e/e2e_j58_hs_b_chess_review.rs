use crate::common;
use crate::common::{connect_async, GatewaySocket};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::activities::games::bots::stockfish::{EngineCommand, Stockfish};
use rcord_server::activities::games::bots::BotService;
use rcord_server::activities::games::chess::board::{Color, Kind, Position, Uci};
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
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
pub(crate) const PASSWORD: &str = "j58 hs-b correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const OP_ACTIVITY_ACTION: u64 = 15;
const CHESS: &str = "rcord:chess";
const GAME_STATE: &str = "ACTIVITY_GAME_STATE";
const REVIEW_UPDATE: &str = "CHESS_REVIEW_UPDATE";
const REVIEW_UNAVAILABLE: i64 = 40144;
const QUEUE_FULL: i64 = 40145;
const DOUBLE_VAR: &str = "RCORD_UCI_DOUBLE";
const LOG_VAR: &str = "RCORD_UCI_LOG";
const DOUBLE_TEST: &str = "e2e_j58_hs_b_chess_review::uci_double";
const MATING: i32 = 100_000;
const SCHOLAR: [(&str, bool); 7] = [
    ("e2e4", true),
    ("e7e5", false),
    ("f1c4", true),
    ("b8c6", false),
    ("d1h5", true),
    ("g8f6", false),
    ("h5f7", true),
];

pub(crate) trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

pub(crate) struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    pub(crate) state: AppState,
}

pub(crate) struct Account {
    pub(crate) token: String,
    pub(crate) id: Snowflake,
}

pub(crate) struct Peer {
    socket: GatewaySocket,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j58hsb-unused");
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

pub(crate) async fn spawn_server(engines: Option<BotService>) -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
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
    tokio::spawn(activities::run(state.clone()));
    TestServer {
        http: format!("http://{addr}"),
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        state,
    }
}

impl TestServer {
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    pub(crate) async fn register(&self, username: &str) -> Account {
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

    pub(crate) async fn call(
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

    pub(crate) async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
    }

    pub(crate) async fn post(
        &self,
        path: &str,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    pub(crate) async fn review(
        &self,
        result_id: Snowflake,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.post(
            &format!("/activities/results/{result_id}/review"),
            account,
            body,
        )
        .await
    }

    pub(crate) async fn guild_channel(
        &self,
        owner: &Account,
        guests: &[&Account],
    ) -> (Snowflake, Snowflake) {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Club d'échecs" }))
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
        let channel_id = channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].snowflake())
            .expect("a text channel");
        (guild_id, channel_id)
    }

    pub(crate) async fn connect(&self, account: &Account) -> Peer {
        let (socket, _) = connect_async(&self.gateway).await.expect("gateway upgrade");
        let mut peer = Peer { socket };
        assert_eq!(peer.next_frame().await["op"], OP_HELLO);
        peer.send_op(OP_IDENTIFY, json!({ "token": account.token }))
            .await;
        peer.dispatch_where("READY", |_| true).await;
        peer
    }

    pub(crate) async fn scholars_mate(
        &self,
        channel_id: Snowflake,
        white: (&Account, &mut Peer),
        black: (&Account, &mut Peer),
    ) -> Snowflake {
        let (white_account, white_ws) = white;
        let (black_account, black_ws) = black;
        let (status, launched) = self
            .post(
                &format!("/channels/{channel_id}/activities"),
                white_account,
                json!({ "activity_id": CHESS, "settings": { "opening": "host", "rules": { "base_s": 300, "increment_s": 2 } } }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{launched}");
        let session_id = launched["session"]["session_id"]
            .snowflake()
            .expect("session id");
        let (status, joined) = self
            .post(
                &format!("/activities/{session_id}/join"),
                black_account,
                json!({ "role": "player" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        white_ws.act(session_id, json!({ "type": "start" })).await;
        white_ws.game_where(|game| game["phase"] == "playing").await;
        let mut last = Value::Null;
        for (index, (uci, by_white)) in SCHOLAR.iter().enumerate() {
            let mover = if *by_white {
                &mut *white_ws
            } else {
                &mut *black_ws
            };
            mover
                .act(session_id, json!({ "type": "move", "uci": uci }))
                .await;
            let plies = index + 1;
            last = mover
                .game_where(|game| game["board"]["plies"] == plies)
                .await;
        }
        if last["phase"] != "match_over" {
            last = white_ws
                .game_where(|game| game["phase"] == "match_over")
                .await;
        }
        assert_eq!(last["board"]["termination"], "checkmate");
        black_ws.result_card(channel_id).await
    }

    pub(crate) async fn archive_copy(
        &self,
        source: Snowflake,
        id: i64,
        channel_id: Snowflake,
        guild_id: Option<Snowflake>,
    ) -> Snowflake {
        let pool = &self.state.db.pool;
        let (activity, summary): (String, String) =
            sqlx::query_as("SELECT activity_id, summary FROM activity_results WHERE id = ?")
                .bind(raw_id(source))
                .fetch_one(pool)
                .await
                .expect("archived game");
        sqlx::query(
            "INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
             VALUES (?, 1, ?, ?, ?, ?, 1)",
        )
        .bind(id)
        .bind(activity)
        .bind(raw_id(channel_id))
        .bind(guild_id.map(raw_id))
        .bind(summary)
        .execute(pool)
        .await
        .expect("copied game");
        Snowflake::from_u64(u64::try_from(id).expect("copy id"))
    }

    pub(crate) async fn reviews_of(&self, result_id: Snowflake) -> i64 {
        let (count,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM chess_game_reviews WHERE result_id = ?")
                .bind(raw_id(result_id))
                .fetch_one(&self.state.db.pool)
                .await
                .expect("count");
        count
    }
}

pub(crate) fn raw_id(id: Snowflake) -> i64 {
    i64::try_from(id.as_u64()).expect("snowflake")
}

impl Peer {
    pub(crate) async fn next_frame(&mut self) -> Value {
        loop {
            let message = tokio::time::timeout(FRAME_TIMEOUT, self.socket.next())
                .await
                .expect("gateway activity before timeout")
                .and_then(Result::ok)
                .expect("gateway still open");
            if let Message::Text(text) = message {
                return serde_json::from_str(&text).expect("gateway json");
            }
        }
    }

    pub(crate) async fn dispatch_where(
        &mut self,
        event: &str,
        check: impl Fn(&Value) -> bool,
    ) -> Value {
        loop {
            let frame = self.next_frame().await;
            if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
                return frame["d"].clone();
            }
        }
    }

    pub(crate) async fn game_where(&mut self, check: impl Fn(&Value) -> bool) -> Value {
        self.dispatch_where(GAME_STATE, |data| check(&data["game"]))
            .await["game"]
            .clone()
    }

    pub(crate) async fn review_where(&mut self, result_id: Snowflake, status: &str) -> Value {
        self.dispatch_where(REVIEW_UPDATE, |data| {
            data["result_id"].snowflake() == Some(result_id) && data["status"] == status
        })
        .await
    }

    pub(crate) async fn review_settled(&mut self, result_id: Snowflake) -> Value {
        self.dispatch_where(REVIEW_UPDATE, |data| {
            data["result_id"].snowflake() == Some(result_id)
                && ["ready", "engine_unavailable", "failed"]
                    .iter()
                    .any(|status| data["status"] == *status)
        })
        .await
    }

    pub(crate) async fn quiet(&mut self, event: &str) -> bool {
        let deadline = tokio::time::Instant::now() + QUIET;
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return true;
            }
            match tokio::time::timeout(remaining, self.socket.next()).await {
                Err(_) => return true,
                Ok(Some(Ok(Message::Text(text)))) => {
                    let frame: Value = serde_json::from_str(&text).expect("gateway json");
                    if frame["t"] == event {
                        return false;
                    }
                }
                Ok(Some(Ok(_))) => continue,
                Ok(_) => return true,
            }
        }
    }

    pub(crate) async fn send_op(&mut self, op: u64, data: Value) {
        let frame = json!({ "op": op, "d": data });
        self.socket
            .send(Message::Text(frame.to_string().into()))
            .await
            .expect("gateway send");
    }

    pub(crate) async fn act(&mut self, session_id: Snowflake, payload: Value) {
        self.send_op(
            OP_ACTIVITY_ACTION,
            json!({ "session_id": session_id, "payload": payload }),
        )
        .await;
    }

    pub(crate) async fn result_card(&mut self, channel_id: Snowflake) -> Snowflake {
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
}

fn worth(kind: Kind) -> i32 {
    match kind {
        Kind::Pawn => 100,
        Kind::Knight | Kind::Bishop => 300,
        Kind::Rook => 500,
        Kind::Queen => 900,
        Kind::King => 0,
    }
}

fn balance(position: &Position, color: Color) -> i32 {
    position
        .pieces()
        .map(|(_, piece)| {
            if piece.color == color {
                worth(piece.kind)
            } else {
                -worth(piece.kind)
            }
        })
        .sum()
}

fn double_lines(fen: &str, depth: &str) -> Vec<String> {
    let Ok(position) = Position::from_fen(fen) else {
        return vec!["bestmove (none)".into()];
    };
    let mover = position.turn();
    let mut scored: Vec<(i32, String, String)> = position
        .legal_moves()
        .into_iter()
        .map(|mv| {
            let after = position.after(mv);
            let replies = after.legal_moves();
            if replies.is_empty() {
                let value = if after.in_check() { MATING } else { 0 };
                return (value, mv.uci(), String::new());
            }
            let (value, reply) = replies
                .iter()
                .map(|reply| {
                    let next = after.after(*reply);
                    let mated = next.in_check() && next.legal_moves().is_empty();
                    let value = if mated {
                        -MATING
                    } else {
                        balance(&next, mover)
                    };
                    (value, reply.uci())
                })
                .min_by_key(|(value, _)| *value)
                .unwrap_or((0, String::new()));
            (value, mv.uci(), reply)
        })
        .collect();
    scored.sort_by_key(|line| std::cmp::Reverse(line.0));
    let mut lines: Vec<String> = scored
        .iter()
        .take(3)
        .enumerate()
        .map(|(rank, (cp, first, reply))| {
            let score = match *cp {
                MATING => "mate 1".to_string(),
                value if value == -MATING => "mate -1".to_string(),
                value => format!("cp {value}"),
            };
            format!(
                "info depth {depth} seldepth {depth} multipv {} score {score} nodes 1 pv {first} {reply}",
                rank + 1
            )
            .trim_end()
            .to_string()
        })
        .collect();
    lines.push(format!(
        "bestmove {}",
        scored.first().map_or("(none)", |line| line.1.as_str())
    ));
    lines
}

#[test]
fn uci_double() {
    let Ok(mode) = std::env::var(DOUBLE_VAR) else {
        return;
    };
    let pause = mode
        .strip_prefix("slow:")
        .and_then(|millis| millis.parse::<u64>().ok())
        .map(Duration::from_millis);
    let log = std::env::var(LOG_VAR).ok();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    let mut fen = String::new();
    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            break;
        };
        let line = line.trim().to_string();
        if let Some(path) = &log {
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(file, "{line}");
            }
        }
        if line == "quit" {
            break;
        }
        let answers: Vec<String> = match line.split_whitespace().next().unwrap_or("") {
            "uci" => vec![
                "id name Double UCI".into(),
                "option name MultiPV type spin default 1 min 1 max 500".into(),
                "uciok".into(),
            ],
            "isready" => vec!["readyok".into()],
            "position" => {
                fen = line.strip_prefix("position fen ").unwrap_or("").to_string();
                Vec::new()
            }
            "go" => {
                if let Some(pause) = pause {
                    std::thread::sleep(pause);
                }
                let depth = line.split_whitespace().nth(2).unwrap_or("1").to_string();
                double_lines(&fen, &depth)
            }
            _ => Vec::new(),
        };
        for answer in answers {
            let _ = writeln!(out, "{answer}");
        }
        let _ = out.flush();
    }
    std::process::exit(0);
}

fn double(mode: &str, log: &Path) -> EngineCommand {
    let exe = std::env::current_exe().expect("test binary");
    EngineCommand::new(exe)
        .arg(DOUBLE_TEST)
        .arg("--exact")
        .arg("--nocapture")
        .arg("--quiet")
        .arg("--test-threads=1")
        .env(DOUBLE_VAR, mode)
        .env(LOG_VAR, log.display().to_string())
}

pub(crate) fn scratch_log(name: &str) -> PathBuf {
    let log = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("j58hsb-{name}-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    log
}

fn sent(log: &Path, prefix: &str) -> usize {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with(prefix))
        .count()
}

pub(crate) async fn engine(mode: &str, log: &Path) -> BotService {
    let found = Stockfish::probe(double(mode, log))
        .await
        .expect("the UCI double answers the handshake");
    assert_eq!(found.range(), None, "the double offers no strength limit");
    BotService::with_stockfish(found)
}

fn uci_of(position: &Position, uci: &str) -> bool {
    Uci::parse(uci)
        .and_then(|parsed| position.find(parsed))
        .is_some()
}

#[tokio::test]
async fn a_finished_game_is_reviewed_once_followed_live_stored_and_exported() {
    let log = scratch_log("review");
    let server = spawn_server(Some(engine("slow:150", &log).await)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let (_, channel_id) = server.guild_channel(&alice, &[&bob, &carol]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let mut carol_ws = server.connect(&carol).await;
    let result_id = server
        .scholars_mate(channel_id, (&alice, &mut alice_ws), (&bob, &mut bob_ws))
        .await;

    let (status, refused) = server.review(result_id, &dave, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, unknown) = server
        .review(Snowflake::from_u64(987_654_321), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{unknown}");
    assert_eq!(
        refused, unknown,
        "an outsider learns nothing about the game"
    );
    for path in ["review", "review/status", "review/pgn"] {
        let (status, _) = server
            .get(&format!("/activities/results/{result_id}/{path}"), &dave)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
    let (status, empty) = server
        .get(&format!("/activities/results/{result_id}/review"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(empty, json!({ "progress": null, "report": null }));
    for invalid in [json!({ "profile": "max" }), json!({ "depth": 40 })] {
        let (status, _) = server.review(result_id, &alice, invalid).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    let (status, launched) = server.review(result_id, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{launched}");
    assert_eq!(launched["status"], "queued");
    assert_eq!(launched["total_plies"], 7);
    assert_eq!(launched["depth"], 14);
    assert_eq!(launched["profile"], "quick");
    let (status, joined) = server
        .review(result_id, &bob, json!({ "profile": "quick" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert!(
        joined["status"] == "queued" || joined["status"] == "running",
        "{joined}"
    );
    let running = alice_ws.review_where(result_id, "running").await;
    assert_eq!(running["total_plies"], 7);
    let (status, live) = server
        .get(
            &format!("/activities/results/{result_id}/review/status"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        live["status"] == "running" || live["status"] == "ready",
        "{live}"
    );
    assert!(
        carol_ws.quiet(REVIEW_UPDATE).await,
        "only watchers are told"
    );
    let ready = alice_ws.review_where(result_id, "ready").await;
    assert_eq!(ready["analyzed_plies"], 7);
    let told = bob_ws.review_where(result_id, "ready").await;
    assert_eq!(told["algorithm"], 1);
    assert_eq!(
        sent(&log, "position fen "),
        7,
        "two requests share one analysis of the seven positions before the mate"
    );
    let searches = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(searches
        .lines()
        .any(|line| line == "setoption name MultiPV value 3"));
    assert!(searches
        .lines()
        .any(|line| line == "go depth 14 movetime 120"));
    assert!(searches
        .lines()
        .any(|line| line == "setoption name UCI_LimitStrength value false"));

    let (status, state) = server
        .get(&format!("/activities/results/{result_id}/review"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(state["progress"]["status"], "ready");
    let report = &state["report"];
    assert_eq!(report["engine"], "Double UCI");
    assert_eq!(report["depth"], 14);
    assert_eq!(report["total_plies"], 7);
    assert_eq!(report["analyzed_plies"], 7);
    assert_eq!(report["result"], "1-0");
    assert_eq!(report["opening"]["eco"], "C23");
    assert_eq!(report["opening"]["name"], "Partie du fou");
    assert_eq!(report["white"]["name"], "alice");
    assert_eq!(report["black"]["name"], "bob");
    let plies = report["plies"].as_array().expect("plies");
    assert_eq!(plies.len(), 7);
    assert_eq!(plies[0]["class"], "book");
    assert_eq!(plies[2]["class"], "book");
    assert_eq!(plies[5]["class"], "blunder");
    assert_eq!(plies[6]["class"], "best");
    assert_eq!(plies[6]["san"], "Qxf7#");
    assert_eq!(plies[5]["eval"]["mate"], 1);
    assert!(plies[5]["explanation"].as_str().is_some_and(
        |text| text.starts_with("Gaffe — Ce coup permet à l'adversaire de mater en un coup.")
    ));
    let start = Position::start();
    let after_qh5 = ["e2e4", "e7e5", "f1c4", "b8c6", "d1h5"]
        .iter()
        .fold(start, |position, uci| {
            let mv = position.find(Uci::parse(uci).expect("uci")).expect("legal");
            position.after(mv)
        });
    let best = plies[5]["best"]["uci"][0].as_str().expect("best move");
    assert!(uci_of(&after_qh5, best), "{best}");
    assert_ne!(best, "g8f6");
    let white = report["white"]["accuracy"]
        .as_f64()
        .expect("white accuracy");
    let black = report["black"]["accuracy"]
        .as_f64()
        .expect("black accuracy");
    assert!(white > black, "{white} {black}");
    assert_eq!(report["black"]["classes"]["blunder"], 1);
    assert_eq!(
        report["white"]["performance"]["label"],
        "Performance estimée sur la partie"
    );
    assert!(report["key_moments"]
        .as_array()
        .is_some_and(|moments| moments
            .iter()
            .any(|moment| moment["ply"] == 6 && moment["kind"] == "blunder")));

    let (status, again) = server.review(result_id, &carol, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["status"], "ready", "a stored review is served again");
    assert_eq!(sent(&log, "position fen "), 7, "no new analysis was run");

    let (status, exported) = server
        .get(&format!("/activities/results/{result_id}/review/pgn"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{exported}");
    let pgn = exported["pgn"].as_str().expect("pgn");
    for needle in [
        "[White \"alice\"]",
        "[ECO \"C23\"]",
        "[Opening \"Partie du fou\"]",
        "[WhiteAccuracy \"",
        "[BlackAccuracy \"",
        "Nf6 $4 {[%eval #1]",
        "Qxf7# {[%clk",
        "1-0",
    ] {
        assert!(pgn.contains(needle), "{needle} missing from {pgn}");
    }
    assert!(pgn.lines().all(|line| line.chars().count() <= 79), "{pgn}");

    let (status, deeper) = server
        .review(result_id, &alice, json!({ "profile": "deep" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{deeper}");
    assert_eq!(deeper["profile"], "deep");
    assert_eq!(deeper["depth"], 20);
    let (status, during) = server
        .get(&format!("/activities/results/{result_id}/review"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        during["report"]["depth"], 14,
        "the previous review stays readable"
    );
    alice_ws.review_where(result_id, "ready").await;
    assert_eq!(sent(&log, "position fen "), 14);
    assert!(std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .any(|line| line == "go depth 20 movetime 480"));
    let (_, deep_state) = server
        .get(&format!("/activities/results/{result_id}/review"), &carol)
        .await;
    assert_eq!(deep_state["report"]["depth"], 20);
    let _ = std::fs::remove_file(&log);
}

#[tokio::test]
async fn without_stockfish_the_review_keeps_navigation_opening_and_pgn_and_refuses_other_games() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let dave = server.register("dave").await;
    let (guild_id, channel_id) = server.guild_channel(&alice, &[&bob]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let result_id = server
        .scholars_mate(channel_id, (&alice, &mut alice_ws), (&bob, &mut bob_ws))
        .await;

    let (status, launched) = server.review(result_id, &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{launched}");
    assert_eq!(launched["depth"], 0);
    let done = bob_ws.review_where(result_id, "engine_unavailable").await;
    assert_eq!(done["analyzed_plies"], 0);
    let (status, state) = server
        .get(&format!("/activities/results/{result_id}/review"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    let report = &state["report"];
    assert_eq!(report["engine"], Value::Null);
    assert_eq!(report["analyzed_plies"], 0);
    assert_eq!(report["opening"]["eco"], "C23");
    let plies = report["plies"].as_array().expect("plies");
    assert_eq!(plies.len(), 7);
    assert!(plies
        .iter()
        .all(|ply| ply["eval"].is_null() && ply["accuracy"].is_null()));
    assert_eq!(plies[0]["class"], "book");
    assert_eq!(plies[6]["material"], 1);
    assert_eq!(plies[6]["explanation"], "Échec et mat.");
    assert!(report["white"]["accuracy"].is_null());
    let (status, exported) = server
        .get(
            &format!("/activities/results/{result_id}/review/pgn"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let pgn = exported["pgn"].as_str().expect("pgn");
    assert!(pgn.contains("[ECO \"C23\"]") && !pgn.contains("%eval") && !pgn.contains("Accuracy"));

    let pool = &server.state.db.pool;
    for (id, activity, summary) in [
        (4_242_i64, "rcord:trivia", "{\"kind\":\"trivia\"}"),
        (
            4_243_i64,
            "rcord:chess",
            "{\"kind\":\"chess\",\"seats\":[]}",
        ),
    ] {
        sqlx::query(
            "INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
             VALUES (?, 1, ?, ?, ?, ?, 1)",
        )
        .bind(id)
        .bind(activity)
        .bind(i64::try_from(channel_id.as_u64()).expect("channel"))
        .bind(i64::try_from(guild_id.as_u64()).expect("guild"))
        .bind(summary)
        .execute(pool)
        .await
        .expect("archived result");
        let other = Snowflake::from_u64(u64::try_from(id).expect("id"));
        let (status, refused) = server.review(other, &alice, json!({})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert_eq!(refused["code"], REVIEW_UNAVAILABLE);
        let (status, _) = server.review(other, &dave, json!({})).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, none) = server
            .get(&format!("/activities/results/{other}/review/pgn"), &alice)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{none}");
    }

    assert_eq!(report["white"]["name"], "alice");
    assert_eq!(report["black"]["name"], "bob");
    let stored = i64::try_from(result_id.as_u64()).expect("result id");
    let (status, gone) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &bob,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    let (left,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM chess_game_reviews WHERE result_id = ?")
            .bind(stored)
            .fetch_one(pool)
            .await
            .expect("count");
    assert_eq!(
        left, 0,
        "the review that named the deleted account is erased"
    );
    let (status, erased) = server
        .get(&format!("/activities/results/{result_id}/review"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(erased, json!({ "progress": null, "report": null }));
    let (status, _) = server.review(result_id, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    alice_ws.review_where(result_id, "engine_unavailable").await;
    let (_, again) = server
        .get(&format!("/activities/results/{result_id}/review"), &alice)
        .await;
    assert_eq!(again["report"]["white"]["name"], "alice");
    assert!(again["report"]["black"]["name"]
        .as_str()
        .is_some_and(|name| !name.is_empty() && name != "bob"));
    let (pgn,): (String,) =
        sqlx::query_as("SELECT pgn FROM chess_game_reviews WHERE result_id = ?")
            .bind(stored)
            .fetch_one(pool)
            .await
            .expect("stored pgn");
    assert!(
        !again.to_string().contains("bob") && !pgn.contains("bob"),
        "{pgn}"
    );

    let mut accepted = 3;
    loop {
        let (status, _) = server.review(result_id, &alice, json!({})).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            break;
        }
        assert_eq!(status, StatusCode::OK);
        accepted += 1;
        assert!(accepted <= 10, "launches are rate limited");
    }
    assert_eq!(accepted, 10);
}

#[tokio::test]
async fn a_server_stop_marks_the_running_review_interrupted_and_refuses_new_ones() {
    let log = scratch_log("stop");
    let server = spawn_server(Some(engine("slow:3000", &log).await)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let (_, channel_id) = server
        .guild_channel(&alice, &[&bob, &carol, &dave, &erin])
        .await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let result_id = server
        .scholars_mate(channel_id, (&alice, &mut alice_ws), (&bob, &mut bob_ws))
        .await;
    let (status, _) = server.review(result_id, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    alice_ws.review_where(result_id, "running").await;
    for _ in 0..100 {
        if sent(&log, "go depth") > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(sent(&log, "go depth"), 1);
    let pool = &server.state.db.pool;
    let stored = i64::try_from(result_id.as_u64()).expect("result id");
    let (activity, channel, guild, summary): (String, i64, Option<i64>, String) = sqlx::query_as(
        "SELECT activity_id, channel_id, guild_id, summary FROM activity_results WHERE id = ?",
    )
    .bind(stored)
    .fetch_one(pool)
    .await
    .expect("archived game");
    let mut copies = Vec::new();
    for offset in 1..=16_i64 {
        let id = stored + offset;
        sqlx::query(
            "INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
             VALUES (?, 1, ?, ?, ?, ?, 1)",
        )
        .bind(id)
        .bind(&activity)
        .bind(channel)
        .bind(guild)
        .bind(&summary)
        .execute(pool)
        .await
        .expect("copied game");
        copies.push(Snowflake::from_u64(u64::try_from(id).expect("copy id")));
    }
    let askers = [&alice, &bob, &carol, &dave];
    for (index, copy) in copies.iter().take(15).enumerate() {
        let asker = askers[(index + 1) / 4];
        let (status, queued) = server.review(*copy, asker, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{index} {queued}");
        assert_eq!(queued["status"], "queued");
    }
    let (status, full) = server.review(copies[15], &erin, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{full}");
    assert_eq!(full["code"], QUEUE_FULL);
    let searched = sent(&log, "go depth");
    let stopped = std::time::Instant::now();
    rcord_server::app::wind_down(&server.state, None).await;
    assert!(
        stopped.elapsed() < Duration::from_secs(3),
        "{:?}",
        stopped.elapsed()
    );
    let failed = alice_ws.review_where(result_id, "failed").await;
    assert_eq!(failed["error"], "interrupted");
    let (status, state) = server
        .get(
            &format!("/activities/results/{result_id}/review/status"),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["status"], "failed");
    assert_eq!(state["error"], "interrupted");
    let (status, _) = server.review(result_id, &bob, json!({})).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let settled = sent(&log, "go depth");
    assert!(settled <= searched + 1, "{searched} {settled}");
    tokio::time::sleep(Duration::from_millis(3_500)).await;
    assert_eq!(
        sent(&log, "go depth"),
        settled,
        "no search starts after the stop"
    );
    for copy in [copies[0], copies[14]] {
        let (status, state) = server
            .get(&format!("/activities/results/{copy}/review/status"), &alice)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(state["status"], "failed", "{state}");
        assert_eq!(state["error"], "interrupted");
    }
    let (_, never) = server
        .get(
            &format!("/activities/results/{}/review/status", copies[15]),
            &alice,
        )
        .await;
    assert_eq!(never, Value::Null);
    let _ = std::fs::remove_file(&log);
}

#[tokio::test]
async fn access_follows_the_seat_the_channel_and_the_conversation_and_an_erased_review_never_turns_ready(
) {
    let log = scratch_log("access");
    let server = spawn_server(Some(engine("slow:1500", &log).await)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let erin = server.register("erin").await;
    let frank = server.register("frank").await;
    let dave = server.register("dave").await;
    let (guild_id, channel_id) = server.guild_channel(&alice, &[&bob, &erin, &frank]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let result_id = server
        .scholars_mate(channel_id, (&alice, &mut alice_ws), (&bob, &mut bob_ws))
        .await;
    let stored = raw_id(result_id);

    let (status, unknown) = server
        .review(Snowflake::from_u64(987_654_321), &erin, json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{unknown}");
    let (status, hidden) = server
        .call(
            Method::PUT,
            &format!("/channels/{channel_id}/overwrites/{}", erin.id),
            &alice,
            Some(json!({
                "target_kind": "member",
                "allow": 0,
                "deny": Permissions::VIEW_CHANNEL.bits()
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    let (status, refused) = server.review(result_id, &erin, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(
        refused, unknown,
        "a member who cannot see the channel learns nothing about the game"
    );
    for path in ["review", "review/status", "review/pgn"] {
        let (status, _) = server
            .get(&format!("/activities/results/{result_id}/{path}"), &erin)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
    let (status, seen) = server
        .get(&format!("/activities/results/{result_id}/review"), &frank)
        .await;
    assert_eq!(status, StatusCode::OK, "{seen}");

    let (status, direct) = server
        .post("/dms", &alice, json!({ "recipient_ids": [frank.id] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{direct}");
    let dm_id = direct["id"].snowflake().expect("dm id");
    let private = server
        .archive_copy(result_id, stored + 1, dm_id, None)
        .await;
    for (account, expected) in [
        (&frank, StatusCode::OK),
        (&alice, StatusCode::OK),
        (&bob, StatusCode::OK),
        (&erin, StatusCode::FORBIDDEN),
        (&dave, StatusCode::FORBIDDEN),
    ] {
        let (status, body) = server
            .get(&format!("/activities/results/{private}/review"), account)
            .await;
        assert_eq!(status, expected, "{body}");
    }
    let (status, outside) = server.review(private, &dave, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(outside, unknown);

    let (status, left) = server
        .call(
            Method::DELETE,
            &format!("/guilds/{guild_id}/members/me"),
            &bob,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{left}");
    let (status, seat) = server
        .get(
            &format!("/activities/results/{result_id}/review/status"),
            &bob,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a player keeps the review of the game: {seat}"
    );

    let waiting = server
        .archive_copy(result_id, stored + 2, channel_id, Some(guild_id))
        .await;
    let (status, launched) = server.review(result_id, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{launched}");
    let (status, queued) = server.review(waiting, &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{queued}");
    assert_eq!(queued["status"], "queued");
    alice_ws.review_where(result_id, "running").await;
    let (status, gone) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &bob,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    for erased in [result_id, waiting] {
        assert_eq!(server.reviews_of(erased).await, 0);
    }
    let mut settled_updates = std::collections::HashMap::new();
    while settled_updates.len() < 2 {
        let update = alice_ws
            .dispatch_where(REVIEW_UPDATE, |data| {
                ["ready", "engine_unavailable", "failed"]
                    .iter()
                    .any(|status| data["status"] == *status)
            })
            .await;
        if let Some(erased) = update["result_id"]
            .snowflake()
            .filter(|id| [result_id, waiting].contains(id))
        {
            settled_updates.insert(erased, update);
        }
    }
    for erased in [result_id, waiting] {
        let settled = settled_updates.remove(&erased).expect("settled update");
        assert_eq!(
            settled["status"], "failed",
            "an erased review never turns ready: {settled}"
        );
        assert_eq!(settled["error"], "interrupted");
        assert_eq!(server.reviews_of(erased).await, 0);
        let (status, state) = server
            .get(&format!("/activities/results/{erased}/review"), &alice)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(state, json!({ "progress": null, "report": null }));
    }
    assert!(
        sent(&log, "position fen ") <= 7,
        "the erased review waiting in line is never analysed"
    );

    let (status, asked) = server.review(private, &frank, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    assert_eq!(asked["status"], "queued");
    rcord_server::app::wind_down(&server.state, None).await;
    let _ = std::fs::remove_file(&log);
}
