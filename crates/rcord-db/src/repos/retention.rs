use super::{begin_immediate, id_list};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, Snowflake};
use sqlx::SqlitePool;
use std::collections::BTreeMap;

const BATCH: i64 = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExpiredMessages {
    pub removed: u64,
    pub channels: Vec<(GuildId, ChannelId, Vec<MessageId>)>,
    pub dms: Vec<(ChannelId, Vec<MessageId>)>,
}

impl ExpiredMessages {
    pub fn announced(&self) -> usize {
        let channels: usize = self.channels.iter().map(|(_, _, ids)| ids.len()).sum();
        let dms: usize = self.dms.iter().map(|(_, ids)| ids.len()).sum();
        channels + dms
    }
}

fn window(days: i64) -> String {
    format!("-{} days", days.max(1))
}

async fn drain(pool: &SqlitePool, statement: &str, days: i64) -> sqlx::Result<u64> {
    let window = window(days);
    let mut removed = 0u64;
    loop {
        let mut tx = begin_immediate(pool).await?;
        let batch = sqlx::query(statement)
            .bind(&window)
            .bind(BATCH)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        tx.commit().await?;
        removed += batch;
        if batch < BATCH as u64 {
            return Ok(removed);
        }
        tokio::task::yield_now().await;
    }
}

async fn drain_listed(
    pool: &SqlitePool,
    select: &str,
    delete: &str,
    window: &str,
    found: &mut BTreeMap<(i64, i64), Vec<MessageId>>,
) -> sqlx::Result<u64> {
    let mut removed = 0u64;
    loop {
        let mut tx = begin_immediate(pool).await?;
        let rows = sqlx::query_as::<_, (i64, i64, Option<i64>, i64)>(select)
            .bind(window)
            .bind(BATCH)
            .fetch_all(&mut *tx)
            .await?;
        let ids: Vec<Snowflake> = rows
            .iter()
            .map(|(id, _, _, _)| Snowflake::from_u64(*id as u64))
            .collect();
        if !ids.is_empty() {
            let listed = id_list(&ids);
            sqlx::query("DELETE FROM message_reminders WHERE message_id IN (SELECT value FROM json_each(?))")
                .bind(&listed)
                .execute(&mut *tx)
                .await?;
            sqlx::query(delete).bind(&listed).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        removed += rows.len() as u64;
        for (id, scope, guild, deleted) in &rows {
            if *deleted == 0 {
                found
                    .entry((guild.unwrap_or_default(), *scope))
                    .or_default()
                    .push(MessageId::from_u64(*id as u64));
            }
        }
        if (rows.len() as i64) < BATCH {
            return Ok(removed);
        }
        tokio::task::yield_now().await;
    }
}

pub async fn expire_messages_listed(pool: &SqlitePool, days: i64) -> sqlx::Result<ExpiredMessages> {
    let window = window(days);
    let mut channels = BTreeMap::new();
    let mut dms = BTreeMap::new();
    let channel_removed = drain_listed(
        pool,
        "SELECT m.id, m.channel_id, c.guild_id, m.deleted FROM messages m
         LEFT JOIN channels c ON c.id = m.channel_id
         WHERE m.created_at < datetime('now', ?) LIMIT ?",
        "DELETE FROM messages WHERE id IN (SELECT value FROM json_each(?))",
        &window,
        &mut channels,
    )
    .await?;
    let dm_removed = drain_listed(
        pool,
        "SELECT id, dm_id, NULL, deleted FROM dm_messages
         WHERE created_at < datetime('now', ?) LIMIT ?",
        "DELETE FROM dm_messages WHERE id IN (SELECT value FROM json_each(?))",
        &window,
        &mut dms,
    )
    .await?;
    Ok(ExpiredMessages {
        removed: channel_removed + dm_removed,
        channels: channels
            .into_iter()
            .filter(|((guild, _), _)| *guild != 0)
            .map(|((guild, channel), ids)| {
                (
                    GuildId::from_u64(guild as u64),
                    ChannelId::from_u64(channel as u64),
                    ids,
                )
            })
            .collect(),
        dms: dms
            .into_iter()
            .map(|((_, dm), ids)| (ChannelId::from_u64(dm as u64), ids))
            .collect(),
    })
}

pub async fn expire_messages(pool: &SqlitePool, days: i64) -> sqlx::Result<u64> {
    Ok(expire_messages_listed(pool, days).await?.removed)
}

pub async fn expire_attachments(pool: &SqlitePool, days: i64) -> sqlx::Result<u64> {
    drain(
        pool,
        "DELETE FROM attachments WHERE id IN (
             SELECT id FROM attachments
             WHERE created_at < datetime('now', ?)
               AND (message_id IS NOT NULL OR dm_message_id IS NOT NULL)
             LIMIT ?)",
        days,
    )
    .await
}

pub async fn expire_audit_entries(pool: &SqlitePool, days: i64) -> sqlx::Result<u64> {
    drain(
        pool,
        "DELETE FROM audit_logs WHERE id IN (
             SELECT id FROM audit_logs
             WHERE created_at < CAST(strftime('%s', 'now', ?) AS INTEGER)
             LIMIT ?)",
        days,
    )
    .await
}
