use super::attachments::{self, StoredAttachment};
use super::begin_immediate;
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::scheduled::{
    ScheduledFailure, ScheduledMessageId, ScheduledStatus, SCHEDULED_LATE_GRACE_SECS,
};
use sqlx::{Sqlite, SqlitePool, Transaction};

type Row = (
    i64,
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    String,
    Option<i64>,
    i32,
    i32,
    i64,
    Option<i64>,
    String,
    Option<String>,
    Option<i64>,
    i64,
    i64,
);

const COLUMNS: &str = "id, author_id, guild_id, channel_id, dm_id, content, reply_to, mention_replied, silent, send_at, retry_at, status, failure, message_id, created_at, updated_at";
const LISTED_MAX: i64 = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredScheduled {
    pub id: ScheduledMessageId,
    pub author_id: UserId,
    pub guild_id: Option<GuildId>,
    pub channel_id: Option<ChannelId>,
    pub dm_id: Option<ChannelId>,
    pub content: String,
    pub reply_to: Option<MessageId>,
    pub mention_replied: bool,
    pub silent: bool,
    pub send_at: i64,
    pub retry_at: Option<i64>,
    pub status: ScheduledStatus,
    pub failure: Option<ScheduledFailure>,
    pub message_id: Option<MessageId>,
    pub created_at: i64,
    pub updated_at: i64,
    pub attachments: Vec<StoredAttachment>,
}

impl StoredScheduled {
    pub fn attachment_ids(&self) -> Vec<AttachmentId> {
        self.attachments.iter().map(|stored| stored.id).collect()
    }
}

pub struct NewScheduled<'a> {
    pub id: ScheduledMessageId,
    pub author_id: UserId,
    pub guild_id: Option<GuildId>,
    pub channel_id: Option<ChannelId>,
    pub dm_id: Option<ChannelId>,
    pub content: &'a str,
    pub attachment_ids: &'a [AttachmentId],
    pub reply_to: Option<MessageId>,
    pub mention_replied: bool,
    pub silent: bool,
    pub send_at: i64,
    pub now: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CreateOutcome {
    Created(Box<StoredScheduled>),
    Full,
    ForeignAttachment,
}

pub struct Changes<'a> {
    pub content: Option<&'a str>,
    pub attachment_ids: Option<&'a [AttachmentId]>,
    pub silent: Option<bool>,
    pub send_at: Option<i64>,
    pub now: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateOutcome {
    Updated {
        scheduled: Box<StoredScheduled>,
        removed: Vec<String>,
    },
    Missing,
    Settled,
    ForeignAttachment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CancelOutcome {
    Canceled {
        scheduled: Box<StoredScheduled>,
        removed: Vec<String>,
    },
    Removed(Box<StoredScheduled>),
    Missing,
    Settled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    pub scheduled: StoredScheduled,
    pub removed: Vec<String>,
}

fn snowflake(raw: Option<i64>) -> Option<Snowflake> {
    raw.map(|value| Snowflake::from_u64(value as u64))
}

fn raw(id: Option<Snowflake>) -> Option<i64> {
    id.map(|value| value.as_u64() as i64)
}

fn map_row(row: Row) -> Option<StoredScheduled> {
    let (
        id,
        author_id,
        guild_id,
        channel_id,
        dm_id,
        content,
        reply_to,
        mention_replied,
        silent,
        send_at,
        retry_at,
        status,
        failure,
        message_id,
        created_at,
        updated_at,
    ) = row;
    Some(StoredScheduled {
        id: Snowflake::from_u64(id as u64),
        author_id: UserId::from_u64(author_id as u64),
        guild_id: snowflake(guild_id),
        channel_id: snowflake(channel_id),
        dm_id: snowflake(dm_id),
        content,
        reply_to: snowflake(reply_to),
        mention_replied: mention_replied != 0,
        silent: silent != 0,
        send_at,
        retry_at,
        status: ScheduledStatus::parse(&status)?,
        failure: failure.as_deref().and_then(ScheduledFailure::parse),
        message_id: snowflake(message_id),
        created_at,
        updated_at,
        attachments: Vec::new(),
    })
}

async fn with_attachments(pool: &SqlitePool, rows: Vec<Row>) -> sqlx::Result<Vec<StoredScheduled>> {
    let mut listed: Vec<StoredScheduled> = rows.into_iter().filter_map(map_row).collect();
    let ids: Vec<i64> = listed
        .iter()
        .filter(|scheduled| scheduled.status.is_waiting())
        .map(|scheduled| scheduled.id.as_u64() as i64)
        .collect();
    let mut reserved = attachments::reserved_for(pool, &ids).await?;
    for scheduled in &mut listed {
        if let Some(files) = reserved.remove(&(scheduled.id.as_u64() as i64)) {
            scheduled.attachments = files;
        }
    }
    Ok(listed)
}

async fn one(pool: &SqlitePool, id: ScheduledMessageId) -> sqlx::Result<Option<StoredScheduled>> {
    let row = sqlx::query_as::<_, Row>(&format!(
        "SELECT {COLUMNS} FROM scheduled_messages WHERE id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(with_attachments(pool, row.into_iter().collect())
        .await?
        .into_iter()
        .next())
}

pub async fn waiting_count(pool: &SqlitePool, author_id: UserId) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM scheduled_messages
         WHERE author_id = ? AND status IN ('pending', 'sending')",
    )
    .bind(author_id.as_u64() as i64)
    .fetch_one(pool)
    .await
}

