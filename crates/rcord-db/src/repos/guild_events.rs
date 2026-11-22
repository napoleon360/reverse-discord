use super::begin_immediate;
use rcord_proto::event::{
    GuildEvent, GuildEventStatus, GUILD_EVENTS_MAX, GUILD_EVENT_KEPT_SECS,
    GUILD_EVENT_OPEN_ENDED_SECS,
};
use rcord_proto::ids::{ChannelId, GuildEventId, GuildId, UserId};
use sqlx::SqlitePool;

type EventRow = (
    i64,
    i64,
    Option<i64>,
    i64,
    String,
    String,
    i64,
    Option<i64>,
    String,
    i64,
    i64,
);

const EVENT_FIELDS: &str =
    "e.id, e.guild_id, e.channel_id, e.creator_id, e.name, e.description, e.starts_at, e.ends_at,
            e.status,
            (SELECT COUNT(*) FROM guild_event_rsvps r WHERE r.event_id = e.id),
            EXISTS (SELECT 1 FROM guild_event_rsvps r WHERE r.event_id = e.id AND r.user_id = ?)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interest {
    pub changed: bool,
    pub count: u32,
}

fn map_event(row: EventRow, now: i64) -> GuildEvent {
    let (
        id,
        guild_id,
        channel_id,
        creator_id,
        name,
        description,
        starts_at,
        ends_at,
        status,
        interested_count,
        interested,
    ) = row;
    GuildEvent {
        id: GuildEventId::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        channel_id: channel_id.map(|id| ChannelId::from_u64(id as u64)),
        creator_id: UserId::from_u64(creator_id as u64),
        name,
        description,
        starts_at,
        ends_at,
        status: GuildEventStatus::parse(&status)
            .unwrap_or_default()
            .at(starts_at, ends_at, now),
        interested_count: u32::try_from(interested_count.max(0)).unwrap_or(u32::MAX),
        interested: interested != 0,
    }
}

pub async fn insert(pool: &SqlitePool, event: &GuildEvent, now: i64) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let (open,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM guild_events
         WHERE guild_id = ? AND status IN ('scheduled', 'active')
           AND COALESCE(ends_at, starts_at + ?) > ?",
    )
    .bind(event.guild_id.as_u64() as i64)
    .bind(GUILD_EVENT_OPEN_ENDED_SECS)
    .bind(now)
    .fetch_one(&mut *tx)
    .await?;
    if open >= GUILD_EVENTS_MAX {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO guild_events
             (id, guild_id, channel_id, creator_id, name, description, starts_at, ends_at, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'scheduled', ?)",
    )
    .bind(event.id.as_u64() as i64)
    .bind(event.guild_id.as_u64() as i64)
    .bind(event.channel_id.map(|id| id.as_u64() as i64))
    .bind(event.creator_id.as_u64() as i64)
    .bind(&event.name)
    .bind(&event.description)
    .bind(event.starts_at)
    .bind(event.ends_at)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn get(
    pool: &SqlitePool,
    guild_id: GuildId,
    event_id: GuildEventId,
    viewer: UserId,
    now: i64,
) -> sqlx::Result<Option<GuildEvent>> {
    let row = sqlx::query_as::<_, EventRow>(&format!(
        "SELECT {EVENT_FIELDS} FROM guild_events e WHERE e.id = ? AND e.guild_id = ?"
    ))
    .bind(viewer.as_u64() as i64)
    .bind(event_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| map_event(row, now)))
}

pub async fn list(
    pool: &SqlitePool,
    guild_id: GuildId,
    viewer: UserId,
    now: i64,
) -> sqlx::Result<Vec<GuildEvent>> {
    let rows = sqlx::query_as::<_, EventRow>(&format!(
        "SELECT {EVENT_FIELDS} FROM guild_events e
         WHERE e.guild_id = ? AND e.status IN ('scheduled', 'active')
           AND COALESCE(e.ends_at, e.starts_at + ?) > ?
         ORDER BY e.starts_at, e.id
         LIMIT ?"
    ))
    .bind(viewer.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .bind(GUILD_EVENT_OPEN_ENDED_SECS)
    .bind(now)
    .bind(GUILD_EVENTS_MAX)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|row| map_event(row, now)).collect())
}

pub async fn update(pool: &SqlitePool, event: &GuildEvent) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE guild_events
         SET channel_id = ?, name = ?, description = ?, starts_at = ?, ends_at = ?, status = ?
         WHERE id = ? AND guild_id = ?",
    )
    .bind(event.channel_id.map(|id| id.as_u64() as i64))
    .bind(&event.name)
    .bind(&event.description)
    .bind(event.starts_at)
    .bind(event.ends_at)
    .bind(event.status.as_str())
    .bind(event.id.as_u64() as i64)
    .bind(event.guild_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn delete(
    pool: &SqlitePool,
    guild_id: GuildId,
    event_id: GuildEventId,
) -> sqlx::Result<bool> {
    let deleted = sqlx::query("DELETE FROM guild_events WHERE id = ? AND guild_id = ?")
        .bind(event_id.as_u64() as i64)
        .bind(guild_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(deleted.rows_affected() == 1)
}

pub async fn set_interested(
    pool: &SqlitePool,
    event_id: GuildEventId,
    user_id: UserId,
    interested: bool,
    now: i64,
) -> sqlx::Result<Interest> {
    let event = event_id.as_u64() as i64;
    let user = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let outcome = if interested {
        sqlx::query(
            "INSERT OR IGNORE INTO guild_event_rsvps (event_id, user_id, created_at) VALUES (?, ?, ?)",
        )
        .bind(event)
        .bind(user)
        .bind(now)
        .execute(&mut *tx)
        .await?
    } else {
        sqlx::query("DELETE FROM guild_event_rsvps WHERE event_id = ? AND user_id = ?")
            .bind(event)
            .bind(user)
            .execute(&mut *tx)
            .await?
    };
    let (count,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM guild_event_rsvps WHERE event_id = ?")
            .bind(event)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(Interest {
        changed: outcome.rows_affected() == 1,
        count: u32::try_from(count.max(0)).unwrap_or(u32::MAX),
    })
}

pub async fn purge(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let purged = sqlx::query("DELETE FROM guild_events WHERE COALESCE(ends_at, starts_at + ?) < ?")
        .bind(GUILD_EVENT_OPEN_ENDED_SECS)
        .bind(now.saturating_sub(GUILD_EVENT_KEPT_SECS))
        .execute(pool)
        .await?;
    Ok(purged.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_map_to_events_whose_status_follows_the_clock() {
        let row = || -> EventRow {
            (
                70,
                1,
                Some(30),
                7,
                "Soirée".into(),
                String::new(),
                100,
                Some(200),
                "scheduled".into(),
                2,
                1,
            )
        };
        let upcoming = map_event(row(), 50);
        assert_eq!(upcoming.status, GuildEventStatus::Scheduled);
        assert_eq!(upcoming.channel_id, Some(ChannelId::from_u64(30)));
        assert_eq!(upcoming.interested_count, 2);
        assert!(upcoming.interested);
        assert_eq!(map_event(row(), 150).status, GuildEventStatus::Active);
        assert_eq!(map_event(row(), 250).status, GuildEventStatus::Completed);
        let mut unknown = row();
        unknown.8 = "postponed".into();
        unknown.9 = -3;
        unknown.10 = 0;
        let mapped = map_event(unknown, 50);
        assert_eq!(mapped.status, GuildEventStatus::Scheduled);
        assert_eq!(mapped.interested_count, 0);
        assert!(!mapped.interested);
    }
}
