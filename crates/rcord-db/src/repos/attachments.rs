use super::erasing::outlives;
use super::id_list;
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, UserId};
use sqlx::{Sqlite, SqliteConnection, SqlitePool, Transaction};
use std::collections::HashMap;

const COLUMNS: &str = "id, message_id, dm_message_id, uploader_id, filename, stored_name, content_type, size_bytes, width, height, thumb_path, duration_ms, waveform, spoiler | (encrypted << 1) | (animated << 2)
     | ((sensitive OR EXISTS (SELECT 1 FROM messages m JOIN channels c ON c.id = m.channel_id
                              WHERE m.id = attachments.message_id AND c.nsfw = 1)) << 3), description";

const SPOILER_FLAG: i64 = 1;
const ENCRYPTED_FLAG: i64 = 2;
const ANIMATED_FLAG: i64 = 4;
const SENSITIVE_FLAG: i64 = 8;

type AttachmentRow = (
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    String,
    String,
    Option<String>,
    i64,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<i64>,
    Option<String>,
    i64,
    Option<String>,
);
type ReservedRow = (
    i64,
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    String,
    String,
    Option<String>,
    i64,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<i64>,
    Option<String>,
    i64,
    Option<String>,
);
type ScopeRow = (
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i32>,
    Option<i64>,
    Option<i32>,
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLabel {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredAttachment {
    pub id: AttachmentId,
    pub message_id: Option<MessageId>,
    pub dm_message_id: Option<MessageId>,
    pub uploader_id: Option<UserId>,
    pub filename: String,
    pub stored_name: String,
    pub content_type: Option<String>,
    pub size_bytes: i64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub thumb_path: Option<String>,
    pub duration_ms: Option<u32>,
    pub waveform: Option<String>,
    pub spoiler: bool,
    pub sensitive: bool,
    pub encrypted: bool,
    pub animated: bool,
    pub description: Option<String>,
}

impl StoredAttachment {
    pub fn owner_message(&self) -> Option<MessageId> {
        self.message_id.or(self.dm_message_id)
    }

    pub fn file_names(&self) -> Vec<String> {
        std::iter::once(self.stored_name.clone())
            .chain(self.thumb_path.clone())
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentScope {
    Channel {
        guild_id: GuildId,
        channel_id: ChannelId,
    },
    Dm(ChannelId),
    Pending(Option<UserId>),
    Removed(Option<GuildId>),
}

fn dimension(value: Option<i64>) -> Option<u32> {
    value.and_then(|value| u32::try_from(value).ok())
}

fn map_attachment(row: AttachmentRow) -> StoredAttachment {
    let (
        id,
        message_id,
        dm_message_id,
        uploader_id,
        filename,
        stored_name,
        content_type,
        size_bytes,
        width,
        height,
        thumb_path,
        duration_ms,
        waveform,
        flags,
        description,
    ) = row;
    StoredAttachment {
        id: AttachmentId::from_u64(id as u64),
        message_id: message_id.map(|id| MessageId::from_u64(id as u64)),
        dm_message_id: dm_message_id.map(|id| MessageId::from_u64(id as u64)),
        uploader_id: uploader_id.map(|id| UserId::from_u64(id as u64)),
        filename,
        stored_name,
        content_type,
        size_bytes,
        width: dimension(width),
        height: dimension(height),
        thumb_path,
        duration_ms: dimension(duration_ms),
        waveform,
        spoiler: flags & SPOILER_FLAG != 0,
        sensitive: flags & SENSITIVE_FLAG != 0,
        encrypted: flags & ENCRYPTED_FLAG != 0,
        animated: flags & ANIMATED_FLAG != 0,
        description,
    }
}

fn resolve_scope(row: ScopeRow) -> AttachmentScope {
    let (uploader_id, channel_id, guild_id, deleted, dm_id, dm_deleted) = row;
    match (channel_id, guild_id, dm_id) {
        (Some(channel_id), Some(guild_id), _) if deleted == Some(0) => AttachmentScope::Channel {
            guild_id: GuildId::from_u64(guild_id as u64),
            channel_id: ChannelId::from_u64(channel_id as u64),
        },
        (None, _, Some(dm_id)) if dm_deleted == Some(0) => {
            AttachmentScope::Dm(ChannelId::from_u64(dm_id as u64))
        }
        (None, _, None) if deleted.is_none() && dm_deleted.is_none() => {
            AttachmentScope::Pending(uploader_id.map(|id| UserId::from_u64(id as u64)))
        }
        _ => AttachmentScope::Removed(guild_id.map(|id| GuildId::from_u64(id as u64))),
    }
}

pub async fn insert_pending(pool: &SqlitePool, attachment: &StoredAttachment) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO attachments
             (id, uploader_id, filename, stored_name, content_type, size_bytes, width, height, thumb_path, duration_ms, waveform, spoiler, encrypted, animated, description, sensitive)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(attachment.id.as_u64() as i64)
    .bind(attachment.uploader_id.map(|id| id.as_u64() as i64))
    .bind(&attachment.filename)
    .bind(&attachment.stored_name)
    .bind(&attachment.content_type)
    .bind(attachment.size_bytes)
    .bind(attachment.width.map(i64::from))
    .bind(attachment.height.map(i64::from))
    .bind(&attachment.thumb_path)
    .bind(attachment.duration_ms.map(i64::from))
    .bind(&attachment.waveform)
    .bind(i32::from(attachment.spoiler))
    .bind(i32::from(attachment.encrypted))
    .bind(i32::from(attachment.animated))
    .bind(&attachment.description)
    .bind(attachment.sensitive)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn insert_pending_within(
    pool: &SqlitePool,
    attachment: &StoredAttachment,
    max_pending: i64,
) -> sqlx::Result<bool> {
    let uploader = attachment.uploader_id.map(|id| id.as_u64() as i64);
    let inserted = sqlx::query(
        "INSERT INTO attachments
             (id, uploader_id, filename, stored_name, content_type, size_bytes, width, height, thumb_path, duration_ms, waveform, spoiler, encrypted, animated, description, sensitive)
         SELECT ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?
         WHERE (SELECT COUNT(*) FROM attachments
                WHERE uploader_id = ? AND message_id IS NULL AND dm_message_id IS NULL
                  AND scheduled_message_id IS NULL) < ?",
    )
    .bind(attachment.id.as_u64() as i64)
    .bind(uploader)
    .bind(&attachment.filename)
    .bind(&attachment.stored_name)
    .bind(&attachment.content_type)
    .bind(attachment.size_bytes)
    .bind(attachment.width.map(i64::from))
    .bind(attachment.height.map(i64::from))
    .bind(&attachment.thumb_path)
    .bind(attachment.duration_ms.map(i64::from))
    .bind(&attachment.waveform)
    .bind(i32::from(attachment.spoiler))
    .bind(i32::from(attachment.encrypted))
    .bind(i32::from(attachment.animated))
    .bind(&attachment.description)
    .bind(attachment.sensitive)
    .bind(uploader)
    .bind(max_pending)
    .execute(pool)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

pub async fn set_pending_veil(
    pool: &SqlitePool,
    id: AttachmentId,
    uploader_id: UserId,
    spoiler: Option<bool>,
    sensitive: Option<bool>,
) -> sqlx::Result<Option<StoredAttachment>> {
    let row = sqlx::query_as::<_, AttachmentRow>(&format!(
        "UPDATE attachments SET spoiler = COALESCE(?, spoiler), sensitive = COALESCE(?, sensitive)
         WHERE id = ? AND uploader_id = ? AND message_id IS NULL AND dm_message_id IS NULL
           AND scheduled_message_id IS NULL AND encrypted = 0
         RETURNING {COLUMNS}"
    ))
    .bind(spoiler)
    .bind(sensitive)
    .bind(id.as_u64() as i64)
    .bind(uploader_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_attachment))
}

pub async fn copy_onto_pending(
    pool: &SqlitePool,
    source: AttachmentId,
    copy: AttachmentId,
    uploader_id: UserId,
) -> sqlx::Result<bool> {
    let copied = sqlx::query(
        "UPDATE attachments
         SET (content_type, size_bytes, width, height, duration_ms, waveform, animated, description) =
             (SELECT content_type, size_bytes, width, height, duration_ms, waveform, animated, description
              FROM attachments AS source WHERE source.id = ?1),
             thumb_path = CASE
                 WHEN (SELECT thumb_path FROM attachments AS source WHERE source.id = ?1) IS NULL THEN NULL
                 ELSE thumb_path
             END,
             sensitive = sensitive OR EXISTS (
                 SELECT 1 FROM attachments AS source
                 LEFT JOIN messages m ON m.id = source.message_id
                 LEFT JOIN channels c ON c.id = m.channel_id
                 WHERE source.id = ?1 AND (source.sensitive = 1 OR c.nsfw = 1))
         WHERE id = ?2 AND uploader_id = ?3 AND message_id IS NULL AND dm_message_id IS NULL
           AND scheduled_message_id IS NULL AND encrypted = 0
           AND EXISTS (SELECT 1 FROM attachments AS source WHERE source.id = ?1)",
    )
    .bind(source.as_u64() as i64)
    .bind(copy.as_u64() as i64)
    .bind(uploader_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(copied.rows_affected() == 1)
}

pub async fn get(pool: &SqlitePool, id: AttachmentId) -> sqlx::Result<Option<StoredAttachment>> {
    let standing = outlives("attachments.message_id");
    let row = sqlx::query_as::<_, AttachmentRow>(&format!(
        "SELECT {COLUMNS} FROM attachments WHERE id = ? AND {standing}"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_attachment))
}

pub async fn labels(
    pool: &SqlitePool,
    uploader_id: UserId,
    ids: &[AttachmentId],
) -> sqlx::Result<Vec<FileLabel>> {
    let mut read = Vec::with_capacity(ids.len());
    for id in ids {
        let found = sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT filename, description FROM attachments WHERE id = ? AND uploader_id = ?",
        )
        .bind(id.as_u64() as i64)
        .bind(uploader_id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
        read.extend(found.map(|(name, description)| FileLabel { name, description }));
    }
    Ok(read)
}

pub async fn scope(pool: &SqlitePool, id: AttachmentId) -> sqlx::Result<Option<AttachmentScope>> {
    let row = sqlx::query_as::<_, ScopeRow>(
        "SELECT a.uploader_id, m.channel_id, NULLIF(c.guild_id, 0), m.deleted, d.dm_id, d.deleted
         FROM attachments a
         LEFT JOIN messages m ON m.id = a.message_id
         LEFT JOIN channels c ON c.id = m.channel_id
         LEFT JOIN dm_messages d ON d.id = a.dm_message_id
         WHERE a.id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(resolve_scope))
}

pub async fn for_messages(
    pool: &SqlitePool,
    message_ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, Vec<StoredAttachment>>> {
    grouped(pool, "message_id", message_ids).await
}

pub async fn for_dm_messages(
    pool: &SqlitePool,
    message_ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, Vec<StoredAttachment>>> {
    grouped(pool, "dm_message_id", message_ids).await
}

async fn grouped(
    pool: &SqlitePool,
    column: &str,
    message_ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, Vec<StoredAttachment>>> {
    let mut by_message: HashMap<MessageId, Vec<StoredAttachment>> = HashMap::new();
    if message_ids.is_empty() {
        return Ok(by_message);
    }
    let rows = sqlx::query_as::<_, AttachmentRow>(&format!(
        "SELECT {COLUMNS} FROM attachments
         WHERE {column} IN (SELECT value FROM json_each(?))
         ORDER BY id"
    ))
    .bind(id_list(message_ids))
    .fetch_all(pool)
    .await?;
    for attachment in rows.into_iter().map(map_attachment) {
        if let Some(message_id) = attachment.owner_message() {
            by_message.entry(message_id).or_default().push(attachment);
        }
    }
    Ok(by_message)
}

async fn link(
    tx: &mut Transaction<'static, Sqlite>,
    column: &str,
    ids: &[AttachmentId],
    uploader_id: UserId,
    message_id: MessageId,
    encrypted: bool,
) -> sqlx::Result<bool> {
    if ids.is_empty() {
        return Ok(true);
    }
    let linked = sqlx::query(&format!(
        "UPDATE attachments SET {column} = ?
         WHERE id IN (SELECT value FROM json_each(?))
           AND uploader_id = ?
           AND message_id IS NULL
           AND dm_message_id IS NULL
           AND scheduled_message_id IS NULL
           AND encrypted = ?"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(id_list(ids))
    .bind(uploader_id.as_u64() as i64)
    .bind(i32::from(encrypted))
    .execute(&mut **tx)
    .await?
    .rows_affected();
    Ok(linked == ids.len() as u64)
}

pub(crate) async fn link_to_message(
    tx: &mut Transaction<'static, Sqlite>,
    ids: &[AttachmentId],
    uploader_id: UserId,
    message_id: MessageId,
) -> sqlx::Result<bool> {
    link(tx, "message_id", ids, uploader_id, message_id, false).await
}

#[derive(Clone, Copy, Debug)]
pub struct FileRevision<'a> {
    pub kept: Option<&'a [AttachmentId]>,
    pub added: &'a [AttachmentId],
    pub max: usize,
}

pub async fn revise_files(
    pool: &SqlitePool,
    message_id: MessageId,
    uploader_id: UserId,
    kept: Option<&[AttachmentId]>,
    added: &[AttachmentId],
    max: usize,
) -> sqlx::Result<Option<Vec<String>>> {
    let revision = FileRevision { kept, added, max };
    let mut tx = super::begin_immediate(pool).await?;
    let removed = revise_within(&mut tx, message_id, uploader_id, revision).await?;
    if removed.is_some() {
        tx.commit().await?;
    } else {
        tx.rollback().await?;
    }
    Ok(removed)
}

pub(crate) async fn revise_within(
    tx: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
    uploader_id: UserId,
    FileRevision { kept, added, max }: FileRevision<'_>,
) -> sqlx::Result<Option<Vec<String>>> {
    let removed = match kept {
        Some(kept) => {
            let rows = sqlx::query_as::<_, (String, Option<String>)>(
                "DELETE FROM attachments
                 WHERE message_id = ? AND id NOT IN (SELECT value FROM json_each(?))
                 RETURNING stored_name, thumb_path",
            )
            .bind(message_id.as_u64() as i64)
            .bind(id_list(kept))
            .fetch_all(&mut **tx)
            .await?;
            flatten_names(rows)
        }
        None => Vec::new(),
    };
    if !link(tx, "message_id", added, uploader_id, message_id, false).await? {
        return Ok(None);
    }
    follow_message_spoiler(tx, message_id).await?;
    let held: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachments WHERE message_id = ?")
        .bind(message_id.as_u64() as i64)
        .fetch_one(&mut **tx)
        .await?;
    Ok((usize::try_from(held).unwrap_or(usize::MAX) <= max).then_some(removed))
}

pub(crate) async fn veil_named(
    connection: &mut SqliteConnection,
    column: &str,
    message_id: MessageId,
    names: &[String],
) -> sqlx::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    sqlx::query(&format!(
        "UPDATE attachments SET spoiler = 1
         WHERE {column} = ? AND filename IN (SELECT value FROM json_each(?))"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(name_list(names))
    .execute(connection)
    .await?;
    Ok(())
}

pub(crate) async fn unveil_named(
    connection: &mut SqliteConnection,
    column: &str,
    message_id: MessageId,
    names: &[String],
) -> sqlx::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    sqlx::query(&format!(
        "UPDATE attachments SET spoiler = 0
         WHERE {column} = ?1 AND filename IN (SELECT value FROM json_each(?2))
           AND NOT EXISTS (SELECT 1 FROM messages WHERE id = ?1 AND spoiler = 1)"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(name_list(names))
    .execute(connection)
    .await?;
    Ok(())
}

pub(crate) async fn holds_all(
    connection: &mut SqliteConnection,
    column: &str,
    message_id: MessageId,
    names: &[String],
) -> sqlx::Result<bool> {
    if names.is_empty() {
        return Ok(true);
    }
    let held: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(DISTINCT filename) FROM attachments
         WHERE {column} = ? AND filename IN (SELECT value FROM json_each(?))"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(name_list(names))
    .fetch_one(connection)
    .await?;
    Ok(usize::try_from(held).is_ok_and(|held| held == names.len()))
}

fn name_list(names: &[String]) -> String {
    serde_json::Value::from(names.to_vec()).to_string()
}

pub(crate) async fn link_to_dm_message(
    tx: &mut Transaction<'static, Sqlite>,
    ids: &[AttachmentId],
    uploader_id: UserId,
    message_id: MessageId,
    encrypted: bool,
) -> sqlx::Result<bool> {
    link(tx, "dm_message_id", ids, uploader_id, message_id, encrypted).await
}

pub(crate) async fn detach_from_message(
    tx: &mut Transaction<'static, Sqlite>,
    column: &str,
    message_id: MessageId,
) -> sqlx::Result<Vec<String>> {
    let rows = sqlx::query_as::<_, (String, Option<String>)>(&format!(
        "DELETE FROM attachments WHERE {column} = ? RETURNING stored_name, thumb_path"
    ))
    .bind(message_id.as_u64() as i64)
    .fetch_all(&mut **tx)
    .await?;
    Ok(flatten_names(rows))
}

pub(crate) fn flatten_names(rows: Vec<(String, Option<String>)>) -> Vec<String> {
    rows.into_iter()
        .flat_map(|(stored_name, thumb_path)| std::iter::once(stored_name).chain(thumb_path))
        .collect()
}

pub async fn count_pending(pool: &SqlitePool, uploader_id: UserId) -> sqlx::Result<i64> {
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM attachments
         WHERE uploader_id = ? AND message_id IS NULL AND dm_message_id IS NULL
           AND scheduled_message_id IS NULL",
    )
    .bind(uploader_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

pub async fn delete_pending(
    pool: &SqlitePool,
    id: AttachmentId,
    uploader_id: UserId,
) -> sqlx::Result<Option<Vec<String>>> {
    let row = sqlx::query_as::<_, (String, Option<String>)>(
        "DELETE FROM attachments
         WHERE id = ? AND uploader_id = ? AND message_id IS NULL AND dm_message_id IS NULL
           AND scheduled_message_id IS NULL
         RETURNING stored_name, thumb_path",
    )
    .bind(id.as_u64() as i64)
    .bind(uploader_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| flatten_names(vec![row])))
}

pub(crate) async fn follow_message_spoiler(
    tx: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE attachments SET spoiler = 1
         WHERE message_id = ?1 AND spoiler = 0
           AND EXISTS (SELECT 1 FROM messages WHERE id = ?1 AND spoiler = 1)",
    )
    .bind(message_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE attachments SET sensitive = 1
         WHERE message_id = ?1 AND sensitive = 0
           AND EXISTS (SELECT 1 FROM messages m JOIN channels c ON c.id = m.channel_id
                       WHERE m.id = ?1 AND c.nsfw = 1)",
    )
    .bind(message_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn mark_sensitive(
    pool: &SqlitePool,
    message_id: MessageId,
    sensitive: bool,
) -> sqlx::Result<bool> {
    let marked = sqlx::query(
        "UPDATE attachments SET sensitive = ?1 WHERE message_id = ?2 AND sensitive <> ?1",
    )
    .bind(sensitive)
    .bind(message_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(marked.rows_affected() > 0)
}

pub(crate) async fn reserve(
    tx: &mut Transaction<'static, Sqlite>,
    ids: &[AttachmentId],
    uploader_id: UserId,
    scheduled_id: i64,
) -> sqlx::Result<bool> {
    if ids.is_empty() {
        return Ok(true);
    }
    let reserved = sqlx::query(
        "UPDATE attachments SET scheduled_message_id = ?
         WHERE id IN (SELECT value FROM json_each(?))
           AND uploader_id = ?
           AND message_id IS NULL
           AND dm_message_id IS NULL
           AND scheduled_message_id IS NULL
           AND encrypted = 0",
    )
    .bind(scheduled_id)
    .bind(id_list(ids))
    .bind(uploader_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    Ok(reserved == ids.len() as u64)
}

pub(crate) async fn drop_reserved_except(
    tx: &mut Transaction<'static, Sqlite>,
    scheduled_id: i64,
    kept: &[AttachmentId],
) -> sqlx::Result<Vec<String>> {
    let rows = sqlx::query_as::<_, (String, Option<String>)>(
        "DELETE FROM attachments
         WHERE scheduled_message_id = ?
           AND id NOT IN (SELECT value FROM json_each(?))
         RETURNING stored_name, thumb_path",
    )
    .bind(scheduled_id)
    .bind(id_list(kept))
    .fetch_all(&mut **tx)
    .await?;
    Ok(flatten_names(rows))
}

pub(crate) async fn release_reserved(
    tx: &mut Transaction<'static, Sqlite>,
    scheduled_id: i64,
) -> sqlx::Result<Vec<AttachmentId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "UPDATE attachments SET scheduled_message_id = NULL
         WHERE scheduled_message_id = ?
           AND message_id IS NULL AND dm_message_id IS NULL
         RETURNING id",
    )
    .bind(scheduled_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut ids: Vec<AttachmentId> = rows
        .into_iter()
        .map(|(id,)| AttachmentId::from_u64(id as u64))
        .collect();
    ids.sort();
    Ok(ids)
}

pub async fn discard_unsent(
    pool: &SqlitePool,
    uploader_id: UserId,
    ids: &[AttachmentId],
) -> sqlx::Result<Vec<String>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, (String, Option<String>)>(
        "DELETE FROM attachments
         WHERE id IN (SELECT value FROM json_each(?))
           AND uploader_id = ?
           AND message_id IS NULL AND dm_message_id IS NULL AND scheduled_message_id IS NULL
         RETURNING stored_name, thumb_path",
    )
    .bind(id_list(ids))
    .bind(uploader_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(flatten_names(rows))
}

pub(crate) async fn reserved_for(
    pool: &SqlitePool,
    scheduled_ids: &[i64],
) -> sqlx::Result<HashMap<i64, Vec<StoredAttachment>>> {
    let mut by_schedule: HashMap<i64, Vec<StoredAttachment>> = HashMap::new();
    if scheduled_ids.is_empty() {
        return Ok(by_schedule);
    }
    let list = serde_json::to_string(scheduled_ids).unwrap_or_else(|_| "[]".into());
    let rows = sqlx::query_as::<_, ReservedRow>(&format!(
        "SELECT scheduled_message_id, {COLUMNS} FROM attachments
         WHERE scheduled_message_id IN (SELECT value FROM json_each(?))
         ORDER BY id"
    ))
    .bind(list)
    .fetch_all(pool)
    .await?;
    for row in rows {
        let (
            scheduled,
            id,
            message_id,
            dm_message_id,
            uploader_id,
            filename,
            stored_name,
            content_type,
            size_bytes,
            width,
            height,
            thumb_path,
            duration_ms,
            waveform,
            flags,
            description,
        ) = row;
        by_schedule
            .entry(scheduled)
            .or_default()
            .push(map_attachment((
                id,
                message_id,
                dm_message_id,
                uploader_id,
                filename,
                stored_name,
                content_type,
                size_bytes,
                width,
                height,
                thumb_path,
                duration_ms,
                waveform,
                flags,
                description,
            )));
    }
    Ok(by_schedule)
}

pub async fn take_orphans(pool: &SqlitePool, older_than_secs: i64) -> sqlx::Result<Vec<String>> {
    let rows = sqlx::query_as::<_, (String, Option<String>)>(
        "DELETE FROM attachments
         WHERE message_id IS NULL AND dm_message_id IS NULL AND scheduled_message_id IS NULL
           AND created_at <= datetime('now', ?)
           AND NOT EXISTS (
               SELECT 1 FROM scheduled_messages sending
               WHERE sending.author_id = attachments.uploader_id AND sending.status = 'sending'
           )
         RETURNING stored_name, thumb_path",
    )
    .bind(format!("-{} seconds", older_than_secs.max(0)))
    .fetch_all(pool)
    .await?;
    Ok(flatten_names(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_follow_the_owning_message_and_its_deletion() {
        assert_eq!(
            resolve_scope((Some(7), Some(20), Some(10), Some(0), None, None)),
            AttachmentScope::Channel {
                guild_id: GuildId::from_u64(10),
                channel_id: ChannelId::from_u64(20),
            }
        );
        assert_eq!(
            resolve_scope((Some(7), Some(20), Some(10), Some(1), None, None)),
            AttachmentScope::Removed(Some(GuildId::from_u64(10)))
        );
        assert_eq!(
            resolve_scope((Some(7), None, None, None, Some(30), Some(0))),
            AttachmentScope::Dm(ChannelId::from_u64(30))
        );
        assert_eq!(
            resolve_scope((Some(7), None, None, None, Some(30), Some(1))),
            AttachmentScope::Removed(None)
        );
        assert_eq!(
            resolve_scope((Some(7), None, None, None, None, None)),
            AttachmentScope::Pending(Some(UserId::from_u64(7)))
        );
        assert_eq!(
            resolve_scope((None, None, None, None, None, None)),
            AttachmentScope::Pending(None)
        );
    }

    #[test]
    fn file_names_list_the_original_and_its_thumbnail() {
        let rows = vec![
            ("100".to_string(), Some("100_tj".to_string())),
            ("101".to_string(), None),
        ];
        assert_eq!(flatten_names(rows), ["100", "100_tj", "101"]);
        let attachment = map_attachment((
            100,
            Some(5),
            None,
            Some(7),
            "photo.png".into(),
            "100".into(),
            Some("image/png".into()),
            42,
            Some(640),
            Some(-1),
            Some("100_tp".into()),
            Some(1_500),
            None,
            SPOILER_FLAG | ANIMATED_FLAG,
            Some("Un chat roux".into()),
        ));
        assert!(attachment.spoiler);
        assert!(!attachment.encrypted && attachment.animated);
        assert_eq!(attachment.description.as_deref(), Some("Un chat roux"));
        assert_eq!(attachment.owner_message(), Some(MessageId::from_u64(5)));
        assert_eq!(attachment.width, Some(640));
        assert_eq!(attachment.height, None);
        assert_eq!(attachment.file_names(), ["100", "100_tp"]);
    }
}
