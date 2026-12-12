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
const NOW: i64 = 1_900_000_000;
const DID: &str = "did:plc:ewvi7nxzyoun6zhxrhs64oiz";
const LEGACY: &str = "enc1:00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const SEALED: &str = "enc2:aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899";
const SEALED_KEY: &str = "enc2:0102030405060708090a0b0c0d0e0f100102030405060708090a0b0c0d0e0f10";
const SESSION: &str =
    r#"{"did":"did:plc:ewvi7nxzyoun6zhxrhs64oiz","issuer":"https://bsky.social"}"#;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0057: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO user_connections (id, user_id, provider, external_id, name, profile_url, metadata,
         access_token, refresh_token, token_expires_at, show_on_profile, show_metadata, show_activity,
         created_at, refreshed_at)
         VALUES (100, 1, 'github', '583231', 'octocat', 'https://github.com/octocat',
         '{\"followers\":3}', 'enc1:00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff',
         NULL, NULL, 1, 0, 0, 1700, 1800);
     INSERT INTO user_connections (id, user_id, provider, external_id, name, profile_url, metadata,
         show_on_profile, show_metadata, show_activity, created_at, refreshed_at)
         VALUES (101, 1, 'domain', 'alice.dev', 'alice.dev', 'https://alice.dev', '{\"verified_at\":1750}',
         1, 1, 0, 1750, 1750);
     INSERT INTO connection_flows (user_id, provider, ticket_hash, ticket_expires_at, expires_at, created_at)
         VALUES (1, 'github', zeroblob(32), 1, 1, 1);";

type Kept = (
    i64,
    String,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    i64,
    i64,
);

const KEPT: &str = "SELECT id, provider, external_id, name, profile_url, metadata, access_token,
         show_on_profile, show_metadata FROM user_connections ORDER BY id";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j57-{name}-{}-{stamp}", std::process::id()));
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

async fn memory() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("memory db");
    sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a')")
        .execute(&db.pool)
        .await
        .expect("alice");
    db
}

