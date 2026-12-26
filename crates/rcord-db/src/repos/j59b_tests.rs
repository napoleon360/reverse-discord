use super::dms::{self, NewDmMessage};
use super::e2ee_devices::{
    self, ListOutcome, NewOneTimePrekey, NewSignedPrekey, PrekeyRefusal, StoredDevice,
    StoredDeviceList,
};
use super::e2ee_keys::{self, PublishOutcome};
use crate::Db;
use rcord_proto::e2ee::EncryptedPayload;
use rcord_proto::e2ee_devices::{DeviceKeyEntry, E2EE_PREKEY_ID_MAX};
use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::social::DmMessage;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const NOW: i64 = 1_900_000_000;
const KEY_A: &str = r#"{"kty":"EC","crv":"P-256","x":"f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU","y":"x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0"}"#;
const KEY_B: &str = r#"{"kty":"EC","crv":"P-256","x":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","y":"x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0"}"#;
const PHONE: &str = "0123456789abcdef";
const LAPTOP: &str = "fedcba9876543210";
const TABLET: &str = "00000000000000aa";

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0066: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO user_e2ee_keys (user_id, public_key_jwk, updated_at) VALUES (1, '{\"kty\":\"EC\",\"crv\":\"P-256\",\"x\":\"f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU\",\"y\":\"x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0\"}', 5);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j59b-{name}-{}-{stamp}", std::process::id()));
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

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(ROWS_AT_0066)
        .execute(&db.pool)
        .await
        .expect("rows");
    db
}

fn signature(seed: char) -> String {
    seed.to_string().repeat(86)
}

fn list(version: u64, seed: char) -> StoredDeviceList {
    StoredDeviceList {
        version,
        payload: format!("payload-{version}-{seed}"),
        signature: signature(seed),
        updated_at: NOW + version as i64,
    }
}

fn device(id: &str, added_at: i64) -> StoredDevice {
    StoredDevice {
        device_id: id.into(),
        public_key_jwk: KEY_A.into(),
        added_at,
    }
}

fn one_time(ids: impl IntoIterator<Item = u32>) -> Vec<NewOneTimePrekey<'static>> {
    ids.into_iter()
        .map(|prekey_id| NewOneTimePrekey {
            prekey_id,
            public_key_jwk: KEY_B,
        })
        .collect()
}

async fn drained(pool: &SqlitePool, user: UserId, device_id: &str) -> Vec<u32> {
    let mut handed = Vec::new();
    loop {
        let (bundles, _) = e2ee_devices::claim_bundles(pool, user, &[device_id.to_string()])
            .await
            .expect("claim");
        match &bundles[0].one_time {
            Some(prekey) => handed.push(prekey.prekey_id),
            None => return handed,
        }
    }
}

async fn listed(pool: &SqlitePool, user: UserId, devices: &[StoredDevice]) {
    e2ee_keys::publish(pool, user, KEY_A, Some(KEY_B), NOW)
        .await
        .expect("keys");
    assert_eq!(
        e2ee_devices::publish_list(pool, user, &list(1, 'a'), devices)
            .await
            .expect("list"),
        ListOutcome::Stored
    );
}

fn signed_prekey(prekey_id: u32) -> NewSignedPrekey<'static> {
    NewSignedPrekey {
        prekey_id,
        public_key_jwk: KEY_B,
        signature:
            "s0000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    }
}

