use super::emails::{self, Confirmation};
use super::passkeys::{self, Challenge, CounterUpdate, NewPasskey, Registration};
use super::qr_logins::{self, NewQrLogin, QrState};
use super::users::{self, UsernameChange};
use super::{export, instance, sessions};
use crate::Db;
use rcord_proto::ids::{SessionId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0055: &str =
    "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'hash-a');
     INSERT INTO users (id, username, username_canonical, password_hash) VALUES (2, 'bob', 'bob', 'hash-b');
     INSERT INTO users (id, username, username_canonical, password_hash) VALUES (3, 'carol', 'carol', 'hash-c');
     INSERT INTO user_notes (owner_id, target_id, note, updated_at) VALUES (1, 2, 'Joue au poker le vendredi', 10);";

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const NOW: i64 = 1_800_000_000;

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j55a-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0055(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 55)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0055");
    sqlx::raw_sql(ROWS_AT_0055)
        .execute(&old_pool)
        .await
        .expect("rows at 0055");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0056 on a 0055 database")
}

async fn refused(pool: &SqlitePool, sql: &str) -> bool {
    sqlx::query(sql).execute(pool).await.is_err()
}

async fn open_session(pool: &SqlitePool, id: u64, user: UserId) {
    let token = format!("token-{id}");
    sessions::insert(
        pool,
        &sessions::NewSession {
            id: SessionId::from_u64(id),
            token: &token,
            user_id: user,
            user_agent: Some("Mozilla/5.0"),
            ip_addr: Some("198.51.100.0/24"),
            created_at: NOW,
            expires_at: i64::MAX / 2,
            access_expires_at: None,
        },
    )
    .await
    .expect("session");
}

async fn live_sessions(pool: &SqlitePool, user: UserId) -> i64 {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sessions WHERE user_id = ? AND revoked = 0")
        .bind(user.as_u64() as i64)
        .fetch_one(pool)
        .await
        .expect("count")
}

