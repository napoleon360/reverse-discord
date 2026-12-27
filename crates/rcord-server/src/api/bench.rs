use crate::config::{
    random_secret, Config, DEFAULT_ATTACHMENT_URL_TTL_SECS, DEFAULT_GATEWAY_HEARTBEAT_MS,
};
use crate::state::AppState;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::Permissions;
use std::net::SocketAddr;

pub const ALICE: UserId = UserId::from_u64(1);
pub const BOB: UserId = UserId::from_u64(2);
pub const CAROL: UserId = UserId::from_u64(3);
pub const GUILD: GuildId = GuildId::from_u64(10);
pub const LOBBY: ChannelId = ChannelId::from_u64(20);
pub const OFFICE: ChannelId = ChannelId::from_u64(21);
pub const STUDIO: ChannelId = ChannelId::from_u64(22);

const PEOPLE_AND_ROOMS: &str =
    "INSERT INTO users (id, username, username_canonical, password_hash) VALUES
         (1, 'alice', 'alice', 'a'), (2, 'bob', 'bob', 'b'), (3, 'carol', 'carol', 'c'), (4, 'dave', 'dave', 'd');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1), (10, 2), (10, 3), (10, 4);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES
         (20, 10, 'Accueil', 'voice', 0), (21, 10, 'Bureau', 'voice', 1), (22, 10, 'Studio', 'voice', 2);
     INSERT INTO sessions (id, token_hash, user_id, created_at, last_seen_at, expires_at) VALUES
         (9, hex(zeroblob(32)), 3, 0, 0, 4102444800);";

pub async fn workshop() -> AppState {
    let config = Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: std::env::temp_dir(),
        data_dir: std::env::temp_dir(),
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: String::new(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: 64,
        attachment_url_secret: random_secret(),
        attachment_url_ttl_secs: DEFAULT_ATTACHMENT_URL_TTL_SECS,
    };
    let db = rcord_db::Db::connect(&config.database_url)
        .await
        .expect("a database in memory");
    sqlx::raw_sql(PEOPLE_AND_ROOMS)
        .execute(&db.pool)
        .await
        .expect("people and rooms");
    let seen = Permissions::VIEW_CHANNEL | Permissions::CONNECT;
    for (id, bits, position) in [
        (GUILD.as_u64(), seen, 0),
        (40, seen | Permissions::MOVE_MEMBERS, 1),
    ] {
        sqlx::query(
            "INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id as i64)
        .bind(GUILD.as_u64() as i64)
        .bind(format!("role {id}"))
        .bind(bits.bits() as i64)
        .bind(position)
        .execute(&db.pool)
        .await
        .expect("a role");
    }
    sqlx::raw_sql("INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 2, 40);")
        .execute(&db.pool)
        .await
        .expect("a member with a role");
    sqlx::query(
        "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
         VALUES (?, 40, 'role', 0, ?)",
    )
    .bind(OFFICE.as_u64() as i64)
    .bind(Permissions::MOVE_MEMBERS.bits() as i64)
    .execute(&db.pool)
    .await
    .expect("a room apart");
    AppState::new(db, config)
}