#[tokio::test]
async fn migration_0067_adds_devices_and_prekeys_on_a_0066_database() {
    let directory = scratch("migration-0067");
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
                .filter(|migration| migration.version <= 66)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0066");
    sqlx::raw_sql(ROWS_AT_0066)
        .execute(&old_pool)
        .await
        .expect("rows at 0066");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0067 on a 0066 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 70);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        70
    );
    let kept = e2ee_keys::get(pool, ALICE)
        .await
        .expect("key")
        .expect("kept key");
    assert_eq!(kept.public_key_jwk, KEY_A);
    assert_eq!(kept.signing_key_jwk, None);
    assert_eq!(kept.updated_at, 5);
    assert_eq!(
        e2ee_devices::device_list(pool, ALICE).await.expect("list"),
        None
    );
    for refused in [
        "INSERT INTO e2ee_device_lists (user_id, version, payload, signature, updated_at) VALUES (1, 0, 'p', 'ssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssssss', 1)",
        "INSERT INTO e2ee_device_lists (user_id, version, payload, signature, updated_at) VALUES (1, 1, 'p', 'court', 1)",
        "INSERT INTO e2ee_devices (user_id, device_id, public_key_jwk, added_at) VALUES (1, '0123', '{}', 1)",
        "UPDATE user_e2ee_keys SET signing_key_jwk = 'pas du json' WHERE user_id = 1",
        "INSERT INTO e2ee_one_time_prekeys (user_id, device_id, prekey_id, public_key_jwk) VALUES (1, '0123456789abcdef', 1, '{}')",
    ] {
        assert!(sqlx::query(refused).execute(pool).await.is_err(), "{refused}");
    }
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn device_lists_only_move_forward_and_removed_devices_lose_their_prekeys() {
    let db = seeded().await;
    let pool = &db.pool;
    listed(pool, ALICE, &[device(PHONE, 1), device(LAPTOP, 2)]).await;
    assert_eq!(
        e2ee_devices::publish_list(
            pool,
            ALICE,
            &list(1, 'a'),
            &[device(PHONE, 1), device(LAPTOP, 2)]
        )
        .await
        .expect("same"),
        ListOutcome::Unchanged
    );
    assert_eq!(
        e2ee_devices::publish_list(pool, ALICE, &list(1, 'b'), &[device(PHONE, 1)])
            .await
            .expect("rollback"),
        ListOutcome::Stale
    );
    e2ee_devices::publish_prekeys(
        pool,
        ALICE,
        LAPTOP,
        Some(&signed_prekey(1)),
        &one_time(1..=3),
        None,
        NOW,
    )
    .await
    .expect("prekeys")
    .expect("stored");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM e2ee_one_time_prekeys").await,
        3
    );
    assert_eq!(
        e2ee_devices::publish_list(
            pool,
            ALICE,
            &list(2, 'c'),
            &[device(PHONE, 1), device(TABLET, 3)]
        )
        .await
        .expect("next"),
        ListOutcome::Stored
    );
    let ids: Vec<String> = e2ee_devices::devices(pool, ALICE)
        .await
        .expect("devices")
        .into_iter()
        .map(|stored| stored.device_id)
        .collect();
    assert_eq!(ids, vec![PHONE.to_string(), TABLET.to_string()]);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM e2ee_one_time_prekeys").await,
        0
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM e2ee_signed_prekeys").await,
        0
    );
    assert!(e2ee_devices::has_device(pool, ALICE, TABLET)
        .await
        .expect("tablet"));
    assert!(!e2ee_devices::has_device(pool, ALICE, LAPTOP)
        .await
        .expect("laptop"));
    assert!(!e2ee_devices::has_device(pool, BOB, PHONE)
        .await
        .expect("bob"));
    let stored = e2ee_devices::device_list(pool, ALICE)
        .await
        .expect("list")
        .expect("stored list");
    assert_eq!(stored.version, 2);
    assert_eq!(stored.payload, "payload-2-c");
}

