use super::{attachments, begin_immediate, erasing};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::rest::{Channel, ChannelType};
use sqlx::{Executor, Sqlite, SqlitePool};

type ChannelRow = (
    i64,
    i64,
    String,
    String,
    Option<i64>,
    i32,
    String,
    i64,
    i64,
    String,
    i64,
    Option<i64>,
    i64,
    i64,
);

const CHANNEL_COLUMNS: &str = "id, guild_id, name,
     CASE WHEN EXISTS (SELECT 1 FROM forum_channels f WHERE f.channel_id = channels.id AND f.media = 1)
          THEN 'media'
          WHEN EXISTS (SELECT 1 FROM forum_channels f WHERE f.channel_id = channels.id)
          THEN 'forum'
          WHEN EXISTS (SELECT 1 FROM stage_channels s WHERE s.channel_id = channels.id)
          THEN 'stage' ELSE kind END,
     parent_id, position, topic, slowmode_secs, user_limit, voice_status, is_temp_voice_generator,
     (SELECT t.owner_id FROM temp_voice_channels t WHERE t.channel_id = channels.id),
     is_announcement,
     default_spoiler | (summaries_disabled << 1) | (voice_encrypted << 2) | (nsfw << 3)
     | (EXISTS (SELECT 1 FROM public_web_open o WHERE o.channel_id = channels.id) << 4)
     | ((nsfw AND EXISTS (SELECT 1 FROM guild_summary_settings a JOIN guilds g ON g.id = a.guild_id
                          WHERE a.guild_id = channels.guild_id AND a.adult_rooms = 1 AND g.summaries_enabled = 1)) << 5)";

const SPOILER_FLAG: i64 = 1;
const UNSUMMARIZED_FLAG: i64 = 2;
const ENCRYPTED_FLAG: i64 = 4;
const NSFW_FLAG: i64 = 8;
const PUBLIC_WEB_FLAG: i64 = 16;
const ADULT_SUMMARIES_FLAG: i64 = 32;

