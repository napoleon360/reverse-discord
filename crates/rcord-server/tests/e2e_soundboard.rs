use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::soundboard::{SOUND_MAX_BYTES, VOICE_SOUNDBOARD};
use rcord_proto::voice::VoiceTokenClaims;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use reqwest::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "correct horse battery";
const BOUNDARY: &str = "rcordsoundboundary";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(150);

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
    files: PathBuf,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-e2e-soundboard-{label}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("attachments")).expect("scratch directory");
    directory
}

fn test_config(root: &Path, voice_control_addr: Option<SocketAddr>) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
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

async fn spawn_sfu() -> SocketAddr {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let control = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("control socket");
    let control_addr = control.local_addr().expect("control address");
    tokio::spawn(rcord_voice::sfu::serve(
        media,
        control,
        Engine::new(SECRET, candidate),
        SECRET.to_owned(),
    ));
    control_addr
}

async fn spawn_server(label: &str, voice_control_addr: Option<SocketAddr>) -> TestServer {
    let files = scratch(label);
    let config = test_config(&files, voice_control_addr);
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
        files,
    }
}

fn wav(duration_ms: u32) -> Vec<u8> {
    let rate = 8_000u32;
    let data_len = rate * 2 * duration_ms / 1000;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data_len).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data_len.to_le_bytes());
    out.resize(out.len() + data_len as usize, 0x10);
    out
}

