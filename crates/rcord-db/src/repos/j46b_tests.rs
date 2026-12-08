use super::begin_immediate;
use super::connections::{self, NewConnection, Saved, Tokens};
use crate::Db;
use rcord_proto::connections::{
    ConnectionMetadata, ConnectionProvider, UpdateConnectionRequest, CONNECTIONS_MAX, DOMAINS_MAX,
    OAUTH_PENDING_MAX,
};
use rcord_proto::ids::{ConnectionId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const NOW: i64 = 1_900_000_000;
const SEALED: &str = "enc1:00112233445566778899aabbccddeeff";

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const LEGACY_ROWS: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO user_connections (user_id, provider, display_name, url, visible, updated_at)
         VALUES (1, 'github', 'torvalds', 'https://github.com/torvalds', 1, 1700);
     INSERT INTO user_connections (user_id, provider, display_name, url, visible, updated_at)
         VALUES (1, 'youtube', 'Une chaîne', NULL, 1, 1700);
     INSERT INTO user_connections (user_id, provider, display_name, url, visible, updated_at)
         VALUES (2, 'steam', 'faux-gaben', NULL, 0, 1700);";

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j46b-{name}-{}-{stamp}", std::process::id()));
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

fn metadata(member_since: i64) -> ConnectionMetadata {
    ConnectionMetadata {
        member_since: Some(member_since),
        followers: Some(12),
        ..ConnectionMetadata::default()
    }
}

fn new_connection<'a>(
    id: u64,
    user_id: UserId,
    provider: ConnectionProvider,
    external_id: &'a str,
    name: &'a str,
    metadata: &'a ConnectionMetadata,
) -> NewConnection<'a> {
    NewConnection {
        id: ConnectionId::from_u64(id),
        user_id,
        provider,
        external_id,
        name,
        profile_url: None,
        metadata,
        tokens: Tokens {
            access_token: provider.stores_tokens().then_some(SEALED),
            refresh_token: None,
            expires_at: None,
        },
        now: NOW,
    }
}

#[tokio::test]
async fn migration_0043_drops_unverified_connections_and_creates_the_verified_tables() {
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
                .filter(|migration| migration.version <= 42)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0042");
    sqlx::raw_sql(LEGACY_ROWS)
        .execute(&legacy_pool)
        .await
        .expect("manual connections at 0042");
    assert_eq!(
        count(&legacy_pool, "SELECT COUNT(*) FROM user_connections").await,
        3
    );
    legacy_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0043 on a 0042 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 55);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        55
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_connections").await,
        0,
        "unverified manual accounts never become verified connections"
    );
    assert!(connections::own(pool, ALICE).await.expect("own").is_empty());
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM users").await,
        2,
        "the accounts themselves are untouched"
    );
    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups
            .iter()
            .any(|name| name.starts_with("pre-migration-0042-to-0055-")),
        "{backups:?}"
    );
    for refused in [
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, access_token, created_at, refreshed_at)
             VALUES (10, 1, 'github', '1', 'octo', 'gho_plaintext', 1, 1)",
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, refresh_token, created_at, refreshed_at)
             VALUES (11, 1, 'twitch', '1', 'octo', 'plain-refresh', 1, 1)",
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, created_at, refreshed_at)
             VALUES (12, 1, 'youtube', '1', 'octo', 1, 1)",
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, profile_url, created_at, refreshed_at)
             VALUES (13, 1, 'github', '1', 'octo', 'javascript:alert(1)', 1, 1)",
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, metadata, created_at, refreshed_at)
             VALUES (14, 1, 'github', '1', 'octo', 'pas du json', 1, 1)",
        "INSERT INTO connection_flows (user_id, provider, ticket_expires_at, expires_at, created_at)
             VALUES (1, 'domain', 1, 1, 1)",
    ] {
        assert!(
            sqlx::query(refused).execute(pool).await.is_err(),
            "{refused}"
        );
    }
    sqlx::query(
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, access_token, created_at, refreshed_at)
         VALUES (20, 1, 'github', '583231', 'octo', ?, 1, 1)",
    )
    .bind(SEALED)
    .execute(pool)
    .await
    .expect("sealed token");
    let duplicate = sqlx::query(
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, created_at, refreshed_at)
         VALUES (21, 1, 'github', '583231', 'octo-bis', 1, 1)",
    )
    .execute(pool)
    .await;
    assert!(
        duplicate.is_err(),
        "one row per (user, provider, external id)"
    );
    sqlx::query(
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, created_at, refreshed_at)
         VALUES (22, 2, 'github', '583231', 'octo', 1, 1)",
    )
    .execute(pool)
    .await
    .expect("another account may verify the same external account");
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn a_second_link_of_the_same_account_updates_it_and_keeps_the_switches() {
    let db = seeded().await;
    let pool = &db.pool;
    let first = metadata(1_586_131_200);
    let saved = connections::save(
        pool,
        new_connection(
            100,
            ALICE,
            ConnectionProvider::Github,
            "583231",
            "octocat",
            &first,
        ),
    )
    .await
    .expect("save");
    assert_eq!(saved, Saved::Created(ConnectionId::from_u64(100)));
    let hidden = connections::update_preferences(
        pool,
        ALICE,
        ConnectionId::from_u64(100),
        &UpdateConnectionRequest {
            show_on_profile: Some(false),
            show_metadata: Some(false),
            show_activity: Some(true),
        },
    )
    .await
    .expect("switches")
    .expect("connection");
    assert!(!hidden.show_on_profile);
    assert!(!hidden.show_metadata);
    assert!(!hidden.show_activity, "only Spotify can show an activity");
    let renamed = metadata(1_586_131_200);
    let again = connections::save(
        pool,
        new_connection(
            101,
            ALICE,
            ConnectionProvider::Github,
            "583231",
            "octo-renamed",
            &renamed,
        ),
    )
    .await
    .expect("save again");
    assert_eq!(again, Saved::Updated(ConnectionId::from_u64(100)));
    let mine = connections::own(pool, ALICE).await.expect("own");
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].name, "octo-renamed");
    assert!(!mine[0].show_on_profile, "the switches survive a new link");
    assert!(connections::public(pool, ALICE)
        .await
        .expect("public")
        .is_empty());
    assert!(connections::own(pool, BOB).await.expect("bob").is_empty());
    assert!(connections::get(pool, BOB, ConnectionId::from_u64(100))
        .await
        .expect("get")
        .is_none());
    assert!(connections::remove(pool, BOB, ConnectionId::from_u64(100))
        .await
        .expect("remove")
        .is_none());
}

