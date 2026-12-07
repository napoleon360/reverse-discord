use crate::common::{self, connect_async, GatewaySocket};
use futures_util::StreamExt;
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::gateway::activities;
use rcord_server::state::AppState;
use reqwest::header::AUTHORIZATION;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j54 correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(25);
const PUMP: Duration = Duration::from_millis(150);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const OP_ACTIVITY_ACTION: u64 = 15;
const CODENAMES: &str = "rcord:codenames";
const GARTIC: &str = "rcord:gartic";
const PETITBAC: &str = "rcord:petitbac";
const CONNECT4: &str = "rcord:connect4";
const GAME_STATE: &str = "ACTIVITY_GAME_STATE";
const STATS_UPDATE: &str = "GUILD_ACTIVITY_STATS_UPDATE";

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

struct Peer {
    socket: GatewaySocket,
    log: Vec<String>,
    states: Vec<Value>,
}

struct Place {
    guild_id: Snowflake,
    channel_id: Snowflake,
}

fn test_config(heartbeat_ms: u64) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j54-unused");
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
        gateway_heartbeat_ms: heartbeat_ms,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server_with(heartbeat_ms: u64) -> TestServer {
    let config = test_config(heartbeat_ms);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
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

async fn spawn_server() -> TestServer {
    spawn_server_with(DEFAULT_GATEWAY_HEARTBEAT_MS).await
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

    async fn guild(&self, owner: &Account, guests: &[&Account]) -> Place {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Soirée jeux" }))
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
        Place {
            guild_id,
            channel_id,
        }
    }

    async fn befriend(&self, requester: &Account, target: &Account) {
        let (status, body) = self
            .post("/friends", requester, json!({ "user_id": target.id }))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, body) = self
            .call(
                Method::PUT,
                &format!("/friends/{}", requester.id),
                target,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn launch(
        &self,
        place: &str,
        host: &Account,
        activity: &str,
        settings: Value,
    ) -> Snowflake {
        let (status, launched) = self
            .post(
                &format!("{place}/activities"),
                host,
                json!({ "activity_id": activity, "settings": settings }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{launched}");
        launched["session"]["session_id"]
            .snowflake()
            .expect("session id")
    }

    async fn join(&self, session_id: Snowflake, account: &Account) {
        let (status, body) = self
            .post(
                &format!("/activities/{session_id}/join"),
                account,
                json!({ "role": "player" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn connect(&self, account: &Account) -> Peer {
        let (socket, _) = connect_async(&self.gateway).await.expect("gateway upgrade");
        let mut peer = Peer {
            socket,
            log: Vec::new(),
            states: Vec::new(),
        };
        assert_eq!(peer.next_frame().await["op"], OP_HELLO);
        peer.send_op(OP_IDENTIFY, json!({ "token": account.token }))
            .await;
        peer.dispatch_where("READY", |_| true).await;
        peer
    }

    async fn board(&self, place: &Place, game: &str, account: &Account) -> (StatusCode, Value) {
        self.get(
            &format!(
                "/guilds/{}/activity-stats/board?game_id={game}",
                place.guild_id
            ),
            account,
        )
        .await
    }

    async fn board_with(&self, place: &Place, game: &str, account: &Account, rows: usize) -> Value {
        for _ in 0..100 {
            let (status, board) = self.board(place, game, account).await;
            assert_eq!(status, StatusCode::OK, "{board}");
            if board["entries"].as_array().map_or(0, Vec::len) == rows {
                return board;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the {game} board never reached {rows} rows");
    }

    async fn stats_rows(&self) -> i64 {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM activity_stats")
            .fetch_one(&self.state.db.pool)
            .await
            .expect("count stats")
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
    fn absorb(&mut self, text: String) -> Value {
        let frame: Value = serde_json::from_str(&text).expect("gateway json");
        if frame["op"] == OP_DISPATCH && frame["t"] == GAME_STATE {
            self.states.push(frame["d"]["game"].clone());
        }
        self.log.push(text);
        frame
    }

    async fn next_frame(&mut self) -> Value {
        loop {
            let message = tokio::time::timeout(FRAME_TIMEOUT, self.socket.next())
                .await
                .expect("gateway activity before timeout")
                .and_then(Result::ok)
                .expect("gateway still open");
            if let Message::Text(text) = message {
                return self.absorb(text.to_string());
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
        if let Some(found) = self.states.iter().rev().find(|game| check(game)).cloned() {
            self.states.clear();
            return found;
        }
        let found = self
            .dispatch_where(GAME_STATE, |data| check(&data["game"]))
            .await["game"]
            .clone();
        self.states.clear();
        found
    }

    async fn pump(&mut self) {
        while let Ok(Some(Ok(message))) = tokio::time::timeout(PUMP, self.socket.next()).await {
            if let Message::Text(text) = message {
                self.absorb(text.to_string());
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

    async fn result_link(&mut self, channel_id: Snowflake) -> Snowflake {
        let logged = self.log.iter().find_map(|text| {
            let frame: Value = serde_json::from_str(text).ok()?;
            let data = &frame["d"];
            (frame["t"] == "MESSAGE_CREATE" && data["channel_id"].snowflake() == Some(channel_id))
                .then(|| data["content"].as_str())
                .flatten()
                .and_then(|content| content.strip_prefix("rcord://game/"))
                .and_then(Snowflake::parse_decimal)
        });
        if let Some(found) = logged {
            return found;
        }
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
            .expect("a result link")
    }
}

fn compact(word: &str) -> String {
    word.to_lowercase()
        .chars()
        .map(|letter| match letter {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

fn free_clue(game: &Value) -> &'static str {
    let words: Vec<String> = game["board"]["cards"]
        .as_array()
        .expect("cards")
        .iter()
        .filter_map(|card| card["word"].as_str().map(compact))
        .collect();
    [
        "Zygomatique",
        "Quintessence",
        "Hurluberlu",
        "Farfelu",
        "Biscornu",
    ]
    .into_iter()
    .find(|clue| {
        let clue = compact(clue);
        words
            .iter()
            .all(|word| !clue.contains(word.as_str()) && !word.contains(clue.as_str()))
    })
    .expect("a clue far from the grid")
}

fn seat_of(game: &Value, user: &Account) -> Option<(String, String)> {
    game["seats"].as_array()?.iter().find_map(|seat| {
        (seat["user_id"].snowflake() == Some(user.id)).then(|| {
            (
                seat["team"].as_str().unwrap_or_default().to_string(),
                seat["role"].as_str().unwrap_or_default().to_string(),
            )
        })
    })
}

#[tokio::test]
async fn codenames_keeps_the_key_from_agents_ends_on_the_assassin_and_ranks_the_guild() {
    let server = spawn_server().await;
    let alice = server.register("j54_cn_alice").await;
    let bob = server.register("j54_cn_bob").await;
    let carol = server.register("j54_cn_carol").await;
    let dave = server.register("j54_cn_dave").await;
    let place = server.guild(&alice, &[&bob, &carol, &dave]).await;
    let mut peers = Vec::new();
    for account in [&alice, &bob, &carol, &dave] {
        peers.push(server.connect(account).await);
    }
    let session_id = server
        .launch(
            &format!("/channels/{}", place.channel_id),
            &alice,
            CODENAMES,
            json!({ "timer_s": 0 }),
        )
        .await;
    for account in [&bob, &carol, &dave] {
        server.join(session_id, account).await;
    }
    for (index, (team, role)) in [
        ("red", "spymaster"),
        ("red", "agent"),
        ("blue", "spymaster"),
        ("blue", "agent"),
    ]
    .into_iter()
    .enumerate()
    {
        peers[index]
            .act(
                session_id,
                json!({ "type": "seat", "team": team, "role": role }),
            )
            .await;
        let account = [&alice, &bob, &carol, &dave][index];
        peers[index]
            .game_where(|game| seat_of(game, account) == Some((team.into(), role.into())))
            .await;
    }
    peers[0].act(session_id, json!({ "type": "start" })).await;
    let mut started = Vec::new();
    for peer in &mut peers {
        started.push(peer.game_where(|game| game["phase"] == "playing").await);
    }
    assert_eq!(
        started[0]["board"]["key"], true,
        "the red spymaster reads the key"
    );
    assert_eq!(
        started[2]["board"]["key"], true,
        "the blue spymaster reads the key"
    );
    for agent in [1, 3] {
        assert_eq!(started[agent]["board"]["key"], false);
        assert!(
            !started[agent].to_string().contains("assassin"),
            "an agent never reads the key"
        );
    }
    let turn = started[0]["board"]["turn"]
        .as_str()
        .expect("turn")
        .to_string();
    let (spymaster, agent) = if turn == "red" { (0, 1) } else { (2, 3) };
    let assassin = started[spymaster]["board"]["cards"]
        .as_array()
        .expect("cards")
        .iter()
        .position(|card| card["color"] == "assassin")
        .expect("the assassin");
    let clue = free_clue(&started[0]);
    peers[agent]
        .act(
            session_id,
            json!({ "type": "clue", "word": clue, "number": 1 }),
        )
        .await;
    let refused = peers[agent]
        .dispatch_where("ACTIVITY_REJECTED", |_| true)
        .await;
    assert_eq!(
        refused["error"], "not_your_turn",
        "an agent never gives the clue"
    );
    peers[spymaster]
        .act(
            session_id,
            json!({ "type": "clue", "word": clue, "number": 1 }),
        )
        .await;
    peers[agent]
        .game_where(|game| game["board"]["stage"] == "guess")
        .await;
    peers[agent]
        .act(session_id, json!({ "type": "reveal", "card": assassin }))
        .await;
    let over = peers[3]
        .game_where(|game| game["phase"] == "match_over")
        .await;
    let winner = if turn == "red" { "blue" } else { "red" };
    assert_eq!(over["board"]["winner"], winner);
    assert_eq!(over["board"]["reason"], "assassin");
    assert_eq!(
        over["board"]["key"], true,
        "the key is shown to all at the end"
    );
    for peer in [1, 3] {
        for state in &peers[peer].log {
            let frame: Value = serde_json::from_str(state).expect("json");
            if frame["t"] == GAME_STATE && frame["d"]["game"]["phase"] == "playing" {
                assert!(
                    !state.contains("assassin"),
                    "an agent frame carried the key"
                );
            }
        }
    }
    let result_id = peers[1].result_link(place.channel_id).await;
    let result = server.result(result_id, &bob).await;
    assert_eq!(result["summary"]["kind"], "codenames");
    assert_eq!(result["summary"]["winner"], winner);
    let board = server.board_with(&place, CODENAMES, &dave, 4).await;
    assert_eq!(board["enabled"], true);
    let winners: Vec<Snowflake> = board["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter(|entry| entry["wins"] == 1)
        .filter_map(|entry| entry["user_id"].snowflake())
        .collect();
    let expected: Vec<Snowflake> = if winner == "red" {
        vec![alice.id, bob.id]
    } else {
        vec![carol.id, dave.id]
    };
    assert_eq!(winners.len(), 2);
    assert!(expected.iter().all(|user| winners.contains(user)));
    assert_eq!(board["you"]["games_played"], 1);
    peers[2]
        .dispatch_where(STATS_UPDATE, |data| data["game_id"] == CODENAMES)
        .await;
}

#[tokio::test]
async fn gartic_passes_sealed_notebooks_reveals_an_album_and_posts_a_bounded_notebook() {
    let server = spawn_server().await;
    let alice = server.register("j54_ga_alice").await;
    let bob = server.register("j54_ga_bob").await;
    let carol = server.register("j54_ga_carol").await;
    let place = server.guild(&alice, &[&bob, &carol]).await;
    let accounts = [&alice, &bob, &carol];
    let mut peers = Vec::new();
    for account in accounts {
        peers.push(server.connect(account).await);
    }
    let session_id = server
        .launch(
            &format!("/channels/{}", place.channel_id),
            &alice,
            GARTIC,
            json!({ "pace": "express", "post_summary": true }),
        )
        .await;
    for account in [&bob, &carol] {
        server.join(session_id, account).await;
    }
    peers[0].act(session_id, json!({ "type": "start" })).await;
    for (index, peer) in peers.iter_mut().enumerate() {
        let started = peer.game_where(|game| game["phase"] == "playing").await;
        assert_eq!(started["play"]["task"], "write");
        let sentence = format!("Phrase de départ numéro {index}");
        peer.act(session_id, json!({ "type": "write", "text": sentence }))
            .await;
        peer.act(session_id, json!({ "type": "done" })).await;
    }
    let mut prompts = Vec::new();
    for peer in &mut peers {
        let drawing = peer.game_where(|game| game["play"]["step"] == 1).await;
        assert_eq!(drawing["play"]["task"], "draw");
        prompts.push(
            drawing["play"]["prompt"]["text"]
                .as_str()
                .expect("a prompt")
                .to_string(),
        );
        let text = drawing.to_string();
        let seen = (0..3)
            .filter(|index| text.contains(&format!("Phrase de départ numéro {index}")))
            .count();
        assert_eq!(seen, 1, "only the page in hand: {text}");
    }
    let unique: std::collections::BTreeSet<&String> = prompts.iter().collect();
    assert_eq!(unique.len(), 3, "three notebooks, three different prompts");
    for (index, peer) in peers.iter_mut().enumerate() {
        let op = json!({
            "kind": "stroke",
            "id": format!("j54-{index}"),
            "tool": "pen",
            "color": "#1f2937",
            "width": 6,
            "points": [[10, 10], [300, 200], [600, 400]],
            "done": true,
        });
        peer.act(session_id, json!({ "type": "draw", "ops": [op] }))
            .await;
        let echoed = peer
            .dispatch_where(GAME_STATE, |data| {
                data["game"]["journal"]["entries"]
                    .as_array()
                    .is_some_and(|entries| !entries.is_empty())
            })
            .await;
        assert_eq!(
            echoed["game"]["journal"]["entries"][0]["op"]["id"],
            format!("j54-{index}"),
            "the drawer receives the echo of the stroke"
        );
        peer.act(session_id, json!({ "type": "done" })).await;
    }
    for (index, peer) in peers.iter_mut().enumerate() {
        let writing = peer.game_where(|game| game["play"]["step"] == 2).await;
        assert_eq!(writing["play"]["task"], "write");
        assert_eq!(writing["play"]["prompt"]["task"], "draw");
        peer.act(
            session_id,
            json!({ "type": "write", "text": format!("Devinette {index}") }),
        )
        .await;
        peer.act(session_id, json!({ "type": "done" })).await;
    }
    let album = peers[1].game_where(|game| game["phase"] == "reveal").await;
    assert_eq!(album["album"]["cursor"], 1);
    assert_eq!(
        album["album"]["notebooks"].as_array().map(Vec::len),
        Some(3)
    );
    peers[1]
        .act(session_id, json!({ "type": "album", "move": "next" }))
        .await;
    let refused = peers[1].dispatch_where("ACTIVITY_REJECTED", |_| true).await;
    assert_eq!(refused["error"], "not_host");
    peers[0]
        .act(session_id, json!({ "type": "album", "move": "next" }))
        .await;
    let second = peers[2]
        .game_where(|game| game["album"]["cursor"] == 2)
        .await;
    assert_eq!(second["album"]["pages"][1]["task"], "draw");
    peers[2]
        .act(
            session_id,
            json!({ "type": "react", "page": 1, "reaction": "rire" }),
        )
        .await;
    peers[0]
        .game_where(|game| game["album"]["pages"][1]["reactions"]["rire"] == 1)
        .await;
    for _ in 0..3 {
        peers[0]
            .act(session_id, json!({ "type": "album", "move": "notebook" }))
            .await;
    }
    peers[0]
        .game_where(|game| game["phase"] == "match_over")
        .await;
    let result_id = peers[0].result_link(place.channel_id).await;
    let result = server.result(result_id, &carol).await;
    let notebook = &result["summary"]["notebook"];
    assert_eq!(notebook["pages"].as_array().map(Vec::len), Some(3));
    assert!(notebook.to_string().len() <= 40 * 1024);
    let board = server.board_with(&place, GARTIC, &carol, 3).await;
    for entry in board["entries"].as_array().expect("entries") {
        assert_eq!(entry["games_played"], 1);
        assert_eq!(entry["wins"], 0, "a drawing chain has no winner");
    }
}

#[tokio::test]
async fn petit_bac_scores_shared_and_unique_lines_settles_a_contest_and_ranks_the_winner() {
    let server = spawn_server().await;
    let alice = server.register("j54_pb_alice").await;
    let bob = server.register("j54_pb_bob").await;
    let place = server.guild(&alice, &[&bob]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let session_id = server
        .launch(
            &format!("/channels/{}", place.channel_id),
            &alice,
            PETITBAC,
            json!({ "rounds": 3, "timer_s": 60 }),
        )
        .await;
    server.join(session_id, &bob).await;
    alice_ws.act(session_id, json!({ "type": "start" })).await;
    let mut letters = Vec::new();
    for number in 1..=3 {
        let writing = alice_ws
            .game_where(|game| {
                game["round"]["number"] == number && game["round"]["stage"] == "writing"
            })
            .await;
        let letter = writing["round"]["letter"]
            .as_str()
            .expect("letter")
            .to_string();
        assert!(!letters.contains(&letter), "a letter never comes back");
        letters.push(letter.clone());
        let lines: Vec<String> = (0..7).map(|index| format!("{letter}lpha{index}")).collect();
        bob_ws
            .act(
                session_id,
                json!({ "type": "answer", "category": 0, "text": lines[0] }),
            )
            .await;
        bob_ws
            .act(
                session_id,
                json!({ "type": "answer", "category": 1, "text": format!("{letter}ravo") }),
            )
            .await;
        let peek = alice_ws
            .game_where(|game| {
                game["round"]["filled"]
                    .as_object()
                    .is_some_and(|filled| filled.values().any(|count| count == 2))
            })
            .await;
        assert!(
            peek["round"]["answers"].is_null(),
            "no grid is shown before the review"
        );
        assert!(!peek.to_string().contains(&format!("{letter}ravo")));
        alice_ws.act(session_id, json!({ "type": "bac" })).await;
        let refused = alice_ws.dispatch_where("ACTIVITY_REJECTED", |_| true).await;
        assert_eq!(refused["error"], "not_ready", "stop needs a full grid");
        alice_ws
            .act(session_id, json!({ "type": "answer", "texts": lines }))
            .await;
        alice_ws.act(session_id, json!({ "type": "bac" })).await;
        let countdown = bob_ws
            .game_where(|game| {
                game["round"]["number"] == number && game["round"]["stage"] == "countdown"
            })
            .await;
        assert_eq!(countdown["round"]["stop_by"].snowflake(), Some(alice.id));
        let review = bob_ws
            .game_where(|game| {
                game["round"]["number"] == number && game["round"]["stage"] == "review"
            })
            .await;
        let rows = review["round"]["answers"]
            .as_array()
            .expect("answers")
            .clone();
        let alice_row = rows
            .iter()
            .find(|row| row["user_id"].snowflake() == Some(alice.id))
            .expect("alice row");
        assert_eq!(alice_row["points"], json!([5, 10, 10, 10, 10, 10, 10]));
        if number == 1 {
            bob_ws
                .act(
                    session_id,
                    json!({ "type": "contest", "category": 2, "user_id": alice.id }),
                )
                .await;
            let settled = alice_ws
                .game_where(|game| game["round"]["contests"][0]["refused"] == true)
                .await;
            let alice_after = settled["round"]["answers"]
                .as_array()
                .expect("answers")
                .iter()
                .find(|row| row["user_id"].snowflake() == Some(alice.id))
                .expect("alice row")
                .clone();
            assert_eq!(
                alice_after["points"][2], 0,
                "the refused line scores nothing at once"
            );
            alice_ws
                .act(
                    session_id,
                    json!({ "type": "vote", "contest": 0, "keep": true }),
                )
                .await;
            let refused = alice_ws.dispatch_where("ACTIVITY_REJECTED", |_| true).await;
            assert_eq!(
                refused["error"], "illegal_move",
                "an author never judges his line"
            );
        }
        alice_ws.act(session_id, json!({ "type": "next" })).await;
    }
    let over = bob_ws
        .game_where(|game| game["phase"] == "match_over")
        .await;
    let ranking = over["ranking"].as_array().expect("ranking").clone();
    assert_eq!(ranking[0]["user_id"].snowflake(), Some(alice.id));
    let alice_total = ranking[0]["score"].as_u64().expect("score");
    assert_eq!(
        alice_total,
        55 + 65 + 65,
        "one refused line in the first round"
    );
    let result_id = bob_ws.result_link(place.channel_id).await;
    let result = server.result(result_id, &bob).await;
    assert_eq!(result["summary"]["kind"], "petitbac");
    assert!(result["summary"]["records"].is_array());
    let board = server.board_with(&place, PETITBAC, &bob, 2).await;
    assert_eq!(board["entries"][0]["user_id"].snowflake(), Some(alice.id));
    assert_eq!(board["entries"][0]["wins"], 1);
    assert_eq!(board["entries"][0]["best_score"], alice_total);
    assert_eq!(board["you"]["rank"], 2);
}

async fn connect_four_to_a_win(
    server: &TestServer,
    place: &str,
    host: (&Account, &mut Peer),
    guest: (&Account, &mut Peer),
    join: bool,
) {
    let (host_account, host_ws) = host;
    let (guest_account, guest_ws) = guest;
    let session_id = server
        .launch(
            place,
            host_account,
            CONNECT4,
            json!({ "series": "single", "opening": "host" }),
        )
        .await;
    if join {
        server.join(session_id, guest_account).await;
    }
    host_ws.act(session_id, json!({ "type": "start" })).await;
    host_ws.game_where(|game| game["phase"] == "playing").await;
    for turn in 0..7 {
        let (peer, column, next) = if turn % 2 == 0 {
            (&mut *host_ws, 0, 1)
        } else {
            (&mut *guest_ws, 1, 0)
        };
        peer.act(session_id, json!({ "type": "drop", "column": column }))
            .await;
        if turn < 6 {
            host_ws
                .game_where(|game| game["board"]["turn"] == next)
                .await;
        }
    }
    host_ws
        .game_where(|game| game["phase"] == "match_over")
        .await;
    host_ws.pump().await;
    let (status, closed) = server
        .call(
            Method::DELETE,
            &format!("/activities/{session_id}"),
            host_account,
            None,
        )
        .await;
    assert!(status.is_success(), "{closed}");
}

#[tokio::test]
async fn stats_skip_direct_messages_follow_the_guild_switch_and_reset_for_admins_only() {
    let server = spawn_server().await;
    let alice = server.register("j54_st_alice").await;
    let bob = server.register("j54_st_bob").await;
    let carol = server.register("j54_st_carol").await;
    let stranger = server.register("j54_st_stranger").await;
    let place = server.guild(&alice, &[&bob, &carol]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    server.befriend(&alice, &bob).await;
    let (status, direct) = server
        .post("/dms", &alice, json!({ "recipient_ids": [bob.id] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{direct}");
    let dm_id = direct["id"].snowflake().expect("dm id");
    connect_four_to_a_win(
        &server,
        &format!("/dms/{dm_id}"),
        (&alice, &mut alice_ws),
        (&bob, &mut bob_ws),
        true,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        server.stats_rows().await,
        0,
        "a private conversation keeps no stats"
    );

    let settings = format!("/guilds/{}/activity-stats", place.guild_id);
    let (status, _) = server
        .call(
            Method::PATCH,
            &settings,
            &carol,
            Some(json!({ "enabled": false })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = server
        .call(
            Method::PATCH,
            &settings,
            &alice,
            Some(json!({ "enabled": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let told = bob_ws.dispatch_where(STATS_UPDATE, |_| true).await;
    assert_eq!(told["enabled"], false);
    let channel = format!("/channels/{}", place.channel_id);
    connect_four_to_a_win(
        &server,
        &channel,
        (&alice, &mut alice_ws),
        (&bob, &mut bob_ws),
        true,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        server.stats_rows().await,
        0,
        "a disabled guild writes nothing"
    );
    let (status, hidden) = server.board(&place, CONNECT4, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(hidden["enabled"], false);
    assert_eq!(hidden["entries"], json!([]));

    let (status, _) = server
        .call(
            Method::PATCH,
            &settings,
            &alice,
            Some(json!({ "enabled": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    connect_four_to_a_win(
        &server,
        &channel,
        (&alice, &mut alice_ws),
        (&bob, &mut bob_ws),
        true,
    )
    .await;
    let board = server.board_with(&place, CONNECT4, &bob, 2).await;
    assert_eq!(board["entries"][0]["user_id"].snowflake(), Some(alice.id));
    assert_eq!(board["entries"][0]["wins"], 1);
    assert_eq!(board["you"]["rank"], 2);
    let (status, _) = server.board(&place, CONNECT4, &stranger).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a stranger reads no board");
    let (status, _) = server.board(&place, "rcord:whiteboard", &bob).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let reset = format!("{settings}?game_id={CONNECT4}");
    let (status, _) = server.call(Method::DELETE, &reset, &carol, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, removed) = server.call(Method::DELETE, &reset, &alice, None).await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(removed["removed"], 2);
    assert_eq!(server.stats_rows().await, 0);
    let (status, read) = server.get(&settings, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read["enabled"], true);
}

#[tokio::test]
async fn the_shared_gateway_socket_beats_past_two_heartbeat_intervals() {
    let server = spawn_server_with(2_000).await;
    let alice = server.register("j54_hb_alice").await;
    let bob = server.register("j54_hb_bob").await;
    let place = server.guild(&alice, &[&bob]).await;
    let mut beating = server.connect(&bob).await;
    let (mut silent, _) = tokio_tungstenite::connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    let hello = silent.next().await.expect("hello").expect("hello frame");
    assert!(hello.to_text().unwrap_or_default().contains("\"op\":10"));
    let identify = json!({ "op": OP_IDENTIFY, "d": { "token": alice.token } });
    futures_util::SinkExt::send(&mut silent, Message::Text(identify.to_string().into()))
        .await
        .expect("identify");
    let quiet_until = tokio::time::Instant::now() + Duration::from_secs(7);
    while tokio::time::Instant::now() < quiet_until {
        let _ = tokio::time::timeout(Duration::from_millis(500), beating.socket.next()).await;
    }
    assert!(
        beating.socket.beats() >= 2,
        "the shared socket kept beating"
    );
    let mut closed = false;
    while let Ok(Some(frame)) = tokio::time::timeout(Duration::from_secs(3), silent.next()).await {
        if matches!(frame, Ok(Message::Close(_)) | Err(_)) {
            closed = true;
            break;
        }
    }
    assert!(
        closed,
        "a client that never beats is dropped after two intervals"
    );
    let (status, _) = server
        .call(
            Method::PATCH,
            &format!("/guilds/{}/activity-stats", place.guild_id),
            &alice,
            Some(json!({ "enabled": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let told = beating.dispatch_where(STATS_UPDATE, |_| true).await;
    assert_eq!(
        told["enabled"], false,
        "the beating client is still connected"
    );
}
