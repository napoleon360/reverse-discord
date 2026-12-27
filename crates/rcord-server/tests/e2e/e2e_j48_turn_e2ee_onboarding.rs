use rcord_db::Db;
use rcord_proto::e2ee::encode_base64url;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use rcord_server::turn::{turn_password, verify_turn_credential, TurnCheck, TurnService};
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const TURN_SECRET: &str = "j48 coturn static auth secret for the tests 0123456789";
const PASSWORD: &str = "j48 turn onboarding staple";
const BOUNDARY: &str = "rcord-j48-boundary";
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const MANAGE_MESSAGES: u64 = 1 << 2;
const CONNECT: u64 = 1 << 3;
const SPEAK: u64 = 1 << 4;
const MANAGE_GUILD: u64 = 1 << 8;
const ADMINISTRATOR: u64 = 1 << 11;
const ATTACH_FILES: u64 = 1 << 12;
const ADD_REACTIONS: u64 = 1 << 13;
const EVERYONE: u64 = VIEW_CHANNEL | SEND_MESSAGES | CONNECT | SPEAK | ATTACH_FILES | ADD_REACTIONS;
const E2EE_CODE: i64 = 40037;
const AUTOMOD_BLOCKED_CODE: i64 = 40034;
const SCREENING_CODE: i64 = 40079;
const MANAGED_ROLE_CODE: i64 = 40097;
const INVITES_PAUSED_CODE: i64 = 40101;
const NEWCOMER_HOLD_CODE: i64 = 40102;
const ONBOARDING_ROLE_CODE: i64 = 40103;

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
    client: Client,
    pool: SqlitePool,
}

#[derive(Clone)]
struct Account {
    authorization: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join(format!("rcord-e2e-j48-{}", std::process::id()));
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
        stun_servers: vec!["stun:stun.example.org:3478".into()],
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_with(prepare: impl FnOnce(&mut AppState)) -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let pool = db.pool.clone();
    let mut state = AppState::new(db, config);
    let worker = crate::common::next_worker();
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    prepare(&mut state);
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
        client: Client::new(),
        pool,
    }
}

async fn spawn_server() -> TestServer {
    spawn_with(|_| {}).await
}

fn code_of(body: &Value) -> i64 {
    body["code"].as_i64().unwrap_or_default()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

fn multipart(fields: &[(&str, &str)], file: (&str, &str, &[u8])) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    let (filename, content_type, bytes) = file;
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn png_bytes() -> Vec<u8> {
    let picture = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(8, 8, |x, y| {
        image::Rgb([(x * 30) as u8, (y * 30) as u8, 90])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, image::ImageFormat::Png)
        .expect("png");
    cursor.into_inner()
}

fn gif_bytes(frames: usize) -> Vec<u8> {
    let palette = [0u8, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 255];
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, 4, 2, &palette).expect("gif encoder");
        encoder.set_repeat(gif::Repeat::Infinite).expect("loop");
        for index in 0..frames {
            let shade = u8::try_from(index % 4).expect("shade");
            let frame = gif::Frame {
                width: 4,
                height: 2,
                delay: 8,
                buffer: std::borrow::Cow::Owned(vec![shade; 8]),
                ..gif::Frame::default()
            };
            encoder.write_frame(&frame).expect("frame");
        }
    }
    out
}

fn chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = tag.to_vec();
    out.extend_from_slice(&u32::try_from(payload.len()).expect("size").to_le_bytes());
    out.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn u24(value: u32) -> [u8; 3] {
    let bytes = value.to_le_bytes();
    [bytes[0], bytes[1], bytes[2]]
}

fn animated_webp(width: u32, height: u32, frames: usize, hollow: bool) -> Vec<u8> {
    let mut header = vec![0x12, 0, 0, 0];
    header.extend_from_slice(&u24(width - 1));
    header.extend_from_slice(&u24(height - 1));
    let mut body = b"WEBP".to_vec();
    body.extend(chunk(b"VP8X", &header));
    body.extend(chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]));
    body.extend(chunk(b"EXIF", b"SECRET-GPS-POSITION"));
    for index in 0..frames {
        let still = if hollow {
            chunk(b"VP8L", &[0x2F, 0, 0, 0])
        } else {
            let shade = u8::try_from(index * 70 % 256).expect("shade");
            let picture = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(
                width,
                height,
                |x, _| image::Rgba([shade, (x % 256) as u8, 20, 255]),
            ));
            let mut cursor = std::io::Cursor::new(Vec::new());
            picture
                .write_to(&mut cursor, image::ImageFormat::WebP)
                .expect("webp frame");
            cursor.into_inner()[12..].to_vec()
        };
        let mut frame = Vec::new();
        frame.extend_from_slice(&u24(0));
        frame.extend_from_slice(&u24(0));
        frame.extend_from_slice(&u24(width - 1));
        frame.extend_from_slice(&u24(height - 1));
        frame.extend_from_slice(&u24(90));
        frame.push(0x02);
        frame.extend_from_slice(&still);
        body.extend(chunk(b"ANMF", &frame));
    }
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&u32::try_from(body.len()).expect("riff").to_le_bytes());
    file.extend(body);
    file
}

