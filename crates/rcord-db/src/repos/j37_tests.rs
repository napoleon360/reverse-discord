use super::chat::{self, FavoriteOutcome, StickerEdit, StickerOutcome, StoredFavorite};
use super::reactions::Board;
use super::{dms, messages};
use crate::Db;
use rcord_proto::chat::{
    sticker_url, ForwardSourceKind, ForwardedMessage, Sticker, StickerFormat, StickerId,
};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, UserId};

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const ARENA: GuildId = GuildId::from_u64(100);
const GENERAL: ChannelId = ChannelId::from_u64(200);
const DIRECT: ChannelId = ChannelId::from_u64(500);

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Arène', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'general', 'text', 0);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (300, 200, 1, 'un');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (301, 200, 2, 'deux');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (302, 200, 1, 'trois');
     INSERT INTO dm_channels (id, is_group) VALUES (500, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (500, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (500, 2);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (900, 500, 1, 'bonjour bob');
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (901, 500, 2, 'salut');";

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

fn sticker(id: u64, name: &str, format: StickerFormat) -> Sticker {
    let id = StickerId::from_u64(id);
    Sticker {
        id,
        guild_id: ARENA,
        name: name.into(),
        tags: "chat, joie".into(),
        format,
        width: 160,
        height: 160,
        size_bytes: 2048,
        creator_id: Some(ALICE),
        created_at: 1_900_000_000,
        url: sticker_url(id, format),
    }
}

#[tokio::test]
async fn migration_0037_creates_the_chat_tables() {
    let db = seeded().await;
    assert_eq!(crate::pool::latest_migration(), 89);
    let refused = sqlx::query(
        "INSERT INTO guild_stickers (id, guild_id, name, format, size_bytes, width, height, created_at)
         VALUES (1, 100, 'x', 'jpeg', 1, 1, 1, 1)",
    )
    .execute(&db.pool)
    .await;
    assert!(refused.is_err());
    let both = sqlx::query(
        "INSERT INTO user_gif_favorites (user_id, key, attachment_id, media_url, added_at)
         VALUES (1, 'a1', 1, 'https://example.org/a.gif', 1)",
    )
    .execute(&db.pool)
    .await;
    assert!(both.is_err());
}

#[tokio::test]
async fn stickers_are_unique_per_guild_bounded_and_usable_by_members_only() {
    let db = seeded().await;
    let pool = &db.pool;
    let first = sticker(10, "Chat content", StickerFormat::Apng);
    assert_eq!(
        chat::insert_sticker(pool, &first, 2).await.expect("first"),
        StickerOutcome::Created
    );
    assert_eq!(
        chat::insert_sticker(pool, &sticker(11, "chat CONTENT", StickerFormat::Png), 2)
            .await
            .expect("same name"),
        StickerOutcome::NameTaken
    );
    assert_eq!(
        chat::insert_sticker(pool, &sticker(12, "danse", StickerFormat::Gif), 2)
            .await
            .expect("second"),
        StickerOutcome::Created
    );
    assert_eq!(
        chat::insert_sticker(pool, &sticker(13, "trop", StickerFormat::Webp), 2)
            .await
            .expect("full"),
        StickerOutcome::GuildFull
    );
    let stored = chat::get_sticker(pool, first.id)
        .await
        .expect("get")
        .expect("found");
    assert_eq!(stored, first);
    let ids = [StickerId::from_u64(10), StickerId::from_u64(12)];
    assert_eq!(
        chat::usable_stickers(pool, BOB, &ids)
            .await
            .expect("bob")
            .len(),
        2
    );
    assert!(chat::usable_stickers(pool, CAROL, &ids)
        .await
        .expect("carol")
        .is_empty());
    assert_eq!(
        chat::stickers_for_user(pool, ALICE)
            .await
            .expect("alice")
            .len(),
        2
    );
    assert!(chat::stickers_for_user(pool, CAROL)
        .await
        .expect("carol")
        .is_empty());
    assert_eq!(
        chat::edit_sticker(
            pool,
            ARENA,
            StickerId::from_u64(12),
            Some("CHAT content"),
            None
        )
        .await
        .expect("taken"),
        StickerEdit::NameTaken
    );
    let StickerEdit::Updated(renamed) = chat::edit_sticker(
        pool,
        ARENA,
        StickerId::from_u64(12),
        Some("danse folle"),
        Some("fête"),
    )
    .await
    .expect("rename") else {
        panic!("sticker should be renamed");
    };
    assert_eq!(
        (renamed.name.as_str(), renamed.tags.as_str()),
        ("danse folle", "fête")
    );
    assert_eq!(
        chat::edit_sticker(pool, GuildId::from_u64(999), first.id, Some("autre"), None)
            .await
            .expect("other guild"),
        StickerEdit::Missing
    );
    let mut files: Vec<String> = chat::kept_sticker_files(pool)
        .await
        .expect("kept")
        .into_iter()
        .collect();
    files.sort();
    assert_eq!(files, ["sticker-10.png", "sticker-12.gif"]);
    assert_eq!(
        chat::guild_sticker_files(pool, ARENA)
            .await
            .expect("guild files")
            .len(),
        2
    );
    let removed = chat::delete_sticker(pool, ARENA, first.id)
        .await
        .expect("delete")
        .expect("removed");
    assert_eq!(removed.format, StickerFormat::Apng);
    assert!(chat::delete_sticker(pool, ARENA, first.id)
        .await
        .expect("again")
        .is_none());
}

#[tokio::test]
async fn message_extras_hydrate_and_vanish_with_their_message() {
    let db = seeded().await;
    let pool = &db.pool;
    chat::insert_sticker(pool, &sticker(10, "salut", StickerFormat::Png), 60)
        .await
        .expect("sticker");
    let message_id = MessageId::from_u64(302);
    chat::link_stickers(pool, message_id, &[StickerId::from_u64(10)])
        .await
        .expect("link");
    let forwarded = ForwardedMessage {
        kind: ForwardSourceKind::Dm,
        guild_id: None,
        channel_id: DIRECT,
        message_id: MessageId::from_u64(900),
        author_id: Some(ALICE),
        author_name: "alice".into(),
        author_bot: false,
        content: "bonjour bob".into(),
        attachment_count: 0,
        spoiler: false,
    };
    chat::insert_forward(pool, message_id, &forwarded)
        .await
        .expect("forward");
    let mut listed = vec![messages::get(pool, message_id)
        .await
        .expect("get")
        .expect("message")];
    chat::attach(pool, &mut listed).await.expect("attach");
    assert_eq!(listed[0].stickers.len(), 1);
    assert_eq!(listed[0].stickers[0].url, "/api/v1/stickers/10.png");
    assert_eq!(listed[0].forwarded.as_deref(), Some(&forwarded));
    messages::soft_delete(pool, &listed[0])
        .await
        .expect("delete");
    let mut gone = vec![rcord_proto::rest::Message::plain(
        message_id, GENERAL, ALICE, "",
    )];
    chat::attach(pool, &mut gone)
        .await
        .expect("attach after delete");
    assert!(gone[0].stickers.is_empty());
    assert!(gone[0].forwarded.is_none());
    let dm_id = MessageId::from_u64(901);
    chat::link_stickers(pool, dm_id, &[StickerId::from_u64(10)])
        .await
        .expect("dm link");
    let dm = dms::get_message(pool, dm_id)
        .await
        .expect("dm")
        .expect("dm message");
    let mut listed = vec![dm.clone()];
    chat::attach_dm(pool, &mut listed).await.expect("attach dm");
    assert_eq!(listed[0].stickers[0].name, "salut");
    sqlx::query("DELETE FROM dm_messages WHERE id = 901")
        .execute(pool)
        .await
        .expect("hard delete");
    let (left,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM message_stickers")
        .fetch_one(pool)
        .await
        .expect("count");
    assert_eq!(left, 0);
}

#[tokio::test]
async fn gif_favorites_are_bounded_and_listed_newest_first() {
    let db = seeded().await;
    let pool = &db.pool;
    let favorite = |key: &str, at: i64| StoredFavorite {
        key: key.into(),
        attachment_id: None,
        media_url: Some(format!("https://media.example.org/{key}.gif")),
        title: key.into(),
        width: 200,
        height: 100,
        added_at: at,
    };
    assert_eq!(
        chat::add_gif_favorite(pool, ALICE, &favorite("ma", 1), 2)
            .await
            .expect("a"),
        FavoriteOutcome::Added
    );
    assert_eq!(
        chat::add_gif_favorite(pool, ALICE, &favorite("ma", 5), 2)
            .await
            .expect("again"),
        FavoriteOutcome::Present
    );
    assert_eq!(
        chat::add_gif_favorite(pool, ALICE, &favorite("mb", 2), 2)
            .await
            .expect("b"),
        FavoriteOutcome::Added
    );
    assert_eq!(
        chat::add_gif_favorite(pool, ALICE, &favorite("mc", 3), 2)
            .await
            .expect("c"),
        FavoriteOutcome::Full
    );
    let listed = chat::gif_favorites(pool, ALICE).await.expect("list");
    assert_eq!(
        listed
            .iter()
            .map(|entry| entry.key.as_str())
            .collect::<Vec<_>>(),
        ["mb", "ma"]
    );
    assert!(chat::remove_gif_favorite(pool, ALICE, "ma")
        .await
        .expect("remove"));
    assert!(!chat::remove_gif_favorite(pool, ALICE, "ma")
        .await
        .expect("twice"));
    assert!(chat::gif_favorites(pool, BOB)
        .await
        .expect("bob")
        .is_empty());
}

#[tokio::test]
async fn gif_attachments_follow_visibility_and_names() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::raw_sql(
        "INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, content_type, size_bytes)
            VALUES (700, 300, 1, 'Chat-Qui-Danse.gif', '700', 'image/gif', 10);
         INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, content_type, size_bytes)
            VALUES (701, 301, 2, 'danse.png', '701', 'image/png', 10);
         INSERT INTO attachments (id, dm_message_id, uploader_id, filename, stored_name, content_type, size_bytes)
            VALUES (702, 900, 1, 'danse_privee.gif', '702', 'image/gif', 10);
         INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, content_type, size_bytes, spoiler)
            VALUES (703, 302, 1, 'danse-secrete.gif', '703', 'image/gif', 10, 1);",
    )
    .execute(pool)
    .await
    .expect("attachments");
    let found = chat::gif_attachments(pool, BOB, &[GENERAL], "danse", 10)
        .await
        .expect("bob");
    let ids: Vec<AttachmentId> = found.iter().map(|(stored, _)| stored.id).collect();
    assert_eq!(
        ids,
        [AttachmentId::from_u64(702), AttachmentId::from_u64(700)]
    );
    assert_eq!(found[1].1, Some(ARENA));
    assert_eq!(found[0].1, None);
    let carol = chat::gif_attachments(pool, CAROL, &[], "danse", 10)
        .await
        .expect("carol");
    assert!(carol.is_empty());
    let percent = chat::gif_attachments(pool, BOB, &[GENERAL], "%", 10)
        .await
        .expect("percent");
    assert!(percent.is_empty());
}