#[tokio::test]
async fn public_views_follow_the_switches_and_spotify_alone_shows_an_activity() {
    let db = seeded().await;
    let pool = &db.pool;
    let shown = metadata(1_586_131_200);
    for (id, provider, external) in [
        (200, ConnectionProvider::Spotify, "wizzler"),
        (201, ConnectionProvider::Steam, "76561197960287930"),
        (202, ConnectionProvider::Domain, "alice.dev"),
    ] {
        connections::save(
            pool,
            new_connection(id, ALICE, provider, external, external, &shown),
        )
        .await
        .expect("save");
    }
    let spotify = connections::update_preferences(
        pool,
        ALICE,
        ConnectionId::from_u64(200),
        &UpdateConnectionRequest {
            show_activity: Some(true),
            show_metadata: Some(false),
            ..UpdateConnectionRequest::default()
        },
    )
    .await
    .expect("spotify")
    .expect("connection");
    assert!(spotify.show_activity);
    let sources = connections::activity_sources(pool).await.expect("sources");
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].user_id, ALICE);
    assert_eq!(sources[0].access_token.as_deref(), Some(SEALED));
    connections::update_preferences(
        pool,
        ALICE,
        ConnectionId::from_u64(201),
        &UpdateConnectionRequest {
            show_on_profile: Some(false),
            ..UpdateConnectionRequest::default()
        },
    )
    .await
    .expect("steam");
    let public = connections::public(pool, ALICE).await.expect("public");
    assert_eq!(
        public
            .iter()
            .map(|connection| connection.provider)
            .collect::<Vec<_>>(),
        vec![ConnectionProvider::Spotify, ConnectionProvider::Domain]
    );
    assert_eq!(public[0].metadata, None, "details hidden on request");
    assert_eq!(
        public[1]
            .metadata
            .as_ref()
            .and_then(|meta| meta.member_since),
        Some(1_586_131_200)
    );
    assert!(connections::store_tokens(
        pool,
        ALICE,
        ConnectionId::from_u64(200),
        Tokens {
            access_token: Some("enc1:ffee"),
            refresh_token: None,
            expires_at: Some(NOW + 3_600),
        },
    )
    .await
    .expect("tokens"));
    let refreshed = connections::get(pool, ALICE, ConnectionId::from_u64(200))
        .await
        .expect("get")
        .expect("spotify");
    assert_eq!(refreshed.access_token.as_deref(), Some("enc1:ffee"));
    assert_eq!(refreshed.token_expires_at, Some(NOW + 3_600));
    let removed = connections::remove(pool, ALICE, ConnectionId::from_u64(200))
        .await
        .expect("remove")
        .expect("removed");
    assert_eq!(removed.connection.provider, ConnectionProvider::Spotify);
    assert!(connections::activity_sources(pool)
        .await
        .expect("none")
        .is_empty());
}

