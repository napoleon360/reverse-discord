use super::attachments::{self, StoredAttachment};
use super::automod::{self as rules, Lockdown};
use super::dms::{self, NewDmMessage};
use super::gif_library::{self, LibraryGif};
use super::onboarding::{self, StoredAnswers, StoredOnboarding};
use super::{guilds, moderation};
use crate::Db;
use rcord_proto::automod::AutomodTrigger;
use rcord_proto::e2ee::EncryptedPayload;
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::onboarding::{OnboardingOption, OnboardingPrompt};
use rcord_proto::social::DmMessage;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const ROBOT: UserId = UserId::from_u64(4);
const GUILD: GuildId = GuildId::from_u64(100);
const DM: ChannelId = ChannelId::from_u64(300);
const NOW: i64 = 1_900_000_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const LEGACY_ROWS: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Maison', 1);
     INSERT INTO automod_rules (id, guild_id, name, enabled, trigger_type, trigger_metadata_json, actions_json, creator_id, created_at, updated_at)
         VALUES (7, 100, 'Liens', 1, 'link', '{\"allow_list\":[\"example.org\"]}', '[{\"type\":\"block_message\"}]', 1, 10, 20);
     INSERT INTO attachments (id, uploader_id, filename, stored_name, content_type, size_bytes)
         VALUES (40, 1, 'photo.png', '40', 'image/png', 12);";

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (4, 'robot', 'hash-r', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Maison', 1);
     INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (100, 1, datetime(1899999000, 'unixepoch'));
     INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (100, 2, datetime(1899999000, 'unixepoch'));
     INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (100, 3, datetime(1899999950, 'unixepoch'));
     INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (100, 4, datetime(1899999950, 'unixepoch'));";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j48-{name}-{}-{stamp}", std::process::id()));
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

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(pool)
        .await
        .expect(sql)
}

#[tokio::test]
async fn migration_0046_keeps_rules_and_files_and_widens_the_automod_triggers() {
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
                .filter(|migration| migration.version <= 45)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0045");
    sqlx::raw_sql(LEGACY_ROWS)
        .execute(&legacy_pool)
        .await
        .expect("rows at 0045");
    assert!(sqlx::query(
        "INSERT INTO automod_rules (id, guild_id, name, trigger_type, created_at, updated_at) VALUES (8, 100, 'x', 'spam', 1, 1)"
    )
    .execute(&legacy_pool)
    .await
    .is_err());
    legacy_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0046 on a 0045 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 84);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        84
    );
    let kept = rules::list(pool, GUILD).await.expect("rules");
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].name, "Liens");
    assert_eq!(kept[0].trigger_type, AutomodTrigger::Link);
    assert_eq!(
        kept[0].trigger_metadata.allow_list,
        vec!["example.org".to_string()]
    );
    assert_eq!((kept[0].created_at, kept[0].updated_at), (10, 20));
    let photo = attachments::get(pool, AttachmentId::from_u64(40))
        .await
        .expect("get")
        .expect("kept attachment");
    assert!(!photo.encrypted && !photo.animated);
    for accepted in [
        "INSERT INTO automod_rules (id, guild_id, name, trigger_type, created_at, updated_at) VALUES (8, 100, 'Rafales', 'spam', 1, 1)",
        "INSERT INTO automod_rules (id, guild_id, name, trigger_type, created_at, updated_at) VALUES (9, 100, 'Raid', 'raid', 1, 1)",
    ] {
        sqlx::query(accepted).execute(pool).await.expect(accepted);
    }
    for refused in [
        "INSERT INTO automod_rules (id, guild_id, name, trigger_type, created_at, updated_at) VALUES (10, 100, 'x', 'flood', 1, 1)",
        "UPDATE attachments SET encrypted = 2 WHERE id = 40",
        "INSERT INTO guild_raid_states (guild_id, started_at, since, until) VALUES (100, 10, 20, 30)",
        "INSERT INTO guild_onboarding (guild_id, prompts_json, updated_at) VALUES (100, 'pas du json', 1)",
        "INSERT INTO instance_gifs (id, title, title_key, stored_name, content_type, width, height, size_bytes, created_at) VALUES (1, 'x', 'x', 'gl_1.png', 'image/png', 1, 1, 1, 1)",
    ] {
        assert!(sqlx::query(refused).execute(pool).await.is_err(), "{refused}");
    }
    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups
            .iter()
            .any(|name| name.starts_with("pre-migration-0045-to-0084-")),
        "{backups:?}"
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn a_lockdown_pauses_invites_and_holds_only_human_newcomers_until_it_ends() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(rules::lockdown(pool, GUILD).await.expect("none").is_none());
    let lockdown = Lockdown {
        rule_id: Some(Snowflake::from_u64(9)),
        started_at: NOW,
        since: NOW - 60,
        until: NOW + 600,
        joins: 5,
        pause_invites: true,
        hold_newcomers: true,
    };
    assert!(rules::start_lockdown(pool, GUILD, &lockdown, NOW)
        .await
        .expect("start"));
    assert!(
        !rules::start_lockdown(pool, GUILD, &lockdown, NOW + 5)
            .await
            .expect("again"),
        "an active lockdown is never replaced"
    );
    rules::count_lockdown_join(pool, GUILD, NOW + 10)
        .await
        .expect("join");
    let stored = rules::lockdown(pool, GUILD)
        .await
        .expect("read")
        .expect("stored");
    assert_eq!(stored.joins, 6);
    let view = stored.view(GUILD, NOW + 10);
    assert!(view.active && view.pause_invites && view.hold_newcomers);
    assert!(!stored.view(GUILD, NOW + 600).active);
    assert!(rules::invites_paused(pool, GUILD, NOW + 10)
        .await
        .expect("paused"));
    let held = |user| async move {
        moderation::participation(pool, GUILD, user)
            .await
            .expect("participation")
            .held_until
    };
    assert_eq!(held(CAROL).await, Some(NOW + 600), "a newcomer waits");
    assert_eq!(held(BOB).await, None, "an older member is free");
    assert_eq!(held(ALICE).await, None, "the owner is never held");
    assert_eq!(held(ROBOT).await, None, "a bot install is not a raid");
    assert!(rules::lift_lockdown(pool, GUILD, NOW + 20)
        .await
        .expect("lift"));
    assert!(!rules::lift_lockdown(pool, GUILD, NOW + 21)
        .await
        .expect("lifted"));
    assert!(!rules::invites_paused(pool, GUILD, NOW + 21)
        .await
        .expect("open"));
    assert_eq!(
        held(CAROL).await,
        Some(NOW + 20),
        "the hold ends with the lockdown: callers compare it to now"
    );
    assert!(rules::start_lockdown(pool, GUILD, &lockdown, NOW + 30)
        .await
        .expect("restart"));
    assert_eq!(
        rules::prune_lockdowns(pool, NOW + 700)
            .await
            .expect("young"),
        0
    );
    assert_eq!(
        rules::prune_lockdowns(pool, NOW + 600 + 86_401)
            .await
            .expect("old"),
        1
    );
}

