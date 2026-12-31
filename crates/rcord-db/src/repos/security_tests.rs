use super::instance::{self, AccountDeletion};
use super::{export, guilds, security, sessions, users};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, SessionId, Snowflake, UserId};
use rcord_proto::rest::{Channel, ChannelType, Guild};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const GUILD: GuildId = GuildId::from_u64(100);
const GENERAL: ChannelId = ChannelId::from_u64(110);
const FAR_FUTURE: i64 = 32_472_144_000;
const LONG_AGO: i64 = 946_684_800;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j6-{name}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

fn url_of(path: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

async fn remove_scratch(directory: &Path) {
    for _ in 0..50 {
        if std::fs::remove_dir_all(directory).is_ok() || !directory.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    let (value,) = sqlx::query_as::<_, (i64,)>(sql)
        .fetch_one(pool)
        .await
        .expect(sql);
    value
}

async fn seeded() -> SqlitePool {
    let pool = Db::connect("sqlite::memory:")
        .await
        .expect("in-memory database")
        .pool;
    users::insert(&pool, ALICE, "alice", "hash-a")
        .await
        .expect("alice");
    users::insert(&pool, BOB, "bob", "hash-b")
        .await
        .expect("bob");
    let guild = Guild {
        id: GUILD,
        name: "HQ".into(),
        owner_id: ALICE,
        icon_url: None,
        banner_url: None,
        summaries_enabled: false,
        summaries_adult_rooms: false,
    };
    let general = Channel {
        id: GENERAL,
        guild_id: GUILD,
        name: "general".into(),
        kind: ChannelType::Text,
        parent_id: None,
        position: 0,
        topic: String::new(),
        slowmode_secs: 0,
        user_limit: 0,
        voice_status: String::new(),
        is_temp_voice_generator: false,
        temp_voice_owner_id: None,
        is_announcement: false,
        default_spoiler: false,
        permission_overwrites: Vec::new(),
        summaries_disabled: false,
        voice_encrypted: false,
        nsfw: false,
        public_web: false,
    };
    guilds::create(&pool, &guild, &[general])
        .await
        .expect("guild");
    guilds::add_member(&pool, GUILD, BOB).await.expect("member");
    pool
}

fn session<'a>(
    id: u64,
    token: &'a str,
    user_id: UserId,
    expires_at: i64,
) -> sessions::NewSession<'a> {
    sessions::NewSession {
        id: SessionId::from_u64(id),
        token,
        user_id,
        user_agent: Some("Mozilla/5.0 (Windows NT 10.0) Chrome/130"),
        ip_addr: Some("203.0.113.0/24"),
        created_at: 1_000 + id as i64,
        expires_at,
        access_expires_at: None,
    }
}

