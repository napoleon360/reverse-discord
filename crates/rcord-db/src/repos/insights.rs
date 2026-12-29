use super::begin_immediate;
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::insights::{
    day_label, day_of, ExportedInviteWait, InsightsSettings, UpdateInsightsRequest,
    INSIGHTS_KEEP_DEFAULT_DAYS, INSIGHTS_KEPT_FIRST, INSIGHTS_KEPT_WEEK,
};
use sqlx::{Sqlite, SqliteConnection, SqlitePool, Transaction};
use std::collections::BTreeMap;

const PEOPLE: &str = "SELECT COUNT(*) FROM guild_members m
     JOIN users u ON u.id = m.user_id AND u.is_bot = 0 AND u.is_system = 0
     WHERE m.guild_id = i.guild_id";
const COUNTERS: [&str; 5] = [
    "guild_daily_stats",
    "guild_channel_daily_stats",
    "guild_hourly_activity",
    "guild_invite_stats",
    "guild_invite_waits",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomCount {
    pub messages: i64,
    pub voice_secs: i64,
}

impl RoomCount {
    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DayCount {
    pub started_at: i64,
    pub rooms: BTreeMap<ChannelId, RoomCount>,
    pub hours: BTreeMap<i64, i64>,
    pub active_authors: i64,
    pub voice_users: i64,
}

impl DayCount {
    pub fn is_empty(&self) -> bool {
        self.rooms.values().all(|room| room.is_empty())
    }
}

pub type Batch = BTreeMap<(GuildId, i64), DayCount>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct DayRow {
    pub day: i64,
    pub members: i64,
    pub arrivals: i64,
    pub departures: i64,
    pub messages: i64,
    pub active_authors: i64,
    pub voice_secs: i64,
    pub voice_users: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomRow {
    pub channel_id: ChannelId,
    pub count: RoomCount,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cohort {
    pub arrivals: i64,
    pub kept: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InviteRow {
    pub vanity: bool,
    pub code: String,
    pub arrivals: i64,
    pub week: Cohort,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub members: i64,
    pub days: Vec<DayRow>,
    pub first_day: Cohort,
    pub week: Cohort,
    pub rooms: Vec<RoomRow>,
    pub invites: Vec<InviteRow>,
    pub hours: Vec<(i64, i64, i64)>,
}

fn key(id: Snowflake) -> i64 {
    id.as_u64() as i64
}

fn unset(guild_id: GuildId) -> InsightsSettings {
    InsightsSettings {
        guild_id,
        enabled: false,
        keep_days: INSIGHTS_KEEP_DEFAULT_DAYS,
        started_at: None,
        updated_at: 0,
    }
}

async fn settings_in(
    connection: &mut SqliteConnection,
    guild_id: GuildId,
) -> sqlx::Result<InsightsSettings> {
    let row = sqlx::query_as::<_, (bool, i64, Option<i64>, i64)>(
        "SELECT enabled, keep_days, started_at, updated_at FROM guild_insights WHERE guild_id = ?",
    )
    .bind(key(guild_id))
    .fetch_optional(connection)
    .await?;
    Ok(row.map_or_else(
        || unset(guild_id),
        |(enabled, keep_days, started_at, updated_at)| InsightsSettings {
            guild_id,
            enabled,
            keep_days,
            started_at,
            updated_at,
        },
    ))
}

pub async fn settings(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<InsightsSettings> {
    let mut connection = pool.acquire().await?;
    settings_in(&mut connection, guild_id).await
}

pub async fn every_setting(pool: &SqlitePool) -> sqlx::Result<Vec<InsightsSettings>> {
    let rows = sqlx::query_as::<_, (i64, bool, i64, Option<i64>, i64)>(
        "SELECT guild_id, enabled, keep_days, started_at, updated_at FROM guild_insights
         ORDER BY guild_id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, enabled, keep_days, started_at, updated_at)| InsightsSettings {
                guild_id: GuildId::from_u64(id as u64),
                enabled,
                keep_days,
                started_at,
                updated_at,
            },
        )
        .collect())
}

async fn open_day(tx: &mut Transaction<'static, Sqlite>, day: i64) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "INSERT INTO guild_daily_stats (guild_id, day, members)
         SELECT i.guild_id, ?1, ({PEOPLE}) FROM guild_insights i
         WHERE i.enabled = 1 AND NOT EXISTS (
             SELECT 1 FROM guild_daily_stats s WHERE s.guild_id = i.guild_id AND s.day = ?1
         )"
    ))
    .bind(day)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn purge(
    tx: &mut Transaction<'static, Sqlite>,
    guild: i64,
    before: i64,
) -> sqlx::Result<u64> {
    let mut removed = 0;
    for table in COUNTERS {
        removed += sqlx::query(&format!(
            "DELETE FROM {table} WHERE guild_id = ? AND day <= ?"
        ))
        .bind(guild)
        .bind(before)
        .execute(&mut **tx)
        .await?
        .rows_affected();
    }
    Ok(removed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
    pub before: InsightsSettings,
    pub after: InsightsSettings,
}

pub async fn save(
    pool: &SqlitePool,
    guild_id: GuildId,
    wanted: &UpdateInsightsRequest,
    now: i64,
) -> sqlx::Result<Option<Saved>> {
    let mut tx = begin_immediate(pool).await?;
    let before = settings_in(&mut tx, guild_id).await?;
    if before.updated_at != wanted.updated_at {
        tx.rollback().await?;
        return Ok(None);
    }
    let updated_at = now.max(before.updated_at.saturating_add(1));
    let after = InsightsSettings {
        guild_id,
        enabled: wanted.enabled,
        keep_days: wanted.keep_days,
        started_at: wanted
            .enabled
            .then(|| before.started_at.unwrap_or(updated_at)),
        updated_at,
    };
    sqlx::query(
        "INSERT INTO guild_insights (guild_id, enabled, keep_days, started_at, updated_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (guild_id) DO UPDATE SET
             enabled = excluded.enabled, keep_days = excluded.keep_days,
             started_at = excluded.started_at, updated_at = excluded.updated_at",
    )
    .bind(key(guild_id))
    .bind(after.enabled)
    .bind(after.keep_days)
    .bind(after.started_at)
    .bind(after.updated_at)
    .execute(&mut *tx)
    .await?;
    if after.enabled {
        open_day(&mut tx, day_of(now)).await?;
        purge(&mut tx, key(guild_id), day_of(now) - after.keep_days).await?;
    } else {
        purge(&mut tx, key(guild_id), i64::MAX).await?;
        sqlx::query("UPDATE guild_applications SET invite_code = NULL WHERE guild_id = ? AND invite_code IS NOT NULL")
            .bind(key(guild_id))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Some(Saved { before, after }))
}

pub async fn record(pool: &SqlitePool, batch: &Batch) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    for ((guild_id, day), count) in batch {
        let messages: i64 = count.rooms.values().map(|room| room.messages).sum();
        let voice_secs: i64 = count.rooms.values().map(|room| room.voice_secs).sum();
        let written = sqlx::query(&format!(
            "INSERT INTO guild_daily_stats (guild_id, day, members, messages, active_authors, voice_secs, voice_users)
             SELECT i.guild_id, ?2,
                 COALESCE((SELECT s.members FROM guild_daily_stats s WHERE s.guild_id = i.guild_id AND s.day = ?2), ({PEOPLE})),
                 ?3, ?4, ?5, ?6
             FROM guild_insights i WHERE i.guild_id = ?1 AND i.enabled = 1 AND i.started_at = ?7
             ON CONFLICT (guild_id, day) DO UPDATE SET
                 messages = messages + excluded.messages,
                 active_authors = MAX(active_authors, excluded.active_authors),
                 voice_secs = voice_secs + excluded.voice_secs,
                 voice_users = MAX(voice_users, excluded.voice_users)"
        ))
        .bind(key(*guild_id))
        .bind(day)
        .bind(messages)
        .bind(count.active_authors)
        .bind(voice_secs)
        .bind(count.voice_users)
        .bind(count.started_at)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if written == 0 {
            continue;
        }
        for (channel_id, room) in count.rooms.iter().filter(|(_, room)| !room.is_empty()) {
            sqlx::query(
                "INSERT INTO guild_channel_daily_stats (guild_id, day, channel_id, messages, voice_secs)
                 SELECT c.guild_id, ?2, c.id, ?4, ?5 FROM channels c WHERE c.id = ?3 AND c.guild_id = ?1
                 ON CONFLICT (guild_id, day, channel_id) DO UPDATE SET
                     messages = messages + excluded.messages,
                     voice_secs = voice_secs + excluded.voice_secs",
            )
            .bind(key(*guild_id))
            .bind(day)
            .bind(key(*channel_id))
            .bind(room.messages)
            .bind(room.voice_secs)
            .execute(&mut *tx)
            .await?;
        }
        for (hour, messages) in &count.hours {
            sqlx::query(
                "INSERT INTO guild_hourly_activity (guild_id, day, hour, messages) VALUES (?, ?, ?, ?)
                 ON CONFLICT (guild_id, day, hour) DO UPDATE SET messages = messages + excluded.messages",
            )
            .bind(key(*guild_id))
            .bind(day)
            .bind(hour)
            .bind(messages)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await
}

pub async fn settle(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let today = day_of(now);
    let mut tx = begin_immediate(pool).await?;
    open_day(&mut tx, today).await?;
    tx.commit().await?;
    let guilds = sqlx::query_as::<_, (i64, i64)>("SELECT guild_id, keep_days FROM guild_insights")
        .fetch_all(pool)
        .await?;
    let mut removed = 0;
    let mut failed = None;
    for (guild, keep_days) in guilds {
        match settle_guild(pool, guild, today, keep_days).await {
            Ok(gone) => removed += gone,
            Err(error) => failed = Some(error),
        }
    }
    failed.map_or(Ok(removed), Err)
}

async fn settle_guild(
    pool: &SqlitePool,
    guild: i64,
    today: i64,
    keep_days: i64,
) -> sqlx::Result<u64> {
    let mut tx = begin_immediate(pool).await?;
    for (column, after) in [
        ("kept_d1", INSIGHTS_KEPT_FIRST),
        ("kept_d7", INSIGHTS_KEPT_WEEK),
    ] {
        sqlx::query(&format!(
            "UPDATE guild_daily_stats SET {column} = MIN(arrivals, (
                 SELECT COUNT(*) FROM guild_members m
                 JOIN users u ON u.id = m.user_id AND u.is_bot = 0 AND u.is_system = 0
                 JOIN guild_insights i ON i.guild_id = m.guild_id
                 WHERE m.guild_id = guild_daily_stats.guild_id
                     AND CAST(strftime('%s', m.joined_at) AS INTEGER) / 86400 = guild_daily_stats.day
                     AND CAST(strftime('%s', m.joined_at) AS INTEGER) >= i.started_at
             ))
             WHERE guild_id = ? AND {column} IS NULL AND day < ?"
        ))
        .bind(guild)
        .bind(today - after)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "UPDATE guild_invite_stats SET kept_d7 = MIN(arrivals, (
             SELECT COUNT(*) FROM guild_invite_waits w
             WHERE w.guild_id = guild_invite_stats.guild_id AND w.day = guild_invite_stats.day
                 AND w.vanity = guild_invite_stats.vanity AND w.code = guild_invite_stats.code
         ))
         WHERE guild_id = ? AND kept_d7 IS NULL AND day < ?",
    )
    .bind(guild)
    .bind(today - INSIGHTS_KEPT_WEEK)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM guild_invite_waits WHERE guild_id = ? AND day < ?")
        .bind(guild)
        .bind(today - INSIGHTS_KEPT_WEEK)
        .execute(&mut *tx)
        .await?;
    let removed = purge(&mut tx, guild, today - keep_days).await?;
    tx.commit().await?;
    Ok(removed)
}

pub(crate) async fn arrived_by(
    connection: &mut SqliteConnection,
    guild_id: GuildId,
    user_id: UserId,
    code: &str,
    vanity: bool,
) -> sqlx::Result<()> {
    let day = sqlx::query_scalar::<_, i64>(
        "INSERT INTO guild_invite_waits (guild_id, user_id, day, vanity, code)
         SELECT m.guild_id, m.user_id, CAST(strftime('%s', m.joined_at) AS INTEGER) / 86400, ?3, ?4
         FROM guild_members m
         JOIN guild_insights i ON i.guild_id = m.guild_id AND i.enabled = 1
         JOIN users u ON u.id = m.user_id AND u.is_bot = 0 AND u.is_system = 0
         WHERE m.guild_id = ?1 AND m.user_id = ?2
         ON CONFLICT (guild_id, user_id) DO NOTHING
         RETURNING day",
    )
    .bind(key(guild_id))
    .bind(key(user_id))
    .bind(vanity)
    .bind(code)
    .fetch_optional(&mut *connection)
    .await?;
    let Some(day) = day else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO guild_invite_stats (guild_id, day, vanity, code, arrivals) VALUES (?, ?, ?, ?, 1)
         ON CONFLICT (guild_id, day, vanity, code) DO UPDATE SET arrivals = arrivals + 1",
    )
    .bind(key(guild_id))
    .bind(day)
    .bind(vanity)
    .bind(code)
    .execute(connection)
    .await?;
    Ok(())
}

