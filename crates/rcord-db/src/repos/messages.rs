use super::attachments::FileRevision;
use super::erasing::ERASED_ROOMS;
use super::message_apps::{self, said_by};
use super::reactions::Board;
use super::{attachments, begin_immediate, bookmarks, id_list, polls, read_states, reminders};
use rcord_proto::ids::{AttachmentId, ChannelId, MessageId, RoleId, ThreadId, UserId};
use rcord_proto::interaction::AppMessage;
use rcord_proto::layout;
use rcord_proto::rest::{HistoryWindow, Message};
use sqlx::{Executor, Sqlite, SqlitePool, Transaction};

pub(crate) type MessageRow = (
    i64,
    i64,
    i64,
    String,
    i32,
    Option<i64>,
    i32,
    i32,
    i32,
    Option<i64>,
    i32,
    Option<i64>,
    i32,
);

pub(crate) const MESSAGE_COLUMNS: &str =
    "id, channel_id, author_id, content, edited, reply_to, pinned, mention_everyone, embeds_suppressed, thread_id, silent, expires_at, spoiler";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    Channel(ChannelId),
    Thread(ThreadId),
}

impl Lane {
    const fn clause(self) -> &'static str {
        match self {
            Self::Channel(_) => "channel_id = ? AND thread_id IS NULL",
            Self::Thread(_) => "thread_id = ?",
        }
    }

    const fn key(self) -> i64 {
        match self {
            Self::Channel(id) | Self::Thread(id) => id.as_u64() as i64,
        }
    }
}

pub struct NewMessage<'a> {
    pub message: &'a Message,
    pub attachment_ids: &'a [AttachmentId],
    pub notified: &'a [UserId],
}

async fn insert_with<'e, E>(executor: E, msg: &Message) -> sqlx::Result<()>
where
    E: Executor<'e, Database = Sqlite>,
{
    sqlx::query(
        "INSERT INTO messages (id, channel_id, author_id, content, reply_to, edited, mention_everyone, thread_id, silent, expires_at, spoiler)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                 MAX(?, COALESCE((SELECT default_spoiler FROM channels WHERE id = ?), 0)))",
    )
    .bind(msg.id.as_u64() as i64)
    .bind(msg.channel_id.as_u64() as i64)
    .bind(msg.author_id.as_u64() as i64)
    .bind(&msg.content)
    .bind(msg.reply_to.map(|id| id.as_u64() as i64))
    .bind(msg.edited as i32)
    .bind(msg.mention_everyone as i32)
    .bind(msg.thread_id.map(|id| id.as_u64() as i64))
    .bind(msg.silent as i32)
    .bind(msg.expires_at)
    .bind(msg.spoiler as i32)
    .bind(msg.channel_id.as_u64() as i64)
    .execute(executor)
    .await?;
    Ok(())
}

async fn write_mentions(
    tx: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
    user_ids: &[UserId],
    role_ids: &[RoleId],
) -> sqlx::Result<()> {
    let id = message_id.as_u64() as i64;
    sqlx::query("DELETE FROM message_mentions WHERE message_id = ?")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM message_role_mentions WHERE message_id = ?")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    if !user_ids.is_empty() {
        sqlx::query(
            "INSERT OR IGNORE INTO message_mentions (message_id, user_id)
             SELECT ?, value FROM json_each(?)",
        )
        .bind(id)
        .bind(id_list(user_ids))
        .execute(&mut **tx)
        .await?;
    }
    if !role_ids.is_empty() {
        sqlx::query(
            "INSERT OR IGNORE INTO message_role_mentions (message_id, role_id)
             SELECT ?, value FROM json_each(?)",
        )
        .bind(id)
        .bind(id_list(role_ids))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn replace_mentions(
    tx: &mut Transaction<'static, Sqlite>,
    msg: &Message,
) -> sqlx::Result<()> {
    let user_ids: Vec<UserId> = msg.mentions.iter().map(|user| user.id).collect();
    write_mentions(tx, msg.id, &user_ids, &msg.mention_roles).await
}

pub async fn insert(pool: &SqlitePool, msg: &Message) -> sqlx::Result<()> {
    insert_with(pool, msg).await
}

pub async fn create(pool: &SqlitePool, draft: &NewMessage<'_>) -> sqlx::Result<bool> {
    let msg = draft.message;
    let mut tx = begin_immediate(pool).await?;
    insert_with(&mut *tx, msg).await?;
    replace_mentions(&mut tx, msg).await?;
    if let Some(poll) = &msg.poll {
        polls::insert(&mut tx, Board::Channel, msg.id, poll).await?;
    }
    if !attachments::link_to_message(&mut tx, draft.attachment_ids, msg.author_id, msg.id).await? {
        tx.rollback().await?;
        return Ok(false);
    }
    attachments::follow_message_spoiler(&mut tx, msg.id).await?;
    if msg.thread_id.is_none() {
        read_states::advance_author(&mut tx, msg.channel_id, msg.author_id, msg.id).await?;
        read_states::bump_mentions(&mut tx, msg.channel_id, msg.author_id, draft.notified).await?;
    }
    tx.commit().await?;
    Ok(true)
}

pub async fn by_ids(pool: &SqlitePool, ids: &[MessageId]) -> sqlx::Result<Vec<Message>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages
         WHERE deleted = 0 AND id IN (SELECT value FROM json_each(?))
           AND channel_id NOT IN {ERASED_ROOMS}"
    ))
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_message).collect())
}

