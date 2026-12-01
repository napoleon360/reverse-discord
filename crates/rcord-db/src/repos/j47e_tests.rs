use super::preferences::{self, SettingsUpdate};
use crate::Db;
use rcord_proto::ids::UserId;
use rcord_proto::preferences::{AvatarMotion, Theme, UiPreferences, UiPreferencesPatch};

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');";

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

async fn save(db: &Db, user: UserId, ui: &UiPreferences, now: i64) {
    preferences::update(
        &db.pool,
        user,
        SettingsUpdate {
            ui: Some(ui),
            notifications: &[],
            reset: &[],
            now,
        },
    )
    .await
    .expect("saved");
}

#[tokio::test]
async fn the_avatar_motion_choice_follows_the_account_and_stays_unset_until_chosen() {
    let db = seeded().await;
    assert_eq!(
        preferences::ui(&db.pool, ALICE)
            .await
            .expect("default")
            .avatar_motion,
        None
    );

    let chosen = UiPreferencesPatch {
        avatar_motion: Some(AvatarMotion::Always),
        ..UiPreferencesPatch::default()
    }
    .apply_to(&UiPreferences::default());
    save(&db, ALICE, &chosen, 1_000).await;
    let read = preferences::ui(&db.pool, ALICE).await.expect("read");
    assert_eq!(read.avatar_motion, Some(AvatarMotion::Always));
    assert_eq!(read.updated_at, Some(1_000));

    let themed = UiPreferencesPatch {
        theme: Some(Theme::Light),
        ..UiPreferencesPatch::default()
    }
    .apply_to(&read);
    save(&db, ALICE, &themed, 2_000).await;
    let kept = preferences::ui(&db.pool, ALICE).await.expect("kept");
    assert_eq!(
        kept.avatar_motion,
        Some(AvatarMotion::Always),
        "an unrelated patch keeps the choice"
    );
    assert_eq!(kept.theme, Theme::Light);

    let back = UiPreferencesPatch {
        avatar_motion: Some(AvatarMotion::Hover),
        ..UiPreferencesPatch::default()
    }
    .apply_to(&kept);
    save(&db, ALICE, &back, 3_000).await;
    assert_eq!(
        preferences::ui(&db.pool, ALICE)
            .await
            .expect("hover")
            .avatar_motion,
        Some(AvatarMotion::Hover)
    );
    assert_eq!(
        preferences::ui(&db.pool, BOB)
            .await
            .expect("bob")
            .avatar_motion,
        None,
        "the choice belongs to one account"
    );
}

#[tokio::test]
async fn the_database_refuses_an_unknown_avatar_motion() {
    let db = seeded().await;
    save(&db, ALICE, &UiPreferences::default(), 1_000).await;
    let refused =
        sqlx::query("UPDATE user_ui_preferences SET avatar_motion = 'sometimes' WHERE user_id = 1")
            .execute(&db.pool)
            .await;
    assert!(
        refused.is_err(),
        "the CHECK constraint keeps the column clean"
    );
    assert_eq!(AvatarMotion::parse("always"), Some(AvatarMotion::Always));
    assert_eq!(AvatarMotion::parse("sometimes"), None);
    let json = serde_json::to_value(UiPreferences {
        avatar_motion: Some(AvatarMotion::Always),
        ..UiPreferences::default()
    })
    .expect("json");
    assert_eq!(json["avatar_motion"], "always");
    assert!(serde_json::to_value(UiPreferences::default())
        .expect("json")
        .get("avatar_motion")
        .is_none());
}
