use super::safety::{self, Standing};
use super::{begin_immediate, guilds, id_list};
use rcord_proto::ids::{ChannelId, GuildId, RoleId, Snowflake, UserId};
use rcord_proto::rest::Role;
use rcord_proto::role_style::RoleStyle;
use rcord_proto::social::{ChannelOverwrite, MemberRoles, OverwriteTarget};
use rcord_proto::Permissions;
use sqlx::{Executor, Sqlite, SqlitePool};
use std::collections::HashMap;

pub const MAX_ROLES_PER_GUILD: i64 = 250;

type RoleRow = (
    i64,
    i64,
    String,
    i64,
    i32,
    i64,
    i32,
    i32,
    Option<i64>,
    String,
);
type OverwriteRow = (i64, i64, String, i64, i64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberAccess {
    pub guild_id: GuildId,
    pub user_id: UserId,
    pub base: Permissions,
    pub role_ids: Vec<RoleId>,
    pub standing: Standing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelRights {
    pub granted: Permissions,
    pub listed: Permissions,
}

fn map_role(row: RoleRow) -> Role {
    let (id, guild_id, name, permissions, position, color, hoist, mentionable, secondary, style) =
        row;
    Role {
        id: RoleId::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        name,
        permissions: Permissions::from_bits_truncate(permissions as u64),
        position,
        color: u32::try_from(color).unwrap_or(0),
        color_secondary: secondary.and_then(|color| u32::try_from(color).ok()),
        style: RoleStyle::parse(&style).unwrap_or_default(),
        hoist: hoist != 0,
        mentionable: mentionable != 0,
    }
}

fn map_overwrite(row: OverwriteRow) -> Option<ChannelOverwrite> {
    let (channel_id, target_id, target_kind, allow_bits, deny_bits) = row;
    Some(ChannelOverwrite {
        channel_id: ChannelId::from_u64(channel_id as u64),
        target_id: Snowflake::from_u64(target_id as u64),
        target_kind: OverwriteTarget::parse(&target_kind)?,
        allow: Permissions::from_bits_truncate(allow_bits as u64),
        deny: Permissions::from_bits_truncate(deny_bits as u64),
    })
}

pub fn layered_overwrites(
    channel_id: ChannelId,
    inherited: &[ChannelOverwrite],
    own: &[ChannelOverwrite],
) -> Vec<ChannelOverwrite> {
    let mut layered: Vec<ChannelOverwrite> = inherited
        .iter()
        .map(|base| {
            let specific = own.iter().find(|entry| entry.target_id == base.target_id);
            match specific {
                Some(specific) => ChannelOverwrite {
                    channel_id,
                    target_id: specific.target_id,
                    target_kind: specific.target_kind,
                    allow: (base.allow - specific.deny) | specific.allow,
                    deny: (base.deny - specific.allow) | specific.deny,
                },
                None => ChannelOverwrite {
                    channel_id,
                    ..*base
                },
            }
        })
        .collect();
    layered.extend(
        own.iter()
            .filter(|entry| {
                !inherited
                    .iter()
                    .any(|base| base.target_id == entry.target_id)
            })
            .copied(),
    );
    layered
}

pub fn channel_rights(
    access: &MemberAccess,
    nsfw: bool,
    overwrites: &[ChannelOverwrite],
) -> ChannelRights {
    let layered = match (nsfw, access.standing) {
        (true, Standing::Protected) => Permissions::empty(),
        _ => layered_permissions(access, overwrites),
    };
    let withheld = nsfw && access.standing != Standing::Cleared;
    ChannelRights {
        granted: if withheld {
            Permissions::empty()
        } else {
            layered
        },
        listed: layered,
    }
}

pub fn effective_permissions(
    access: &MemberAccess,
    nsfw: bool,
    overwrites: &[ChannelOverwrite],
) -> Permissions {
    channel_rights(access, nsfw, overwrites).granted
}

fn layered_permissions(access: &MemberAccess, overwrites: &[ChannelOverwrite]) -> Permissions {
    if access.base.is_empty() {
        return Permissions::empty();
    }
    if access.base.contains(Permissions::ADMINISTRATOR) {
        return Permissions::all();
    }
    let scoped = Permissions::channel_scoped();
    let mut granted = access.base;
    let everyone_id = Role::everyone_id(access.guild_id);
    let everyone = overwrites.iter().find(|overwrite| {
        overwrite.target_kind == OverwriteTarget::Role && overwrite.target_id == everyone_id
    });
    if let Some(everyone) = everyone {
        granted = granted.with_overwrite(everyone.allow & scoped, everyone.deny & scoped);
    }
    let (allow, deny) = overwrites
        .iter()
        .filter(|overwrite| {
            overwrite.target_kind == OverwriteTarget::Role
                && access.role_ids.contains(&overwrite.target_id)
        })
        .fold(
            (Permissions::empty(), Permissions::empty()),
            |(allow, deny), overwrite| (allow | overwrite.allow, deny | overwrite.deny),
        );
    granted = granted.with_overwrite(allow & scoped, deny & scoped);
    let member = overwrites.iter().find(|overwrite| {
        overwrite.target_kind == OverwriteTarget::Member && overwrite.target_id == access.user_id
    });
    if let Some(member) = member {
        granted = granted.with_overwrite(member.allow & scoped, member.deny & scoped);
    }
    if granted.contains(Permissions::VIEW_CHANNEL) {
        granted
    } else {
        Permissions::empty()
    }
}

pub async fn list(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<Role>> {
    let rows = sqlx::query_as::<_, RoleRow>(
        "SELECT id, guild_id, name, permissions, position, color, hoist, mentionable,
                color_secondary, style
         FROM roles
         WHERE guild_id = ?
         ORDER BY (id = guild_id), position DESC, id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_role).collect())
}

pub async fn get(
    pool: &SqlitePool,
    guild_id: GuildId,
    role_id: RoleId,
) -> sqlx::Result<Option<Role>> {
    let row = sqlx::query_as::<_, RoleRow>(
        "SELECT id, guild_id, name, permissions, position, color, hoist, mentionable,
                color_secondary, style
         FROM roles
         WHERE id = ? AND guild_id = ?",
    )
    .bind(role_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_role))
}

pub async fn count(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<i64> {
    let (count,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM roles WHERE guild_id = ?")
        .bind(guild_id.as_u64() as i64)
        .fetch_one(pool)
        .await?;
    Ok(count)
}

pub(crate) async fn insert_with<'e, E>(executor: E, role: &Role) -> sqlx::Result<()>
where
    E: Executor<'e, Database = Sqlite>,
{
    sqlx::query(
        "INSERT INTO roles (id, guild_id, name, permissions, position, color, hoist, mentionable,
                            color_secondary, style)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(role.id.as_u64() as i64)
    .bind(role.guild_id.as_u64() as i64)
    .bind(&role.name)
    .bind(role.permissions.bits() as i64)
    .bind(role.position)
    .bind(i64::from(role.color))
    .bind(role.hoist)
    .bind(role.mentionable)
    .bind(role.color_secondary.map(i64::from))
    .bind(role.style.as_str())
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn insert(pool: &SqlitePool, role: &Role) -> sqlx::Result<()> {
    insert_with(pool, role).await
}

pub async fn update(pool: &SqlitePool, role: &Role) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE roles SET name = ?, permissions = ?, position = ?, color = ?, hoist = ?, mentionable = ?,
                color_secondary = ?, style = ?
         WHERE id = ? AND guild_id = ?",
    )
    .bind(&role.name)
    .bind(role.permissions.bits() as i64)
    .bind(role.position)
    .bind(i64::from(role.color))
    .bind(role.hoist)
    .bind(role.mentionable)
    .bind(role.color_secondary.map(i64::from))
    .bind(role.style.as_str())
    .bind(role.id.as_u64() as i64)
    .bind(role.guild_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn delete(pool: &SqlitePool, guild_id: GuildId, role_id: RoleId) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let deleted = sqlx::query("DELETE FROM roles WHERE id = ? AND guild_id = ? AND id <> guild_id")
        .bind(role_id.as_u64() as i64)
        .bind(guild_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 1;
    if deleted {
        sqlx::query(
            "DELETE FROM channel_overwrites
             WHERE target_kind = 'role' AND target_id = ?
               AND channel_id IN (SELECT id FROM channels WHERE guild_id = ?)",
        )
        .bind(role_id.as_u64() as i64)
        .bind(guild_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    } else {
        tx.rollback().await?;
    }
    Ok(deleted)
}

pub async fn assign(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    role_id: RoleId,
) -> sqlx::Result<bool> {
    let inserted = sqlx::query(
        "INSERT OR IGNORE INTO member_roles (guild_id, user_id, role_id)
         SELECT r.guild_id, m.user_id, r.id
         FROM roles r
         JOIN guild_members m ON m.guild_id = r.guild_id
         WHERE r.id = ? AND r.guild_id = ? AND r.id <> r.guild_id AND m.user_id = ?",
    )
    .bind(role_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

pub async fn unassign(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    role_id: RoleId,
) -> sqlx::Result<bool> {
    let deleted =
        sqlx::query("DELETE FROM member_roles WHERE guild_id = ? AND user_id = ? AND role_id = ?")
            .bind(guild_id.as_u64() as i64)
            .bind(user_id.as_u64() as i64)
            .bind(role_id.as_u64() as i64)
            .execute(pool)
            .await?;
    Ok(deleted.rows_affected() == 1)
}

pub async fn member_role_ids(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Vec<RoleId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT role_id FROM member_roles WHERE guild_id = ? AND user_id = ? ORDER BY role_id",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| RoleId::from_u64(id as u64))
        .collect())
}

pub async fn member_roles(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<MemberRoles>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT user_id, role_id FROM member_roles WHERE guild_id = ? ORDER BY user_id, role_id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let mut listed: Vec<MemberRoles> = Vec::new();
    for (user_id, role_id) in rows {
        let user_id = UserId::from_u64(user_id as u64);
        let role_id = RoleId::from_u64(role_id as u64);
        match listed.last_mut() {
            Some(entry) if entry.user_id == user_id => entry.role_ids.push(role_id),
            _ => listed.push(MemberRoles {
                user_id,
                role_ids: vec![role_id],
            }),
        }
    }
    Ok(listed)
}

pub async fn top_position(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<i32>> {
    let (top,) = sqlx::query_as::<_, (Option<i32>,)>(
        "SELECT MAX(r.position)
         FROM member_roles mr
         JOIN roles r ON r.id = mr.role_id AND r.guild_id = mr.guild_id
         WHERE mr.guild_id = ? AND mr.user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(top)
}

pub async fn overwrites(
    pool: &SqlitePool,
    channel_id: ChannelId,
) -> sqlx::Result<Vec<ChannelOverwrite>> {
    let rows = sqlx::query_as::<_, OverwriteRow>(
        "SELECT channel_id, target_id, target_kind, allow_bits, deny_bits
         FROM channel_overwrites WHERE channel_id = ? ORDER BY target_kind DESC, target_id",
    )
    .bind(channel_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_overwrite).collect())
}

pub async fn guild_overwrites(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Vec<ChannelOverwrite>> {
    let rows = sqlx::query_as::<_, OverwriteRow>(
        "SELECT o.channel_id, o.target_id, o.target_kind, o.allow_bits, o.deny_bits
         FROM channel_overwrites o
         JOIN channels c ON c.id = o.channel_id
         WHERE c.guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_overwrite).collect())
}

pub async fn scoped_overwrites(
    pool: &SqlitePool,
    channel_id: ChannelId,
) -> sqlx::Result<Vec<ChannelOverwrite>> {
    let rows = sqlx::query_as::<_, OverwriteRow>(
        "SELECT channel_id, target_id, target_kind, allow_bits, deny_bits
         FROM channel_overwrites
         WHERE channel_id = ?1
            OR channel_id = (SELECT parent_id FROM channels WHERE id = ?1)",
    )
    .bind(channel_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let (own, inherited): (Vec<ChannelOverwrite>, Vec<ChannelOverwrite>) = rows
        .into_iter()
        .filter_map(map_overwrite)
        .partition(|overwrite| overwrite.channel_id == channel_id);
    Ok(layered_overwrites(channel_id, &inherited, &own))
}

pub async fn clear_overwrites(
    pool: &SqlitePool,
    channel_id: ChannelId,
) -> sqlx::Result<Vec<ChannelOverwrite>> {
    let mut tx = begin_immediate(pool).await?;
    let rows = sqlx::query_as::<_, OverwriteRow>(
        "SELECT channel_id, target_id, target_kind, allow_bits, deny_bits
         FROM channel_overwrites WHERE channel_id = ? ORDER BY target_kind DESC, target_id",
    )
    .bind(channel_id.as_u64() as i64)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM channel_overwrites WHERE channel_id = ?")
        .bind(channel_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(rows.into_iter().filter_map(map_overwrite).collect())
}

pub async fn upsert_overwrite(pool: &SqlitePool, overwrite: &ChannelOverwrite) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (channel_id, target_id) DO UPDATE SET
             target_kind = excluded.target_kind,
             allow_bits = excluded.allow_bits,
             deny_bits = excluded.deny_bits",
    )
    .bind(overwrite.channel_id.as_u64() as i64)
    .bind(overwrite.target_id.as_u64() as i64)
    .bind(overwrite.target_kind.as_str())
    .bind(overwrite.allow.bits() as i64)
    .bind(overwrite.deny.bits() as i64)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_overwrite(
    pool: &SqlitePool,
    channel_id: ChannelId,
    target_id: Snowflake,
) -> sqlx::Result<bool> {
    let deleted =
        sqlx::query("DELETE FROM channel_overwrites WHERE channel_id = ? AND target_id = ?")
            .bind(channel_id.as_u64() as i64)
            .bind(target_id.as_u64() as i64)
            .execute(pool)
            .await?;
    Ok(deleted.rows_affected() == 1)
}

pub async fn member_access(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<MemberAccess>> {
    if !guilds::is_member(pool, guild_id, user_id).await? {
        return Ok(None);
    }
    let base = guilds::member_permissions(pool, guild_id, user_id).await?;
    let role_ids = member_role_ids(pool, guild_id, user_id).await?;
    Ok(Some(MemberAccess {
        guild_id,
        user_id,
        base,
        role_ids,
        standing: safety::standing(pool, user_id).await?,
    }))
}

async fn is_nsfw(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<bool> {
    let marked = sqlx::query_scalar::<_, bool>("SELECT nsfw FROM channels WHERE id = ?")
        .bind(channel_id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(marked.unwrap_or(false))
}

pub async fn member_channel_rights(
    pool: &SqlitePool,
    guild_id: GuildId,
    channel_id: ChannelId,
    user_id: UserId,
) -> sqlx::Result<Option<ChannelRights>> {
    let Some(access) = member_access(pool, guild_id, user_id).await? else {
        return Ok(None);
    };
    let overwrites = scoped_overwrites(pool, channel_id).await?;
    let nsfw = is_nsfw(pool, channel_id).await?;
    Ok(Some(channel_rights(&access, nsfw, &overwrites)))
}

pub async fn channel_permissions(
    pool: &SqlitePool,
    guild_id: GuildId,
    channel_id: ChannelId,
    user_id: UserId,
) -> sqlx::Result<Option<Permissions>> {
    let rights = member_channel_rights(pool, guild_id, channel_id, user_id).await?;
    Ok(rights.map(|rights| rights.granted))
}

pub async fn listed_permissions(
    pool: &SqlitePool,
    guild_id: GuildId,
    channel_id: ChannelId,
    user_id: UserId,
) -> sqlx::Result<Option<Permissions>> {
    let rights = member_channel_rights(pool, guild_id, channel_id, user_id).await?;
    Ok(rights.map(|rights| rights.listed))
}

pub async fn channel_viewers(
    pool: &SqlitePool,
    guild_id: GuildId,
    channel_id: ChannelId,
    candidates: &[UserId],
) -> sqlx::Result<Vec<UserId>> {
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let listed = id_list(candidates);
    let guild = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT g.owner_id, e.permissions
         FROM guilds g
         LEFT JOIN roles e ON e.id = g.id AND e.guild_id = g.id
         WHERE g.id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    let Some((owner_id, everyone_bits)) = guild else {
        return Ok(Vec::new());
    };
    let members = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM guild_members
         WHERE guild_id = ? AND user_id IN (SELECT value FROM json_each(?))
         ORDER BY user_id",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(&listed)
    .fetch_all(pool)
    .await?;
    let held = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT mr.user_id, mr.role_id, r.permissions
         FROM member_roles mr
         JOIN roles r ON r.id = mr.role_id AND r.guild_id = mr.guild_id
         WHERE mr.guild_id = ? AND mr.user_id IN (SELECT value FROM json_each(?))",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(&listed)
    .fetch_all(pool)
    .await?;
    let scoped = scoped_overwrites(pool, channel_id).await?;
    let nsfw = is_nsfw(pool, channel_id).await?;
    let standings: HashMap<UserId, Standing> = if nsfw {
        safety::standings(pool, candidates)
            .await?
            .into_iter()
            .collect()
    } else {
        HashMap::new()
    };
    let everyone = Permissions::from_bits_truncate(everyone_bits.unwrap_or_default() as u64);
    let viewers = members
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .filter(|user_id| {
            let own: Vec<(RoleId, Permissions)> = held
                .iter()
                .filter(|(holder, _, _)| *holder as u64 == user_id.as_u64())
                .map(|(_, role_id, bits)| {
                    (
                        RoleId::from_u64(*role_id as u64),
                        Permissions::from_bits_truncate(*bits as u64),
                    )
                })
                .collect();
            let base = if owner_id as u64 == user_id.as_u64() {
                Permissions::ADMINISTRATOR
            } else {
                own.iter()
                    .fold(everyone, |granted, (_, permissions)| granted | *permissions)
            };
            let access = MemberAccess {
                guild_id,
                user_id: *user_id,
                base,
                role_ids: own.into_iter().map(|(role_id, _)| role_id).collect(),
                standing: standings
                    .get(user_id)
                    .copied()
                    .unwrap_or(Standing::Unconfirmed),
            };
            effective_permissions(&access, nsfw, &scoped).contains(Permissions::VIEW_CHANNEL)
        })
        .collect();
    Ok(viewers)
}

pub async fn room_audience(
    pool: &SqlitePool,
    guild_id: GuildId,
    channel_id: ChannelId,
) -> sqlx::Result<Vec<UserId>> {
    let guild = guild_id.as_u64() as i64;
    let rooms = sqlx::query_as::<_, (i64, Option<i64>, bool)>(
        "SELECT id, parent_id, nsfw FROM channels WHERE guild_id = ?1 AND (id = ?2 OR parent_id = ?2)",
    )
    .bind(guild)
    .bind(channel_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let Some((owner_id, everyone_bits)) = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT g.owner_id, e.permissions
         FROM guilds g
         LEFT JOIN roles e ON e.id = g.id AND e.guild_id = g.id
         WHERE g.id = ?",
    )
    .bind(guild)
    .fetch_optional(pool)
    .await?
    else {
        return Ok(Vec::new());
    };
    let members = sqlx::query_as::<_, (i64, bool)>(
        "SELECT m.user_id, COALESCE(s.protected, 0)
         FROM guild_members m
         LEFT JOIN account_safety s ON s.user_id = m.user_id
         WHERE m.guild_id = ?
         ORDER BY m.user_id",
    )
    .bind(guild)
    .fetch_all(pool)
    .await?;
    let mut held: HashMap<i64, Vec<(RoleId, Permissions)>> = HashMap::new();
    for (holder, role_id, bits) in sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT mr.user_id, mr.role_id, r.permissions
         FROM member_roles mr
         JOIN roles r ON r.id = mr.role_id AND r.guild_id = mr.guild_id
         WHERE mr.guild_id = ?",
    )
    .bind(guild)
    .fetch_all(pool)
    .await?
    {
        held.entry(holder).or_default().push((
            RoleId::from_u64(role_id as u64),
            Permissions::from_bits_truncate(bits as u64),
        ));
    }
    let overwrites = guild_overwrites(pool, guild_id).await?;
    let of = |id: i64| -> Vec<ChannelOverwrite> {
        overwrites
            .iter()
            .filter(|overwrite| overwrite.channel_id.as_u64() == id as u64)
            .copied()
            .collect()
    };
    let layers: Vec<(bool, Vec<ChannelOverwrite>)> = rooms
        .into_iter()
        .map(|(id, parent_id, nsfw)| {
            let inherited = parent_id.map(of).unwrap_or_default();
            let layered = layered_overwrites(ChannelId::from_u64(id as u64), &inherited, &of(id));
            (nsfw, layered)
        })
        .collect();
    let everyone = Permissions::from_bits_truncate(everyone_bits.unwrap_or_default() as u64);
    Ok(members
        .into_iter()
        .filter_map(|(id, protected)| {
            let own = held.remove(&id).unwrap_or_default();
            let base = if owner_id == id {
                Permissions::ADMINISTRATOR
            } else {
                own.iter()
                    .fold(everyone, |granted, (_, permissions)| granted | *permissions)
            };
            let access = MemberAccess {
                guild_id,
                user_id: UserId::from_u64(id as u64),
                base,
                role_ids: own.into_iter().map(|(role_id, _)| role_id).collect(),
                standing: if protected {
                    Standing::Protected
                } else {
                    Standing::Unconfirmed
                },
            };
            layers
                .iter()
                .any(|(nsfw, scoped)| {
                    channel_rights(&access, *nsfw, scoped)
                        .listed
                        .contains(Permissions::VIEW_CHANNEL)
                })
                .then_some(access.user_id)
        })
        .collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomSight {
    pub channel_id: ChannelId,
    pub nsfw: bool,
    pub listed: bool,
    pub read: bool,
}

pub async fn visible_channel_ids(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<Vec<ChannelId>>> {
    rooms_where(pool, guild_id, user_id, |room| room.read).await
}

pub async fn listed_channel_ids(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<Vec<ChannelId>>> {
    rooms_where(pool, guild_id, user_id, |room| room.listed).await
}

async fn rooms_where(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    wanted: fn(&RoomSight) -> bool,
) -> sqlx::Result<Option<Vec<ChannelId>>> {
    let sights = room_sights(pool, guild_id, user_id).await?;
    Ok(sights.map(|rooms| {
        rooms
            .iter()
            .filter(|room| wanted(room))
            .map(|room| room.channel_id)
            .collect()
    }))
}

pub async fn room_sights(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<Vec<RoomSight>>> {
    match member_access(pool, guild_id, user_id).await? {
        Some(access) => Ok(Some(sights_of(pool, &access).await?)),
        None => Ok(None),
    }
}

pub async fn adult_rooms_open_by_role(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Vec<ChannelId>> {
    let Some(access) = member_access(pool, guild_id, user_id).await? else {
        return Ok(Vec::new());
    };
    let unshielded = MemberAccess {
        standing: Standing::Unconfirmed,
        ..access
    };
    Ok(sights_of(pool, &unshielded)
        .await?
        .into_iter()
        .filter(|room| room.nsfw && room.listed)
        .map(|room| room.channel_id)
        .collect())
}

async fn sights_of(pool: &SqlitePool, access: &MemberAccess) -> sqlx::Result<Vec<RoomSight>> {
    let guild_id = access.guild_id;
    let placed = sqlx::query_as::<_, (i64, Option<i64>, bool)>(
        "SELECT id, parent_id, nsfw FROM channels WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let listed = guild_overwrites(pool, guild_id).await?;
    let of = |channel_id: ChannelId| -> Vec<ChannelOverwrite> {
        listed
            .iter()
            .filter(|overwrite| overwrite.channel_id == channel_id)
            .copied()
            .collect()
    };
    Ok(placed
        .into_iter()
        .map(|(id, parent_id, nsfw)| {
            let channel_id = ChannelId::from_u64(id as u64);
            let inherited = parent_id
                .map(|parent_id| of(ChannelId::from_u64(parent_id as u64)))
                .unwrap_or_default();
            let scoped = layered_overwrites(channel_id, &inherited, &of(channel_id));
            let rights = channel_rights(access, nsfw, &scoped);
            RoomSight {
                channel_id,
                nsfw,
                listed: rights.listed.contains(Permissions::VIEW_CHANNEL),
                read: rights.granted.contains(Permissions::VIEW_CHANNEL),
            }
        })
        .collect())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RolePreview {
    pub role: Role,
    pub base: Permissions,
    pub channels: Vec<(ChannelId, Permissions)>,
}

pub async fn role_preview(
    pool: &SqlitePool,
    guild_id: GuildId,
    role_id: RoleId,
) -> sqlx::Result<Option<RolePreview>> {
    let listed_roles = list(pool, guild_id).await?;
    let Some(role) = listed_roles.iter().find(|role| role.id == role_id).cloned() else {
        return Ok(None);
    };
    let everyone_id = Role::everyone_id(guild_id);
    let everyone = listed_roles
        .iter()
        .find(|candidate| candidate.id == everyone_id)
        .map(|candidate| candidate.permissions)
        .unwrap_or_else(Permissions::empty);
    let access = MemberAccess {
        guild_id,
        user_id: UserId::from_u64(0),
        base: everyone | role.permissions,
        role_ids: if role_id == everyone_id {
            Vec::new()
        } else {
            vec![role_id]
        },
        standing: Standing::Cleared,
    };
    let base = if access.base.contains(Permissions::ADMINISTRATOR) {
        Permissions::all()
    } else {
        access.base
    };
    let placed = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT id, parent_id FROM channels WHERE guild_id = ? ORDER BY position, id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let overwrites = guild_overwrites(pool, guild_id).await?;
    let of = |channel_id: ChannelId| -> Vec<ChannelOverwrite> {
        overwrites
            .iter()
            .filter(|overwrite| overwrite.channel_id == channel_id)
            .copied()
            .collect()
    };
    let channels = placed
        .into_iter()
        .map(|(id, parent_id)| {
            let channel_id = ChannelId::from_u64(id as u64);
            let inherited = parent_id
                .map(|parent| of(ChannelId::from_u64(parent as u64)))
                .unwrap_or_default();
            let scoped = layered_overwrites(channel_id, &inherited, &of(channel_id));
            (channel_id, effective_permissions(&access, false, &scoped))
        })
        .collect();
    Ok(Some(RolePreview {
        role,
        base,
        channels,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUILD: GuildId = GuildId::from_u64(1);
    const CHANNEL: ChannelId = ChannelId::from_u64(10);
    const MEMBER: UserId = UserId::from_u64(20);
    const MODERATORS: RoleId = RoleId::from_u64(30);
    const MUTED: RoleId = RoleId::from_u64(31);

    fn access(base: Permissions, role_ids: &[RoleId]) -> MemberAccess {
        MemberAccess {
            guild_id: GUILD,
            user_id: MEMBER,
            base,
            role_ids: role_ids.to_vec(),
            standing: Standing::Cleared,
        }
    }

    fn overwrite(
        target_id: Snowflake,
        target_kind: OverwriteTarget,
        allow: Permissions,
        deny: Permissions,
    ) -> ChannelOverwrite {
        ChannelOverwrite {
            channel_id: CHANNEL,
            target_id,
            target_kind,
            allow,
            deny,
        }
    }

    #[test]
    fn without_overwrites_the_guild_permissions_apply() {
        let base = Permissions::everyone_default();
        assert_eq!(effective_permissions(&access(base, &[]), false, &[]), base);
        assert!(effective_permissions(&access(Permissions::empty(), &[]), false, &[]).is_empty());
    }

    #[test]
    fn administrators_ignore_every_overwrite() {
        let denied = [overwrite(
            MEMBER,
            OverwriteTarget::Member,
            Permissions::empty(),
            Permissions::all(),
        )];
        let granted =
            effective_permissions(&access(Permissions::ADMINISTRATOR, &[]), false, &denied);
        assert_eq!(granted, Permissions::all());
    }

    #[test]
    fn an_adult_room_is_closed_to_a_protected_account_and_withheld_until_the_age_is_given() {
        for base in [Permissions::ADMINISTRATOR, Permissions::everyone_default()] {
            let standing = |standing| {
                channel_rights(
                    &MemberAccess {
                        standing,
                        ..access(base, &[])
                    },
                    true,
                    &[],
                )
            };
            let cleared = standing(Standing::Cleared);
            assert!(cleared.granted.contains(Permissions::VIEW_CHANNEL));
            assert_eq!(cleared.granted, cleared.listed);
            let waiting = standing(Standing::Unconfirmed);
            assert!(waiting.granted.is_empty());
            assert_eq!(waiting.listed, cleared.granted);
            let protected = standing(Standing::Protected);
            assert!(protected.granted.is_empty() && protected.listed.is_empty());
        }
        for standing in [Standing::Unconfirmed, Standing::Protected] {
            let plain = MemberAccess {
                standing,
                ..access(Permissions::everyone_default(), &[])
            };
            assert_eq!(
                effective_permissions(&plain, false, &[]),
                Permissions::everyone_default()
            );
        }
    }

    #[test]
    fn everyone_then_roles_then_member_overwrites_are_layered() {
        let base = Permissions::everyone_default();
        let listed = [
            overwrite(
                GUILD,
                OverwriteTarget::Role,
                Permissions::empty(),
                Permissions::SEND_MESSAGES | Permissions::ADD_REACTIONS,
            ),
            overwrite(
                MODERATORS,
                OverwriteTarget::Role,
                Permissions::SEND_MESSAGES | Permissions::MANAGE_MESSAGES,
                Permissions::empty(),
            ),
            overwrite(
                MUTED,
                OverwriteTarget::Role,
                Permissions::empty(),
                Permissions::SPEAK,
            ),
            overwrite(
                MEMBER,
                OverwriteTarget::Member,
                Permissions::ADD_REACTIONS,
                Permissions::MANAGE_MESSAGES,
            ),
        ];
        let plain = effective_permissions(&access(base, &[]), false, &listed[..3]);
        assert!(!plain.contains(Permissions::SEND_MESSAGES));
        assert!(!plain.contains(Permissions::ADD_REACTIONS));
        assert!(plain.contains(Permissions::SPEAK));

        let moderator = effective_permissions(&access(base, &[MODERATORS]), false, &listed[..3]);
        assert!(moderator.contains(Permissions::SEND_MESSAGES));
        assert!(moderator.contains(Permissions::MANAGE_MESSAGES));
        assert!(!moderator.contains(Permissions::ADD_REACTIONS));

        let both = effective_permissions(&access(base, &[MODERATORS, MUTED]), false, &listed);
        assert!(both.contains(Permissions::SEND_MESSAGES));
        assert!(!both.contains(Permissions::SPEAK));
        assert!(both.contains(Permissions::ADD_REACTIONS));
        assert!(!both.contains(Permissions::MANAGE_MESSAGES));
    }

    #[test]
    fn role_overwrites_of_other_roles_and_members_are_ignored() {
        let base = Permissions::everyone_default();
        let listed = [
            overwrite(
                MODERATORS,
                OverwriteTarget::Role,
                Permissions::MANAGE_MESSAGES,
                Permissions::empty(),
            ),
            overwrite(
                UserId::from_u64(99),
                OverwriteTarget::Member,
                Permissions::empty(),
                Permissions::SEND_MESSAGES,
            ),
            overwrite(
                MEMBER,
                OverwriteTarget::Role,
                Permissions::MANAGE_MESSAGES,
                Permissions::empty(),
            ),
        ];
        assert_eq!(
            effective_permissions(&access(base, &[]), false, &listed),
            base
        );
    }

    #[test]
    fn hidden_channels_grant_nothing_and_overwrites_never_escalate_guild_rights() {
        let base = Permissions::everyone_default();
        let hidden = [overwrite(
            GUILD,
            OverwriteTarget::Role,
            Permissions::empty(),
            Permissions::VIEW_CHANNEL,
        )];
        assert!(effective_permissions(&access(base, &[]), false, &hidden).is_empty());

        let escalation = [overwrite(
            MEMBER,
            OverwriteTarget::Member,
            Permissions::ADMINISTRATOR | Permissions::MANAGE_GUILD | Permissions::BAN_MEMBERS,
            Permissions::empty(),
        )];
        assert_eq!(
            effective_permissions(&access(base, &[]), false, &escalation),
            base
        );
    }

    #[test]
    fn category_overwrites_apply_first_and_the_channel_refines_them_per_target() {
        const CATEGORY: ChannelId = ChannelId::from_u64(9);
        let base = Permissions::everyone_default();
        let inherited = [
            ChannelOverwrite {
                channel_id: CATEGORY,
                ..overwrite(
                    GUILD,
                    OverwriteTarget::Role,
                    Permissions::empty(),
                    Permissions::VIEW_CHANNEL,
                )
            },
            ChannelOverwrite {
                channel_id: CATEGORY,
                ..overwrite(
                    MODERATORS,
                    OverwriteTarget::Role,
                    Permissions::VIEW_CHANNEL | Permissions::MANAGE_MESSAGES,
                    Permissions::empty(),
                )
            },
        ];
        let synced = layered_overwrites(CHANNEL, &inherited, &[]);
        assert_eq!(synced.len(), 2);
        assert!(synced.iter().all(|entry| entry.channel_id == CHANNEL));
        assert!(effective_permissions(&access(base, &[]), false, &synced).is_empty());
        let moderator = effective_permissions(&access(base, &[MODERATORS]), false, &synced);
        assert!(moderator.contains(Permissions::VIEW_CHANNEL | Permissions::MANAGE_MESSAGES));

        let own = [
            overwrite(
                MODERATORS,
                OverwriteTarget::Role,
                Permissions::empty(),
                Permissions::MANAGE_MESSAGES,
            ),
            overwrite(
                MUTED,
                OverwriteTarget::Role,
                Permissions::empty(),
                Permissions::SEND_MESSAGES,
            ),
        ];
        let refined = layered_overwrites(CHANNEL, &inherited, &own);
        assert_eq!(refined.len(), 3);
        let moderators = refined
            .iter()
            .find(|entry| entry.target_id == MODERATORS)
            .expect("merged entry");
        assert_eq!(moderators.allow, Permissions::VIEW_CHANNEL);
        assert_eq!(moderators.deny, Permissions::MANAGE_MESSAGES);
        let granted = effective_permissions(&access(base, &[MODERATORS, MUTED]), false, &refined);
        assert!(granted.contains(Permissions::VIEW_CHANNEL));
        assert!(!granted.contains(Permissions::MANAGE_MESSAGES));
        assert!(!granted.contains(Permissions::SEND_MESSAGES));

        let reopened = [overwrite(
            GUILD,
            OverwriteTarget::Role,
            Permissions::VIEW_CHANNEL,
            Permissions::empty(),
        )];
        let public = layered_overwrites(CHANNEL, &inherited, &reopened);
        assert!(effective_permissions(&access(base, &[]), false, &public)
            .contains(Permissions::VIEW_CHANNEL));

        let banned = [ChannelOverwrite {
            channel_id: CATEGORY,
            ..overwrite(
                MEMBER,
                OverwriteTarget::Member,
                Permissions::empty(),
                Permissions::VIEW_CHANNEL,
            )
        }];
        let still_banned = layered_overwrites(CHANNEL, &banned, &reopened);
        assert!(
            effective_permissions(&access(base, &[]), false, &still_banned).is_empty(),
            "a member refused by the category stays refused when the channel opens to everyone"
        );
        assert_eq!(layered_overwrites(CHANNEL, &[], &own), own);
    }
}
