use super::instance::{self, AccountDeletion};
use super::preferences::{self, SettingsUpdate, UpdateOutcome};
use super::{channels, export, guilds, security, sessions, users};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, SessionId, Snowflake, UserId};
use rcord_proto::preferences::{
    NotificationLevel, NotificationScope, NotificationSetting, NotificationTarget, Theme,
    UiPreferences, UserSettings, MAX_NOTIFICATION_SETTINGS,
};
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
const ANNOUNCES: ChannelId = ChannelId::from_u64(111);
const FAR_FUTURE: i64 = 32_472_144_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j7-{name}-{}-{stamp}", std::process::id()));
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

fn hash_of(seed: u32) -> String {
    format!("{seed:064x}")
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
    let text = |id: ChannelId, name: &str, position: i32| Channel {
        id,
        guild_id: GUILD,
        name: name.into(),
        kind: ChannelType::Text,
        parent_id: None,
        position,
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
    guilds::create(
        &pool,
        &guild,
        &[text(GENERAL, "general", 0), text(ANNOUNCES, "annonces", 1)],
    )
    .await
    .expect("guild");
    guilds::add_member(&pool, GUILD, BOB).await.expect("member");
    pool
}

fn setting(
    scope: NotificationScope,
    scope_id: Option<u64>,
    level: NotificationLevel,
    muted_until: Option<i64>,
    suppress_everyone: bool,
) -> NotificationSetting {
    NotificationSetting {
        scope,
        scope_id: scope_id.map(Snowflake::from_u64),
        level,
        muted_until,
        suppress_everyone,
    }
}

#[tokio::test]
async fn migration_0013_replays_on_a_populated_0012_database() {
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
                .filter(|migration| migration.version <= 12)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0012");
    let seed = format!(
        "INSERT INTO users (id, username, password_hash, is_instance_admin, totp_secret, totp_enabled, totp_last_step)
             VALUES (1, 'alice', 'hash-a', 1, 'JBSWY3DPEHPK3PXP', 1, 55);
         INSERT INTO users (id, username, password_hash, display_name) VALUES (2, 'bob', 'hash-b', 'Bob');
         INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
         INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
         INSERT INTO channels (id, guild_id, name, kind) VALUES (110, 100, 'general', 'text');
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (500, 110, 2, 'avant les préférences');
         INSERT INTO channel_read_states (user_id, channel_id, last_read_message_id, mention_count) VALUES (1, 110, 500, 0);
         INSERT INTO user_backup_codes (user_id, code_hash) VALUES (1, '{backup}');
         INSERT INTO audit_logs (id, guild_id, actor_id, target_id, action_type) VALUES (700, 100, 1, 2, 'member_kick');
         INSERT INTO sessions (id, token_hash, user_id, user_agent, ip_addr, created_at, last_seen_at, expires_at)
             VALUES (900, '{first}', 1, 'Chrome', '203.0.113.0/24', 1000, 1000, {FAR_FUTURE});
         INSERT INTO sessions (id, token_hash, user_id, created_at, last_seen_at, expires_at)
             VALUES (901, '{second}', 2, 1000, 1000, {FAR_FUTURE});
         UPDATE instance_settings SET value = 'closed' WHERE key = 'registration_mode';",
        backup = hash_of(7),
        first = hash_of(1),
        second = hash_of(2),
    );
    sqlx::raw_sql(&seed)
        .execute(&legacy_pool)
        .await
        .expect("populated 0012 database");
    legacy_pool.close().await;

    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0013 on a 0012 database");
    let pool = &db.pool;
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        89
    );
    assert_eq!(crate::pool::latest_migration(), 89);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_notification_settings").await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_ui_preferences WHERE updated_at > 0"
        )
        .await,
        0
    );
    for user in [ALICE, BOB] {
        let mut existing = UserSettings::default();
        existing.ui.onboarding_completed = true;
        existing.ui.dm_privacy = rcord_proto::preferences::DmPrivacy::GuildMembers;
        existing.ui.message_requests_offer = true;
        assert_eq!(
            preferences::settings(pool, user).await.expect("defaults"),
            existing
        );
    }
    let defaults = preferences::ui(pool, BOB).await.expect("bob defaults");
    assert_eq!(defaults.theme, Theme::Dark);
    assert_eq!(defaults.font_scale, 100);
    assert!(!defaults.ptt_enabled);
    assert_eq!(defaults.ptt_key, "Backquote");
    assert_eq!(defaults.ptt_release_ms, 200);
    assert_eq!(defaults.vad_threshold, 0.02);
    assert_eq!(defaults.updated_at, None);

    assert_eq!(count(pool, "SELECT COUNT(*) FROM sessions").await, 2);
    assert!(sessions::authenticate(pool, "jeton-inconnu")
        .await
        .expect("unknown token")
        .is_none());
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM sessions WHERE user_id = 1 AND user_agent = 'Chrome' AND revoked = 0"
        )
        .await,
        1
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM users").await, 2);
    let alice_totp = security::totp_state(pool, ALICE)
        .await
        .expect("totp state")
        .expect("alice");
    assert!(alice_totp.enabled);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_backup_codes WHERE user_id = 1"
        )
        .await,
        1
    );
    assert!(
        instance::account(pool, ALICE)
            .await
            .expect("alice flags")
            .expect("alice")
            .is_instance_admin
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM messages WHERE id = 500").await,
        1
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM channel_read_states").await,
        1
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM audit_logs").await, 1);
    assert_eq!(
        instance::settings(pool)
            .await
            .expect("instance settings")
            .registration_mode,
        rcord_proto::admin::RegistrationMode::Closed
    );

    let chosen = UiPreferences {
        theme: Theme::Light,
        font_scale: 125,
        ..UiPreferences::default()
    };
    let muted = [setting(
        NotificationScope::Guild,
        Some(100),
        NotificationLevel::Nothing,
        Some(FAR_FUTURE),
        false,
    )];
    assert_eq!(
        preferences::update(
            pool,
            BOB,
            SettingsUpdate {
                ui: Some(&chosen),
                notifications: &muted,
                reset: &[],
                now: 3_000,
            },
        )
        .await
        .expect("first preferences"),
        UpdateOutcome::Applied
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
    assert!(name.is_some_and(|n| n.starts_with("pre-migration-0012-to-0089-")));
    let saved = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::from_str(&url_of(&backups[0])).expect("backup options"))
        .await
        .expect("backup database");
    assert_eq!(
        count(&saved, "SELECT MAX(version) FROM _sqlx_migrations").await,
        12
    );
    assert_eq!(count(&saved, "SELECT COUNT(*) FROM sessions").await, 2);
    assert_eq!(
        count(
            &saved,
            "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('user_notification_settings', 'user_ui_preferences')"
        )
        .await,
        0
    );
    saved.close().await;
    db.pool.close().await;

    let reopened = Db::connect(&url_of(&database))
        .await
        .expect("reopened database");
    let kept = preferences::settings(&reopened.pool, BOB)
        .await
        .expect("kept preferences");
    assert_eq!(kept.ui.theme, Theme::Light);
    assert_eq!(kept.ui.font_scale, 125);
    assert_eq!(kept.ui.updated_at, Some(3_000));
    assert_eq!(kept.notifications, muted);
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
async fn settings_are_upserted_reset_filtered_bounded_exported_and_erased() {
    let pool = seeded().await;
    assert_eq!(
        preferences::settings(&pool, BOB).await.expect("defaults"),
        UserSettings::default()
    );
    let chosen = UiPreferences {
        theme: Theme::Light,
        font_scale: 110,
        ptt_enabled: true,
        ptt_key: "KeyV".into(),
        ptt_release_ms: 300,
        vad_threshold: 0.05,
        accent_color: Some(0x7C3AED),
        dm_privacy: rcord_proto::preferences::DmPrivacy::FriendsOnly,
        friend_request_privacy: rcord_proto::preferences::FriendRequestPrivacy::GuildMembers,
        dnd_allow_close_friends: false,
        receive_system_announcements: false,
        onboarding_completed: true,
        data_saver_mode: true,
        guild_folders: Vec::new(),
        user_volumes: std::collections::BTreeMap::new(),
        avatar_motion: None,
        app_icon: Some(rcord_proto::identity::AppIcon::Ember),
        typing_indicator: Some(rcord_proto::identity::TypingIndicator::Wave),
        updated_at: None,
        friend_online_alerts: true,
        missed_digest: true,
        streamer_mode: None,
        message_requests_offer: false,
    };
    let first = [
        setting(
            NotificationScope::Channel,
            Some(GENERAL.as_u64()),
            NotificationLevel::All,
            None,
            false,
        ),
        setting(
            NotificationScope::Global,
            None,
            NotificationLevel::Mentions,
            None,
            true,
        ),
        setting(
            NotificationScope::Guild,
            Some(GUILD.as_u64()),
            NotificationLevel::Nothing,
            Some(5_000),
            false,
        ),
    ];
    assert_eq!(
        preferences::update(
            &pool,
            BOB,
            SettingsUpdate {
                ui: Some(&chosen),
                notifications: &first,
                reset: &[],
                now: 1_000,
            },
        )
        .await
        .expect("first update"),
        UpdateOutcome::Applied
    );
    let stored = preferences::settings(&pool, BOB).await.expect("stored");
    assert_eq!(
        stored.ui,
        UiPreferences {
            updated_at: Some(1_000),
            ..chosen.clone()
        }
    );
    let scopes: Vec<NotificationScope> = stored
        .notifications
        .iter()
        .map(|entry| entry.scope)
        .collect();
    assert_eq!(
        scopes,
        [
            NotificationScope::Global,
            NotificationScope::Guild,
            NotificationScope::Channel
        ]
    );
    assert_eq!(stored.notifications[0].scope_id, None);
    assert!(stored.notifications[0].suppress_everyone);
    assert_eq!(stored.notifications[1].muted_until, Some(5_000));
    assert_eq!(
        preferences::settings(&pool, ALICE).await.expect("alice"),
        UserSettings::default()
    );

    let replaced = [setting(
        NotificationScope::Guild,
        Some(GUILD.as_u64()),
        NotificationLevel::All,
        None,
        true,
    )];
    let reset = [NotificationTarget {
        scope: NotificationScope::Channel,
        scope_id: Some(GENERAL),
    }];
    preferences::update(
        &pool,
        BOB,
        SettingsUpdate {
            ui: None,
            notifications: &replaced,
            reset: &reset,
            now: 2_000,
        },
    )
    .await
    .expect("second update");
    let stored = preferences::settings(&pool, BOB).await.expect("stored");
    assert_eq!(stored.ui.updated_at, Some(1_000));
    assert_eq!(stored.notifications.len(), 2);
    assert_eq!(stored.notifications[1], replaced[0]);

    let foreign = [
        setting(
            NotificationScope::Guild,
            Some(999),
            NotificationLevel::Nothing,
            None,
            false,
        ),
        setting(
            NotificationScope::Channel,
            Some(ANNOUNCES.as_u64()),
            NotificationLevel::Nothing,
            None,
            false,
        ),
    ];
    preferences::update(
        &pool,
        BOB,
        SettingsUpdate {
            ui: None,
            notifications: &foreign,
            reset: &[],
            now: 2_500,
        },
    )
    .await
    .expect("foreign scopes");
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM user_notification_settings WHERE user_id = 2"
        )
        .await,
        4
    );
    assert_eq!(
        preferences::notifications(&pool, BOB)
            .await
            .expect("visible")
            .len(),
        3
    );
    channels::delete(&pool, ANNOUNCES)
        .await
        .expect("channel removed");
    assert_eq!(
        preferences::notifications(&pool, BOB)
            .await
            .expect("after channel deletion")
            .len(),
        2
    );
    guilds::remove_member(&pool, GUILD, BOB)
        .await
        .expect("bob leaves");
    let after_leaving = preferences::notifications(&pool, BOB)
        .await
        .expect("after leaving");
    assert_eq!(after_leaving.len(), 1);
    assert_eq!(after_leaving[0].scope, NotificationScope::Global);
    guilds::add_member(&pool, GUILD, BOB)
        .await
        .expect("bob returns");
    assert_eq!(
        preferences::notifications(&pool, BOB)
            .await
            .expect("after returning")
            .len(),
        2
    );

    let flood: Vec<NotificationSetting> = (0..MAX_NOTIFICATION_SETTINGS as u64)
        .map(|offset| {
            setting(
                NotificationScope::Channel,
                Some(10_000 + offset),
                NotificationLevel::Nothing,
                None,
                false,
            )
        })
        .collect();
    let dark = UiPreferences::default();
    assert_eq!(
        preferences::update(
            &pool,
            BOB,
            SettingsUpdate {
                ui: Some(&dark),
                notifications: &flood,
                reset: &[],
                now: 3_000,
            },
        )
        .await
        .expect("flood"),
        UpdateOutcome::TooManySettings
    );
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM user_notification_settings WHERE user_id = 2"
        )
        .await,
        4
    );
    let unchanged = preferences::ui(&pool, BOB).await.expect("unchanged");
    assert_eq!(unchanged.theme, Theme::Light);
    assert_eq!(unchanged.updated_at, Some(1_000));

    let exported = export::collect(&pool, BOB, SessionId::from_u64(1), 4_000)
        .await
        .expect("export")
        .expect("bob exists");
    assert_eq!(exported.settings.ui.theme, Theme::Light);
    assert_eq!(exported.settings.notifications.len(), 2);

    let deleted = instance::delete_account(&pool, BOB, "deleted:2", "Utilisateur supprimé", 5_000)
        .await
        .expect("deletion");
    assert!(matches!(deleted, AccountDeletion::Deleted(_)));
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM user_notification_settings WHERE user_id = 2"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM user_ui_preferences WHERE user_id = 2"
        )
        .await,
        0
    );
    assert_eq!(
        preferences::settings(&pool, BOB).await.expect("erased"),
        UserSettings::default()
    );
}

