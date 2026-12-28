use super::ignores::heard;
use super::{begin_immediate, id_list, read_states};
use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::ignores::{
    request_excerpt, MessageRequest, MessageRequestStatus, MESSAGE_REQUESTS_MAX,
    MESSAGE_REQUEST_LIMIT,
};
use sqlx::{Sqlite, SqlitePool, Transaction};
use std::collections::HashMap;

pub(crate) const HELD: &str = "request_status IS NOT NULL";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Charge {
    Free,
    Counted,
    Full,
}

fn channel_ids(rows: Vec<(i64,)>) -> Vec<ChannelId> {
    rows.into_iter()
        .map(|(id,)| ChannelId::from_u64(id as u64))
        .collect()
}

pub(crate) async fn opening_status(
    tx: &mut Transaction<'static, Sqlite>,
    opener: UserId,
    target: UserId,
) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT CASE
             WHEN o.id = t.id THEN NULL
             WHEN o.is_system = 1 OR o.is_official = 1 OR t.is_system = 1 OR t.is_bot = 1 THEN NULL
             WHEN COALESCE(g.protected, 0) = 0
                  AND (COALESCE(p.dm_privacy, 'guild_members') <> 'guild_members'
                       OR COALESCE(p.dm_requests, 1) = 0) THEN NULL
             WHEN EXISTS (SELECT 1 FROM relationships f
                          WHERE f.user_id = t.id AND f.target_id = o.id AND f.kind = 'friend') THEN NULL
             ELSE (SELECT CASE WHEN COUNT(*) = 0 THEN 'pending'
                               WHEN SUM(mine.request_status IS NULL) > 0 THEN NULL
                               WHEN SUM(mine.request_status = 'ignored') > 0 THEN 'ignored'
                               ELSE 'pending' END
                   FROM dm_recipients mine
                   JOIN dm_recipients theirs ON theirs.dm_id = mine.dm_id AND theirs.user_id = o.id
                   JOIN dm_channels d ON d.id = mine.dm_id AND d.is_group = 0 AND d.saved_notes = 0
                   WHERE mine.user_id = t.id)
         END
         FROM users o
         JOIN users t ON t.id = ?2
         LEFT JOIN user_ui_preferences p ON p.user_id = t.id
         LEFT JOIN account_safety g ON g.user_id = t.id
         WHERE o.id = ?1",
    )
    .bind(opener.as_u64() as i64)
    .bind(target.as_u64() as i64)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.and_then(|(status,)| status))
}

async fn sender_answered(
    tx: &mut Transaction<'static, Sqlite>,
    dm_id: ChannelId,
    holder: UserId,
) -> sqlx::Result<Option<UserId>> {
    let row = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT s.user_id
         FROM dm_recipients s
         JOIN dm_channels d ON d.id = s.dm_id AND d.is_group = 0
         WHERE s.dm_id = ?1 AND s.user_id <> ?2
           AND EXISTS (SELECT 1 FROM dm_recipients r
                       JOIN dm_recipients o ON o.dm_id = r.dm_id AND o.user_id = s.user_id
                       WHERE r.user_id = ?2 AND r.{HELD})"
    ))
    .bind(dm_id.as_u64() as i64)
    .bind(holder.as_u64() as i64)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|(id,)| UserId::from_u64(id as u64)))
}

async fn counterpart(
    tx: &mut Transaction<'static, Sqlite>,
    dm_id: ChannelId,
    holder: UserId,
) -> sqlx::Result<Option<UserId>> {
    let row = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT s.user_id
         FROM dm_recipients r
         JOIN dm_channels d ON d.id = r.dm_id AND d.is_group = 0
         JOIN dm_recipients s ON s.dm_id = r.dm_id AND s.user_id <> r.user_id
         WHERE r.dm_id = ? AND r.user_id = ? AND r.{HELD}"
    ))
    .bind(dm_id.as_u64() as i64)
    .bind(holder.as_u64() as i64)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|(id,)| UserId::from_u64(id as u64)))
}