#[tokio::test]
async fn migration_0058_keeps_connections_and_adds_sealed_session_columns() {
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
                .filter(|migration| migration.version <= 57)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0057");
    sqlx::raw_sql(ROWS_AT_0057)
        .execute(&old_pool)
        .await
        .expect("connections at 0057");
    let kept = sqlx::query_as::<_, Kept>(KEPT)
        .fetch_all(&old_pool)
        .await
        .expect("rows at 0057");
    assert_eq!(kept.len(), 2);
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0058 on a 0057 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 59);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        59
    );
    let after = sqlx::query_as::<_, Kept>(KEPT)
        .fetch_all(pool)
        .await
        .expect("rows at 0058");
    assert_eq!(after, kept, "every connection survives the rebuild");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_connections WHERE dpop_key IS NULL AND session IS NULL"
        )
        .await,
        2
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM connection_flows").await,
        0,
        "ticket flows of the old design are dropped"
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'user_connections_j57'"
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
            .any(|name| name.starts_with("pre-migration-0057-to-0059-")),
        "{backups:?}"
    );
    for provider in ["bluesky", "youtube", "battlenet", "x", "tiktok", "anilist"] {
        sqlx::query(
            "INSERT INTO user_connections (user_id, provider, external_id, name, created_at, refreshed_at)
             VALUES (1, ?, 'id-1', 'name', 1, 1)",
        )
        .bind(provider)
        .execute(pool)
        .await
        .unwrap_or_else(|error| panic!("{provider}: {error}"));
    }
    for refused in [
        "INSERT INTO user_connections (user_id, provider, external_id, name, dpop_key, created_at, refreshed_at)
             VALUES (1, 'bluesky', 'did:plc:a', '@a.bsky.social', '{\"kty\":\"EC\",\"d\":\"secret\"}', 1, 1)",
        "INSERT INTO user_connections (user_id, provider, external_id, name, session, created_at, refreshed_at)
             VALUES (1, 'bluesky', 'did:plc:b', '@b.bsky.social', 'pas du json', 1, 1)",
        "INSERT INTO user_connections (user_id, provider, external_id, name, created_at, refreshed_at)
             VALUES (1, 'YouTube', 'c', 'c', 1, 1)",
        "INSERT INTO user_connections (user_id, provider, external_id, name, created_at, refreshed_at)
             VALUES (1, 'a_provider_name_longer_than_32_chars', 'd', 'd', 1, 1)",
        "INSERT INTO connection_flows (user_id, provider, pending, expires_at, created_at)
             VALUES (1, 'reddit', '{\"access_token\":\"plain\"}', 1, 1)",
        "INSERT INTO connection_flows (user_id, provider, state_hash, expires_at, created_at)
             VALUES (1, 'reddit', zeroblob(8), 1, 1)",
    ] {
        assert!(
            sqlx::query(refused).execute(pool).await.is_err(),
            "{refused}"
        );
    }
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn bluesky_sessions_are_stored_sealed_and_legacy_tokens_are_found_for_resealing() {
    let db = memory().await;
    let pool = &db.pool;
    let metadata = ConnectionMetadata::default();
    let saved = connections::save(
        pool,
        NewConnection {
            id: ConnectionId::from_u64(500),
            user_id: ALICE,
            provider: ConnectionProvider::Bluesky,
            external_id: DID,
            name: "@alice.bsky.social",
            profile_url: Some("https://bsky.app/profile/alice.bsky.social"),
            metadata: &metadata,
            tokens: Tokens {
                access_token: Some(SEALED),
                refresh_token: Some(SEALED),
                expires_at: Some(NOW + 900),
                dpop_key: Some(SEALED_KEY),
            },
            session: Some(SESSION),
            now: NOW,
        },
    )
    .await
    .expect("bluesky");
    assert_eq!(saved, Saved::Created(ConnectionId::from_u64(500)));
    let session = connections::session_of(pool, ALICE, ConnectionId::from_u64(500))
        .await
        .expect("session");
    assert_eq!(session.dpop_key.as_deref(), Some(SEALED_KEY));
    assert_eq!(session.session.as_deref(), Some(SESSION));
    let stranger = connections::session_of(pool, UserId::from_u64(9), ConnectionId::from_u64(500))
        .await
        .expect("stranger");
    assert_eq!(
        stranger.dpop_key, None,
        "a session is read by its owner only"
    );
    let own = connections::own(pool, ALICE).await.expect("own");
    let listed = serde_json::to_string(&own).expect("json");
    assert!(!listed.contains("enc2:"), "{listed}");
    assert!(!listed.contains("issuer"), "{listed}");
    assert!(connections::store_tokens(
        pool,
        ALICE,
        ConnectionId::from_u64(500),
        Tokens {
            access_token: Some(SEALED_KEY),
            refresh_token: None,
            expires_at: Some(NOW + 1_800),
            dpop_key: None,
        },
    )
    .await
    .expect("tokens"));
    let kept = connections::session_of(pool, ALICE, ConnectionId::from_u64(500))
        .await
        .expect("kept");
    assert_eq!(
        kept.dpop_key.as_deref(),
        Some(SEALED_KEY),
        "a refresh keeps the DPoP key"
    );
    sqlx::query(
        "INSERT INTO user_connections (id, user_id, provider, external_id, name, access_token, refresh_token, created_at, refreshed_at)
         VALUES (501, 1, 'github', '583231', 'octocat', ?, ?, 1, 1)",
    )
    .bind(LEGACY)
    .bind(LEGACY)
    .execute(pool)
    .await
    .expect("legacy row");
    let legacy = connections::sealed_rows(pool, "enc1:")
        .await
        .expect("legacy rows");
    assert_eq!(legacy.len(), 1);
    assert_eq!(legacy[0].id, ConnectionId::from_u64(501));
    assert_eq!(legacy[0].provider, ConnectionProvider::Github);
    let mut stale = legacy[0].clone();
    stale.access_token = Some(SEALED_KEY.into());
    assert!(
        !connections::reseal(pool, &stale, Some(SEALED), Some(SEALED), None)
            .await
            .expect("stale"),
        "a row changed meanwhile is left alone"
    );
    assert!(
        connections::reseal(pool, &legacy[0], Some(SEALED), Some(SEALED), None)
            .await
            .expect("reseal")
    );
    assert!(connections::sealed_rows(pool, "enc1:")
        .await
        .expect("none left")
        .is_empty());
}

#[tokio::test]
async fn desktop_flows_keep_their_sealed_dpop_key_and_claims_are_single_use() {
    let db = memory().await;
    let pool = &db.pool;
    assert!(connections::open_flow(
        pool,
        NewFlow {
            user_id: ALICE,
            provider: ConnectionProvider::Bluesky,
            state_hash: &[1u8; 32],
            binding_hash: None,
            desktop: true,
            dpop_key: Some(SEALED_KEY),
            session: Some(SESSION),
            expires_at: NOW + 600,
            now: NOW,
        },
    )
    .await
    .expect("flow"));
    let flow = connections::take_flow(pool, &[1u8; 32])
        .await
        .expect("take")
        .expect("flow");
    assert!(flow.desktop);
    assert_eq!(flow.binding_hash, None);
    assert_eq!(flow.dpop_key.as_deref(), Some(SEALED_KEY));
    assert_eq!(flow.session.as_deref(), Some(SESSION));
    connections::hold_claim(
        pool,
        ALICE,
        ConnectionProvider::Bluesky,
        &[2u8; 32],
        SEALED,
        NOW + 600,
        NOW,
    )
    .await
    .expect("claim");
    connections::hold_claim(
        pool,
        ALICE,
        ConnectionProvider::Bluesky,
        &[3u8; 32],
        SEALED,
        NOW + 600,
        NOW + 1,
    )
    .await
    .expect("newer claim");
    assert!(
        connections::take_claim(pool, &[2u8; 32])
            .await
            .expect("older")
            .is_none(),
        "a newer claim of the same provider replaces the older one"
    );
    let claim = connections::take_claim(pool, &[3u8; 32])
        .await
        .expect("take")
        .expect("claim");
    assert_eq!(claim.user_id, ALICE);
    assert_eq!(claim.pending, SEALED);
    assert!(connections::take_claim(pool, &[3u8; 32])
        .await
        .expect("replay")
        .is_none());
}
