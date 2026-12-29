use super::{begin_immediate, id_list};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, UserId};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, SqliteConnection, SqlitePool};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServerState {
    pub enabled: bool,
    pub updated_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    Done,
    Stale,
    Off,
    Private,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub guild_id: GuildId,
    pub guild_name: String,
    pub vanity: Option<String>,
    pub channel_id: ChannelId,
    pub name: String,
    pub topic: String,
    pub public_since: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageMessage {
    pub id: MessageId,
    pub author_id: UserId,
    pub content: String,
    pub edited: bool,
    pub reply_to: Option<MessageId>,
    pub spoiler: bool,
    pub embeds_suppressed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Latest,
    Before(MessageId),
    After(MessageId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageFile {
    pub id: AttachmentId,
    pub message_id: MessageId,
    pub picture: bool,
    pub veiled: bool,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicPicture {
    pub stored_name: String,
    pub content_type: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenRoom {
    pub channel_id: ChannelId,
    pub public_since: i64,
}

const PICTURE_TYPES: &str = "('image/png', 'image/jpeg', 'image/webp', 'image/gif')";
const MESSAGE_COLUMNS: &str =
    "id, author_id, content, edited, reply_to, spoiler, embeds_suppressed";

type MessageRow = (i64, i64, String, bool, Option<i64>, bool, bool);

fn map_message(row: MessageRow) -> PageMessage {
    let (id, author_id, content, edited, reply_to, spoiler, embeds_suppressed) = row;
    PageMessage {
        id: MessageId::from_u64(id as u64),
        author_id: UserId::from_u64(author_id as u64),
        content,
        edited,
        reply_to: reply_to.map(|id| MessageId::from_u64(id as u64)),
        spoiler,
        embeds_suppressed,
    }
}

pub async fn state_of(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<ServerState> {
    let row = sqlx::query_as::<_, (bool, i64)>(
        "SELECT enabled, updated_at FROM public_web_guilds WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row
        .map(|(enabled, updated_at)| ServerState {
            enabled,
            updated_at: Some(updated_at),
        })
        .unwrap_or_default())
}

async fn unchanged(
    connection: &mut SqliteConnection,
    guild: i64,
    read: Option<i64>,
) -> sqlx::Result<bool> {
    let stored: Option<i64> =
        sqlx::query_scalar("SELECT updated_at FROM public_web_guilds WHERE guild_id = ?")
            .bind(guild)
            .fetch_optional(connection)
            .await?;
    Ok(stored == read)
}

pub async fn set_enabled(
    pool: &SqlitePool,
    guild_id: GuildId,
    enabled: bool,
    read: Option<i64>,
    version: i64,
) -> sqlx::Result<bool> {
    let guild = guild_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    if enabled && !unchanged(&mut tx, guild, read).await? {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO public_web_guilds (guild_id, enabled, updated_at) VALUES (?, ?, ?)
         ON CONFLICT (guild_id) DO UPDATE SET
             enabled = excluded.enabled, updated_at = excluded.updated_at",
    )
    .bind(guild)
    .bind(enabled)
    .bind(version)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

#[derive(Clone, Copy, Debug)]
pub struct Switch {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub open: bool,
    pub opened_id: MessageId,
    pub read: Option<i64>,
    pub version: i64,
    pub now: i64,
}

pub async fn switch(pool: &SqlitePool, asked: Switch) -> sqlx::Result<Opening> {
    let guild = asked.guild_id.as_u64() as i64;
    let channel = asked.channel_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    if asked.open && !unchanged(&mut tx, guild, asked.read).await? {
        tx.rollback().await?;
        return Ok(Opening::Stale);
    }
    if asked.open {
        let (enabled, eligible) = sqlx::query_as::<_, (bool, bool)>(
            "SELECT EXISTS (SELECT 1 FROM public_web_guilds WHERE guild_id = ?1 AND enabled = 1),
                    EXISTS (SELECT 1 FROM public_web_eligible WHERE channel_id = ?2 AND guild_id = ?1)",
        )
        .bind(guild)
        .bind(channel)
        .fetch_one(&mut *tx)
        .await?;
        if !enabled || !eligible {
            tx.rollback().await?;
            return Ok(if enabled {
                Opening::Private
            } else {
                Opening::Off
            });
        }
        sqlx::query(
            "INSERT INTO public_web_channels (channel_id, guild_id, opened_id, public_since)
             VALUES (?1, ?2, MAX(?3, COALESCE((SELECT MAX(id) FROM messages WHERE channel_id = ?1), 0)), ?4)
             ON CONFLICT (channel_id) DO NOTHING",
        )
        .bind(channel)
        .bind(guild)
        .bind(asked.opened_id.as_u64() as i64)
        .bind(asked.now)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query("DELETE FROM public_web_channels WHERE channel_id = ? AND guild_id = ?")
            .bind(channel)
            .bind(guild)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE public_web_guilds SET updated_at = ? WHERE guild_id = ?")
        .bind(asked.version)
        .bind(guild)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Opening::Done)
}

pub async fn open_rooms(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<OpenRoom>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT channel_id, public_since FROM public_web_open WHERE guild_id = ? ORDER BY channel_id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(channel_id, public_since)| OpenRoom {
            channel_id: ChannelId::from_u64(channel_id as u64),
            public_since,
        })
        .collect())
}

pub async fn eligible_ids(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<ChannelId>> {
    let rows: Vec<i64> =
        sqlx::query_scalar("SELECT channel_id FROM public_web_eligible WHERE guild_id = ?")
            .bind(guild_id.as_u64() as i64)
            .fetch_all(pool)
            .await?;
    Ok(rows
        .into_iter()
        .map(|id| ChannelId::from_u64(id as u64))
        .collect())
}

pub async fn close_everything(pool: &SqlitePool) -> sqlx::Result<u64> {
    let mut tx = begin_immediate(pool).await?;
    let closed = sqlx::query("DELETE FROM public_web_channels")
        .execute(&mut *tx)
        .await?
        .rows_affected();
    sqlx::query("DELETE FROM public_web_closed")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(closed)
}

pub async fn close_in(database: &Path) -> sqlx::Result<u64> {
    let mut connection = SqliteConnectOptions::new()
        .filename(database)
        .create_if_missing(false)
        .connect()
        .await?;
    let known: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'public_web_channels')",
    )
    .fetch_one(&mut connection)
    .await?;
    let mut closed = 0;
    if known {
        closed = sqlx::query("DELETE FROM public_web_channels")
            .execute(&mut connection)
            .await?
            .rows_affected();
        sqlx::query("DELETE FROM public_web_closed")
            .execute(&mut connection)
            .await?;
    }
    connection.close().await?;
    Ok(closed)
}

pub async fn is_open(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<bool> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM public_web_open WHERE channel_id = ?")
            .bind(channel_id.as_u64() as i64)
            .fetch_optional(pool)
            .await?;
    Ok(found.is_some())
}

pub async fn take_closed(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<ChannelId>> {
    let guild = guild_id.as_u64() as i64;
    let waiting: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM public_web_closed WHERE guild_id = ? LIMIT 1")
            .bind(guild)
            .fetch_optional(pool)
            .await?;
    if waiting.is_none() {
        return Ok(Vec::new());
    }
    let rows: Vec<i64> =
        sqlx::query_scalar("DELETE FROM public_web_closed WHERE guild_id = ? RETURNING channel_id")
            .bind(guild)
            .fetch_all(pool)
            .await?;
    Ok(rows
        .into_iter()
        .map(|id| ChannelId::from_u64(id as u64))
        .collect())
}

pub async fn mark(pool: &SqlitePool, message_id: MessageId) -> sqlx::Result<bool> {
    let marked = sqlx::query(
        "UPDATE messages SET public_web = 1
         WHERE id = ?1 AND thread_id IS NULL AND expires_at IS NULL
           AND EXISTS (SELECT 1 FROM public_web_open o
                       WHERE o.channel_id = messages.channel_id AND o.opened_id < messages.id)",
    )
    .bind(message_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(marked.rows_affected() == 1)
}

pub async fn room(
    pool: &SqlitePool,
    slug: &str,
    channel_id: ChannelId,
) -> sqlx::Result<Option<Room>> {
    let numeric = rcord_proto::public_web::numeric_slug(slug);
    let row = sqlx::query_as::<_, (i64, String, Option<String>, String, String, i64)>(
        "SELECT o.guild_id, g.name,
                (SELECT v.slug FROM guild_vanities v WHERE v.guild_id = o.guild_id AND v.active = 1),
                c.name, c.topic, o.public_since
         FROM public_web_open o
         JOIN guilds g ON g.id = o.guild_id
         JOIN channels c ON c.id = o.channel_id
         WHERE o.channel_id = ?1
           AND CASE WHEN ?2 THEN CAST(o.guild_id AS TEXT) = ?3
                    ELSE EXISTS (SELECT 1 FROM guild_vanities v
                                 WHERE v.guild_id = o.guild_id AND v.active = 1 AND v.slug = ?3) END",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(numeric)
    .bind(slug)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(guild_id, guild_name, vanity, name, topic, public_since)| Room {
            guild_id: GuildId::from_u64(guild_id as u64),
            guild_name,
            vanity,
            channel_id,
            name,
            topic,
            public_since,
        },
    ))
}

pub async fn sitemap(pool: &SqlitePool, limit: i64) -> sqlx::Result<Vec<(String, ChannelId)>> {
    let rows = sqlx::query_as::<_, (i64, Option<String>, i64)>(
        "SELECT o.guild_id,
                (SELECT v.slug FROM guild_vanities v WHERE v.guild_id = o.guild_id AND v.active = 1),
                o.channel_id
         FROM public_web_open o ORDER BY o.guild_id, o.channel_id LIMIT ?",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild_id, vanity, channel_id)| {
            let slug = vanity
                .filter(|slug| !rcord_proto::public_web::numeric_slug(slug))
                .unwrap_or_else(|| (guild_id as u64).to_string());
            (slug, ChannelId::from_u64(channel_id as u64))
        })
        .collect())
}

pub async fn page(
    pool: &SqlitePool,
    channel_id: ChannelId,
    cursor: Cursor,
    limit: i64,
) -> sqlx::Result<Vec<PageMessage>> {
    let (clause, bound, order) = match cursor {
        Cursor::Latest => ("id < ?", i64::MAX, "DESC"),
        Cursor::Before(id) => ("id < ?", id.as_u64() as i64, "DESC"),
        Cursor::After(id) => ("id > ?", id.as_u64() as i64, "ASC"),
    };
    let rows = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM public_web_messages
         WHERE channel_id = ? AND {clause} ORDER BY id {order} LIMIT ?"
    ))
    .bind(channel_id.as_u64() as i64)
    .bind(bound)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let mut listed: Vec<PageMessage> = rows.into_iter().map(map_message).collect();
    if order == "DESC" {
        listed.reverse();
    }
    Ok(listed)
}

pub async fn shown_among(
    pool: &SqlitePool,
    channel_id: ChannelId,
    ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, PageMessage>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM public_web_messages
         WHERE channel_id = ? AND id IN (SELECT value FROM json_each(?))"
    ))
    .bind(channel_id.as_u64() as i64)
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(map_message)
        .map(|message| (message.id, message))
        .collect())
}