pub(crate) async fn stored_door(
    connection: &mut SqliteConnection,
    guild_id: GuildId,
    raw: &str,
) -> sqlx::Result<Option<(String, bool)>> {
    sqlx::query_as::<_, (String, bool)>(
        "SELECT code, 0 FROM invites WHERE code = ?1 AND guild_id = ?2
         UNION ALL
         SELECT slug, 1 FROM guild_vanities WHERE slug = lower(?1) AND guild_id = ?2 AND active = 1
         LIMIT 1",
    )
    .bind(raw)
    .bind(key(guild_id))
    .fetch_optional(connection)
    .await
}

pub(crate) async fn arrived_through(
    connection: &mut SqliteConnection,
    guild_id: GuildId,
    user_id: UserId,
    raw: &str,
) -> sqlx::Result<()> {
    match stored_door(connection, guild_id, raw).await? {
        Some((code, vanity)) => arrived_by(connection, guild_id, user_id, &code, vanity).await,
        None => Ok(()),
    }
}

pub(crate) fn cohort_query(column: &str) -> String {
    format!(
        "SELECT COALESCE(SUM(arrivals), 0), COALESCE(SUM({column}), 0) FROM guild_daily_stats
         WHERE guild_id = ? AND day BETWEEN ? AND ? AND {column} IS NOT NULL"
    )
}