#[tokio::test]
async fn connections_and_domains_are_capped_per_account() {
    let db = seeded().await;
    let pool = &db.pool;
    let empty = ConnectionMetadata::default();
    let names: Vec<String> = (0..CONNECTIONS_MAX + 1)
        .map(|index| format!("site{index}.org"))
        .collect();
    for (index, name) in names.iter().enumerate().take(DOMAINS_MAX) {
        let saved = connections::save(
            pool,
            new_connection(
                300 + index as u64,
                ALICE,
                ConnectionProvider::Domain,
                name,
                name,
                &empty,
            ),
        )
        .await
        .expect("domain");
        assert!(matches!(saved, Saved::Created(_)));
    }
    let longest = format!(
        "{}.{}.{}.{}",
        "a".repeat(63),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(61)
    );
    assert_eq!(longest.len(), 253);
    assert_eq!(
        rcord_proto::connections::validated_domain(&longest).as_deref(),
        Ok(longest.as_str())
    );
    let mut tx = begin_immediate(pool).await.expect("transaction");
    sqlx::query("DELETE FROM user_connections WHERE id = 304")
        .execute(&mut *tx)
        .await
        .expect("room");
    tx.commit().await.expect("commit");
    let stored_longest = connections::save(
        pool,
        new_connection(
            398,
            ALICE,
            ConnectionProvider::Domain,
            &longest,
            &longest,
            &empty,
        ),
    )
    .await
    .expect("the longest public domain fits its name column");
    assert_eq!(stored_longest, Saved::Created(ConnectionId::from_u64(398)));
    let sixth = connections::save(
        pool,
        new_connection(
            399,
            ALICE,
            ConnectionProvider::Domain,
            &names[DOMAINS_MAX],
            &names[DOMAINS_MAX],
            &empty,
        ),
    )
    .await
    .expect("sixth domain");
    assert_eq!(sixth, Saved::Full);
    let ids: Vec<String> = (0..CONNECTIONS_MAX)
        .map(|index| index.to_string())
        .collect();
    let mut created = DOMAINS_MAX;
    for (index, external) in ids.iter().enumerate() {
        let saved = connections::save(
            pool,
            new_connection(
                400 + index as u64,
                ALICE,
                ConnectionProvider::Github,
                external,
                "octo",
                &empty,
            ),
        )
        .await
        .expect("github");
        if created < CONNECTIONS_MAX {
            assert!(matches!(saved, Saved::Created(_)), "{index}");
            created += 1;
        } else {
            assert_eq!(saved, Saved::Full, "{index}");
        }
    }
    assert_eq!(
        connections::own(pool, ALICE).await.expect("own").len(),
        CONNECTIONS_MAX
    );
}

#[tokio::test]
async fn oauth_flows_are_single_use_bound_and_one_per_provider() {
    let db = seeded().await;
    let pool = &db.pool;
    let ticket = [1u8; 32];
    let state = [2u8; 32];
    let binding = [3u8; 32];
    assert!(connections::open_flow(
        pool,
        ALICE,
        ConnectionProvider::Github,
        &ticket,
        NOW + 60,
        NOW
    )
    .await
    .expect("open"));
    assert_eq!(
        connections::start_flow(
            pool,
            ConnectionProvider::Spotify,
            &ticket,
            &state,
            &binding,
            NOW + 600,
            NOW
        )
        .await
        .expect("wrong provider"),
        None
    );
    assert_eq!(
        connections::start_flow(
            pool,
            ConnectionProvider::Github,
            &ticket,
            &state,
            &binding,
            NOW + 600,
            NOW + 61
        )
        .await
        .expect("late ticket"),
        None
    );
    assert_eq!(
        connections::start_flow(
            pool,
            ConnectionProvider::Github,
            &ticket,
            &state,
            &binding,
            NOW + 600,
            NOW + 5
        )
        .await
        .expect("start"),
        Some(ALICE)
    );
    assert_eq!(
        connections::start_flow(
            pool,
            ConnectionProvider::Github,
            &ticket,
            &[4u8; 32],
            &binding,
            NOW + 600,
            NOW + 6
        )
        .await
        .expect("ticket reused"),
        None
    );
    let taken = connections::take_flow(pool, &state)
        .await
        .expect("take")
        .expect("flow");
    assert_eq!(taken.user_id, ALICE);
    assert_eq!(taken.provider, ConnectionProvider::Github);
    assert_eq!(taken.binding_hash.as_deref(), Some(&binding[..]));
    assert_eq!(taken.expires_at, NOW + 600);
    assert!(connections::take_flow(pool, &state)
        .await
        .expect("replay")
        .is_none());
    for index in 0..2u8 {
        assert!(connections::open_flow(
            pool,
            BOB,
            ConnectionProvider::Twitch,
            &[10 + index; 32],
            NOW + 60,
            NOW
        )
        .await
        .expect("replaced"));
    }
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM connection_flows WHERE user_id = 2"
        )
        .await,
        1,
        "a new flow replaces the pending one of the same provider"
    );
    let providers = [
        ConnectionProvider::Github,
        ConnectionProvider::Spotify,
        ConnectionProvider::Steam,
    ];
    for (index, provider) in providers.into_iter().enumerate() {
        assert!(connections::open_flow(
            pool,
            BOB,
            provider,
            &[20 + index as u8; 32],
            NOW + 60,
            NOW
        )
        .await
        .expect("open"));
    }
    sqlx::query(
        "INSERT INTO connection_flows (user_id, provider, ticket_hash, ticket_expires_at, expires_at, created_at)
         VALUES (2, 'twitch', ?, ?, ?, ?)",
    )
    .bind(&[30u8; 32][..])
    .bind(NOW + 60)
    .bind(NOW + 60)
    .bind(NOW)
    .execute(pool)
    .await
    .expect("fifth flow");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM connection_flows WHERE user_id = 2"
        )
        .await,
        OAUTH_PENDING_MAX as i64
    );
    assert!(!connections::open_flow(
        pool,
        BOB,
        ConnectionProvider::Domain,
        &[40u8; 32],
        NOW + 60,
        NOW
    )
    .await
    .expect("capped"));
    assert_eq!(
        connections::purge_expired(pool, NOW + 61)
            .await
            .expect("purge"),
        OAUTH_PENDING_MAX as u64
    );
}

