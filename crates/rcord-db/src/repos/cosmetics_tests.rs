use super::attachments::{self, StoredAttachment};
use super::emojis::{self, InsertOutcome};
use super::guilds::{self, GuildMedia};
use super::instance::{self, AccountDeletion, DeletedAccount};
use super::profiles::{self, ProfileChanges};
use super::{preferences, users};
use crate::Db;
use rcord_proto::emoji::CustomEmoji;
use rcord_proto::ids::{AttachmentId, GuildId, Snowflake, UserId};
use rcord_proto::preferences::{Theme, UiPreferences};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const HQ: GuildId = GuildId::from_u64(100);
const ANNEX: GuildId = GuildId::from_u64(200);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash, avatar_path) VALUES (1, 'alice', 'hash-a', '/api/v1/avatars/1_aa');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (200, 'Annexe', 3);
     INSERT INTO guild_members (guild_id, user_id, nick) VALUES (100, 1, 'Cheffe');
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (200, 3);
     INSERT INTO guild_members (guild_id, user_id) VALUES (200, 2);
     INSERT INTO user_ui_preferences (user_id, theme, font_scale, ptt_enabled, updated_at) VALUES (2, 'light', 110, 1, 77);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-cosmetics-{name}-{}-{stamp}",
        std::process::id()
    ));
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

async fn migrated_from_0015(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 15)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0015");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0015 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0016 on a 0015 database")
}

fn emoji(id: u64, guild_id: GuildId, name: &str, animated: bool) -> CustomEmoji {
    CustomEmoji {
        id: Snowflake::from_u64(id),
        guild_id,
        name: name.into(),
        creator_id: ALICE,
        animated,
        created_at: 1_700_000_000,
    }
}