#[tokio::test]
async fn the_schema_refuses_inconsistent_preference_rows() {
    let pool = seeded().await;
    for statement in [
        "INSERT INTO user_notification_settings (user_id, scope_type, scope_id, level) VALUES (2, 'global', 5, 'all')",
        "INSERT INTO user_notification_settings (user_id, scope_type, scope_id, level) VALUES (2, 'guild', 0, 'all')",
        "INSERT INTO user_notification_settings (user_id, scope_type, scope_id, level) VALUES (2, 'server', 100, 'all')",
        "INSERT INTO user_notification_settings (user_id, scope_type, scope_id, level) VALUES (2, 'guild', 100, 'loud')",
        "INSERT INTO user_ui_preferences (user_id, theme, updated_at) VALUES (2, 'sepia', 1)",
        "INSERT INTO user_ui_preferences (user_id, font_scale, updated_at) VALUES (2, 105, 1)",
        "INSERT INTO user_ui_preferences (user_id, ptt_release_ms, updated_at) VALUES (2, 501, 1)",
        "INSERT INTO user_ui_preferences (user_id, vad_threshold, updated_at) VALUES (2, 1.5, 1)",
        "INSERT INTO user_ui_preferences (user_id, updated_at) VALUES (77, 1)",
    ] {
        assert!(
            sqlx::query(statement).execute(&pool).await.is_err(),
            "{statement}"
        );
    }
    sqlx::query(
        "INSERT INTO user_notification_settings (user_id, scope_type, level) VALUES (2, 'global', 'all')",
    )
    .execute(&pool)
    .await
    .expect("global row");
    assert!(sqlx::query(
        "INSERT INTO user_notification_settings (user_id, scope_type, level) VALUES (2, 'global', 'nothing')",
    )
    .execute(&pool)
    .await
    .is_err());
}