fn multipart(fields: &[(&str, &str)], file: Option<(&str, &[u8])>) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some((filename, bytes)) = file {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

impl TestServer {
    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/register", self.http))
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
            .request(method, format!("{}/api/v1{path}", self.http))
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

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn upload(
        &self,
        account: &Account,
        guild_id: Snowflake,
        body: Vec<u8>,
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .post(format!("{}/api/v1/guilds/{guild_id}/sounds", self.http))
            .bearer_auth(&account.token)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(body)
            .send()
            .await
            .expect("upload request");
        let status = response.status();
        let text = response.text().await.expect("upload body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn guild_with_voice(
        &self,
        owner: &Account,
        members: &[&Account],
    ) -> (Snowflake, Snowflake) {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": "Sons" })).await;
        assert_eq!(status, StatusCode::OK, "guild: {guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "invite: {invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "join: {joined}");
        }
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "channels: {channels}");
        let channel_id = channels
            .as_array()
            .expect("channel list")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .and_then(|channel| channel["id"].snowflake())
            .expect("voice channel");
        (guild_id, channel_id)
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
        assert_eq!(status, StatusCode::OK, "voice join: {joined}");
        joined
    }

    fn sound_file(&self, stored: &str) -> PathBuf {
        self.files.join("sounds").join(stored)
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

async fn dispatch_where(socket: &mut Socket, event: &str, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(identify.to_string().into()))
        .await
        .expect("identify");
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

fn audit_actions(page: &Value) -> Vec<String> {
    page["entries"]
        .as_array()
        .expect("audit entries")
        .iter()
        .filter_map(|entry| entry["action_type"].as_str().map(str::to_string))
        .collect()
}

#[tokio::test]
async fn guild_sounds_are_uploaded_checked_served_played_and_removed() {
    let server = spawn_server("guild", None).await;
    let alice = server.register("alice_sound").await;
    let bob = server.register("bob_sound").await;
    let carol = server.register("carol_sound").await;
    let (guild_id, channel_id) = server.guild_with_voice(&alice, &[&bob]).await;
    let sounds = format!("/guilds/{guild_id}/sounds");

    let (status, listed) = server.get(&sounds, &bob).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed, json!([]));
    assert_eq!(server.get(&sounds, &carol).await.0, StatusCode::NOT_FOUND);

    let clip = wav(1_200);
    let (status, refused) = server
        .upload(
            &bob,
            guild_id,
            multipart(&[("name", "Bip")], Some(("bip.wav", &clip))),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let (status, created) = server
        .upload(
            &alice,
            guild_id,
            multipart(
                &[("name", " Bip "), ("emoji", "🔔"), ("volume", "0.5")],
                Some(("bip.wav", &clip)),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let sound_id = created["id"].snowflake().expect("sound id");
    assert_eq!(created["name"], "Bip");
    assert_eq!(created["emoji"], "🔔");
    assert_eq!(created["duration_ms"], 1_200);
    assert_eq!(created["volume"], 0.5);
    assert_eq!(created["content_type"], "audio/wav");
    assert_eq!(created["uploader_id"].snowflake(), Some(alice.id));
    assert_eq!(created["guild_id"].snowflake(), Some(guild_id));
    let stored = format!("{sound_id}_wav");
    assert_eq!(
        std::fs::read(server.sound_file(&stored)).expect("stored clip"),
        clip
    );

    let oversized = vec![0u8; SOUND_MAX_BYTES + 1];
    let too_long = wav(5_200);
    for (fields, file, expected) in [
        (
            vec![("name", "Gros")],
            Some(oversized.as_slice()),
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        (
            vec![("name", "Long")],
            Some(too_long.as_slice()),
            StatusCode::BAD_REQUEST,
        ),
        (
            vec![("name", "Texte")],
            Some(b"ceci n'est pas un son".as_slice()),
            StatusCode::BAD_REQUEST,
        ),
        (vec![], Some(clip.as_slice()), StatusCode::BAD_REQUEST),
        (vec![("name", "Muet")], None, StatusCode::BAD_REQUEST),
        (
            vec![("name", "Fort"), ("volume", "3")],
            Some(clip.as_slice()),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let file = file.map(|bytes| ("son.bin", bytes));
        let (status, body) = server
            .upload(&alice, guild_id, multipart(&fields, file))
            .await;
        assert_eq!(status, expected, "{fields:?}: {body}");
    }
    let long_name = "n".repeat(33);
    let (status, _) = server
        .upload(
            &alice,
            guild_id,
            multipart(&[("name", &long_name)], Some(("n.wav", &clip))),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, listed) = server.get(&sounds, &bob).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    let leftovers = std::fs::read_dir(server.files.join("sounds"))
        .expect("sound directory")
        .count();
    assert_eq!(leftovers, 1);

    let audio = server
        .client
        .get(format!("{}/api/v1{sounds}/{sound_id}/audio", server.http))
        .bearer_auth(&bob.token)
        .send()
        .await
        .expect("audio request");
    assert_eq!(audio.status(), StatusCode::OK);
    assert_eq!(audio.headers()[CONTENT_TYPE], "audio/wav");
    assert_eq!(audio.headers()[X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert!(audio.headers()[CONTENT_SECURITY_POLICY]
        .to_str()
        .is_ok_and(|policy| policy.contains("sandbox")));
    assert_eq!(audio.bytes().await.expect("audio bytes").to_vec(), clip);
    let stranger = server
        .client
        .get(format!("{}/api/v1{sounds}/{sound_id}/audio", server.http))
        .bearer_auth(&carol.token)
        .send()
        .await
        .expect("audio request");
    assert_eq!(stranger.status(), StatusCode::NOT_FOUND);

    let (status, _) = server
        .post("/voice/soundboard", &bob, json!({ "sound_id": sound_id }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut alice_gateway = connect_as(&server, &alice).await;
    server.join_voice(&alice, guild_id, channel_id).await;
    server.join_voice(&bob, guild_id, channel_id).await;
    let (status, played) = server
        .post("/voice/soundboard", &bob, json!({ "sound_id": sound_id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{played}");
    let heard = dispatch_where(&mut alice_gateway, VOICE_SOUNDBOARD, |data| {
        data["sound_id"].snowflake() == Some(sound_id)
    })
    .await;
    assert_eq!(heard["user_id"].snowflake(), Some(bob.id));
    assert_eq!(heard["channel_id"].snowflake(), Some(channel_id));
    assert_eq!(heard["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(heard["name"], "Bip");
    assert_eq!(heard["emoji"], "🔔");
    assert_eq!(heard["duration_ms"], 1_200);
    let (status, builtin) = server
        .post("/voice/soundboard", &bob, json!({ "builtin": "tada" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{builtin}");
    let heard = dispatch_where(&mut alice_gateway, VOICE_SOUNDBOARD, |data| {
        data["builtin"] == "tada"
    })
    .await;
    assert_eq!(heard["name"], "Tada");
    assert_eq!(heard["user_id"].snowflake(), Some(bob.id));
    for (body, expected) in [
        (json!({ "builtin": "vuvuzela" }), StatusCode::NOT_FOUND),
        (json!({}), StatusCode::BAD_REQUEST),
        (
            json!({ "builtin": "tada", "sound_id": sound_id }),
            StatusCode::BAD_REQUEST,
        ),
        (json!({ "sound_id": "999" }), StatusCode::NOT_FOUND),
    ] {
        let (status, answer) = server.post("/voice/soundboard", &bob, body.clone()).await;
        assert_eq!(status, expected, "{body}: {answer}");
    }
    let (status, muted) = server
        .call(
            Method::PATCH,
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            Some(json!({ "server_mute": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{muted}");
    let (status, _) = server
        .post("/voice/soundboard", &bob, json!({ "builtin": "chime" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, page) = server
        .get(&format!("/guilds/{guild_id}/audit-logs?limit=100"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(audit_actions(&page).contains(&"sound_create".to_string()));

    let one = format!("{sounds}/{sound_id}");
    assert_eq!(server.delete(&one, &bob).await.0, StatusCode::FORBIDDEN);
    assert_eq!(server.delete(&one, &carol).await.0, StatusCode::NOT_FOUND);
    let (status, removed) = server.delete(&one, &alice).await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert!(!server.sound_file(&stored).exists());
    assert_eq!(server.delete(&one, &alice).await.0, StatusCode::NOT_FOUND);
    assert_eq!(server.get(&sounds, &bob).await.1, json!([]));
    let (_, page) = server
        .get(&format!("/guilds/{guild_id}/audit-logs?limit=100"), &alice)
        .await;
    assert!(audit_actions(&page).contains(&"sound_delete".to_string()));

    let (status, again) = server
        .upload(
            &alice,
            guild_id,
            multipart(&[("name", "Adieu")], Some(("a.wav", &wav(300)))),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    let farewell = format!("{}_wav", again["id"].as_str().expect("id"));
    assert!(server.sound_file(&farewell).exists());
    let (status, _) = server.delete(&format!("/guilds/{guild_id}"), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!server.sound_file(&farewell).exists());
    let _ = std::fs::remove_dir_all(&server.files);
}

#[tokio::test]
async fn private_calls_only_play_builtin_sounds_to_their_recipients() {
    let server = spawn_server("dm", None).await;
    let alice = server.register("alice_dm_sound").await;
    let bob = server.register("bob_dm_sound").await;
    let (status, body) = server
        .post("/friends", &alice, json!({ "user_id": bob.id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .call(Method::PUT, &format!("/friends/{}", alice.id), &bob, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, dm) = server
        .post("/dms", &alice, json!({ "recipient_ids": [bob.id] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = dm["id"].snowflake().expect("dm id");
    let mut bob_gateway = connect_as(&server, &bob).await;
    let (status, joined) = server
        .post("/voice/join", &alice, json!({ "dm_id": dm_id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, played) = server
        .post(
            "/voice/soundboard",
            &alice,
            json!({ "builtin": "applause" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{played}");
    let heard = dispatch_where(&mut bob_gateway, VOICE_SOUNDBOARD, |data| {
        data["dm_id"].snowflake() == Some(dm_id)
    })
    .await;
    assert_eq!(heard["user_id"].snowflake(), Some(alice.id));
    assert_eq!(heard["builtin"], "applause");
    assert_eq!(heard["name"], "Applaudissements");
    assert!(heard["guild_id"].is_null());
    let (status, _) = server
        .post("/voice/soundboard", &alice, json!({ "sound_id": "12" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut burst = Vec::new();
    for _ in 0..8 {
        burst.push(
            server
                .post("/voice/soundboard", &alice, json!({ "builtin": "chime" }))
                .await
                .0,
        );
    }
    assert!(burst.contains(&StatusCode::TOO_MANY_REQUESTS), "{burst:?}");
    let _ = std::fs::remove_dir_all(&server.files);
}

#[tokio::test]
async fn relayed_members_get_a_fresh_single_use_token_to_probe_the_sfu() {
    let control = spawn_sfu().await;
    let server = spawn_server("probe", Some(control)).await;
    let alice = server.register("alice_probe").await;
    let bob = server.register("bob_probe").await;
    let (guild_id, channel_id) = server.guild_with_voice(&alice, &[&bob]).await;
    let (status, _) = server.post("/voice/token", &alice, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let joined = server.join_voice(&alice, guild_id, channel_id).await;
    assert_eq!(joined["mode"], "sfu");
    let (status, probe) = server.post("/voice/token", &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{probe}");
    assert_eq!(probe["channel_id"].snowflake(), Some(channel_id));
    let token = probe["token"].as_str().expect("probe token").to_string();
    assert_ne!(Some(token.as_str()), joined["token"].as_str());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let claims = VoiceTokenClaims::decode_verified(&token, SECRET, now).expect("signed token");
    assert_eq!(claims.user_id, alice.id);
    assert_eq!(claims.channel_id, channel_id);
    assert_eq!(claims.guild_id, Some(guild_id));
    assert_eq!(Some(u64::from(claims.ssrc)), probe["ssrc"].as_u64());

    let mut client = SfuClient::new(
        alice.id,
        SocketAddr::from(([127, 0, 0, 1], 40_123)),
        Instant::now(),
    );
    let (sdp, subscriptions) = client.offer(&[bob.id]).expect("probe offer");
    let (status, answer) = server
        .post(
            "/voice/sfu",
            &alice,
            json!({ "token": token, "sdp": sdp, "subscriptions": subscriptions }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(answer["sdp"]
        .as_str()
        .is_some_and(|sdp| sdp.starts_with("v=0")));
    assert!(client.accept(answer["sdp"].as_str().unwrap_or_default()));
    let mut again = SfuClient::new(
        alice.id,
        SocketAddr::from(([127, 0, 0, 1], 40_124)),
        Instant::now(),
    );
    let (sdp, _) = again.offer(&[]).expect("second offer");
    let (status, reused) = server
        .post("/voice/sfu", &alice, json!({ "token": token, "sdp": sdp }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{reused}");
    let mut issued = 1;
    let mut throttled = false;
    for _ in 0..8 {
        let (status, _) = server.post("/voice/token", &alice, json!({})).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            throttled = true;
            break;
        }
        assert_eq!(status, StatusCode::OK);
        issued += 1;
    }
    assert!(throttled && issued <= 6, "{issued} tokens");
    let _ = std::fs::remove_dir_all(&server.files);
}