fn prompt() -> OnboardingPrompt {
    OnboardingPrompt {
        id: "jeux".into(),
        title: "Vos jeux".into(),
        options: vec![OnboardingOption {
            id: "fps".into(),
            label: "FPS".into(),
            role_ids: vec![Snowflake::from_u64(50)],
            ..OnboardingOption::default()
        }],
        ..OnboardingPrompt::default()
    }
}

#[tokio::test]
async fn onboarding_answers_belong_to_members_and_leave_with_them() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(onboarding::get(pool, GUILD).await.expect("none").is_none());
    let stored = StoredOnboarding {
        enabled: true,
        prompts: vec![prompt()],
        default_channel_ids: vec![Snowflake::from_u64(70)],
        editor_id: Some(ALICE),
        updated_at: NOW,
    };
    assert!(onboarding::save(pool, GUILD, &stored, None)
        .await
        .expect("save"));
    let late = StoredOnboarding {
        updated_at: NOW + 1,
        ..StoredOnboarding::default()
    };
    for stale in [None, Some(NOW - 1)] {
        assert!(!onboarding::save(pool, GUILD, &late, stale)
            .await
            .expect("settings that moved are left alone"));
    }
    assert_eq!(
        onboarding::get(pool, GUILD).await.expect("get"),
        Some(stored.clone())
    );
    let answers = StoredAnswers {
        option_ids: vec!["fps".into()],
        granted_role_ids: vec![Snowflake::from_u64(50)],
        completed_at: NOW,
    };
    assert!(onboarding::save_answers(pool, GUILD, CAROL, &answers)
        .await
        .expect("member"));
    assert!(
        !onboarding::save_answers(pool, GUILD, UserId::from_u64(99), &answers)
            .await
            .expect("stranger"),
        "a stranger cannot answer"
    );
    assert_eq!(
        onboarding::answers(pool, GUILD, CAROL)
            .await
            .expect("answers"),
        Some(answers)
    );
    assert_eq!(
        onboarding::exported(pool, CAROL)
            .await
            .expect("export")
            .len(),
        1
    );
    sqlx::query("DELETE FROM guild_members WHERE guild_id = 100 AND user_id = 3")
        .execute(pool)
        .await
        .expect("leave");
    assert!(onboarding::answers(pool, GUILD, CAROL)
        .await
        .expect("gone")
        .is_none());
    sqlx::query("INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (50, 100, 'FPS', 0, 1)")
        .execute(pool)
        .await
        .expect("role");
    sqlx::query("INSERT INTO channels (id, guild_id, name, kind, position) VALUES (70, 100, 'fps', 'text', 0)")
        .execute(pool)
        .await
        .expect("channel");
    sqlx::query("INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits) VALUES (70, 50, 'role', 4, 0)")
        .execute(pool)
        .await
        .expect("overwrite");
    assert_eq!(
        onboarding::role_channel_grants(pool, GUILD, Snowflake::from_u64(50))
            .await
            .expect("grants")
            .bits(),
        4
    );
}

