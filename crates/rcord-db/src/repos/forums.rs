use super::threads::{map_thread, ThreadRow, THREAD_FIELDS};
use super::{begin_immediate, id_list};
use rcord_proto::forum::{
    ForumInfo, ForumPost, ForumSort, ForumTag, ForumTagId, DEFAULT_AUTO_ARCHIVE_SECS,
    FORUM_TAGS_MAX,
};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, ThreadId};
use rcord_proto::thread::Thread;
use sqlx::SqlitePool;

type TagRow = (i64, i64, String, Option<String>, i64, i64);

type PostRow = (
    i64,
    i64,
    i64,
    Option<i64>,
    i64,
    String,
    i64,
    i64,
    i64,
    Option<i64>,
    i64,
    i64,
    i64,
    String,
    i64,
    String,
);

const POST_EXTRAS: &str = "p.pinned, p.locked, p.last_activity_at,
     COALESCE((SELECT m.content FROM messages m WHERE m.id = t.starter_message_id AND m.deleted = 0), ''),
     (SELECT COUNT(*) FROM attachments a WHERE a.message_id = t.starter_message_id),
     (SELECT json_group_array(pt.tag_id) FROM forum_post_tags pt WHERE pt.thread_id = t.id)";

const POST_FILTER: &str = "p.channel_id = ?1
     AND (?2 IS NULL OR t.archived = ?2)
     AND (?3 IS NULL OR instr(lower(t.name), lower(?3)) > 0)
     AND (?4 = '[]' OR EXISTS (
         SELECT 1 FROM forum_post_tags pt
         WHERE pt.thread_id = t.id AND pt.tag_id IN (SELECT value FROM json_each(?4))
     ))";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagOutcome {
    Applied,
    Missing,
    Duplicate,
    LimitReached,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostFilter {
    pub tags: Vec<ForumTagId>,
    pub search: Option<String>,
    pub sort: ForumSort,
    pub archived: Option<bool>,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostChanges<'a> {
    pub name: Option<&'a str>,
    pub tag_ids: Option<&'a [ForumTagId]>,
    pub pinned: Option<bool>,
    pub locked: Option<bool>,
    pub archived: Option<bool>,
}

