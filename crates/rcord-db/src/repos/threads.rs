use super::erasing::ERASED_ROOMS;
use super::{begin_immediate, id_list};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, ThreadId, UserId};
use rcord_proto::rest::Message;
use rcord_proto::thread::{Thread, THREADS_PER_CHANNEL_MAX, THREAD_LIST_MAX};
use sqlx::SqlitePool;

pub(crate) type ThreadRow = (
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
);

pub(crate) const THREAD_FIELDS: &str =
    "t.id, t.guild_id, t.parent_channel_id, t.starter_message_id, t.creator_id, t.name,
            t.archived, t.created_at,
            (SELECT COUNT(*) FROM messages m WHERE m.thread_id = t.id AND m.deleted = 0),
            (SELECT MAX(m.id) FROM messages m WHERE m.thread_id = t.id AND m.deleted = 0)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateOutcome {
    Created,
    StarterTaken(ThreadId),
    StarterMissing,
    LimitReached,
}

pub(crate) fn map_thread(row: ThreadRow) -> Thread {
    let (
        id,
        guild_id,
        parent_channel_id,
        starter_message_id,
        creator_id,
        name,
        archived,
        created_at,
        message_count,
        last_message_id,
    ) = row;
    Thread {
        id: ThreadId::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        parent_channel_id: ChannelId::from_u64(parent_channel_id as u64),
        starter_message_id: starter_message_id.map(|id| MessageId::from_u64(id as u64)),
        creator_id: UserId::from_u64(creator_id as u64),
        name,
        archived: archived != 0,
        message_count: u32::try_from(message_count.max(0)).unwrap_or(u32::MAX),
        last_message_id: last_message_id.map(|id| MessageId::from_u64(id as u64)),
        created_at,
    }
}

pub async fn create(pool: &SqlitePool, thread: &Thread) -> sqlx::Result<CreateOutcome> {
    let channel = thread.parent_channel_id.as_u64() as i64;
    let Some(starter) = thread.starter_message_id.map(|id| id.as_u64() as i64) else {
        return Ok(CreateOutcome::StarterMissing);
    };
    let mut tx = begin_immediate(pool).await?;
    let found = sqlx::query_as::<_, (i64,)>(
        "SELECT id FROM messages
         WHERE id = ? AND channel_id = ? AND deleted = 0 AND thread_id IS NULL",
    )
    .bind(starter)
    .bind(channel)
    .fetch_optional(&mut *tx)
    .await?;
    if found.is_none() {
        tx.rollback().await?;
        return Ok(CreateOutcome::StarterMissing);
    }
    let taken = sqlx::query_as::<_, (i64,)>("SELECT id FROM threads WHERE starter_message_id = ?")
        .bind(starter)
        .fetch_optional(&mut *tx)
        .await?;
    if let Some((existing,)) = taken {
        tx.rollback().await?;
        return Ok(CreateOutcome::StarterTaken(ThreadId::from_u64(
            existing as u64,
        )));
    }
    let (count,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM threads WHERE parent_channel_id = ?")
            .bind(channel)
            .fetch_one(&mut *tx)
            .await?;
    if count >= THREADS_PER_CHANNEL_MAX {
        tx.rollback().await?;
        return Ok(CreateOutcome::LimitReached);
    }
    sqlx::query(
        "INSERT INTO threads
             (id, guild_id, parent_channel_id, starter_message_id, creator_id, name, archived, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 0, ?)",
    )
    .bind(thread.id.as_u64() as i64)
    .bind(thread.guild_id.as_u64() as i64)
    .bind(channel)
    .bind(starter)
    .bind(thread.creator_id.as_u64() as i64)
    .bind(&thread.name)
    .bind(thread.created_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(CreateOutcome::Created)
}

pub async fn get(pool: &SqlitePool, id: ThreadId) -> sqlx::Result<Option<Thread>> {
    let row = sqlx::query_as::<_, ThreadRow>(&format!(
        "SELECT {THREAD_FIELDS} FROM threads t
         WHERE t.id = ? AND t.parent_channel_id NOT IN {ERASED_ROOMS}"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_thread))
}

pub async fn list(
    pool: &SqlitePool,
    channel_id: ChannelId,
    archived: Option<bool>,
) -> sqlx::Result<Vec<Thread>> {
    let rows = sqlx::query_as::<_, ThreadRow>(&format!(
        "SELECT {THREAD_FIELDS} FROM threads t
         WHERE t.parent_channel_id = ?1 AND (?2 IS NULL OR t.archived = ?2)
         ORDER BY t.archived,
                  COALESCE((SELECT MAX(m.id) FROM messages m WHERE m.thread_id = t.id), t.id) DESC
         LIMIT ?3"
    ))
    .bind(channel_id.as_u64() as i64)
    .bind(archived.map(i64::from))
    .bind(THREAD_LIST_MAX)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_thread).collect())
}

pub async fn update(
    pool: &SqlitePool,
    id: ThreadId,
    name: Option<&str>,
    archived: Option<bool>,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE threads SET name = COALESCE(?, name), archived = COALESCE(?, archived) WHERE id = ?",
    )
    .bind(name)
    .bind(archived.map(i64::from))
    .bind(id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn attach(pool: &SqlitePool, listed: &mut [Message]) -> sqlx::Result<()> {
    let starters: Vec<MessageId> = listed
        .iter()
        .filter(|message| message.thread_id.is_none())
        .map(|message| message.id)
        .collect();
    if starters.is_empty() {
        return Ok(());
    }
    let rows = sqlx::query_as::<_, ThreadRow>(&format!(
        "SELECT {THREAD_FIELDS} FROM threads t
         WHERE t.starter_message_id IN (SELECT value FROM json_each(?))"
    ))
    .bind(id_list(&starters))
    .fetch_all(pool)
    .await?;
    for thread in rows.into_iter().map(map_thread) {
        if let Some(message) = listed
            .iter_mut()
            .find(|message| Some(message.id) == thread.starter_message_id)
        {
            message.thread = Some(thread);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_map_to_threads_with_bounded_counters() {
        let thread = map_thread((90, 1, 20, Some(55), 7, "Sortie".into(), 1, 5, 3, Some(99)));
        assert_eq!(thread.id, ThreadId::from_u64(90));
        assert_eq!(thread.parent_channel_id, ChannelId::from_u64(20));
        assert_eq!(thread.starter_message_id, Some(MessageId::from_u64(55)));
        assert!(thread.archived);
        assert_eq!(thread.message_count, 3);
        assert_eq!(thread.last_message_id, Some(MessageId::from_u64(99)));
        let orphan = map_thread((90, 1, 20, None, 7, "Sortie".into(), 0, 5, -4, None));
        assert_eq!(orphan.starter_message_id, None);
        assert_eq!(orphan.message_count, 0);
        assert!(!orphan.archived);
    }
}
