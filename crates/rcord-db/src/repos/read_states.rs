use super::ignores::{heard, heard_dm_message, heard_message};
use super::message_requests::HELD;
use super::{begin_immediate, id_list};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::social::ReadState;
use sqlx::{Sqlite, SqlitePool, Transaction};

type ChannelStateRow = (i64, i64, Option<i64>, Option<i64>, Option<i64>);
type DmStateRow = (i64, Option<i64>, Option<i64>, Option<i64>);

fn marker(raw: Option<i64>) -> Option<MessageId> {
    raw.filter(|id| *id > 0)
        .map(|id| MessageId::from_u64(id as u64))
}

fn counter(raw: Option<i64>) -> u32 {
    u32::try_from(raw.unwrap_or_default().max(0)).unwrap_or(u32::MAX)
}

fn map_channel_state(row: ChannelStateRow) -> ReadState {
    let (channel_id, guild_id, last_message, last_read, mention_count) = row;
    ReadState {
        channel_id: ChannelId::from_u64(channel_id as u64),
        guild_id: Some(GuildId::from_u64(guild_id as u64)),
        last_read_message_id: marker(last_read),
        last_message_id: marker(last_message),
        mention_count: counter(mention_count),
        unread_count: 0,
        manual: false,
    }
}

fn map_dm_state(row: DmStateRow) -> ReadState {
    let (dm_id, last_message, last_read, unread_count) = row;
    ReadState {
        channel_id: ChannelId::from_u64(dm_id as u64),
        guild_id: None,
        last_read_message_id: marker(last_read),
        last_message_id: marker(last_message),
        mention_count: 0,
        unread_count: counter(unread_count),
        manual: false,
    }
}

pub fn acknowledged(requested: Option<MessageId>, newest: i64) -> i64 {
    match requested {
        Some(id) => i64::try_from(id.as_u64()).unwrap_or(i64::MAX).min(newest),
        None => newest,
    }
}

fn dm_state_select() -> String {
    format!(
        "SELECT d.dm_id,
                (SELECT MAX(m.id) FROM dm_messages m
                 WHERE m.dm_id = d.dm_id AND m.deleted = 0 AND m.group_event IS NULL AND {heard}),
                r.last_read_message_id, r.unread_count
         FROM dm_recipients d
         LEFT JOIN dm_read_states r ON r.dm_id = d.dm_id AND r.user_id = d.user_id",
        heard = heard_dm_message("d.user_id"),
    )
}

pub async fn channels(
    pool: &SqlitePool,
    user_id: UserId,
    channel_ids: &[ChannelId],
) -> sqlx::Result<Vec<ReadState>> {
    if channel_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, ChannelStateRow>(&format!(
        "SELECT c.id, c.guild_id,
                (SELECT MAX(m.id) FROM messages m
                 WHERE m.channel_id = c.id AND m.deleted = 0 AND m.thread_id IS NULL AND {heard}),
                r.last_read_message_id, r.mention_count
         FROM channels c
         LEFT JOIN channel_read_states r ON r.channel_id = c.id AND r.user_id = ?1
         WHERE c.kind IN ('text', 'voice') AND c.id IN (SELECT value FROM json_each(?2))
         ORDER BY c.id",
        heard = heard_message("?1"),
    ))
    .bind(user_id.as_u64() as i64)
    .bind(id_list(channel_ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_channel_state).collect())
}

pub async fn channel(
    pool: &SqlitePool,
    user_id: UserId,
    channel_id: ChannelId,
) -> sqlx::Result<Option<ReadState>> {
    Ok(channels(pool, user_id, &[channel_id]).await?.pop())
}

pub async fn dms(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ReadState>> {
    let rows = sqlx::query_as::<_, DmStateRow>(&format!(
        "{} WHERE d.user_id = ? AND d.request_status IS NULL ORDER BY d.dm_id",
        dm_state_select()
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_dm_state).collect())
}

pub async fn dm(
    pool: &SqlitePool,
    user_id: UserId,
    dm_id: ChannelId,
) -> sqlx::Result<Option<ReadState>> {
    let row = sqlx::query_as::<_, DmStateRow>(&format!(
        "{} WHERE d.user_id = ? AND d.dm_id = ?",
        dm_state_select()
    ))
    .bind(user_id.as_u64() as i64)
    .bind(dm_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_dm_state))
}

async fn mentions_after(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
    channel_id: ChannelId,
    marker: i64,
) -> sqlx::Result<i64> {
    let (remaining,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COUNT(*) FROM messages m
         WHERE m.channel_id = ?2 AND m.deleted = 0 AND m.thread_id IS NULL AND m.id > ?3 AND m.author_id <> ?1
           AND {heard}
           AND (m.mention_everyone = 1
                OR EXISTS (
                    SELECT 1 FROM message_mentions mm
                    WHERE mm.message_id = m.id AND mm.user_id = ?1
                )
                OR EXISTS (
                    SELECT 1 FROM message_role_mentions rm
                    JOIN member_roles mr ON mr.role_id = rm.role_id
                    WHERE rm.message_id = m.id AND mr.user_id = ?1
                ))",
        heard = heard_message("?1"),
    ))
    .bind(user_id.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
    .bind(marker)
    .fetch_one(&mut **tx)
    .await?;
    Ok(remaining)
}