#[tokio::test]
async fn reactions_rank_rewind_and_clear() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::raw_sql(
        "INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (300, 1, '🔥');
         INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (301, 1, '🔥');
         INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (302, 1, '🎉');
         INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (302, 2, '🎉');
         INSERT INTO dm_message_reactions (message_id, user_id, emoji) VALUES (900, 1, '🔥');
         INSERT INTO dm_message_reactions (message_id, user_id, emoji) VALUES (901, 1, '✅');",
    )
    .execute(pool)
    .await
    .expect("reactions");
    assert_eq!(
        chat::ranked_reactions(pool, ALICE, 3)
            .await
            .expect("ranked"),
        ["🔥", "✅", "🎉"]
    );
    assert_eq!(
        chat::previous_message(pool, Board::Channel, GENERAL, MessageId::from_u64(302))
            .await
            .expect("previous"),
        301
    );
    assert_eq!(
        chat::previous_message(pool, Board::Channel, GENERAL, MessageId::from_u64(300))
            .await
            .expect("first"),
        0
    );
    assert_eq!(
        chat::previous_message(pool, Board::Dm, DIRECT, MessageId::from_u64(901))
            .await
            .expect("dm previous"),
        900
    );
    assert_eq!(
        chat::clear_reactions(pool, Board::Channel, MessageId::from_u64(302))
            .await
            .expect("clear"),
        2
    );
    assert_eq!(
        chat::ranked_reactions(pool, BOB, 3).await.expect("bob"),
        Vec::<String>::new()
    );
}
