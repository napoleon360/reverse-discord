use super::admission::{self, Entry};
use super::users::{map_user, UserRow};
use super::{attachments, begin_immediate, channels, erasing, roles, screening};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::{Channel, Guild, Role, User};
use rcord_proto::Permissions;
use sqlx::SqlitePool;
use std::collections::HashMap;

type GuildRow = (i64, String, i64, Option<String>, Option<String>, i64, i64);
type PermissionRow = (i64, Option<i64>, Option<i64>, Option<i64>);

fn map_guild(row: GuildRow) -> Guild {
    let (id, name, owner_id, icon_url, banner_url, summaries_enabled, summaries_adult_rooms) = row;
    Guild {
        id: GuildId::from_u64(id as u64),
        name,
        owner_id: UserId::from_u64(owner_id as u64),
        icon_url,
        banner_url,
        summaries_enabled: summaries_enabled != 0,
        summaries_adult_rooms: summaries_enabled != 0 && summaries_adult_rooms != 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuildMedia {
    Icon,
    Banner,
}

impl GuildMedia {
    const fn column(self) -> &'static str {
        match self {
            Self::Icon => "icon_path",
            Self::Banner => "banner_path",
        }
    }
}

pub async fn create(pool: &SqlitePool, guild: &Guild, defaults: &[Channel]) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("INSERT INTO guilds (id, name, owner_id, icon_path) VALUES (?, ?, ?, ?)")
        .bind(guild.id.as_u64() as i64)
        .bind(&guild.name)
        .bind(guild.owner_id.as_u64() as i64)
        .bind(&guild.icon_url)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO guild_members (guild_id, user_id) VALUES (?, ?)")
        .bind(guild.id.as_u64() as i64)
        .bind(guild.owner_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    roles::insert_with(&mut *tx, &Role::everyone(guild.id)).await?;
    for channel in defaults {
        channels::insert_with(&mut *tx, channel).await?;
    }
    tx.commit().await
}

pub async fn add_member(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Entry> {
    let mut connection = pool.acquire().await?;
    admission::admit(&mut connection, guild_id, user_id).await
}

pub async fn get(pool: &SqlitePool, id: GuildId) -> sqlx::Result<Option<Guild>> {
    let row = sqlx::query_as::<_, GuildRow>(
        "SELECT id, name, owner_id, icon_path, banner_path, summaries_enabled,
             COALESCE((SELECT a.adult_rooms FROM guild_summary_settings a
                       WHERE a.guild_id = guilds.id), 0) FROM guilds
         WHERE id = ? AND id <> 0",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_guild))
}

pub async fn list_for_user(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<Guild>> {
    let rows = sqlx::query_as::<_, GuildRow>(
        "SELECT g.id, g.name, g.owner_id, g.icon_path, g.banner_path, g.summaries_enabled,
             COALESCE((SELECT a.adult_rooms FROM guild_summary_settings a
                       WHERE a.guild_id = g.id), 0)
         FROM guilds g
         JOIN guild_members m ON m.guild_id = g.id
         WHERE m.user_id = ?
         ORDER BY g.id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_guild).collect())
}

pub async fn update(
    pool: &SqlitePool,
    id: GuildId,
    name: Option<&str>,
    icon_url: Option<Option<&str>>,
) -> sqlx::Result<Option<Guild>> {
    let row = sqlx::query_as::<_, GuildRow>(
        "UPDATE guilds SET
             name = COALESCE(?, name),
             icon_path = CASE WHEN ? THEN ? ELSE icon_path END
         WHERE id = ?
         RETURNING id, name, owner_id, icon_path, banner_path, summaries_enabled,
             COALESCE((SELECT a.adult_rooms FROM guild_summary_settings a
                       WHERE a.guild_id = guilds.id), 0)",
    )
    .bind(name)
    .bind(icon_url.is_some())
    .bind(icon_url.flatten())
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_guild))
}

pub async fn replace_media(
    pool: &SqlitePool,
    id: GuildId,
    media: GuildMedia,
    path: Option<&str>,
) -> sqlx::Result<Option<(Option<String>, Guild)>> {
    let column = media.column();
    let mut tx = begin_immediate(pool).await?;
    let previous = sqlx::query_as::<_, (Option<String>,)>(&format!(
        "SELECT {column} FROM guilds WHERE id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((previous,)) = previous else {
        tx.rollback().await?;
        return Ok(None);
    };
    let row = sqlx::query_as::<_, GuildRow>(&format!(
        "UPDATE guilds SET {column} = ? WHERE id = ?
         RETURNING id, name, owner_id, icon_path, banner_path, summaries_enabled,
             COALESCE((SELECT a.adult_rooms FROM guild_summary_settings a
                       WHERE a.guild_id = guilds.id), 0)"
    ))
    .bind(path)
    .bind(id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some((previous, map_guild(row))))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transferred {
    pub guild: Guild,
    pub released: bool,
}

pub async fn transfer_ownership(
    pool: &SqlitePool,
    id: GuildId,
    owner_id: UserId,
    successor_id: UserId,
) -> sqlx::Result<Option<Transferred>> {
    let mut tx = begin_immediate(pool).await?;
    let row = sqlx::query_as::<_, GuildRow>(
        "UPDATE guilds SET owner_id = ?1
         WHERE id = ?2 AND owner_id = ?3
           AND EXISTS (
               SELECT 1 FROM guild_members m WHERE m.guild_id = guilds.id AND m.user_id = ?4
           )
           AND NOT EXISTS (
               SELECT 1 FROM guild_bans b WHERE b.guild_id = guilds.id AND b.user_id = ?4
           )
         RETURNING id, name, owner_id, icon_path, banner_path, summaries_enabled,
             COALESCE((SELECT a.adult_rooms FROM guild_summary_settings a
                       WHERE a.guild_id = guilds.id), 0)",
    )
    .bind(successor_id.as_u64() as i64)
    .bind(id.as_u64() as i64)
    .bind(owner_id.as_u64() as i64)
    .bind(successor_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Ok(None);
    };
    let released = screening::release(&mut *tx, id, successor_id).await?;
    tx.commit().await?;
    Ok(Some(Transferred {
        guild: map_guild(row),
        released,
    }))
}

pub async fn delete(pool: &SqlitePool, id: GuildId) -> sqlx::Result<Option<Vec<String>>> {
    if id.as_u64() as i64 == erasing::NOWHERE {
        return Ok(None);
    }
    let mut tx = begin_immediate(pool).await?;
    let rooms = "SELECT id FROM channels WHERE guild_id = ?";
    if erasing::is_heavy(&mut tx, rooms, id.as_u64() as i64).await? {
        let written: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM channels c WHERE guild_id = ?
             AND EXISTS (SELECT 1 FROM messages m WHERE m.channel_id = c.id)",
        )
        .bind(id.as_u64() as i64)
        .fetch_all(&mut *tx)
        .await?;
        erasing::set_aside(&mut tx, &written).await?;
    }
    let stored = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT a.stored_name, a.thumb_path
         FROM attachments a
         JOIN messages m ON m.id = a.message_id
         JOIN channels c ON c.id = m.channel_id
         WHERE c.guild_id = ?
         ORDER BY a.id",
    )
    .bind(id.as_u64() as i64)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM messages WHERE channel_id IN (SELECT id FROM channels WHERE guild_id = ?)",
    )
    .bind(id.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    let deleted = sqlx::query("DELETE FROM guilds WHERE id = ?")
        .bind(id.as_u64() as i64)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 1;
    if deleted {
        tx.commit().await?;
        Ok(Some(attachments::flatten_names(stored)))
    } else {
        tx.rollback().await?;
        Ok(None)
    }
}

pub async fn remove_member(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let removed = sqlx::query(
        "DELETE FROM guild_members
         WHERE guild_id = ? AND user_id = ?
           AND user_id <> (SELECT owner_id FROM guilds WHERE id = ?)",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if removed {
        sqlx::query(
            "DELETE FROM channel_overwrites
             WHERE target_kind = 'member' AND target_id = ?
               AND channel_id IN (SELECT id FROM channels WHERE guild_id = ?)",
        )
        .bind(user_id.as_u64() as i64)
        .bind(guild_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM channel_read_states
             WHERE user_id = ?
               AND channel_id IN (SELECT id FROM channels WHERE guild_id = ?)",
        )
        .bind(user_id.as_u64() as i64)
        .bind(guild_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM guild_event_rsvps
             WHERE user_id = ?
               AND event_id IN (SELECT id FROM guild_events WHERE guild_id = ?)",
        )
        .bind(user_id.as_u64() as i64)
        .bind(guild_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    } else {
        tx.rollback().await?;
    }
    Ok(removed)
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
    let rows = sqlx::query_as::<_, PermissionRow>(
        "SELECT g.owner_id, m.user_id, e.permissions, r.permissions
         FROM guilds g
         LEFT JOIN roles e ON e.id = g.id AND e.guild_id = g.id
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

pub async fn permissions_everywhere(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<HashMap<GuildId, Permissions>> {
    let rows = sqlx::query_as::<_, (i64, i64, i64, Option<i64>, Option<i64>)>(
        "SELECT g.id, g.owner_id, m.user_id, e.permissions, r.permissions
         FROM guild_members m
         JOIN guilds g ON g.id = m.guild_id
         LEFT JOIN roles e ON e.id = g.id AND e.guild_id = g.id
         LEFT JOIN member_roles mr ON mr.guild_id = m.guild_id AND mr.user_id = m.user_id
         LEFT JOIN roles r ON r.id = mr.role_id AND r.guild_id = mr.guild_id
         WHERE m.user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let mut held: HashMap<GuildId, Vec<PermissionRow>> = HashMap::new();
    for (guild_id, owner_id, member, everyone_bits, role_bits) in rows {
        held.entry(GuildId::from_u64(guild_id as u64))
            .or_default()
            .push((owner_id, Some(member), everyone_bits, role_bits));
    }
    Ok(held
        .into_iter()
        .map(|(guild_id, rows)| (guild_id, resolve_permissions(user_id, &rows)))
        .collect())
}

pub async fn list_members(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<User>> {
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.is_bot + 2 * u.is_official, u.is_system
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

pub async fn nickname(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<Option<String>>> {
    sqlx::query_scalar("SELECT nickname FROM guild_members WHERE guild_id = ? AND user_id = ?")
        .bind(guild_id.as_u64() as i64)
        .bind(user_id.as_u64() as i64)
        .fetch_optional(pool)
        .await
}

pub async fn joined_at(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar::<_, i64>(
        "SELECT CAST(strftime('%s', joined_at) AS INTEGER) FROM guild_members
         WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await
}

pub async fn member_ids(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>("SELECT user_id FROM guild_members WHERE guild_id = ?")
        .bind(guild_id.as_u64() as i64)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(user_id,)| UserId::from_u64(user_id as u64))
        .collect())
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

pub async fn members_with(
    pool: &SqlitePool,
    guild_id: GuildId,
    required: Permissions,
) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64, i64, Option<i64>, Option<i64>)>(
        "SELECT m.user_id, g.owner_id, e.permissions, r.permissions
         FROM guild_members m
         JOIN guilds g ON g.id = m.guild_id
         LEFT JOIN roles e ON e.id = g.id AND e.guild_id = g.id
         LEFT JOIN member_roles mr ON mr.guild_id = m.guild_id AND mr.user_id = m.user_id
         LEFT JOIN roles r ON r.id = mr.role_id AND r.guild_id = mr.guild_id
         WHERE m.guild_id = ?
         ORDER BY m.user_id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let mut granted: Vec<(UserId, Vec<PermissionRow>)> = Vec::new();
    for (user_id, owner_id, everyone_bits, role_bits) in rows {
        let member = UserId::from_u64(user_id as u64);
        let row = (owner_id, Some(user_id), everyone_bits, role_bits);
        match granted.last_mut() {
            Some((known, listed)) if *known == member => listed.push(row),
            _ => granted.push((member, vec![row])),
        }
    }
    Ok(granted
        .into_iter()
        .filter(|(member, listed)| resolve_permissions(*member, listed).grants(required))
        .map(|(member, _)| member)
        .collect())
}

fn resolve_permissions(user_id: UserId, rows: &[PermissionRow]) -> Permissions {
    let Some(&(owner_id, membership, everyone_bits, _)) = rows.first() else {
        return Permissions::empty();
    };
    if owner_id as u64 == user_id.as_u64() {
        return Permissions::ADMINISTRATOR;
    }
    if membership.is_none() {
        return Permissions::empty();
    }
    let base = everyone_bits.unwrap_or_default() as u64;
    let bits = rows
        .iter()
        .filter_map(|&(_, _, _, role_bits)| role_bits)
        .fold(base, |bits, role_bits| bits | role_bits as u64);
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

    fn everyone_bits() -> Option<i64> {
        Some(Permissions::everyone_default().bits() as i64)
    }

    fn role_row(bits: u64) -> PermissionRow {
        (OWNER, Some(MEMBER), everyone_bits(), Some(bits as i64))
    }

    #[test]
    fn unknown_guild_and_non_member_have_no_permissions() {
        assert!(resolve_permissions(member(), &[]).is_empty());
        assert!(resolve_permissions(member(), &[(OWNER, None, everyone_bits(), None)]).is_empty());
    }

    #[test]
    fn owner_is_administrator() {
        let owner = UserId::from_u64(OWNER as u64);
        let permissions = resolve_permissions(owner, &[(OWNER, Some(OWNER), Some(0), None)]);
        assert_eq!(permissions, Permissions::ADMINISTRATOR);
        assert!(permissions.grants(Permissions::MANAGE_CHANNELS));
    }

    #[test]
    fn member_gets_the_everyone_role_plus_role_bits() {
        let plain = resolve_permissions(member(), &[(OWNER, Some(MEMBER), everyone_bits(), None)]);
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

    #[test]
    fn the_everyone_role_is_the_only_source_of_default_permissions() {
        let restricted = Permissions::VIEW_CHANNEL.bits() as i64;
        let read_only =
            resolve_permissions(member(), &[(OWNER, Some(MEMBER), Some(restricted), None)]);
        assert_eq!(read_only, Permissions::VIEW_CHANNEL);
        assert!(!read_only.grants(Permissions::SEND_MESSAGES));

        let widened = (Permissions::everyone_default() | Permissions::MANAGE_GUILD).bits() as i64;
        let managers = resolve_permissions(member(), &[(OWNER, Some(MEMBER), Some(widened), None)]);
        assert!(managers.grants(Permissions::MANAGE_GUILD));

        let missing = resolve_permissions(member(), &[(OWNER, Some(MEMBER), None, None)]);
        assert!(missing.is_empty());
        let with_role = resolve_permissions(
            member(),
            &[(
                OWNER,
                Some(MEMBER),
                Some(0),
                Some(Permissions::SPEAK.bits() as i64),
            )],
        );
        assert_eq!(with_role, Permissions::SPEAK);
    }
}
