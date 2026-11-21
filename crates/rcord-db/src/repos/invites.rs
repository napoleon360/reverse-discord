use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::{Invite, InviteInfo};
use sqlx::SqlitePool;

const LIST_LIMIT: i64 = 500;

type InviteRow = (String, i64, i64, Option<i64>, i64, Option<i64>, i64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redeemed {
    pub invite: Invite,
    pub joined: bool,
}

fn map_invite(row: InviteRow) -> InviteInfo {
    let (code, guild_id, inviter_id, max_uses, uses, expires_at, created_at) = row;
    InviteInfo {
        code,
        guild_id: GuildId::from_u64(guild_id as u64),
        inviter_id: UserId::from_u64(inviter_id as u64),
        max_uses,
        uses,
        expires_at,
        created_at,
    }
}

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

pub async fn find_usable(pool: &SqlitePool, code: &str) -> sqlx::Result<Option<InviteInfo>> {
    let row = sqlx::query_as::<_, InviteRow>(
        "SELECT code, guild_id, inviter_id, max_uses, uses,
                CAST(strftime('%s', expires_at) AS INTEGER),
                CAST(strftime('%s', created_at) AS INTEGER)
         FROM invites
         WHERE code = ?
           AND (expires_at IS NULL OR expires_at > datetime('now'))
           AND (max_uses IS NULL OR uses < max_uses)",
    )
    .bind(code)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_invite))
}

pub async fn find(
    pool: &SqlitePool,
    guild_id: GuildId,
    code: &str,
) -> sqlx::Result<Option<InviteInfo>> {
    let row = sqlx::query_as::<_, InviteRow>(
        "SELECT code, guild_id, inviter_id, max_uses, uses,
                CAST(strftime('%s', expires_at) AS INTEGER),
                CAST(strftime('%s', created_at) AS INTEGER)
         FROM invites WHERE guild_id = ? AND code = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(code)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_invite))
}

pub async fn list_active(
    pool: &SqlitePool,
    guild_id: GuildId,
    inviter_id: Option<UserId>,
) -> sqlx::Result<Vec<InviteInfo>> {
    let inviter = inviter_id.map(|id| id.as_u64() as i64);
    let rows = sqlx::query_as::<_, InviteRow>(
        "SELECT code, guild_id, inviter_id, max_uses, uses,
                CAST(strftime('%s', expires_at) AS INTEGER),
                CAST(strftime('%s', created_at) AS INTEGER)
         FROM invites
         WHERE guild_id = ?
           AND (? IS NULL OR inviter_id = ?)
           AND (expires_at IS NULL OR expires_at > datetime('now'))
           AND (max_uses IS NULL OR uses < max_uses)
         ORDER BY created_at DESC, code
         LIMIT ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(inviter)
    .bind(inviter)
    .bind(LIST_LIMIT)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_invite).collect())
}

pub async fn delete(pool: &SqlitePool, guild_id: GuildId, code: &str) -> sqlx::Result<bool> {
    let deleted = sqlx::query("DELETE FROM invites WHERE guild_id = ? AND code = ?")
        .bind(guild_id.as_u64() as i64)
        .bind(code)
        .execute(pool)
        .await?;
    Ok(deleted.rows_affected() == 1)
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
) -> sqlx::Result<Option<Redeemed>> {
    let mut tx = pool.begin().await?;
    let redeemed = sqlx::query_as::<_, (String, i64)>(
        "UPDATE invites SET uses = uses + 1
         WHERE code = ?
           AND (expires_at IS NULL OR expires_at > datetime('now'))
           AND (max_uses IS NULL OR uses < max_uses)
           AND NOT EXISTS (
               SELECT 1 FROM guild_bans b WHERE b.guild_id = invites.guild_id AND b.user_id = ?
           )
         RETURNING code, guild_id",
    )
    .bind(code)
    .bind(user_id.as_u64() as i64)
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
            .await?
            .rows_affected()
            == 1;
    if joined {
        tx.commit().await?;
    } else {
        tx.rollback().await?;
    }
    Ok(Some(Redeemed {
        invite: Invite {
            code,
            guild_id: GuildId::from_u64(guild_id as u64),
        },
        joined,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_map_to_invite_details() {
        let limited = map_invite((
            "abcd".into(),
            1,
            2,
            Some(5),
            3,
            Some(1_800_000_000),
            1_700_000_000,
        ));
        assert_eq!(limited.code, "abcd");
        assert_eq!(limited.guild_id, GuildId::from_u64(1));
        assert_eq!(limited.inviter_id, UserId::from_u64(2));
        assert_eq!(limited.max_uses, Some(5));
        assert_eq!(limited.uses, 3);
        assert_eq!(limited.expires_at, Some(1_800_000_000));
        assert_eq!(limited.created_at, 1_700_000_000);
        let open = map_invite(("efgh".into(), 1, 2, None, 0, None, 1_700_000_000));
        assert_eq!(open.max_uses, None);
        assert_eq!(open.expires_at, None);
    }
}
