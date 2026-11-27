use rcord_proto::ids::{GuildId, UserId};
use sqlx::SqlitePool;

pub async fn hidden_guilds(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<GuildId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT p.guild_id FROM user_guild_channel_prefs p
         JOIN guild_members m ON m.guild_id = p.guild_id AND m.user_id = p.user_id
         WHERE p.user_id = ? AND p.hide_muted_channels = 1
         ORDER BY p.guild_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild_id,)| GuildId::from_u64(guild_id as u64))
        .collect())
}

pub async fn set_hide_muted(
    pool: &SqlitePool,
    user_id: UserId,
    guild_id: GuildId,
    hidden: bool,
    now: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO user_guild_channel_prefs (user_id, guild_id, hide_muted_channels, updated_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id, guild_id) DO UPDATE SET
             hide_muted_channels = excluded.hide_muted_channels,
             updated_at = excluded.updated_at",
    )
    .bind(user_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .bind(i64::from(hidden))
    .bind(now)
    .execute(pool)
    .await?;
    Ok(())
}