pub(crate) async fn recount_channel(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
    channel_id: ChannelId,
) -> sqlx::Result<()> {
    let marker = sqlx::query_as::<_, (i64,)>(
        "SELECT last_read_message_id FROM channel_read_states WHERE user_id = ? AND channel_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((marker,)) = marker else {
        return Ok(());
    };
    let remaining = mentions_after(tx, user_id, channel_id, marker).await?;
    sqlx::query(
        "UPDATE channel_read_states SET mention_count = ? WHERE user_id = ? AND channel_id = ?",
    )
    .bind(remaining)
    .bind(user_id.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn ack_channel(
    pool: &SqlitePool,
    user_id: UserId,
    channel_id: ChannelId,
    requested: Option<MessageId>,
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    let (newest,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COALESCE(MAX(id), 0) FROM messages WHERE channel_id = ? AND thread_id IS NULL",
    )
    .bind(channel_id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    let marker = acknowledged(requested, newest);
    let remaining = mentions_after(&mut tx, user_id, channel_id, marker).await?;
    sqlx::query(
        "INSERT INTO channel_read_states (user_id, channel_id, last_read_message_id, mention_count)
         VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id, channel_id) DO UPDATE SET
             last_read_message_id = excluded.last_read_message_id,
             mention_count = excluded.mention_count",
    )
    .bind(user_id.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
    .bind(marker)
    .bind(remaining)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub async fn ack_channels(
    pool: &SqlitePool,
    user_id: UserId,
    channel_ids: &[ChannelId],
) -> sqlx::Result<Vec<ChannelId>> {
    if channel_ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut tx = begin_immediate(pool).await?;
    let listed = id_list(channel_ids);
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT c.id
         FROM channels c
         LEFT JOIN channel_read_states r ON r.channel_id = c.id AND r.user_id = ?1
         WHERE c.kind IN ('text', 'voice') AND c.id IN (SELECT value FROM json_each(?2))
           AND (COALESCE(r.mention_count, 0) <> 0
                OR COALESCE(r.last_read_message_id, 0) < COALESCE(
                    (SELECT MAX(m.id) FROM messages m
                     WHERE m.channel_id = c.id AND m.thread_id IS NULL), 0))
         ORDER BY c.id",
    )
    .bind(user_id.as_u64() as i64)
    .bind(&listed)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO channel_read_states (user_id, channel_id, last_read_message_id, mention_count)
         SELECT ?1, c.id,
                COALESCE((SELECT MAX(m.id) FROM messages m
                          WHERE m.channel_id = c.id AND m.thread_id IS NULL), 0), 0
         FROM channels c
         WHERE c.kind IN ('text', 'voice') AND c.id IN (SELECT value FROM json_each(?2))
         ON CONFLICT (user_id, channel_id) DO UPDATE SET
             last_read_message_id = excluded.last_read_message_id,
             mention_count = 0",
    )
    .bind(user_id.as_u64() as i64)
    .bind(&listed)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| ChannelId::from_u64(id as u64))
        .collect())
}

pub async fn ack_dm(
    pool: &SqlitePool,
    user_id: UserId,
    dm_id: ChannelId,
    requested: Option<MessageId>,
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    let (newest,) =
        sqlx::query_as::<_, (i64,)>("SELECT COALESCE(MAX(id), 0) FROM dm_messages WHERE dm_id = ?")
            .bind(dm_id.as_u64() as i64)
            .fetch_one(&mut *tx)
            .await?;
    sqlx::query(
        "INSERT INTO dm_read_states (user_id, dm_id, last_read_message_id, unread_count)
         VALUES (?, ?, ?, 0)
         ON CONFLICT (user_id, dm_id) DO UPDATE SET
             last_read_message_id = excluded.last_read_message_id",
    )
    .bind(user_id.as_u64() as i64)
    .bind(dm_id.as_u64() as i64)
    .bind(acknowledged(requested, newest))
    .execute(&mut *tx)
    .await?;
    recount_dm(&mut tx, dm_id).await?;
    tx.commit().await
}

