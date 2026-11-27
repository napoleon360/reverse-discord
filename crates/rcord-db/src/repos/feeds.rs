use super::begin_immediate;
use rcord_proto::feed::{disabled_after, ChannelFeed, FeedId, FeedKind, FEEDS_PER_GUILD_MAX};
use rcord_proto::ids::{ChannelId, GuildId, Snowflake};
use sqlx::SqlitePool;

type FeedRow = (
    i64,
    i64,
    i64,
    String,
    String,
    String,
    String,
    Option<i64>,
    Option<String>,
    i64,
    Option<i64>,
    i64,
);

const FEED_COLUMNS: &str = "id, guild_id, channel_id, kind, source_url, normalized_url, title,
     last_checked_at, last_error, error_count, created_by, created_at";

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

fn map_feed(row: FeedRow) -> Option<ChannelFeed> {
    let (
        id,
        guild_id,
        channel_id,
        kind,
        source_url,
        normalized_url,
        title,
        last_checked_at,
        last_error,
        error_count,
        created_by,
        created_at,
    ) = row;
    let error_count = u32::try_from(error_count).unwrap_or(u32::MAX);
    Some(ChannelFeed {
        id: snowflake(id),
        guild_id: snowflake(guild_id),
        channel_id: snowflake(channel_id),
        kind: FeedKind::parse(&kind)?,
        source_url,
        normalized_url,
        title,
        last_checked_at,
        last_error,
        error_count,
        disabled: disabled_after(error_count),
        created_by: created_by.map(snowflake),
        created_at,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PollState {
    pub feed: ChannelFeed,
    pub last_item_id: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertOutcome {
    Inserted,
    LimitReached,
    Duplicate,
}

pub struct NewFeed<'a> {
    pub feed: &'a ChannelFeed,
    pub last_item_id: Option<&'a str>,
    pub etag: Option<&'a str>,
    pub last_modified: Option<&'a str>,
}

pub async fn insert(pool: &SqlitePool, draft: &NewFeed<'_>) -> sqlx::Result<InsertOutcome> {
    let feed = draft.feed;
    let mut tx = begin_immediate(pool).await?;
    let held: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM channel_feeds WHERE guild_id = ?")
        .bind(feed.guild_id.as_u64() as i64)
        .fetch_one(&mut *tx)
        .await?;
    if usize::try_from(held).unwrap_or(usize::MAX) >= FEEDS_PER_GUILD_MAX {
        tx.rollback().await?;
        return Ok(InsertOutcome::LimitReached);
    }
    let clash: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM channel_feeds WHERE channel_id = ? AND normalized_url = ?",
    )
    .bind(feed.channel_id.as_u64() as i64)
    .bind(&feed.normalized_url)
    .fetch_optional(&mut *tx)
    .await?;
    if clash.is_some() {
        tx.rollback().await?;
        return Ok(InsertOutcome::Duplicate);
    }
    sqlx::query(
        "INSERT INTO channel_feeds
             (id, guild_id, channel_id, kind, source_url, normalized_url, title, last_item_id,
              last_etag, last_modified, last_checked_at, error_count, created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?)",
    )
    .bind(feed.id.as_u64() as i64)
    .bind(feed.guild_id.as_u64() as i64)
    .bind(feed.channel_id.as_u64() as i64)
    .bind(feed.kind.as_str())
    .bind(&feed.source_url)
    .bind(&feed.normalized_url)
    .bind(&feed.title)
    .bind(draft.last_item_id)
    .bind(draft.etag)
    .bind(draft.last_modified)
    .bind(feed.last_checked_at)
    .bind(feed.created_by.map(|id| id.as_u64() as i64))
    .bind(feed.created_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(InsertOutcome::Inserted)
}

pub async fn list(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<ChannelFeed>> {
    let rows = sqlx::query_as::<_, FeedRow>(&format!(
        "SELECT {FEED_COLUMNS} FROM channel_feeds WHERE guild_id = ? ORDER BY created_at, id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_feed).collect())
}

pub async fn get(pool: &SqlitePool, id: FeedId) -> sqlx::Result<Option<ChannelFeed>> {
    let row = sqlx::query_as::<_, FeedRow>(&format!(
        "SELECT {FEED_COLUMNS} FROM channel_feeds WHERE id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_feed))
}

pub async fn poll_state(pool: &SqlitePool, id: FeedId) -> sqlx::Result<Option<PollState>> {
    let Some(feed) = get(pool, id).await? else {
        return Ok(None);
    };
    let row = sqlx::query_as::<_, (Option<String>, Option<String>, Option<String>)>(
        "SELECT last_item_id, last_etag, last_modified FROM channel_feeds WHERE id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(last_item_id, etag, last_modified)| PollState {
        feed,
        last_item_id,
        etag,
        last_modified,
    }))
}

pub async fn due(pool: &SqlitePool, checked_before: i64, limit: u32) -> sqlx::Result<Vec<FeedId>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM channel_feeds
         WHERE error_count < ? AND (last_checked_at IS NULL OR last_checked_at <= ?)
         ORDER BY last_checked_at IS NOT NULL, last_checked_at, id
         LIMIT ?",
    )
    .bind(i64::from(rcord_proto::feed::FEED_FAILURES_MAX))
    .bind(checked_before)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(snowflake).collect())
}

pub struct Success<'a> {
    pub title: Option<&'a str>,
    pub last_item_id: Option<&'a str>,
    pub etag: Option<&'a str>,
    pub last_modified: Option<&'a str>,
    pub now: i64,
}

pub async fn record_success(
    pool: &SqlitePool,
    id: FeedId,
    outcome: &Success<'_>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE channel_feeds SET
             title = COALESCE(?, title),
             last_item_id = COALESCE(?, last_item_id),
             last_etag = COALESCE(?, last_etag),
             last_modified = COALESCE(?, last_modified),
             last_checked_at = ?,
             last_error = NULL,
             error_count = 0
         WHERE id = ?",
    )
    .bind(outcome.title)
    .bind(outcome.last_item_id)
    .bind(outcome.etag)
    .bind(outcome.last_modified)
    .bind(outcome.now)
    .bind(id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn record_failure(
    pool: &SqlitePool,
    id: FeedId,
    reason: &str,
    now: i64,
) -> sqlx::Result<u32> {
    let reason: String = reason.chars().take(200).collect();
    let count: Option<i64> = sqlx::query_scalar(
        "UPDATE channel_feeds SET
             error_count = error_count + 1,
             last_error = ?,
             last_checked_at = ?
         WHERE id = ?
         RETURNING error_count",
    )
    .bind(reason)
    .bind(now)
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(count.map_or(0, |count| u32::try_from(count).unwrap_or(u32::MAX)))
}

pub async fn update(
    pool: &SqlitePool,
    id: FeedId,
    channel_id: Option<ChannelId>,
    enable: bool,
) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE channel_feeds SET
             channel_id = COALESCE(?, channel_id),
             error_count = CASE WHEN ? THEN 0 ELSE error_count END,
             last_error = CASE WHEN ? THEN NULL ELSE last_error END,
             last_checked_at = CASE WHEN ? THEN NULL ELSE last_checked_at END
         WHERE id = ?",
    )
    .bind(channel_id.map(|id| id.as_u64() as i64))
    .bind(enable)
    .bind(enable)
    .bind(enable)
    .bind(id.as_u64() as i64)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(changed > 0)
}

pub async fn advance(pool: &SqlitePool, id: FeedId, last_item_id: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE channel_feeds SET last_item_id = ? WHERE id = ?")
        .bind(last_item_id)
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn disable(pool: &SqlitePool, id: FeedId, reason: &str) -> sqlx::Result<bool> {
    let changed =
        sqlx::query("UPDATE channel_feeds SET error_count = ?, last_error = ? WHERE id = ?")
            .bind(i64::from(rcord_proto::feed::FEED_FAILURES_MAX))
            .bind(reason.chars().take(200).collect::<String>())
            .bind(id.as_u64() as i64)
            .execute(pool)
            .await?
            .rows_affected();
    Ok(changed > 0)
}

pub async fn delete(pool: &SqlitePool, guild_id: GuildId, id: FeedId) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM channel_feeds WHERE id = ? AND guild_id = ?")
        .bind(id.as_u64() as i64)
        .bind(guild_id.as_u64() as i64)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(removed > 0)
}
