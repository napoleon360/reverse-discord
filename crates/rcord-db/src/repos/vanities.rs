use super::begin_immediate;
use rcord_proto::ids::GuildId;
use rcord_proto::vanity::{GuildVanity, HeldVanity, VANITY_HELD_MAX, VANITY_HOLD_DAYS};
use sqlx::{SqliteConnection, SqlitePool};

const DAY_SECS: i64 = 86_400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    Kept,
    Claimed { previous: Option<String> },
    Taken,
    Hoarding(i64),
}

pub async fn of_guild(pool: &SqlitePool, guild_id: GuildId, now: i64) -> sqlx::Result<GuildVanity> {
    let rows = sqlx::query_as::<_, (String, bool, i64, Option<i64>)>(
        "SELECT slug, active, uses, held_until FROM guild_vanities
         WHERE guild_id = ? AND (active = 1 OR held_until > ?)
         ORDER BY active DESC, held_until DESC, slug",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(now)
    .fetch_all(pool)
    .await?;
    let mut vanity = GuildVanity {
        guild_id,
        ..GuildVanity::default()
    };
    for (slug, active, uses, held_until) in rows {
        if active {
            vanity.slug = Some(slug);
            vanity.uses = uses;
        } else {
            vanity.held.push(HeldVanity {
                slug,
                until: held_until.unwrap_or(now),
            });
        }
    }
    Ok(vanity)
}

async fn hoarding_until(
    connection: &mut SqliteConnection,
    guild: i64,
) -> sqlx::Result<Option<i64>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT held_until FROM guild_vanities WHERE guild_id = ? AND active = 0
         ORDER BY held_until DESC LIMIT 1 OFFSET ?",
    )
    .bind(guild)
    .bind(VANITY_HELD_MAX - 1)
    .fetch_optional(connection)
    .await?;
    Ok(row.map(|(until,)| until))
}

pub async fn claim(
    pool: &SqlitePool,
    guild_id: GuildId,
    slug: &str,
    now: i64,
) -> sqlx::Result<Claim> {
    let guild = guild_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("DELETE FROM guild_vanities WHERE active = 0 AND held_until <= ?")
        .bind(now)
        .execute(&mut *tx)
        .await?;
    let known = sqlx::query_as::<_, (Option<i64>, bool)>(
        "SELECT guild_id, active FROM guild_vanities WHERE slug = ?",
    )
    .bind(slug)
    .fetch_optional(&mut *tx)
    .await?;
    match known {
        Some((Some(owner), true)) if owner == guild => {
            tx.rollback().await?;
            return Ok(Claim::Kept);
        }
        Some((Some(owner), false)) if owner == guild => {}
        Some(_) => {
            tx.rollback().await?;
            return Ok(Claim::Taken);
        }
        None => {
            if let Some(until) = hoarding_until(&mut tx, guild).await? {
                tx.rollback().await?;
                return Ok(Claim::Hoarding(until));
            }
        }
    }
    let met = sqlx::query_as::<_, (i64,)>("SELECT 1 FROM invites WHERE lower(code) = ? LIMIT 1")
        .bind(slug)
        .fetch_optional(&mut *tx)
        .await?;
    if met.is_some() {
        tx.rollback().await?;
        return Ok(Claim::Taken);
    }
    let previous = sqlx::query_as::<_, (String,)>(
        "UPDATE guild_vanities SET active = 0, held_until = ?
         WHERE guild_id = ? AND active = 1 RETURNING slug",
    )
    .bind(now.saturating_add(VANITY_HOLD_DAYS * DAY_SECS))
    .bind(guild)
    .fetch_optional(&mut *tx)
    .await?
    .map(|(slug,)| slug);
    sqlx::query(
        "INSERT INTO guild_vanities (slug, guild_id, active, created_at) VALUES (?, ?, 1, ?)
         ON CONFLICT (slug) DO UPDATE SET active = 1, held_until = NULL",
    )
    .bind(slug)
    .bind(guild)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Claim::Claimed { previous })
}

pub async fn close(pool: &SqlitePool, guild_id: GuildId, now: i64) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (String,)>(
        "UPDATE guild_vanities SET active = 0, held_until = ?
         WHERE guild_id = ? AND active = 1 RETURNING slug",
    )
    .bind(now.saturating_add(VANITY_HOLD_DAYS * DAY_SECS))
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(slug,)| slug))
}

pub async fn purge(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let released = sqlx::query("DELETE FROM guild_vanities WHERE active = 0 AND held_until <= ?")
        .bind(now)
        .execute(pool)
        .await?;
    Ok(released.rows_affected())
}
