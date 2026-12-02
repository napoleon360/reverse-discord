use super::echo::{self, VersionSeen};
use super::system::{self, Slot};
use super::{instance, preferences};
use crate::Db;
use rcord_proto::echo::{
    snowflake_floor, HealthReportSettings, LoginAlertState, SystemCard,
    HEALTH_REPORT_DEFAULT_INTERVAL_DAYS,
};
use rcord_proto::ids::{ChannelId, MessageId, SessionId, UserId};
use rcord_proto::preferences::UiPreferences;
use rcord_proto::system::SystemNoticeKind;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const SYSTEM: UserId = UserId::from_u64(50);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (4, 'robot', '!', 1);
     INSERT INTO user_ui_preferences (user_id, theme, updated_at) VALUES (1, 'light', 10);";

const SEED: &str = "INSERT INTO users (id, username, password_hash, is_instance_admin) VALUES (1, 'alice', 'hash-a', 1);
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Arène', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'général', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (201, 100, 'jeux', 'text', 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (202, 100, 'musique', 'text', 2);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j34e-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0033(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 33)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0033");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0033 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0034 on a 0033 database")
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

async fn post(pool: &SqlitePool, id: u64, channel: u64, author: UserId) {
    sqlx::query("INSERT INTO messages (id, channel_id, author_id, content) VALUES (?, ?, ?, 'x')")
        .bind(id as i64)
        .bind(channel as i64)
        .bind(author.as_u64() as i64)
        .execute(pool)
        .await
        .expect("message");
}