pub async fn names(
    pool: &SqlitePool,
    guild_id: GuildId,
    ids: &[UserId],
) -> sqlx::Result<HashMap<UserId, String>> {
    let rows = sqlx::query_as::<_, (i64, String)>(
        "SELECT user_id, name FROM public_web_names
         WHERE guild_id = ? AND user_id IN (SELECT value FROM json_each(?))",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name)| (UserId::from_u64(id as u64), name))
        .collect())
}

pub async fn shown_accounts(
    pool: &SqlitePool,
    guild_id: GuildId,
    usernames: &[String],
) -> sqlx::Result<HashMap<String, UserId>> {
    if usernames.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT u.username_canonical, u.id
         FROM guild_public_names p
         JOIN public_web_names n ON n.guild_id = p.guild_id AND n.user_id = p.user_id
         JOIN users u ON u.id = p.user_id
         WHERE p.guild_id = ? AND u.username_canonical IN (SELECT value FROM json_each(?))",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(serde_json::json!(usernames).to_string())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(name, id)| (name, UserId::from_u64(id as u64)))
        .collect())
}

pub async fn room_names(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<HashMap<ChannelId, String>> {
    let rows = sqlx::query_as::<_, (i64, String)>(
        "SELECT c.id, c.name FROM public_web_open o JOIN channels c ON c.id = o.channel_id
         WHERE o.guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name)| (ChannelId::from_u64(id as u64), name))
        .collect())
}