#[tokio::test]
async fn migration_0012_replays_on_a_populated_0011_database() {
    let directory = scratch("migration");
    let database = directory.join("rcord.db");
    let options = SqliteConnectOptions::from_str(&url_of(&database))
        .expect("connection options")
        .foreign_keys(true);
    let legacy_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("file database");
    let legacy = Migrator {
        migrations: Cow::Owned(
            LEGACY
                .iter()
                .filter(|migration| migration.version <= 11)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0011");
    sqlx::raw_sql(
        "INSERT INTO users (id, username, password_hash, is_instance_admin, storage_quota_bytes)
             VALUES (1, 'alice', 'hash-a', 1, 5000);
         INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
         INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
         INSERT INTO guild_members (guild_id, user_id, communication_disabled_until) VALUES (100, 2, 4102444800);
         INSERT INTO channels (id, guild_id, name, kind) VALUES (110, 100, 'general', 'text');
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (500, 110, 2, 'avant la migration');
         INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes)
             VALUES (600, 500, 2, 'plan.png', '600', 1200);
         INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 2, 'friend');
         INSERT INTO relationships (user_id, target_id, kind) VALUES (2, 1, 'friend');
         INSERT INTO guild_bans (guild_id, user_id, moderator_id, reason) VALUES (100, 2, 1, 'essai');
         INSERT INTO audit_logs (id, guild_id, actor_id, target_id, action_type) VALUES (700, 100, 1, 2, 'member_ban_add');
         UPDATE instance_settings SET value = 'invite_only' WHERE key = 'registration_mode';
         INSERT INTO sessions (token, user_id, expires_at) VALUES ('jeton-en-clair', 2, '2999-01-01 00:00:00');
         INSERT INTO sessions (token, user_id, expires_at, revoked) VALUES ('jeton-revoque', 2, '2999-01-01 00:00:00', 1);
         INSERT INTO sessions (token, user_id, expires_at) VALUES ('jeton-perime', 1, '2000-01-01 00:00:00');",
    )
    .execute(&legacy_pool)
    .await
    .expect("populated 0011 database");
    legacy_pool.close().await;

    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0012 on a 0011 database");
    let pool = &db.pool;
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        89
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM sessions").await, 0);
    for token in ["jeton-en-clair", "jeton-revoque", "jeton-perime"] {
        assert_eq!(
            sessions::user_id_for_token(pool, token)
                .await
                .expect("legacy token"),
            None
        );
    }
    let columns: Vec<String> =
        sqlx::query_as::<_, (String,)>("SELECT name FROM pragma_table_info('sessions')")
            .fetch_all(pool)
            .await
            .expect("session columns")
            .into_iter()
            .map(|(name,)| name)
            .collect();
    assert_eq!(
        columns,
        [
            "id",
            "token_hash",
            "user_id",
            "user_agent",
            "ip_addr",
            "created_at",
            "last_seen_at",
            "expires_at",
            "revoked",
            "access_expires_at",
            "sudo_until"
        ]
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM users").await, 2);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM users
             WHERE totp_secret IS NULL AND totp_enabled = 0 AND totp_last_step = 0"
        )
        .await,
        2
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_backup_codes").await,
        0
    );
    let alice = instance::account(pool, ALICE)
        .await
        .expect("alice flags")
        .expect("alice");
    assert!(alice.is_instance_admin);
    assert_eq!(alice.storage_quota_bytes, Some(5_000));
    let bob = instance::account(pool, BOB)
        .await
        .expect("bob flags")
        .expect("bob");
    assert_eq!(bob.storage_used_bytes, 1_200);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM messages WHERE id = 500").await,
        1
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM relationships").await, 2);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM guild_bans").await, 1);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM audit_logs").await, 1);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM guild_member_sanctions WHERE communication_disabled_until = 4102444800"
        )
        .await,
        1
    );
    assert_eq!(
        instance::settings(pool)
            .await
            .expect("settings")
            .registration_mode,
        rcord_proto::admin::RegistrationMode::InviteOnly
    );
    sessions::insert(pool, &session(9, "neuf", BOB, FAR_FUTURE))
        .await
        .expect("new session");
    assert_eq!(
        sessions::user_id_for_token(pool, "neuf")
            .await
            .expect("new token"),
        Some(BOB)
    );

    let backups: Vec<PathBuf> = std::fs::read_dir(directory.join(crate::pool::BACKUP_DIR))
        .expect("backup directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    assert_eq!(backups.len(), 1);
    let name = backups[0]
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    assert!(name.is_some_and(|n| n.starts_with("pre-migration-0011-to-0089-")));
    let saved = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::from_str(&url_of(&backups[0])).expect("backup options"))
        .await
        .expect("backup database");
    assert_eq!(
        count(&saved, "SELECT MAX(version) FROM _sqlx_migrations").await,
        11
    );
    assert_eq!(count(&saved, "SELECT COUNT(*) FROM sessions").await, 3);
    saved.close().await;
    db.pool.close().await;

    let reopened = Db::connect(&url_of(&database))
        .await
        .expect("reopened database");
    assert_eq!(
        count(&reopened.pool, "SELECT COUNT(*) FROM sessions").await,
        1
    );
    reopened.pool.close().await;
    assert_eq!(
        std::fs::read_dir(directory.join(crate::pool::BACKUP_DIR))
            .expect("backup directory")
            .count(),
        1
    );
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn sessions_keep_only_the_hash_of_their_token() {
    let pool = seeded().await;
    let token = "8f14e45fceea167a5a36dedd4bea2543";
    sessions::insert(&pool, &session(1, token, ALICE, FAR_FUTURE))
        .await
        .expect("session");
    sessions::insert(&pool, &session(2, "autre", ALICE, FAR_FUTURE))
        .await
        .expect("second session");
    sessions::insert(&pool, &session(3, "bob", BOB, FAR_FUTURE))
        .await
        .expect("bob session");
    sessions::insert(&pool, &session(4, "perime", ALICE, LONG_AGO))
        .await
        .expect("expired session");
    let stored: Vec<String> =
        sqlx::query_as::<_, (String,)>("SELECT token_hash FROM sessions ORDER BY id")
            .fetch_all(&pool)
            .await
            .expect("hashes")
            .into_iter()
            .map(|(hash,)| hash)
            .collect();
    assert_eq!(
        sessions::token_hash("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(stored[0], sessions::token_hash(token));
    for hash in &stored {
        assert_eq!(hash.len(), 64);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(!hash.contains(token));
    }
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM sessions WHERE token_hash = '8f14e45fceea167a5a36dedd4bea2543'"
        )
        .await,
        0
    );

    let authenticated = sessions::authenticate(&pool, token)
        .await
        .expect("authenticate")
        .expect("valid session");
    assert_eq!(authenticated.session_id, SessionId::from_u64(1));
    assert_eq!(authenticated.user_id, ALICE);
    assert_eq!(authenticated.last_seen_at, 1_001);
    assert!(sessions::authenticate(&pool, "perime")
        .await
        .expect("expired")
        .is_none());
    assert!(sessions::touch(&pool, SessionId::from_u64(1), 5_000, 4_940)
        .await
        .expect("touch"));
    assert!(
        !sessions::touch(&pool, SessionId::from_u64(1), 5_010, 4_950)
            .await
            .expect("fresh session untouched")
    );

    let active = sessions::active(&pool, ALICE).await.expect("active");
    let ids: Vec<u64> = active.iter().map(|s| s.id.as_u64()).collect();
    assert_eq!(ids, [1, 2]);
    assert_eq!(active[0].last_seen_at, 5_000);
    assert_eq!(active[0].ip_addr.as_deref(), Some("203.0.113.0/24"));
    assert_eq!(
        active[0].user_agent.as_deref(),
        Some("Mozilla/5.0 (Windows NT 10.0) Chrome/130")
    );

    assert!(!sessions::revoke_by_id(&pool, BOB, SessionId::from_u64(2))
        .await
        .expect("foreign session"));
    assert!(sessions::revoke_by_id(&pool, ALICE, SessionId::from_u64(2))
        .await
        .expect("own session"));
    assert!(
        !sessions::revoke_by_id(&pool, ALICE, SessionId::from_u64(2))
            .await
            .expect("already revoked")
    );
    assert_eq!(
        sessions::user_id_for_token(&pool, "autre")
            .await
            .expect("revoked"),
        None
    );
    assert!(
        !sessions::revoke_by_id(&pool, ALICE, SessionId::from_u64(4))
            .await
            .expect("expired session")
    );
    sessions::revoke(&pool, token).await.expect("logout");
    assert!(sessions::active(&pool, ALICE)
        .await
        .expect("none")
        .is_empty());
    assert_eq!(sessions::active(&pool, BOB).await.expect("bob").len(), 1);
}