fn stored_kind(kind: ChannelType) -> &'static str {
    match kind {
        ChannelType::Forum | ChannelType::Media => ChannelType::Text.as_str(),
        ChannelType::Stage => ChannelType::Voice.as_str(),
        other => other.as_str(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlowmodeClaim {
    Granted { previous: Option<i64> },
    Wait { remaining_ms: i64 },
}

pub(crate) async fn insert_with<'e, E>(executor: E, ch: &Channel) -> sqlx::Result<()>
where
    E: Executor<'e, Database = Sqlite>,
{
    sqlx::query(
        "INSERT INTO channels
             (id, guild_id, name, kind, parent_id, position, topic, slowmode_secs, user_limit,
              voice_status, is_temp_voice_generator, is_announcement, default_spoiler,
              summaries_disabled, voice_encrypted, nsfw)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(ch.id.as_u64() as i64)
    .bind(ch.guild_id.as_u64() as i64)
    .bind(&ch.name)
    .bind(stored_kind(ch.kind))
    .bind(ch.parent_id.map(|id| id.as_u64() as i64))
    .bind(ch.position)
    .bind(&ch.topic)
    .bind(i64::from(ch.slowmode_secs))
    .bind(i64::from(ch.user_limit))
    .bind(&ch.voice_status)
    .bind(i64::from(ch.is_temp_voice_generator))
    .bind(i64::from(ch.is_announcement))
    .bind(i64::from(ch.default_spoiler))
    .bind(i64::from(ch.summaries_disabled))
    .bind(i64::from(ch.voice_encrypted))
    .bind(i64::from(ch.nsfw))
    .execute(executor)
    .await?;
    Ok(())
}

pub(crate) async fn insert_kind_rows(
    tx: &mut sqlx::Transaction<'static, Sqlite>,
    ch: &Channel,
    stage_topic: &str,
) -> sqlx::Result<()> {
    insert_with(&mut **tx, ch).await?;
    match ch.kind {
        ChannelType::Forum | ChannelType::Media => {
            sqlx::query("INSERT INTO forum_channels (channel_id, media) VALUES (?, ?)")
                .bind(ch.id.as_u64() as i64)
                .bind(i64::from(ch.kind == ChannelType::Media))
                .execute(&mut **tx)
                .await?;
        }
        ChannelType::Stage => {
            sqlx::query("INSERT INTO stage_channels (channel_id, stage_topic) VALUES (?, ?)")
                .bind(ch.id.as_u64() as i64)
                .bind(stage_topic)
                .execute(&mut **tx)
                .await?;
        }
        _ => {}
    }
    Ok(())
}

pub async fn insert(pool: &SqlitePool, ch: &Channel) -> sqlx::Result<()> {
    if !matches!(
        ch.kind,
        ChannelType::Forum | ChannelType::Media | ChannelType::Stage
    ) {
        return insert_with(pool, ch).await;
    }
    let mut tx = begin_immediate(pool).await?;
    insert_kind_rows(&mut tx, ch, "").await?;
    tx.commit().await
}

pub async fn count_in_guild(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<usize> {
    let held: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM channels WHERE guild_id = ?")
        .bind(guild_id.as_u64() as i64)
        .fetch_one(pool)
        .await?;
    Ok(usize::try_from(held).unwrap_or(usize::MAX))
}

pub async fn guilds_of(
    pool: &SqlitePool,
    channel_ids: &[ChannelId],
) -> sqlx::Result<std::collections::HashMap<ChannelId, GuildId>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT id, guild_id FROM channels
         WHERE guild_id <> 0 AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(super::id_list(channel_ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, guild_id)| {
            (
                ChannelId::from_u64(id as u64),
                GuildId::from_u64(guild_id as u64),
            )
        })
        .collect())
}

pub async fn list_guild(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<Channel>> {
    let rows = sqlx::query_as::<_, ChannelRow>(&format!(
        "SELECT {CHANNEL_COLUMNS} FROM channels WHERE guild_id = ? ORDER BY position, id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_channel).collect())
}

pub async fn get(pool: &SqlitePool, id: ChannelId) -> sqlx::Result<Option<Channel>> {
    let row = sqlx::query_as::<_, ChannelRow>(&format!(
        "SELECT {CHANNEL_COLUMNS} FROM channels WHERE id = ? AND guild_id <> 0"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_channel))
}

pub async fn next_position(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<i32> {
    let (next,) = sqlx::query_as::<_, (i32,)>(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM channels WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(next)
}

pub async fn update(pool: &SqlitePool, ch: &Channel) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE channels
         SET name = ?, parent_id = ?, position = ?, topic = ?, slowmode_secs = ?, user_limit = ?,
             is_temp_voice_generator = ?, is_announcement = ?, default_spoiler = ?,
             summaries_disabled = ?, voice_encrypted = ?, nsfw = ?,
             adult_until = CASE WHEN nsfw = 1 AND ? = 0
                 THEN COALESCE((SELECT MAX(m.id) FROM messages m WHERE m.channel_id = channels.id), 0)
                 ELSE adult_until END
         WHERE id = ? AND guild_id = ?",
    )
    .bind(&ch.name)
    .bind(ch.parent_id.map(|id| id.as_u64() as i64))
    .bind(ch.position)
    .bind(&ch.topic)
    .bind(i64::from(ch.slowmode_secs))
    .bind(i64::from(ch.user_limit))
    .bind(i64::from(ch.is_temp_voice_generator))
    .bind(i64::from(ch.is_announcement))
    .bind(i64::from(ch.default_spoiler))
    .bind(i64::from(ch.summaries_disabled))
    .bind(i64::from(ch.voice_encrypted))
    .bind(i64::from(ch.nsfw))
    .bind(i64::from(ch.nsfw))
    .bind(ch.id.as_u64() as i64)
    .bind(ch.guild_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn adult_until(pool: &SqlitePool, id: ChannelId) -> sqlx::Result<Option<MessageId>> {
    let until = sqlx::query_scalar::<_, i64>("SELECT adult_until FROM channels WHERE id = ?")
        .bind(id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(until
        .filter(|until| *until > 0)
        .map(|until| MessageId::from_u64(until as u64)))
}

pub async fn apply_layout(pool: &SqlitePool, placed: &[Channel]) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    for ch in placed {
        sqlx::query(
            "UPDATE channels SET parent_id = ?, position = ? WHERE id = ? AND guild_id = ?",
        )
        .bind(ch.parent_id.map(|id| id.as_u64() as i64))
        .bind(ch.position)
        .bind(ch.id.as_u64() as i64)
        .bind(ch.guild_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn delete(pool: &SqlitePool, id: ChannelId) -> sqlx::Result<Option<Vec<String>>> {
    let mut tx = begin_immediate(pool).await?;
    let here = sqlx::query("SELECT 1 FROM channels WHERE id = ? AND guild_id <> ?")
        .bind(id.as_u64() as i64)
        .bind(erasing::NOWHERE)
        .fetch_optional(&mut *tx)
        .await?;
    if here.is_none() {
        tx.rollback().await?;
        return Ok(None);
    }
    sqlx::query(
        "UPDATE reports SET adult_room = 1
         WHERE channel_id = ?1 AND EXISTS (SELECT 1 FROM channels WHERE id = ?1 AND nsfw = 1)",
    )
    .bind(id.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE guild_events
         SET adult_room = COALESCE((SELECT nsfw FROM channels WHERE id = ?1), adult_room)
         WHERE channel_id = ?1",
    )
    .bind(id.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    let heavy = erasing::is_heavy(&mut tx, "?", id.as_u64() as i64).await?;
    if heavy && erasing::set_aside(&mut tx, &[id.as_u64() as i64]).await? {
        tx.commit().await?;
        return Ok(Some(Vec::new()));
    }
    let stored = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT a.stored_name, a.thumb_path
         FROM attachments a
         JOIN messages m ON m.id = a.message_id
         WHERE m.channel_id = ?
         ORDER BY a.id",
    )
    .bind(id.as_u64() as i64)
    .fetch_all(&mut *tx)
    .await?;
    for statement in [
        "DELETE FROM messages WHERE channel_id = ?",
        "DELETE FROM channels WHERE id = ?",
    ] {
        sqlx::query(statement)
            .bind(id.as_u64() as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Some(attachments::flatten_names(stored)))
}

pub async fn claim_slowmode(
    pool: &SqlitePool,
    channel_id: ChannelId,
    user_id: UserId,
    now_ms: i64,
    interval_ms: i64,
) -> sqlx::Result<SlowmodeClaim> {
    let mut tx = begin_immediate(pool).await?;
    let previous = sqlx::query_as::<_, (i64,)>(
        "SELECT last_sent_at FROM channel_slowmode WHERE channel_id = ? AND user_id = ?",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?
    .map(|(last_sent_at,)| last_sent_at);
    let remaining_ms = slowmode_remaining(previous, now_ms, interval_ms);
    if remaining_ms > 0 {
        tx.rollback().await?;
        return Ok(SlowmodeClaim::Wait { remaining_ms });
    }
    sqlx::query(
        "INSERT INTO channel_slowmode (channel_id, user_id, last_sent_at) VALUES (?, ?, ?)
         ON CONFLICT (channel_id, user_id) DO UPDATE SET last_sent_at = excluded.last_sent_at",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(now_ms)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(SlowmodeClaim::Granted { previous })
}

pub fn slowmode_remaining(previous: Option<i64>, now_ms: i64, interval_ms: i64) -> i64 {
    match previous {
        Some(last_sent_at) if last_sent_at <= now_ms => {
            (last_sent_at.saturating_add(interval_ms) - now_ms).max(0)
        }
        _ => 0,
    }
}

pub async fn restore_slowmode(
    pool: &SqlitePool,
    channel_id: ChannelId,
    user_id: UserId,
    previous: Option<i64>,
) -> sqlx::Result<()> {
    match previous {
        Some(last_sent_at) => {
            sqlx::query(
                "UPDATE channel_slowmode SET last_sent_at = ? WHERE channel_id = ? AND user_id = ?",
            )
            .bind(last_sent_at)
            .bind(channel_id.as_u64() as i64)
            .bind(user_id.as_u64() as i64)
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM channel_slowmode WHERE channel_id = ? AND user_id = ?")
                .bind(channel_id.as_u64() as i64)
                .bind(user_id.as_u64() as i64)
                .execute(pool)
                .await?;
        }
    }
    Ok(())
}

pub async fn purge_slowmode(pool: &SqlitePool, sent_before_ms: i64) -> sqlx::Result<u64> {
    let purged = sqlx::query("DELETE FROM channel_slowmode WHERE last_sent_at < ?")
        .bind(sent_before_ms)
        .execute(pool)
        .await?;
    Ok(purged.rows_affected())
}

pub async fn set_voice_status(
    pool: &SqlitePool,
    channel_id: ChannelId,
    status: &str,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE channels SET voice_status = ? WHERE id = ? AND kind = 'voice' AND voice_status <> ?",
    )
    .bind(status)
    .bind(channel_id.as_u64() as i64)
    .bind(status)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn with_voice_status(pool: &SqlitePool) -> sqlx::Result<Vec<(ChannelId, GuildId)>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT id, guild_id FROM channels WHERE kind = 'voice' AND voice_status <> '' ORDER BY id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, guild)| {
            (
                ChannelId::from_u64(id as u64),
                GuildId::from_u64(guild as u64),
            )
        })
        .collect())
}

fn map_channel(row: ChannelRow) -> Option<Channel> {
    let (
        id,
        guild_id,
        name,
        kind,
        parent_id,
        position,
        topic,
        slowmode_secs,
        user_limit,
        voice_status,
        generator,
        temp_owner,
        announcement,
        flags,
    ) = row;
    Some(Channel {
        id: ChannelId::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        name,
        kind: ChannelType::parse(&kind)?,
        parent_id: parent_id.map(|p| ChannelId::from_u64(p as u64)),
        position,
        topic,
        slowmode_secs: u32::try_from(slowmode_secs).unwrap_or(0),
        user_limit: u32::try_from(user_limit).unwrap_or(0),
        voice_status,
        is_temp_voice_generator: generator != 0,
        temp_voice_owner_id: temp_owner.map(|owner| UserId::from_u64(owner as u64)),
        is_announcement: announcement != 0,
        default_spoiler: flags & SPOILER_FLAG != 0,
        summaries_disabled: flags & UNSUMMARIZED_FLAG != 0,
        voice_encrypted: flags & ENCRYPTED_FLAG != 0,
        nsfw: flags & NSFW_FLAG != 0,
        public_web: flags & PUBLIC_WEB_FLAG != 0,
        adult_summaries: flags & ADULT_SUMMARIES_FLAG != 0,
        permission_overwrites: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: &str, parent_id: Option<i64>) -> ChannelRow {
        (
            5,
            1,
            "general".to_string(),
            kind.to_string(),
            parent_id,
            3,
            "Annonces".to_string(),
            30,
            0,
            String::new(),
            0,
            None,
            0,
            SPOILER_FLAG,
        )
    }

    #[test]
    fn rows_map_to_channels_and_unknown_kinds_are_skipped() {
        let text = map_channel(row("text", Some(4))).expect("text channel");
        assert_eq!(text.id, ChannelId::from_u64(5));
        assert_eq!(text.guild_id, GuildId::from_u64(1));
        assert_eq!(text.kind, ChannelType::Text);
        assert_eq!(text.parent_id, Some(ChannelId::from_u64(4)));
        assert_eq!(text.position, 3);
        assert_eq!(text.topic, "Annonces");
        assert_eq!((text.slowmode_secs, text.user_limit), (30, 0));
        assert_eq!(
            map_channel(row("voice", None)).map(|channel| channel.kind),
            Some(ChannelType::Voice)
        );
        assert_eq!(
            map_channel(row("category", None)).map(|channel| channel.kind),
            Some(ChannelType::Category)
        );
        assert!(map_channel(row("announcement", None)).is_none());
        assert_eq!(
            map_channel(row("stage", None)).map(|channel| channel.kind),
            Some(ChannelType::Stage)
        );
        assert_eq!(stored_kind(ChannelType::Stage), "voice");
        assert_eq!(
            map_channel(row("forum", None)).map(|channel| channel.kind),
            Some(ChannelType::Forum)
        );
        assert_eq!(stored_kind(ChannelType::Forum), "text");
        assert_eq!(stored_kind(ChannelType::Media), "text");
        assert_eq!(stored_kind(ChannelType::Voice), "voice");
        assert_eq!(
            map_channel(row("media", None)).map(|channel| channel.kind),
            Some(ChannelType::Media)
        );
        assert!(text.default_spoiler);
    }

    #[test]
    fn slowmode_waits_only_for_the_rest_of_the_interval() {
        assert_eq!(slowmode_remaining(None, 10_000, 5_000), 0);
        assert_eq!(slowmode_remaining(Some(8_000), 10_000, 5_000), 3_000);
        assert_eq!(slowmode_remaining(Some(5_000), 10_000, 5_000), 0);
        assert_eq!(slowmode_remaining(Some(1_000), 10_000, 5_000), 0);
        assert_eq!(
            slowmode_remaining(Some(12_000), 10_000, 5_000),
            0,
            "a mark from the future never locks the member out"
        );
        assert_eq!(
            slowmode_remaining(Some(i64::MAX - 1), i64::MAX - 1, i64::MAX),
            1,
            "the deadline saturates instead of overflowing"
        );
    }
}