#[tokio::test]
async fn prekeys_are_refused_for_unlisted_devices_reused_ids_and_a_full_stock() {
    let db = seeded().await;
    let pool = &db.pool;
    listed(pool, ALICE, &[device(PHONE, 1)]).await;
    assert_eq!(
        e2ee_devices::publish_prekeys(pool, ALICE, LAPTOP, Some(&signed_prekey(1)), &[], None, NOW)
            .await
            .expect("unlisted"),
        Err(PrekeyRefusal::NotListed)
    );
    let stock = e2ee_devices::publish_prekeys(
        pool,
        ALICE,
        PHONE,
        Some(&signed_prekey(4)),
        &one_time(1..=50),
        None,
        NOW,
    )
    .await
    .expect("first")
    .expect("stored");
    assert_eq!(stock.signed_prekey_id, Some(4));
    assert_eq!(stock.signed_prekey_created_at, Some(NOW));
    assert_eq!(stock.one_time_prekeys, 50);
    assert_eq!(stock.one_time_high, 50);
    assert_eq!(
        e2ee_devices::publish_prekeys(pool, ALICE, PHONE, None, &one_time(40..=45), None, NOW)
            .await
            .expect("reuse"),
        Err(PrekeyRefusal::IdTaken)
    );
    assert_eq!(
        e2ee_devices::publish_prekeys(
            pool,
            ALICE,
            PHONE,
            None,
            &[
                NewOneTimePrekey {
                    prekey_id: 60,
                    public_key_jwk: KEY_B
                },
                NewOneTimePrekey {
                    prekey_id: 55,
                    public_key_jwk: KEY_B
                }
            ],
            None,
            NOW
        )
        .await
        .expect("descending"),
        Err(PrekeyRefusal::IdTaken)
    );
    e2ee_devices::publish_prekeys(pool, ALICE, PHONE, None, &one_time(51..=100), None, NOW)
        .await
        .expect("second")
        .expect("stored");
    assert_eq!(
        e2ee_devices::publish_prekeys(pool, ALICE, PHONE, None, &one_time(101..=101), None, NOW)
            .await
            .expect("full"),
        Err(PrekeyRefusal::StockFull)
    );
    let rotated = e2ee_devices::publish_prekeys(
        pool,
        ALICE,
        PHONE,
        Some(&signed_prekey(5)),
        &[],
        None,
        NOW + 9,
    )
    .await
    .expect("rotation")
    .expect("rotated");
    assert_eq!(rotated.signed_prekey_id, Some(5));
    assert_eq!(rotated.signed_prekey_created_at, Some(NOW + 9));
    assert_eq!(rotated.one_time_prekeys, 100);
    assert_eq!(
        e2ee_devices::stock(pool, ALICE, PHONE)
            .await
            .expect("stock"),
        Some(rotated)
    );
    assert_eq!(
        e2ee_devices::stock(pool, ALICE, LAPTOP)
            .await
            .expect("none"),
        None
    );
}

#[tokio::test]
async fn claims_hand_out_each_one_time_prekey_once_then_the_signed_prekey_alone() {
    let db = seeded().await;
    let pool = &db.pool;
    listed(pool, BOB, &[device(PHONE, 1), device(LAPTOP, 2)]).await;
    e2ee_devices::publish_prekeys(
        pool,
        BOB,
        PHONE,
        Some(&signed_prekey(9)),
        &one_time(1..=3),
        None,
        NOW,
    )
    .await
    .expect("prekeys")
    .expect("stored");
    let wanted = vec![PHONE.to_string(), LAPTOP.to_string(), TABLET.to_string()];
    let mut seen = Vec::new();
    for round in 0..4u32 {
        let (bundles, missing) = e2ee_devices::claim_bundles(pool, BOB, &wanted)
            .await
            .expect("claim");
        assert_eq!(
            missing,
            vec![LAPTOP.to_string(), TABLET.to_string()],
            "a device without signed prekey is missing"
        );
        assert_eq!(bundles.len(), 1);
        let bundle = &bundles[0];
        assert_eq!(bundle.device_id, PHONE);
        assert_eq!(bundle.signed_prekey_id, 9);
        assert_eq!(bundle.device_key_jwk, KEY_A);
        assert_eq!(bundle.remaining, 3u32.saturating_sub(round + 1));
        match &bundle.one_time {
            Some(prekey) => {
                assert!(
                    !seen.contains(&prekey.prekey_id),
                    "one-time prekey {} handed out twice",
                    prekey.prekey_id
                );
                seen.push(prekey.prekey_id);
            }
            None => assert_eq!(
                round, 3,
                "the signed prekey alone only once the stock is empty"
            ),
        }
    }
    seen.sort_unstable();
    assert_eq!(seen, vec![1, 2, 3]);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM e2ee_one_time_prekeys").await,
        0
    );
}

