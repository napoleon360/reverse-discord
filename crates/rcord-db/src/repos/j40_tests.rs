use super::preferences::{self, SettingsUpdate, UpdateOutcome};
use super::{dms, inbox};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::preferences::{
    NotificationLevel, NotificationScope, NotificationSetting, NotificationTarget,
};

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const HQ: GuildId = GuildId::from_u64(10);
const LAB: GuildId = GuildId::from_u64(11);
const DIRECT: ChannelId = ChannelId::from_u64(40);
const NOTES: ChannelId = ChannelId::from_u64(41);

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'HQ', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (11, 'Lab', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (11, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (11, 2);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (21, 11, 'bench', 'text', 0);
     INSERT INTO dm_channels (id, is_group) VALUES (40, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (40, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (40, 2);
     INSERT INTO dm_channels (id, is_group) VALUES (41, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (41, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (41, 3);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (90, 20, 2, 'salut <@1>');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (91, 21, 2, 'banc <@1>');
     INSERT INTO message_mentions (message_id, user_id) VALUES (90, 1);
     INSERT INTO message_mentions (message_id, user_id) VALUES (91, 1);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (95, 40, 2, 'coucou');";

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

fn mute(scope: NotificationScope, id: Option<u64>, until: Option<i64>) -> NotificationSetting {
    NotificationSetting {
        scope,
        scope_id: id.map(Snowflake::from_u64),
        level: NotificationLevel::Mentions,
        muted_until: until,
        suppress_everyone: false,
    }
}

async fn store(db: &Db, user: UserId, settings: &[NotificationSetting]) {
    let outcome = preferences::update(
        &db.pool,
        user,
        SettingsUpdate {
            ui: None,
            notifications: settings,
            reset: &[],
            now: 100,
        },
    )
    .await
    .expect("update");
    assert_eq!(outcome, UpdateOutcome::Applied);
}

#[tokio::test]
async fn migration_0040_keeps_dm_mutes_for_recipients_and_expires_them() {
    let db = seeded().await;
    assert_eq!(crate::pool::latest_migration(), 53);
    let pool = &db.pool;
    store(
        &db,
        ALICE,
        &[
            mute(NotificationScope::Dm, Some(40), Some(1_000)),
            mute(NotificationScope::Guild, Some(10), Some(5_000)),
            mute(NotificationScope::Channel, Some(20), Some(900)),
        ],
    )
    .await;
    store(
        &db,
        BOB,
        &[mute(NotificationScope::Dm, Some(41), Some(1_000))],
    )
    .await;
    let alice = preferences::notifications(pool, ALICE)
        .await
        .expect("alice");
    assert_eq!(
        alice.iter().map(|entry| entry.scope).collect::<Vec<_>>(),
        vec![
            NotificationScope::Guild,
            NotificationScope::Channel,
            NotificationScope::Dm
        ]
    );
    assert_eq!(alice[2].scope_id, Some(DIRECT));
    assert!(
        preferences::notifications(pool, BOB)
            .await
            .expect("bob")
            .is_empty(),
        "a dm row for a conversation outside the user stays hidden"
    );
    let refused = sqlx::query(
        "INSERT INTO user_notification_settings (user_id, scope_type, scope_id, level)
         VALUES (1, 'thread', 5, 'all')",
    )
    .execute(pool)
    .await;
    assert!(refused.is_err());
    let muted = preferences::muted_scopes(pool, ALICE, 950)
        .await
        .expect("muted");
    assert!(muted.contains(&(NotificationScope::Dm, 40)));
    assert!(muted.contains(&(NotificationScope::Guild, 10)));
    assert!(!muted.contains(&(NotificationScope::Channel, 20)));
    let woken = preferences::expire_mutes(pool, 1_000)
        .await
        .expect("expire");
    assert_eq!(woken, vec![ALICE, BOB]);
    let after = preferences::notifications(pool, ALICE)
        .await
        .expect("after");
    assert_eq!(after.len(), 3, "expired mutes keep their row");
    assert!(after
        .iter()
        .filter(|entry| entry.scope != NotificationScope::Guild)
        .all(|entry| entry.muted_until.is_none()));
    assert_eq!(
        after
            .iter()
            .find(|entry| entry.scope == NotificationScope::Guild)
            .and_then(|entry| entry.muted_until),
        Some(5_000)
    );
    assert!(preferences::expire_mutes(pool, 1_000)
        .await
        .expect("again")
        .is_empty());
    preferences::update(
        pool,
        ALICE,
        SettingsUpdate {
            ui: None,
            notifications: &[],
            reset: &[NotificationTarget {
                scope: NotificationScope::Dm,
                scope_id: Some(DIRECT),
            }],
            now: 100,
        },
    )
    .await
    .expect("reset");
    assert_eq!(
        preferences::notifications(pool, ALICE)
            .await
            .expect("reset")
            .len(),
        2
    );
}

#[tokio::test]
async fn closed_conversations_leave_the_list_until_a_new_message_or_a_reopening() {
    let db = seeded().await;
    let pool = &db.pool;
    let ids = |listed: Vec<rcord_proto::social::DmChannel>| {
        listed.into_iter().map(|dm| dm.id).collect::<Vec<_>>()
    };
    assert_eq!(
        ids(dms::list_open_for_user(pool, ALICE).await.expect("open")),
        vec![DIRECT, NOTES]
    );
    dms::close(pool, ALICE, DIRECT).await.expect("close");
    dms::close(pool, ALICE, NOTES).await.expect("close empty");
    assert!(dms::list_open_for_user(pool, ALICE)
        .await
        .expect("closed")
        .is_empty());
    assert_eq!(
        dms::list_for_user(pool, ALICE).await.expect("all").len(),
        2,
        "closing never removes a recipient"
    );
    assert!(dms::is_recipient(pool, DIRECT, ALICE)
        .await
        .expect("recipient"));
    assert_eq!(
        ids(dms::list_open_for_user(pool, BOB).await.expect("bob")),
        vec![DIRECT]
    );
    sqlx::query(
        "INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (96, 40, 2, 'encore')",
    )
    .execute(pool)
    .await
    .expect("new message");
    assert_eq!(
        ids(dms::list_open_for_user(pool, ALICE).await.expect("back")),
        vec![DIRECT]
    );
    assert!(dms::reopen(pool, ALICE, NOTES).await.expect("reopen"));
    assert!(!dms::reopen(pool, ALICE, NOTES).await.expect("twice"));
    dms::close(pool, ALICE, DIRECT).await.expect("close again");
    dms::close(pool, BOB, DIRECT).await.expect("bob closes too");
    assert_eq!(
        dms::reopen_for_everyone(pool, DIRECT).await.expect("ring"),
        2,
        "a ringing call reopens the conversation for every recipient"
    );
    assert_eq!(
        dms::list_open_for_user(pool, ALICE)
            .await
            .expect("all back")
            .len(),
        2
    );
}

#[tokio::test]
async fn mentions_narrow_to_one_guild_in_sql() {
    let db = seeded().await;
    let pool = &db.pool;
    let everywhere = inbox::channel_mentions(pool, ALICE, None, 10)
        .await
        .expect("everywhere");
    assert_eq!(everywhere.len(), 2);
    let here = inbox::channel_mentions_in(pool, ALICE, Some(HQ), None, 10)
        .await
        .expect("hq");
    assert_eq!(here.len(), 1);
    assert_eq!(here[0].guild_id, HQ);
    let lab = inbox::channel_mentions_in(pool, ALICE, Some(LAB), None, 10)
        .await
        .expect("lab");
    assert_eq!(lab.len(), 1);
    assert_eq!(lab[0].guild_id, LAB);
    assert!(inbox::channel_mentions_in(pool, CAROL, Some(HQ), None, 10)
        .await
        .expect("carol")
        .is_empty());
}