pub async fn files(pool: &SqlitePool, ids: &[MessageId]) -> sqlx::Result<Vec<PageFile>> {
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            i64,
            bool,
            bool,
            Option<i64>,
            Option<i64>,
            Option<String>,
        ),
    >(&format!(
        "SELECT a.id, a.message_id,
                a.encrypted = 0 AND a.width IS NOT NULL AND a.content_type IN {PICTURE_TYPES},
                a.spoiler = 1 OR a.sensitive = 1 OR m.spoiler = 1, a.width, a.height, a.description
         FROM attachments a JOIN public_web_messages m ON m.id = a.message_id
         WHERE a.message_id IN (SELECT value FROM json_each(?)) ORDER BY a.id"
    ))
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, message_id, picture, veiled, width, height, description)| PageFile {
                id: AttachmentId::from_u64(id as u64),
                message_id: MessageId::from_u64(message_id as u64),
                picture,
                veiled,
                width,
                height,
                description,
            },
        )
        .collect())
}

pub async fn extras(
    pool: &SqlitePool,
    ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, (bool, bool)>> {
    let rows = sqlx::query_as::<_, (i64, bool, bool)>(
        "SELECT value,
                EXISTS (SELECT 1 FROM polls p WHERE p.message_id = value),
                EXISTS (SELECT 1 FROM message_stickers s WHERE s.message_id = value)
         FROM json_each(?)",
    )
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, poll, sticker)| (MessageId::from_u64(id as u64), (poll, sticker)))
        .collect())
}