pub(crate) async fn charge(
    tx: &mut Transaction<'static, Sqlite>,
    dm_id: ChannelId,
    author: UserId,
) -> sqlx::Result<Charge> {
    let (used,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COALESCE(SUM(r.request_messages), 0)
         FROM dm_recipients r
         JOIN dm_channels d ON d.id = r.dm_id AND d.is_group = 0
         JOIN dm_recipients s ON s.dm_id = r.dm_id AND s.user_id = ?2
         WHERE r.{HELD}
           AND r.user_id = (SELECT h.user_id FROM dm_recipients h
                            JOIN dm_channels g ON g.id = h.dm_id AND g.is_group = 0
                            WHERE h.dm_id = ?1 AND h.user_id <> ?2 AND h.{HELD})"
    ))
    .bind(dm_id.as_u64() as i64)
    .bind(author.as_u64() as i64)
    .fetch_one(&mut **tx)
    .await?;
    if used >= i64::from(MESSAGE_REQUEST_LIMIT) {
        return Ok(Charge::Full);
    }
    let counted = sqlx::query(&format!(
        "UPDATE dm_recipients SET request_messages = request_messages + 1
         WHERE dm_id = ?1 AND user_id <> ?2 AND {HELD}
           AND EXISTS (SELECT 1 FROM dm_channels d WHERE d.id = ?1 AND d.is_group = 0)"
    ))
    .bind(dm_id.as_u64() as i64)
    .bind(author.as_u64() as i64)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    Ok(if counted > 0 {
        Charge::Counted
    } else {
        Charge::Free
    })
}

pub(crate) async fn settle(
    tx: &mut Transaction<'static, Sqlite>,
    holder: UserId,
    sender: UserId,
) -> sqlx::Result<Vec<ChannelId>> {
    let settled = channel_ids(
        sqlx::query_as::<_, (i64,)>(&format!(
            "UPDATE dm_recipients SET request_status = NULL, request_messages = 0
             WHERE user_id = ?1 AND {HELD}
               AND dm_id IN (SELECT s.dm_id FROM dm_recipients s
                             JOIN dm_channels d ON d.id = s.dm_id AND d.is_group = 0
                             WHERE s.user_id = ?2)
             RETURNING dm_id"
        ))
        .bind(holder.as_u64() as i64)
        .bind(sender.as_u64() as i64)
        .fetch_all(&mut **tx)
        .await?,
    );
    for dm_id in &settled {
        sqlx::query(
            "INSERT OR IGNORE INTO dm_read_states (user_id, dm_id, last_read_message_id, unread_count)
             VALUES (?, ?, 0, 0)",
        )
        .bind(holder.as_u64() as i64)
        .bind(dm_id.as_u64() as i64)
        .execute(&mut **tx)
        .await?;
        read_states::recount_dm(tx, *dm_id).await?;
    }
    Ok(settled)
}

pub(crate) async fn settle_by_answer(
    tx: &mut Transaction<'static, Sqlite>,
    dm_id: ChannelId,
    author: UserId,
) -> sqlx::Result<Vec<ChannelId>> {
    match sender_answered(tx, dm_id, author).await? {
        Some(sender) => settle(tx, author, sender).await,
        None => Ok(Vec::new()),
    }
}

pub async fn accept_unwritten(
    pool: &SqlitePool,
    holder: UserId,
    dm_id: ChannelId,
) -> sqlx::Result<Vec<ChannelId>> {
    let mut tx = begin_immediate(pool).await?;
    let Some(sender) = sender_answered(&mut tx, dm_id, holder).await? else {
        tx.rollback().await?;
        return Ok(Vec::new());
    };
    let (written,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COALESCE(SUM(r.request_messages), 0)
         FROM dm_recipients r
         JOIN dm_recipients s ON s.dm_id = r.dm_id AND s.user_id = ?2
         WHERE r.user_id = ?1 AND r.{HELD}"
    ))
    .bind(holder.as_u64() as i64)
    .bind(sender.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    if written > 0 {
        tx.rollback().await?;
        return Ok(Vec::new());
    }
    let settled = settle(&mut tx, holder, sender).await?;
    tx.commit().await?;
    Ok(settled)
}

pub async fn accept(
    pool: &SqlitePool,
    holder: UserId,
    dm_id: ChannelId,
) -> sqlx::Result<Vec<ChannelId>> {
    let mut tx = begin_immediate(pool).await?;
    let Some(sender) = counterpart(&mut tx, dm_id, holder).await? else {
        tx.rollback().await?;
        return Ok(Vec::new());
    };
    let settled = settle(&mut tx, holder, sender).await?;
    tx.commit().await?;
    Ok(settled)
}

pub async fn accept_between(
    pool: &SqlitePool,
    left: UserId,
    right: UserId,
) -> sqlx::Result<Vec<(UserId, Vec<ChannelId>)>> {
    let mut tx = begin_immediate(pool).await?;
    let mut settled = Vec::new();
    for (holder, sender) in [(left, right), (right, left)] {
        let opened = settle(&mut tx, holder, sender).await?;
        if !opened.is_empty() {
            settled.push((holder, opened));
        }
    }
    tx.commit().await?;
    Ok(settled)
}