#[tokio::test]
async fn claims_draw_the_stock_in_an_order_that_does_not_follow_the_ids() {
    let db = seeded().await;
    let pool = &db.pool;
    listed(pool, BOB, &[device(PHONE, 1), device(LAPTOP, 2)]).await;
    let mut orders = Vec::new();
    for device_id in [PHONE, LAPTOP] {
        e2ee_devices::publish_prekeys(
            pool,
            BOB,
            device_id,
            Some(&signed_prekey(1)),
            &one_time(1..=30),
            None,
            NOW,
        )
        .await
        .expect("prekeys")
        .expect("stored");
        let handed = drained(pool, BOB, device_id).await;
        let mut sorted = handed.clone();
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            (1..=30).collect::<Vec<u32>>(),
            "every id leaves the stock exactly once"
        );
        assert_ne!(handed, sorted, "the ids come out in the order they went in");
        orders.push(handed);
    }
    assert_ne!(
        orders[0], orders[1],
        "two devices with the same ids hand them out in the same order"
    );
}

#[tokio::test]
async fn free_ids_need_the_current_mark_and_a_repeated_request_never_publishes_twice() {
    let db = seeded().await;
    let pool = &db.pool;
    listed(pool, ALICE, &[device(PHONE, 1)]).await;
    let publish = |ids: Vec<u32>, after: Option<u32>| async move {
        e2ee_devices::publish_prekeys(
            pool,
            ALICE,
            PHONE,
            Some(&signed_prekey(1)),
            &one_time(ids),
            after,
            NOW,
        )
        .await
        .expect("publish")
        .map(|stock| (stock.one_time_prekeys, stock.one_time_high))
    };
    let taken = Err(PrekeyRefusal::IdTaken);
    assert_eq!(
        publish((1..=30).collect(), None).await,
        Ok((30, 30)),
        "a client that knows nothing of the mark still publishes in ascending order"
    );
    assert_eq!(publish(vec![900, 4_000, 77], None).await, taken);
    assert_eq!(publish(vec![900, 4_000, 77], Some(29)).await, taken);
    assert_eq!(publish(vec![900, 4_000, 77], Some(31)).await, taken);
    assert_eq!(publish(vec![900, 4_000, 900], Some(30)).await, taken);
    assert_eq!(publish(vec![900, 12], Some(30)).await, taken);
    assert_eq!(
        publish(vec![900, 4_000, 77], Some(30)).await,
        Ok((33, 4_000)),
        "the refused requests stored nothing"
    );
    let mut handed = drained(pool, ALICE, PHONE).await;
    handed.sort_unstable();
    assert_eq!(
        handed,
        (1..=30).chain([77, 900, 4_000]).collect::<Vec<u32>>()
    );
    assert_eq!(
        publish(vec![900, 4_000, 77], Some(30)).await,
        taken,
        "the same request sent again would hand out the same prekeys twice"
    );
    assert_eq!(
        publish(vec![5, 3], Some(4_000)).await,
        Ok((2, 4_001)),
        "the mark moves even when every id is below it"
    );
    assert_eq!(publish(vec![5, 3], Some(4_000)).await, taken);
    assert_eq!(publish(vec![4_001], None).await, taken);
    assert_eq!(
        publish(vec![4_002, 4_003], None).await,
        Ok((4, 4_003)),
        "an older client goes on above the mark"
    );
    assert_eq!(publish(Vec::new(), Some(1)).await, Ok((4, 4_003)));
    assert_eq!(
        publish(vec![E2EE_PREKEY_ID_MAX], Some(4_003)).await,
        Ok((5, E2EE_PREKEY_ID_MAX))
    );
    assert_eq!(
        publish(vec![6], Some(E2EE_PREKEY_ID_MAX)).await,
        taken,
        "a mark that cannot move any more accepts nothing"
    );
}