pub async fn removed_in(
    pool: &SqlitePool,
    id: MessageId,
    channel_id: ChannelId,
    thread_id: Option<ThreadId>,
) -> sqlx::Result<bool> {
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM messages
         WHERE id = ? AND channel_id = ? AND thread_id IS ? AND deleted = 1",
    )
    .bind(id.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
    .bind(thread_id.map(|thread| thread.as_u64() as i64))
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

pub async fn get(pool: &SqlitePool, id: MessageId) -> sqlx::Result<Option<Message>> {
    let row = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages
         WHERE id = ? AND deleted = 0
           AND channel_id NOT IN {ERASED_ROOMS}"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_message))
}

async fn older(
    pool: &SqlitePool,
    lane: Lane,
    before: i64,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    let rows = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages
         WHERE {} AND deleted = 0 AND id < ?
         ORDER BY id DESC LIMIT ?",
        lane.clause()
    ))
    .bind(lane.key())
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let mut listed: Vec<Message> = rows.into_iter().map(map_message).collect();
    listed.reverse();
    Ok(listed)
}

async fn newer(
    pool: &SqlitePool,
    lane: Lane,
    from: i64,
    inclusive: bool,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    let rows = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages
         WHERE {} AND deleted = 0 AND (id > ? OR (? AND id = ?))
         ORDER BY id ASC LIMIT ?",
        lane.clause()
    ))
    .bind(lane.key())
    .bind(from)
    .bind(inclusive)
    .bind(from)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_message).collect())
}

pub fn around_split(limit: i64) -> (i64, i64) {
    let limit = limit.max(1);
    let before = (limit - 1) / 2;
    (before, limit - before)
}

async fn lane_history(
    pool: &SqlitePool,
    lane: Lane,
    window: HistoryWindow,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    match window {
        HistoryWindow::Latest => older(pool, lane, i64::MAX, limit).await,
        HistoryWindow::Before(id) => older(pool, lane, id.as_u64() as i64, limit).await,
        HistoryWindow::After(id) => newer(pool, lane, id.as_u64() as i64, false, limit).await,
        HistoryWindow::Around(id) => {
            let (before, from_target) = around_split(limit);
            let anchor = id.as_u64() as i64;
            let mut listed = older(pool, lane, anchor, before).await?;
            listed.extend(newer(pool, lane, anchor, true, from_target).await?);
            Ok(listed)
        }
    }
}

pub async fn history(
    pool: &SqlitePool,
    channel_id: ChannelId,
    window: HistoryWindow,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    lane_history(pool, Lane::Channel(channel_id), window, limit).await
}

