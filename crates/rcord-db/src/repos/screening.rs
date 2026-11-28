use super::begin_immediate;
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::screening::UpdateScreeningRequest;
use sqlx::{Executor, Sqlite, SqlitePool};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredScreening {
    pub enabled: bool,
    pub description: String,
    pub rules: Vec<String>,
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub screening: StoredScreening,
    pub released: Vec<UserId>,
}

pub async fn get(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<StoredScreening> {
    let row = sqlx::query_as::<_, (i64, String, String, i64)>(
        "SELECT enabled, description, rules_json, updated_at FROM guild_screening WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row
        .map(
            |(enabled, description, rules, updated_at)| StoredScreening {
                enabled: enabled != 0,
                description,
                rules: serde_json::from_str(&rules).unwrap_or_default(),
                updated_at: Some(updated_at),
            },
        )
        .unwrap_or_default())
}

pub async fn save(
    pool: &SqlitePool,
    guild_id: GuildId,
    request: &UpdateScreeningRequest,
    now: i64,
) -> sqlx::Result<Saved> {
    let rules = serde_json::to_string(&request.rules).unwrap_or_else(|_| "[]".into());
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "INSERT INTO guild_screening (guild_id, enabled, description, rules_json, updated_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (guild_id) DO UPDATE SET
             enabled = excluded.enabled,
             description = excluded.description,
             rules_json = excluded.rules_json,
             updated_at = excluded.updated_at",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(i64::from(request.enabled))
    .bind(&request.description)
    .bind(&rules)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let released = if request.enabled {
        Vec::new()
    } else {
        sqlx::query_as::<_, (i64,)>(
            "DELETE FROM guild_screening_pending WHERE guild_id = ? RETURNING user_id",
        )
        .bind(guild_id.as_u64() as i64)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|(user_id,)| UserId::from_u64(user_id as u64))
        .collect()
    };
    tx.commit().await?;
    Ok(Saved {
        screening: StoredScreening {
            enabled: request.enabled,
            description: request.description.clone(),
            rules: request.rules.clone(),
            updated_at: Some(now),
        },
        released,
    })
}

pub async fn is_pending(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM guild_screening_pending p
         JOIN guilds g ON g.id = p.guild_id
         WHERE p.guild_id = ? AND p.user_id = ? AND g.owner_id <> p.user_id",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

pub(crate) async fn release<'e, E>(
    executor: E,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<bool>
where
    E: Executor<'e, Database = Sqlite>,
{
    let removed =
        sqlx::query("DELETE FROM guild_screening_pending WHERE guild_id = ? AND user_id = ?")
            .bind(guild_id.as_u64() as i64)
            .bind(user_id.as_u64() as i64)
            .execute(executor)
            .await?;
    Ok(removed.rows_affected() == 1)
}

pub async fn accept(pool: &SqlitePool, guild_id: GuildId, user_id: UserId) -> sqlx::Result<bool> {
    release(pool, guild_id, user_id).await
}

pub async fn pending_guilds(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<GuildId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT p.guild_id FROM guild_screening_pending p
         JOIN guilds g ON g.id = p.guild_id
         WHERE p.user_id = ? AND g.owner_id <> p.user_id
         ORDER BY p.guild_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild_id,)| GuildId::from_u64(guild_id as u64))
        .collect())
}
