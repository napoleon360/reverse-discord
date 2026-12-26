use crate::common::{self, connect_async, GatewaySocket};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{DynamicImage, ImageFormat, ImageReader, Rgba, RgbaImage};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j55b popout horse battery";
const BOUNDARY: &str = "rcordj55bboundary";
const FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const VIEW_CHANNEL: u64 = 1;
const SEND_MESSAGES: u64 = 1 << 1;
const MANAGE_GUILD: u64 = 1 << 8;
const RED: [u8; 4] = [220, 20, 20, 255];
const BLUE: [u8; 4] = [20, 20, 220, 255];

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
        "rcord-e2e-j55b-{label}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("attachments")).expect("scratch directory");
    directory
}

fn test_config(root: &Path) -> Config {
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
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(label: &str) -> TestServer {
    let files = scratch(label);
    let config = test_config(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    *state.ids.lock().await = SnowflakeGenerator::new(common::next_worker());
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

fn halves(width: u32, height: u32) -> Vec<u8> {
    let image = DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, _| {
        if x < width / 2 {
            Rgba(RED)
        } else {
            Rgba(BLUE)
        }
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut cursor, ImageFormat::Png)
        .expect("encoded image");
    cursor.into_inner()
}

fn animation(width: u32, height: u32, frames: usize) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 30);
        encoder.set_repeat(Repeat::Infinite).expect("repeat");
        for index in 0..frames {
            let shade = u8::try_from(index * 70 % 256).expect("shade");
            let canvas = RgbaImage::from_fn(width, height, |x, _| {
                Rgba([shade, (x % 256) as u8, 30, 255])
            });
            encoder
                .encode_frame(image::Frame::from_parts(
                    canvas,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(100, 1),
                ))
                .expect("frame");
        }
    }
    out
}

fn gif_frames(bytes: &[u8]) -> Vec<(u16, u16)> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    let mut decoder = options
        .read_info(std::io::Cursor::new(bytes))
        .expect("gif decoder");
    let mut frames = Vec::new();
    while let Some(frame) = decoder.read_next_frame().expect("frame") {
        frames.push((frame.width, frame.height));
    }
    frames
}

fn decoded(bytes: &[u8]) -> RgbaImage {
    ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .expect("format")
        .decode()
        .expect("decodable image")
        .to_rgba8()
}