pub async fn thread_history(
    pool: &SqlitePool,
    thread_id: ThreadId,
    window: HistoryWindow,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    lane_history(pool, Lane::Thread(thread_id), window, limit).await
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rewritten {
    Done(Vec<String>),
    Gone,
    Locked,
    ForeignFiles,
    MissingFiles,
}

pub async fn rewrite_from_app(
    pool: &SqlitePool,
    msg: &Message,
    app: &AppMessage,
    files: FileRevision<'_>,
) -> sqlx::Result<Rewritten> {
    let mut tx = begin_immediate(pool).await?;
    if app.layout.is_empty() && message_apps::is_laid_out(&mut tx, msg.id).await? {
        tx.rollback().await?;
        return Ok(Rewritten::Locked);
    }
    let touched = files.kept.is_some() || !files.added.is_empty();
    let mut removed = Vec::new();
    if touched {
        match attachments::revise_within(&mut tx, msg.id, msg.author_id, files).await? {
            Some(names) => removed = names,
            None => {
                tx.rollback().await?;
                return Ok(Rewritten::ForeignFiles);
            }
        }
    }
    let cited = layout::cited_files(&app.layout, false);
    if !attachments::holds_all(&mut tx, "message_id", msg.id, &cited).await? {
        tx.rollback().await?;
        return Ok(Rewritten::MissingFiles);
    }
    if !write_text(&mut tx, msg).await? {
        tx.rollback().await?;
        return Ok(Rewritten::Gone);
    }
    message_apps::save(&mut tx, msg.id, app).await?;
    tx.commit().await?;
    Ok(Rewritten::Done(removed))
}

async fn write_text(tx: &mut Transaction<'static, Sqlite>, msg: &Message) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE messages SET content = ?, edited = 1, mention_everyone = ?
         WHERE id = ? AND deleted = 0",
    )
    .bind(&msg.content)
    .bind(msg.mention_everyone as i32)
    .bind(msg.id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    if changed.rows_affected() == 0 {
        return Ok(false);
    }
    replace_mentions(tx, msg).await?;
    Ok(true)
}

pub async fn edit(pool: &SqlitePool, msg: &Message) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    if message_apps::is_laid_out(&mut tx, msg.id).await? || !write_text(&mut tx, msg).await? {
        tx.rollback().await?;
        return Ok(false);
    }
    tx.commit().await?;
    Ok(true)
}

