use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::Invite;
use sqlx::SqlitePool;

pub async fn insert(
    pool: &SqlitePool,
    code: &str,
    guild_id: GuildId,
    inviter_id: UserId,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO invites (code, guild_id, inviter_id) VALUES (?, ?, ?)")
        .bind(code)
        .bind(guild_id.as_u64() as i64)
        .bind(inviter_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get(pool: &SqlitePool, code: &str) -> sqlx::Result<Option<Invite>> {
    let row =
        sqlx::query_as::<_, (String, i64)>("SELECT code, guild_id FROM invites WHERE code = ?")
            .bind(code)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(code, guild_id)| Invite {
        code,
        guild_id: GuildId::from_u64(guild_id as u64),
    }))
}

pub async fn increment_uses(pool: &SqlitePool, code: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE invites SET uses = uses + 1 WHERE code = ?")
        .bind(code)
        .execute(pool)
        .await?;
    Ok(())
}
