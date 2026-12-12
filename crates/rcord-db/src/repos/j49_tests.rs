use super::connections::{self, NewConnection, NewFlow, Saved, Tokens};
use crate::Db;
use rcord_proto::connections::{ConnectionMetadata, ConnectionProvider};
use rcord_proto::ids::{ConnectionId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const SEALED: &str = "enc1:00112233445566778899aabbccddeeff";
const SEALED_REFRESH: &str = "enc1:ffeeddccbbaa99887766554433221100";
const PUUID: &str = "rG7mX2-kq_Lw9vT4bN8cJ1yH5zP0sD3fA6eU2iO7uY4tR1wQ9xC5vB8nM3lK6jZ0hG2pE7aS";

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0046: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO user_connections (id, user_id, provider, external_id, name, profile_url, metadata,
         access_token, refresh_token, token_expires_at, show_on_profile, show_metadata, show_activity,
         created_at, refreshed_at)
         VALUES (100, 1, 'spotify', 'wizzler', 'Wiz', 'https://open.spotify.com/user/wizzler',
         '{\"followers\":42,\"premium\":true}', 'enc1:00112233445566778899aabbccddeeff',
         'enc1:ffeeddccbbaa99887766554433221100', 1900003600, 1, 0, 1, 1700, 1800);
     INSERT INTO user_connections (id, user_id, provider, external_id, name, profile_url, metadata,
         show_on_profile, show_metadata, show_activity, created_at, refreshed_at)
         VALUES (101, 2, 'domain', 'bob.dev', 'bob.dev', 'https://bob.dev', '{\"verified_at\":1750}',
         0, 1, 0, 1750, 1750);
     INSERT INTO connection_flows (user_id, provider, ticket_hash, ticket_expires_at, expires_at, created_at)
         VALUES (1, 'github', zeroblob(32), 1, 1, 1);";

type Identity = (i64, i64, String, String, String, Option<String>, String);
type Secrets = (i64, Option<String>, Option<String>, Option<i64>);
type Switches = (i64, i64, i64, i64, i64, i64);
type Row = (Identity, Secrets, Switches);

const IDENTITY: &str = "SELECT id, user_id, provider, external_id, name, profile_url, metadata
     FROM user_connections ORDER BY id";
const SECRETS: &str = "SELECT id, access_token, refresh_token, token_expires_at
     FROM user_connections ORDER BY id";
const SWITCHES: &str =
    "SELECT id, show_on_profile, show_metadata, show_activity, created_at, refreshed_at
     FROM user_connections ORDER BY id";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j49-{name}-{}-{stamp}", std::process::id()));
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
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(pool)
        .await
        .expect(sql)
}

async fn rows(pool: &SqlitePool) -> Vec<Row> {
    let identities = sqlx::query_as::<_, Identity>(IDENTITY)
        .fetch_all(pool)
        .await
        .expect("identity columns");
    let secrets = sqlx::query_as::<_, Secrets>(SECRETS)
        .fetch_all(pool)
        .await
        .expect("token columns");
    let switches = sqlx::query_as::<_, Switches>(SWITCHES)
        .fetch_all(pool)
        .await
        .expect("switch columns");
    identities
        .into_iter()
        .zip(secrets)
        .zip(switches)
        .map(|((identity, secret), switch)| (identity, secret, switch))
        .collect()
}