#[tokio::test]
async fn migration_0034_spares_existing_accounts_the_tour_and_keeps_their_sync_state() {
    let directory = scratch("migration");
    let db = migrated_from_0033(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 48);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        48
    );
    let alice = preferences::ui(pool, ALICE).await.expect("alice");
    assert!(alice.onboarding_completed);
    assert_eq!(alice.updated_at, Some(10));
    assert_eq!(alice.theme.as_str(), "light");
    let bob = preferences::ui(pool, BOB).await.expect("bob");
    assert!(bob.onboarding_completed);
    assert_eq!(bob.updated_at, None);
    assert_eq!(
        UiPreferences {
            onboarding_completed: true,
            ..UiPreferences::default()
        },
        bob
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_ui_preferences WHERE user_id = 4"
        )
        .await,
        0
    );
    sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c')")
        .execute(pool)
        .await
        .expect("new account");
    assert!(
        !preferences::ui(pool, CAROL)
            .await
            .expect("carol")
            .onboarding_completed
    );
    assert_eq!(
        echo::last_seen_server_version(pool, ALICE)
            .await
            .expect("version"),
        Some("0.0.0".to_string())
    );
    assert_eq!(
        echo::advance_server_version(pool, BOB, "0.1.0")
            .await
            .expect("first upgrade"),
        VersionSeen::Upgraded {
            previous: "0.0.0".into()
        }
    );
    assert_eq!(
        echo::last_seen_server_version(pool, CAROL)
            .await
            .expect("none"),
        None
    );
    assert!(
        sqlx::query("INSERT INTO user_afk (user_id, reason, since) VALUES (1, ?, 1)")
            .bind("x".repeat(121))
            .execute(pool)
            .await
            .is_err()
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn afk_keeps_its_first_moment_and_previous_status_until_cleared() {
    let db = seeded().await;
    let pool = &db.pool;
    let first = echo::set_afk(
        pool,
        &echo::NewAfk {
            user_id: ALICE,
            reason: "déjeuner",
            since: 1_000,
            until: Some(4_600),
            previous_status: Some("dnd"),
            absence_id: 11,
        },
    )
    .await
    .expect("afk");
    assert_eq!(first.since, 1_000);
    assert_eq!(first.until, Some(4_600));
    let again = echo::set_afk(
        pool,
        &echo::NewAfk {
            user_id: ALICE,
            reason: "réunion",
            since: 2_000,
            until: None,
            previous_status: Some("idle"),
            absence_id: 12,
        },
    )
    .await
    .expect("afk again");
    assert_eq!(again.reason, "réunion");
    assert_eq!(again.since, 1_000);
    assert_eq!(again.until, None);
    assert_eq!(again.absence_id, 11);
    assert_eq!(again.previous_status.as_deref(), Some("dnd"));
    assert_eq!(echo::all_afk(pool).await.expect("all").len(), 1);
    assert_eq!(
        echo::afk_of(pool, ALICE)
            .await
            .expect("of")
            .map(|afk| afk.reason),
        Some("réunion".to_string())
    );
    assert_eq!(
        echo::end_absence(pool, ALICE, Some(99), 3_000)
            .await
            .expect("other absence"),
        None
    );
    let cleared = echo::end_absence(pool, ALICE, Some(11), 3_000)
        .await
        .expect("clear");
    assert_eq!(
        cleared.map(|(afk, mentions)| (afk.previous_status, mentions)),
        Some((Some("dnd".into()), 0))
    );
    assert_eq!(
        echo::end_absence(pool, ALICE, None, 3_000)
            .await
            .expect("clear"),
        None
    );
}

#[tokio::test]
async fn stats_count_recent_messages_and_voice_days_and_rank_channels() {
    let db = seeded().await;
    let pool = &db.pool;
    let now = 1_900_000_000;
    let floor = snowflake_floor(now - 7 * 86_400);
    let old = floor.as_u64() - 1;
    let recent = floor.as_u64() + 10;
    post(pool, old, 200, ALICE).await;
    for offset in 0..3 {
        post(pool, recent + offset, 201, ALICE).await;
    }
    for offset in 3..5 {
        post(pool, recent + offset, 200, ALICE).await;
    }
    post(pool, recent + 5, 202, ALICE).await;
    post(pool, recent + 6, 202, BOB).await;
    sqlx::query("UPDATE messages SET deleted = 1 WHERE id = ?")
        .bind((recent + 4) as i64)
        .execute(pool)
        .await
        .expect("delete");
    assert_eq!(
        echo::messages_sent_since(pool, ALICE, floor)
            .await
            .expect("sent"),
        5
    );
    let top = echo::top_channels(pool, ALICE, floor, 3)
        .await
        .expect("top");
    let ranked: Vec<(u64, i64)> = top
        .iter()
        .map(|tally| (tally.channel_id.as_u64(), tally.messages))
        .collect();
    assert_eq!(ranked, [(201, 3), (200, 1), (202, 1)]);
    assert_eq!(top[0].guild_name, "Arène");
    assert_eq!(top[0].channel_name, "jeux");
    sqlx::query("DELETE FROM guild_members WHERE user_id = 1")
        .execute(pool)
        .await
        .expect("leave");
    assert!(echo::top_channels(pool, ALICE, floor, 3)
        .await
        .expect("top")
        .is_empty());

    let today = rcord_proto::echo::stats_day(now);
    echo::add_voice_seconds(
        pool,
        &[
            (ALICE, today, 600),
            (ALICE, today, 60),
            (ALICE, today - 10, 999),
            (BOB, today, 30),
            (UserId::from_u64(9_999), today, 30),
        ],
    )
    .await
    .expect("voice");
    assert_eq!(
        echo::voice_seconds_since(pool, ALICE, today - 6)
            .await
            .expect("voice"),
        660
    );
    assert_eq!(
        echo::purge_voice_stats(pool, today - 6)
            .await
            .expect("purge"),
        1
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_voice_stats").await,
        2
    );
}

#[tokio::test]
async fn login_cards_ride_with_their_notice_and_change_state_once() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::query(
        "INSERT INTO users (id, username, password_hash, is_system) VALUES (50, 'rcord', '!', 1)",
    )
    .execute(pool)
    .await
    .expect("system");
    let card = SystemCard::LoginAlert {
        session_id: SessionId::from_u64(777),
        state: LoginAlertState::Pending,
    };
    let placed = system::deliver_with_card(
        pool,
        SYSTEM,
        &[Slot {
            user_id: BOB,
            new_dm_id: ChannelId::from_u64(900),
            message_id: MessageId::from_u64(901),
        }],
        SystemNoticeKind::Security,
        "Nouvelle connexion",
        Some(&card),
        5,
    )
    .await
    .expect("delivered");
    let message = placed[0].message_id;
    let stored = echo::login_card(pool, message)
        .await
        .expect("card")
        .expect("login card");
    assert_eq!(stored.owner, BOB);
    assert_eq!(stored.dm_id, ChannelId::from_u64(900));
    assert_eq!(stored.session_id, SessionId::from_u64(777));
    assert_eq!(stored.state, LoginAlertState::Pending);
    assert!(echo::set_login_state(
        pool,
        message,
        &[LoginAlertState::Pending],
        LoginAlertState::Acknowledged,
        6
    )
    .await
    .expect("ack"));
    assert!(!echo::set_login_state(
        pool,
        message,
        &[LoginAlertState::Pending],
        LoginAlertState::Acknowledged,
        7
    )
    .await
    .expect("second ack"));
    assert!(echo::set_login_state(
        pool,
        message,
        &[LoginAlertState::Pending, LoginAlertState::Acknowledged],
        LoginAlertState::Revoked,
        8
    )
    .await
    .expect("revoke"));
    let mut listed = super::dms::messages_by_ids(pool, &[message])
        .await
        .expect("listed");
    echo::attach_cards(pool, &mut listed).await.expect("attach");
    assert_eq!(
        listed[0].system_card.as_deref(),
        Some(&SystemCard::LoginAlert {
            session_id: SessionId::from_u64(777),
            state: LoginAlertState::Revoked,
        })
    );
    instance::delete_account(pool, BOB, "deleted-2", "Compte supprimé", 9)
        .await
        .expect("delete");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM system_notice_cards").await,
        0
    );
}