#[tokio::test]
async fn domain_challenges_are_reused_until_they_expire_and_erased_with_the_account() {
    let db = seeded().await;
    let pool = &db.pool;
    let token = "T".repeat(43);
    let other = "U".repeat(43);
    let first = connections::challenge(pool, ALICE, "alice.dev", &token, NOW + 600, NOW)
        .await
        .expect("challenge")
        .expect("token");
    assert_eq!(first, (token.clone(), NOW + 600));
    let again = connections::challenge(pool, ALICE, "alice.dev", &other, NOW + 900, NOW + 10)
        .await
        .expect("again")
        .expect("token");
    assert_eq!(again.0, token, "the token to publish does not change");
    assert_eq!(
        connections::challenge_of(pool, ALICE, "alice.dev", NOW + 10)
            .await
            .expect("of"),
        Some(token.clone())
    );
    assert_eq!(
        connections::challenge_of(pool, BOB, "alice.dev", NOW + 10)
            .await
            .expect("bob"),
        None,
        "a challenge belongs to the account that asked for it"
    );
    assert_eq!(
        connections::challenge_of(pool, ALICE, "alice.dev", NOW + 601)
            .await
            .expect("expired"),
        None
    );
    let renewed = connections::challenge(pool, ALICE, "alice.dev", &other, NOW + 1_600, NOW + 700)
        .await
        .expect("renewed")
        .expect("token");
    assert_eq!(renewed.0, other);
    for index in 1..connections::DOMAIN_CHALLENGES_MAX {
        connections::challenge(
            pool,
            ALICE,
            &format!("site{index}.org"),
            &token,
            NOW + 2_000,
            NOW + 700,
        )
        .await
        .expect("challenge")
        .expect("under the cap");
    }
    assert_eq!(
        connections::challenge(pool, ALICE, "one-more.org", &token, NOW + 2_000, NOW + 700)
            .await
            .expect("capped"),
        None
    );
    connections::drop_challenge(pool, ALICE, "site1.org")
        .await
        .expect("drop");
    let empty = ConnectionMetadata::default();
    connections::save(
        pool,
        new_connection(
            500,
            ALICE,
            ConnectionProvider::Domain,
            "alice.dev",
            "alice.dev",
            &empty,
        ),
    )
    .await
    .expect("domain");
    connections::open_flow(
        pool,
        ALICE,
        ConnectionProvider::Github,
        &[9u8; 32],
        NOW + 60,
        NOW,
    )
    .await
    .expect("flow");
    let mut tx = begin_immediate(pool).await.expect("transaction");
    super::full_profile::erase(&mut tx, ALICE)
        .await
        .expect("erase");
    tx.commit().await.expect("commit");
    for table in ["user_connections", "connection_flows", "domain_challenges"] {
        assert_eq!(
            count(
                pool,
                &format!("SELECT COUNT(*) FROM {table} WHERE user_id = 1")
            )
            .await,
            0,
            "{table}"
        );
    }
}