#[tokio::test]
async fn a_new_identity_or_signing_key_wipes_the_device_list_and_forget_removes_everything() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        e2ee_keys::publish(pool, ALICE, KEY_A, None, NOW)
            .await
            .expect("same"),
        PublishOutcome::Unchanged
    );
    assert_eq!(
        e2ee_keys::publish(pool, ALICE, KEY_A, Some(KEY_B), NOW)
            .await
            .expect("signing"),
        PublishOutcome::Replaced
    );
    e2ee_devices::publish_list(pool, ALICE, &list(1, 'a'), &[device(PHONE, 1)])
        .await
        .expect("list");
    assert_eq!(
        e2ee_keys::publish(pool, ALICE, KEY_A, None, NOW + 1)
            .await
            .expect("legacy republish"),
        PublishOutcome::Unchanged
    );
    assert_eq!(
        e2ee_keys::get(pool, ALICE)
            .await
            .expect("get")
            .and_then(|key| key.signing_key_jwk)
            .as_deref(),
        Some(KEY_B)
    );
    assert!(e2ee_devices::device_list(pool, ALICE)
        .await
        .expect("list")
        .is_some());
    assert_eq!(
        e2ee_keys::publish(pool, ALICE, KEY_B, None, NOW + 2)
            .await
            .expect("new identity"),
        PublishOutcome::Replaced
    );
    let replaced = e2ee_keys::get(pool, ALICE)
        .await
        .expect("get")
        .expect("key");
    assert_eq!(replaced.signing_key_jwk, None);
    assert_eq!(
        e2ee_devices::device_list(pool, ALICE).await.expect("list"),
        None
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM e2ee_devices").await, 0);
    e2ee_keys::publish(pool, ALICE, KEY_B, Some(KEY_A), NOW + 3)
        .await
        .expect("signing");
    e2ee_devices::publish_list(pool, ALICE, &list(1, 'a'), &[device(PHONE, 1)])
        .await
        .expect("list");
    e2ee_devices::publish_prekeys(
        pool,
        ALICE,
        PHONE,
        Some(&signed_prekey(1)),
        &one_time(1..=2),
        None,
        NOW,
    )
    .await
    .expect("prekeys")
    .expect("stored");
    let mut tx = pool.begin().await.expect("tx");
    e2ee_keys::forget(&mut tx, ALICE).await.expect("forget");
    tx.commit().await.expect("commit");
    for table in [
        "user_e2ee_keys",
        "e2ee_device_lists",
        "e2ee_devices",
        "e2ee_signed_prekeys",
        "e2ee_one_time_prekeys",
    ] {
        assert_eq!(
            count(pool, &format!("SELECT COUNT(*) FROM {table}")).await,
            0,
            "{table}"
        );
    }
}

#[tokio::test]
async fn version_3_envelopes_round_trip_through_dm_messages_and_vanish_on_delete() {
    let db = seeded().await;
    let pool = &db.pool;
    let (dm_id, _) = dms::open_secret(pool, ChannelId::from_u64(70), ALICE, BOB)
        .await
        .expect("secret dm");
    let sealed = EncryptedPayload {
        ciphertext: rcord_proto::e2ee::encode_base64url(&[3u8; 48]),
        nonce: rcord_proto::e2ee::encode_base64url(&[4u8; 12]),
        sender_key_id: "00112233445566aa".into(),
        v: Some(3),
        sender_device_id: Some(PHONE.into()),
        keys: Some(vec![DeviceKeyEntry {
            device_id: LAPTOP.into(),
            header: "AwA".into(),
            key: "Kw".into(),
        }]),
    };
    let legacy = EncryptedPayload {
        v: None,
        sender_device_id: None,
        keys: None,
        ..sealed.clone()
    };
    for (id, payload) in [(80u64, &sealed), (81, &legacy)] {
        let message = DmMessage {
            encrypted: Some(Box::new(payload.clone())),
            ..DmMessage::plain(MessageId::from_u64(id), dm_id, ALICE, "")
        };
        assert!(dms::create_message(
            pool,
            &NewDmMessage {
                message: &message,
                attachment_ids: &[]
            }
        )
        .await
        .expect("create"));
        let read = dms::get_message(pool, message.id)
            .await
            .expect("get")
            .expect("message");
        assert_eq!(read.encrypted.as_deref(), Some(payload));
    }
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages WHERE e2ee_envelope IS NOT NULL"
        )
        .await,
        1
    );
    let stored = dms::get_message(pool, MessageId::from_u64(80))
        .await
        .expect("get")
        .expect("message");
    dms::soft_delete_message(pool, &stored)
        .await
        .expect("delete");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages WHERE e2ee_envelope IS NOT NULL"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages WHERE id = 80 AND ciphertext IS NULL AND deleted = 1"
        )
        .await,
        1
    );
}