pub async fn started_by(
    pool: &SqlitePool,
    message_id: MessageId,
) -> sqlx::Result<Option<ThreadId>> {
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT t.id FROM threads t
         JOIN forum_posts p ON p.thread_id = t.id
         WHERE t.starter_message_id = ?",
    )
    .bind(message_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(found.map(|id| ThreadId::from_u64(id as u64)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchivedPost {
    pub thread_id: ThreadId,
    pub channel_id: ChannelId,
    pub guild_id: GuildId,
}

fn map_tag(row: TagRow) -> ForumTag {
    let (id, channel_id, name, emoji, moderated, position) = row;
    ForumTag {
        id: ForumTagId::from_u64(id as u64),
        channel_id: ChannelId::from_u64(channel_id as u64),
        name,
        emoji,
        moderated: moderated != 0,
        position: i32::try_from(position).unwrap_or(0),
    }
}

fn map_post(row: PostRow) -> ForumPost {
    let thread_row: ThreadRow = (
        row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8, row.9,
    );
    let mut tag_ids: Vec<ForumTagId> = serde_json::from_str::<Vec<Option<i64>>>(&row.15)
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .map(|id| ForumTagId::from_u64(id as u64))
        .collect();
    tag_ids.sort();
    ForumPost {
        thread: map_thread(thread_row),
        tag_ids,
        pinned: row.10 != 0,
        locked: row.11 != 0,
        last_activity_at: row.12,
        preview: rcord_proto::forum::post_preview(&row.13),
        attachment_count: u32::try_from(row.14.max(0)).unwrap_or(u32::MAX),
        cover: None,
        media_count: 0,
        spoiler: false,
    }
}

pub async fn tags(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<Vec<ForumTag>> {
    let rows = sqlx::query_as::<_, TagRow>(
        "SELECT id, channel_id, name, emoji, moderated, position
         FROM forum_tags WHERE channel_id = ? ORDER BY position, id",
    )
    .bind(channel_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_tag).collect())
}

pub async fn info(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<Option<ForumInfo>> {
    let found = sqlx::query_as::<_, (i64, i64)>(
        "SELECT auto_archive_secs, require_tag FROM forum_channels WHERE channel_id = ?",
    )
    .bind(channel_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    let Some((secs, require_tag)) = found else {
        return Ok(None);
    };
    Ok(Some(ForumInfo {
        channel_id,
        auto_archive_secs: u32::try_from(secs).unwrap_or(DEFAULT_AUTO_ARCHIVE_SECS),
        tags: tags(pool, channel_id).await?,
        require_tag: require_tag != 0,
    }))
}

pub async fn set_require_tag(
    pool: &SqlitePool,
    channel_id: ChannelId,
    required: bool,
) -> sqlx::Result<bool> {
    let updated = sqlx::query("UPDATE forum_channels SET require_tag = ? WHERE channel_id = ?")
        .bind(i64::from(required))
        .bind(channel_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn set_auto_archive(
    pool: &SqlitePool,
    channel_id: ChannelId,
    secs: u32,
) -> sqlx::Result<bool> {
    let updated =
        sqlx::query("UPDATE forum_channels SET auto_archive_secs = ? WHERE channel_id = ?")
            .bind(i64::from(secs))
            .bind(channel_id.as_u64() as i64)
            .execute(pool)
            .await?;
    Ok(updated.rows_affected() == 1)
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(database) if database.is_unique_violation())
}

pub async fn insert_tag(pool: &SqlitePool, tag: &ForumTag) -> sqlx::Result<TagOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let (count, next) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COUNT(*), COALESCE(MAX(position), -1) + 1 FROM forum_tags WHERE channel_id = ?",
    )
    .bind(tag.channel_id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    if count >= FORUM_TAGS_MAX as i64 {
        tx.rollback().await?;
        return Ok(TagOutcome::LimitReached);
    }
    let inserted = sqlx::query(
        "INSERT INTO forum_tags (id, channel_id, name, emoji, moderated, position)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(tag.id.as_u64() as i64)
    .bind(tag.channel_id.as_u64() as i64)
    .bind(&tag.name)
    .bind(&tag.emoji)
    .bind(i64::from(tag.moderated))
    .bind(next)
    .execute(&mut *tx)
    .await;
    match inserted {
        Ok(_) => {
            tx.commit().await?;
            Ok(TagOutcome::Applied)
        }
        Err(error) if is_unique_violation(&error) => {
            tx.rollback().await?;
            Ok(TagOutcome::Duplicate)
        }
        Err(error) => Err(error),
    }
}

pub async fn update_tag(pool: &SqlitePool, tag: &ForumTag) -> sqlx::Result<TagOutcome> {
    let updated = sqlx::query(
        "UPDATE forum_tags SET name = ?, emoji = ?, moderated = ?, position = ?
         WHERE id = ? AND channel_id = ?",
    )
    .bind(&tag.name)
    .bind(&tag.emoji)
    .bind(i64::from(tag.moderated))
    .bind(tag.position)
    .bind(tag.id.as_u64() as i64)
    .bind(tag.channel_id.as_u64() as i64)
    .execute(pool)
    .await;
    match updated {
        Ok(done) if done.rows_affected() == 1 => Ok(TagOutcome::Applied),
        Ok(_) => Ok(TagOutcome::Missing),
        Err(error) if is_unique_violation(&error) => Ok(TagOutcome::Duplicate),
        Err(error) => Err(error),
    }
}

pub async fn delete_tag(
    pool: &SqlitePool,
    channel_id: ChannelId,
    tag_id: ForumTagId,
) -> sqlx::Result<bool> {
    let deleted = sqlx::query("DELETE FROM forum_tags WHERE id = ? AND channel_id = ?")
        .bind(tag_id.as_u64() as i64)
        .bind(channel_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(deleted.rows_affected() == 1)
}

pub async fn post_count(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<i64> {
    let (count,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM forum_posts WHERE channel_id = ?")
            .bind(channel_id.as_u64() as i64)
            .fetch_one(pool)
            .await?;
    Ok(count)
}

pub async fn create_post(
    pool: &SqlitePool,
    thread: &Thread,
    tag_ids: &[ForumTagId],
    now: i64,
) -> sqlx::Result<bool> {
    let Some(starter) = thread.starter_message_id else {
        return Ok(false);
    };
    let mut tx = begin_immediate(pool).await?;
    let found = sqlx::query_as::<_, (i64,)>(
        "SELECT id FROM messages
         WHERE id = ? AND channel_id = ? AND deleted = 0 AND thread_id IS NULL",
    )
    .bind(starter.as_u64() as i64)
    .bind(thread.parent_channel_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    if found.is_none() {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO threads
             (id, guild_id, parent_channel_id, starter_message_id, creator_id, name, archived, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 0, ?)",
    )
    .bind(thread.id.as_u64() as i64)
    .bind(thread.guild_id.as_u64() as i64)
    .bind(thread.parent_channel_id.as_u64() as i64)
    .bind(starter.as_u64() as i64)
    .bind(thread.creator_id.as_u64() as i64)
    .bind(&thread.name)
    .bind(thread.created_at)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO forum_posts (thread_id, channel_id, last_activity_at) VALUES (?, ?, ?)",
    )
    .bind(thread.id.as_u64() as i64)
    .bind(thread.parent_channel_id.as_u64() as i64)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    for tag_id in tag_ids {
        sqlx::query("INSERT OR IGNORE INTO forum_post_tags (thread_id, tag_id) VALUES (?, ?)")
            .bind(thread.id.as_u64() as i64)
            .bind(tag_id.as_u64() as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(true)
}

pub async fn post(pool: &SqlitePool, thread_id: ThreadId) -> sqlx::Result<Option<ForumPost>> {
    let row = sqlx::query_as::<_, PostRow>(&format!(
        "SELECT {THREAD_FIELDS}, {POST_EXTRAS}
         FROM forum_posts p JOIN threads t ON t.id = p.thread_id
         WHERE p.thread_id = ?"
    ))
    .bind(thread_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_post))
}

pub async fn posts(
    pool: &SqlitePool,
    channel_id: ChannelId,
    filter: &PostFilter,
) -> sqlx::Result<(Vec<ForumPost>, i64)> {
    let tags = id_list(&filter.tags);
    let archived = filter.archived.map(i64::from);
    let order = match filter.sort {
        ForumSort::Activity => {
            "p.last_activity_at DESC,
             COALESCE((SELECT MAX(m.id) FROM messages m WHERE m.thread_id = t.id AND m.deleted = 0),
                      t.starter_message_id, t.id) DESC"
        }
        ForumSort::Created => "t.id DESC",
    };
    let rows = sqlx::query_as::<_, PostRow>(&format!(
        "SELECT {THREAD_FIELDS}, {POST_EXTRAS}
         FROM forum_posts p JOIN threads t ON t.id = p.thread_id
         WHERE {POST_FILTER}
         ORDER BY p.pinned DESC, {order}
         LIMIT ?5 OFFSET ?6"
    ))
    .bind(channel_id.as_u64() as i64)
    .bind(archived)
    .bind(filter.search.as_deref())
    .bind(&tags)
    .bind(filter.limit)
    .bind(filter.offset)
    .fetch_all(pool)
    .await?;
    let (total,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COUNT(*) FROM forum_posts p JOIN threads t ON t.id = p.thread_id
         WHERE {POST_FILTER}"
    ))
    .bind(channel_id.as_u64() as i64)
    .bind(archived)
    .bind(filter.search.as_deref())
    .bind(&tags)
    .fetch_one(pool)
    .await?;
    Ok((rows.into_iter().map(map_post).collect(), total))
}

pub async fn update_post(
    pool: &SqlitePool,
    thread_id: ThreadId,
    changes: &PostChanges<'_>,
    now: i64,
) -> sqlx::Result<bool> {
    let id = thread_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let found = sqlx::query_as::<_, (i64,)>("SELECT 1 FROM forum_posts WHERE thread_id = ?")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    if found.is_none() {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query(
        "UPDATE threads SET name = COALESCE(?, name), archived = COALESCE(?, archived)
         WHERE id = ?",
    )
    .bind(changes.name)
    .bind(changes.archived.map(i64::from))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE forum_posts
         SET pinned = COALESCE(?, pinned),
             locked = COALESCE(?, locked),
             last_activity_at = CASE WHEN ? = 0 THEN ? ELSE last_activity_at END
         WHERE thread_id = ?",
    )
    .bind(changes.pinned.map(i64::from))
    .bind(changes.locked.map(i64::from))
    .bind(changes.archived.map(i64::from))
    .bind(now)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if let Some(tag_ids) = changes.tag_ids {
        sqlx::query("DELETE FROM forum_post_tags WHERE thread_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for tag_id in tag_ids {
            sqlx::query("INSERT OR IGNORE INTO forum_post_tags (thread_id, tag_id) VALUES (?, ?)")
                .bind(id)
                .bind(tag_id.as_u64() as i64)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(true)
}

pub async fn touch(pool: &SqlitePool, thread_id: ThreadId, now: i64) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let touched = sqlx::query("UPDATE forum_posts SET last_activity_at = ? WHERE thread_id = ?")
        .bind(now)
        .bind(thread_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 1;
    if touched {
        sqlx::query("UPDATE threads SET archived = 0 WHERE id = ? AND archived = 1")
            .bind(thread_id.as_u64() as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(touched)
}

pub async fn archive_idle(
    pool: &SqlitePool,
    now: i64,
    batch: i64,
) -> sqlx::Result<Vec<ArchivedPost>> {
    let rows = sqlx::query_as::<_, (i64, i64, i64)>(
        "UPDATE threads SET archived = 1
         WHERE archived = 0 AND id IN (
             SELECT p.thread_id FROM forum_posts p
             JOIN forum_channels f ON f.channel_id = p.channel_id
             JOIN threads t ON t.id = p.thread_id
             WHERE t.archived = 0 AND p.pinned = 0
               AND p.last_activity_at + f.auto_archive_secs <= ?1
             ORDER BY p.last_activity_at
             LIMIT ?2
         )
         RETURNING id, parent_channel_id, guild_id",
    )
    .bind(now)
    .bind(batch)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(thread_id, channel_id, guild_id)| ArchivedPost {
            thread_id: ThreadId::from_u64(thread_id as u64),
            channel_id: ChannelId::from_u64(channel_id as u64),
            guild_id: GuildId::from_u64(guild_id as u64),
        })
        .collect())
}