pub async fn picture(
    pool: &SqlitePool,
    attachment_id: AttachmentId,
) -> sqlx::Result<Option<PublicPicture>> {
    let row = sqlx::query_as::<_, (String, String)>(&format!(
        "SELECT a.stored_name, a.content_type
         FROM attachments a JOIN public_web_messages m ON m.id = a.message_id
         WHERE a.id = ? AND a.encrypted = 0 AND a.spoiler = 0 AND a.sensitive = 0
           AND a.width IS NOT NULL AND m.spoiler = 0 AND a.content_type IN {PICTURE_TYPES}"
    ))
    .bind(attachment_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(stored_name, content_type)| PublicPicture {
        stored_name,
        content_type,
    }))
}

pub async fn shows_name(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<(bool, String)>> {
    sqlx::query_as::<_, (bool, String)>(
        "SELECT EXISTS (SELECT 1 FROM public_web_names n WHERE n.guild_id = m.guild_id AND n.user_id = m.user_id),
                COALESCE(NULLIF(TRIM(m.nickname), ''), NULLIF(TRIM(u.display_name), ''), u.username)
         FROM guild_members m JOIN users u ON u.id = m.user_id
         WHERE m.guild_id = ? AND m.user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await
}

pub async fn set_name_shown(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    shown: bool,
    now: i64,
) -> sqlx::Result<bool> {
    let guild = guild_id.as_u64() as i64;
    let user = user_id.as_u64() as i64;
    if !shown {
        sqlx::query("DELETE FROM guild_public_names WHERE guild_id = ? AND user_id = ?")
            .bind(guild)
            .bind(user)
            .execute(pool)
            .await?;
        return Ok(true);
    }
    let stored = sqlx::query(
        "INSERT INTO guild_public_names (guild_id, user_id, shown_at)
         SELECT m.guild_id, m.user_id, ?3 FROM guild_members m
         WHERE m.guild_id = ?1 AND m.user_id = ?2
           AND NOT EXISTS (SELECT 1 FROM account_safety s WHERE s.user_id = ?2 AND s.protected = 1)
         ON CONFLICT (guild_id, user_id) DO UPDATE SET shown_at = excluded.shown_at",
    )
    .bind(guild)
    .bind(user)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(stored.rows_affected() == 1)
}

pub async fn exported_names(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<GuildId>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT guild_id FROM guild_public_names WHERE user_id = ? ORDER BY guild_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|id| GuildId::from_u64(id as u64))
        .collect())
}
