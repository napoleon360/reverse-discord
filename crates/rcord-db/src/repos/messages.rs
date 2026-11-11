use super::{attachments, begin_immediate, id_list, read_states};
use rcord_proto::ids::{AttachmentId, ChannelId, MessageId, RoleId, UserId};
use rcord_proto::rest::{HistoryWindow, Message};
use sqlx::{Executor, Sqlite, SqlitePool, Transaction};

pub(crate) type MessageRow = (i64, i64, i64, String, i32, Option<i64>, i32, i32);

pub(crate) const MESSAGE_COLUMNS: &str =
    "id, channel_id, author_id, content, edited, reply_to, pinned, mention_everyone";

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
        "INSERT INTO messages (id, channel_id, author_id, content, reply_to, edited, mention_everyone)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(msg.id.as_u64() as i64)
    .bind(msg.channel_id.as_u64() as i64)
    .bind(msg.author_id.as_u64() as i64)
    .bind(&msg.content)
    .bind(msg.reply_to.map(|id| id.as_u64() as i64))
    .bind(msg.edited as i32)
    .bind(msg.mention_everyone as i32)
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
    if !attachments::link_to_message(&mut tx, draft.attachment_ids, msg.author_id, msg.id).await? {
        tx.rollback().await?;
        return Ok(false);
    }
    read_states::advance_author(&mut tx, msg.channel_id, msg.author_id, msg.id).await?;
    read_states::bump_mentions(&mut tx, msg.channel_id, draft.notified).await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn get(pool: &SqlitePool, id: MessageId) -> sqlx::Result<Option<Message>> {
    let row = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages WHERE id = ? AND deleted = 0"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_message))
}

async fn older(
    pool: &SqlitePool,
    channel_id: ChannelId,
    before: i64,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    let rows = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages
         WHERE channel_id = ? AND deleted = 0 AND id < ?
         ORDER BY id DESC LIMIT ?"
    ))
    .bind(channel_id.as_u64() as i64)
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
    channel_id: ChannelId,
    from: i64,
    inclusive: bool,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    let rows = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages
         WHERE channel_id = ? AND deleted = 0 AND (id > ? OR (? AND id = ?))
         ORDER BY id ASC LIMIT ?"
    ))
    .bind(channel_id.as_u64() as i64)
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

pub async fn history(
    pool: &SqlitePool,
    channel_id: ChannelId,
    window: HistoryWindow,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    match window {
        HistoryWindow::Latest => older(pool, channel_id, i64::MAX, limit).await,
        HistoryWindow::Before(id) => older(pool, channel_id, id.as_u64() as i64, limit).await,
        HistoryWindow::After(id) => newer(pool, channel_id, id.as_u64() as i64, false, limit).await,
        HistoryWindow::Around(id) => {
            let (before, from_target) = around_split(limit);
            let anchor = id.as_u64() as i64;
            let mut listed = older(pool, channel_id, anchor, before).await?;
            listed.extend(newer(pool, channel_id, anchor, true, from_target).await?);
            Ok(listed)
        }
    }
}

pub async fn edit(pool: &SqlitePool, msg: &Message) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("UPDATE messages SET content = ?, edited = 1, mention_everyone = ? WHERE id = ?")
        .bind(&msg.content)
        .bind(msg.mention_everyone as i32)
        .bind(msg.id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    replace_mentions(&mut tx, msg).await?;
    tx.commit().await
}

pub async fn soft_delete(pool: &SqlitePool, msg: &Message) -> sqlx::Result<Vec<String>> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("UPDATE messages SET deleted = 1, pinned = 0 WHERE id = ?")
        .bind(msg.id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    read_states::forget_mentions(&mut tx, msg.channel_id, msg.id).await?;
    let stored = attachments::detach_from_message(&mut tx, "message_id", msg.id).await?;
    tx.commit().await?;
    Ok(stored)
}

pub(crate) fn map_message(row: MessageRow) -> Message {
    let (id, channel_id, author_id, content, edited, reply_to, pinned, mention_everyone) = row;
    Message {
        edited: edited != 0,
        reply_to: reply_to.map(|id| MessageId::from_u64(id as u64)),
        pinned: pinned != 0,
        mention_everyone: mention_everyone != 0,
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
        let message = map_message((5, 2, 7, "salut".into(), 1, Some(4), 1, 1));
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
