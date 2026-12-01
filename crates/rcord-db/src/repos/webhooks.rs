use super::applications::insert_bot_user;
use super::begin_immediate;
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId, WebhookId};
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebhookRecord {
    pub id: WebhookId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub name: String,
    pub avatar_hash: Option<String>,
    pub token_hash: String,
    pub created_by: Option<UserId>,
    pub created_at: i64,
}

#[derive(Clone, Debug)]
pub struct NewWebhook<'a> {
    pub id: WebhookId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub name: &'a str,
    pub username: &'a str,
    pub avatar_hash: Option<&'a str>,
    pub token_hash: &'a str,
    pub created_by: UserId,
    pub created_at: i64,
}

type WebhookRow = (
    i64,
    i64,
    i64,
    String,
    Option<String>,
    String,
    Option<i64>,
    i64,
);

const WEBHOOK_COLUMNS: &str =
    "id, guild_id, channel_id, name, avatar_hash, token_hash, created_by, created_at";

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

fn map_webhook(row: WebhookRow) -> WebhookRecord {
    let (id, guild_id, channel_id, name, avatar_hash, token_hash, created_by, created_at) = row;
    WebhookRecord {
        id: snowflake(id),
        guild_id: snowflake(guild_id),
        channel_id: snowflake(channel_id),
        name,
        avatar_hash,
        token_hash,
        created_by: created_by.map(snowflake),
        created_at,
    }
}

pub async fn create(
    pool: &SqlitePool,
    draft: &NewWebhook<'_>,
    guild_limit: i64,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM webhooks WHERE guild_id = ?")
        .bind(draft.guild_id.as_u64() as i64)
        .fetch_one(&mut *tx)
        .await?;
    if existing >= guild_limit {
        tx.rollback().await?;
        return Ok(false);
    }
    insert_bot_user(
        &mut tx,
        draft.id,
        draft.username,
        draft.name,
        draft.avatar_hash,
    )
    .await?;
    sqlx::query(
        "INSERT INTO webhooks
             (id, guild_id, channel_id, name, avatar_hash, token_hash, created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(draft.id.as_u64() as i64)
    .bind(draft.guild_id.as_u64() as i64)
    .bind(draft.channel_id.as_u64() as i64)
    .bind(draft.name)
    .bind(draft.avatar_hash)
    .bind(draft.token_hash)
    .bind(draft.created_by.as_u64() as i64)
    .bind(draft.created_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn get(pool: &SqlitePool, id: WebhookId) -> sqlx::Result<Option<WebhookRecord>> {
    let row = sqlx::query_as::<_, WebhookRow>(&format!(
        "SELECT {WEBHOOK_COLUMNS} FROM webhooks WHERE id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_webhook))
}

pub async fn list_for_guild(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Vec<WebhookRecord>> {
    let rows = sqlx::query_as::<_, WebhookRow>(&format!(
        "SELECT {WEBHOOK_COLUMNS} FROM webhooks WHERE guild_id = ? ORDER BY created_at, id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_webhook).collect())
}

pub async fn count_for_guild(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM webhooks WHERE guild_id = ?")
        .bind(guild_id.as_u64() as i64)
        .fetch_one(pool)
        .await
}

pub async fn delete(pool: &SqlitePool, id: WebhookId, now: i64) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let removed = sqlx::query("DELETE FROM webhooks WHERE id = ?")
        .bind(id.as_u64() as i64)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 1;
    if removed {
        sqlx::query("UPDATE users SET deleted_at = ?, is_disabled = 1 WHERE id = ? AND is_bot = 1")
            .bind(now)
            .bind(id.as_u64() as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(removed)
}