#[tokio::test]
async fn migration_0056_keeps_accounts_and_notes_and_bounds_the_new_tables() {
    let directory = scratch("migration");
    let db = migrated_from_0055(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 60);
    let state = emails::state(pool, ALICE).await.expect("state");
    assert_eq!(state, emails::EmailState::default());
    let note = super::notes::get(pool, ALICE, BOB).await.expect("note");
    assert_eq!(note.as_deref(), Some("Joue au poker le vendredi"));
    assert!(refused(pool, "UPDATE users SET email = 'a' WHERE id = 1").await);
    sqlx::query("UPDATE users SET email = 'alice@exemple.fr' WHERE id = 1")
        .execute(pool)
        .await
        .expect("email");
    assert!(
        refused(
            pool,
            "UPDATE users SET email = 'alice@exemple.fr' WHERE id = 2"
        )
        .await
    );
    assert!(
        refused(
            pool,
            "INSERT INTO account_tokens (token_hash, user_id, purpose, email, created_at, expires_at)
             VALUES ('h', 1, 'login', 'a@b.fr', 0, 1)"
        )
        .await
    );
    assert!(
        refused(
            pool,
            "INSERT INTO user_passkeys (id, user_id, credential_id, public_key_cbor, algorithm, label, created_at)
             VALUES (1, 1, X'01', X'02', -35, 'clé', 0)"
        )
        .await
    );
    assert!(
        refused(
            pool,
            "INSERT INTO qr_logins (id, qr_hash, poll_hash, state, created_at, expires_at)
             VALUES (1, 'q', 'p', 'stolen', 0, 1)"
        )
        .await
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn an_email_is_pending_until_its_single_use_link_is_confirmed() {
    let directory = scratch("email");
    let db = migrated_from_0055(&directory).await;
    let pool = &db.pool;
    assert!(emails::request_change(
        pool,
        ALICE,
        "alice@exemple.fr",
        "verify-1",
        NOW,
        NOW + 1_800
    )
    .await
    .expect("request"));
    let pending = emails::state(pool, ALICE).await.expect("state");
    assert_eq!(pending.email, None);
    assert_eq!(pending.pending.as_deref(), Some("alice@exemple.fr"));
    assert_eq!(
        emails::confirm(pool, "verify-1", NOW + 1_800)
            .await
            .expect("expired"),
        Confirmation::Invalid
    );
    assert_eq!(
        emails::confirm(pool, "verify-1", NOW + 60)
            .await
            .expect("confirm"),
        Confirmation::Confirmed {
            user_id: ALICE,
            email: "alice@exemple.fr".into(),
            previous: None,
        }
    );
    assert_eq!(
        emails::confirm(pool, "verify-1", NOW + 61)
            .await
            .expect("replay"),
        Confirmation::Invalid
    );
    let verified = emails::state(pool, ALICE).await.expect("state");
    assert_eq!(verified.email.as_deref(), Some("alice@exemple.fr"));
    assert_eq!(verified.verified_at, Some(NOW + 60));
    assert_eq!(verified.pending, None);
    assert!(emails::taken_by_other(pool, "alice@exemple.fr", BOB)
        .await
        .expect("taken"));
    assert!(!emails::taken_by_other(pool, "alice@exemple.fr", ALICE)
        .await
        .expect("own"));
    assert!(emails::request_change(
        pool,
        ALICE,
        "alice@nouveau.fr",
        "verify-2",
        NOW,
        NOW + 1_800
    )
    .await
    .expect("change"));
    assert_eq!(
        emails::state(pool, ALICE)
            .await
            .expect("state")
            .email
            .as_deref(),
        Some("alice@exemple.fr")
    );
    assert!(
        emails::request_change(pool, BOB, "alice@nouveau.fr", "verify-3", NOW, NOW + 1_800)
            .await
            .expect("bob")
    );
    assert_eq!(
        emails::confirm(pool, "verify-2", NOW + 5)
            .await
            .expect("alice"),
        Confirmation::Confirmed {
            user_id: ALICE,
            email: "alice@nouveau.fr".into(),
            previous: Some("alice@exemple.fr".into()),
        }
    );
    assert_eq!(
        emails::confirm(pool, "verify-3", NOW + 6)
            .await
            .expect("bob"),
        Confirmation::Taken
    );
    assert_eq!(emails::state(pool, BOB).await.expect("bob").pending, None);
    assert_eq!(
        emails::remove(pool, ALICE)
            .await
            .expect("remove")
            .as_deref(),
        Some("alice@nouveau.fr")
    );
    assert_eq!(emails::state(pool, ALICE).await.expect("state").email, None);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn a_reset_is_single_use_and_revokes_every_session_at_once() {
    let directory = scratch("reset");
    let db = migrated_from_0055(&directory).await;
    let pool = &db.pool;
    assert!(
        emails::request_change(pool, ALICE, "alice@exemple.fr", "verify", NOW, NOW + 1_800)
            .await
            .expect("request")
    );
    assert!(matches!(
        emails::confirm(pool, "verify", NOW).await.expect("confirm"),
        Confirmation::Confirmed { .. }
    ));
    assert!(
        emails::request_change(pool, BOB, "bob@exemple.fr", "verify-bob", NOW, NOW + 1_800)
            .await
            .expect("bob")
    );
    assert_eq!(
        emails::reset_owner(pool, "alice@exemple.fr")
            .await
            .expect("owner"),
        Some(ALICE)
    );
    assert_eq!(
        emails::reset_owner(pool, "bob@exemple.fr")
            .await
            .expect("pending"),
        None
    );
    assert_eq!(
        emails::reset_owner(pool, "inconnu@exemple.fr")
            .await
            .expect("unknown"),
        None
    );
    open_session(pool, 100, ALICE).await;
    open_session(pool, 101, ALICE).await;
    open_session(pool, 102, BOB).await;
    sqlx::query(
        "INSERT INTO login_devices (token_hash, user_id, created_at, last_used_at) VALUES (?, 1, 0, 0)",
    )
    .bind("d".repeat(64))
    .execute(pool)
    .await
    .expect("device");
    emails::issue_reset(
        pool,
        ALICE,
        "alice@exemple.fr",
        "reset-old",
        NOW,
        NOW + 1_200,
    )
    .await
    .expect("first reset");
    emails::issue_reset(pool, ALICE, "alice@exemple.fr", "reset", NOW, NOW + 1_200)
        .await
        .expect("second reset");
    assert_eq!(
        emails::reset_password(pool, "reset-old", "new-hash", NOW + 1)
            .await
            .expect("old"),
        None
    );
    assert_eq!(
        emails::reset_password(pool, "reset", "new-hash", NOW + 1_200)
            .await
            .expect("expired"),
        None
    );
    assert_eq!(
        emails::reset_target(pool, "reset", NOW + 2)
            .await
            .expect("target"),
        Some((ALICE, "alice".into()))
    );
    let reset = emails::reset_password(pool, "reset", "new-hash", NOW + 2)
        .await
        .expect("reset")
        .expect("applied");
    assert_eq!(reset.user_id, ALICE);
    assert_eq!(reset.revoked_sessions, 2);
    assert_eq!(live_sessions(pool, ALICE).await, 0);
    assert_eq!(live_sessions(pool, BOB).await, 1);
    assert_eq!(
        users::password_hash(pool, ALICE)
            .await
            .expect("hash")
            .as_deref(),
        Some("new-hash")
    );
    let devices =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM login_devices WHERE user_id = 1")
            .fetch_one(pool)
            .await
            .expect("devices");
    assert_eq!(devices, 0);
    assert_eq!(
        emails::reset_password(pool, "reset", "other-hash", NOW + 3)
            .await
            .expect("replay"),
        None
    );
    emails::issue_reset(
        pool,
        ALICE,
        "alice@exemple.fr",
        "stale",
        NOW - 5_000,
        NOW - 1,
    )
    .await
    .expect("stale");
    assert_eq!(emails::purge(pool, NOW).await.expect("purge"), 1);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn usernames_change_once_per_cooldown_and_stay_canonically_unique() {
    let directory = scratch("username");
    let db = migrated_from_0055(&directory).await;
    let pool = &db.pool;
    let week = 7 * 86_400;
    assert_eq!(
        users::change_username(pool, ALICE, "Alice", NOW, week)
            .await
            .expect("case"),
        UsernameChange::Changed { changed_at: NOW }
    );
    assert_eq!(
        users::change_username(pool, ALICE, "alice2", NOW + 10, week)
            .await
            .expect("cooldown"),
        UsernameChange::Cooldown {
            next_change_at: NOW + week
        }
    );
    assert_eq!(
        users::change_username(pool, BOB, "\u{FF41}LICE", NOW, week)
            .await
            .expect("homograph"),
        UsernameChange::Taken
    );
    assert_eq!(
        users::change_username(pool, BOB, "CAROL", NOW, week)
            .await
            .expect("taken"),
        UsernameChange::Taken
    );
    assert_eq!(
        users::change_username(pool, BOB, "robert", NOW, week)
            .await
            .expect("bob"),
        UsernameChange::Changed { changed_at: NOW }
    );
    assert_eq!(
        users::change_username(pool, ALICE, "alicia", NOW + week, week)
            .await
            .expect("later"),
        UsernameChange::Changed {
            changed_at: NOW + week
        }
    );
    let alice = users::find_by_id(pool, ALICE)
        .await
        .expect("find")
        .expect("alice");
    assert_eq!(alice.username, "alicia");
    assert!(!users::canonical_taken(pool, "bob").await.expect("released"));
    assert_eq!(
        users::change_username(pool, UserId::from_u64(99), "fantome", NOW, week)
            .await
            .expect("unknown"),
        UsernameChange::Unknown
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

fn new_passkey(id: i64, user: UserId, credential: &[u8]) -> NewPasskey<'_> {
    NewPasskey {
        id,
        user_id: user,
        credential_id: credential,
        public_key_cbor: b"cose",
        algorithm: -7,
        sign_count: 0,
        transports: &[],
        label: "Windows Hello",
        now: NOW,
    }
}

#[tokio::test]
async fn passkeys_are_capped_counted_and_their_challenges_are_single_use() {
    let directory = scratch("passkeys");
    let db = migrated_from_0055(&directory).await;
    let pool = &db.pool;
    let credentials: Vec<Vec<u8>> = (0u8..11).map(|index| vec![index; 16]).collect();
    for (index, credential) in credentials.iter().take(10).enumerate() {
        assert_eq!(
            passkeys::insert(pool, new_passkey(index as i64 + 1, ALICE, credential))
                .await
                .expect("insert"),
            Registration::Stored
        );
    }
    assert_eq!(
        passkeys::insert(pool, new_passkey(50, ALICE, &credentials[10]))
            .await
            .expect("limit"),
        Registration::Limit
    );
    assert_eq!(
        passkeys::insert(pool, new_passkey(51, BOB, &credentials[0]))
            .await
            .expect("dup"),
        Registration::Duplicate
    );
    assert_eq!(passkeys::count(pool, ALICE).await.expect("count"), 10);
    let found = passkeys::by_credential(pool, &credentials[3])
        .await
        .expect("find")
        .expect("found");
    assert_eq!(found.user_id, ALICE);
    assert_eq!(
        passkeys::record_use(pool, found.id, 0, NOW)
            .await
            .expect("zero"),
        CounterUpdate::Updated
    );
    assert_eq!(
        passkeys::record_use(pool, found.id, 5, NOW)
            .await
            .expect("five"),
        CounterUpdate::Updated
    );
    assert_eq!(
        passkeys::record_use(pool, found.id, 5, NOW)
            .await
            .expect("same"),
        CounterUpdate::Cloned
    );
    assert_eq!(
        passkeys::record_use(pool, found.id, 2, NOW)
            .await
            .expect("back"),
        CounterUpdate::Cloned
    );
    assert_eq!(
        passkeys::record_use(pool, found.id, 6, NOW)
            .await
            .expect("six"),
        CounterUpdate::Updated
    );
    assert_eq!(
        passkeys::remove(pool, BOB, found.id)
            .await
            .expect("not bob"),
        None
    );
    assert_eq!(
        passkeys::remove(pool, ALICE, found.id)
            .await
            .expect("alice")
            .as_deref(),
        Some("Windows Hello")
    );
    let owner = Challenge {
        user_id: Some(ALICE),
        session_id: Some(SessionId::from_u64(7)),
    };
    passkeys::open_challenge(pool, "chal", passkeys::REGISTER, owner, NOW, NOW + 300)
        .await
        .expect("open");
    assert_eq!(
        passkeys::take_challenge(pool, "chal", passkeys::LOGIN, NOW)
            .await
            .expect("purpose"),
        None
    );
    assert_eq!(
        passkeys::take_challenge(pool, "chal", passkeys::REGISTER, NOW + 1)
            .await
            .expect("take"),
        Some(owner)
    );
    assert_eq!(
        passkeys::take_challenge(pool, "chal", passkeys::REGISTER, NOW + 2)
            .await
            .expect("replay"),
        None
    );
    passkeys::open_challenge(
        pool,
        "late",
        passkeys::LOGIN,
        Challenge {
            user_id: None,
            session_id: None,
        },
        NOW,
        NOW + 300,
    )
    .await
    .expect("open");
    assert_eq!(
        passkeys::take_challenge(pool, "late", passkeys::LOGIN, NOW + 300)
            .await
            .expect("expired"),
        None
    );
    assert_eq!(passkeys::purge(pool, NOW + 300).await.expect("purge"), 1);
    let exported = export::head(pool, ALICE, SessionId::from_u64(1), NOW)
        .await
        .expect("export")
        .expect("alice");
    assert_eq!(exported.account.passkeys.len(), 9);
    assert!(exported
        .notes
        .iter()
        .any(|note| note.note == "Joue au poker le vendredi"));
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn a_qr_login_is_scanned_by_one_account_approved_once_and_delivered_once() {
    let directory = scratch("qr");
    let db = migrated_from_0055(&directory).await;
    let pool = &db.pool;
    qr_logins::insert(
        pool,
        NewQrLogin {
            id: 500,
            qr_hash: "qr",
            poll_hash: "poll",
            requester_ip: Some("203.0.113.0/24"),
            requester_agent: Some("Firefox"),
            now: NOW,
            expires_at: NOW + 120,
        },
    )
    .await
    .expect("insert");
    let polled = qr_logins::poll(pool, 500, "poll", NOW)
        .await
        .expect("poll")
        .expect("row");
    assert_eq!(polled.state, QrState::Pending);
    assert_eq!(
        qr_logins::poll(pool, 500, "wrong", NOW)
            .await
            .expect("wrong"),
        None
    );
    assert_eq!(
        qr_logins::claim(pool, 500, ALICE, NOW, NOW + 60)
            .await
            .expect("unscanned"),
        None
    );
    let scanned = qr_logins::scan(pool, "qr", ALICE, NOW + 1)
        .await
        .expect("scan")
        .expect("row");
    assert_eq!(scanned.requester_ip.as_deref(), Some("203.0.113.0/24"));
    assert!(qr_logins::scan(pool, "qr", ALICE, NOW + 2)
        .await
        .expect("again")
        .is_some());
    assert!(qr_logins::scan(pool, "qr", BOB, NOW + 2)
        .await
        .expect("bob")
        .is_none());
    assert_eq!(
        qr_logins::poll(pool, 500, "poll", NOW + 2)
            .await
            .expect("poll")
            .expect("row")
            .state,
        QrState::Scanned
    );
    assert_eq!(
        qr_logins::claim(pool, 500, BOB, NOW + 3, NOW + 63)
            .await
            .expect("bob"),
        None
    );
    assert!(qr_logins::claim(pool, 500, ALICE, NOW + 3, NOW + 63)
        .await
        .expect("claim")
        .is_some());
    assert_eq!(
        qr_logins::claim(pool, 500, ALICE, NOW + 3, NOW + 63)
            .await
            .expect("replay"),
        None
    );
    open_session(pool, 900, ALICE).await;
    qr_logins::attach_session(pool, 500, SessionId::from_u64(900))
        .await
        .expect("attach");
    let delivered = qr_logins::poll(pool, 500, "poll", NOW + 4)
        .await
        .expect("poll")
        .expect("row");
    assert_eq!(delivered.state, QrState::Approved);
    assert_eq!(delivered.session_id, Some(SessionId::from_u64(900)));
    let again = qr_logins::poll(pool, 500, "poll", NOW + 5)
        .await
        .expect("poll")
        .expect("row");
    assert_eq!(again.state, QrState::Consumed);
    assert_eq!(again.session_id, None);
    qr_logins::insert(
        pool,
        NewQrLogin {
            id: 501,
            qr_hash: "qr-2",
            poll_hash: "poll-2",
            requester_ip: None,
            requester_agent: None,
            now: NOW,
            expires_at: NOW + 120,
        },
    )
    .await
    .expect("insert");
    assert!(!qr_logins::cancel_by_requester(pool, 501, "poll", NOW)
        .await
        .expect("wrong"));
    assert!(qr_logins::cancel_by_requester(pool, 501, "poll-2", NOW)
        .await
        .expect("cancel"));
    assert!(qr_logins::scan(pool, "qr-2", ALICE, NOW)
        .await
        .expect("cancelled")
        .is_none());
    qr_logins::insert(
        pool,
        NewQrLogin {
            id: 502,
            qr_hash: "qr-3",
            poll_hash: "poll-3",
            requester_ip: None,
            requester_agent: None,
            now: NOW,
            expires_at: NOW + 120,
        },
    )
    .await
    .expect("insert");
    assert!(qr_logins::scan(pool, "qr-3", CAROL, NOW + 120)
        .await
        .expect("expired")
        .is_none());
    assert!(qr_logins::scan(pool, "qr-3", CAROL, NOW + 1)
        .await
        .expect("scan")
        .is_some());
    assert!(qr_logins::claim(pool, 502, CAROL, NOW + 2, NOW + 62)
        .await
        .expect("claim")
        .is_some());
    open_session(pool, 901, CAROL).await;
    qr_logins::attach_session(pool, 502, SessionId::from_u64(901))
        .await
        .expect("attach");
    assert_eq!(
        qr_logins::revoke_expired(pool, NOW + 61)
            .await
            .expect("early"),
        0
    );
    assert_eq!(qr_logins::purge(pool, NOW + 200).await.expect("kept"), 2);
    assert_eq!(
        qr_logins::revoke_expired(pool, NOW + 62)
            .await
            .expect("revoke"),
        1
    );
    assert_eq!(live_sessions(pool, CAROL).await, 0);
    assert_eq!(qr_logins::purge(pool, NOW + 200).await.expect("purge"), 1);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn deleting_an_account_forgets_its_address_passkeys_and_tokens() {
    let directory = scratch("delete");
    let db = migrated_from_0055(&directory).await;
    let pool = &db.pool;
    assert!(
        emails::request_change(pool, BOB, "bob@exemple.fr", "verify", NOW, NOW + 1_800)
            .await
            .expect("request")
    );
    assert!(matches!(
        emails::confirm(pool, "verify", NOW).await.expect("confirm"),
        Confirmation::Confirmed { .. }
    ));
    emails::issue_reset(pool, BOB, "bob@exemple.fr", "reset", NOW, NOW + 1_200)
        .await
        .expect("reset");
    passkeys::insert(pool, new_passkey(1, BOB, b"bob-key"))
        .await
        .expect("passkey");
    let deleted = instance::delete_account(pool, BOB, "deleted-user-2", "Compte supprimé", NOW)
        .await
        .expect("delete");
    assert!(matches!(deleted, instance::AccountDeletion::Deleted(_)));
    let left = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT email, pending_email FROM users WHERE id = 2",
    )
    .fetch_one(pool)
    .await
    .expect("row");
    assert_eq!(left, (None, None));
    assert_eq!(passkeys::count(pool, BOB).await.expect("count"), 0);
    let tokens =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM account_tokens WHERE user_id = 2")
            .fetch_one(pool)
            .await
            .expect("tokens");
    assert_eq!(tokens, 0);
    assert_eq!(
        emails::reset_owner(pool, "bob@exemple.fr")
            .await
            .expect("owner"),
        None
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}
