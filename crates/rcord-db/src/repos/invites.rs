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

pub async fn insert_with_limits(
    pool: &SqlitePool,
    code: &str,
    guild_id: GuildId,
    inviter_id: UserId,
    max_uses: Option<i64>,
    ttl_secs: Option<i64>,
) -> sqlx::Result<()> {
    let expires_in = ttl_secs.map(|secs| format!("+{secs} seconds"));
    sqlx::query(
        "INSERT INTO invites (code, guild_id, inviter_id, max_uses, expires_at)
         VALUES (?, ?, ?, ?, datetime('now', ?))",
    )
    .bind(code)
    .bind(guild_id.as_u64() as i64)
    .bind(inviter_id.as_u64() as i64)
    .bind(max_uses)
    .bind(expires_in)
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

pub async fn redeem(
    pool: &SqlitePool,
    code: &str,
    user_id: UserId,
) -> sqlx::Result<Option<Invite>> {
    let mut tx = pool.begin().await?;
    let redeemed = sqlx::query_as::<_, (String, i64)>(
        "UPDATE invites SET uses = uses + 1
         WHERE code = ?
           AND (expires_at IS NULL OR expires_at > datetime('now'))
           AND (max_uses IS NULL OR uses < max_uses)
         RETURNING code, guild_id",
    )
    .bind(code)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((code, guild_id)) = redeemed else {
        tx.rollback().await?;
        return Ok(None);
    };
    let joined =
        sqlx::query("INSERT OR IGNORE INTO guild_members (guild_id, user_id) VALUES (?, ?)")
            .bind(guild_id)
            .bind(user_id.as_u64() as i64)
            .execute(&mut *tx)
            .await?;
    if joined.rows_affected() == 0 {
        tx.rollback().await?;
    } else {
        tx.commit().await?;
    }
    Ok(Some(Invite {
        code,
        guild_id: GuildId::from_u64(guild_id as u64),
    }))
}
