use super::retention::ExpiredMessages;
use super::{attachments, begin_immediate, bookmarks, polls, read_states, reminders};
use rcord_proto::ids::{ChannelId, GuildId, MessageId};
use sqlx::{Sqlite, SqlitePool, Transaction};
use std::collections::BTreeMap;

pub const SWEEP_BATCH: i64 = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vanished {
    pub expired: ExpiredMessages,
    pub stored: Vec<String>,
}

async fn vanish_channel_messages(
    tx: &mut Transaction<'static, Sqlite>,
    now_secs: i64,
    found: &mut BTreeMap<(i64, i64), Vec<MessageId>>,
    stored: &mut Vec<String>,
) -> sqlx::Result<u64> {
    let rows = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT m.id, m.channel_id, c.guild_id FROM messages m
         JOIN channels c ON c.id = m.channel_id
         WHERE m.expires_at IS NOT NULL AND m.expires_at <= ? AND m.deleted = 0
         ORDER BY m.id LIMIT ?",
    )
    .bind(now_secs)
    .bind(SWEEP_BATCH)
    .fetch_all(&mut **tx)
    .await?;
    for (id, channel_id, guild_id) in &rows {
        let message_id = MessageId::from_u64(*id as u64);
        sqlx::query("UPDATE messages SET deleted = 1, pinned = 0, content = '' WHERE id = ?")
            .bind(id)
            .execute(&mut **tx)
            .await?;
        read_states::forget_mentions(tx, ChannelId::from_u64(*channel_id as u64), message_id)
            .await?;
        polls::discard(tx, message_id).await?;
        super::chat::discard(tx, message_id).await?;
        bookmarks::discard(tx, message_id).await?;
        reminders::discard(tx, message_id).await?;
        stored.extend(attachments::detach_from_message(tx, "message_id", message_id).await?);
        found
            .entry((*guild_id, *channel_id))
            .or_default()
            .push(message_id);
    }
    Ok(rows.len() as u64)
}

async fn vanish_dm_messages(
    tx: &mut Transaction<'static, Sqlite>,
    now_secs: i64,
    found: &mut BTreeMap<i64, Vec<MessageId>>,
    stored: &mut Vec<String>,
) -> sqlx::Result<u64> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT id, dm_id FROM dm_messages
         WHERE expires_at IS NOT NULL AND expires_at <= ? AND deleted = 0
         ORDER BY id LIMIT ?",
    )
    .bind(now_secs)
    .bind(SWEEP_BATCH)
    .fetch_all(&mut **tx)
    .await?;
    let mut touched: Vec<i64> = Vec::new();
    for (id, dm_id) in &rows {
        let message_id = MessageId::from_u64(*id as u64);
        sqlx::query("UPDATE dm_messages SET deleted = 1, pinned = 0, content = '', ciphertext = NULL, nonce = NULL, sender_key_id = NULL, e2ee_envelope = NULL WHERE id = ?")
            .bind(id)
            .execute(&mut **tx)
            .await?;
        polls::discard(tx, message_id).await?;
        super::chat::discard(tx, message_id).await?;
        bookmarks::discard(tx, message_id).await?;
        reminders::discard(tx, message_id).await?;
        stored.extend(attachments::detach_from_message(tx, "dm_message_id", message_id).await?);
        found.entry(*dm_id).or_default().push(message_id);
        if !touched.contains(dm_id) {
            touched.push(*dm_id);
        }
    }
    for dm_id in touched {
        read_states::recount_dm(tx, ChannelId::from_u64(dm_id as u64)).await?;
    }
    Ok(rows.len() as u64)
}

pub async fn take_expired(pool: &SqlitePool, now_secs: i64) -> sqlx::Result<Vanished> {
    let mut channels: BTreeMap<(i64, i64), Vec<MessageId>> = BTreeMap::new();
    let mut dms: BTreeMap<i64, Vec<MessageId>> = BTreeMap::new();
    let mut stored = Vec::new();
    let mut removed = 0u64;
    loop {
        let mut tx = begin_immediate(pool).await?;
        let held = std::time::Instant::now();
        let in_channels =
            vanish_channel_messages(&mut tx, now_secs, &mut channels, &mut stored).await?;
        let in_dms = vanish_dm_messages(&mut tx, now_secs, &mut dms, &mut stored).await?;
        tx.commit().await?;
        removed += in_channels + in_dms;
        if in_channels < SWEEP_BATCH as u64 && in_dms < SWEEP_BATCH as u64 {
            break;
        }
        super::retention::let_others_write(held).await;
    }
    Ok(Vanished {
        expired: ExpiredMessages {
            removed,
            channels: channels
                .into_iter()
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
                .map(|(dm, ids)| (ChannelId::from_u64(dm as u64), ids))
                .collect(),
        },
        stored,
    })
}
