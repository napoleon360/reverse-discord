use super::dms::{self, NewDmMessage};
use super::e2ee_keys::{self, PublishOutcome, SecretPartner};
use crate::Db;
use rcord_proto::e2ee::EncryptedPayload;
use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::rest::HistoryWindow;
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
const SECRET_MARKER: &str = "rendez-vous sous le vieux chene";

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO dm_channels (id, is_group) VALUES (500, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (500, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (500, 2);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (900, 500, 1, 'bonjour bob');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j30-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0028(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 28)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0028");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0028 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0029 on a 0028 database")
}

fn sealed(seed: u8) -> EncryptedPayload {
    EncryptedPayload {
        ciphertext: rcord_proto::e2ee::encode_base64url(&[seed; 48]),
        nonce: rcord_proto::e2ee::encode_base64url(&[seed.wrapping_add(1); 12]),
        sender_key_id: "00112233445566aa".into(),
        ..EncryptedPayload::default()
    }
}

async fn post(pool: &SqlitePool, message: &DmMessage) {
    let draft = NewDmMessage {
        message,
        attachment_ids: &[],
    };
    assert!(dms::create_message(pool, &draft)
        .await
        .expect("message stored"));
}

#[tokio::test]
async fn migration_0029_keeps_plain_history_searchable_and_adds_the_secret_columns() {
    let directory = scratch("migration");
    let db = migrated_from_0028(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 71);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        71
    );
    let copies: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        copies
            .iter()
            .any(|name| name.starts_with("pre-migration-0028-to-0071-")),
        "{copies:?}"
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages_fts WHERE dm_messages_fts MATCH 'bonjour'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_channels WHERE is_encrypted = 0"
        )
        .await,
        1
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM dm_messages WHERE ciphertext IS NULL AND nonce IS NULL AND sender_key_id IS NULL").await,
        1
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM user_e2ee_keys").await, 0);
    let plain = dms::get(pool, ChannelId::from_u64(500))
        .await
        .expect("channel read")
        .expect("channel");
    assert!(!plain.is_encrypted);
    let constrained = sqlx::query("UPDATE dm_channels SET is_encrypted = 2 WHERE id = 500")
        .execute(pool)
        .await;
    assert!(constrained.is_err());
    let foreign = sqlx::query(
        "INSERT INTO user_e2ee_keys (user_id, public_key_jwk, updated_at) VALUES (1, 'pas du json', 1)",
    )
    .execute(pool)
    .await;
    assert!(foreign.is_err());
    plain_pairs_and_secret_pairs_never_mix(pool).await;
    db.pool.close().await;
    remove_scratch(&directory).await;
}

async fn plain_pairs_and_secret_pairs_never_mix(pool: &SqlitePool) {
    let reopened = dms::open_direct(pool, ChannelId::from_u64(501), ALICE, BOB)
        .await
        .expect("plain conversation");
    assert_eq!(reopened, ChannelId::from_u64(500));
    let (secret, created) = dms::open_secret(pool, ChannelId::from_u64(502), BOB, ALICE)
        .await
        .expect("secret conversation");
    assert_eq!((secret, created), (ChannelId::from_u64(502), true));
    let (again, created) = dms::open_secret(pool, ChannelId::from_u64(503), ALICE, BOB)
        .await
        .expect("secret conversation again");
    assert_eq!((again, created), (secret, false));
    assert_eq!(
        dms::open_direct(pool, ChannelId::from_u64(504), BOB, ALICE)
            .await
            .expect("plain again"),
        ChannelId::from_u64(500)
    );
    let channel = dms::get(pool, secret)
        .await
        .expect("secret read")
        .expect("secret channel");
    assert!(channel.is_encrypted && !channel.is_group && !channel.saved_notes);
    let listed = dms::list_for_user(pool, ALICE).await.expect("listed");
    assert_eq!(listed.iter().filter(|entry| entry.is_encrypted).count(), 1);
}

