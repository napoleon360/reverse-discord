use super::{begin_immediate, id_list};
use rcord_proto::channel_tools::{ChannelFollow, FollowId};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use sqlx::SqlitePool;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredFollow {
    pub id: FollowId,
    pub source_channel_id: ChannelId,
    pub target_channel_id: ChannelId,
    pub target_guild_id: GuildId,
    pub created_by: Option<UserId>,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertOutcome {
    Created,
    Exists,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub per_source: usize,
    pub per_guild: usize,
}

type FollowRow = (i64, i64, i64, i64, Option<i64>, i64);

type ListedRow = (
    i64,
    i64,
    String,
    i64,
    String,
    i64,
    i64,
    String,
    Option<i64>,
    i64,
);

const FOLLOW_FIELDS: &str =
    "id, source_channel_id, target_channel_id, target_guild_id, created_by, created_at";

fn map_follow(row: FollowRow) -> StoredFollow {
    let (id, source, target, guild, created_by, created_at) = row;
    StoredFollow {
        id: FollowId::from_u64(id as u64),
        source_channel_id: ChannelId::from_u64(source as u64),
        target_channel_id: ChannelId::from_u64(target as u64),
        target_guild_id: GuildId::from_u64(guild as u64),
        created_by: created_by.map(|id| UserId::from_u64(id as u64)),
        created_at,
    }
}

fn map_listed(row: ListedRow) -> ChannelFollow {
    let (
        id,
        source_guild,
        source_guild_name,
        source_channel,
        source_channel_name,
        target_guild,
        target_channel,
        target_channel_name,
        created_by,
        created_at,
    ) = row;
    ChannelFollow {
        id: FollowId::from_u64(id as u64),
        source_guild_id: GuildId::from_u64(source_guild as u64),
        source_guild_name,
        source_channel_id: ChannelId::from_u64(source_channel as u64),
        source_channel_name,
        target_guild_id: GuildId::from_u64(target_guild as u64),
        target_channel_id: ChannelId::from_u64(target_channel as u64),
        target_channel_name,
        created_by: created_by.map(|id| UserId::from_u64(id as u64)),
        created_at,
    }
}

pub async fn insert(
    pool: &SqlitePool,
    follow: &StoredFollow,
    bounds: Bounds,
) -> sqlx::Result<InsertOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let exists: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM channel_follows WHERE source_channel_id = ? AND target_channel_id = ?",
    )
    .bind(follow.source_channel_id.as_u64() as i64)
    .bind(follow.target_channel_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    if exists.is_some() {
        tx.rollback().await?;
        return Ok(InsertOutcome::Exists);
    }
    let (per_source, per_guild) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT
             (SELECT COUNT(*) FROM channel_follows WHERE source_channel_id = ?),
             (SELECT COUNT(*) FROM channel_follows WHERE target_guild_id = ?)",
    )
    .bind(follow.source_channel_id.as_u64() as i64)
    .bind(follow.target_guild_id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    if usize::try_from(per_source).unwrap_or(usize::MAX) >= bounds.per_source
        || usize::try_from(per_guild).unwrap_or(usize::MAX) >= bounds.per_guild
    {
        tx.rollback().await?;
        return Ok(InsertOutcome::Full);
    }
    sqlx::query(
        "INSERT INTO channel_follows
             (id, source_channel_id, target_channel_id, target_guild_id, created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(follow.id.as_u64() as i64)
    .bind(follow.source_channel_id.as_u64() as i64)
    .bind(follow.target_channel_id.as_u64() as i64)
    .bind(follow.target_guild_id.as_u64() as i64)
    .bind(follow.created_by.map(|id| id.as_u64() as i64))
    .bind(follow.created_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(InsertOutcome::Created)
}

pub async fn get(pool: &SqlitePool, id: FollowId) -> sqlx::Result<Option<StoredFollow>> {
    let row = sqlx::query_as::<_, FollowRow>(&format!(
        "SELECT {FOLLOW_FIELDS} FROM channel_follows WHERE id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_follow))
}

pub async fn for_source(
    pool: &SqlitePool,
    source_channel_id: ChannelId,
) -> sqlx::Result<Vec<StoredFollow>> {
    let rows = sqlx::query_as::<_, FollowRow>(&format!(
        "SELECT {FOLLOW_FIELDS} FROM channel_follows WHERE source_channel_id = ?
         ORDER BY created_at, id"
    ))
    .bind(source_channel_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_follow).collect())
}

pub async fn listed_for_guild(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Vec<ChannelFollow>> {
    let rows = sqlx::query_as::<_, ListedRow>(
        "SELECT f.id, sc.guild_id, sg.name, f.source_channel_id, sc.name,
                f.target_guild_id, f.target_channel_id, tc.name, f.created_by, f.created_at
         FROM channel_follows f
         JOIN channels sc ON sc.id = f.source_channel_id
         JOIN guilds sg ON sg.id = sc.guild_id
         JOIN channels tc ON tc.id = f.target_channel_id
         WHERE f.target_guild_id = ?
         ORDER BY f.created_at, f.id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_listed).collect())
}

pub async fn followed_targets(
    pool: &SqlitePool,
    source_channel_id: ChannelId,
) -> sqlx::Result<HashSet<ChannelId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT target_channel_id FROM channel_follows WHERE source_channel_id = ?",
    )
    .bind(source_channel_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| ChannelId::from_u64(id as u64))
        .collect())
}

pub async fn delete(pool: &SqlitePool, id: FollowId) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM channel_follows WHERE id = ?")
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected() == 1)
}

pub async fn delete_for_source(
    pool: &SqlitePool,
    source_channel_id: ChannelId,
) -> sqlx::Result<u64> {
    let removed = sqlx::query("DELETE FROM channel_follows WHERE source_channel_id = ?")
        .bind(source_channel_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected())
}

pub async fn claim_publication(
    pool: &SqlitePool,
    message_id: MessageId,
    published_by: UserId,
    now: i64,
) -> sqlx::Result<bool> {
    let claimed = sqlx::query(
        "INSERT OR IGNORE INTO announcement_publications (message_id, published_by, published_at)
         VALUES (?, ?, ?)",
    )
    .bind(message_id.as_u64() as i64)
    .bind(published_by.as_u64() as i64)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(claimed.rows_affected() == 1)
}

pub async fn record_delivered(
    pool: &SqlitePool,
    message_id: MessageId,
    delivered: u32,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE announcement_publications SET delivered = ? WHERE message_id = ?")
        .bind(i64::from(delivered))
        .bind(message_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn published_among(
    pool: &SqlitePool,
    ids: &[MessageId],
) -> sqlx::Result<HashSet<MessageId>> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT message_id FROM announcement_publications
         WHERE message_id IN (SELECT value FROM json_each(?))",
    )
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| MessageId::from_u64(id as u64))
        .collect())
}
