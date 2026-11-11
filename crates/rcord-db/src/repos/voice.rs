use rcord_proto::ids::{GuildId, UserId};
use sqlx::SqlitePool;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moderation {
    pub server_mute: bool,
    pub server_deaf: bool,
}

pub async fn moderation(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<Moderation>> {
    let row = sqlx::query_as::<_, (bool, bool)>(
        "SELECT server_mute, server_deaf FROM guild_members WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(server_mute, server_deaf)| Moderation {
        server_mute,
        server_deaf,
    }))
}

pub async fn set_moderation(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    server_mute: Option<bool>,
    server_deaf: Option<bool>,
) -> sqlx::Result<Option<Moderation>> {
    let row = sqlx::query_as::<_, (bool, bool)>(
        "UPDATE guild_members
         SET server_mute = COALESCE(?, server_mute), server_deaf = COALESCE(?, server_deaf)
         WHERE guild_id = ? AND user_id = ?
         RETURNING server_mute, server_deaf",
    )
    .bind(server_mute)
    .bind(server_deaf)
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(server_mute, server_deaf)| Moderation {
        server_mute,
        server_deaf,
    }))
}