#[tokio::test]
async fn totp_secrets_and_backup_codes_follow_their_lifecycle() {
    let pool = seeded().await;
    let initial = security::totp_state(&pool, ALICE)
        .await
        .expect("state")
        .expect("alice");
    assert_eq!(
        initial,
        security::TotpState {
            secret: None,
            enabled: false,
            last_step: 0
        }
    );
    assert!(!security::enable(&pool, ALICE, 10, &[])
        .await
        .expect("enable without secret"));
    assert!(
        security::set_pending_secret(&pool, ALICE, "JBSWY3DPEHPK3PXP")
            .await
            .expect("pending")
    );
    assert!(
        security::set_pending_secret(&pool, ALICE, "KRSXG5CTMVRXEZLU")
            .await
            .expect("replaced")
    );
    let codes: Vec<String> = ["aaaabbbbccccdddd", "eeeeffffgggghhhh"]
        .iter()
        .map(|code| code.to_string())
        .collect();
    assert!(security::enable(&pool, ALICE, 100, &codes)
        .await
        .expect("enable"));
    assert!(!security::enable(&pool, ALICE, 101, &codes)
        .await
        .expect("enable twice"));
    assert!(
        !security::set_pending_secret(&pool, ALICE, "JBSWY3DPEHPK3PXP")
            .await
            .expect("setup while enabled")
    );
    let enabled = security::totp_state(&pool, ALICE)
        .await
        .expect("state")
        .expect("alice");
    assert_eq!(enabled.secret.as_deref(), Some("KRSXG5CTMVRXEZLU"));
    assert!(enabled.enabled);
    assert_eq!(enabled.last_step, 100);
    let hashes: Vec<String> = sqlx::query_as::<_, (String,)>(
        "SELECT code_hash FROM user_backup_codes WHERE user_id = 1 ORDER BY code_hash",
    )
    .fetch_all(&pool)
    .await
    .expect("backup hashes")
    .into_iter()
    .map(|(hash,)| hash)
    .collect();
    assert_eq!(hashes.len(), 2);
    assert!(hashes
        .iter()
        .all(|hash| hash.len() == 64 && !codes.contains(hash)));

    assert!(!security::claim_step(&pool, ALICE, 100)
        .await
        .expect("replay"));
    assert!(!security::claim_step(&pool, ALICE, 99).await.expect("older"));
    assert!(security::claim_step(&pool, ALICE, 101).await.expect("next"));
    assert!(!security::claim_step(&pool, BOB, 101)
        .await
        .expect("no totp for bob"));

    assert!(
        security::consume_backup_code(&pool, ALICE, "aaaabbbbccccdddd")
            .await
            .expect("backup code")
    );
    assert!(
        !security::consume_backup_code(&pool, ALICE, "aaaabbbbccccdddd")
            .await
            .expect("single use")
    );
    assert!(
        !security::consume_backup_code(&pool, BOB, "eeeeffffgggghhhh")
            .await
            .expect("someone else's code")
    );
    assert!(
        !security::consume_backup_code(&pool, ALICE, "zzzzzzzzzzzzzzzz")
            .await
            .expect("unknown code")
    );

    assert!(security::disable(&pool, ALICE).await.expect("disable"));
    assert!(!security::disable(&pool, ALICE)
        .await
        .expect("disable twice"));
    assert_eq!(
        security::totp_state(&pool, ALICE)
            .await
            .expect("state")
            .expect("alice"),
        initial
    );
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM user_backup_codes").await,
        0
    );
    assert!(
        !security::consume_backup_code(&pool, ALICE, "eeeeffffgggghhhh")
            .await
            .expect("code removed")
    );

    assert!(security::set_pending_secret(&pool, BOB, "JBSWY3DPEHPK3PXP")
        .await
        .expect("bob pending"));
    assert!(security::enable(&pool, BOB, 5, &codes)
        .await
        .expect("bob enable"));
    sessions::insert(&pool, &session(7, "bob", BOB, FAR_FUTURE))
        .await
        .expect("bob session");
    let deleted = instance::delete_account(&pool, BOB, "deleted:2", "Utilisateur supprimé", 9)
        .await
        .expect("deletion");
    assert!(matches!(deleted, AccountDeletion::Deleted(_)));
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM users WHERE id = 2 AND totp_secret IS NULL AND totp_enabled = 0"
        )
        .await,
        1
    );
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM user_backup_codes").await,
        0
    );
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM sessions").await, 0);
    assert!(security::totp_state(&pool, BOB)
        .await
        .expect("deleted state")
        .is_none());
}

