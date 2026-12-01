use super::{export, instance, keybinds};
use crate::Db;
use rcord_proto::ids::{SessionId, UserId};
use rcord_proto::voice_pro::{Keybind, KeybindAction};

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');";

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

fn mute(id: &str, combo: &str) -> Keybind {
    Keybind {
        id: id.to_string(),
        action: KeybindAction::ToggleMute,
        combo: combo.to_string(),
        enabled: true,
        global: false,
        sound: None,
    }
}

#[tokio::test]
async fn migration_0039_stores_one_bounded_keybind_list_per_user() {
    let db = seeded().await;
    assert_eq!(crate::pool::latest_migration(), 45);
    let pool = &db.pool;
    let empty = keybinds::get(pool, ALICE).await.expect("empty");
    assert!(empty.keybinds.is_empty());
    assert_eq!(empty.updated_at, None);
    let first = keybinds::replace(pool, ALICE, &[mute("m", "Ctrl+M")], 100)
        .await
        .expect("first");
    assert_eq!(first.keybinds, vec![mute("m", "Ctrl+M")]);
    assert_eq!(first.updated_at, Some(100));
    let second = keybinds::replace(pool, ALICE, &[mute("m", "F8"), mute("n", "F9")], 100)
        .await
        .expect("second");
    assert_eq!(second.keybinds.len(), 2);
    assert_eq!(
        second.updated_at,
        Some(101),
        "updated_at always moves forward"
    );
    assert!(keybinds::get(pool, BOB)
        .await
        .expect("bob")
        .keybinds
        .is_empty());
    let refused = sqlx::query(
        "INSERT INTO user_keybinds (user_id, payload, updated_at) VALUES (2, '{\"id\":1}', 1)",
    )
    .execute(pool)
    .await;
    assert!(refused.is_err(), "only a JSON array is stored");
}

#[tokio::test]
async fn keybinds_are_exported_and_erased_with_the_account() {
    let db = seeded().await;
    let pool = &db.pool;
    keybinds::replace(pool, ALICE, &[mute("m", "Ctrl+M")], 10)
        .await
        .expect("saved");
    let exported = export::head(pool, ALICE, SessionId::from_u64(9), 20)
        .await
        .expect("export")
        .expect("account");
    assert_eq!(exported.keybinds, vec![mute("m", "Ctrl+M")]);
    instance::delete_account(pool, ALICE, "deleted-1", "Compte supprimé", 30)
        .await
        .expect("deleted");
    let left: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM user_keybinds")
        .fetch_one(pool)
        .await
        .expect("count");
    assert_eq!(left.0, 0);
}