fn coordinate(seed: u8) -> String {
    encode_base64url(&[seed; 32])
}

fn public_jwk(seed: u8) -> Value {
    json!({ "kty": "EC", "crv": "P-256", "x": coordinate(seed), "y": coordinate(seed.wrapping_add(1)) })
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn raw(
        &self,
        method: Method,
        path: &str,
        authorization: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(authorization) = authorization {
            request = request.header("Authorization", authorization);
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

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .raw(
                Method::POST,
                "/auth/register",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            authorization: format!("Bearer {}", body["token"].as_str().expect("token")),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.raw(Method::GET, path, Some(&account.authorization), None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.raw(Method::POST, path, Some(&account.authorization), Some(body))
            .await
    }

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.raw(Method::PUT, path, Some(&account.authorization), Some(body))
            .await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.raw(
            Method::PATCH,
            path,
            Some(&account.authorization),
            Some(body),
        )
        .await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.raw(Method::DELETE, path, Some(&account.authorization), None)
            .await
    }

    async fn upload(
        &self,
        path: &str,
        account: &Account,
        fields: &[(&str, &str)],
        file: (&str, &str, &[u8]),
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url(path))
            .header("Authorization", &account.authorization)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(multipart(fields, file))
            .send()
            .await
            .expect("multipart request");
        let status = response.status();
        let text = response.text().await.expect("multipart body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn invite(&self, owner: &Account, guild_id: Snowflake) -> String {
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        invite["code"].as_str().expect("invite code").to_string()
    }

    async fn create_guild(&self, owner: &Account, name: &str, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let code = self.invite(owner, guild_id).await;
        for guest in guests {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        guild_id
    }

    async fn channel_of(&self, owner: &Account, guild_id: Snowflake, kind: &str) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{channels}");
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == kind)
            .and_then(|channel| channel["id"].snowflake())
            .expect("a channel of that kind")
    }

    async fn create_channel(&self, owner: &Account, guild_id: Snowflake, name: &str) -> Snowflake {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": "text" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{channel}");
        channel["id"].snowflake().expect("channel id")
    }

    async fn role(&self, owner: &Account, guild_id: Snowflake, spec: Value) -> Snowflake {
        let (status, role) = self
            .post(&format!("/guilds/{guild_id}/roles"), owner, spec)
            .await;
        assert_eq!(status, StatusCode::OK, "{role}");
        role["id"].snowflake().expect("role id")
    }

    async fn grant(&self, owner: &Account, guild_id: Snowflake, member: &Account, role: Snowflake) {
        let (status, body) = self
            .put(
                &format!("/guilds/{guild_id}/members/{}/roles/{role}", member.id),
                owner,
                json!({}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn roles_of(
        &self,
        viewer: &Account,
        guild_id: Snowflake,
        member: &Account,
    ) -> Vec<Snowflake> {
        let (status, members) = self
            .get(&format!("/guilds/{guild_id}/member-roles"), viewer)
            .await;
        assert_eq!(status, StatusCode::OK, "{members}");
        members
            .as_array()
            .expect("members")
            .iter()
            .find(|entry| entry["user_id"].snowflake() == Some(member.id))
            .map(|entry| {
                entry["role_ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(JsonId::snowflake)
                    .collect()
            })
            .unwrap_or_default()
    }

    async fn say(
        &self,
        author: &Account,
        channel_id: Snowflake,
        content: &str,
    ) -> (StatusCode, Value) {
        self.post(
            &format!("/channels/{channel_id}/messages"),
            author,
            json!({ "content": content }),
        )
        .await
    }
}

#[tokio::test]
async fn voice_joins_carry_ephemeral_turn_credentials_signed_the_coturn_way() {
    let service = TurnService::new(
        vec![
            "turn:turn.example.org:3478?transport=udp".into(),
            "turns:turn.example.org:5349?transport=tcp".into(),
        ],
        TURN_SECRET,
        600,
    )
    .expect("turn service");
    let server = spawn_with(move |state| state.turn = Arc::new(service)).await;
    let alice = server.register("j48_turn_alice").await;
    let guild_id = server.create_guild(&alice, "Relais", &[]).await;
    let voice = server.channel_of(&alice, guild_id, "voice").await;
    let before = now_secs();
    let (status, joined) = server
        .post(
            "/voice/join",
            &alice,
            json!({ "guild_id": guild_id.to_string(), "channel_id": voice.to_string() }),
        )
        .await;
    let after = now_secs();
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["ice_servers"], json!(["stun:stun.example.org:3478"]));
    let turn = &joined["turn"];
    assert_eq!(
        turn["urls"],
        json!([
            "turn:turn.example.org:3478?transport=udp",
            "turns:turn.example.org:5349?transport=tcp"
        ])
    );
    assert_eq!(turn["ttl_secs"], 600);
    let expires_at = turn["expires_at"].as_u64().expect("expiry");
    assert!((before + 600..=after + 600).contains(&expires_at));
    let username = turn["username"].as_str().expect("username");
    assert_eq!(username, format!("{expires_at}:{}", alice.id));
    let credential = turn["credential"].as_str().expect("credential");
    assert_eq!(credential, turn_password(TURN_SECRET.as_bytes(), username));
    assert!(credential.ends_with('=') && credential.len() == 28);
    assert!(
        !joined.to_string().contains(TURN_SECRET),
        "the shared secret never leaves"
    );
    assert_eq!(
        verify_turn_credential(TURN_SECRET.as_bytes(), username, credential, expires_at - 1),
        TurnCheck::Valid
    );
    assert_eq!(
        verify_turn_credential(TURN_SECRET.as_bytes(), username, credential, expires_at),
        TurnCheck::Expired
    );
    assert_eq!(
        verify_turn_credential(
            b"another secret of thirty-two bytes!!",
            username,
            credential,
            after
        ),
        TurnCheck::Forged
    );
    let (status, again) = server
        .post(
            "/voice/join",
            &alice,
            json!({ "guild_id": guild_id.to_string(), "channel_id": voice.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert!(again["turn"]["expires_at"].as_u64().expect("renewed") >= expires_at);

    let plain = spawn_server().await;
    let bob = plain.register("j48_turn_bob").await;
    let guild_id = plain.create_guild(&bob, "Sans relais", &[]).await;
    let voice = plain.channel_of(&bob, guild_id, "voice").await;
    let (status, joined) = plain
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id.to_string(), "channel_id": voice.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert!(joined.get("turn").is_none(), "no TURN configured: {joined}");
}

#[tokio::test]
async fn encrypted_attachments_stay_opaque_and_are_served_as_downloads() {
    let server = spawn_server().await;
    let alice = server.register("j48_e2ee_alice").await;
    let bob = server.register("j48_e2ee_bob").await;
    let guild_id = server.create_guild(&alice, "Secrets", &[&bob]).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let (status, alice_key) = server
        .put(
            "/users/@me/e2ee-key",
            &alice,
            json!({ "public_key_jwk": public_jwk(3) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{alice_key}");
    let key_id = alice_key["key_id"].as_str().expect("key id").to_string();
    let (status, bob_key) = server
        .put(
            "/users/@me/e2ee-key",
            &bob,
            json!({ "public_key_jwk": public_jwk(5) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{bob_key}");
    let (status, secret) = server
        .post(
            "/dms/secret",
            &alice,
            json!({ "recipient_id": bob.id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{secret}");
    let dm_id = secret["id"].snowflake().expect("secret id").to_string();
    let (status, direct) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{direct}");
    let plain_dm = direct["id"].snowflake().expect("dm id").to_string();

    let sealed_blob: Vec<u8> = png_bytes().iter().map(|byte| byte ^ 0xA5).collect();
    let png = png_bytes();
    let (status, refused) = server
        .upload(
            "/uploads",
            &alice,
            &[("dm_id", &dm_id)],
            ("photo.png", "image/png", &png),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(code_of(&refused), E2EE_CODE);
    let (status, outside) = server
        .upload(
            "/uploads",
            &alice,
            &[("dm_id", &plain_dm), ("encrypted", "true")],
            ("blob", "application/octet-stream", &sealed_blob),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outside}");
    assert_eq!(code_of(&outside), E2EE_CODE);
    let general_id = general.to_string();
    let (status, outside) = server
        .upload(
            "/uploads",
            &alice,
            &[("channel_id", &general_id), ("encrypted", "true")],
            ("blob", "application/octet-stream", &sealed_blob),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outside}");
    assert_eq!(code_of(&outside), E2EE_CODE);
    let (status, waveform) = server
        .upload(
            "/uploads",
            &alice,
            &[
                ("encrypted", "true"),
                ("dm_id", &dm_id),
                ("spoiler", "true"),
            ],
            ("blob", "application/octet-stream", &sealed_blob),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{waveform}");

    let (status, uploaded) = server
        .upload(
            "/uploads",
            &alice,
            &[("encrypted", "true"), ("dm_id", &dm_id)],
            ("vacances-secretes.png", "image/png", &png),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{uploaded}");
    assert_eq!(
        uploaded["filename"], "encrypted.bin",
        "the name never reaches the server"
    );
    assert_eq!(uploaded["content_type"], "application/octet-stream");
    assert_eq!(uploaded["encrypted"], true);
    assert!(uploaded["thumb_url"].is_null() && uploaded["width"].is_null());
    assert!(!uploaded.to_string().contains("vacances"));
    let sealed_id = uploaded["id"].as_str().expect("attachment id").to_string();
    let (status, flagged) = server
        .raw(
            Method::PATCH,
            &format!("/uploads/{sealed_id}"),
            Some(&alice.authorization),
            Some(json!({ "spoiler": true })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{flagged}");

    let (status, plain_upload) = server
        .upload(
            "/uploads",
            &alice,
            &[("dm_id", &plain_dm)],
            ("photo.png", "image/png", &png),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{plain_upload}");
    let plain_id = plain_upload["id"].as_str().expect("plain id").to_string();
    let payload = json!({
        "ciphertext": encode_base64url(&[7u8; 48]),
        "nonce": encode_base64url(&[1u8; 12]),
        "sender_key_id": key_id,
    });
    let (status, mixed) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "", "encrypted": payload, "attachment_ids": [plain_id] }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a plain file never joins a sealed message: {mixed}"
    );
    let (status, leaked) = server
        .post(
            &format!("/dms/{plain_dm}/messages"),
            &alice,
            json!({ "content": "regarde", "attachment_ids": [sealed_id] }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a sealed file never joins a plain message: {leaked}"
    );
    let (status, sent) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "", "encrypted": payload, "attachment_ids": [sealed_id] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    assert_eq!(sent["attachments"][0]["encrypted"], true);

    let (status, history) = server.get(&format!("/dms/{dm_id}/messages"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{history}");
    let listed = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["id"] == sent["id"])
        .expect("sealed message");
    let url = listed["attachments"][0]["url"]
        .as_str()
        .expect("signed url");
    let response = server
        .client
        .get(format!("{}{url}", server.http))
        .send()
        .await
        .expect("download");
    assert_eq!(response.status(), StatusCode::OK);
    let headers = response.headers().clone();
    assert_eq!(headers[CONTENT_TYPE], "application/octet-stream");
    assert_eq!(headers[X_CONTENT_TYPE_OPTIONS], "nosniff");
    let disposition = headers[CONTENT_DISPOSITION].to_str().expect("disposition");
    assert!(disposition.starts_with("attachment;"), "{disposition}");
    assert!(disposition.contains("encrypted.bin"), "{disposition}");
    let served = response.bytes().await.expect("bytes");
    assert_eq!(
        served.as_ref(),
        png.as_slice(),
        "the blob is stored byte for byte"
    );
    let response = server
        .client
        .get(server.url(&format!("/attachments/{sealed_id}")))
        .header("Authorization", &bob.authorization)
        .send()
        .await
        .expect("authenticated download");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CONTENT_TYPE], "application/octet-stream");
    assert!(response.headers()[CONTENT_DISPOSITION]
        .to_str()
        .expect("disposition")
        .starts_with("attachment;"));
    let response = server
        .client
        .get(format!(
            "{}{}",
            server.http,
            url.replace("/download?", "/download?thumb=1&")
        ))
        .send()
        .await
        .expect("thumbnail");
    assert!(
        response.status() == StatusCode::NOT_FOUND || response.status() == StatusCode::FORBIDDEN,
        "a sealed file has no thumbnail"
    );

    sqlx::query("UPDATE users SET storage_quota_bytes = ? WHERE id = ?")
        .bind(i64::try_from(png.len() * 2 + 40).expect("quota"))
        .bind(alice.id.as_u64() as i64)
        .execute(&server.pool)
        .await
        .expect("quota");
    let large = vec![0x5Au8; 4_096];
    let (status, over) = server
        .upload(
            "/uploads",
            &alice,
            &[("encrypted", "true"), ("dm_id", &dm_id)],
            ("blob", "application/octet-stream", &large),
        )
        .await;
    assert!(
        status == StatusCode::PAYLOAD_TOO_LARGE || status == StatusCode::INSUFFICIENT_STORAGE,
        "sealed files count against the quota: {status} {over}"
    );
}

async fn onboarding_body(roles: &[Snowflake], channel: Snowflake, general: Snowflake) -> Value {
    json!({
        "enabled": true,
        "prompts": [{
            "id": "jeux",
            "title": "Quels jeux ?",
            "required": true,
            "single_select": true,
            "options": [
                { "id": "fps", "label": "FPS", "role_ids": roles, "channel_ids": [channel.to_string()] },
                { "id": "mmo", "label": "MMO", "channel_ids": [channel.to_string()] }
            ]
        }],
        "default_channel_ids": [general.to_string()]
    })
}

#[tokio::test]
async fn onboarding_roles_respect_delegation_and_refuse_bot_managed_and_moderation_roles() {
    let server = spawn_server().await;
    let alice = server.register("j48_onb_alice").await;
    let bob = server.register("j48_onb_bob").await;
    let dave = server.register("j48_onb_dave").await;
    let guild_id = server.create_guild(&alice, "Accueil", &[&bob, &dave]).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let games = server.create_channel(&alice, guild_id, "jeux").await;
    let managers = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Gestion", "permissions": EVERYONE | MANAGE_GUILD, "position": 5 }),
        )
        .await;
    server.grant(&alice, guild_id, &bob, managers).await;
    let players = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Joueurs", "permissions": 0, "position": 1 }),
        )
        .await;
    let moderators = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Modos", "permissions": MANAGE_MESSAGES, "position": 2 }),
        )
        .await;
    let high = server
        .role(
            &alice,
            guild_id,
            json!({ "name": "Haut", "permissions": 0, "position": 6 }),
        )
        .await;
    let (status, created) = server
        .post(
            "/applications",
            &alice,
            json!({ "name": "Gardien", "description": "Robot" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let application_id = created["application"]["id"].snowflake().expect("app id");
    let (status, installed) = server
        .post(
            &format!("/applications/{application_id}/install"),
            &alice,
            json!({ "guild_id": guild_id.to_string(), "permissions": ADMINISTRATOR }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let (_, roles) = server
        .get(&format!("/guilds/{guild_id}/roles"), &alice)
        .await;
    let bot_role = roles
        .as_array()
        .expect("roles")
        .iter()
        .find(|role| role["name"] == "Gardien")
        .and_then(|role| role["id"].snowflake())
        .expect("bot role");
    let path = format!("/guilds/{guild_id}/onboarding");

    let (status, body) = server
        .put(&path, &bob, onboarding_body(&[high], games, general).await)
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a role above the editor: {body}"
    );
    let (status, body) = server
        .put(
            &path,
            &bob,
            onboarding_body(&[moderators], games, general).await,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(code_of(&body), ONBOARDING_ROLE_CODE, "{body}");
    let (status, body) = server
        .put(
            &path,
            &alice,
            onboarding_body(&[bot_role], games, general).await,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "even the owner: {body}");
    assert_eq!(code_of(&body), MANAGED_ROLE_CODE, "{body}");
    let (status, body) = server
        .put(
            &format!("/channels/{games}/overwrites/{players}"),
            &alice,
            json!({ "target_kind": "role", "allow": MANAGE_MESSAGES, "deny": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server
        .put(
            &path,
            &bob,
            onboarding_body(&[players], games, general).await,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a channel grant counts too: {body}"
    );
    assert_eq!(code_of(&body), ONBOARDING_ROLE_CODE, "{body}");
    let (status, body) = server
        .delete(&format!("/channels/{games}/overwrites/{players}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, saved) = server
        .put(
            &path,
            &bob,
            onboarding_body(&[players], games, general).await,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(
        saved["prompts"][0]["options"][0]["role_ids"],
        json!([players.to_string()])
    );
    let (status, refused) = server.get(&format!("{path}/config"), &dave).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let carol = server.register("j48_onb_carol").await;
    let code = server.invite(&alice, guild_id).await;
    let (status, joined) = server
        .post(&format!("/invites/{code}"), &carol, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, mine) = server.get(&path, &carol).await;
    assert_eq!(status, StatusCode::OK, "{mine}");
    assert_eq!(mine["pending"], true);
    assert_eq!(
        mine["onboarding"]["prompts"][0]["options"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    assert_eq!(
        mine["onboarding"]["default_channel_ids"],
        json!([general.to_string()])
    );
    let answers = format!("{path}/answers");
    let (status, body) = server
        .put(&answers, &carol, json!({ "option_ids": [] }))
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a required question: {body}"
    );
    let (status, body) = server
        .put(&answers, &carol, json!({ "option_ids": ["fps", "mmo"] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a single choice: {body}");
    let (status, done) = server
        .put(&answers, &carol, json!({ "option_ids": ["fps"] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["pending"], false);
    assert_eq!(done["granted_role_ids"], json!([players.to_string()]));
    assert!(server
        .roles_of(&alice, guild_id, &carol)
        .await
        .contains(&players));
    let (status, done) = server
        .put(&answers, &carol, json!({ "option_ids": ["mmo"] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert!(!server
        .roles_of(&alice, guild_id, &carol)
        .await
        .contains(&players));

    server.grant(&alice, guild_id, &dave, players).await;
    let (status, done) = server
        .put(&answers, &dave, json!({ "option_ids": ["fps"] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(
        done["granted_role_ids"],
        json!([]),
        "a role held before is not ours"
    );
    let (status, _) = server
        .put(&answers, &dave, json!({ "option_ids": ["mmo"] }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        server
            .roles_of(&alice, guild_id, &dave)
            .await
            .contains(&players),
        "changing answers never strips a role given by a moderator"
    );

    let (status, rules) = server
        .put(
            &format!("/guilds/{guild_id}/screening"),
            &alice,
            json!({ "enabled": true, "rules": ["Soyez bienveillants"] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rules}");
    let erin = server.register("j48_onb_erin").await;
    let (status, _) = server
        .post(&format!("/invites/{code}"), &erin, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = server
        .put(&answers, &erin, json!({ "option_ids": ["fps"] }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        code_of(&body),
        SCREENING_CODE,
        "the rules come first: {body}"
    );
    let (status, body) = server
        .post(
            &format!("/guilds/{guild_id}/screening/accept"),
            &erin,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, done) = server
        .put(&answers, &erin, json!({ "option_ids": ["fps"] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");

    sqlx::query("DELETE FROM member_roles WHERE role_id = ? AND user_id = ?")
        .bind(managers.as_u64() as i64)
        .bind(bob.id.as_u64() as i64)
        .execute(&server.pool)
        .await
        .expect("demotion");
    let frank = server.register("j48_onb_frank").await;
    let (status, _) = server
        .post(&format!("/invites/{code}"), &frank, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = server
        .post(
            &format!("/guilds/{guild_id}/screening/accept"),
            &frank,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, done) = server
        .put(&answers, &frank, json!({ "option_ids": ["fps"] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(
        done["granted_role_ids"],
        json!([]),
        "a role is re-checked against the editor who saved it, who lost the right"
    );
    let (status, audit) = server
        .get(
            &format!("/guilds/{guild_id}/audit-logs?action_type=onboarding_update"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert!(audit.to_string().contains("onboarding_update"), "{audit}");
}

#[tokio::test]
async fn automod_blocks_bursts_of_near_identical_messages_but_not_their_exemptions() {
    let server = spawn_server().await;
    let alice = server.register("j48_spam_alice").await;
    let bob = server.register("j48_spam_bob").await;
    let guild_id = server.create_guild(&alice, "Calme", &[&bob]).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let log = server.create_channel(&alice, guild_id, "moderation").await;
    let (status, rule) = server
        .post(
            &format!("/guilds/{guild_id}/automod/rules"),
            &alice,
            json!({
                "name": "Rafales",
                "trigger_type": "spam",
                "trigger_metadata": { "spam_count": 3, "spam_window_secs": 30, "similarity": 80 },
                "actions": [{ "type": "block_message" }, { "type": "send_alert", "channel_id": log.to_string() }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    assert_eq!(rule["trigger_metadata"]["spam_count"], 3);
    let (status, refused) = server
        .post(
            &format!("/guilds/{guild_id}/automod/rules"),
            &alice,
            json!({
                "name": "Mauvais mélange",
                "trigger_type": "spam",
                "actions": [{ "type": "pause_invites" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    for content in ["ok", "ok", "ok", "ok"] {
        let (status, body) = server.say(&bob, general, content).await;
        assert_eq!(status, StatusCode::OK, "short replies never count: {body}");
    }
    let (status, _) = server
        .say(
            &bob,
            general,
            "Achetez des CRYPTOS ici https://arnaque.example",
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .say(
            &bob,
            general,
            "achetez des cryptos ICI !!! https://arnaque.example",
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, blocked) = server
        .say(
            &bob,
            general,
            "Achetez des cryptos ici https://arnaque.example ",
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{blocked}");
    assert_eq!(code_of(&blocked), AUTOMOD_BLOCKED_CODE, "{blocked}");
    assert!(blocked["message"]
        .as_str()
        .unwrap_or_default()
        .contains("Rafales"));
    let (status, body) = server
        .say(
            &bob,
            general,
            "Bon, je change de sujet : qui joue ce soir ?",
        )
        .await;
    assert_eq!(status, StatusCode::OK, "a different message passes: {body}");
    for _ in 0..4 {
        let (status, body) = server
            .say(&alice, general, "Rappel : réunion à 20 h ce soir")
            .await;
        assert_eq!(status, StatusCode::OK, "the owner is exempt: {body}");
    }
    let (status, logged) = server
        .get(&format!("/channels/{log}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{logged}");
    assert!(
        logged
            .as_array()
            .expect("log")
            .iter()
            .any(|message| message["automod"]["trigger_type"] == "spam"),
        "{logged}"
    );
}

#[tokio::test]
async fn automod_follows_a_burst_through_edits_and_threads_and_reads_the_polls() {
    let server = spawn_server().await;
    let alice = server.register("s5_detour_alice").await;
    let bob = server.register("s5_detour_bob").await;
    let guild_id = server.create_guild(&alice, "Détours", &[&bob]).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    for rule in [
        json!({
            "name": "Rafales",
            "trigger_type": "spam",
            "trigger_metadata": { "spam_count": 3, "spam_window_secs": 60, "similarity": 80 },
            "actions": [{ "type": "block_message" }]
        }),
        json!({
            "name": "Mots",
            "trigger_type": "keyword",
            "trigger_metadata": { "keywords": ["arnaque"] },
            "actions": [{ "type": "block_message" }]
        }),
    ] {
        let (status, saved) = server
            .post(&format!("/guilds/{guild_id}/automod/rules"), &alice, rule)
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
    }
    let messages = format!("/channels/{general}/messages");
    for poll in [
        json!({ "question": "Une arnaque ?", "answers": ["oui", "non"] }),
        json!({ "question": "Que choisir ?", "answers": ["rien", "cette arnaque"] }),
    ] {
        let (status, refused) = server
            .post(&messages, &bob, json!({ "content": "", "poll": poll }))
            .await;
        assert_eq!(code_of(&refused), AUTOMOD_BLOCKED_CODE, "{refused}");
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    }

    let mut written = Vec::new();
    for content in [
        "Qui vient au cinéma vendredi ?",
        "Mon chat dort encore sur le clavier",
        "La recette de la tarte aux pommes",
        "Demain, visite du musée des trains",
    ] {
        let (status, sent) = server.say(&bob, general, content).await;
        assert_eq!(status, StatusCode::OK, "{sent}");
        written.push(sent["id"].snowflake().expect("a message"));
    }
    for ending in ["!", "!!", "...", " :)"] {
        let content = format!("Qui vient au cinéma vendredi ? {ending}");
        let path = format!("{messages}/{}", written[0]);
        let (status, body) = server
            .patch(&path, &bob, json!({ "content": content }))
            .await;
        assert_eq!(status, StatusCode::OK, "a correction never counts: {body}");
    }
    let shout = "Achetez des cryptos ici, vite";
    let mut codes = Vec::new();
    for message in &written[..3] {
        let path = format!("{messages}/{message}");
        let (_, body) = server.patch(&path, &bob, json!({ "content": shout })).await;
        codes.push(code_of(&body) == AUTOMOD_BLOCKED_CODE);
    }
    assert_eq!(codes, [false, false, true], "edits make a burst");
    let (_, body) = server
        .post(
            &format!("{messages}/{}/threads", written[3]),
            &bob,
            json!({ "name": shout }),
        )
        .await;
    assert_eq!(code_of(&body), AUTOMOD_BLOCKED_CODE, "so does a thread");
}

#[tokio::test]
async fn a_wave_of_arrivals_locks_invites_and_holds_newcomers_until_a_moderator_lifts_it() {
    let server = spawn_server().await;
    let alice = server.register("j48_raid_alice").await;
    let bob = server.register("j48_raid_bob").await;
    let guild_id = server.create_guild(&alice, "Fortin", &[&bob]).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let log = server.create_channel(&alice, guild_id, "alertes").await;
    sqlx::query(
        "UPDATE guild_members SET joined_at = datetime('now', '-1 hour') WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .execute(&server.pool)
    .await
    .expect("long-standing members");
    let (status, rule) = server
        .post(
            &format!("/guilds/{guild_id}/automod/rules"),
            &alice,
            json!({
                "name": "Anti-raid",
                "trigger_type": "raid",
                "trigger_metadata": { "join_threshold": 3, "join_window_secs": 60, "lockdown_secs": 600 },
                "actions": [
                    { "type": "pause_invites" },
                    { "type": "hold_newcomers" },
                    { "type": "send_alert", "channel_id": log.to_string() }
                ]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    let (status, refused) = server
        .post(
            &format!("/guilds/{guild_id}/automod/rules"),
            &alice,
            json!({ "name": "Bloquer", "trigger_type": "raid", "actions": [{ "type": "block_message" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let raid_path = format!("/guilds/{guild_id}/automod/raid");
    let (status, idle) = server.get(&raid_path, &alice).await;
    assert_eq!(status, StatusCode::OK, "{idle}");
    assert_eq!(idle["active"], false);
    let (status, hidden) = server.get(&raid_path, &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{hidden}");

    let code = server.invite(&alice, guild_id).await;
    let mut raiders = Vec::new();
    for name in ["j48_raid_carol", "j48_raid_dave", "j48_raid_erin"] {
        let raider = server.register(name).await;
        let (status, joined) = server
            .post(&format!("/invites/{code}"), &raider, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        raiders.push(raider);
    }
    let (status, active) = server.get(&raid_path, &alice).await;
    assert_eq!(status, StatusCode::OK, "{active}");
    assert_eq!(active["active"], true, "{active}");
    assert_eq!(active["joins"], 3);
    assert_eq!(active["pause_invites"], true);
    assert_eq!(active["hold_newcomers"], true);

    let frank = server.register("j48_raid_frank").await;
    let (status, paused) = server
        .post(&format!("/invites/{code}"), &frank, json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{paused}");
    assert_eq!(code_of(&paused), INVITES_PAUSED_CODE, "{paused}");
    let (status, preview) = server
        .raw(Method::GET, &format!("/invites/{code}"), None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["paused"], true);

    let (status, held) = server
        .say(&raiders[0], general, "salut tout le monde")
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{held}");
    assert_eq!(code_of(&held), NEWCOMER_HOLD_CODE, "{held}");
    let (status, body) = server
        .say(&bob, general, "Je suis là depuis longtemps")
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an older member keeps talking: {body}"
    );

    let (status, logged) = server
        .get(&format!("/channels/{log}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{logged}");
    let alert = logged
        .as_array()
        .expect("log")
        .iter()
        .find(|message| message["automod"]["trigger_type"] == "raid")
        .cloned()
        .expect("raid alert");
    assert_eq!(alert["automod"]["matched"], "3/60s");
    let (status, audit) = server
        .get(
            &format!("/guilds/{guild_id}/audit-logs?action_type=automod_raid_lockdown"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert!(audit.to_string().contains("automod_raid_lockdown"));

    let (status, refused) = server.delete(&raid_path, &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, lifted) = server.delete(&raid_path, &alice).await;
    assert_eq!(status, StatusCode::OK, "{lifted}");
    assert_eq!(lifted["active"], false);
    let (status, body) = server.say(&raiders[0], general, "merci !").await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the hold ends with the lockdown: {body}"
    );
    let (status, joined) = server
        .post(&format!("/invites/{code}"), &frank, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "invitations reopen: {joined}");
    let (status, audit) = server
        .get(
            &format!("/guilds/{guild_id}/audit-logs?action_type=automod_raid_lift"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{audit}");
    assert!(audit.to_string().contains("automod_raid_lift"));
}

#[tokio::test]
async fn the_instance_gif_library_keeps_animations_tags_and_owner_controls() {
    let server = spawn_server().await;
    let alice = server.register("j48_gif_alice").await;
    let bob = server.register("j48_gif_bob").await;
    let animated = gif_bytes(3);
    let (status, imported) = server
        .upload(
            "/gifs/library",
            &alice,
            &[("title", "Chat qui danse"), ("tags", "#Chat, danse fun")],
            ("chat.gif", "image/gif", &animated),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{imported}");
    assert_eq!(imported["source"], "library");
    assert_eq!(imported["tags"], json!(["chat", "danse", "fun"]));
    assert_eq!(imported["removable"], true);
    let library_id = imported["library_id"]
        .as_str()
        .expect("library id")
        .to_string();
    let media = imported["url"].as_str().expect("media url");
    let response = server
        .client
        .get(format!("{}{media}", server.http))
        .send()
        .await
        .expect("media");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CONTENT_TYPE], "image/gif");
    let bytes = response.bytes().await.expect("bytes");
    assert!(bytes.starts_with(b"GIF89a"));
    let forged = media.replace("sig=", "sig=00");
    let response = server
        .client
        .get(format!("{}{forged}", server.http))
        .send()
        .await
        .expect("forged");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let png = png_bytes();
    let (status, refused) = server
        .upload(
            "/gifs/library",
            &bob,
            &[("title", "Photo")],
            ("photo.png", "image/png", &png),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let (status, listed) = server.get("/gifs/library?tag=danse", &bob).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["mode"], "members");
    assert_eq!(listed["can_import"], true);
    assert!(listed["results"][0].get("removable").is_none(), "{listed}");
    assert_eq!(listed["tags"][0]["tag"], "chat");
    let (status, searched) = server.get("/gifs/search?q=danse", &bob).await;
    assert_eq!(status, StatusCode::OK, "{searched}");
    assert!(searched["results"]
        .as_array()
        .expect("results")
        .iter()
        .any(|result| result["library_id"].as_str() == Some(&library_id)));
    let (status, favorites) = server
        .put(
            "/users/@me/gif-favorites",
            &bob,
            json!({ "library_id": library_id }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{favorites}");
    assert_eq!(favorites[0]["source"], "library");
    assert_eq!(favorites[0]["available"], true);
    let (status, used) = server
        .post(&format!("/gifs/library/{library_id}/use"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{used}");
    let (status, refused) = server
        .delete(&format!("/gifs/library/{library_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, removed) = server
        .delete(&format!("/gifs/library/{library_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    let (status, favorites) = server.get("/users/@me/gif-favorites", &bob).await;
    assert_eq!(status, StatusCode::OK, "{favorites}");
    assert_eq!(favorites[0]["available"], false);
    let (status, recent) = server.get("/gifs/recent", &bob).await;
    assert_eq!(status, StatusCode::OK, "{recent}");
    assert!(recent["results"].as_array().expect("recent").is_empty());

    let closed = spawn_with(|state| {
        state.gif_library = rcord_proto::chat::GifLibraryMode::Off;
    })
    .await;
    let carol = closed.register("j48_gif_carol").await;
    let (status, body) = closed
        .upload(
            "/gifs/library",
            &carol,
            &[("title", "Non")],
            ("chat.gif", "image/gif", &animated),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(code_of(&body), 40104);
}

#[tokio::test]
async fn animated_webp_attachments_keep_their_frames_and_lose_their_metadata() {
    let server = spawn_server().await;
    let alice = server.register("j48_webp_alice").await;
    let guild_id = server.create_guild(&alice, "Animations", &[]).await;
    let general = server
        .channel_of(&alice, guild_id, "text")
        .await
        .to_string();
    let source = animated_webp(48, 32, 4, false);
    let (status, uploaded) = server
        .upload(
            "/uploads",
            &alice,
            &[("channel_id", &general)],
            ("danse.webp", "image/webp", &source),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{uploaded}");
    assert_eq!(uploaded["content_type"], "image/webp");
    assert_eq!(uploaded["animated"], true);
    assert_eq!(
        (uploaded["width"].as_u64(), uploaded["height"].as_u64()),
        (Some(48), Some(32))
    );
    assert!(uploaded["thumb_url"].is_string());
    let url = uploaded["url"].as_str().expect("url");
    let stored = server
        .client
        .get(format!("{}{url}", server.http))
        .send()
        .await
        .expect("download")
        .bytes()
        .await
        .expect("bytes");
    assert_eq!(&stored[8..12], b"WEBP");
    assert_eq!(
        stored
            .windows(4)
            .filter(|window| *window == b"ANMF")
            .count(),
        4
    );
    assert!(!stored
        .windows(19)
        .any(|window| window == b"SECRET-GPS-POSITION"));
    let (status, still) = server
        .upload(
            "/uploads",
            &alice,
            &[("channel_id", &general)],
            ("photo.png", "image/png", &png_bytes()),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{still}");
    assert!(
        still.get("animated").is_none(),
        "a still image is not flagged: {still}"
    );
    let bomb = animated_webp(6_000, 6_000, 40, true);
    let (status, refused) = server
        .upload(
            "/uploads",
            &alice,
            &[("channel_id", &general)],
            ("bombe.webp", "image/webp", &bomb),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(code_of(&refused), 40098, "{refused}");
    let mut broken = animated_webp(24, 24, 2, false);
    let second = broken
        .windows(4)
        .enumerate()
        .filter(|(_, window)| *window == b"VP8L")
        .map(|(at, _)| at)
        .nth(1)
        .expect("second frame");
    broken[second + 8] = 0;
    let (status, refused) = server
        .upload(
            "/uploads",
            &alice,
            &[("channel_id", &general)],
            ("casse.webp", "image/webp", &broken),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(code_of(&refused), 40100, "{refused}");
}
