use super::begin_immediate;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::summaries::{snowflake_ms, ChannelSummary, GuildSummarySettings};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, SqliteConnection, SqlitePool};
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

type SummaryRow = (
    i64,
    i64,
    i64,
    String,
    String,
    i64,
    i64,
    i64,
    i64,
    String,
    i64,
    i64,
    i64,
);

const SUMMARY_COLUMNS: &str = "s.id, s.guild_id, s.channel_id, s.topic, s.summary,
     s.first_message_id, s.last_message_id, s.message_count, s.participant_count, s.model,
     s.created_at,
     EXISTS (SELECT 1 FROM channel_summary_reports r WHERE r.summary_id = s.id AND r.user_id = ?1),
     (SELECT COUNT(*) FROM channel_summary_reports r WHERE r.summary_id = s.id)";

const OPEN_ROOM: &str = "c.kind = 'text' AND c.summaries_disabled = 0 AND c.default_spoiler = 0
     AND NOT EXISTS (SELECT 1 FROM forum_channels f WHERE f.channel_id = c.id)
     AND (c.nsfw = 0 OR EXISTS (SELECT 1 FROM guild_summary_settings a
         WHERE a.guild_id = c.guild_id AND a.adult_rooms = 1))";
const CLOSED: i64 = i64::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub cursor: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildSwitch {
    pub changed: bool,
    pub cleared: Vec<ChannelId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdultSwitch {
    Changed {
        settings: GuildSummarySettings,
        cleared: Vec<ChannelId>,
    },
    Unchanged(GuildSummarySettings),
    ChangedMeanwhile,
    SummariesOff,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceMessage {
    pub id: MessageId,
    pub author_id: UserId,
    pub author_name: String,
    pub content: String,
    pub spoiler: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generated<'a> {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub topic: &'a str,
    pub summary: &'a str,
    pub covered: &'a [SourceMessage],
    pub model: &'a str,
    pub now: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreOutcome {
    Stored,
    StoredStale,
    Replaced,
    ChangedMeanwhile,
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportOutcome {
    Counted(u32),
    AlreadyReported(u32),
    Missing,
}

fn map_summary(row: SummaryRow, moderator: bool) -> ChannelSummary {
    let (
        id,
        guild_id,
        channel_id,
        topic,
        summary,
        first,
        last,
        messages,
        participants,
        model,
        created_at,
        reported,
        reports,
    ) = row;
    let first_message_id = MessageId::from_u64(first as u64);
    let last_message_id = MessageId::from_u64(last as u64);
    ChannelSummary {
        id: Snowflake::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        channel_id: ChannelId::from_u64(channel_id as u64),
        topic,
        summary,
        first_message_id,
        last_message_id,
        message_count: u32::try_from(messages).unwrap_or(0),
        participant_count: u32::try_from(participants).unwrap_or(0),
        model,
        created_at,
        started_at: snowflake_ms(first_message_id),
        ended_at: snowflake_ms(last_message_id),
        reported: reported != 0,
        report_count: moderator.then(|| u32::try_from(reports).unwrap_or(0)),
    }
}

pub fn fingerprint(messages: &[SourceMessage]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for message in messages {
        message.id.as_u64().hash(&mut hasher);
        message.author_name.hash(&mut hasher);
        message.content.hash(&mut hasher);
        message.spoiler.hash(&mut hasher);
    }
    hasher.finish()
}

pub fn participants(messages: &[SourceMessage]) -> u32 {
    let authors: BTreeSet<UserId> = messages.iter().map(|message| message.author_id).collect();
    u32::try_from(authors.len()).unwrap_or(u32::MAX)
}

async fn settings_in(
    connection: &mut SqliteConnection,
    guild_id: GuildId,
) -> sqlx::Result<GuildSummarySettings> {
    let row = sqlx::query_as::<_, (bool, bool, i64)>(
        "SELECT g.summaries_enabled, COALESCE(a.adult_rooms, 0), COALESCE(a.updated_at, 0)
         FROM guilds g LEFT JOIN guild_summary_settings a ON a.guild_id = g.id WHERE g.id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(connection)
    .await?;
    let (enabled, adult_rooms, updated_at) = row.unwrap_or_default();
    Ok(GuildSummarySettings {
        guild_id,
        enabled,
        adult_rooms,
        updated_at,
    })
}

pub async fn settings(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<GuildSummarySettings> {
    let mut connection = pool.acquire().await?;
    settings_in(&mut connection, guild_id).await
}

pub async fn guild_enabled(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<bool> {
    Ok(settings(pool, guild_id).await?.enabled)
}

async fn write_settings(
    connection: &mut SqliteConnection,
    settings: &GuildSummarySettings,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO guild_summary_settings (guild_id, adult_rooms, updated_at) VALUES (?, ?, ?)
         ON CONFLICT (guild_id) DO UPDATE
         SET adult_rooms = excluded.adult_rooms, updated_at = excluded.updated_at",
    )
    .bind(settings.guild_id.as_u64() as i64)
    .bind(settings.adult_rooms)
    .bind(settings.updated_at)
    .execute(connection)
    .await?;
    Ok(())
}

fn rooms(cleared: BTreeSet<i64>) -> Vec<ChannelId> {
    cleared
        .into_iter()
        .map(|channel_id| ChannelId::from_u64(channel_id as u64))
        .collect()
}

pub async fn set_guild_enabled(
    pool: &SqlitePool,
    guild_id: GuildId,
    enabled: bool,
    floor: i64,
    now: i64,
) -> sqlx::Result<GuildSwitch> {
    let guild = guild_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let mut cleared = BTreeSet::new();
    let before = settings_in(&mut tx, guild_id).await?;
    let changed = before.enabled != enabled
        && sqlx::query("UPDATE guilds SET summaries_enabled = ? WHERE id = ?")
            .bind(enabled)
            .bind(guild)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
    if changed {
        let after = GuildSummarySettings {
            adult_rooms: false,
            updated_at: now.max(before.updated_at.saturating_add(1)),
            ..before
        };
        write_settings(&mut tx, &after).await?;
    }
    if changed && enabled {
        sqlx::query(&format!(
            "INSERT INTO channel_summary_cursors (channel_id, last_message_id)
             SELECT c.id, CASE WHEN {OPEN_ROOM} THEN ?1 ELSE ?2 END
             FROM channels c WHERE c.guild_id = ?3
             ON CONFLICT (channel_id) DO UPDATE SET last_message_id = excluded.last_message_id"
        ))
        .bind(floor)
        .bind(CLOSED)
        .bind(guild)
        .execute(&mut *tx)
        .await?;
    }
    if changed && !enabled {
        cleared.extend(
            sqlx::query_as::<_, (i64,)>(
                "DELETE FROM channel_summaries WHERE guild_id = ? RETURNING channel_id",
            )
            .bind(guild)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|(channel_id,)| channel_id),
        );
        sqlx::query(
            "DELETE FROM channel_summary_cursors
             WHERE channel_id IN (SELECT id FROM channels WHERE guild_id = ?)",
        )
        .bind(guild)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(GuildSwitch {
        changed,
        cleared: rooms(cleared),
    })
}

pub async fn set_adult_rooms(
    pool: &SqlitePool,
    guild_id: GuildId,
    wanted: bool,
    read_at: i64,
    floor: i64,
    now: i64,
) -> sqlx::Result<AdultSwitch> {
    let guild = guild_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let before = settings_in(&mut tx, guild_id).await?;
    if before.updated_at != read_at {
        return Ok(AdultSwitch::ChangedMeanwhile);
    }
    if wanted && !before.enabled {
        return Ok(AdultSwitch::SummariesOff);
    }
    if before.adult_rooms == wanted {
        return Ok(AdultSwitch::Unchanged(before));
    }
    let after = GuildSummarySettings {
        adult_rooms: wanted,
        updated_at: now.max(before.updated_at.saturating_add(1)),
        ..before
    };
    write_settings(&mut tx, &after).await?;
    let cleared = close_adult_rooms(&mut tx, guild).await?;
    if wanted {
        sqlx::query(&format!(
            "UPDATE channel_summary_cursors SET last_message_id = ?1
             WHERE channel_id IN (
                 SELECT c.id FROM channels c WHERE c.guild_id = ?2 AND c.nsfw = 1 AND {OPEN_ROOM}
             )"
        ))
        .bind(floor)
        .bind(guild)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(AdultSwitch::Changed {
        settings: after,
        cleared,
    })
}

async fn close_adult_rooms(
    connection: &mut SqliteConnection,
    guild: i64,
) -> sqlx::Result<Vec<ChannelId>> {
    let (dated,) = sqlx::query_as::<_, (bool,)>(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('channels') WHERE name = 'adult_until')",
    )
    .fetch_one(&mut *connection)
    .await?;
    let past = if dated { "c.adult_until" } else { "0" };
    let cleared = sqlx::query_as::<_, (i64,)>(&format!(
        "DELETE FROM channel_summaries
         WHERE guild_id = ? AND EXISTS (
             SELECT 1 FROM channels c WHERE c.id = channel_summaries.channel_id
                 AND (c.nsfw = 1 OR channel_summaries.first_message_id <= {past})
         )
         RETURNING channel_id"
    ))
    .bind(guild)
    .fetch_all(&mut *connection)
    .await?
    .into_iter()
    .map(|(channel_id,)| channel_id)
    .collect();
    sqlx::query(
        "INSERT INTO channel_summary_cursors (channel_id, last_message_id)
         SELECT id, ? FROM channels WHERE guild_id = ? AND nsfw = 1
         ON CONFLICT (channel_id) DO UPDATE SET last_message_id = excluded.last_message_id",
    )
    .bind(CLOSED)
    .bind(guild)
    .execute(connection)
    .await?;
    Ok(rooms(cleared))
}

pub async fn close_adult_rooms_in(database: &Path) -> sqlx::Result<bool> {
    let mut connection = SqliteConnectOptions::new()
        .filename(database)
        .create_if_missing(false)
        .connect()
        .await?;
    let known: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'guild_summary_settings')",
    )
    .fetch_one(&mut connection)
    .await?;
    let mut open = Vec::new();
    if known {
        let mut tx = connection.begin().await?;
        open = sqlx::query_as::<_, (i64,)>(
            "UPDATE guild_summary_settings SET adult_rooms = 0, updated_at = updated_at + 1
             WHERE adult_rooms = 1 RETURNING guild_id",
        )
        .fetch_all(&mut *tx)
        .await?;
        for (guild,) in &open {
            close_adult_rooms(&mut tx, *guild).await?;
        }
        tx.commit().await?;
    }
    connection.close().await?;
    Ok(!open.is_empty())
}

async fn open_in(connection: &mut SqliteConnection, channel_id: ChannelId) -> sqlx::Result<bool> {
    sqlx::query_scalar(&format!(
        "SELECT EXISTS (
             SELECT 1 FROM channels c JOIN guilds g ON g.id = c.guild_id
             WHERE c.id = ? AND g.summaries_enabled = 1 AND {OPEN_ROOM}
         )"
    ))
    .bind(channel_id.as_u64() as i64)
    .fetch_one(connection)
    .await
}

pub async fn open(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<bool> {
    let mut connection = pool.acquire().await?;
    open_in(&mut connection, channel_id).await
}

pub async fn channel_settled(
    pool: &SqlitePool,
    channel_id: ChannelId,
    floor: i64,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let open = open_in(&mut tx, channel_id).await?;
    if !open {
        sqlx::query("DELETE FROM channel_summaries WHERE channel_id = ?")
            .bind(channel_id.as_u64() as i64)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "INSERT INTO channel_summary_cursors (channel_id, last_message_id) VALUES (?1, ?2)
         ON CONFLICT (channel_id) DO UPDATE SET last_message_id = excluded.last_message_id
         WHERE ?2 = ?3 OR last_message_id = ?3",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(if open { floor } else { CLOSED })
    .bind(CLOSED)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(open)
}

pub async fn candidates(pool: &SqlitePool, limit: i64) -> sqlx::Result<Vec<Candidate>> {
    let rows = sqlx::query_as::<_, (i64, i64, i64)>(&format!(
        "SELECT c.guild_id, c.id, MAX(COALESCE(k.last_message_id, 0), c.adult_until)
         FROM channels c
         JOIN guilds g ON g.id = c.guild_id
         LEFT JOIN channel_summary_cursors k ON k.channel_id = c.id
         WHERE g.summaries_enabled = 1
           AND {OPEN_ROOM}
           AND EXISTS (
               SELECT 1 FROM messages m
               WHERE m.channel_id = c.id AND m.thread_id IS NULL AND m.deleted = 0
                 AND m.id > MAX(COALESCE(k.last_message_id, 0), c.adult_until)
                 AND {NOT_AN_ALERT}
           )
         ORDER BY c.id
         LIMIT ?"
    ))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild, channel, cursor)| Candidate {
            guild_id: GuildId::from_u64(guild as u64),
            channel_id: ChannelId::from_u64(channel as u64),
            cursor,
        })
        .collect())
}

const NOT_AN_ALERT: &str = "NOT EXISTS (SELECT 1 FROM automod_alerts a WHERE a.message_id = m.id)";

const SOURCE_SELECT: &str =
    "SELECT m.id, m.author_id, COALESCE(NULLIF(u.display_name, ''), u.username), m.content,
            m.spoiler
     FROM messages m JOIN users u ON u.id = m.author_id";

fn map_source(rows: Vec<(i64, i64, String, String, i64)>) -> Vec<SourceMessage> {
    rows.into_iter()
        .map(
            |(id, author, author_name, content, spoiler)| SourceMessage {
                id: MessageId::from_u64(id as u64),
                author_id: UserId::from_u64(author as u64),
                author_name,
                content,
                spoiler: spoiler != 0,
            },
        )
        .collect()
}

pub async fn pending(
    pool: &SqlitePool,
    channel_id: ChannelId,
    after: i64,
    limit: i64,
) -> sqlx::Result<Vec<SourceMessage>> {
    let rows = sqlx::query_as::<_, (i64, i64, String, String, i64)>(&format!(
        "{SOURCE_SELECT}
         WHERE m.channel_id = ? AND m.thread_id IS NULL AND m.deleted = 0 AND m.id > ?
           AND {NOT_AN_ALERT}
         ORDER BY m.id ASC LIMIT ?"
    ))
    .bind(channel_id.as_u64() as i64)
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(map_source(rows))
}

async fn covered_with(
    connection: &mut SqliteConnection,
    channel_id: ChannelId,
    first: MessageId,
    last: MessageId,
    limit: i64,
) -> sqlx::Result<Vec<SourceMessage>> {
    let rows = sqlx::query_as::<_, (i64, i64, String, String, i64)>(&format!(
        "{SOURCE_SELECT}
         WHERE m.channel_id = ? AND m.thread_id IS NULL AND m.deleted = 0
           AND m.id BETWEEN ? AND ? AND {NOT_AN_ALERT}
         ORDER BY m.id ASC LIMIT ?"
    ))
    .bind(channel_id.as_u64() as i64)
    .bind(first.as_u64() as i64)
    .bind(last.as_u64() as i64)
    .bind(limit)
    .fetch_all(&mut *connection)
    .await?;
    Ok(map_source(rows))
}

pub async fn covered(
    pool: &SqlitePool,
    channel_id: ChannelId,
    first: MessageId,
    last: MessageId,
    limit: i64,
) -> sqlx::Result<Vec<SourceMessage>> {
    let mut connection = pool.acquire().await?;
    covered_with(&mut connection, channel_id, first, last, limit).await
}

pub async fn advance_cursor(
    pool: &SqlitePool,
    channel_id: ChannelId,
    through: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO channel_summary_cursors (channel_id, last_message_id) VALUES (?, ?)
         ON CONFLICT (channel_id) DO UPDATE
         SET last_message_id = MAX(last_message_id, excluded.last_message_id)",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(through)
    .execute(pool)
    .await?;
    Ok(())
}

fn span(covered: &[SourceMessage]) -> Option<(MessageId, MessageId)> {
    Some((covered.first()?.id, covered.last()?.id))
}

pub async fn store(
    pool: &SqlitePool,
    generated: &Generated<'_>,
    sent_fingerprint: u64,
) -> sqlx::Result<StoreOutcome> {
    let Some((first, last)) = span(generated.covered) else {
        return Ok(StoreOutcome::Gone);
    };
    let limit = i64::try_from(generated.covered.len()).unwrap_or(i64::MAX);
    let mut tx = begin_immediate(pool).await?;
    if !open_in(&mut tx, generated.channel_id).await? {
        return Ok(StoreOutcome::Gone);
    }
    let current = covered_with(&mut tx, generated.channel_id, first, last, limit + 1).await?;
    let stale = fingerprint(&current) != sent_fingerprint;
    sqlx::query(
        "INSERT INTO channel_summaries
             (id, guild_id, channel_id, topic, summary, first_message_id, last_message_id,
              message_count, participant_count, model, created_at, stale)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(generated.id.as_u64() as i64)
    .bind(generated.guild_id.as_u64() as i64)
    .bind(generated.channel_id.as_u64() as i64)
    .bind(generated.topic)
    .bind(generated.summary)
    .bind(first.as_u64() as i64)
    .bind(last.as_u64() as i64)
    .bind(limit)
    .bind(i64::from(participants(generated.covered)))
    .bind(generated.model)
    .bind(generated.now)
    .bind(i64::from(stale))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO channel_summary_cursors (channel_id, last_message_id) VALUES (?, ?)
         ON CONFLICT (channel_id) DO UPDATE
         SET last_message_id = MAX(last_message_id, excluded.last_message_id)",
    )
    .bind(generated.channel_id.as_u64() as i64)
    .bind(last.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(if stale {
        StoreOutcome::StoredStale
    } else {
        StoreOutcome::Stored
    })
}

pub async fn replace(
    pool: &SqlitePool,
    generated: &Generated<'_>,
    sent_fingerprint: u64,
) -> sqlx::Result<StoreOutcome> {
    let Some((first, last)) = span(generated.covered) else {
        return Ok(StoreOutcome::Gone);
    };
    let limit = i64::try_from(generated.covered.len()).unwrap_or(i64::MAX);
    let mut tx = begin_immediate(pool).await?;
    if !open_in(&mut tx, generated.channel_id).await? {
        return Ok(StoreOutcome::Gone);
    }
    let current = covered_with(&mut tx, generated.channel_id, first, last, limit + 1).await?;
    if fingerprint(&current) != sent_fingerprint {
        tx.rollback().await?;
        return Ok(StoreOutcome::ChangedMeanwhile);
    }
    let updated = sqlx::query(
        "UPDATE channel_summaries
         SET topic = ?, summary = ?, first_message_id = ?, last_message_id = ?, message_count = ?,
             participant_count = ?, model = ?, created_at = ?, stale = 0
         WHERE id = ? AND channel_id = ?",
    )
    .bind(generated.topic)
    .bind(generated.summary)
    .bind(first.as_u64() as i64)
    .bind(last.as_u64() as i64)
    .bind(limit)
    .bind(i64::from(participants(generated.covered)))
    .bind(generated.model)
    .bind(generated.now)
    .bind(generated.id.as_u64() as i64)
    .bind(generated.channel_id.as_u64() as i64)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query("DELETE FROM channel_summary_reports WHERE summary_id = ?")
        .bind(generated.id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(if updated == 1 {
        StoreOutcome::Replaced
    } else {
        StoreOutcome::Gone
    })
}

pub async fn stale(pool: &SqlitePool, limit: i64) -> sqlx::Result<Vec<ChannelSummary>> {
    let rows = sqlx::query_as::<_, SummaryRow>(&format!(
        "SELECT {SUMMARY_COLUMNS} FROM channel_summaries s
         WHERE s.stale = 1
         ORDER BY s.id LIMIT ?2"
    ))
    .bind(0_i64)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| map_summary(row, false))
        .collect())
}

pub async fn stale_covering(
    pool: &SqlitePool,
    channel_id: ChannelId,
    message_ids: &[MessageId],
) -> sqlx::Result<Option<GuildId>> {
    if message_ids.is_empty() {
        return Ok(None);
    }
    let ids = serde_json::to_string(
        &message_ids
            .iter()
            .map(|id| id.as_u64() as i64)
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".into());
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT s.guild_id FROM channel_summaries s
         WHERE s.channel_id = ?1 AND s.stale = 1 AND EXISTS (
             SELECT 1 FROM json_each(?2) m
             WHERE m.value BETWEEN s.first_message_id AND s.last_message_id)
         LIMIT 1",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(ids)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(guild_id,)| GuildId::from_u64(guild_id as u64)))
}

pub async fn delete(pool: &SqlitePool, id: Snowflake, channel_id: ChannelId) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM channel_summaries WHERE id = ? AND channel_id = ?")
        .bind(id.as_u64() as i64)
        .bind(channel_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected() == 1)
}

pub async fn list(
    pool: &SqlitePool,
    channel_id: ChannelId,
    viewer: UserId,
    moderator: bool,
    before: Option<MessageId>,
    after: Option<MessageId>,
    limit: u32,
) -> sqlx::Result<(Vec<ChannelSummary>, bool)> {
    let rows = sqlx::query_as::<_, SummaryRow>(&format!(
        "SELECT {SUMMARY_COLUMNS} FROM channel_summaries s
         WHERE s.channel_id = ?2 AND s.stale = 0
           AND s.last_message_id < ?3
           AND s.last_message_id > ?4
         ORDER BY s.last_message_id DESC, s.id DESC
         LIMIT ?5"
    ))
    .bind(viewer.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
    .bind(before.map_or(i64::MAX, |id| id.as_u64() as i64))
    .bind(after.map_or(0, |id| id.as_u64() as i64))
    .bind(i64::from(limit) + 1)
    .fetch_all(pool)
    .await?;
    let has_more = rows.len() > limit as usize;
    Ok((
        rows.into_iter()
            .take(limit as usize)
            .map(|row| map_summary(row, moderator))
            .collect(),
        has_more,
    ))
}

pub async fn get(
    pool: &SqlitePool,
    id: Snowflake,
    channel_id: ChannelId,
    viewer: UserId,
) -> sqlx::Result<Option<ChannelSummary>> {
    let row = sqlx::query_as::<_, SummaryRow>(&format!(
        "SELECT {SUMMARY_COLUMNS} FROM channel_summaries s
         WHERE s.id = ?2 AND s.channel_id = ?3 AND s.stale = 0"
    ))
    .bind(viewer.as_u64() as i64)
    .bind(id.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| map_summary(row, true)))
}

pub async fn report(
    pool: &SqlitePool,
    id: Snowflake,
    channel_id: ChannelId,
    user_id: UserId,
    now: i64,
) -> sqlx::Result<ReportOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let found = sqlx::query_as::<_, (i64,)>(
        "SELECT 1 FROM channel_summaries WHERE id = ? AND channel_id = ? AND stale = 0",
    )
    .bind(id.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    if found.is_none() {
        tx.rollback().await?;
        return Ok(ReportOutcome::Missing);
    }
    let inserted = sqlx::query(
        "INSERT OR IGNORE INTO channel_summary_reports (summary_id, user_id, created_at)
         VALUES (?, ?, ?)",
    )
    .bind(id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(now)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM channel_summary_reports WHERE summary_id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let count = u32::try_from(count).unwrap_or(u32::MAX);
    Ok(if inserted {
        ReportOutcome::Counted(count)
    } else {
        ReportOutcome::AlreadyReported(count)
    })
}

pub async fn summarized_channels(pool: &SqlitePool) -> sqlx::Result<Vec<(GuildId, ChannelId)>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT c.guild_id, c.id FROM channels c
         JOIN guilds g ON g.id = c.guild_id AND g.summaries_enabled = 1
         WHERE c.kind = 'text' AND c.summaries_disabled = 0 AND c.default_spoiler = 0
           AND NOT EXISTS (SELECT 1 FROM forum_channels f WHERE f.channel_id = c.id)
         UNION
         SELECT guild_id, channel_id FROM channel_summaries WHERE stale = 0
         ORDER BY 1, 2",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild, channel)| {
            (
                GuildId::from_u64(guild as u64),
                ChannelId::from_u64(channel as u64),
            )
        })
        .collect())
}

pub async fn sweep(
    pool: &SqlitePool,
    created_before: i64,
) -> sqlx::Result<Vec<(GuildId, ChannelId)>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "DELETE FROM channel_summaries WHERE created_at < ? RETURNING guild_id, channel_id",
    )
    .bind(created_before)
    .fetch_all(pool)
    .await?;
    let mut touched: Vec<(GuildId, ChannelId)> = rows
        .into_iter()
        .map(|(guild, channel)| {
            (
                GuildId::from_u64(guild as u64),
                ChannelId::from_u64(channel as u64),
            )
        })
        .collect();
    touched.sort();
    touched.dedup();
    Ok(touched)
}
