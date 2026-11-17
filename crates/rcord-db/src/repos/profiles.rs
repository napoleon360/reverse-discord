use super::begin_immediate;
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::profile::GuildMemberProfile;
use sqlx::SqlitePool;

const COLUMNS: &str = "guild_id, user_id, nickname, guild_avatar_path, guild_bio, accent_color";

type ProfileRow = (
    i64,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProfileChanges<'a> {
    pub nick: Option<Option<&'a str>>,
    pub bio: Option<Option<&'a str>>,
    pub accent_color: Option<Option<u32>>,
}

fn map_profile(row: ProfileRow) -> GuildMemberProfile {
    let (guild_id, user_id, nick, avatar_url, bio, accent_color) = row;
    GuildMemberProfile {
        guild_id: GuildId::from_u64(guild_id as u64),
        user_id: UserId::from_u64(user_id as u64),
        nick,
        avatar_url,
        bio,
        accent_color: accent_color.and_then(|value| u32::try_from(value).ok()),
    }
}

pub async fn get(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<GuildMemberProfile>> {
    let row = sqlx::query_as::<_, ProfileRow>(&format!(
        "SELECT {COLUMNS} FROM guild_members WHERE guild_id = ? AND user_id = ?"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_profile))
}

pub async fn list(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<GuildMemberProfile>> {
    let rows = sqlx::query_as::<_, ProfileRow>(&format!(
        "SELECT {COLUMNS} FROM guild_members
         WHERE guild_id = ?
           AND (nickname IS NOT NULL OR guild_avatar_path IS NOT NULL
                OR guild_bio IS NOT NULL OR accent_color IS NOT NULL)
         ORDER BY user_id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_profile).collect())
}

pub async fn update(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    changes: ProfileChanges<'_>,
) -> sqlx::Result<Option<GuildMemberProfile>> {
    let row = sqlx::query_as::<_, ProfileRow>(&format!(
        "UPDATE guild_members SET
             nickname = CASE WHEN ? THEN ? ELSE nickname END,
             guild_bio = CASE WHEN ? THEN ? ELSE guild_bio END,
             accent_color = CASE WHEN ? THEN ? ELSE accent_color END
         WHERE guild_id = ? AND user_id = ?
         RETURNING {COLUMNS}"
    ))
    .bind(changes.nick.is_some())
    .bind(changes.nick.flatten())
    .bind(changes.bio.is_some())
    .bind(changes.bio.flatten())
    .bind(changes.accent_color.is_some())
    .bind(changes.accent_color.flatten().map(i64::from))
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_profile))
}

pub async fn replace_avatar(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    path: Option<&str>,
) -> sqlx::Result<Option<(Option<String>, GuildMemberProfile)>> {
    let mut tx = begin_immediate(pool).await?;
    let previous = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT guild_avatar_path FROM guild_members WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((previous,)) = previous else {
        tx.rollback().await?;
        return Ok(None);
    };
    let row = sqlx::query_as::<_, ProfileRow>(&format!(
        "UPDATE guild_members SET guild_avatar_path = ?
         WHERE guild_id = ? AND user_id = ?
         RETURNING {COLUMNS}"
    ))
    .bind(path)
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some((previous, map_profile(row))))
}
