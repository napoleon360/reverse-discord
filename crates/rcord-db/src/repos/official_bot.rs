use super::begin_immediate;
use rcord_proto::ids::{ApplicationId, GuildId, Snowflake, UserId};
use sqlx::SqlitePool;

pub const DESIGNATION_KEY: &str = "official_bot_application_id";
pub const CLEARED: &str = "0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfficialBot {
    pub application_id: ApplicationId,
    pub bot_user_id: UserId,
}

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

pub async fn designated(pool: &SqlitePool) -> sqlx::Result<Option<OfficialBot>> {
    let row = sqlx::query_as::<_, (i64, i64)>(
        "SELECT a.id, a.bot_user_id FROM instance_settings s
         JOIN applications a ON CAST(a.id AS TEXT) = s.value
         JOIN users u ON u.id = a.bot_user_id
         WHERE s.key = ? AND u.deleted_at IS NULL AND u.is_disabled = 0",
    )
    .bind(DESIGNATION_KEY)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(application_id, bot_user_id)| OfficialBot {
        application_id: snowflake(application_id),
        bot_user_id: snowflake(bot_user_id),
    }))
}

pub async fn designation_key(pool: &SqlitePool) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT value FROM instance_settings WHERE key = ?")
        .bind(DESIGNATION_KEY)
        .fetch_optional(pool)
        .await
}

pub async fn designate(
    pool: &SqlitePool,
    application_id: ApplicationId,
) -> sqlx::Result<Option<OfficialBot>> {
    let mut tx = begin_immediate(pool).await?;
    let bot_user_id: Option<i64> = sqlx::query_scalar(
        "SELECT a.bot_user_id FROM applications a JOIN users u ON u.id = a.bot_user_id
         WHERE a.id = ? AND u.deleted_at IS NULL AND u.is_disabled = 0",
    )
    .bind(application_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(bot_user_id) = bot_user_id else {
        tx.rollback().await?;
        return Ok(None);
    };
    sqlx::query(
        "INSERT INTO instance_settings (key, value) VALUES (?, ?)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
    )
    .bind(DESIGNATION_KEY)
    .bind(application_id.as_u64().to_string())
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE users SET is_official = 0 WHERE is_official = 1 AND id <> ?")
        .bind(bot_user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE users SET is_official = 1 WHERE id = ?")
        .bind(bot_user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(OfficialBot {
        application_id,
        bot_user_id: snowflake(bot_user_id),
    }))
}

pub async fn clear(pool: &SqlitePool) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let previous: Option<String> =
        sqlx::query_scalar("SELECT value FROM instance_settings WHERE key = ?")
            .bind(DESIGNATION_KEY)
            .fetch_optional(&mut *tx)
            .await?;
    sqlx::query(
        "INSERT INTO instance_settings (key, value) VALUES (?, ?)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
    )
    .bind(DESIGNATION_KEY)
    .bind(CLEARED)
    .execute(&mut *tx)
    .await?;
    let unmarked = sqlx::query("UPDATE users SET is_official = 0 WHERE is_official = 1")
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;
    Ok(previous.as_deref() != Some(CLEARED) || unmarked > 0)
}

pub async fn is_official(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<bool> {
    let flag: Option<i64> = sqlx::query_scalar(
        "SELECT is_official FROM users WHERE id = ? AND deleted_at IS NULL AND is_disabled = 0",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(flag == Some(1))
}

pub async fn opt_out(
    pool: &SqlitePool,
    guild_id: GuildId,
    by: Option<UserId>,
    at: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO official_bot_optouts (guild_id, opted_out_by, opted_out_at)
         SELECT id, ?, ? FROM guilds WHERE id = ?
         ON CONFLICT (guild_id) DO UPDATE SET
             opted_out_by = excluded.opted_out_by,
             opted_out_at = excluded.opted_out_at",
    )
    .bind(by.map(|id| id.as_u64() as i64))
    .bind(at)
    .bind(guild_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn opt_in(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM official_bot_optouts WHERE guild_id = ?")
        .bind(guild_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected() == 1)
}

pub async fn opted_out(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<bool> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM official_bot_optouts WHERE guild_id = ?")
            .bind(guild_id.as_u64() as i64)
            .fetch_one(pool)
            .await?;
    Ok(count > 0)
}

pub async fn guilds_to_join(pool: &SqlitePool, bot_user_id: UserId) -> sqlx::Result<Vec<GuildId>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT g.id FROM guilds g
         WHERE g.id <> 0 AND NOT EXISTS (SELECT 1 FROM guild_members m WHERE m.guild_id = g.id AND m.user_id = ?)
           AND NOT EXISTS (SELECT 1 FROM official_bot_optouts o WHERE o.guild_id = g.id)
           AND NOT EXISTS (SELECT 1 FROM guild_bans b WHERE b.guild_id = g.id AND b.user_id = ?)
         ORDER BY g.id",
    )
    .bind(bot_user_id.as_u64() as i64)
    .bind(bot_user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(snowflake).collect())
}
