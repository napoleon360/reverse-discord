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
        "SELECT COALESCE(s.server_mute, 0), COALESCE(s.server_deaf, 0)
         FROM guild_members m
         LEFT JOIN guild_member_sanctions s ON s.guild_id = m.guild_id AND s.user_id = m.user_id
         WHERE m.guild_id = ? AND m.user_id = ?",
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
        "INSERT INTO guild_member_sanctions (guild_id, user_id, server_mute, server_deaf)
         SELECT ?1, ?2, COALESCE(?3, 0), COALESCE(?4, 0)
         WHERE EXISTS (SELECT 1 FROM guild_members WHERE guild_id = ?1 AND user_id = ?2)
         ON CONFLICT (guild_id, user_id)
         DO UPDATE SET server_mute = COALESCE(?3, server_mute),
                       server_deaf = COALESCE(?4, server_deaf)
         RETURNING server_mute, server_deaf",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(server_mute)
    .bind(server_deaf)
    .fetch_optional(pool)
    .await?;
    let Some((server_mute, server_deaf)) = row else {
        return Ok(None);
    };
    if !server_mute && !server_deaf {
        super::moderation::prune_sanction(pool, guild_id, user_id).await?;
    }
    Ok(Some(Moderation {
        server_mute,
        server_deaf,
    }))
}