#[tokio::test]
async fn server_versions_are_recorded_once_and_only_upgrades_are_reported() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        echo::advance_server_version(pool, ALICE, "0.1.0")
            .await
            .expect("first"),
        VersionSeen::First
    );
    let created = preferences::ui(pool, ALICE).await.expect("ui");
    assert_eq!(created.updated_at, None);
    assert!(!created.onboarding_completed);
    assert_eq!(
        echo::advance_server_version(pool, ALICE, "0.1.0")
            .await
            .expect("same"),
        VersionSeen::Same
    );
    assert_eq!(
        echo::advance_server_version(pool, ALICE, "0.2.0")
            .await
            .expect("upgrade"),
        VersionSeen::Upgraded {
            previous: "0.1.0".into()
        }
    );
    assert_eq!(
        echo::advance_server_version(pool, ALICE, "0.2.0")
            .await
            .expect("again"),
        VersionSeen::Same
    );
    assert_eq!(
        echo::advance_server_version(pool, ALICE, "0.1.5")
            .await
            .expect("downgrade"),
        VersionSeen::Older {
            previous: "0.2.0".into()
        }
    );
    sqlx::query("INSERT INTO user_ui_preferences (user_id, updated_at) VALUES (2, 50)")
        .execute(pool)
        .await
        .expect("bob row");
    assert_eq!(
        echo::advance_server_version(pool, BOB, "0.2.0")
            .await
            .expect("null"),
        VersionSeen::First
    );
    assert_eq!(
        preferences::ui(pool, BOB).await.expect("bob").updated_at,
        Some(50)
    );
}

#[tokio::test]
async fn health_settings_errors_sessions_and_admins_are_read_back() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        echo::health_report_settings(pool).await.expect("defaults"),
        HealthReportSettings::default()
    );
    let chosen = HealthReportSettings {
        enabled: true,
        interval_days: 3,
        last_sent_at: Some(1_000),
    };
    echo::save_health_report_settings(pool, &chosen)
        .await
        .expect("save");
    assert_eq!(
        echo::health_report_settings(pool).await.expect("read"),
        chosen
    );
    echo::mark_health_report_sent(pool, 2_000)
        .await
        .expect("mark");
    assert_eq!(
        echo::health_report_settings(pool)
            .await
            .expect("read")
            .last_sent_at,
        Some(2_000)
    );
    echo::save_health_report_settings(
        pool,
        &HealthReportSettings {
            enabled: false,
            interval_days: HEALTH_REPORT_DEFAULT_INTERVAL_DAYS,
            last_sent_at: None,
        },
    )
    .await
    .expect("reset");
    assert_eq!(
        echo::health_report_settings(pool).await.expect("read"),
        HealthReportSettings::default()
    );
    echo::add_server_errors(pool, 2).await.expect("errors");
    echo::add_server_errors(pool, 3).await.expect("errors");
    echo::add_server_errors(pool, 0).await.expect("none");
    assert_eq!(echo::take_server_errors(pool).await.expect("take"), 5);
    assert_eq!(echo::take_server_errors(pool).await.expect("take"), 0);
    for (id, user, expires) in [
        (10, ALICE, 4_000_000_000),
        (11, BOB, 4_000_000_000),
        (12, CAROL, 10),
    ] {
        super::sessions::insert(
            pool,
            &super::sessions::NewSession {
                id: SessionId::from_u64(id),
                token: &format!("token-{id}"),
                user_id: user,
                user_agent: None,
                ip_addr: None,
                created_at: 0,
                expires_at: expires,
                access_expires_at: Some(expires),
            },
        )
        .await
        .expect("session");
    }
    assert!(
        super::sessions::revoke_by_id(pool, BOB, SessionId::from_u64(11))
            .await
            .expect("revoke")
    );
    assert_eq!(echo::active_sessions(pool, 100).await.expect("active"), 1);
    let admins = echo::instance_admins(pool).await.expect("admins");
    assert_eq!(admins.len(), 1);
    assert_eq!(admins[0].id, ALICE);
}
