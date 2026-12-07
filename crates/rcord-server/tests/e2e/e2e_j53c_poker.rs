use crate::common;
use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::gateway::activities;
use rcord_server::state::AppState;
use reqwest::header::AUTHORIZATION;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j53c correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const PUMP: Duration = Duration::from_millis(150);
const BEAT: Duration = Duration::from_secs(2);
const OP_HEARTBEAT: u64 = 1;
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_RESUME: u64 = 6;
const OP_HELLO: u64 = 10;
const OP_ACTIVITY_ACTION: u64 = 15;
const POKER: &str = "rcord:poker";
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

struct Peer {
    socket: Socket,
    log: Vec<String>,
    states: Vec<Value>,
    gateway_session: String,
    seq: u64,
    beat: tokio::time::Instant,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j53c-unused");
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
    let config = test_config();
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

    async fn text_channel(&self, owner: &Account, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Poker" }))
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
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].snowflake())
            .expect("a text channel")
    }

    async fn launch(&self, channel_id: Snowflake, host: &Account, settings: Value) -> Snowflake {
        let (status, launched) = self
            .post(
                &format!("/channels/{channel_id}/activities"),
                host,
                json!({ "activity_id": POKER, "settings": settings }),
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
            states: Vec::new(),
            gateway_session: String::new(),
            seq: 0,
            beat: tokio::time::Instant::now(),
        };
        assert_eq!(peer.next_frame().await["op"], OP_HELLO);
        peer.send_op(OP_IDENTIFY, json!({ "token": account.token }))
            .await;
        let ready = peer.dispatch_where("READY", |_| true).await;
        peer.gateway_session = ready["session_id"].as_str().expect("session").to_string();
        peer
    }

    async fn resume(&self, account: &Account, gateway_session: String, seq: u64) -> Peer {
        let (socket, _) = connect_async(&self.gateway).await.expect("gateway upgrade");
        let mut peer = Peer {
            socket,
            log: Vec::new(),
            states: Vec::new(),
            gateway_session: gateway_session.clone(),
            seq,
            beat: tokio::time::Instant::now(),
        };
        assert_eq!(peer.next_frame().await["op"], OP_HELLO);
        peer.send_op(
            OP_RESUME,
            json!({ "token": account.token, "session_id": gateway_session, "seq": seq }),
        )
        .await;
        peer.dispatch_where("RESUMED", |_| true).await;
        peer
    }

    async fn wait_disconnected(&self, session_id: Snowflake, user: &Account) {
        for _ in 0..200 {
            let lost = self
                .state
                .activities
                .get(session_id)
                .and_then(|session| {
                    session
                        .participants
                        .iter()
                        .find(|seat| seat.user_id == user.id)
                        .map(|seat| !seat.connected)
                })
                .unwrap_or(false);
            if lost {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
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
        if let Some(seq) = frame["s"].as_u64() {
            self.seq = self.seq.max(seq);
        }
        if frame["op"] == OP_DISPATCH && frame["t"] == GAME_STATE {
            self.states.push(frame["d"]["game"].clone());
        }
        self.log.push(text);
        frame
    }

    async fn beat_if_due(&mut self) {
        if self.beat.elapsed() >= BEAT {
            self.beat = tokio::time::Instant::now();
            let seq = self.seq;
            self.send_op(OP_HEARTBEAT, json!(seq)).await;
        }
    }

    async fn next_frame(&mut self) -> Value {
        loop {
            self.beat_if_due().await;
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
        self.dispatch_where(GAME_STATE, |data| check(&data["game"]))
            .await["game"]
            .clone()
    }

    async fn rejection(&mut self) -> Value {
        self.dispatch_where(REJECTED, |_| true).await
    }

    async fn pump(&mut self) {
        self.beat_if_due().await;
        while let Ok(Some(Ok(message))) = tokio::time::timeout(PUMP, self.socket.next()).await {
            if let Message::Text(text) = message {
                self.absorb(text.to_string());
            }
        }
    }

    fn last(&self) -> Value {
        self.states.last().cloned().unwrap_or(Value::Null)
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

    fn result_link(&self, channel_id: Snowflake) -> Option<Snowflake> {
        self.log.iter().find_map(|text| {
            let frame: Value = serde_json::from_str(text).ok()?;
            let data = &frame["d"];
            (frame["t"] == "MESSAGE_CREATE" && data["channel_id"].snowflake() == Some(channel_id))
                .then(|| data["content"].as_str())
                .flatten()
                .and_then(|content| content.strip_prefix("rcord://game/"))
                .and_then(Snowflake::parse_decimal)
        })
    }
}

fn seat_of(game: &Value, user: &Account) -> Option<u64> {
    game["board"]["seats"].as_array()?.iter().find_map(|seat| {
        (seat["user_id"].snowflake() == Some(user.id)).then(|| seat["seat"].as_u64())?
    })
}

fn hand_no(game: &Value) -> u64 {
    game["board"]["hand"]["number"].as_u64().unwrap_or(0)
}

fn own_cards(states: &[Value]) -> HashMap<u64, Vec<String>> {
    let mut seen = HashMap::new();
    for game in states {
        let Some(you) = game["you"].as_u64() else {
            continue;
        };
        let Some(cards) = game["board"]["seats"][you as usize]["cards"].as_array() else {
            continue;
        };
        if hand_no(game) > 0 && game["board"]["seats"][you as usize]["in_hand"] == true {
            seen.insert(
                hand_no(game),
                cards
                    .iter()
                    .filter_map(|card| card.as_str().map(str::to_string))
                    .collect(),
            );
        }
    }
    seen
}

fn assert_no_leak(viewer: &str, states: &[Value], others: &[(u64, HashMap<u64, Vec<String>>)]) {
    for game in states {
        if game["kind"] != "poker" || game["board"]["hand"].is_null() {
            continue;
        }
        let you = game["you"].as_u64();
        let stage = game["board"]["hand"]["stage"].as_str().unwrap_or("");
        let shown: Vec<u64> = game["board"]["hand"]["result"]["shown"]
            .as_array()
            .map(|rows| rows.iter().filter_map(|row| row["seat"].as_u64()).collect())
            .unwrap_or_default();
        for seat in game["board"]["seats"].as_array().expect("seats") {
            let index = seat["seat"].as_u64().expect("seat");
            if Some(index) == you || seat["cards"].is_null() {
                continue;
            }
            assert_eq!(seat["folded"], false, "{viewer} saw folded cards");
            assert!(
                game["board"]["hand"]["tabled"] == true || shown.contains(&index),
                "{viewer} saw cards at stage {stage}"
            );
        }
        if stage != "betting" {
            continue;
        }
        let live = format!("{}{}", game["board"]["seats"], game["board"]["hand"]);
        for (seat, cards) in others {
            if Some(*seat) == you {
                continue;
            }
            for card in cards.get(&hand_no(game)).into_iter().flatten() {
                assert!(
                    !live.contains(&format!("\"{card}\"")),
                    "{viewer} saw {card} of seat {seat} while betting"
                );
            }
        }
    }
    for game in states {
        let you = game["you"].as_u64();
        for entry in game["journal"]["entries"].as_array().into_iter().flatten() {
            if entry["uncontested"] != true {
                continue;
            }
            for row in entry["players"].as_array().into_iter().flatten() {
                if row["seat"].as_u64() != you {
                    assert!(
                        row["cards"].is_null(),
                        "{viewer} saw an unshown hand in the history"
                    );
                }
            }
        }
    }
}

#[tokio::test]
async fn four_players_and_a_spectator_play_to_the_last_stack_without_seeing_a_hidden_card() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let channel_id = server
        .text_channel(&alice, &[&bob, &carol, &dave, &erin])
        .await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let carol_ws = server.connect(&carol).await;
    let dave_ws = server.connect(&dave).await;
    let mut erin_ws = server.connect(&erin).await;

    let session_id = server
        .launch(
            channel_id,
            &alice,
            json!({ "stack": 500, "small_blind": 25, "turn_s": 45 }),
        )
        .await;
    let lobby = alice_ws.game_where(|game| game["phase"] == "lobby").await;
    assert_eq!(lobby["kind"], "poker");
    assert_eq!(lobby["options"]["stack"], 500);
    server.join(session_id, &bob, "player").await;
    server.join(session_id, &carol, "player").await;
    server.join(session_id, &dave, "player").await;
    server.join(session_id, &erin, "spectator").await;
    alice_ws
        .act(
            session_id,
            json!({ "type": "configure", "options": { "stack": 500, "small_blind": 25, "turn_s": 45, "bots": vec!["beginner"; 5] } }),
        )
        .await;
    assert_eq!(alice_ws.rejection().await["error"], "table_full");
    bob_ws.act(session_id, json!({ "type": "start" })).await;
    assert_eq!(bob_ws.rejection().await["error"], "not_host");
    alice_ws.act(session_id, json!({ "type": "start" })).await;
    let first = erin_ws
        .game_where(|game| game["phase"] == "playing" && hand_no(game) == 1)
        .await;
    assert_eq!(first["you"], Value::Null);
    assert!(first["board"]["seats"]
        .as_array()
        .expect("seats")
        .iter()
        .all(|seat| seat["cards"].is_null()));
    assert_eq!(first["board"]["hand"]["small_blind"], 25);
    assert_eq!(first["board"]["total"], 2_000);

    let accounts = [&alice, &bob, &carol, &dave];
    let mut peers = vec![alice_ws, bob_ws, carol_ws, dave_ws];
    for peer in &mut peers {
        peer.pump().await;
    }
    erin_ws.pump().await;
    let to_act = erin_ws.last()["board"]["hand"]["to_act"]
        .as_u64()
        .expect("someone acts");
    let actor = accounts
        .iter()
        .position(|account| seat_of(&erin_ws.last(), account) == Some(to_act))
        .expect("acting player");
    let idle = (actor + 1) % 4;
    peers[idle]
        .act(session_id, json!({ "type": "act", "kind": "fold" }))
        .await;
    assert_eq!(peers[idle].rejection().await["error"], "not_your_turn");
    peers[actor]
        .act(
            session_id,
            json!({ "type": "act", "kind": "raise", "to": 1 }),
        )
        .await;
    assert_eq!(peers[actor].rejection().await["error"], "invalid_bet");

    let mut f5_done = false;
    let mut resume_done = false;
    let mut side_pot = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(300);
    while tokio::time::Instant::now() < deadline {
        for peer in &mut peers {
            peer.pump().await;
        }
        erin_ws.pump().await;
        let watch = erin_ws.last();
        if game_over(&watch) {
            break;
        }
        side_pot |= watch["board"]["hand"]["result"]["pots"]
            .as_array()
            .map_or(0, Vec::len)
            > 1
            || watch["board"]["hand"]["pots"]
                .as_array()
                .map_or(0, Vec::len)
                > 1;
        let number = hand_no(&watch);
        let stage = watch["board"]["hand"]["stage"].as_str().unwrap_or("");
        let all_in = watch["board"]["hand"]["log"]
            .as_array()
            .is_some_and(|log| log.iter().any(|entry| entry["act"] == "all_in"));
        if number == 2 && stage == "betting" && all_in && !f5_done {
            f5_done = true;
            let bob_seat = seat_of(&watch, &bob).expect("bob seat");
            let before = peers[1].last();
            peers[1].socket.close(None).await.ok();
            let mut reloaded = server.connect(&bob).await;
            reloaded.act(session_id, json!({ "type": "sync" })).await;
            let synced = reloaded
                .game_where(|game| game["journal"]["from"] == 0 && hand_no(game) == 2)
                .await;
            assert_eq!(synced["you"], bob_seat);
            assert_eq!(
                synced["board"]["seats"][bob_seat as usize]["cards"],
                before["board"]["seats"][bob_seat as usize]["cards"]
            );
            assert_eq!(
                synced["journal"]["entries"].as_array().map(Vec::len),
                Some(1)
            );
            let old_states = std::mem::take(&mut peers[1].states);
            reloaded.states.splice(0..0, old_states);
            peers[1] = reloaded;
            continue;
        }
        if number == 2 && f5_done && !resume_done && stage == "betting" {
            resume_done = true;
            let carol_seat = seat_of(&watch, &carol).expect("carol seat");
            let gone = peers.remove(2);
            let Peer {
                mut socket,
                states: old_states,
                gateway_session,
                seq,
                ..
            } = gone;
            socket.close(None).await.ok();
            drop(socket);
            server.wait_disconnected(session_id, &carol).await;
            let mut resumed = server.resume(&carol, gateway_session, seq).await;
            let restored = resumed
                .game_where(|game| game["phase"] == "playing" && game["you"] == carol_seat)
                .await;
            assert_eq!(restored["board"]["hand"]["number"], 2);
            assert!(restored["board"]["seats"][carol_seat as usize]["cards"].is_array());
            resumed.states.splice(0..0, old_states);
            peers.insert(2, resumed);
            continue;
        }
        if stage != "betting" {
            tokio::time::sleep(Duration::from_millis(250)).await;
            continue;
        }
        let Some(turn) = watch["board"]["hand"]["to_act"].as_u64() else {
            continue;
        };
        let Some(index) = accounts
            .iter()
            .position(|account| seat_of(&watch, account) == Some(turn))
        else {
            continue;
        };
        let mine = peers[index].last();
        if mine["board"]["hand"]["legal"].is_null() || hand_no(&mine) != number {
            continue;
        }
        let kind = if number == 1 { "fold" } else { "all_in" };
        peers[index]
            .act(session_id, json!({ "type": "act", "kind": kind }))
            .await;
    }
    for peer in &mut peers {
        peer.pump().await;
    }
    erin_ws.pump().await;
    let over = erin_ws.last();
    assert!(game_over(&over), "the match ends: {over}");
    assert!(f5_done && resume_done, "reload and resume were exercised");
    assert!(
        side_pot,
        "an all-in for a different amount built a side pot"
    );
    let ranking = over["board"]["ranking"]
        .as_array()
        .cloned()
        .expect("ranking");
    assert_eq!(ranking.len(), 4);
    let mut ranks: Vec<u64> = ranking
        .iter()
        .filter_map(|row| row["rank"].as_u64())
        .collect();
    ranks.sort_unstable();
    assert_eq!(ranks, vec![1, 2, 3, 4]);
    let winner = &ranking[0];
    assert_eq!(winner["stack"], 2_000);

    let mut owners: Vec<(u64, HashMap<u64, Vec<String>>)> = Vec::new();
    for (index, account) in accounts.iter().enumerate() {
        let seat = seat_of(&over, account).expect("seat");
        owners.push((seat, own_cards(&peers[index].states)));
    }
    assert!(owners.iter().all(|(_, cards)| !cards.is_empty()));
    for (index, name) in ["alice", "bob", "carol", "dave"].iter().enumerate() {
        assert_no_leak(name, &peers[index].states, &owners);
    }
    assert_no_leak("erin", &erin_ws.states, &owners);
    for game in &erin_ws.states {
        if hand_no(game) == 1 {
            assert!(game["board"]["seats"]
                .as_array()
                .expect("seats")
                .iter()
                .all(|seat| seat["cards"].is_null()));
        }
    }

    let result_id = match erin_ws.result_link(channel_id) {
        Some(result_id) => result_id,
        None => {
            erin_ws
                .dispatch_where("MESSAGE_CREATE", |data| {
                    data["content"]
                        .as_str()
                        .is_some_and(|content| content.starts_with("rcord://game/"))
                })
                .await;
            erin_ws.result_link(channel_id).expect("result card")
        }
    };
    let result = server.result(result_id, &erin).await;
    assert_eq!(result["activity_id"], POKER);
    assert_eq!(result["summary"]["kind"], "poker");
    assert_eq!(
        result["summary"]["ranking"].as_array().map(Vec::len),
        Some(4)
    );
    let summary = result["summary"].to_string();
    assert!(!summary.contains("\"cards\""));

    peers[0].act(session_id, json!({ "type": "rematch" })).await;
    let again = erin_ws
        .game_where(|game| game["phase"] == "playing" && game["match"] == 2)
        .await;
    assert_eq!(hand_no(&again), 1);
    assert_eq!(again["board"]["total"], 2_000);
    assert_eq!(
        again["journal"]["entries"].as_array().map(Vec::len),
        Some(0)
    );
}

fn game_over(game: &Value) -> bool {
    game["phase"] == "match_over"
}

#[tokio::test]
async fn a_solo_player_picks_the_bot_levels_and_plays_a_full_hand_against_them() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let channel_id = server.text_channel(&alice, &[]).await;
    let mut alice_ws = server.connect(&alice).await;
    let session_id = server
        .launch(
            channel_id,
            &alice,
            json!({ "bots": ["beginner", "expert"] }),
        )
        .await;
    let lobby = alice_ws.game_where(|game| game["phase"] == "lobby").await;
    assert_eq!(lobby["options"]["bots"], json!(["beginner", "expert"]));
    assert_eq!(lobby["board"]["lobby"]["seats"], 3);
    alice_ws
        .act(
            session_id,
            json!({ "type": "configure", "options": { "bots": ["confirmed", "expert"], "small_blind": 25, "stack": 2000 } }),
        )
        .await;
    let configured = alice_ws
        .game_where(|game| game["options"]["bots"] == json!(["confirmed", "expert"]))
        .await;
    assert_eq!(configured["options"]["small_blind"], 25);
    alice_ws.act(session_id, json!({ "type": "start" })).await;
    let playing = alice_ws.game_where(|game| game["phase"] == "playing").await;
    let labels: Vec<String> = playing["board"]["seats"]
        .as_array()
        .expect("seats")
        .iter()
        .filter_map(|seat| seat["bot"]["label"].as_str().map(str::to_string))
        .collect();
    assert_eq!(labels.len(), 2);
    assert!(labels.contains(&"Robot 1 · Confirmé".to_string()));
    assert!(labels.contains(&"Robot 2 · Expert".to_string()));
    let mut acted = 0;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
    while tokio::time::Instant::now() < deadline {
        alice_ws.pump().await;
        let game = alice_ws.last();
        if game["journal"]["entries"].as_array().map_or(0, Vec::len)
            + game["journal"]["from"].as_u64().unwrap_or(0) as usize
            >= 1
            || game_over(&game)
        {
            break;
        }
        let legal = &game["board"]["hand"]["legal"];
        if legal.is_null() {
            tokio::time::sleep(Duration::from_millis(150)).await;
            continue;
        }
        let kind = if legal["check"] == true {
            "check"
        } else {
            "call"
        };
        alice_ws
            .act(session_id, json!({ "type": "act", "kind": kind }))
            .await;
        acted += 1;
        alice_ws.pump().await;
    }
    let game = alice_ws.last();
    let entry = game["journal"]["entries"][0].clone();
    assert_eq!(entry["number"], 1, "{game}");
    let you = game["you"].as_u64().expect("seated");
    let bot_seats: Vec<u64> = game["board"]["seats"]
        .as_array()
        .expect("seats")
        .iter()
        .filter(|seat| !seat["bot"].is_null())
        .filter_map(|seat| seat["seat"].as_u64())
        .collect();
    let actions = entry["actions"].as_array().cloned().expect("actions");
    assert!(actions.iter().any(|action| bot_seats
        .contains(&action["seat"].as_u64().unwrap_or(99))
        && action["auto"] == false));
    assert!(acted > 0 || actions.iter().any(|action| action["seat"] == you));
    let owners = vec![(you, own_cards(&alice_ws.states))];
    assert_no_leak("alice", &alice_ws.states, &owners);
    for state in &alice_ws.states {
        for seat in state["board"]["seats"].as_array().into_iter().flatten() {
            if !seat["bot"].is_null() && !seat["cards"].is_null() {
                let index = seat["seat"].as_u64().expect("seat");
                let shown = state["board"]["hand"]["tabled"] == true
                    || state["board"]["hand"]["result"]["shown"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| row["seat"] == index));
                assert!(shown, "a bot hand was shown before the showdown");
            }
        }
    }
    assert_eq!(game["board"]["total"], 6_000);
}
