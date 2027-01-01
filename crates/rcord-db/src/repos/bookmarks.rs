use super::begin_immediate;
use super::erasing::outlives;
use rcord_proto::bookmark::{BookmarkId, BookmarkKey, BOOKMARKS_MAX};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, UserId};
use sqlx::{Sqlite, SqlitePool, Transaction};

type KeyRow = (i64, i64, Option<i64>);
type SavedRow = (
    i64,
    i64,
    Option<i64>,
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedTarget {
    Channel(MessageId),
    Dm(MessageId),
}

impl SavedTarget {
    pub const fn message_id(self) -> MessageId {
        match self {
            Self::Channel(id) | Self::Dm(id) => id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedPlace {
    Channel {
        guild_id: GuildId,
        channel_id: ChannelId,
    },
    Dm {
        dm_id: ChannelId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedRecord {
    pub key: BookmarkKey,
    pub created_at: i64,
    pub place: SavedPlace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertOutcome {
    Created(BookmarkKey, i64),
    Existing(BookmarkKey, i64),
    Full,
}

fn key((id, message_id, attachment_id): KeyRow) -> BookmarkKey {
    BookmarkKey {
        id: BookmarkId::from_u64(id as u64),
        message_id: MessageId::from_u64(message_id as u64),
        attachment_id: attachment_id.map(|id| AttachmentId::from_u64(id as u64)),
    }
}

fn record(row: SavedRow) -> Option<SavedRecord> {
    let (id, message_id, attachment_id, created_at, guild_id, channel_id, dm_id) = row;
    let place = match (guild_id, channel_id, dm_id) {
        (Some(guild_id), Some(channel_id), None) => SavedPlace::Channel {
            guild_id: GuildId::from_u64(guild_id as u64),
            channel_id: ChannelId::from_u64(channel_id as u64),
        },
        (None, None, Some(dm_id)) => SavedPlace::Dm {
            dm_id: ChannelId::from_u64(dm_id as u64),
        },
        _ => return None,
    };
    Some(SavedRecord {
        key: key((id, message_id, attachment_id)),
        created_at,
        place,
    })
}

async fn existing(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
    message_id: MessageId,
    attachment_id: Option<AttachmentId>,
) -> sqlx::Result<Option<(KeyRow, i64)>> {
    let row = sqlx::query_as::<_, (i64, i64, Option<i64>, i64)>(
        "SELECT id, COALESCE(message_id, dm_message_id), attachment_id, created_at FROM bookmarks
         WHERE user_id = ? AND COALESCE(message_id, dm_message_id) = ? AND COALESCE(attachment_id, 0) = ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(message_id.as_u64() as i64)
    .bind(attachment_id.map_or(0, |id| id.as_u64() as i64))
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|(id, message_id, attachment_id, created_at)| {
        ((id, message_id, attachment_id), created_at)
    }))
}

pub async fn insert(
    pool: &SqlitePool,
    id: BookmarkId,
    user_id: UserId,
    target: SavedTarget,
    attachment_id: Option<AttachmentId>,
    now: i64,
) -> sqlx::Result<InsertOutcome> {
    let message_id = target.message_id();
    let mut tx = begin_immediate(pool).await?;
    if let Some((row, created_at)) = existing(&mut tx, user_id, message_id, attachment_id).await? {
        tx.rollback().await?;
        return Ok(InsertOutcome::Existing(key(row), created_at));
    }
    let (saved,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM bookmarks WHERE user_id = ?")
        .bind(user_id.as_u64() as i64)
        .fetch_one(&mut *tx)
        .await?;
    if saved >= BOOKMARKS_MAX as i64 {
        tx.rollback().await?;
        return Ok(InsertOutcome::Full);
    }
    let (channel_message, dm_message) = match target {
        SavedTarget::Channel(id) => (Some(id.as_u64() as i64), None),
        SavedTarget::Dm(id) => (None, Some(id.as_u64() as i64)),
    };
    sqlx::query(
        "INSERT INTO bookmarks (id, user_id, message_id, dm_message_id, attachment_id, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(channel_message)
    .bind(dm_message)
    .bind(attachment_id.map(|id| id.as_u64() as i64))
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(InsertOutcome::Created(
        BookmarkKey {
            id,
            message_id,
            attachment_id,
        },
        now,
    ))
}

pub async fn list(
    pool: &SqlitePool,
    user_id: UserId,
    before: Option<BookmarkId>,
    limit: i64,
) -> sqlx::Result<Vec<SavedRecord>> {
    let rows = sqlx::query_as::<_, SavedRow>(
        "SELECT b.id, COALESCE(b.message_id, b.dm_message_id), b.attachment_id, b.created_at,
                c.guild_id, m.channel_id, d.dm_id
         FROM bookmarks b
         LEFT JOIN messages m ON m.id = b.message_id AND m.deleted = 0
         LEFT JOIN channels c ON c.id = m.channel_id
         LEFT JOIN dm_messages d ON d.id = b.dm_message_id AND d.deleted = 0
         WHERE b.user_id = ? AND b.id < ?
           AND ((c.id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM guild_members g WHERE g.guild_id = c.guild_id AND g.user_id = b.user_id))
             OR (d.id IS NOT NULL AND EXISTS (
                    SELECT 1 FROM dm_recipients r WHERE r.dm_id = d.dm_id AND r.user_id = b.user_id)))
         ORDER BY b.id DESC
         LIMIT ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(before.map_or(i64::MAX, |id| id.as_u64() as i64))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(record).collect())
}

pub async fn keys(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<BookmarkKey>> {
    let standing = outlives("bookmarks.message_id");
    let rows = sqlx::query_as::<_, KeyRow>(&format!(
        "SELECT id, COALESCE(message_id, dm_message_id), attachment_id FROM bookmarks
         WHERE user_id = ? AND {standing} ORDER BY id DESC LIMIT ?"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(BOOKMARKS_MAX as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(key).collect())
}

pub async fn delete(
    pool: &SqlitePool,
    user_id: UserId,
    id: BookmarkId,
) -> sqlx::Result<Option<BookmarkKey>> {
    let row = sqlx::query_as::<_, KeyRow>(
        "DELETE FROM bookmarks WHERE id = ? AND user_id = ?
         RETURNING id, COALESCE(message_id, dm_message_id), attachment_id",
    )
    .bind(id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(key))
}

pub(crate) async fn discard(
    tx: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM bookmarks WHERE message_id = ?1 OR dm_message_id = ?1")
        .bind(message_id.as_u64() as i64)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn exported(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<(BookmarkKey, bool, i64)>> {
    let standing = outlives("bookmarks.message_id");
    let rows = sqlx::query_as::<_, (i64, i64, Option<i64>, i32, i64)>(&format!(
        "SELECT id, COALESCE(message_id, dm_message_id), attachment_id, dm_message_id IS NOT NULL, created_at
         FROM bookmarks WHERE user_id = ? AND {standing} ORDER BY id"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, message_id, attachment_id, dm, created_at)| {
            (key((id, message_id, attachment_id)), dm != 0, created_at)
        })
        .collect())
}