fn library_gif(id: u64, uploader: UserId, title: &str, tags: &[&str]) -> LibraryGif {
    LibraryGif {
        id: Snowflake::from_u64(id),
        uploader_id: Some(uploader),
        title: title.into(),
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
        stored_name: format!("gl_{id}_gif"),
        content_type: "image/gif".into(),
        width: 320,
        height: 240,
        size_bytes: 1_000,
        uses: 0,
        created_at: NOW,
    }
}

#[tokio::test]
async fn the_gif_library_is_searchable_by_title_and_tag_and_capped_per_account() {
    let db = seeded().await;
    let pool = &db.pool;
    for (id, title, tags) in [
        (1, "Chat qui danse", &["chat", "danse"][..]),
        (2, "Bravo", &["bravo"][..]),
        (3, "Chien content", &["chien", "danse"][..]),
    ] {
        assert!(gif_library::insert(
            pool,
            &library_gif(id, BOB, title, tags),
            &title.to_lowercase(),
            3
        )
        .await
        .expect("insert"));
    }
    assert!(
        !gif_library::insert(pool, &library_gif(4, BOB, "Encore", &[]), "encore", 3)
            .await
            .expect("cap"),
        "the fourth import of a capped account is refused"
    );
    assert!(gif_library::count_use(pool, Snowflake::from_u64(2))
        .await
        .expect("use"));
    let all = gif_library::search(pool, "", None, 10).await.expect("all");
    assert_eq!(
        all[0].id,
        Snowflake::from_u64(2),
        "the most used comes first"
    );
    assert_eq!(all.len(), 3);
    let chat = gif_library::search(pool, "chat", None, 10)
        .await
        .expect("title");
    assert_eq!(chat.len(), 1);
    let dance = gif_library::search(pool, "", Some("danse"), 10)
        .await
        .expect("tag");
    assert_eq!(dance.len(), 2);
    let by_tag_text = gif_library::search(pool, "chien", None, 10)
        .await
        .expect("tag text");
    assert_eq!(by_tag_text.len(), 1);
    let escaped = gif_library::search(pool, "%", None, 10)
        .await
        .expect("escaped");
    assert!(escaped.is_empty());
    let tags = gif_library::tags(pool).await.expect("tags");
    assert_eq!((tags[0].tag.as_str(), tags[0].count), ("danse", 2));
    assert_eq!(
        gif_library::uploader_bytes(pool, BOB).await.expect("bytes"),
        3_000
    );
    assert_eq!(gif_library::kept_files(pool).await.expect("kept").len(), 3);
    assert_eq!(
        gif_library::delete(pool, Snowflake::from_u64(1))
            .await
            .expect("delete")
            .as_deref(),
        Some("gl_1_gif")
    );
    assert_eq!(
        gif_library::uploaded_by(pool, BOB)
            .await
            .expect("mine")
            .len(),
        2
    );
}

fn pending(id: u64, encrypted: bool) -> StoredAttachment {
    StoredAttachment {
        id: AttachmentId::from_u64(id),
        message_id: None,
        dm_message_id: None,
        uploader_id: Some(ALICE),
        filename: "encrypted.bin".into(),
        stored_name: id.to_string(),
        content_type: Some("application/octet-stream".into()),
        size_bytes: 64,
        width: None,
        height: None,
        thumb_path: None,
        duration_ms: None,
        waveform: None,
        spoiler: false,
        sensitive: false,
        encrypted,
        animated: false,
        description: None,
    }
}

#[tokio::test]
async fn sealed_files_only_join_sealed_messages_and_plain_files_only_plain_ones() {
    let db = seeded().await;
    let pool = &db.pool;
    let dm_id = dms::open_direct(pool, DM, ALICE, BOB)
        .await
        .expect("conversation");
    attachments::insert_pending(pool, &pending(500, true))
        .await
        .expect("sealed");
    attachments::insert_pending(pool, &pending(501, false))
        .await
        .expect("plain");
    let sealed = EncryptedPayload {
        ciphertext: "A".repeat(40),
        nonce: "AAAAAAAAAAAAAAAA".into(),
        sender_key_id: "0123456789abcdef".into(),
        ..EncryptedPayload::default()
    };
    let secret = |id: u64| DmMessage {
        encrypted: Some(Box::new(sealed.clone())),
        ..DmMessage::plain(MessageId::from_u64(id), dm_id, ALICE, "")
    };
    let plain = |id: u64| DmMessage::plain(MessageId::from_u64(id), dm_id, ALICE, "salut");
    let attempts = [
        (secret(600), 501, false),
        (plain(601), 500, false),
        (secret(602), 500, true),
        (plain(603), 501, true),
    ];
    for (message, file, expected) in attempts {
        let linked = dms::create_message(
            pool,
            &NewDmMessage {
                message: &message,
                attachment_ids: &[AttachmentId::from_u64(file)],
            },
        )
        .await
        .expect("create");
        assert_eq!(linked, expected, "message {} with file {file}", message.id);
    }
    assert!(
        attachments::set_pending_veil(pool, AttachmentId::from_u64(500), ALICE, Some(true), None)
            .await
            .expect("spoiler")
            .is_none(),
        "a sealed file has no server-side spoiler flag"
    );
    assert!(guilds::is_member(pool, GUILD, CAROL).await.expect("member"));
}
