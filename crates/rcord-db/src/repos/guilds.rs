use super::users::{map_user, UserRow};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::{Guild, User};
use rcord_proto::Permissions;
use sqlx::SqlitePool;

pub async fn insert(pool: &SqlitePool, guild: &Guild) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("INSERT INTO guilds (id, name, owner_id) VALUES (?, ?, ?)")
        .bind(guild.id.as_u64() as i64)
        .bind(&guild.name)
        .bind(guild.owner_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO guild_members (guild_id, user_id) VALUES (?, ?)")
        .bind(guild.id.as_u64() as i64)
        .bind(guild.owner_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub async fn add_member(pool: &SqlitePool, guild_id: GuildId, user_id: UserId) -> sqlx::Result<()> {
    sqlx::query("INSERT OR IGNORE INTO guild_members (guild_id, user_id) VALUES (?, ?)")
        .bind(guild_id.as_u64() as i64)
        .bind(user_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get(pool: &SqlitePool, id: GuildId) -> sqlx::Result<Option<Guild>> {
    let row = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT id, name, owner_id FROM guilds WHERE id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, name, owner_id)| Guild {
        id: GuildId::from_u64(id as u64),
        name,
        owner_id: UserId::from_u64(owner_id as u64),
    }))
}

pub async fn list_for_user(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<Guild>> {
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT g.id, g.name, g.owner_id
         FROM guilds g
         JOIN guild_members m ON m.guild_id = g.id
         WHERE m.user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, owner_id)| Guild {
            id: GuildId::from_u64(id as u64),
            name,
            owner_id: UserId::from_u64(owner_id as u64),
        })
        .collect())
}

pub async fn is_member(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM guild_members WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

pub async fn member_permissions(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Permissions> {
    let rows = sqlx::query_as::<_, (i64, Option<i64>, Option<i64>)>(
        "SELECT g.owner_id, m.user_id, r.permissions
         FROM guilds g
         LEFT JOIN guild_members m ON m.guild_id = g.id AND m.user_id = ?
         LEFT JOIN member_roles mr ON mr.guild_id = m.guild_id AND mr.user_id = m.user_id
         LEFT JOIN roles r ON r.id = mr.role_id AND r.guild_id = mr.guild_id
         WHERE g.id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(resolve_permissions(user_id, &rows))
}

pub async fn list_members(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<User>> {
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status
         FROM guild_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.guild_id = ?
         ORDER BY u.username COLLATE NOCASE",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_user).collect())
}

pub async fn share_guild(pool: &SqlitePool, left: UserId, right: UserId) -> sqlx::Result<bool> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT a.guild_id
         FROM guild_members a
         JOIN guild_members b ON b.guild_id = a.guild_id
         WHERE a.user_id = ? AND b.user_id = ?
         LIMIT 1",
    )
    .bind(left.as_u64() as i64)
    .bind(right.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

fn resolve_permissions(user_id: UserId, rows: &[(i64, Option<i64>, Option<i64>)]) -> Permissions {
    let Some(&(owner_id, membership, _)) = rows.first() else {
        return Permissions::empty();
    };
    if owner_id as u64 == user_id.as_u64() {
        return Permissions::ADMINISTRATOR;
    }
    if membership.is_none() {
        return Permissions::empty();
    }
    let bits = rows
        .iter()
        .filter_map(|&(_, _, role_bits)| role_bits)
        .fold(Permissions::everyone_default().bits(), |bits, role_bits| {
            bits | role_bits as u64
        });
    Permissions::from_bits_truncate(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: i64 = 10;
    const MEMBER: i64 = 20;

    fn member() -> UserId {
        UserId::from_u64(MEMBER as u64)
    }

    fn role_row(bits: u64) -> (i64, Option<i64>, Option<i64>) {
        (OWNER, Some(MEMBER), Some(bits as i64))
    }

    #[test]
    fn unknown_guild_and_non_member_have_no_permissions() {
        assert!(resolve_permissions(member(), &[]).is_empty());
        assert!(resolve_permissions(member(), &[(OWNER, None, None)]).is_empty());
    }

    #[test]
    fn owner_is_administrator() {
        let owner = UserId::from_u64(OWNER as u64);
        let permissions = resolve_permissions(owner, &[(OWNER, Some(OWNER), None)]);
        assert_eq!(permissions, Permissions::ADMINISTRATOR);
        assert!(permissions.grants(Permissions::MANAGE_CHANNELS));
    }

    #[test]
    fn member_gets_defaults_plus_role_bits() {
        let plain = resolve_permissions(member(), &[(OWNER, Some(MEMBER), None)]);
        assert_eq!(plain, Permissions::everyone_default());
        assert!(!plain.grants(Permissions::MANAGE_CHANNELS));

        let rows = [
            role_row(Permissions::MANAGE_CHANNELS.bits()),
            role_row(Permissions::KICK_MEMBERS.bits()),
            role_row(1 << 40),
        ];
        let expected = Permissions::everyone_default()
            | Permissions::MANAGE_CHANNELS
            | Permissions::KICK_MEMBERS;
        assert_eq!(resolve_permissions(member(), &rows), expected);
    }
}