pub async fn dismiss(
    pool: &SqlitePool,
    holder: UserId,
    dm_id: ChannelId,
) -> sqlx::Result<Vec<ChannelId>> {
    let mut tx = begin_immediate(pool).await?;
    let Some(sender) = counterpart(&mut tx, dm_id, holder).await? else {
        tx.rollback().await?;
        return Ok(Vec::new());
    };
    let dismissed = channel_ids(
        sqlx::query_as::<_, (i64,)>(
            "UPDATE dm_recipients SET request_status = 'ignored'
             WHERE user_id = ?1 AND request_status = 'pending'
               AND dm_id IN (SELECT dm_id FROM dm_recipients WHERE user_id = ?2)
             RETURNING dm_id",
        )
        .bind(holder.as_u64() as i64)
        .bind(sender.as_u64() as i64)
        .fetch_all(&mut *tx)
        .await?,
    );
    tx.commit().await?;
    Ok(dismissed)
}

pub async fn held(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ChannelId>> {
    Ok(channel_ids(
        sqlx::query_as::<_, (i64,)>(&format!(
            "SELECT dm_id FROM dm_recipients WHERE user_id = ? AND {HELD} ORDER BY dm_id"
        ))
        .bind(user_id.as_u64() as i64)
        .fetch_all(pool)
        .await?,
    ))
}

pub async fn is_held(pool: &SqlitePool, user_id: UserId, dm_id: ChannelId) -> sqlx::Result<bool> {
    let row = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT 1 FROM dm_recipients WHERE dm_id = ? AND user_id = ? AND {HELD}"
    ))
    .bind(dm_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

pub async fn holders(
    pool: &SqlitePool,
    dm_id: ChannelId,
) -> sqlx::Result<Vec<(UserId, MessageRequestStatus)>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(&format!(
        "SELECT user_id, request_status = 'ignored' FROM dm_recipients WHERE dm_id = ? AND {HELD}"
    ))
    .bind(dm_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, dismissed)| {
            let status = if dismissed != 0 {
                MessageRequestStatus::Ignored
            } else {
                MessageRequestStatus::Pending
            };
            (UserId::from_u64(id as u64), status)
        })
        .collect())
}

pub async fn list(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<MessageRequest>> {
    let rows = sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(&format!(
        "SELECT r.dm_id, d.is_encrypted, s.user_id, COUNT(m.id), MAX(m.id)
         FROM dm_recipients r
         JOIN dm_channels d ON d.id = r.dm_id AND d.is_group = 0
         JOIN dm_recipients s ON s.dm_id = r.dm_id AND s.user_id <> r.user_id
         JOIN users u ON u.id = s.user_id AND u.deleted_at IS NULL
         JOIN dm_messages m ON m.dm_id = r.dm_id AND m.author_id = s.user_id AND m.deleted = 0
         WHERE r.user_id = ?1 AND r.request_status = 'pending'
           AND {heard}
           AND NOT EXISTS (SELECT 1 FROM relationships b
                           WHERE b.kind = 'blocked'
                             AND ((b.user_id = r.user_id AND b.target_id = s.user_id)
                                  OR (b.user_id = s.user_id AND b.target_id = r.user_id)))
         GROUP BY r.dm_id, d.is_encrypted, s.user_id
         ORDER BY MAX(m.id) DESC
         LIMIT ?2",
        heard = heard("r.user_id", "s.user_id"),
    ))
    .bind(user_id.as_u64() as i64)
    .bind(MESSAGE_REQUESTS_MAX as i64)
    .fetch_all(pool)
    .await?;
    let senders: Vec<UserId> = rows
        .iter()
        .map(|(_, _, sender, _, _)| UserId::from_u64(*sender as u64))
        .collect();
    let newest: Vec<MessageId> = rows
        .iter()
        .map(|(_, _, _, _, last)| MessageId::from_u64(*last as u64))
        .collect();
    let contents: HashMap<i64, String> = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, content FROM dm_messages WHERE id IN (SELECT value FROM json_each(?))",
    )
    .bind(id_list(&newest))
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let known: HashMap<UserId, rcord_proto::rest::User> = super::users::by_ids(pool, &senders)
        .await?
        .into_iter()
        .map(|user| (user.id, user))
        .collect();
    Ok(rows
        .into_iter()
        .filter_map(|(dm_id, encrypted, sender, count, last)| {
            known
                .get(&UserId::from_u64(sender as u64))
                .map(|user| MessageRequest {
                    dm_id: ChannelId::from_u64(dm_id as u64),
                    sender: user.clone(),
                    is_encrypted: encrypted != 0,
                    message_count: u32::try_from(count).unwrap_or(u32::MAX),
                    last_message_id: MessageId::from_u64(last as u64),
                    excerpt: contents
                        .get(&last)
                        .map(|content| request_excerpt(content))
                        .unwrap_or_default(),
                })
        })
        .collect())
}
