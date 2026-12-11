use super::begin_immediate;
use rcord_proto::full_profile::{known_decoration, known_effect, known_nameplate, ProfileTheme};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::profile::GuildMemberProfile;
use sqlx::SqlitePool;

const COLUMNS: &str = "guild_id, user_id, nickname, guild_avatar_path, guild_bio, accent_color, theme_primary, theme_accent, avatar_decoration, profile_effect, nameplate";

type ProfileRow = (
    i64,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProfileChanges<'a> {
    pub nick: Option<Option<&'a str>>,
    pub bio: Option<Option<&'a str>>,
    pub accent_color: Option<Option<u32>>,
    pub theme: Option<Option<ProfileTheme>>,
    pub avatar_decoration: Option<Option<&'a str>>,
    pub profile_effect: Option<Option<&'a str>>,
    pub nameplate: Option<Option<&'a str>>,
}

fn map_profile(row: ProfileRow) -> GuildMemberProfile {
    let (
        guild_id,
        user_id,
        nick,
        avatar_url,
        bio,
        accent_color,
        primary,
        accent,
        decoration,
        effect,
        nameplate,
    ) = row;
    GuildMemberProfile {
        guild_id: GuildId::from_u64(guild_id as u64),
        user_id: UserId::from_u64(user_id as u64),
        nick,
        avatar_url,
        bio,
        accent_color: accent_color.and_then(|value| u32::try_from(value).ok()),
        theme: super::users::stored_theme(primary, accent),
        avatar_decoration: known_decoration(decoration),
        profile_effect: known_effect(effect),
        nameplate: known_nameplate(nameplate),
        entrance_sound: None,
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
                OR guild_bio IS NOT NULL OR accent_color IS NOT NULL
                OR theme_primary IS NOT NULL OR avatar_decoration IS NOT NULL
                OR profile_effect IS NOT NULL OR nameplate IS NOT NULL)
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
             accent_color = CASE WHEN ? THEN ? ELSE accent_color END,
             theme_primary = CASE WHEN ? THEN ? ELSE theme_primary END,
             theme_accent = CASE WHEN ? THEN ? ELSE theme_accent END,
             avatar_decoration = CASE WHEN ? THEN ? ELSE avatar_decoration END,
             profile_effect = CASE WHEN ? THEN ? ELSE profile_effect END,
             nameplate = CASE WHEN ? THEN ? ELSE nameplate END
         WHERE guild_id = ? AND user_id = ?
         RETURNING {COLUMNS}"
    ))
    .bind(changes.nick.is_some())
    .bind(changes.nick.flatten())
    .bind(changes.bio.is_some())
    .bind(changes.bio.flatten())
    .bind(changes.accent_color.is_some())
    .bind(changes.accent_color.flatten().map(i64::from))
    .bind(changes.theme.is_some())
    .bind(
        changes
            .theme
            .flatten()
            .map(|theme| i64::from(theme.primary)),
    )
    .bind(changes.theme.is_some())
    .bind(changes.theme.flatten().map(|theme| i64::from(theme.accent)))
    .bind(changes.avatar_decoration.is_some())
    .bind(changes.avatar_decoration.flatten())
    .bind(changes.profile_effect.is_some())
    .bind(changes.profile_effect.flatten())
    .bind(changes.nameplate.is_some())
    .bind(changes.nameplate.flatten())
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
