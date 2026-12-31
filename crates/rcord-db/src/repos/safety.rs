use super::{begin_immediate, id_list};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::oauth::OauthScopes;
use rcord_proto::safety::{SafetySettings, SensitiveMedia, FAMILY_REQUEST_TTL_SECS};
use sqlx::{SqliteExecutor, SqlitePool};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Standing {
    #[default]
    Cleared,
    Unconfirmed,
    Protected,
}

impl Standing {
    pub const fn of(robot: bool, protected: bool, confirmed: bool) -> Self {
        if robot {
            Self::Cleared
        } else if protected {
            Self::Protected
        } else if confirmed {
            Self::Cleared
        } else {
            Self::Unconfirmed
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    Unknown,
    Unchanged,
    Changed,
    Locked,
    Parent,
}

pub async fn standings<'c>(
    executor: impl SqliteExecutor<'c>,
    users: &[UserId],
) -> sqlx::Result<Vec<(UserId, Standing)>> {
    let rows = sqlx::query_as::<_, (i64, bool, bool, bool)>(
        "SELECT u.id, u.is_bot = 1 OR u.is_system = 1, COALESCE(s.protected, 0) = 1,
                s.age_confirmed_at IS NOT NULL
         FROM users u LEFT JOIN account_safety s ON s.user_id = u.id
         WHERE u.id IN (SELECT value FROM json_each(?))",
    )
    .bind(id_list(users))
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, robot, protected, confirmed)| {
            (
                UserId::from_u64(id as u64),
                Standing::of(robot, protected, confirmed),
            )
        })
        .collect())
}

pub async fn standing<'c>(
    executor: impl SqliteExecutor<'c>,
    user_id: UserId,
) -> sqlx::Result<Standing> {
    Ok(standings(executor, &[user_id])
        .await?
        .pop()
        .map_or(Standing::Unconfirmed, |(_, standing)| standing))
}

pub async fn is_protected<'c>(
    executor: impl SqliteExecutor<'c>,
    user_id: UserId,
) -> sqlx::Result<bool> {
    Ok(standing(executor, user_id).await? == Standing::Protected)
}

pub async fn settings(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<SafetySettings> {
    let (protected, confirmed, media, parents, locked) =
        sqlx::query_as::<_, (bool, bool, String, i64, bool)>(
            "SELECT COALESCE((SELECT protected FROM account_safety WHERE user_id = ?1), 0),
                    EXISTS (SELECT 1 FROM account_safety
                            WHERE user_id = ?1 AND age_confirmed_at IS NOT NULL),
                    COALESCE((SELECT sensitive_media FROM account_safety WHERE user_id = ?1), 'flagged'),
                    (SELECT COUNT(*) FROM family_links
                     WHERE youth_id = ?1 AND accepted_at IS NOT NULL),
                    EXISTS (SELECT 1 FROM family_links WHERE youth_id = ?1 AND locked = 1)",
        )
        .bind(user_id.as_u64() as i64)
        .fetch_one(pool)
        .await?;
    Ok(SafetySettings {
        protected,
        age_confirmed: confirmed,
        sensitive_media: SensitiveMedia::parse(&media)
            .unwrap_or_default()
            .sheltered(protected),
        locked,
        linked_parents: u32::try_from(parents).unwrap_or(u32::MAX),
    })
}

pub(super) async fn protect_new_account<'c>(
    executor: impl SqliteExecutor<'c>,
    user_id: UserId,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO account_safety (user_id, protected) VALUES (?, 1)")
        .bind(user_id.as_u64() as i64)
        .execute(executor)
        .await?;
    Ok(())
}

pub async fn set_protected(
    pool: &SqlitePool,
    user_id: UserId,
    wanted: bool,
) -> sqlx::Result<Protection> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let known = sqlx::query_as::<_, (bool, bool, bool)>(
        "SELECT COALESCE((SELECT protected FROM account_safety WHERE user_id = ?1), 0),
                EXISTS (SELECT 1 FROM family_links WHERE youth_id = ?1 AND locked = 1),
                EXISTS (SELECT 1 FROM family_links WHERE parent_id = ?1
                        AND (accepted_at IS NOT NULL OR created_at > unixepoch() - ?2))
         FROM users WHERE id = ?1 AND is_bot = 0 AND is_system = 0 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(FAMILY_REQUEST_TTL_SECS)
    .fetch_optional(&mut *tx)
    .await?;
    let outcome = match known {
        None => Protection::Unknown,
        Some((held, _, _)) if held == wanted => Protection::Unchanged,
        Some((_, true, _)) if !wanted => Protection::Locked,
        Some((_, _, true)) if wanted => Protection::Parent,
        Some(_) => Protection::Changed,
    };
    if outcome != Protection::Changed {
        tx.rollback().await?;
        return Ok(outcome);
    }
    if wanted {
        sqlx::query("DELETE FROM oauth_grants WHERE user_id = ? AND (scopes & ?) <> 0")
            .bind(id)
            .bind(OauthScopes::SHELTERED.bits())
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "INSERT INTO account_safety (user_id, protected) VALUES (?1, ?2)
         ON CONFLICT (user_id) DO UPDATE SET protected = excluded.protected, age_confirmed_at = NULL",
    )
    .bind(id)
    .bind(wanted)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(outcome)
}

pub async fn set_age_confirmed(
    pool: &SqlitePool,
    user_id: UserId,
    confirmed: bool,
    now: i64,
) -> sqlx::Result<bool> {
    let stored = sqlx::query(
        "INSERT INTO account_safety (user_id, age_confirmed_at) VALUES (?1, ?2)
         ON CONFLICT (user_id) DO UPDATE SET age_confirmed_at = excluded.age_confirmed_at
         WHERE account_safety.protected = 0",
    )
    .bind(user_id.as_u64() as i64)
    .bind(confirmed.then_some(now))
    .execute(pool)
    .await?;
    Ok(stored.rows_affected() == 1)
}

pub async fn set_sensitive_media(
    pool: &SqlitePool,
    user_id: UserId,
    media: SensitiveMedia,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO account_safety (user_id, sensitive_media) VALUES (?1, ?2)
         ON CONFLICT (user_id) DO UPDATE SET sensitive_media = excluded.sensitive_media",
    )
    .bind(user_id.as_u64() as i64)
    .bind(media.as_str())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn guilds_with_adult_rooms(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<GuildId>> {
    let rows = sqlx::query_scalar::<_, i64>(
        "SELECT DISTINCT c.guild_id FROM guild_members m
         JOIN channels c ON c.guild_id = m.guild_id AND c.nsfw = 1
         WHERE m.user_id = ? ORDER BY c.guild_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|guild_id| GuildId::from_u64(guild_id as u64))
        .collect())
}

pub async fn adult_among(
    pool: &SqlitePool,
    rooms: &[ChannelId],
) -> sqlx::Result<HashSet<ChannelId>> {
    let rows = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM channels WHERE nsfw = 1 AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(id_list(rooms))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|id| ChannelId::from_u64(id as u64))
        .collect())
}

pub async fn shut_rooms(
    pool: &SqlitePool,
    user_id: UserId,
    rooms: &[ChannelId],
) -> sqlx::Result<HashSet<ChannelId>> {
    if is_protected(pool, user_id).await? {
        adult_among(pool, rooms).await
    } else {
        Ok(HashSet::new())
    }
}

pub async fn protected_members(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT m.user_id FROM guild_members m
         JOIN account_safety s ON s.user_id = m.user_id AND s.protected = 1
         WHERE m.guild_id = ? ORDER BY m.user_id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}
