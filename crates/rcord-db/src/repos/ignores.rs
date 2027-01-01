use super::erasing::ERASED_ROOMS;
use super::message_apps::said_by;
use super::{begin_immediate, id_list, read_states};
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::ignores::{IgnoredUser, IGNORES_MAX};
use rcord_proto::security::ExportedCloseFriend;
use sqlx::{Sqlite, SqlitePool, Transaction};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoreOutcome {
    Ignored,
    AlreadyIgnored,
    LimitReached,
}

pub(crate) fn heard(viewer: &str, author: &str) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM user_ignores ig
                     WHERE ig.user_id = {viewer} AND ig.target_user_id = {author})"
    )
}

pub(crate) fn heard_message(viewer: &str) -> String {
    heard_through(viewer, "message_app_data")
}

pub(crate) fn heard_dm_message(viewer: &str) -> String {
    heard_through(viewer, "dm_message_app_data")
}

fn heard_through(viewer: &str, table: &str) -> String {
    let launcher =
        format!("(SELECT pa.personal_user_id FROM {table} pa WHERE pa.message_id = m.id)");
    format!(
        "{} AND {}",
        heard(viewer, "m.author_id"),
        heard(viewer, &launcher)
    )
}

pub async fn ids(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT target_user_id FROM user_ignores WHERE user_id = ? ORDER BY target_user_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}

pub async fn list(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<IgnoredUser>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT i.target_user_id, i.created_at
         FROM user_ignores i JOIN users u ON u.id = i.target_user_id
         WHERE i.user_id = ? AND u.deleted_at IS NULL
         ORDER BY u.username COLLATE NOCASE",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let ids: Vec<UserId> = rows
        .iter()
        .map(|(id, _)| UserId::from_u64(*id as u64))
        .collect();
    let mut known: HashMap<UserId, rcord_proto::rest::User> = super::users::by_ids(pool, &ids)
        .await?
        .into_iter()
        .map(|user| (user.id, user))
        .collect();
    Ok(rows
        .into_iter()
        .filter_map(|(id, created_at)| {
            known
                .remove(&UserId::from_u64(id as u64))
                .map(|user| IgnoredUser { user, created_at })
        })
        .collect())
}

pub async fn ignores(pool: &SqlitePool, user_id: UserId, target: UserId) -> sqlx::Result<bool> {
    Ok(deaf_among(pool, &[user_id], target)
        .await?
        .contains(&user_id))
}

pub async fn deaf_among(
    pool: &SqlitePool,
    listeners: &[UserId],
    author: UserId,
) -> sqlx::Result<HashSet<UserId>> {
    if listeners.is_empty() {
        return Ok(HashSet::new());
    }
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM user_ignores
         WHERE target_user_id = ? AND user_id IN (SELECT value FROM json_each(?))",
    )
    .bind(author.as_u64() as i64)
    .bind(id_list(listeners))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}

pub async fn add(
    pool: &SqlitePool,
    user_id: UserId,
    target: UserId,
    now: i64,
) -> sqlx::Result<IgnoreOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let (held, known) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COUNT(*), COALESCE(SUM(target_user_id = ?2), 0) FROM user_ignores WHERE user_id = ?1",
    )
    .bind(user_id.as_u64() as i64)
    .bind(target.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    if known > 0 {
        tx.rollback().await?;
        return Ok(IgnoreOutcome::AlreadyIgnored);
    }
    if held >= IGNORES_MAX as i64 {
        tx.rollback().await?;
        return Ok(IgnoreOutcome::LimitReached);
    }
    sqlx::query("INSERT INTO user_ignores (user_id, target_user_id, created_at) VALUES (?, ?, ?)")
        .bind(user_id.as_u64() as i64)
        .bind(target.as_u64() as i64)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    recount(&mut tx, user_id, target).await?;
    tx.commit().await?;
    Ok(IgnoreOutcome::Ignored)
}

pub async fn remove(pool: &SqlitePool, user_id: UserId, target: UserId) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let removed = sqlx::query("DELETE FROM user_ignores WHERE user_id = ? AND target_user_id = ?")
        .bind(user_id.as_u64() as i64)
        .bind(target.as_u64() as i64)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        > 0;
    if removed {
        recount(&mut tx, user_id, target).await?;
    }
    tx.commit().await?;
    Ok(removed)
}

async fn recount(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
    target: UserId,
) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "INSERT OR IGNORE INTO channel_read_states (user_id, channel_id, last_read_message_id, mention_count)
         SELECT DISTINCT ?1, m.channel_id, 0, 0
         FROM message_mentions mm JOIN messages m ON m.id = mm.message_id
         LEFT JOIN message_app_data pa ON pa.message_id = m.id
         WHERE mm.user_id = ?1 AND m.deleted = 0 AND m.thread_id IS NULL
           AND m.channel_id NOT IN {ERASED_ROOMS}
           AND ?2 IN (m.author_id, pa.personal_user_id)"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(target.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    let channels = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT DISTINCT m.channel_id FROM ({}) said
         CROSS JOIN messages m ON m.id = said.id
         JOIN channel_read_states r ON r.channel_id = m.channel_id AND r.user_id = ?1
         WHERE m.id > r.last_read_message_id AND m.deleted = 0 AND m.thread_id IS NULL",
        said_by("?2")
    ))
    .bind(user_id.as_u64() as i64)
    .bind(target.as_u64() as i64)
    .fetch_all(&mut **tx)
    .await?;
    for (channel_id,) in channels {
        read_states::recount_channel(tx, user_id, ChannelId::from_u64(channel_id as u64)).await?;
    }
    let conversations = sqlx::query_as::<_, (i64,)>(
        "SELECT mine.dm_id FROM dm_recipients mine
         JOIN dm_recipients theirs ON theirs.dm_id = mine.dm_id AND theirs.user_id = ?2
         WHERE mine.user_id = ?1",
    )
    .bind(user_id.as_u64() as i64)
    .bind(target.as_u64() as i64)
    .fetch_all(&mut **tx)
    .await?;
    for (dm_id,) in conversations {
        sqlx::query(
            "INSERT OR IGNORE INTO dm_read_states (user_id, dm_id, last_read_message_id, unread_count)
             VALUES (?, ?, 0, 0)",
        )
        .bind(user_id.as_u64() as i64)
        .bind(dm_id)
        .execute(&mut **tx)
        .await?;
        read_states::recount_dm(tx, ChannelId::from_u64(dm_id as u64)).await?;
    }
    Ok(())
}

pub async fn exported(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<ExportedCloseFriend>> {
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT i.target_user_id, u.username, i.created_at
         FROM user_ignores i JOIN users u ON u.id = i.target_user_id
         WHERE i.user_id = ?
         ORDER BY i.created_at, i.target_user_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, username, created_at)| ExportedCloseFriend {
            user_id: UserId::from_u64(id as u64),
            username,
            created_at,
        })
        .collect())
}