pub(crate) fn members_query() -> String {
    format!("SELECT ({PEOPLE}) FROM (SELECT ? AS guild_id) i")
}

async fn cohort(
    connection: &mut SqliteConnection,
    guild_id: GuildId,
    column: &str,
    from: i64,
    to: i64,
) -> sqlx::Result<Cohort> {
    let (arrivals, kept) = sqlx::query_as::<_, (i64, i64)>(&cohort_query(column))
        .bind(key(guild_id))
        .bind(from)
        .bind(to)
        .fetch_one(connection)
        .await?;
    Ok(Cohort { arrivals, kept })
}

pub(crate) const ROOMS_QUERY: &str =
    "SELECT channel_id, SUM(messages), SUM(voice_secs) FROM guild_channel_daily_stats
     WHERE guild_id = ? AND day BETWEEN ? AND ? GROUP BY channel_id";
pub(crate) const DAYS_QUERY: &str =
    "SELECT day, members, arrivals, departures, messages, active_authors, voice_secs, voice_users
     FROM guild_daily_stats WHERE guild_id = ? AND day BETWEEN ? AND ? ORDER BY day";
pub(crate) const HOURS_QUERY: &str = "SELECT day, hour, messages FROM guild_hourly_activity
     WHERE guild_id = ? AND day BETWEEN ? AND ? ORDER BY day, hour";