pub async fn create(
    pool: &SqlitePool,
    new: &NewScheduled<'_>,
    max_waiting: i64,
) -> sqlx::Result<CreateOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let waiting: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM scheduled_messages
         WHERE author_id = ? AND status IN ('pending', 'sending')",
    )
    .bind(new.author_id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    if waiting >= max_waiting {
        tx.rollback().await?;
        return Ok(CreateOutcome::Full);
    }
    sqlx::query(
        "INSERT INTO scheduled_messages
             (id, author_id, guild_id, channel_id, dm_id, content, reply_to, mention_replied,
              silent, send_at, status, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?)",
    )
    .bind(new.id.as_u64() as i64)
    .bind(new.author_id.as_u64() as i64)
    .bind(raw(new.guild_id))
    .bind(raw(new.channel_id))
    .bind(raw(new.dm_id))
    .bind(new.content)
    .bind(raw(new.reply_to))
    .bind(i32::from(new.mention_replied))
    .bind(i32::from(new.silent))
    .bind(new.send_at)
    .bind(new.now)
    .bind(new.now)
    .execute(&mut *tx)
    .await?;
    if !attachments::reserve(
        &mut tx,
        new.attachment_ids,
        new.author_id,
        new.id.as_u64() as i64,
    )
    .await?
    {
        tx.rollback().await?;
        return Ok(CreateOutcome::ForeignAttachment);
    }
    tx.commit().await?;
    Ok(match one(pool, new.id).await? {
        Some(created) => CreateOutcome::Created(Box::new(created)),
        None => CreateOutcome::ForeignAttachment,
    })
}

pub async fn get(
    pool: &SqlitePool,
    author_id: UserId,
    id: ScheduledMessageId,
) -> sqlx::Result<Option<StoredScheduled>> {
    Ok(one(pool, id)
        .await?
        .filter(|scheduled| scheduled.author_id == author_id))
}

pub async fn list(pool: &SqlitePool, author_id: UserId) -> sqlx::Result<Vec<StoredScheduled>> {
    let rows = sqlx::query_as::<_, Row>(&format!(
        "SELECT {COLUMNS} FROM scheduled_messages
         WHERE author_id = ?
         ORDER BY CASE WHEN status IN ('pending', 'sending') THEN 0 ELSE 1 END,
                  CASE WHEN status IN ('pending', 'sending') THEN send_at ELSE -updated_at END,
                  id
         LIMIT ?"
    ))
    .bind(author_id.as_u64() as i64)
    .bind(LISTED_MAX)
    .fetch_all(pool)
    .await?;
    with_attachments(pool, rows).await
}