#[tokio::test]
async fn migration_0047_keeps_every_connection_and_admits_riot() {
    let directory = scratch("migration");
    let database = directory.join("rcord.db");
    let options = SqliteConnectOptions::from_str(&url_of(&database))
        .expect("connection options")
        .foreign_keys(true);
    let old_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("file database");
    let before = Migrator {
        migrations: Cow::Owned(
            BEFORE
                .iter()
                .filter(|migration| migration.version <= 46)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0046");
    sqlx::raw_sql(ROWS_AT_0046)
        .execute(&old_pool)
        .await
        .expect("connections at 0046");
    assert!(
        sqlx::query(
            "INSERT INTO user_connections (id, user_id, provider, external_id, name, created_at, refreshed_at)
             VALUES (102, 1, 'riot', 'x', 'Faker#KR1', 1, 1)"
        )
        .execute(&old_pool)
        .await
        .is_err(),
        "0046 still refuses riot"
    );
    let kept = rows(&old_pool).await;
    assert_eq!(kept.len(), 2);
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0047 on a 0046 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 59);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        59
    );
    assert_eq!(rows(pool).await, kept, "every column survives the rebuild");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM connection_flows").await,
        0,
        "pending flows are short-lived and start again"
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name IN
                 ('idx_user_connections_activity', 'idx_connection_flows_user', 'idx_connection_flows_expiry')"
        )
        .await,
        3
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'user_connections_j49'"
        )
        .await,
        0
    );
    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups
            .iter()
            .any(|name| name.starts_with("pre-migration-0046-to-0059-")),
        "{backups:?}"
    );
    let spotify = connections::own(pool, ALICE).await.expect("own");
    assert_eq!(spotify.len(), 1);
    assert!(spotify[0].show_activity);
    assert_eq!(spotify[0].metadata.followers, Some(42));
    let saved = connections::save(
        pool,
        NewConnection {
            id: ConnectionId::from_u64(200),
            user_id: ALICE,
            provider: ConnectionProvider::Riot,
            external_id: PUUID,
            name: "Faker#KR1",
            profile_url: None,
            metadata: &ConnectionMetadata::default(),
            tokens: Tokens {
                access_token: Some(SEALED),
                refresh_token: Some(SEALED_REFRESH),
                expires_at: Some(1_900_000_600),
                dpop_key: None,
            },
            session: None,
            now: 1_900_000_000,
        },
    )
    .await
    .expect("riot connection");
    assert_eq!(saved, Saved::Created(ConnectionId::from_u64(200)));
    let own = connections::own(pool, ALICE).await.expect("own");
    let riot = own
        .iter()
        .find(|entry| entry.provider == ConnectionProvider::Riot)
        .expect("riot listed");
    assert_eq!(riot.name, "Faker#KR1");
    assert_eq!(riot.external_id, PUUID);
    assert_eq!(riot.profile_url, None);
    assert!(connections::open_flow(
        pool,
        NewFlow {
            user_id: ALICE,
            provider: ConnectionProvider::Riot,
            state_hash: &[7u8; 32],
            binding_hash: Some(&[8u8; 32]),
            desktop: false,
            dpop_key: None,
            session: None,
            expires_at: 1_900_000_060,
            now: 1_900_000_000,
        }
    )
    .await
    .expect("riot flow"));
    for refused in [
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, access_token, created_at, refreshed_at)
             VALUES (300, 1, 'riot', 'p', 'Faker#KR1', 'plain-riot-token', 1, 1)",
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, refresh_token, created_at, refreshed_at)
             VALUES (301, 1, 'riot', 'p', 'Faker#KR1', 'plain-refresh', 1, 1)",
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, created_at, refreshed_at)
             VALUES (302, 1, 'You Tube', '1', 'octo', 1, 1)",
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, profile_url, created_at, refreshed_at)
             VALUES (303, 1, 'riot', 'p2', 'Faker#KR1', 'http://riot.example', 1, 1)",
        "INSERT INTO connection_flows (user_id, provider, desktop, expires_at, created_at)
             VALUES (1, 'riot', 2, 1, 1)",
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, created_at, refreshed_at)
             VALUES (304, 9, 'riot', 'p3', 'Ghost#EUW', 1, 1)",
    ] {
        assert!(
            sqlx::query(refused).execute(pool).await.is_err(),
            "{refused}"
        );
    }
    assert!(
        sqlx::query(
            "INSERT INTO user_connections (id, user_id, provider, external_id, name, created_at, refreshed_at)
             VALUES (305, 1, 'riot', ?, 'Twin#EUW', 1, 1)"
        )
        .bind(PUUID)
        .execute(pool)
        .await
        .is_err(),
        "one row per account, provider and puuid"
    );
    sqlx::query("DELETE FROM users WHERE id = 1")
        .execute(pool)
        .await
        .expect("account removed");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_connections WHERE user_id = 1"
        )
        .await,
        0,
        "connections still follow their account"
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM connection_flows").await,
        0
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}
