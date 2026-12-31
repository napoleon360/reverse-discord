use super::attachments::StoredAttachment;
use super::reactions::Board;
use super::{begin_immediate, id_list};
use rcord_proto::chat::{
    sticker_file, sticker_url, ForwardSourceKind, ForwardedMessage, Sticker, StickerFormat,
    StickerId, StickerItem,
};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, UserId};
use rcord_proto::rest::Message;
use rcord_proto::social::DmMessage;
use sqlx::{Sqlite, SqlitePool, Transaction};
use std::collections::{HashMap, HashSet};

type StickerRow = (
    i64,
    i64,
    String,
    String,
    String,
    i64,
    i64,
    i64,
    Option<i64>,
    i64,
);

const STICKER_FIELDS: &str =
    "id, guild_id, name, tags, format, size_bytes, width, height, creator_id, created_at";

const STICKER_COLUMNS: &str =
    "s.id, s.guild_id, s.name, s.tags, s.format, s.size_bytes, s.width, s.height, s.creator_id, s.created_at";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickerOutcome {
    Created,
    NameTaken,
    GuildFull,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StickerEdit {
    Updated(Sticker),
    NameTaken,
    Missing,
}

fn map_sticker(row: StickerRow) -> Option<Sticker> {
    let (id, guild_id, name, tags, format, size_bytes, width, height, creator_id, created_at) = row;
    let format = StickerFormat::parse(&format)?;
    let id = StickerId::from_u64(id as u64);
    Some(Sticker {
        id,
        guild_id: GuildId::from_u64(guild_id as u64),
        name,
        tags,
        format,
        width: u32::try_from(width).unwrap_or_default(),
        height: u32::try_from(height).unwrap_or_default(),
        size_bytes: u64::try_from(size_bytes).unwrap_or_default(),
        creator_id: creator_id.map(|id| UserId::from_u64(id as u64)),
        created_at,
        url: sticker_url(id, format),
    })
}

fn stickers_of(rows: Vec<StickerRow>) -> Vec<Sticker> {
    rows.into_iter().filter_map(map_sticker).collect()
}

pub async fn insert_sticker(
    pool: &SqlitePool,
    sticker: &Sticker,
    limit: i64,
) -> sqlx::Result<StickerOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let guild_id = sticker.guild_id.as_u64() as i64;
    let (count, taken) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COUNT(*), COALESCE(SUM(lower(name) = lower(?)), 0) FROM guild_stickers WHERE guild_id = ?",
    )
    .bind(&sticker.name)
    .bind(guild_id)
    .fetch_one(&mut *tx)
    .await?;
    let outcome = if taken > 0 {
        StickerOutcome::NameTaken
    } else if count >= limit {
        StickerOutcome::GuildFull
    } else {
        sqlx::query(
            "INSERT INTO guild_stickers (id, guild_id, name, tags, format, size_bytes, width, height, creator_id, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(sticker.id.as_u64() as i64)
        .bind(guild_id)
        .bind(&sticker.name)
        .bind(&sticker.tags)
        .bind(sticker.format.as_str())
        .bind(i64::try_from(sticker.size_bytes).unwrap_or(i64::MAX))
        .bind(i64::from(sticker.width))
        .bind(i64::from(sticker.height))
        .bind(sticker.creator_id.map(|id| id.as_u64() as i64))
        .bind(sticker.created_at)
        .execute(&mut *tx)
        .await?;
        StickerOutcome::Created
    };
    tx.commit().await?;
    Ok(outcome)
}