async fn status_of(
    tx: &mut Transaction<'static, Sqlite>,
    author_id: UserId,
    id: ScheduledMessageId,
) -> sqlx::Result<Option<ScheduledStatus>> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM scheduled_messages WHERE id = ? AND author_id = ?")
            .bind(id.as_u64() as i64)
            .bind(author_id.as_u64() as i64)
            .fetch_optional(&mut **tx)
            .await?;
    Ok(status.as_deref().and_then(ScheduledStatus::parse))
}

pub async fn update(
    pool: &SqlitePool,
    author_id: UserId,
    id: ScheduledMessageId,
    changes: &Changes<'_>,
) -> sqlx::Result<UpdateOutcome> {
    let mut tx = begin_immediate(pool).await?;
    match status_of(&mut tx, author_id, id).await? {
        None => {
            tx.rollback().await?;
            return Ok(UpdateOutcome::Missing);
        }
        Some(ScheduledStatus::Pending) => {}
        Some(_) => {
            tx.rollback().await?;
            return Ok(UpdateOutcome::Settled);
        }
    }
    let key = id.as_u64() as i64;
    let mut removed = Vec::new();
    if let Some(wanted) = changes.attachment_ids {
        removed = attachments::drop_reserved_except(&mut tx, key, wanted).await?;
        let held: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM attachments WHERE scheduled_message_id = ?")
                .bind(key)
                .fetch_all(&mut *tx)
                .await?;
        let added: Vec<AttachmentId> = wanted
            .iter()
            .copied()
            .filter(|candidate| !held.contains(&(candidate.as_u64() as i64)))
            .collect();
        if !attachments::reserve(&mut tx, &added, author_id, key).await? {
            tx.rollback().await?;
            return Ok(UpdateOutcome::ForeignAttachment);
        }
    }
    sqlx::query(
        "UPDATE scheduled_messages
         SET content = COALESCE(?, content),
             silent = COALESCE(?, silent),
             send_at = COALESCE(?, send_at),
             retry_at = NULL,
             updated_at = ?
         WHERE id = ? AND status = 'pending'",
    )
    .bind(changes.content)
    .bind(changes.silent.map(i32::from))
    .bind(changes.send_at)
    .bind(changes.now)
    .bind(key)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(match one(pool, id).await? {
        Some(scheduled) => UpdateOutcome::Updated {
            scheduled: Box::new(scheduled),
            removed,
        },
        None => UpdateOutcome::Missing,
    })
}

pub async fn cancel(
    pool: &SqlitePool,
    author_id: UserId,
    id: ScheduledMessageId,
    now: i64,
) -> sqlx::Result<CancelOutcome> {
    let Some(current) = get(pool, author_id, id).await? else {
        return Ok(CancelOutcome::Missing);
    };
    let key = id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    match status_of(&mut tx, author_id, id).await? {
        None => {
            tx.rollback().await?;
            Ok(CancelOutcome::Missing)
        }
        Some(ScheduledStatus::Sending) => {
            tx.rollback().await?;
            Ok(CancelOutcome::Settled)
        }
        Some(ScheduledStatus::Pending) => {
            let removed = attachments::drop_reserved_except(&mut tx, key, &[]).await?;
            sqlx::query(
                "UPDATE scheduled_messages
                 SET status = 'canceled', retry_at = NULL, updated_at = ?
                 WHERE id = ? AND status = 'pending'",
            )
            .bind(now)
            .bind(key)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(match one(pool, id).await? {
                Some(scheduled) => CancelOutcome::Canceled {
                    scheduled: Box::new(scheduled),
                    removed,
                },
                None => CancelOutcome::Missing,
            })
        }
        Some(_) => {
            sqlx::query("DELETE FROM scheduled_messages WHERE id = ? AND author_id = ?")
                .bind(key)
                .bind(author_id.as_u64() as i64)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            Ok(CancelOutcome::Removed(Box::new(current)))
        }
    }
}