fn multipart(fields: &[(&str, &str)], file: Option<(&str, &str, &[u8])>) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some((filename, content_type, bytes)) = file {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn file_then_fields(file: (&str, &str, &[u8]), fields: &[(&str, &str)]) -> Vec<u8> {
    let (filename, content_type, bytes) = file;
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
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

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn put(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, None).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn send_form(&self, path: &str, account: &Account, body: Vec<u8>) -> (StatusCode, Value) {
        let response = self
            .client
            .post(format!("{}/api/v1{path}", self.http))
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

    async fn public(&self, path: &str) -> (StatusCode, Vec<u8>) {
        let response = self
            .client
            .get(format!("{}{path}", self.http))
            .send()
            .await
            .expect("public request");
        let status = response.status();
        (
            status,
            response.bytes().await.expect("public body").to_vec(),
        )
    }

    async fn guild(&self, owner: &Account, name: &str, members: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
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
        guild_id
    }

    async fn befriend(&self, requester: &Account, target: &Account) {
        let (status, body) = self
            .post("/friends", requester, json!({ "user_id": target.id }))
            .await;
        assert_eq!(status, StatusCode::OK, "friend request: {body}");
        let (status, accepted) = self
            .put(&format!("/friends/{}", requester.id), target)
            .await;
        assert_eq!(status, StatusCode::OK, "accept: {accepted}");
        assert_eq!(accepted["kind"], "friend");
    }

    async fn role(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        permissions: u64,
        position: i32,
    ) -> Snowflake {
        let (status, role) = self
            .post(
                &format!("/guilds/{guild_id}/roles"),
                owner,
                json!({ "name": name, "permissions": permissions, "position": position }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "role {name}: {role}");
        role["id"].snowflake().expect("role id")
    }

    async fn member_roles(
        &self,
        viewer: &Account,
        guild_id: Snowflake,
        member: Snowflake,
    ) -> Vec<Snowflake> {
        let (status, listed) = self
            .get(&format!("/guilds/{guild_id}/member-roles"), viewer)
            .await;
        assert_eq!(status, StatusCode::OK, "member roles: {listed}");
        listed
            .as_array()
            .expect("member roles")
            .iter()
            .find(|entry| entry["user_id"].snowflake() == Some(member))
            .and_then(|entry| entry["role_ids"].as_array())
            .map(|ids| ids.iter().filter_map(JsonId::snowflake).collect())
            .unwrap_or_default()
    }

    fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.files);
    }
}

async fn next_frame(socket: &mut GatewaySocket) -> Value {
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

async fn dispatch_where(
    socket: &mut GatewaySocket,
    event: &str,
    check: impl Fn(&Value) -> bool,
) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

async fn connect_as(server: &TestServer, account: &Account) -> GatewaySocket {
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

fn listed_member(members: &Value, id: Snowflake) -> &Value {
    members
        .as_array()
        .expect("members")
        .iter()
        .find(|member| member["id"].snowflake() == Some(id))
        .expect("listed member")
}

fn holds(update: &Value, role: Snowflake) -> bool {
    update["role_ids"]
        .as_array()
        .is_some_and(|ids| ids.iter().any(|id| id.snowflake() == Some(role)))
}

#[tokio::test]
async fn cosmetics_reach_the_member_list_the_profile_and_the_gateway() {
    let server = spawn_server("cosmetics").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.guild(&alice, "Atelier", &[&bob]).await;
    let mut bob_socket = connect_as(&server, &bob).await;

    let (status, details) = server
        .patch(
            "/users/@me/profile",
            &alice,
            json!({
                "theme": { "primary": "#1E2A44", "accent": "#F2C14E" },
                "avatar_decoration": "nebula",
                "profile_effect": "starfall",
                "nameplate": "cosmos"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "profile: {details}");
    assert_eq!(details["profile_effect"], "starfall");
    assert_eq!(details["nameplate"], "cosmos");
    assert_eq!(details["theme"]["primary"], 0x1E2A44);
    let announced = dispatch_where(&mut bob_socket, "USER_UPDATE", |user| {
        user["id"].snowflake() == Some(alice.id)
    })
    .await;
    assert_eq!(announced["cosmetics"]["avatar_decoration"], "nebula");
    assert_eq!(announced["cosmetics"]["nameplate"], "cosmos");
    assert_eq!(announced["cosmetics"]["theme"]["accent"], 0xF2C14E);

    let (status, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    let listed = listed_member(&members, alice.id);
    assert_eq!(listed["cosmetics"]["profile_effect"], "starfall");
    assert_eq!(listed["cosmetics"]["nameplate"], "cosmos");
    assert_eq!(
        listed_member(&members, bob.id)["cosmetics"],
        json!({}),
        "a plain member carries an empty cosmetics object"
    );
    let (status, profile) = server
        .get(
            &format!("/users/{}/profile?guild_id={guild_id}", alice.id),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "profile: {profile}");
    assert_eq!(profile["cosmetics"]["avatar_decoration"], "nebula");
    assert_eq!(profile["details"]["nameplate"], "cosmos");
    let (status, own) = server.get("/users/@me", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(own["cosmetics"]["profile_effect"], "starfall");

    for (body, expected) in [
        (
            json!({ "nameplate": "https://evil.test/plate.png" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "avatar_decoration": "//evil.test/frame.svg" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "profile_effect": "confettis" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "theme": { "primary": "url(https://evil.test/x)", "accent": "#000000" } }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "theme": { "primary": 16_777_216, "accent": 0 } }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, refused) = server
            .patch("/users/@me/profile", &alice, body.clone())
            .await;
        assert_eq!(status, expected, "{body} → {refused}");
    }

    let (status, member_profile) = server
        .patch(
            &format!("/guilds/{guild_id}/members/@me"),
            &alice,
            json!({
                "theme": { "primary": "#203040", "accent": "#A0B0C0" },
                "avatar_decoration": "crest",
                "profile_effect": "golden_mist",
                "nameplate": "forest"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "server profile: {member_profile}");
    let server_update = dispatch_where(&mut bob_socket, "GUILD_MEMBER_PROFILE_UPDATE", |update| {
        update["user_id"].snowflake() == Some(alice.id)
    })
    .await;
    assert_eq!(server_update["avatar_decoration"], "crest");
    assert_eq!(server_update["profile_effect"], "golden_mist");
    assert_eq!(server_update["nameplate"], "forest");
    assert_eq!(server_update["theme"]["primary"], 0x203040);
    let (status, refused) = server
        .patch(
            &format!("/guilds/{guild_id}/members/@me"),
            &alice,
            json!({ "avatar_decoration": "https://evil.test/frame.png" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, profiles) = server
        .get(&format!("/guilds/{guild_id}/member-profiles"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(profiles[0]["avatar_decoration"], "crest");

    let (status, cleared) = server
        .patch(
            "/users/@me/profile",
            &alice,
            json!({ "nameplate": null, "profile_effect": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    let cleared_update = dispatch_where(&mut bob_socket, "USER_UPDATE", |user| {
        user["id"].snowflake() == Some(alice.id) && user["cosmetics"]["nameplate"].is_null()
    })
    .await;
    assert_eq!(cleared_update["cosmetics"]["avatar_decoration"], "nebula");
    server.cleanup();
}

#[tokio::test]
async fn new_cosmetics_are_accepted_and_every_published_id_still_works() {
    let server = spawn_server("cosmetics-hsc").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.guild(&alice, "Atelier", &[&bob]).await;

    let decorations = [
        "aurora", "ember", "frost", "neon", "sakura", "gold", "stellar", "ocean", "wings", "ivy",
        "nebula", "crest", "dragon", "seraph", "amethyst", "blaze", "storm", "bloom", "kitsune",
        "arcade",
    ];
    let effects = [
        "borealis",
        "starfall",
        "embers",
        "crystals",
        "spectral",
        "golden_mist",
        "petals",
        "bubbles",
        "fireflies",
    ];
    let plates = [
        "dusk", "lagoon", "forest", "ember", "aurora", "sakura", "cosmos", "slate", "circuit",
        "koi", "peaks", "meadow",
    ];
    for (index, decoration) in decorations.iter().enumerate() {
        let owner = if index < 10 { &alice } else { &bob };
        let effect = effects[index % effects.len()];
        let plate = plates[index % plates.len()];
        let (status, saved) = server
            .patch(
                "/users/@me/profile",
                owner,
                json!({
                    "avatar_decoration": decoration,
                    "profile_effect": effect,
                    "nameplate": plate
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{decoration}: {saved}");
        assert_eq!(saved["avatar_decoration"], *decoration);
        assert_eq!(saved["profile_effect"], effect);
        assert_eq!(saved["nameplate"], plate);
    }

    let (status, member_profile) = server
        .patch(
            &format!("/guilds/{guild_id}/members/@me"),
            &alice,
            json!({
                "avatar_decoration": "kitsune",
                "profile_effect": "fireflies",
                "nameplate": "meadow"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "server profile: {member_profile}");
    assert_eq!(member_profile["avatar_decoration"], "kitsune");
    let (status, profiles) = server
        .get(&format!("/guilds/{guild_id}/member-profiles"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "profiles: {profiles}");
    let listed = profiles
        .as_array()
        .and_then(|rows| {
            rows.iter()
                .find(|row| row["user_id"].snowflake() == Some(alice.id))
        })
        .cloned()
        .unwrap_or_default();
    assert_eq!(listed["avatar_decoration"], "kitsune");
    assert_eq!(listed["profile_effect"], "fireflies");
    assert_eq!(listed["nameplate"], "meadow");
    let (status, own) = server.get("/users/@me", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(own["cosmetics"]["avatar_decoration"], "arcade");
    assert_eq!(
        own["cosmetics"]["profile_effect"],
        effects[19 % effects.len()]
    );
    assert_eq!(own["cosmetics"]["nameplate"], plates[19 % plates.len()]);

    for body in [
        json!({ "avatar_decoration": "phoenix" }),
        json!({ "avatar_decoration": "dragon2" }),
        json!({ "avatar_decoration": "Kitsune" }),
        json!({ "profile_effect": "/assets/cosmetics/effects/petals.svg" }),
        json!({ "nameplate": "koi.svg" }),
    ] {
        let (status, refused) = server.patch("/users/@me/profile", &bob, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body} → {refused}");
    }
    server.cleanup();
}

#[tokio::test]
async fn cropped_stills_and_gifs_are_cut_by_the_server_and_bad_frames_are_refused() {
    let server = spawn_server("crop").await;
    let alice = server.register("alice").await;
    let source = halves(600, 200);

    let (status, user) = server
        .send_form(
            "/users/@me/avatar",
            &alice,
            multipart(
                &[
                    ("crop_x", "0"),
                    ("crop_y", "0"),
                    ("crop_w", "1"),
                    ("crop_h", "0.5"),
                    ("rotation", "90"),
                ],
                Some(("halves.png", "image/png", &source)),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "cropped avatar: {user}");
    let url = user["avatar_url"].as_str().expect("avatar url").to_string();
    let (status, bytes) = server.public(&url).await;
    assert_eq!(status, StatusCode::OK);
    let still = decoded(&bytes);
    assert_eq!(still.dimensions(), (200, 200));
    assert_eq!(still.get_pixel(100, 100).0, RED);

    let (status, user) = server
        .send_form(
            "/users/@me/avatar",
            &alice,
            file_then_fields(
                ("halves.png", "image/png", &source),
                &[
                    ("crop_x", "0.5"),
                    ("crop_y", "0"),
                    ("crop_w", "0.3333333"),
                    ("crop_h", "1"),
                ],
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "fields after the file: {user}");
    let url = user["avatar_url"].as_str().expect("avatar url").to_string();
    let still = decoded(&server.public(&url).await.1);
    assert_eq!(still.dimensions(), (200, 200));
    assert_eq!(still.get_pixel(100, 100).0, BLUE);

    let moving = animation(300, 200, 4);
    let (status, user) = server
        .send_form(
            "/users/@me/avatar",
            &alice,
            multipart(
                &[
                    ("crop_x", "0.5"),
                    ("crop_y", "0"),
                    ("crop_w", "0.5"),
                    ("crop_h", "1"),
                ],
                Some(("dance.gif", "image/gif", &moving)),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "cropped gif: {user}");
    let url = user["avatar_url"].as_str().expect("avatar url").to_string();
    assert!(url.starts_with("/api/v1/avatars/a_"), "{url}");
    assert_eq!(
        decoded(&server.public(&url).await.1).dimensions(),
        (150, 150)
    );
    let (status, animated) = server.public(&format!("{url}_gif")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(gif_frames(&animated), [(150, 150); 4]);

    let wide = halves(1200, 600);
    let (status, user) = server
        .send_form(
            "/users/@me/banner",
            &alice,
            multipart(
                &[
                    ("crop_x", "0"),
                    ("crop_y", "0.1"),
                    ("crop_w", "1"),
                    ("crop_h", "0.8"),
                ],
                Some(("banner.png", "image/png", &wide)),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "cropped banner: {user}");
    let banner = user["banner_url"].as_str().expect("banner url").to_string();
    assert_eq!(
        decoded(&server.public(&banner).await.1).dimensions(),
        (960, 384)
    );

    let refusers = [server.register("bea").await, server.register("cyril").await];
    let long = "0.".to_string() + &"1".repeat(40);
    for (index, fields) in [
        vec![("crop_x", "0.1"), ("crop_y", "0.1")],
        vec![
            ("crop_x", "0.8"),
            ("crop_y", "0"),
            ("crop_w", "0.5"),
            ("crop_h", "1"),
        ],
        vec![
            ("crop_x", "-0.1"),
            ("crop_y", "0"),
            ("crop_w", "0.5"),
            ("crop_h", "1"),
        ],
        vec![
            ("crop_x", "0"),
            ("crop_y", "0"),
            ("crop_w", "0"),
            ("crop_h", "1"),
        ],
        vec![
            ("crop_x", "https://evil.test/a.png"),
            ("crop_y", "0"),
            ("crop_w", "1"),
            ("crop_h", "1"),
        ],
        vec![
            ("crop_x", long.as_str()),
            ("crop_y", "0"),
            ("crop_w", "0.5"),
            ("crop_h", "1"),
        ],
        vec![("rotation", "45")],
        vec![
            ("note", "1"),
            ("note", "2"),
            ("note", "3"),
            ("note", "4"),
            ("note", "5"),
            ("note", "6"),
            ("note", "7"),
            ("note", "8"),
            ("note", "9"),
        ],
    ]
    .into_iter()
    .enumerate()
    {
        let (status, refused) = server
            .send_form(
                "/users/@me/avatar",
                &refusers[index % 2],
                multipart(&fields, Some(("halves.png", "image/png", &source))),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{fields:?} → {refused}");
    }
    let mut oversized = source.clone();
    oversized.resize(8 * 1024 * 1024 + 1, 0);
    let (status, _) = server
        .send_form(
            "/users/@me/avatar",
            &refusers[0],
            multipart(
                &[
                    ("crop_x", "0"),
                    ("crop_y", "0"),
                    ("crop_w", "1"),
                    ("crop_h", "1"),
                ],
                Some(("huge.png", "image/png", &oversized)),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, fake) = server
        .send_form(
            "/users/@me/avatar",
            &refusers[1],
            multipart(
                &[
                    ("crop_x", "0"),
                    ("crop_y", "0"),
                    ("crop_w", "1"),
                    ("crop_h", "1"),
                ],
                Some(("fake.png", "image/png", b"<svg onload=alert(1)>")),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{fake}");
    server.cleanup();
}

#[tokio::test]
async fn a_second_member_sees_exact_mutuals_and_never_a_private_server() {
    let server = spawn_server("mutuals").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let atelier = server.guild(&alice, "Atelier", &[&bob, &carol]).await;
    let jardin = server.guild(&alice, "Jardin", &[&bob]).await;
    server.guild(&carol, "Cave secrète", &[&dave]).await;
    server.befriend(&alice, &dave).await;
    server.befriend(&bob, &dave).await;
    server.befriend(&carol, &dave).await;

    let (status, mutuals) = server
        .get(&format!("/users/{}/mutuals", alice.id), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{mutuals}");
    let guilds: Vec<Snowflake> = mutuals["guilds"]
        .as_array()
        .expect("guilds")
        .iter()
        .filter_map(|guild| guild["id"].snowflake())
        .collect();
    assert_eq!(guilds, [atelier, jardin]);
    let friends: Vec<Snowflake> = mutuals["friends"]
        .as_array()
        .expect("friends")
        .iter()
        .filter_map(|friend| friend["id"].snowflake())
        .collect();
    assert_eq!(friends, [dave.id]);

    let (status, carol_seen) = server
        .get(&format!("/users/{}/mutuals", carol.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = carol_seen["guilds"]
        .as_array()
        .expect("guilds")
        .iter()
        .filter_map(|guild| guild["name"].as_str())
        .collect();
    assert_eq!(names, ["Atelier"]);
    assert!(!carol_seen.to_string().contains("Cave secrète"));

    let stranger = server.register("erin").await;
    let (status, _) = server
        .get(&format!("/users/{}/mutuals", carol.id), &stranger)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, own) = server
        .get(&format!("/users/{}/mutuals", bob.id), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(own["guilds"], json!([]));

    let mut alice_socket = connect_as(&server, &alice).await;
    let (status, dm) = server
        .post(
            "/users/@me/channels",
            &bob,
            json!({ "recipient_id": alice.id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "dm: {dm}");
    let dm_id = dm["id"].snowflake().expect("dm id");
    let (status, sent) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &bob,
            json!({ "content": "Salut depuis la carte de profil" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let received = dispatch_where(&mut alice_socket, "DM_MESSAGE_CREATE", |data| {
        data["message"]["content"] == "Salut depuis la carte de profil"
    })
    .await;
    assert_eq!(received["message"]["author_id"].snowflake(), Some(bob.id));
    server.cleanup();
}

#[tokio::test]
async fn inline_roles_follow_the_hierarchy_broadcast_and_land_in_the_audit_log() {
    let server = spawn_server("roles").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let guild_id = server
        .guild(&alice, "Atelier", &[&bob, &carol, &dave, &erin])
        .await;
    let base = VIEW_CHANNEL | SEND_MESSAGES;
    let modo = server
        .role(&alice, guild_id, "Modo", base | MANAGE_GUILD, 5)
        .await;
    let membre = server.role(&alice, guild_id, "Membre+", base, 2).await;
    let haut = server.role(&alice, guild_id, "Haut", base, 7).await;
    for (member, role) in [(&bob, modo), (&erin, modo), (&dave, haut)] {
        let (status, body) = server
            .put(
                &format!("/guilds/{guild_id}/members/{}/roles/{role}", member.id),
                &alice,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let mut watcher = connect_as(&server, &carol).await;

    let added_path = format!("/guilds/{guild_id}/members/{}/roles/{membre}", carol.id);
    let (status, body) = server.put(&added_path, &bob).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let granted = dispatch_where(&mut watcher, "GUILD_MEMBER_UPDATE", |update| {
        update["user_id"].snowflake() == Some(carol.id) && holds(update, membre)
    })
    .await;
    assert!(holds(&granted, membre));
    let (status, body) = server.delete(&added_path, &bob).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    dispatch_where(&mut watcher, "GUILD_MEMBER_UPDATE", |update| {
        update["user_id"].snowflake() == Some(carol.id) && !holds(update, membre)
    })
    .await;
    assert!(!server
        .member_roles(&alice, guild_id, carol.id)
        .await
        .contains(&membre));

    let refusals = [
        (
            format!("/guilds/{guild_id}/members/{}/roles/{haut}", carol.id),
            &bob,
            "a role above the actor",
        ),
        (
            format!("/guilds/{guild_id}/members/{}/roles/{modo}", carol.id),
            &bob,
            "a role level with the actor",
        ),
        (
            format!("/guilds/{guild_id}/members/{}/roles/{membre}", dave.id),
            &bob,
            "a member above the actor",
        ),
        (
            format!("/guilds/{guild_id}/members/{}/roles/{membre}", erin.id),
            &bob,
            "a member level with the actor",
        ),
        (
            format!("/guilds/{guild_id}/members/{}/roles/{membre}", alice.id),
            &bob,
            "the owner",
        ),
        (
            format!("/guilds/{guild_id}/members/{}/roles/{membre}", dave.id),
            &carol,
            "no permission",
        ),
    ];
    for (path, actor, label) in &refusals {
        let (status, body) = server.put(path, actor).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{label}: {body}");
    }
    let (status, _) = server
        .delete(
            &format!("/guilds/{guild_id}/members/{}/roles/{haut}", dave.id),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(server
        .member_roles(&alice, guild_id, dave.id)
        .await
        .contains(&haut));

    let (status, body) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{membre}", bob.id),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "self: {body}");
    let (status, body) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{membre}", dave.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "owner: {body}");

    let (status, page) = server
        .get(
            &format!("/guilds/{guild_id}/audit-logs?action_type=member_role_update"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let entries = page["entries"].as_array().expect("entries");
    assert!(entries.iter().any(|entry| {
        entry["actor_id"].snowflake() == Some(bob.id)
            && entry["target_id"].snowflake() == Some(carol.id)
    }));
    server.cleanup();
}