pub async fn get_sticker(pool: &SqlitePool, id: StickerId) -> sqlx::Result<Option<Sticker>> {
    let row = sqlx::query_as::<_, StickerRow>(&format!(
        "SELECT {STICKER_COLUMNS} FROM guild_stickers s WHERE s.id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_sticker))
}

pub async fn guild_stickers(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<Sticker>> {
    let rows = sqlx::query_as::<_, StickerRow>(&format!(
        "SELECT {STICKER_COLUMNS} FROM guild_stickers s WHERE s.guild_id = ? ORDER BY s.id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(stickers_of(rows))
}

pub async fn stickers_for_user(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<Sticker>> {
    let rows = sqlx::query_as::<_, StickerRow>(&format!(
        "SELECT {STICKER_COLUMNS} FROM guild_stickers s
         JOIN guild_members m ON m.guild_id = s.guild_id AND m.user_id = ?
         ORDER BY s.guild_id, s.id"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(stickers_of(rows))
}

pub async fn usable_stickers(
    pool: &SqlitePool,
    user_id: UserId,
    ids: &[StickerId],
) -> sqlx::Result<Vec<Sticker>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, StickerRow>(&format!(
        "SELECT {STICKER_COLUMNS} FROM guild_stickers s
         JOIN guild_members m ON m.guild_id = s.guild_id AND m.user_id = ?
         WHERE s.id IN (SELECT value FROM json_each(?))"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(stickers_of(rows))
}

pub async fn edit_sticker(
    pool: &SqlitePool,
    guild_id: GuildId,
    id: StickerId,
    name: Option<&str>,
    tags: Option<&str>,
) -> sqlx::Result<StickerEdit> {
    let mut tx = begin_immediate(pool).await?;
    let row = sqlx::query_as::<_, StickerRow>(&format!(
        "SELECT {STICKER_COLUMNS} FROM guild_stickers s WHERE s.id = ? AND s.guild_id = ?"
    ))
    .bind(id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(mut sticker) = row.and_then(map_sticker) else {
        tx.rollback().await?;
        return Ok(StickerEdit::Missing);
    };
    if let Some(name) = name {
        let (taken,) = sqlx::query_as::<_, (i64,)>(
            "SELECT COUNT(*) FROM guild_stickers WHERE guild_id = ? AND id <> ? AND lower(name) = lower(?)",
        )
        .bind(guild_id.as_u64() as i64)
        .bind(id.as_u64() as i64)
        .bind(name)
        .fetch_one(&mut *tx)
        .await?;
        if taken > 0 {
            tx.rollback().await?;
            return Ok(StickerEdit::NameTaken);
        }
        sticker.name = name.to_string();
    }
    if let Some(tags) = tags {
        sticker.tags = tags.to_string();
    }
    sqlx::query("UPDATE guild_stickers SET name = ?, tags = ? WHERE id = ?")
        .bind(&sticker.name)
        .bind(&sticker.tags)
        .bind(id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StickerEdit::Updated(sticker))
}

pub async fn delete_sticker(
    pool: &SqlitePool,
    guild_id: GuildId,
    id: StickerId,
) -> sqlx::Result<Option<Sticker>> {
    let row = sqlx::query_as::<_, StickerRow>(&format!(
        "DELETE FROM guild_stickers WHERE id = ? AND guild_id = ? RETURNING {STICKER_FIELDS}"
    ))
    .bind(id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_sticker))
}

pub async fn guild_sticker_files(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Vec<String>> {
    Ok(guild_stickers(pool, guild_id)
        .await?
        .into_iter()
        .map(|sticker| sticker_file(sticker.id, sticker.format))
        .collect())
}

pub async fn kept_sticker_files(pool: &SqlitePool) -> sqlx::Result<HashSet<String>> {
    let rows = sqlx::query_as::<_, (i64, String)>("SELECT id, format FROM guild_stickers")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, format)| {
            StickerFormat::parse(&format)
                .map(|format| sticker_file(StickerId::from_u64(id as u64), format))
        })
        .collect())
}

pub async fn link_stickers(
    pool: &SqlitePool,
    message_id: MessageId,
    sticker_ids: &[StickerId],
) -> sqlx::Result<()> {
    if sticker_ids.is_empty() {
        return Ok(());
    }
    let mut tx = begin_immediate(pool).await?;
    for (position, sticker_id) in sticker_ids.iter().enumerate() {
        sqlx::query(
            "INSERT INTO message_stickers (message_id, position, sticker_id) VALUES (?, ?, ?)",
        )
        .bind(message_id.as_u64() as i64)
        .bind(position as i64)
        .bind(sticker_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn insert_forward(
    pool: &SqlitePool,
    message_id: MessageId,
    forwarded: &ForwardedMessage,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO message_forwards (message_id, source_kind, source_guild_id, source_channel_id,
                                       source_message_id, source_author_id, author_name, content, attachment_count, spoiler)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(message_id.as_u64() as i64)
    .bind(forwarded.kind.as_str())
    .bind(forwarded.guild_id.map(|id| id.as_u64() as i64))
    .bind(forwarded.channel_id.as_u64() as i64)
    .bind(forwarded.message_id.as_u64() as i64)
    .bind(forwarded.author_id.map(|id| id.as_u64() as i64))
    .bind(&forwarded.author_name)
    .bind(&forwarded.content)
    .bind(i64::from(forwarded.attachment_count))
    .bind(i64::from(forwarded.spoiler))
    .execute(pool)
    .await?;
    Ok(())
}

pub(crate) async fn discard(
    tx: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
) -> sqlx::Result<()> {
    for table in ["message_stickers", "message_forwards"] {
        sqlx::query(&format!("DELETE FROM {table} WHERE message_id = ?"))
            .bind(message_id.as_u64() as i64)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

#[derive(Default)]
struct Extras {
    stickers: HashMap<MessageId, Vec<StickerItem>>,
    forwards: HashMap<MessageId, ForwardedMessage>,
}

type ForwardRow = (
    i64,
    String,
    Option<i64>,
    i64,
    i64,
    Option<i64>,
    String,
    bool,
    String,
    i64,
    i64,
);

async fn extras(pool: &SqlitePool, ids: &[MessageId]) -> sqlx::Result<Extras> {
    let mut found = Extras::default();
    if ids.is_empty() {
        return Ok(found);
    }
    let listed = id_list(ids);
    let rows = sqlx::query_as::<_, (i64, i64, i64, String, String)>(
        "SELECT ms.message_id, s.id, s.guild_id, s.name, s.format
         FROM message_stickers ms JOIN guild_stickers s ON s.id = ms.sticker_id
         WHERE ms.message_id IN (SELECT value FROM json_each(?))
         ORDER BY ms.message_id, ms.position",
    )
    .bind(&listed)
    .fetch_all(pool)
    .await?;
    for (message_id, id, guild_id, name, format) in rows {
        let Some(format) = StickerFormat::parse(&format) else {
            continue;
        };
        let id = StickerId::from_u64(id as u64);
        found
            .stickers
            .entry(MessageId::from_u64(message_id as u64))
            .or_default()
            .push(StickerItem {
                id,
                guild_id: GuildId::from_u64(guild_id as u64),
                name,
                format,
                url: sticker_url(id, format),
            });
    }
    let rows = sqlx::query_as::<_, ForwardRow>(
        "SELECT message_id, source_kind, source_guild_id, source_channel_id, source_message_id,
                source_author_id, author_name,
                EXISTS (SELECT 1 FROM users u WHERE u.id = source_author_id AND u.is_bot <> 0),
                content, attachment_count, spoiler
         FROM message_forwards WHERE message_id IN (SELECT value FROM json_each(?))",
    )
    .bind(&listed)
    .fetch_all(pool)
    .await?;
    for (
        message_id,
        kind,
        guild_id,
        channel_id,
        source_id,
        author_id,
        author_name,
        author_bot,
        content,
        count,
        spoiler,
    ) in rows
    {
        let Some(kind) = ForwardSourceKind::parse(&kind) else {
            continue;
        };
        found.forwards.insert(
            MessageId::from_u64(message_id as u64),
            ForwardedMessage {
                kind,
                guild_id: guild_id.map(|id| GuildId::from_u64(id as u64)),
                channel_id: ChannelId::from_u64(channel_id as u64),
                message_id: MessageId::from_u64(source_id as u64),
                author_id: author_id.map(|id| UserId::from_u64(id as u64)),
                author_name,
                author_bot,
                content,
                attachment_count: u32::try_from(count).unwrap_or_default(),
                spoiler: spoiler != 0,
            },
        );
    }
    Ok(found)
}

pub async fn attach(pool: &SqlitePool, listed: &mut [Message]) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = listed.iter().map(|message| message.id).collect();
    let mut found = extras(pool, &ids).await?;
    let published = super::follows::published_among(pool, &ids).await?;
    for message in listed.iter_mut() {
        message.stickers = found.stickers.remove(&message.id).unwrap_or_default();
        message.forwarded = found.forwards.remove(&message.id).map(Box::new);
        message.crossposted = published.contains(&message.id);
    }
    Ok(())
}

pub async fn attach_dm(pool: &SqlitePool, listed: &mut [DmMessage]) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = listed.iter().map(|message| message.id).collect();
    let mut found = extras(pool, &ids).await?;
    for message in listed.iter_mut() {
        message.stickers = found.stickers.remove(&message.id).unwrap_or_default();
        message.forwarded = found.forwards.remove(&message.id).map(Box::new);
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredFavorite {
    pub key: String,
    pub attachment_id: Option<AttachmentId>,
    pub media_url: Option<String>,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub added_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FavoriteOutcome {
    Added,
    Present,
    Full,
}

type FavoriteRow = (String, Option<i64>, Option<String>, String, i64, i64, i64);

fn map_favorite(row: FavoriteRow) -> StoredFavorite {
    let (key, attachment_id, media_url, title, width, height, added_at) = row;
    StoredFavorite {
        key,
        attachment_id: attachment_id.map(|id| AttachmentId::from_u64(id as u64)),
        media_url,
        title,
        width: u32::try_from(width).unwrap_or_default(),
        height: u32::try_from(height).unwrap_or_default(),
        added_at,
    }
}

pub async fn gif_favorites(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<StoredFavorite>> {
    let rows = sqlx::query_as::<_, FavoriteRow>(
        "SELECT key, attachment_id, media_url, title, width, height, added_at
         FROM user_gif_favorites WHERE user_id = ? ORDER BY added_at DESC, key",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_favorite).collect())
}

pub async fn add_gif_favorite(
    pool: &SqlitePool,
    user_id: UserId,
    favorite: &StoredFavorite,
    limit: i64,
) -> sqlx::Result<FavoriteOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let (count, present) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COUNT(*), COALESCE(SUM(key = ?), 0) FROM user_gif_favorites WHERE user_id = ?",
    )
    .bind(&favorite.key)
    .bind(user_id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    let outcome = if present > 0 {
        FavoriteOutcome::Present
    } else if count >= limit {
        FavoriteOutcome::Full
    } else {
        sqlx::query(
            "INSERT INTO user_gif_favorites (user_id, key, attachment_id, media_url, title, width, height, added_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(user_id.as_u64() as i64)
        .bind(&favorite.key)
        .bind(favorite.attachment_id.map(|id| id.as_u64() as i64))
        .bind(&favorite.media_url)
        .bind(&favorite.title)
        .bind(i64::from(favorite.width))
        .bind(i64::from(favorite.height))
        .bind(favorite.added_at)
        .execute(&mut *tx)
        .await?;
        FavoriteOutcome::Added
    };
    tx.commit().await?;
    Ok(outcome)
}

pub async fn remove_gif_favorite(
    pool: &SqlitePool,
    user_id: UserId,
    key: &str,
) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM user_gif_favorites WHERE user_id = ? AND key = ?")
        .bind(user_id.as_u64() as i64)
        .bind(key)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected() > 0)
}

pub async fn gif_attachments(
    pool: &SqlitePool,
    user_id: UserId,
    channel_ids: &[ChannelId],
    query: &str,
    limit: i64,
) -> sqlx::Result<Vec<(StoredAttachment, Option<GuildId>)>> {
    let pattern = format!(
        "%{}%",
        query
            .to_lowercase()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let rows = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT a.id, c.guild_id FROM attachments a
         JOIN messages m ON m.id = a.message_id AND m.deleted = 0
         JOIN channels c ON c.id = m.channel_id
         WHERE a.content_type = 'image/gif' AND a.spoiler = 0
           AND m.channel_id IN (SELECT value FROM json_each(?1))
           AND lower(a.filename) LIKE ?2 ESCAPE '\\'
         UNION ALL
         SELECT a.id, NULL FROM attachments a
         JOIN dm_messages d ON d.id = a.dm_message_id AND d.deleted = 0
         JOIN dm_recipients r ON r.dm_id = d.dm_id AND r.user_id = ?3
         WHERE a.content_type = 'image/gif' AND a.spoiler = 0
           AND lower(a.filename) LIKE ?2 ESCAPE '\\'
         ORDER BY 1 DESC LIMIT ?4",
    )
    .bind(id_list(channel_ids))
    .bind(pattern)
    .bind(user_id.as_u64() as i64)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let mut found = Vec::with_capacity(rows.len());
    for (id, guild_id) in rows {
        if let Some(stored) =
            super::attachments::get(pool, AttachmentId::from_u64(id as u64)).await?
        {
            found.push((stored, guild_id.map(|id| GuildId::from_u64(id as u64))));
        }
    }
    Ok(found)
}

pub async fn ranked_reactions(
    pool: &SqlitePool,
    user_id: UserId,
    limit: i64,
) -> sqlx::Result<Vec<String>> {
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT emoji, COUNT(*) AS uses FROM (
             SELECT emoji FROM message_reactions WHERE user_id = ?1
             UNION ALL
             SELECT emoji FROM dm_message_reactions WHERE user_id = ?1
         ) GROUP BY emoji ORDER BY uses DESC, emoji LIMIT ?2",
    )
    .bind(user_id.as_u64() as i64)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(emoji, _)| emoji).collect())
}

pub async fn previous_message(
    pool: &SqlitePool,
    board: Board,
    parent_id: ChannelId,
    before: MessageId,
) -> sqlx::Result<i64> {
    let lane = match board {
        Board::Channel => " AND thread_id IS NULL",
        Board::Dm => "",
    };
    let (previous,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COALESCE(MAX(id), 0) FROM {} WHERE {} = ? AND deleted = 0 AND id < ?{lane}",
        board.messages(),
        board.parent()
    ))
    .bind(parent_id.as_u64() as i64)
    .bind(before.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(previous)
}

pub async fn mentions_user(
    pool: &SqlitePool,
    message_id: MessageId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let (found,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM message_mentions WHERE message_id = ? AND user_id = ?",
    )
    .bind(message_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(found > 0)
}

pub async fn clear_reactions(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
) -> sqlx::Result<u64> {
    let table = match board {
        Board::Channel => "message_reactions",
        Board::Dm => "dm_message_reactions",
    };
    let removed = sqlx::query(&format!("DELETE FROM {table} WHERE message_id = ?"))
        .bind(message_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected())
}