pub async fn claim_due(
    pool: &SqlitePool,
    now: i64,
    limit: i64,
) -> sqlx::Result<Vec<StoredScheduled>> {
    let rows = sqlx::query_as::<_, Row>(&format!(
        "UPDATE scheduled_messages SET status = 'sending', claimed_at = ?1, updated_at = ?1
         WHERE id IN (
             SELECT id FROM scheduled_messages
             WHERE status = 'pending' AND COALESCE(retry_at, send_at) <= ?1
               AND send_at >= ?1 - ?2
             ORDER BY send_at, id LIMIT ?3)
         RETURNING {COLUMNS}"
    ))
    .bind(now)
    .bind(SCHEDULED_LATE_GRACE_SECS)
    .bind(limit.max(1))
    .fetch_all(pool)
    .await?;
    let mut claimed = with_attachments(pool, rows).await?;
    claimed.sort_by_key(|scheduled| (scheduled.send_at, scheduled.id));
    Ok(claimed)
}

pub async fn claim_one(
    pool: &SqlitePool,
    author_id: UserId,
    id: ScheduledMessageId,
    now: i64,
) -> sqlx::Result<Result<StoredScheduled, bool>> {
    let row = sqlx::query_as::<_, Row>(&format!(
        "UPDATE scheduled_messages SET status = 'sending', claimed_at = ?1, updated_at = ?1
         WHERE id = ?2 AND author_id = ?3 AND status = 'pending'
         RETURNING {COLUMNS}"
    ))
    .bind(now)
    .bind(id.as_u64() as i64)
    .bind(author_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    match row {
        Some(row) => Ok(with_attachments(pool, vec![row])
            .await?
            .into_iter()
            .next()
            .ok_or(false)),
        None => Ok(Err(get(pool, author_id, id).await?.is_some())),
    }
}

pub async fn release_for_send(
    pool: &SqlitePool,
    id: ScheduledMessageId,
) -> sqlx::Result<Vec<AttachmentId>> {
    let mut tx = begin_immediate(pool).await?;
    let released = attachments::release_reserved(&mut tx, id.as_u64() as i64).await?;
    tx.commit().await?;
    Ok(released)
}

pub async fn settle_sent(
    pool: &SqlitePool,
    id: ScheduledMessageId,
    message_id: MessageId,
    now: i64,
) -> sqlx::Result<Option<StoredScheduled>> {
    sqlx::query(
        "UPDATE scheduled_messages
         SET status = 'sent', message_id = ?, failure = NULL, retry_at = NULL, updated_at = ?
         WHERE id = ? AND status = 'sending'",
    )
    .bind(message_id.as_u64() as i64)
    .bind(now)
    .bind(id.as_u64() as i64)
    .execute(pool)
    .await?;
    one(pool, id).await
}

pub async fn settle_failed(
    pool: &SqlitePool,
    id: ScheduledMessageId,
    failure: ScheduledFailure,
    now: i64,
) -> sqlx::Result<Option<Failed>> {
    let key = id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let changed = sqlx::query(
        "UPDATE scheduled_messages
         SET status = 'failed', failure = ?, retry_at = NULL, updated_at = ?
         WHERE id = ? AND status IN ('pending', 'sending')",
    )
    .bind(failure.as_str())
    .bind(now)
    .bind(key)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed == 0 {
        tx.rollback().await?;
        return Ok(None);
    }
    let removed = attachments::drop_reserved_except(&mut tx, key, &[]).await?;
    tx.commit().await?;
    Ok(one(pool, id)
        .await?
        .map(|scheduled| Failed { scheduled, removed }))
}

pub async fn postpone(
    pool: &SqlitePool,
    id: ScheduledMessageId,
    retry_at: Option<i64>,
    now: i64,
) -> sqlx::Result<Option<StoredScheduled>> {
    sqlx::query(
        "UPDATE scheduled_messages
         SET status = 'pending', retry_at = ?, claimed_at = NULL, updated_at = ?
         WHERE id = ? AND status = 'sending'",
    )
    .bind(retry_at)
    .bind(now)
    .bind(id.as_u64() as i64)
    .execute(pool)
    .await?;
    one(pool, id).await
}

pub async fn reserve_again(
    pool: &SqlitePool,
    id: ScheduledMessageId,
    author_id: UserId,
    ids: &[AttachmentId],
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let kept = attachments::reserve(&mut tx, ids, author_id, id.as_u64() as i64).await?;
    if kept {
        tx.commit().await?;
    } else {
        tx.rollback().await?;
    }
    Ok(kept)
}

async fn fail_where(
    pool: &SqlitePool,
    clause: &str,
    failure_sql: &str,
    now: i64,
    bound: i64,
    limit: i64,
) -> sqlx::Result<Vec<Failed>> {
    let ids: Vec<i64> = sqlx::query_scalar(&format!(
        "SELECT id FROM scheduled_messages WHERE {clause} ORDER BY send_at, id LIMIT ?2"
    ))
    .bind(bound)
    .bind(limit.max(1))
    .fetch_all(pool)
    .await?;
    let mut failed = Vec::new();
    for key in ids {
        let mut tx = begin_immediate(pool).await?;
        let changed = sqlx::query(&format!(
            "UPDATE scheduled_messages
             SET status = 'failed', failure = {failure_sql}, retry_at = NULL, updated_at = ?1
             WHERE id = ?2 AND status IN ('pending', 'sending')"
        ))
        .bind(now)
        .bind(key)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if changed == 0 {
            tx.rollback().await?;
            continue;
        }
        let removed = attachments::drop_reserved_except(&mut tx, key, &[]).await?;
        tx.commit().await?;
        if let Some(scheduled) = one(pool, Snowflake::from_u64(key as u64)).await? {
            failed.push(Failed { scheduled, removed });
        }
    }
    Ok(failed)
}

pub async fn fail_missed(pool: &SqlitePool, now: i64, limit: i64) -> sqlx::Result<Vec<Failed>> {
    fail_where(
        pool,
        "status = 'pending' AND send_at < ?1",
        "CASE WHEN retry_at IS NULL THEN 'missed' ELSE 'slowmode' END",
        now,
        now.saturating_sub(SCHEDULED_LATE_GRACE_SECS),
        limit,
    )
    .await
}

pub async fn fail_interrupted(
    pool: &SqlitePool,
    claimed_before: i64,
    now: i64,
    limit: i64,
) -> sqlx::Result<Vec<Failed>> {
    fail_where(
        pool,
        "status = 'sending' AND COALESCE(claimed_at, 0) < ?1",
        "'interrupted'",
        now,
        claimed_before,
        limit,
    )
    .await
}

pub async fn purge_settled(
    pool: &SqlitePool,
    sent_before: i64,
    failed_before: i64,
) -> sqlx::Result<u64> {
    let purged = sqlx::query(
        "DELETE FROM scheduled_messages
         WHERE (status IN ('sent', 'canceled') AND updated_at < ?)
            OR (status = 'failed' AND updated_at < ?)",
    )
    .bind(sent_before)
    .bind(failed_before)
    .execute(pool)
    .await?;
    Ok(purged.rows_affected())
}

pub async fn exported(pool: &SqlitePool, author_id: UserId) -> sqlx::Result<Vec<StoredScheduled>> {
    let rows = sqlx::query_as::<_, Row>(&format!(
        "SELECT {COLUMNS} FROM scheduled_messages WHERE author_id = ? ORDER BY id"
    ))
    .bind(author_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    with_attachments(pool, rows).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(status: &str, failure: Option<&str>) -> Row {
        (
            9,
            3,
            Some(1),
            Some(20),
            None,
            "Bonjour".into(),
            Some(50),
            1,
            0,
            1_000,
            None,
            status.into(),
            failure.map(str::to_string),
            None,
            900,
            950,
        )
    }

    #[test]
    fn rows_map_to_scheduled_messages_and_unknown_statuses_are_skipped() {
        let mapped = map_row(row("pending", None)).expect("pending");
        assert_eq!(mapped.id, Snowflake::from_u64(9));
        assert_eq!(mapped.channel_id, Some(ChannelId::from_u64(20)));
        assert_eq!(mapped.dm_id, None);
        assert_eq!(mapped.reply_to, Some(MessageId::from_u64(50)));
        assert!(mapped.mention_replied && !mapped.silent);
        assert_eq!(mapped.status, ScheduledStatus::Pending);
        let failed = map_row(row("failed", Some("timed_out"))).expect("failed");
        assert_eq!(failed.failure, Some(ScheduledFailure::TimedOut));
        assert!(map_row(row("lost", None)).is_none());
    }
}
