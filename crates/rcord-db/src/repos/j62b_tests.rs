use super::{channels, dms};
use crate::Db;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::rest::Channel;
use sqlx::migrate::Migrator;
use sqlx::SqlitePool;
use std::borrow::Cow;

const BOB: UserId = UserId::from_u64(2);
const GENERAL: ChannelId = ChannelId::from_u64(20);
const LOBBY: ChannelId = ChannelId::from_u64(21);
const PRIVATE: ChannelId = ChannelId::from_u64(300);
const NOTES: ChannelId = ChannelId::from_u64(301);

static ALL: Migrator = sqlx::migrate!("./migrations");

const ROWS: &str =
    "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
     INSERT INTO users (id, username, username_canonical, password_hash) VALUES (2, 'bob', 'bob', 'h');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 2);
     INSERT INTO channels (id, guild_id, name, kind, position, topic) VALUES (20, 10, 'general', 'text', 0, 'accueil');
     INSERT INTO channels (id, guild_id, name, kind, position, user_limit) VALUES (21, 10, 'Vocal', 'voice', 1, 7);
     INSERT INTO dm_channels (id, is_group) VALUES (300, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 2);
     INSERT INTO dm_channels (id, is_group, saved_notes, owner_id) VALUES (301, 0, 1, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (301, 1);";

async fn channel(pool: &SqlitePool, id: ChannelId) -> Channel {
    channels::get(pool, id)
        .await
        .expect("read")
        .expect("channel")
}

async fn private_choice(pool: &SqlitePool, id: ChannelId) -> bool {
    dms::get(pool, id)
        .await
        .expect("read")
        .expect("conversation")
        .call_encrypted
}

#[tokio::test]
async fn migration_0072_leaves_every_call_unencrypted_and_touches_nothing_else() {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .expect("memory");
    let before = Migrator {
        migrations: Cow::Owned(
            ALL.iter()
                .filter(|migration| migration.version <= 71)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&pool).await.expect("schema 0071");
    sqlx::raw_sql(ROWS)
        .execute(&pool)
        .await
        .expect("rows at 0071");
    ALL.run(&pool).await.expect("migration 0072");
    let general = channel(&pool, GENERAL).await;
    let lobby = channel(&pool, LOBBY).await;
    assert_eq!(
        (general.topic.as_str(), general.voice_encrypted),
        ("accueil", false)
    );
    assert_eq!((lobby.user_limit, lobby.voice_encrypted), (7, false));
    assert!(!private_choice(&pool, PRIVATE).await);
    assert_eq!(dms::list_for_user(&pool, BOB).await.expect("list").len(), 1);
    for wrong in [
        "UPDATE channels SET voice_encrypted = 2 WHERE id = 21",
        "UPDATE dm_channels SET call_encrypted = 2 WHERE id = 300",
        "UPDATE channels SET voice_encrypted = NULL WHERE id = 21",
    ] {
        assert!(
            sqlx::raw_sql(wrong).execute(&pool).await.is_err(),
            "{wrong}"
        );
    }
}

#[tokio::test]
async fn the_choice_of_a_channel_and_of_a_conversation_is_kept_and_taken_back() {
    let pool = Db::connect("sqlite::memory:").await.expect("database").pool;
    sqlx::raw_sql(ROWS).execute(&pool).await.expect("rows");
    for wanted in [true, false] {
        let changed = Channel {
            voice_encrypted: wanted,
            ..channel(&pool, LOBBY).await
        };
        assert!(channels::update(&pool, &changed).await.expect("update"));
        assert_eq!(channel(&pool, LOBBY).await, changed);
        assert!(!channel(&pool, GENERAL).await.voice_encrypted);
        assert!(dms::encrypt_calls(&pool, PRIVATE, wanted)
            .await
            .expect("update"));
        assert_eq!(private_choice(&pool, PRIVATE).await, wanted);
    }
    assert!(!dms::encrypt_calls(&pool, NOTES, true).await.expect("notes"));
    assert!(!private_choice(&pool, NOTES).await);
}
