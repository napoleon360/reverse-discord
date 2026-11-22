use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const MEDIA_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_VOICE_STATE_UPDATE: u64 = 4;
const OP_VOICE_SPEAKING: u64 = 13;
const OP_HELLO: u64 = 10;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(40);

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

async fn spawn_sfu() -> SocketAddr {
    spawn_sfu_task().await.0
}

async fn spawn_sfu_task() -> (SocketAddr, tokio::task::JoinHandle<anyhow::Result<()>>) {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let control = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("control socket");
    let control_addr = control.local_addr().expect("control address");
    let running = tokio::spawn(rcord_voice::sfu::serve(
        media,
        control,
        Engine::new(SECRET, candidate),
        SECRET.to_owned(),
    ));
    (control_addr, running)
}

async fn resubscribe(
    server: &TestServer,
    account: &Account,
    speaker: &Speaker,
) -> (StatusCode, Value) {
    server
        .post(
            "/voice/sfu",
            account,
            json!({
                "session": speaker.session,
                "subscriptions": serde_json::to_value(speaker.client.subscriptions()).expect("subscriptions"),
            }),
        )
        .await
}

fn test_config(voice_control_addr: Option<SocketAddr>) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j3-unused");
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
        voice_control_addr: voice_control_addr.map(|addr| addr.to_string()),
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(voice_control_addr: Option<SocketAddr>) -> TestServer {
    let config = test_config(voice_control_addr);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    let app = rcord_server::app::router(state);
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
            .json(&json!({ "username": username, "password": "correct horse battery" }))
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
            .bearer_auth(&account.token);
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

    async fn put(&self, path: &str, account: &Account, body: Option<Value>) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, body).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn invite(&self, owner: &Account, guild_id: Snowflake) -> String {
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK);
        invite["code"].as_str().expect("invite code").to_string()
    }

    async fn create_guild(&self, owner: &Account, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Salle de voix" }))
            .await;
        assert_eq!(status, StatusCode::OK);
        let guild_id = guild["id"].snowflake().expect("guild id");
        if !guests.is_empty() {
            let code = self.invite(owner, guild_id).await;
            for guest in guests {
                let (status, _) = self
                    .post(&format!("/invites/{code}"), guest, json!({}))
                    .await;
                assert_eq!(status, StatusCode::OK);
            }
        }
        guild_id
    }

    async fn voice_channel(&self, account: &Account, guild_id: Snowflake) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK);
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .and_then(|channel| channel["id"].snowflake())
            .expect("voice channel")
    }

    async fn create_voice_channel(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
    ) -> Snowflake {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": "voice" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        channel["id"].snowflake().expect("channel id")
    }

    async fn join_voice(
        &self,
        account: &Account,
        guild_id: Snowflake,
        channel_id: Snowflake,
    ) -> Value {
        let (status, joined) = self
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": guild_id, "channel_id": channel_id }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        joined
    }

    async fn role(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        permissions: Permissions,
        position: i32,
    ) -> Snowflake {
        let (status, role) = self
            .post(
                &format!("/guilds/{guild_id}/roles"),
                owner,
                json!({ "name": name, "permissions": permissions.bits(), "position": position }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{role}");
        role["id"].snowflake().expect("role id")
    }

    async fn grant(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        member: &Account,
        role_id: Snowflake,
    ) {
        let (status, _) = self
            .put(
                &format!("/guilds/{guild_id}/members/{}/roles/{role_id}", member.id),
                owner,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }

    async fn moderate(
        &self,
        actor: &Account,
        guild_id: Snowflake,
        target: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.patch(
            &format!("/guilds/{guild_id}/voice-states/{}", target.id),
            actor,
            body,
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

async fn next_dispatch(socket: &mut Socket, event: &str) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event {
            return frame;
        }
    }
}

async fn absent_dispatch(socket: &mut Socket, event: &str, period: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + period;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return true;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH && frame["t"] == event {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => return true,
        }
    }
}

async fn whisper_update(socket: &mut Socket, from: Snowflake) -> Value {
    loop {
        let frame = next_dispatch(socket, "VOICE_WHISPER_UPDATE").await;
        if frame["d"]["user_id"].snowflake() == Some(from) {
            return frame["d"]["targets"].clone();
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

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    let ready = next_dispatch(&mut socket, "READY").await;
    (socket, ready)
}

async fn voice_state_where(
    socket: &mut Socket,
    user_id: Snowflake,
    check: impl Fn(&Value) -> bool,
) -> Value {
    loop {
        let frame = next_dispatch(socket, "VOICE_STATE_UPDATE").await;
        if frame["d"]["user_id"].snowflake() == Some(user_id) && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

struct Speaker {
    client: SfuClient,
    socket: UdpSocket,
    session: Option<String>,
}

impl Speaker {
    async fn bind(user_id: Snowflake) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("client socket");
        let local = socket.local_addr().expect("client address");
        Self {
            client: SfuClient::new(user_id, local, Instant::now()),
            socket,
            session: None,
        }
    }

    fn service(&mut self) {
        let mut buf = [0u8; 2048];
        loop {
            let now = Instant::now();
            if self.client.next_timeout() <= now {
                self.client.timeout(now);
            }
            let socket = &self.socket;
            self.client.drain(&mut |destination, payload| {
                let _ = socket.try_send_to(payload, destination);
            });
            match self.socket.try_recv_from(&mut buf) {
                Ok((len, source)) => {
                    self.client.handle(Instant::now(), source, &buf[..len]);
                }
                Err(_) => return,
            }
        }
    }

    fn speak(&mut self, payload: &[u8]) -> bool {
        let sent = self.client.send_frame(Instant::now(), payload);
        self.service();
        sent
    }
}

async fn settle(speakers: &mut [&mut Speaker], until: impl Fn(&[&mut Speaker]) -> bool) -> bool {
    let deadline = Instant::now() + MEDIA_TIMEOUT;
    while Instant::now() < deadline {
        for speaker in speakers.iter_mut() {
            speaker.service();
        }
        if until(speakers) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    until(speakers)
}

async fn idle(speakers: &mut [&mut Speaker], period: Duration) {
    let deadline = Instant::now() + period;
    while Instant::now() < deadline {
        for speaker in speakers.iter_mut() {
            speaker.service();
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

async fn negotiate(
    server: &TestServer,
    account: &Account,
    speaker: &mut Speaker,
    token: Option<&str>,
    sources: &[Snowflake],
) -> (StatusCode, Value) {
    let Some((sdp, subscriptions)) = speaker.client.offer(sources) else {
        return (StatusCode::OK, Value::Null);
    };
    let body = json!({
        "token": token,
        "session": if token.is_some() { None } else { speaker.session.clone() },
        "sdp": sdp,
        "subscriptions": serde_json::to_value(&subscriptions).expect("subscriptions"),
    });
    let (status, answer) = server.post("/voice/sfu", account, body).await;
    if status == StatusCode::OK {
        assert!(speaker
            .client
            .accept(answer["sdp"].as_str().expect("answer sdp")));
        speaker.session = answer["session"].as_str().map(str::to_owned);
    }
    (status, answer)
}

async fn enter(
    server: &TestServer,
    account: &Account,
    speaker: &mut Speaker,
    guild_id: Snowflake,
    channel_id: Snowflake,
    sources: &[Snowflake],
) {
    let joined = server.join_voice(account, guild_id, channel_id).await;
    assert_eq!(joined["mode"], "sfu", "{joined}");
    let token = joined["token"].as_str().expect("voice token").to_owned();
    let (status, answer) = negotiate(server, account, speaker, Some(&token), sources).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(answer["sdp"]
        .as_str()
        .is_some_and(|sdp| sdp.contains("a=ice-lite")));
}

async fn hears(
    listener: &mut Speaker,
    others: &mut [&mut Speaker],
    from: Snowflake,
    before: u64,
) -> bool {
    let mut all: Vec<&mut Speaker> = others.iter_mut().map(|speaker| &mut **speaker).collect();
    all.push(listener);
    let index = all.len() - 1;
    settle(&mut all, |speakers| {
        speakers[index].client.frames_from(from) > before
    })
    .await
}

#[tokio::test]
async fn sfu_sessions_relay_srtp_audio_between_participants() {
    let control = spawn_sfu().await;
    let server = spawn_server(Some(control)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let erin = server.register("erin").await;
    let guild_id = server.create_guild(&alice, &[&bob, &carol, &erin]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut carol_ws, _) = connect_as(&server, &carol).await;
    let (_erin_ws, _) = connect_as(&server, &erin).await;

    let (status, _) = server
        .post("/voice/sfu", &alice, json!({ "token": "x", "sdp": "v=0" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let mut a = Speaker::bind(alice.id).await;
    let mut b = Speaker::bind(bob.id).await;
    let mut c = Speaker::bind(carol.id).await;
    enter(&server, &alice, &mut a, guild_id, lobby, &[]).await;
    let joined = server.join_voice(&bob, guild_id, lobby).await;
    assert_eq!(joined["mode"], "sfu");
    assert_eq!(joined["participants"], json!([alice.id]));
    let bob_token = joined["token"].as_str().expect("token").to_owned();
    let alice_token = server.join_voice(&alice, guild_id, lobby).await["token"]
        .as_str()
        .expect("token")
        .to_owned();
    let (status, _) = negotiate(&server, &bob, &mut b, Some(&alice_token), &[alice.id]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = negotiate(&server, &bob, &mut b, Some("00ff"), &[alice.id]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, answer) = negotiate(&server, &bob, &mut b, Some(&bob_token), &[alice.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (status, refused) = negotiate(
        &server,
        &bob,
        &mut b,
        Some(&bob_token),
        &[alice.id, carol.id],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    enter(
        &server,
        &carol,
        &mut c,
        guild_id,
        lobby,
        &[alice.id, bob.id],
    )
    .await;
    for (account, speaker, sources) in [
        (&alice, &mut a, [bob.id, carol.id]),
        (&bob, &mut b, [alice.id, carol.id]),
    ] {
        let (status, answer) = negotiate(&server, account, speaker, None, &sources).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
    assert!(
        settle(&mut [&mut a, &mut b, &mut c], |speakers| speakers
            .iter()
            .all(|speaker| speaker.client.connected()))
        .await
    );

    assert!(a.speak(b"alice speaks"));
    assert!(hears(&mut b, &mut [&mut a, &mut c], alice.id, 0).await);
    assert!(hears(&mut c, &mut [&mut a, &mut b], alice.id, 0).await);
    assert_eq!(
        b.client.last_payload_from(alice.id),
        Some(b"alice speaks".as_slice())
    );
    assert_eq!(
        c.client.last_payload_from(alice.id),
        Some(b"alice speaks".as_slice())
    );
    assert_eq!(a.client.frames_from(alice.id), 0);

    assert!(b.speak(b"bob answers"));
    assert!(hears(&mut a, &mut [&mut b, &mut c], bob.id, 0).await);
    assert!(hears(&mut c, &mut [&mut a, &mut b], bob.id, 0).await);
    assert_eq!(
        a.client.last_payload_from(bob.id),
        Some(b"bob answers".as_slice())
    );

    send_op(
        &mut bob_ws,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": lobby, "self_mute": true }),
    )
    .await;
    voice_state_where(&mut alice_ws, bob.id, |state| state["self_mute"] == true).await;
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    let heard = a.client.frames_from(bob.id);
    b.speak(b"muted words");
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    assert_eq!(a.client.frames_from(bob.id), heard);
    assert_eq!(
        c.client.last_payload_from(bob.id),
        Some(b"bob answers".as_slice())
    );

    send_op(
        &mut carol_ws,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": lobby, "self_deaf": true }),
    )
    .await;
    voice_state_where(&mut alice_ws, carol.id, |state| state["self_deaf"] == true).await;
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    let carol_heard = c.client.frames_from(alice.id);
    let bob_heard = b.client.frames_from(alice.id);
    a.speak(b"only bob hears this");
    assert!(hears(&mut b, &mut [&mut a, &mut c], alice.id, bob_heard).await);
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    assert_eq!(c.client.frames_from(alice.id), carol_heard);

    let (status, _) = server.post("/voice/leave", &carol, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    voice_state_where(&mut alice_ws, carol.id, |state| {
        state["channel_id"].is_null()
    })
    .await;
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    let carol_heard = c.client.frames_from(alice.id);
    let bob_heard = b.client.frames_from(alice.id);
    a.speak(b"after carol left");
    assert!(hears(&mut b, &mut [&mut a, &mut c], alice.id, bob_heard).await);
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    assert_eq!(c.client.frames_from(alice.id), carol_heard);

    let mut e = Speaker::bind(erin.id).await;
    enter(&server, &erin, &mut e, guild_id, lobby, &[alice.id, bob.id]).await;
    assert!(a.client.reassign(carol.id, erin.id));
    let (status, updated) = resubscribe(&server, &alice, &a).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert!(updated["sdp"].is_null());
    assert_eq!(updated["session"].as_str(), a.session.as_deref());
    let (status, _) = server
        .post(
            "/voice/sfu",
            &alice,
            json!({ "session": "0".repeat(32), "subscriptions": [] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        settle(&mut [&mut a, &mut b, &mut e], |speakers| speakers
            .iter()
            .all(|speaker| speaker.client.connected()))
        .await
    );
    e.speak(b"erin on the recycled receiver");
    assert!(hears(&mut a, &mut [&mut b, &mut e], erin.id, 0).await);
    assert_eq!(
        a.client.last_payload_from(erin.id),
        Some(b"erin on the recycled receiver".as_slice())
    );
}

#[tokio::test]
async fn losing_the_sfu_mid_call_switches_the_room_to_peer_to_peer() {
    let (control, sfu) = spawn_sfu_task().await;
    let server = spawn_server(Some(control)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, &[&bob, &carol]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (_bob_ws, _) = connect_as(&server, &bob).await;
    let mut a = Speaker::bind(alice.id).await;
    let mut b = Speaker::bind(bob.id).await;
    enter(&server, &alice, &mut a, guild_id, lobby, &[]).await;
    let joined = server.join_voice(&bob, guild_id, lobby).await;
    assert_eq!(joined["mode"], "sfu");
    let token = joined["token"].as_str().expect("token").to_owned();

    sfu.abort();
    let _ = sfu.await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let (status, _) = negotiate(&server, &bob, &mut b, Some(&token), &[alice.id]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let switched = next_dispatch(&mut alice_ws, "VOICE_MODE_UPDATE").await;
    assert_eq!(switched["d"]["mode"], "p2p");
    assert_eq!(switched["d"]["channel_id"].snowflake(), Some(lobby));
    assert_eq!(switched["d"]["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(
        server.join_voice(&bob, guild_id, lobby).await["mode"],
        "p2p"
    );
    assert_eq!(
        server.join_voice(&carol, guild_id, lobby).await["mode"],
        "p2p"
    );
    let (status, _) = negotiate(&server, &alice, &mut a, None, &[bob.id]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn leaving_and_rejoining_at_once_keeps_the_new_sfu_session() {
    let control = spawn_sfu().await;
    let server = spawn_server(Some(control)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, &[&bob]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let (_alice_ws, _) = connect_as(&server, &alice).await;
    let (_bob_ws, _) = connect_as(&server, &bob).await;
    let mut a = Speaker::bind(alice.id).await;
    let mut b = Speaker::bind(bob.id).await;
    enter(&server, &alice, &mut a, guild_id, lobby, &[]).await;
    enter(&server, &bob, &mut b, guild_id, lobby, &[alice.id]).await;
    let (status, _) = negotiate(&server, &alice, &mut a, None, &[bob.id]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        settle(&mut [&mut a, &mut b], |speakers| speakers
            .iter()
            .all(|speaker| speaker.client.connected()))
        .await
    );
    b.speak(b"before leaving");
    assert!(hears(&mut a, &mut [&mut b], bob.id, 0).await);

    let (status, _) = server.post("/voice/leave", &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let mut again = Speaker::bind(bob.id).await;
    enter(&server, &bob, &mut again, guild_id, lobby, &[alice.id]).await;
    assert!(
        settle(&mut [&mut a, &mut again], |speakers| speakers[1]
            .client
            .connected())
        .await
    );
    idle(&mut [&mut a, &mut again], QUIET).await;
    let heard = a.client.frames_from(bob.id);
    again.speak(b"back at once");
    assert!(hears(&mut a, &mut [&mut again], bob.id, heard).await);
    assert_eq!(
        a.client.last_payload_from(bob.id),
        Some(b"back at once".as_slice())
    );
}

#[tokio::test]
async fn an_unreachable_sfu_leaves_voice_in_peer_to_peer_mode() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let absent = listener.local_addr().expect("address");
    drop(listener);
    let server = spawn_server(Some(absent)).await;
    let alice = server.register("alice").await;
    let guild_id = server.create_guild(&alice, &[]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let joined = server.join_voice(&alice, guild_id, lobby).await;
    assert_eq!(joined["mode"], "p2p");
    assert!(joined["token"].is_string());
    let mut a = Speaker::bind(alice.id).await;
    let token = joined["token"].as_str().expect("token").to_owned();
    let (status, _) = negotiate(&server, &alice, &mut a, Some(&token), &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let unconfigured = spawn_server(None).await;
    let bob = unconfigured.register("bob").await;
    let guild_id = unconfigured.create_guild(&bob, &[]).await;
    let lobby = unconfigured.voice_channel(&bob, guild_id).await;
    assert_eq!(
        unconfigured.join_voice(&bob, guild_id, lobby).await["mode"],
        "p2p"
    );
}

#[tokio::test]
async fn guild_create_carries_the_voice_states_of_the_guild() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let dave = server.register("dave").await;
    let guild_id = server.create_guild(&alice, &[&bob]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let (_alice_ws, _) = connect_as(&server, &alice).await;
    let (_bob_ws, _) = connect_as(&server, &bob).await;
    server.join_voice(&alice, guild_id, lobby).await;
    server.join_voice(&bob, guild_id, lobby).await;
    let (status, _) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            json!({ "server_mute": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (mut dave_ws, ready) = connect_as(&server, &dave).await;
    assert_eq!(ready["d"]["voice_states"], json!([]));
    let code = server.invite(&alice, guild_id).await;
    let (status, _) = server
        .post(&format!("/invites/{code}"), &dave, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let created = next_dispatch(&mut dave_ws, "GUILD_CREATE").await;
    let states = created["d"]["voice_states"]
        .as_array()
        .expect("voice states in GUILD_CREATE")
        .clone();
    let mut users: Vec<Snowflake> = states
        .iter()
        .filter_map(|state| state["user_id"].snowflake())
        .collect();
    users.sort_unstable();
    let mut expected = vec![alice.id, bob.id];
    expected.sort_unstable();
    assert_eq!(users, expected);
    for state in &states {
        assert_eq!(state["guild_id"].snowflake(), Some(guild_id));
        assert_eq!(state["channel_id"].snowflake(), Some(lobby));
        let is_bob = state["user_id"].snowflake() == Some(bob.id);
        assert_eq!(state["server_mute"], is_bob);
        assert_eq!(state["server_deaf"], false);
    }
}

#[tokio::test]
async fn voice_moderation_mutes_deafens_moves_and_disconnects_within_the_hierarchy() {
    let control = spawn_sfu().await;
    let server = spawn_server(Some(control)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let erin = server.register("erin").await;
    let stranger = server.register("stranger").await;
    let guild_id = server.create_guild(&alice, &[&bob, &carol, &erin]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let stage = server.create_voice_channel(&alice, guild_id, "Scène").await;
    let closed = server.create_voice_channel(&alice, guild_id, "Privé").await;
    let (status, _) = server
        .put(
            &format!("/channels/{closed}/overwrites/{}", bob.id),
            &alice,
            Some(
                json!({ "target_kind": "member", "allow": 0, "deny": Permissions::CONNECT.bits() }),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let moderators = server
        .role(
            &alice,
            guild_id,
            "Modération",
            Permissions::MUTE_MEMBERS | Permissions::DEAFEN_MEMBERS | Permissions::MOVE_MEMBERS,
            5,
        )
        .await;
    let seniors = server
        .role(&alice, guild_id, "Anciens", Permissions::empty(), 10)
        .await;
    server.grant(&alice, guild_id, &carol, moderators).await;
    server.grant(&alice, guild_id, &erin, seniors).await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (_bob_ws, _) = connect_as(&server, &bob).await;
    let (_carol_ws, _) = connect_as(&server, &carol).await;
    let (_erin_ws, _) = connect_as(&server, &erin).await;

    let mut a = Speaker::bind(alice.id).await;
    let mut b = Speaker::bind(bob.id).await;
    enter(&server, &alice, &mut a, guild_id, lobby, &[]).await;
    enter(&server, &bob, &mut b, guild_id, lobby, &[alice.id]).await;
    let (status, _) = negotiate(&server, &alice, &mut a, None, &[bob.id]).await;
    assert_eq!(status, StatusCode::OK);
    server.join_voice(&erin, guild_id, lobby).await;
    assert!(
        settle(&mut [&mut a, &mut b], |speakers| speakers
            .iter()
            .all(|speaker| speaker.client.connected()))
        .await
    );
    b.speak(b"bob before moderation");
    assert!(hears(&mut a, &mut [&mut b], bob.id, 0).await);

    let (status, _) = server
        .moderate(&bob, guild_id, &carol, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .moderate(&carol, guild_id, &alice, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .moderate(&carol, guild_id, &erin, json!({ "server_deaf": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .moderate(&carol, guild_id, &bob, json!({ "channel_id": closed }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .moderate(&stranger, guild_id, &bob, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .moderate(&carol, guild_id, &stranger, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.moderate(&carol, guild_id, &bob, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .moderate(
            &carol,
            guild_id,
            &bob,
            json!({ "channel_id": stage, "disconnect": true }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .moderate(&carol, guild_id, &carol, json!({ "disconnect": true }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, muted) = server
        .moderate(&carol, guild_id, &bob, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{muted}");
    assert_eq!(muted["server_mute"], true);
    assert_eq!(muted["channel_id"].snowflake(), Some(lobby));
    voice_state_where(&mut alice_ws, bob.id, |state| state["server_mute"] == true).await;
    idle(&mut [&mut a, &mut b], QUIET).await;
    let heard = a.client.frames_from(bob.id);
    b.speak(b"silenced by the server");
    idle(&mut [&mut a, &mut b], QUIET).await;
    assert_eq!(a.client.frames_from(bob.id), heard);

    let (status, deafened) = server
        .moderate(
            &carol,
            guild_id,
            &bob,
            json!({ "server_mute": false, "server_deaf": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deafened["server_mute"], false);
    assert_eq!(deafened["server_deaf"], true);
    voice_state_where(&mut alice_ws, bob.id, |state| state["server_deaf"] == true).await;
    idle(&mut [&mut a, &mut b], QUIET).await;
    let bob_heard = b.client.frames_from(alice.id);
    a.speak(b"bob is deafened");
    b.speak(b"bob can still talk");
    assert!(hears(&mut a, &mut [&mut b], bob.id, heard).await);
    idle(&mut [&mut a, &mut b], QUIET).await;
    assert_eq!(b.client.frames_from(alice.id), bob_heard);

    let (status, undeafened) = server
        .moderate(&carol, guild_id, &bob, json!({ "server_deaf": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(undeafened["server_deaf"], false);
    voice_state_where(&mut alice_ws, bob.id, |state| state["server_deaf"] == false).await;

    let (status, moved) = server
        .moderate(&carol, guild_id, &bob, json!({ "channel_id": stage }))
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["channel_id"].snowflake(), Some(stage));
    voice_state_where(&mut alice_ws, bob.id, |state| {
        state["channel_id"].snowflake() == Some(stage)
    })
    .await;
    idle(&mut [&mut a, &mut b], QUIET).await;
    let heard = a.client.frames_from(bob.id);
    b.speak(b"bob was moved away");
    idle(&mut [&mut a, &mut b], QUIET).await;
    assert_eq!(a.client.frames_from(bob.id), heard);
    let rejoined = server.join_voice(&bob, guild_id, stage).await;
    assert_eq!(rejoined["participants"], json!([]));

    let (status, gone) = server
        .moderate(&carol, guild_id, &bob, json!({ "disconnect": true }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(gone["channel_id"].is_null());
    voice_state_where(&mut alice_ws, bob.id, |state| state["channel_id"].is_null()).await;
    let (status, _) = server
        .moderate(&carol, guild_id, &bob, json!({ "disconnect": true }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, persisted) = server
        .moderate(&carol, guild_id, &bob, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(persisted["channel_id"].is_null());
    assert_eq!(persisted["server_mute"], true);
    server.join_voice(&bob, guild_id, lobby).await;
    let rejoined = voice_state_where(&mut alice_ws, bob.id, |state| {
        state["channel_id"].snowflake() == Some(lobby)
    })
    .await;
    assert_eq!(rejoined["server_mute"], true);

    let (status, own) = server
        .moderate(&carol, guild_id, &carol, json!({ "server_mute": true }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(own["server_mute"], true);
}

#[tokio::test]
async fn members_losing_view_or_connect_are_evicted_from_voice() {
    let server = spawn_server(None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, &[&bob]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (_bob_ws, _) = connect_as(&server, &bob).await;
    server.join_voice(&alice, guild_id, lobby).await;
    server.join_voice(&bob, guild_id, lobby).await;
    voice_state_where(&mut alice_ws, bob.id, |state| {
        state["channel_id"].snowflake() == Some(lobby)
    })
    .await;

    let (status, _) = server
        .put(
            &format!("/channels/{lobby}/overwrites/{}", bob.id),
            &alice,
            Some(
                json!({ "target_kind": "member", "allow": 0, "deny": Permissions::CONNECT.bits() }),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    voice_state_where(&mut alice_ws, bob.id, |state| state["channel_id"].is_null()).await;
    let (status, _) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id, "channel_id": lobby }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = server
        .delete(&format!("/channels/{lobby}/overwrites/{}", bob.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    server.join_voice(&bob, guild_id, lobby).await;
    voice_state_where(&mut alice_ws, bob.id, |state| {
        state["channel_id"].snowflake() == Some(lobby)
    })
    .await;

    let (status, everyone) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{guild_id}"),
            &alice,
            json!({ "permissions": (Permissions::everyone_default() - Permissions::VIEW_CHANNEL).bits() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{everyone}");
    voice_state_where(&mut alice_ws, bob.id, |state| state["channel_id"].is_null()).await;
    let (status, _) = server
        .post(
            "/voice/join",
            &alice,
            json!({ "guild_id": guild_id, "channel_id": lobby }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_whisper_reaches_its_target_only_through_the_sfu() {
    let control = spawn_sfu().await;
    let server = spawn_server(Some(control)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let erin = server.register("erin").await;
    let guild_id = server.create_guild(&alice, &[&bob, &carol, &erin]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut carol_ws, _) = connect_as(&server, &carol).await;

    let mut a = Speaker::bind(alice.id).await;
    let mut b = Speaker::bind(bob.id).await;
    let mut c = Speaker::bind(carol.id).await;
    enter(&server, &alice, &mut a, guild_id, lobby, &[]).await;
    enter(&server, &bob, &mut b, guild_id, lobby, &[alice.id]).await;
    enter(
        &server,
        &carol,
        &mut c,
        guild_id,
        lobby,
        &[alice.id, bob.id],
    )
    .await;
    let (status, answer) = negotiate(&server, &alice, &mut a, None, &[bob.id, carol.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(
        settle(&mut [&mut a, &mut b, &mut c], |speakers| speakers
            .iter()
            .all(|speaker| speaker.client.connected()))
        .await
    );
    assert!(a.speak(b"to everyone"));
    assert!(hears(&mut b, &mut [&mut a, &mut c], alice.id, 0).await);
    assert!(hears(&mut c, &mut [&mut a, &mut b], alice.id, 0).await);

    let crowd: Vec<String> = (1_000..1_011).map(|id| id.to_string()).collect();
    for (label, body) in [
        ("empty", json!({})),
        ("self", json!({ "whisper_targets": [alice.id] })),
        ("absent", json!({ "whisper_targets": [erin.id] })),
        ("crowd", json!({ "whisper_targets": crowd })),
    ] {
        let (status, refused) = server.patch("/voice/state", &alice, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{label}: {refused}");
    }
    let (status, refused) = server
        .patch(
            "/voice/state",
            &erin,
            json!({ "whisper_targets": [bob.id] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let (status, body) = server
        .patch(
            "/voice/state",
            &alice,
            json!({ "whisper_targets": [bob.id] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        whisper_update(&mut alice_ws, alice.id).await,
        json!([bob.id])
    );
    assert_eq!(whisper_update(&mut bob_ws, alice.id).await, json!([bob.id]));
    let quieted = next_dispatch(&mut carol_ws, "VOICE_SPEAKING").await;
    assert_eq!(quieted["d"]["user_id"].snowflake(), Some(alice.id));
    assert_eq!(quieted["d"]["speaking"], false);
    assert!(absent_dispatch(&mut carol_ws, "VOICE_WHISPER_UPDATE", QUIET).await);

    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    let carol_heard = c.client.frames_from(alice.id);
    let bob_heard = b.client.frames_from(alice.id);
    for _ in 0..5 {
        a.speak(b"only for bob");
    }
    assert!(hears(&mut b, &mut [&mut a, &mut c], alice.id, bob_heard).await);
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    assert_eq!(c.client.frames_from(alice.id), carol_heard);
    assert_eq!(
        b.client.last_payload_from(alice.id),
        Some(b"only for bob".as_slice())
    );

    let (status, answer) = negotiate(&server, &alice, &mut a, None, &[bob.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    let bob_heard = b.client.frames_from(alice.id);
    for _ in 0..5 {
        a.speak(b"still only for bob");
    }
    assert!(hears(&mut b, &mut [&mut a, &mut c], alice.id, bob_heard).await);
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    assert_eq!(c.client.frames_from(alice.id), carol_heard);

    send_op(
        &mut alice_ws,
        OP_VOICE_SPEAKING,
        json!({ "speaking": true }),
    )
    .await;
    loop {
        let frame = next_dispatch(&mut bob_ws, "VOICE_SPEAKING").await;
        if frame["d"]["speaking"] == true {
            assert_eq!(frame["d"]["user_id"].snowflake(), Some(alice.id));
            break;
        }
    }
    assert!(absent_dispatch(&mut carol_ws, "VOICE_SPEAKING", QUIET).await);

    send_op(
        &mut alice_ws,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": lobby, "whisper_targets": [] }),
    )
    .await;
    assert_eq!(whisper_update(&mut bob_ws, alice.id).await, json!([]));
    assert_eq!(whisper_update(&mut alice_ws, alice.id).await, json!([]));
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    a.speak(b"back to everyone");
    assert!(hears(&mut c, &mut [&mut a, &mut b], alice.id, carol_heard).await);
    assert_eq!(
        c.client.last_payload_from(alice.id),
        Some(b"back to everyone".as_slice())
    );

    send_op(
        &mut alice_ws,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": lobby, "whisper_targets": [bob.id] }),
    )
    .await;
    assert_eq!(whisper_update(&mut bob_ws, alice.id).await, json!([bob.id]));
    let (status, _) = server.post("/voice/leave", &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(whisper_update(&mut bob_ws, alice.id).await, json!([]));
    assert_eq!(
        whisper_update(&mut alice_ws, alice.id).await,
        json!([bob.id])
    );
    assert_eq!(whisper_update(&mut alice_ws, alice.id).await, json!([]));
}

#[tokio::test]
async fn a_whisper_the_sfu_cannot_apply_is_refused_and_never_announced() {
    let (control, sfu) = spawn_sfu_task().await;
    let server = spawn_server(Some(control)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, &[&bob]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let (_alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let mut a = Speaker::bind(alice.id).await;
    enter(&server, &alice, &mut a, guild_id, lobby, &[]).await;
    assert_eq!(
        server.join_voice(&bob, guild_id, lobby).await["mode"],
        "sfu"
    );

    sfu.abort();
    let _ = sfu.await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let (status, body) = server
        .patch(
            "/voice/state",
            &alice,
            json!({ "whisper_targets": [bob.id] }),
        )
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(absent_dispatch(&mut bob_ws, "VOICE_WHISPER_UPDATE", QUIET).await);
    let (status, body) = server
        .patch(
            "/voice/state",
            &alice,
            json!({ "whisper_targets": [bob.id] }),
        )
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    let (status, body) = server
        .patch("/voice/state", &alice, json!({ "whisper_targets": [] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(absent_dispatch(&mut bob_ws, "VOICE_WHISPER_UPDATE", QUIET).await);
}