pub(crate) const INVITES_QUERY: &str = "SELECT vanity, code,
         SUM(CASE WHEN day >= ?2 THEN arrivals ELSE 0 END),
         SUM(CASE WHEN kept_d7 IS NOT NULL AND day BETWEEN ?4 AND ?5 THEN arrivals ELSE 0 END),
         SUM(CASE WHEN day BETWEEN ?4 AND ?5 THEN COALESCE(kept_d7, 0) ELSE 0 END)
     FROM guild_invite_stats
     WHERE guild_id = ?1 AND day BETWEEN ?4 AND ?3
     GROUP BY vanity, code
     HAVING SUM(CASE WHEN day >= ?2 THEN arrivals ELSE 0 END) > 0";

pub async fn report(
    pool: &SqlitePool,
    guild_id: GuildId,
    from: i64,
    to: i64,
) -> sqlx::Result<Report> {
    let mut tx = pool.begin().await?;
    let members = sqlx::query_scalar::<_, i64>(&members_query())
        .bind(key(guild_id))
        .fetch_one(&mut *tx)
        .await?;
    let days = sqlx::query_as::<_, DayRow>(DAYS_QUERY)
        .bind(key(guild_id))
        .bind(from)
        .bind(to)
        .fetch_all(&mut *tx)
        .await?;
    let measured = |after: i64| (from - after - 1, to - after - 1);
    let (first_from, first_to) = measured(INSIGHTS_KEPT_FIRST);
    let first_day = cohort(&mut tx, guild_id, "kept_d1", first_from, first_to).await?;
    let (week_from, week_to) = measured(INSIGHTS_KEPT_WEEK);
    let week = cohort(&mut tx, guild_id, "kept_d7", week_from, week_to).await?;
    let rooms = sqlx::query_as::<_, (i64, i64, i64)>(ROOMS_QUERY)
        .bind(key(guild_id))
        .bind(from)
        .bind(to)
        .fetch_all(&mut *tx)
        .await?;
    let hours = sqlx::query_as::<_, (i64, i64, i64)>(HOURS_QUERY)
        .bind(key(guild_id))
        .bind(from)
        .bind(to)
        .fetch_all(&mut *tx)
        .await?;
    let invites = sqlx::query_as::<_, (bool, String, i64, i64, i64)>(INVITES_QUERY)
        .bind(key(guild_id))
        .bind(from)
        .bind(to)
        .bind(week_from)
        .bind(week_to)
        .fetch_all(&mut *tx)
        .await?;
    tx.rollback().await?;
    Ok(Report {
        members,
        days,
        first_day,
        week,
        rooms: rooms
            .into_iter()
            .map(|(id, messages, voice_secs)| RoomRow {
                channel_id: ChannelId::from_u64(id as u64),
                count: RoomCount {
                    messages,
                    voice_secs,
                },
            })
            .collect(),
        invites: invites
            .into_iter()
            .map(|(vanity, code, arrivals, measured, kept)| InviteRow {
                vanity,
                code,
                arrivals,
                week: Cohort {
                    arrivals: measured,
                    kept,
                },
            })
            .collect(),
        hours,
    })
}

pub async fn exported(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ExportedInviteWait>> {
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT guild_id, code, day FROM guild_invite_waits WHERE user_id = ?1
         UNION ALL
         SELECT guild_id, invite_code, created_at / 86400 FROM guild_applications
         WHERE user_id = ?1 AND invite_code IS NOT NULL
         ORDER BY 1",
    )
    .bind(key(user_id))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild_id, code, day)| ExportedInviteWait {
            guild_id: GuildId::from_u64(guild_id as u64),
            code,
            day: day_label(day),
        })
        .collect())
}