#[tokio::test]
async fn exports_gather_what_the_user_wrote_and_nothing_secret() {
    let pool = seeded().await;
    sqlx::raw_sql(
        "UPDATE users SET totp_secret = 'JBSWY3DPEHPK3PXP', totp_enabled = 1 WHERE id = 2;
         UPDATE guild_members SET nickname = 'bobby', guild_bio = 'pilote' WHERE guild_id = 100 AND user_id = 2;
         INSERT INTO messages (id, channel_id, author_id, content, reply_to) VALUES (500, 110, 2, 'premier', NULL);
         INSERT INTO messages (id, channel_id, author_id, content, reply_to, edited) VALUES (501, 110, 2, 'second', 500, 1);
         INSERT INTO messages (id, channel_id, author_id, content, deleted) VALUES (502, 110, 2, '', 1);
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (503, 110, 1, 'message d''alice');
         INSERT INTO dm_channels (id, is_group) VALUES (300, 0);
         INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 1);
         INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 2);
         INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (700, 300, 2, 'privé');
         INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (701, 300, 1, 'réponse d''alice');
         INSERT INTO relationships (user_id, target_id, kind) VALUES (2, 1, 'friend');
         INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 2, 'friend');
         INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, content_type, size_bytes)
             VALUES (600, 501, 2, 'plan.png', '600', 'image/png', 42);
         INSERT INTO attachments (id, uploader_id, filename, stored_name, size_bytes)
             VALUES (601, 2, 'brouillon.txt', '601', 3);
         INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes)
             VALUES (602, 503, 1, 'alice.txt', '602', 5);",
    )
    .execute(&pool)
    .await
    .expect("content");
    sessions::insert(&pool, &session(8, "courante", BOB, FAR_FUTURE))
        .await
        .expect("current session");
    sessions::insert(&pool, &session(9, "ailleurs", BOB, FAR_FUTURE))
        .await
        .expect("other session");

    let exported = export::collect(&pool, BOB, SessionId::from_u64(8), 1_234)
        .await
        .expect("export")
        .expect("bob exists");
    assert_eq!(exported.format, "rcord-export");
    assert_eq!(exported.version, 1);
    assert_eq!(exported.generated_at, 1_234);
    assert_eq!(exported.profile.username, "bob");
    assert!(exported.account.totp_enabled);
    assert!(!exported.account.is_instance_admin);
    assert_eq!(exported.account.storage_used_bytes, 45);
    assert_eq!(exported.guilds.len(), 1);
    assert_eq!(exported.guilds[0].id, GUILD);
    assert!(!exported.guilds[0].owner);
    assert_eq!(exported.guilds[0].nick.as_deref(), Some("bobby"));
    assert_eq!(exported.guilds[0].bio.as_deref(), Some("pilote"));
    assert_eq!(exported.relationships.len(), 1);
    assert_eq!(exported.relationships[0].user_id, ALICE);
    assert_eq!(exported.relationships[0].username, "alice");
    assert_eq!(exported.relationships[0].kind, "friend");
    let contents: Vec<&str> = exported
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect();
    assert_eq!(contents, ["premier", "second"]);
    assert_eq!(
        exported.messages[1].reply_to,
        Some(Snowflake::from_u64(500))
    );
    assert!(exported.messages[1].edited);
    assert_eq!(exported.messages[0].channel_name, "general");
    assert_eq!(exported.messages[0].guild_id, GUILD);
    assert_eq!(exported.dm_messages.len(), 1);
    assert_eq!(exported.dm_messages[0].content, "privé");
    assert_eq!(exported.dm_messages[0].dm_id, Snowflake::from_u64(300));
    let files: Vec<&str> = exported
        .attachments
        .iter()
        .map(|a| a.filename.as_str())
        .collect();
    assert_eq!(files, ["plan.png", "brouillon.txt"]);
    assert_eq!(
        exported.attachments[0].message_id,
        Some(Snowflake::from_u64(501))
    );
    assert_eq!(exported.sessions.len(), 2);
    assert_eq!(
        exported
            .sessions
            .iter()
            .filter(|s| s.current)
            .map(|s| s.id.as_u64())
            .collect::<Vec<_>>(),
        [8]
    );

    for hidden in [
        "UPDATE roles SET permissions = 0 WHERE guild_id = 100",
        "DELETE FROM guild_members WHERE guild_id = 100 AND user_id = 2",
    ] {
        sqlx::raw_sql(hidden).execute(&pool).await.expect(hidden);
        let page = export::messages_page(&pool, BOB, export::FIRST_PAGE, 10)
            .await
            .expect("a page");
        let rooms: Vec<&str> = page.iter().map(|m| m.channel_name.as_str()).collect();
        assert_eq!(rooms, ["salon inaccessible"; 2], "{hidden}");
        assert_eq!(page[0].content, "premier");
    }

    let json = serde_json::to_string(&exported).expect("json");
    for secret in [
        "hash-b",
        "JBSWY3DPEHPK3PXP",
        "courante",
        "ailleurs",
        "message d'alice",
        "réponse d'alice",
        "alice.txt",
        &sessions::token_hash("courante"),
    ] {
        assert!(!json.contains(secret), "{secret} must not be exported");
    }
    assert!(
        export::collect(&pool, UserId::from_u64(999), SessionId::from_u64(1), 0)
            .await
            .expect("unknown")
            .is_none()
    );
}
