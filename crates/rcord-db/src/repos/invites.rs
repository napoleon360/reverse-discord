use super::admission::{self, Entry};
use super::begin_immediate;
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::InviteInfo;
use rcord_proto::vanity::slug_of;
use sqlx::{SqliteConnection, SqlitePool};

const LIST_LIMIT: i64 = 500;

type InviteRow = (String, i64, i64, Option<i64>, i64, Option<i64>, i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Redeemed {
    pub guild_id: GuildId,
    pub entry: Entry,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Door {
    pub code: String,
    pub guild_id: GuildId,
    pub usable: bool,
    pub invite: Option<InviteInfo>,
}

impl Door {
    pub fn is_vanity(&self) -> bool {
        self.invite.is_none()
    }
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

pub async fn resolve(pool: &SqlitePool, raw: &str) -> sqlx::Result<Option<Door>> {
    let code = sqlx::query_as::<_, (String, i64, i64, Option<i64>, i64, Option<i64>, i64, bool)>(
        "SELECT code, guild_id, inviter_id, max_uses, uses,
                CAST(strftime('%s', expires_at) AS INTEGER),
                CAST(strftime('%s', created_at) AS INTEGER),
                (expires_at IS NULL OR expires_at > datetime('now'))
                    AND (max_uses IS NULL OR uses < max_uses)
         FROM invites WHERE code = ?",
    )
    .bind(raw)
    .fetch_optional(pool)
    .await?;
    if let Some((code, guild_id, inviter_id, max_uses, uses, expires_at, created_at, usable)) = code
    {
        let invite = map_invite((
            code, guild_id, inviter_id, max_uses, uses, expires_at, created_at,
        ));
        return Ok(Some(Door {
            code: invite.code.clone(),
            guild_id: invite.guild_id,
            usable,
            invite: Some(invite),
        }));
    }
    let Some(slug) = slug_of(raw) else {
        return Ok(None);
    };
    let vanity = sqlx::query_as::<_, (i64,)>(
        "SELECT guild_id FROM guild_vanities WHERE slug = ? AND active = 1",
    )
    .bind(&slug)
    .fetch_optional(pool)
    .await?;
    Ok(vanity.map(|(guild_id,)| Door {
        code: slug,
        guild_id: GuildId::from_u64(guild_id as u64),
        usable: true,
        invite: None,
    }))
}

pub(crate) async fn spend(
    connection: &mut SqliteConnection,
    raw: &str,
    user_id: UserId,
) -> sqlx::Result<Option<GuildId>> {
    let user = user_id.as_u64() as i64;
    let (known,) =
        sqlx::query_as::<_, (bool,)>("SELECT EXISTS (SELECT 1 FROM invites WHERE code = ?)")
            .bind(raw)
            .fetch_one(&mut *connection)
            .await?;
    let spent = if known {
        sqlx::query_as::<_, (i64,)>(
            "UPDATE invites SET uses = uses + 1
             WHERE code = ?
               AND (expires_at IS NULL OR expires_at > datetime('now'))
               AND (max_uses IS NULL OR uses < max_uses)
               AND NOT EXISTS (
                   SELECT 1 FROM guild_bans b WHERE b.guild_id = invites.guild_id AND b.user_id = ?
               )
             RETURNING guild_id",
        )
        .bind(raw)
        .bind(user)
        .fetch_optional(connection)
        .await?
    } else {
        sqlx::query_as::<_, (i64,)>(
            "UPDATE guild_vanities SET uses = uses + 1
             WHERE slug = lower(?) AND active = 1
               AND NOT EXISTS (
                   SELECT 1 FROM guild_bans b
                   WHERE b.guild_id = guild_vanities.guild_id AND b.user_id = ?
               )
             RETURNING guild_id",
        )
        .bind(raw)
        .bind(user)
        .fetch_optional(connection)
        .await?
    };
    Ok(spent.map(|(guild_id,)| GuildId::from_u64(guild_id as u64)))
}

pub async fn redeem(
    pool: &SqlitePool,
    code: &str,
    user_id: UserId,
) -> sqlx::Result<Option<Redeemed>> {
    let mut tx = begin_immediate(pool).await?;
    let Some(guild_id) = spend(&mut tx, code, user_id).await? else {
        tx.rollback().await?;
        return Ok(None);
    };
    let entry = admission::admit(&mut tx, guild_id, user_id).await?;
    if entry == Entry::Joined {
        super::insights::arrived_through(&mut tx, guild_id, user_id, code).await?;
        tx.commit().await?;
    } else {
        tx.rollback().await?;
    }
    Ok(Some(Redeemed { guild_id, entry }))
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