pub async fn set_embeds_suppressed(
    pool: &SqlitePool,
    id: MessageId,
    suppressed: bool,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE messages SET embeds_suppressed = ? WHERE id = ? AND deleted = 0")
        .bind(suppressed as i32)
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn soft_delete(pool: &SqlitePool, msg: &Message) -> sqlx::Result<Vec<String>> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("UPDATE messages SET deleted = 1, pinned = 0 WHERE id = ?")
        .bind(msg.id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    read_states::forget_mentions(&mut tx, msg.channel_id, msg.id).await?;
    polls::discard(&mut tx, msg.id).await?;
    super::chat::discard(&mut tx, msg.id).await?;
    bookmarks::discard(&mut tx, msg.id).await?;
    reminders::discard(&mut tx, msg.id).await?;
    let stored = attachments::detach_from_message(&mut tx, "message_id", msg.id).await?;
    tx.commit().await?;
    Ok(stored)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Purged {
    pub channels: Vec<(ChannelId, Vec<MessageId>)>,
    pub stored: Vec<String>,
}

impl Purged {
    pub fn count(&self) -> usize {
        self.channels.iter().map(|(_, ids)| ids.len()).sum()
    }
}

async fn erase(
    tx: &mut Transaction<'static, Sqlite>,
    rows: Vec<(i64, i64)>,
) -> sqlx::Result<Purged> {
    let mut purged = Purged::default();
    for (id, channel_id) in rows {
        let message_id = MessageId::from_u64(id as u64);
        let channel_id = ChannelId::from_u64(channel_id as u64);
        sqlx::query("UPDATE messages SET deleted = 1, pinned = 0 WHERE id = ?")
            .bind(id)
            .execute(&mut **tx)
            .await?;
        read_states::forget_mentions(tx, channel_id, message_id).await?;
        polls::discard(tx, message_id).await?;
        super::chat::discard(tx, message_id).await?;
        bookmarks::discard(tx, message_id).await?;
        reminders::discard(tx, message_id).await?;
        purged
            .stored
            .extend(attachments::detach_from_message(tx, "message_id", message_id).await?);
        match purged.channels.last_mut() {
            Some((channel, ids)) if *channel == channel_id => ids.push(message_id),
            _ => purged.channels.push((channel_id, vec![message_id])),
        }
    }
    Ok(purged)
}

pub async fn soft_delete_many(
    pool: &SqlitePool,
    channel_id: ChannelId,
    ids: &[MessageId],
) -> sqlx::Result<Purged> {
    let mut tx = begin_immediate(pool).await?;
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT id, channel_id FROM messages
         WHERE channel_id = ? AND deleted = 0 AND id IN (SELECT value FROM json_each(?))
         ORDER BY id",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(id_list(ids))
    .fetch_all(&mut *tx)
    .await?;
    let purged = erase(&mut tx, rows).await?;
    tx.commit().await?;
    Ok(purged)
}

pub async fn purge_author(
    pool: &SqlitePool,
    guild_id: rcord_proto::ids::GuildId,
    author_id: UserId,
    window_secs: u32,
) -> sqlx::Result<Purged> {
    if window_secs == 0 {
        return Ok(Purged::default());
    }
    let mut tx = begin_immediate(pool).await?;
    let rows = sqlx::query_as::<_, (i64, i64)>(&format!(
        "SELECT m.id, m.channel_id FROM ({}) said
             CROSS JOIN messages m ON m.id = said.id
             JOIN channels c ON c.id = m.channel_id
             WHERE c.guild_id = ?1 AND m.deleted = 0
               AND m.created_at >= datetime('now', ?3)
               AND NOT EXISTS (SELECT 1 FROM automod_alerts a WHERE a.message_id = m.id)
             ORDER BY m.channel_id, m.id",
        said_by("?2")
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(author_id.as_u64() as i64)
    .bind(format!("-{window_secs} seconds"))
    .fetch_all(&mut *tx)
    .await?;
    let purged = erase(&mut tx, rows).await?;
    tx.commit().await?;
    Ok(purged)
}

pub(crate) fn map_message(row: MessageRow) -> Message {
    let (
        id,
        channel_id,
        author_id,
        content,
        edited,
        reply_to,
        pinned,
        mention_everyone,
        embeds_suppressed,
        thread_id,
        silent,
        expires_at,
        spoiler,
    ) = row;
    Message {
        edited: edited != 0,
        reply_to: reply_to.map(|id| MessageId::from_u64(id as u64)),
        pinned: pinned != 0,
        mention_everyone: mention_everyone != 0,
        embeds_suppressed: embeds_suppressed != 0,
        thread_id: thread_id.map(|id| ThreadId::from_u64(id as u64)),
        silent: silent != 0,
        expires_at,
        spoiler: spoiler != 0,
        ..Message::plain(
            MessageId::from_u64(id as u64),
            ChannelId::from_u64(channel_id as u64),
            UserId::from_u64(author_id as u64),
            content,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_around_a_message_keep_it_near_the_middle() {
        assert_eq!(around_split(1), (0, 1));
        assert_eq!(around_split(2), (0, 2));
        assert_eq!(around_split(3), (1, 2));
        assert_eq!(around_split(50), (24, 26));
        assert_eq!(around_split(100), (49, 51));
        assert_eq!(around_split(0), (0, 1));
    }

    #[test]
    fn rows_map_to_messages_without_their_related_lists() {
        let message = map_message((
            5,
            2,
            7,
            "salut".into(),
            1,
            Some(4),
            1,
            1,
            1,
            Some(9),
            1,
            Some(1_700_000_300),
            1,
        ));
        assert!(message.embeds_suppressed);
        assert!(message.spoiler);
        assert!(message.silent);
        assert_eq!(message.expires_at, Some(1_700_000_300));
        assert!(message.embeds.is_empty());
        assert_eq!(message.thread_id, Some(ThreadId::from_u64(9)));
        assert_eq!(message.thread, None);
        let plain = map_message((5, 2, 7, "salut".into(), 0, None, 0, 0, 0, None, 0, None, 0));
        assert!(!plain.embeds_suppressed);
        assert!(!plain.spoiler);
        assert!(!plain.silent);
        assert_eq!(plain.expires_at, None);
        assert_eq!(plain.thread_id, None);
        assert_eq!(
            Lane::Channel(ChannelId::from_u64(2)).clause(),
            "channel_id = ? AND thread_id IS NULL"
        );
        assert_eq!(
            Lane::Thread(ThreadId::from_u64(9)).clause(),
            "thread_id = ?"
        );
        assert_eq!(Lane::Thread(ThreadId::from_u64(9)).key(), 9);
        assert_eq!(message.id, MessageId::from_u64(5));
        assert!(message.edited);
        assert!(message.pinned);
        assert!(message.mention_everyone);
        assert_eq!(message.reply_to, Some(MessageId::from_u64(4)));
        assert!(message.attachments.is_empty());
        assert!(message.mentions.is_empty());
        assert!(message.mention_roles.is_empty());
    }
}