pub(crate) async fn advance_author(
    tx: &mut Transaction<'static, Sqlite>,
    channel_id: ChannelId,
    author_id: UserId,
    message_id: MessageId,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO channel_read_states (user_id, channel_id, last_read_message_id, mention_count)
         VALUES (?, ?, ?, 0)
         ON CONFLICT (user_id, channel_id) DO UPDATE SET
             last_read_message_id = MAX(last_read_message_id, excluded.last_read_message_id),
             mention_count = 0",
    )
    .bind(author_id.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
    .bind(message_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn bump_mentions(
    tx: &mut Transaction<'static, Sqlite>,
    channel_id: ChannelId,
    author_id: UserId,
    user_ids: &[UserId],
) -> sqlx::Result<()> {
    if user_ids.is_empty() {
        return Ok(());
    }
    sqlx::query(&format!(
        "INSERT INTO channel_read_states (user_id, channel_id, last_read_message_id, mention_count)
         SELECT json_each.value, ?1, 0, 1 FROM json_each(?2) WHERE {heard}
         ON CONFLICT (user_id, channel_id) DO UPDATE SET mention_count = mention_count + 1",
        heard = heard("json_each.value", "?3"),
    ))
    .bind(channel_id.as_u64() as i64)
    .bind(id_list(user_ids))
    .bind(author_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn forget_mentions(
    tx: &mut Transaction<'static, Sqlite>,
    channel_id: ChannelId,
    message_id: MessageId,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE channel_read_states SET mention_count = mention_count - 1
         WHERE channel_id = ? AND mention_count > 0 AND last_read_message_id < ?
           AND user_id IN (SELECT user_id FROM message_mentions WHERE message_id = ?)
           AND NOT EXISTS (SELECT 1 FROM messages m
                           JOIN user_ignores ig ON ig.target_user_id IN (
                               m.author_id,
                               (SELECT pa.personal_user_id FROM message_app_data pa
                                WHERE pa.message_id = m.id))
                           WHERE m.id = ? AND ig.user_id = channel_read_states.user_id)",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(message_id.as_u64() as i64)
    .bind(message_id.as_u64() as i64)
    .bind(message_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn advance_dm_author(
    tx: &mut Transaction<'static, Sqlite>,
    dm_id: ChannelId,
    author_id: UserId,
    message_id: MessageId,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO dm_read_states (user_id, dm_id, last_read_message_id, unread_count)
         VALUES (?, ?, ?, 0)
         ON CONFLICT (user_id, dm_id) DO UPDATE SET
             last_read_message_id = MAX(last_read_message_id, excluded.last_read_message_id),
             unread_count = 0",
    )
    .bind(author_id.as_u64() as i64)
    .bind(dm_id.as_u64() as i64)
    .bind(message_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn bump_dm_unread(
    tx: &mut Transaction<'static, Sqlite>,
    dm_id: ChannelId,
    author_id: UserId,
    launched_by: Option<UserId>,
) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "INSERT INTO dm_read_states (user_id, dm_id, last_read_message_id, unread_count)
         SELECT r.user_id, r.dm_id, 0, 1 FROM dm_recipients r
         WHERE r.dm_id = ?1 AND r.user_id <> ?2 AND r.request_status IS NULL AND {heard}
           AND {launcher_heard}
         ON CONFLICT (user_id, dm_id) DO UPDATE SET unread_count = unread_count + 1",
        heard = heard("r.user_id", "?2"),
        launcher_heard = heard("r.user_id", "?3"),
    ))
    .bind(dm_id.as_u64() as i64)
    .bind(author_id.as_u64() as i64)
    .bind(launched_by.map(|id| id.as_u64() as i64))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn recount_dm(
    tx: &mut Transaction<'static, Sqlite>,
    dm_id: ChannelId,
) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "UPDATE dm_read_states SET unread_count = (
             SELECT COUNT(*) FROM dm_messages m
             WHERE m.dm_id = dm_read_states.dm_id
               AND m.deleted = 0
               AND m.group_event IS NULL
               AND m.id > dm_read_states.last_read_message_id
               AND m.author_id <> dm_read_states.user_id
               AND {heard}
               AND NOT EXISTS (SELECT 1 FROM dm_recipients q
                               WHERE q.dm_id = m.dm_id AND q.user_id = dm_read_states.user_id
                                 AND q.{HELD})
         )
         WHERE dm_id = ?",
        heard = heard_dm_message("dm_read_states.user_id"),
    ))
    .bind(dm_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acknowledgements_never_run_ahead_of_the_newest_message() {
        assert_eq!(acknowledged(None, 0), 0);
        assert_eq!(acknowledged(None, 90), 90);
        assert_eq!(acknowledged(Some(MessageId::from_u64(40)), 90), 40);
        assert_eq!(acknowledged(Some(MessageId::from_u64(400)), 90), 90);
        assert_eq!(acknowledged(Some(MessageId::from_u64(u64::MAX)), 90), 90);
    }

    #[test]
    fn rows_map_to_read_states_with_absent_markers() {
        let fresh = map_channel_state((20, 10, None, None, None));
        assert_eq!(fresh.guild_id, Some(GuildId::from_u64(10)));
        assert_eq!(fresh.last_message_id, None);
        assert_eq!(fresh.last_read_message_id, None);
        assert_eq!(fresh.mention_count, 0);
        assert!(!fresh.is_unread());

        let unread = map_channel_state((20, 10, Some(90), Some(0), Some(2)));
        assert_eq!(unread.last_message_id, Some(MessageId::from_u64(90)));
        assert_eq!(unread.last_read_message_id, None);
        assert_eq!(unread.mention_count, 2);
        assert!(unread.is_unread());

        let direct = map_dm_state((30, Some(90), Some(90), Some(-4)));
        assert_eq!(direct.guild_id, None);
        assert_eq!(direct.unread_count, 0);
        assert!(!direct.is_unread());
        assert_eq!(
            map_dm_state((30, Some(91), Some(90), Some(1))).unread_count,
            1
        );
    }
}
