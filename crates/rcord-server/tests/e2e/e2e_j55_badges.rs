use crate::common::{self, connect_async, GatewaySocket};
use rcord_db::repos::activity_time::{self, TimeDelta};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator, UserId};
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
const PASSWORD: &str = "j55 correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(25);
const PUMP: Duration = Duration::from_millis(150);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const OP_VOICE_STATE_UPDATE: u64 = 4;
const OP_ACTIVITY_ACTION: u64 = 15;
const CONNECT4: &str = "rcord:connect4";
const GAME_STATE: &str = "ACTIVITY_GAME_STATE";
const SETTLE: Duration = Duration::from_millis(1_600);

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
    states: Vec<Value>,
}

struct Place {
    guild_id: Snowflake,
    text_id: Snowflake,
    voice_id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j55-unused");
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

fn user_id(account: &Account) -> UserId {
    UserId::from_u64(account.id.as_u64())
}

fn ranked<'a>(details: &'a Value, kind: &str) -> Option<&'a Value> {
    details["ranked_badges"]
        .as_array()
        .and_then(|badges| badges.iter().find(|badge| badge["kind"] == kind))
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
        account: Option<&Account>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(account) = account {
            request = request.header(AUTHORIZATION, format!("Bearer {}", account.token));
        }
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
        self.call(Method::GET, path, Some(account), None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(account), Some(body))
            .await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, Some(account), Some(body))
            .await
    }

    async fn guild(&self, owner: &Account, guests: &[&Account]) -> Place {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Salon des badges" }))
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
        let of_kind = |kind: &str| {
            channels
                .as_array()
                .expect("channels")
                .iter()
                .find(|channel| channel["kind"] == kind)
                .and_then(|channel| channel["id"].snowflake())
                .expect("a channel of that kind")
        };
        Place {
            guild_id,
            text_id: of_kind("text"),
            voice_id: of_kind("voice"),
        }
    }

    async fn join_voice(&self, account: &Account, place: &Place) {
        let (status, body) = self
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": place.guild_id, "channel_id": place.voice_id }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn voice_flags(&self, account: &Account, flags: Value) {
        let (status, body) = self.patch("/voice/state", account, flags).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn seed_voice(&self, account: &Account, secs: i64) {
        let mut left = secs;
        while left > 0 {
            let step = left.min(activity_time::DELTA_MAX_SECS);
            activity_time::add(
                &self.state.db.pool,
                &[TimeDelta {
                    user_id: user_id(account),
                    voice_secs: step,
                    ..TimeDelta::default()
                }],
                1,
            )
            .await
            .expect("seed voice time");
            left -= step;
        }
    }

    async fn totals(&self, account: &Account) -> rcord_proto::full_profile::ActivityTotals {
        activity_time::totals(&self.state.db.pool, user_id(account))
            .await
            .expect("totals")
    }

    async fn details(&self, target: &Account, viewer: &Account, guild: Option<Snowflake>) -> Value {
        let path = match guild {
            Some(guild_id) => format!("/users/{}?guild_id={guild_id}", target.id),
            None => format!("/users/{}", target.id),
        };
        let (status, body) = self.get(&path, viewer).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["details"].clone()
    }

    async fn connect(&self, account: &Account) -> Peer {
        let (socket, _) = connect_async(&self.gateway).await.expect("gateway upgrade");
        let mut peer = Peer {
            socket,
            states: Vec::new(),
        };
        assert_eq!(peer.next_frame().await["op"], OP_HELLO);
        peer.send_op(OP_IDENTIFY, json!({ "token": account.token }))
            .await;
        peer.dispatch_where("READY", |_| true).await;
        peer
    }

    async fn launch(&self, place: &Place, host: &Account) -> Snowflake {
        let (status, launched) = self
            .post(
                &format!("/channels/{}/activities", place.text_id),
                host,
                json!({
                    "activity_id": CONNECT4,
                    "settings": { "series": "single", "opening": "host" }
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{launched}");
        launched["session"]["session_id"]
            .snowflake()
            .expect("session id")
    }
}

impl Peer {
    fn absorb(&mut self, text: String) -> Value {
        let frame: Value = serde_json::from_str(&text).expect("gateway json");
        if frame["op"] == OP_DISPATCH && frame["t"] == GAME_STATE {
            self.states.push(frame["d"]["game"].clone());
        }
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
}

#[tokio::test]
async fn voice_and_stream_time_reach_a_bronze_badge_that_the_owner_can_hide_from_others() {
    let server = spawn_server().await;
    let alice = server.register("j55_vo_alice").await;
    let bob = server.register("j55_vo_bob").await;
    let carol = server.register("j55_vo_carol").await;
    let place = server.guild(&alice, &[&bob, &carol]).await;
    let _alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let _carol_ws = server.connect(&carol).await;

    let fresh = server.details(&alice, &carol, Some(place.guild_id)).await;
    assert_eq!(fresh["badges"], json!(["founder", "guild_moderator"]));
    assert_eq!(fresh["ranked_badges"], json!([]));
    assert!(fresh.get("hide_activity_badges").is_none());
    let pioneer = server.details(&bob, &carol, None).await;
    assert_eq!(pioneer["badges"], json!(["pioneer"]));
    let dave = server.register("j55_vo_dave").await;
    server.guild(&alice, &[&dave]).await;
    let outsider = server.details(&alice, &dave, Some(place.guild_id)).await;
    assert_eq!(outsider["badges"], json!(["founder"]));

    server.seed_voice(&alice, 3_599).await;
    rcord_server::activity_time::checkpoint(&server.state).await;
    server.join_voice(&alice, &place).await;
    tokio::time::sleep(SETTLE).await;
    rcord_server::activity_time::checkpoint(&server.state).await;
    assert_eq!(
        server.totals(&alice).await.voice_secs,
        3_599,
        "alone in a voice channel counts nothing"
    );

    server.join_voice(&bob, &place).await;
    server
        .voice_flags(&alice, json!({ "self_stream": true }))
        .await;
    tokio::time::sleep(SETTLE).await;
    rcord_server::activity_time::checkpoint(&server.state).await;
    let alice_time = server.totals(&alice).await;
    assert!(alice_time.voice_secs >= 3_600, "{alice_time:?}");
    assert!(alice_time.stream_secs >= 1, "{alice_time:?}");
    let bob_time = server.totals(&bob).await;
    assert!(bob_time.voice_secs >= 1, "{bob_time:?}");
    assert_eq!(bob_time.stream_secs, 0);

    bob_ws
        .send_op(
            OP_VOICE_STATE_UPDATE,
            json!({
                "guild_id": place.guild_id,
                "channel_id": place.voice_id,
                "self_mute": true,
                "self_deaf": true,
            }),
        )
        .await;
    let bob_id = user_id(&bob);
    for _ in 0..60 {
        if server
            .state
            .voice
            .time_sample()
            .iter()
            .all(|entry| entry.user_id != bob_id)
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    rcord_server::activity_time::checkpoint(&server.state).await;
    let deafened = server.totals(&bob).await.voice_secs;
    tokio::time::sleep(SETTLE).await;
    rcord_server::activity_time::checkpoint(&server.state).await;
    assert_eq!(
        server.totals(&bob).await.voice_secs,
        deafened,
        "a deafened listener counts nothing"
    );

    let seen = server.details(&alice, &carol, None).await;
    let voice = ranked(&seen, "voice_hours").expect("voice badge");
    assert_eq!(voice["tier"], "bronze");
    assert_eq!(voice["value"], 1);
    assert!(ranked(&seen, "stream_hours").is_none());

    let (status, own) = server
        .patch(
            "/users/@me/profile",
            &alice,
            json!({ "hide_activity_badges": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["hide_activity_badges"], true);
    assert!(ranked(&own, "voice_hours").is_some());
    let hidden = server.details(&alice, &carol, None).await;
    assert_eq!(hidden["ranked_badges"], json!([]));
    assert!(hidden.get("hide_activity_badges").is_none());
    let (status, reread) = server.get("/users/@me/profile", &alice).await;
    assert_eq!(status, StatusCode::OK, "{reread}");
    assert_eq!(reread["hide_activity_badges"], true);

    let (status, refused) = server
        .patch(
            "/users/@me/profile",
            &alice,
            json!({ "hide_activity_badges": "oui" }),
        )
        .await;
    assert!(status.is_client_error(), "{status} {refused}");
    let (status, empty) = server.patch("/users/@me/profile", &alice, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{empty}");
    let (status, _) = server
        .call(
            Method::PATCH,
            "/users/@me/profile",
            None,
            Some(json!({ "hide_activity_badges": false })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, shown) = server
        .patch(
            "/users/@me/profile",
            &alice,
            json!({ "hide_activity_badges": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    let back = server.details(&alice, &carol, None).await;
    assert!(ranked(&back, "voice_hours").is_some());
}

#[tokio::test]
async fn seated_players_of_a_running_game_gain_time_and_the_winner_a_record_badge() {
    let server = spawn_server().await;
    let alice = server.register("j55_ga_alice").await;
    let bob = server.register("j55_ga_bob").await;
    let carol = server.register("j55_ga_carol").await;
    let place = server.guild(&alice, &[&bob, &carol]).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let _carol_ws = server.connect(&carol).await;

    let session_id = server.launch(&place, &alice).await;
    let (status, joined) = server
        .post(
            &format!("/activities/{session_id}/join"),
            &bob,
            json!({ "role": "player" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    tokio::time::sleep(SETTLE).await;
    rcord_server::activity_time::checkpoint(&server.state).await;
    assert_eq!(
        server.totals(&alice).await.game_secs,
        0,
        "a lobby is not a game"
    );

    alice_ws.act(session_id, json!({ "type": "start" })).await;
    alice_ws.game_where(|game| game["phase"] == "playing").await;
    tokio::time::sleep(SETTLE).await;
    rcord_server::activity_time::checkpoint(&server.state).await;
    assert!(server.totals(&alice).await.game_secs >= 1);
    assert!(server.totals(&bob).await.game_secs >= 1);
    assert_eq!(server.totals(&carol).await.game_secs, 0);

    for turn in 0..7 {
        let (peer, column, next) = if turn % 2 == 0 {
            (&mut alice_ws, 0, 1)
        } else {
            (&mut bob_ws, 1, 0)
        };
        peer.act(session_id, json!({ "type": "drop", "column": column }))
            .await;
        if turn < 6 {
            alice_ws
                .game_where(|game| game["board"]["turn"] == next)
                .await;
        }
    }
    alice_ws
        .game_where(|game| game["phase"] == "match_over")
        .await;
    alice_ws.pump().await;
    let mut wins = None;
    for _ in 0..100 {
        let seen = server.details(&alice, &carol, None).await;
        if let Some(badge) = ranked(&seen, "game_wins") {
            wins = Some(badge.clone());
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let wins = wins.expect("a game record badge after the win");
    assert_eq!(wins["tier"], "bronze");
    assert_eq!(wins["value"], 1);
    let loser = server.details(&bob, &carol, None).await;
    assert!(ranked(&loser, "game_wins").is_none());

    let (status, body) = server
        .call(
            Method::PATCH,
            &format!("/guilds/{}/activity-stats", place.guild_id),
            Some(&alice),
            Some(json!({ "enabled": false })),
        )
        .await;
    assert!(status.is_success(), "{status} {body}");
    let hidden = server.details(&alice, &carol, None).await;
    assert!(
        ranked(&hidden, "game_wins").is_none(),
        "a guild without statistics grants no record"
    );
}