#[tokio::test]
async fn migration_0016_keeps_nicknames_preferences_and_seeds_the_server_cap() {
    let directory = scratch("migration");
    let db = migrated_from_0015(&directory).await;
    let pool = &db.pool;
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        80
    );
    assert_eq!(crate::pool::latest_migration(), 80);
    let cheffe = profiles::get(pool, HQ, ALICE)
        .await
        .expect("profile")
        .expect("member");
    assert_eq!(cheffe.nick.as_deref(), Some("Cheffe"));
    assert_eq!(cheffe.bio, None);
    let ui = preferences::ui(pool, BOB).await.expect("ui");
    assert_eq!(ui.theme, Theme::Light);
    assert_eq!(ui.font_scale, 110);
    assert!(ui.ptt_enabled);
    assert_eq!(ui.accent_color, None);
    assert_eq!(ui.updated_at, Some(77));
    assert_eq!(
        instance::settings(pool)
            .await
            .expect("settings")
            .max_guilds_per_user,
        Some(200)
    );
    for refused in [
        "INSERT INTO user_ui_preferences (user_id, theme, updated_at) VALUES (3, 'sepia', 1)",
        "INSERT INTO user_ui_preferences (user_id, accent_color, updated_at) VALUES (3, 16777216, 1)",
        "UPDATE guild_members SET accent_color = -1 WHERE user_id = 2",
        "INSERT INTO custom_emojis (id, guild_id, name, creator_id, stored_name) VALUES (1, 100, 'x', 1, '1_png')",
        "INSERT INTO custom_emojis (id, guild_id, name, creator_id, stored_name) VALUES (2, 999, 'orphan', 1, '2_png')",
        "INSERT INTO attachments (id, uploader_id, filename, stored_name, size_bytes, duration_ms) VALUES (3, 1, 'a.webm', '3', 1, 0)",
    ] {
        assert!(sqlx::query(refused).execute(pool).await.is_err(), "{refused}");
    }
    sqlx::query(
        "INSERT INTO user_ui_preferences (user_id, theme, accent_color, updated_at) VALUES (3, 'emerald_forest', 65280, 5)
         ON CONFLICT (user_id) DO UPDATE SET theme = excluded.theme, accent_color = excluded.accent_color,
             updated_at = excluded.updated_at",
    )
    .execute(pool)
    .await
    .expect("crafted theme");
    let carol = preferences::ui(pool, CAROL).await.expect("carol ui");
    assert_eq!(carol.theme, Theme::EmeraldForest);
    assert_eq!(carol.accent_color, Some(0x00FF00));
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn an_explicit_server_cap_survives_the_migration() {
    let directory = scratch("cap");
    let database = directory.join("rcord.db");
    let legacy_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::from_str(&url_of(&database)).expect("options"))
        .await
        .expect("file database");
    let legacy = Migrator {
        migrations: Cow::Owned(
            LEGACY
                .iter()
                .filter(|migration| migration.version <= 15)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0015");
    sqlx::query("INSERT INTO instance_settings (key, value) VALUES ('max_guilds_per_user', '12')")
        .execute(&legacy_pool)
        .await
        .expect("explicit cap");
    legacy_pool.close().await;
    let db = Db::connect(&url_of(&database)).await.expect("migrated");
    assert_eq!(
        instance::settings(&db.pool)
            .await
            .expect("settings")
            .max_guilds_per_user,
        Some(12)
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn custom_emojis_are_capped_named_once_and_usable_across_servers() {
    let directory = scratch("emojis");
    let db = migrated_from_0015(&directory).await;
    let pool = &db.pool;
    assert_eq!(
        emojis::insert(pool, &emoji(10, HQ, "wave", false), 2)
            .await
            .expect("insert"),
        InsertOutcome::Created
    );
    assert_eq!(
        emojis::insert(pool, &emoji(11, HQ, "wave", true), 2)
            .await
            .expect("duplicate"),
        InsertOutcome::NameTaken
    );
    assert_eq!(
        emojis::insert(pool, &emoji(12, HQ, "dance", true), 2)
            .await
            .expect("second"),
        InsertOutcome::Created
    );
    assert_eq!(
        emojis::insert(pool, &emoji(13, HQ, "third", false), 2)
            .await
            .expect("full"),
        InsertOutcome::GuildFull
    );
    assert_eq!(
        emojis::insert(pool, &emoji(20, ANNEX, "wave", false), 2)
            .await
            .expect("same name elsewhere"),
        InsertOutcome::Created
    );
    let hq = emojis::list_for_guild(pool, HQ).await.expect("hq");
    assert_eq!(
        hq.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["wave", "dance"]
    );
    assert!(hq[1].animated);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM custom_emojis WHERE stored_name = '12_gif'"
        )
        .await,
        1
    );
    let bob_sees = emojis::list_for_user(pool, BOB).await.expect("bob");
    assert_eq!(bob_sees.len(), 3);
    let alice_sees = emojis::list_for_user(pool, ALICE).await.expect("alice");
    assert_eq!(alice_sees.len(), 2);
    let wanted = [
        Snowflake::from_u64(10),
        Snowflake::from_u64(20),
        Snowflake::from_u64(99),
    ];
    let mut for_alice: Vec<u64> = emojis::usable(pool, ALICE, &wanted)
        .await
        .expect("usable")
        .iter()
        .map(|e| e.id.as_u64())
        .collect();
    for_alice.sort_unstable();
    assert_eq!(for_alice, [10]);
    let mut for_bob: Vec<u64> = emojis::usable(pool, BOB, &wanted)
        .await
        .expect("usable")
        .iter()
        .map(|e| e.id.as_u64())
        .collect();
    for_bob.sort_unstable();
    assert_eq!(for_bob, [10, 20]);
    assert!(emojis::usable(pool, BOB, &[])
        .await
        .expect("none")
        .is_empty());
    let kept = emojis::kept_files(pool).await.expect("kept");
    for name in ["10_png", "12_gif", "12_png", "20_png"] {
        assert!(kept.contains(name), "{name}");
    }
    assert_eq!(kept.len(), 4);
    assert_eq!(
        emojis::delete(pool, ANNEX, Snowflake::from_u64(10))
            .await
            .expect("foreign guild"),
        None
    );
    let removed = emojis::delete(pool, HQ, Snowflake::from_u64(12))
        .await
        .expect("delete")
        .expect("found");
    assert_eq!(
        emojis::files_of(removed.id, removed.animated),
        ["12_gif", "12_png"]
    );
    assert_eq!(
        emojis::get(pool, Snowflake::from_u64(10))
            .await
            .expect("get")
            .map(|e| e.name),
        Some("wave".into())
    );
    assert_eq!(
        emojis::guild_files(pool, HQ).await.expect("files"),
        ["10_png"]
    );
    guilds::delete(pool, ANNEX).await.expect("delete guild");
    assert_eq!(count(pool, "SELECT COUNT(*) FROM custom_emojis").await, 1);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn member_profiles_and_profile_media_are_tracked_for_the_purge() {
    let directory = scratch("profiles");
    let db = migrated_from_0015(&directory).await;
    let pool = &db.pool;
    let changed = profiles::update(
        pool,
        HQ,
        BOB,
        ProfileChanges {
            nick: Some(Some("Robert")),
            bio: Some(Some("Pilote\nde chasse")),
            accent_color: Some(Some(0x3366FF)),
            ..ProfileChanges::default()
        },
    )
    .await
    .expect("update")
    .expect("member");
    assert_eq!(changed.nick.as_deref(), Some("Robert"));
    assert_eq!(changed.bio.as_deref(), Some("Pilote\nde chasse"));
    assert_eq!(changed.accent_color, Some(0x3366FF));
    let cleared = profiles::update(
        pool,
        HQ,
        BOB,
        ProfileChanges {
            bio: Some(None),
            ..ProfileChanges::default()
        },
    )
    .await
    .expect("clear")
    .expect("member");
    assert_eq!(cleared.bio, None);
    assert_eq!(cleared.nick.as_deref(), Some("Robert"));
    assert_eq!(
        profiles::update(pool, ANNEX, ALICE, ProfileChanges::default())
            .await
            .expect("stranger"),
        None
    );
    let (previous, avatar) =
        profiles::replace_avatar(pool, HQ, BOB, Some("/api/v1/avatars/a_2_bb"))
            .await
            .expect("avatar")
            .expect("member");
    assert_eq!(previous, None);
    assert_eq!(avatar.avatar_url.as_deref(), Some("/api/v1/avatars/a_2_bb"));
    let listed = profiles::list(pool, HQ).await.expect("list");
    assert_eq!(
        listed
            .iter()
            .map(|p| p.user_id.as_u64())
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(profiles::list(pool, ANNEX).await.expect("annex").is_empty());
    let (before, guild) = guilds::replace_media(
        pool,
        HQ,
        GuildMedia::Banner,
        Some("/api/v1/avatars/100_cc_jpg"),
    )
    .await
    .expect("banner")
    .expect("guild");
    assert_eq!(before, None);
    assert_eq!(
        guild.banner_url.as_deref(),
        Some("/api/v1/avatars/100_cc_jpg")
    );
    guilds::replace_media(pool, HQ, GuildMedia::Icon, Some("/api/v1/avatars/100_dd"))
        .await
        .expect("icon")
        .expect("guild");
    let reread = guilds::get(pool, HQ).await.expect("get").expect("guild");
    assert_eq!(reread.icon_url.as_deref(), Some("/api/v1/avatars/100_dd"));
    assert_eq!(
        reread.banner_url.as_deref(),
        Some("/api/v1/avatars/100_cc_jpg")
    );
    assert_eq!(
        guilds::replace_media(pool, GuildId::from_u64(999), GuildMedia::Icon, None)
            .await
            .expect("unknown"),
        None
    );
    sqlx::query("UPDATE users SET banner_path = '/api/v1/avatars/a_3_ee' WHERE id = 3")
        .execute(pool)
        .await
        .expect("banner");
    assert_eq!(
        users::banner_path(pool, CAROL)
            .await
            .expect("banner path")
            .as_deref(),
        Some("/api/v1/avatars/a_3_ee")
    );
    let kept = instance::avatar_paths(pool).await.expect("kept");
    for path in [
        "/api/v1/avatars/1_aa",
        "/api/v1/avatars/a_2_bb",
        "/api/v1/avatars/100_cc_jpg",
        "/api/v1/avatars/100_dd",
        "/api/v1/avatars/a_3_ee",
    ] {
        assert!(kept.contains(path), "{path}");
    }
    let deleted = instance::delete_account(pool, BOB, "deleted:2", "Utilisateur supprimé", 9)
        .await
        .expect("deletion");
    let AccountDeletion::Deleted(deleted) = deleted else {
        panic!("deletion expected");
    };
    let DeletedAccount { media_paths, .. } = *deleted;
    assert_eq!(media_paths, ["/api/v1/avatars/a_2_bb"]);
    assert!(!instance::avatar_paths(pool)
        .await
        .expect("kept after deletion")
        .contains("/api/v1/avatars/a_2_bb"));
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn voice_message_metadata_and_accent_colours_round_trip() {
    let directory = scratch("voice");
    let db = migrated_from_0015(&directory).await;
    let pool = &db.pool;
    let note = StoredAttachment {
        id: AttachmentId::from_u64(800),
        message_id: None,
        dm_message_id: None,
        uploader_id: Some(ALICE),
        filename: "message-vocal.webm".into(),
        stored_name: "800".into(),
        content_type: Some("audio/webm".into()),
        size_bytes: 4_096,
        width: None,
        height: None,
        thumb_path: None,
        duration_ms: Some(3_250),
        waveform: Some("AAECAwQ=".into()),
        spoiler: false,
        sensitive: false,
        encrypted: false,
        animated: false,
        description: None,
    };
    attachments::insert_pending(pool, &note)
        .await
        .expect("insert");
    let reread = attachments::get(pool, note.id)
        .await
        .expect("get")
        .expect("stored");
    assert_eq!(reread, note);
    let settings = preferences::SettingsUpdate {
        ui: Some(&UiPreferences {
            theme: Theme::CrimsonEclipse,
            accent_color: Some(0xE11D48),
            ..UiPreferences::default()
        }),
        notifications: &[],
        reset: &[],
        now: 42,
    };
    preferences::update(pool, ALICE, settings)
        .await
        .expect("save");
    let ui = preferences::ui(pool, ALICE).await.expect("ui");
    assert_eq!(ui.theme, Theme::CrimsonEclipse);
    assert_eq!(ui.accent_color, Some(0xE11D48));
    db.pool.close().await;
    remove_scratch(&directory).await;
}