#[tokio::test]
async fn ciphertext_is_stored_verbatim_never_indexed_and_wiped_on_delete() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(HISTORY)
        .execute(&db.pool)
        .await
        .expect("seeded history");
    let pool = &db.pool;
    let (secret, _) = dms::open_secret(pool, ChannelId::from_u64(600), ALICE, BOB)
        .await
        .expect("secret conversation");
    let first = DmMessage {
        encrypted: Some(Box::new(sealed(7))),
        ..DmMessage::plain(MessageId::from_u64(901), secret, ALICE, "")
    };
    post(pool, &first).await;
    let second = DmMessage {
        encrypted: Some(Box::new(sealed(9))),
        ..DmMessage::plain(MessageId::from_u64(902), secret, BOB, "")
    };
    post(pool, &second).await;
    let plain = DmMessage::plain(
        MessageId::from_u64(903),
        ChannelId::from_u64(500),
        BOB,
        SECRET_MARKER,
    );
    post(pool, &plain).await;
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages_fts WHERE dm_id = 600"
        )
        .await,
        0
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM dm_messages_fts").await, 2);
    let history = dms::history(pool, secret, HistoryWindow::Latest, 50)
        .await
        .expect("history");
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].content, "");
    assert_eq!(history[0].encrypted.as_deref(), Some(&sealed(7)));
    assert_eq!(history[1].encrypted.as_deref(), Some(&sealed(9)));
    let fetched = dms::get_message(pool, MessageId::from_u64(902))
        .await
        .expect("message read")
        .expect("message");
    assert_eq!(fetched.encrypted.as_deref(), Some(&sealed(9)));
    let plain_read = dms::get_message(pool, MessageId::from_u64(903))
        .await
        .expect("plain read")
        .expect("plain message");
    assert!(plain_read.encrypted.is_none());
    dms::soft_delete_message(pool, &fetched)
        .await
        .expect("deleted");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM dm_messages WHERE id = 902 AND ciphertext IS NULL AND nonce IS NULL AND sender_key_id IS NULL AND deleted = 1").await,
        1
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages_fts WHERE dm_id = 600"
        )
        .await,
        0
    );
    let remaining = dms::history(pool, secret, HistoryWindow::Latest, 50)
        .await
        .expect("history after delete");
    assert_eq!(remaining.len(), 1);
    sqlx::query("UPDATE dm_messages SET ciphertext = 'AAAA' WHERE id = 901")
        .execute(pool)
        .await
        .expect("ciphertext rewritten");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages_fts WHERE dm_id = 600"
        )
        .await,
        0
    );
}

#[tokio::test]
async fn public_keys_are_published_replaced_listed_and_forgotten() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(HISTORY)
        .execute(&db.pool)
        .await
        .expect("seeded history");
    let pool = &db.pool;
    let first = r#"{"kty":"EC","crv":"P-256","x":"a","y":"b"}"#;
    let second = r#"{"kty":"EC","crv":"P-256","x":"c","y":"d"}"#;
    assert_eq!(
        e2ee_keys::publish(pool, ALICE, first, None, 10)
            .await
            .expect("first"),
        PublishOutcome::Created
    );
    assert_eq!(
        e2ee_keys::publish(pool, ALICE, first, None, 20)
            .await
            .expect("same"),
        PublishOutcome::Unchanged
    );
    let stored = e2ee_keys::get(pool, ALICE)
        .await
        .expect("read")
        .expect("key");
    assert_eq!(
        (stored.public_key_jwk.as_str(), stored.updated_at),
        (first, 10)
    );
    assert_eq!(
        e2ee_keys::publish(pool, ALICE, second, None, 30)
            .await
            .expect("second"),
        PublishOutcome::Replaced
    );
    assert_eq!(
        e2ee_keys::get(pool, ALICE)
            .await
            .expect("read")
            .map(|key| key.updated_at),
        Some(30)
    );
    assert!(e2ee_keys::get(pool, CAROL).await.expect("read").is_none());
    let (secret, _) = dms::open_secret(pool, ChannelId::from_u64(700), ALICE, BOB)
        .await
        .expect("secret");
    assert_eq!(
        e2ee_keys::secret_partners(pool, ALICE)
            .await
            .expect("partners"),
        vec![SecretPartner {
            dm_id: secret,
            user_id: BOB
        }]
    );
    assert!(e2ee_keys::secret_partners(pool, CAROL)
        .await
        .expect("none")
        .is_empty());
    let mut tx = super::begin_immediate(pool).await.expect("transaction");
    e2ee_keys::forget(&mut tx, ALICE).await.expect("forgotten");
    tx.commit().await.expect("committed");
    assert!(e2ee_keys::get(pool, ALICE).await.expect("read").is_none());
}
