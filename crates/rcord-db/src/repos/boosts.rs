use super::begin_immediate;
use rcord_proto::boosts::{BoostLimits, BoostPolicy, ExportedBoost, OwnBoosts, BOOST_REST_SECS};
use rcord_proto::ids::{GuildId, UserId};
use sqlx::{SqliteConnection, SqlitePool};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Kept,
    Placed { before: u32 },
    Unknown,
    TooYoung(i64),
    NoneLeft(Option<i64>),
}

fn small(value: i64) -> u32 {
    u32::try_from(value).unwrap_or_default()
}

pub async fn count(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<u32> {
    let held: i64 =
        sqlx::query_scalar("SELECT COALESCE(SUM(slots), 0) FROM guild_boosts WHERE guild_id = ?")
            .bind(guild_id.as_u64() as i64)
            .fetch_one(pool)
            .await?;
    Ok(small(held))
}

pub async fn supports(pool: &SqlitePool, guild_id: GuildId, user_id: UserId) -> sqlx::Result<bool> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM guild_boosts WHERE guild_id = ? AND user_id = ?")
            .bind(guild_id.as_u64() as i64)
            .bind(user_id.as_u64() as i64)
            .fetch_optional(pool)
            .await?;
    Ok(found.is_some())
}

pub async fn supported_by(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<GuildId>> {
    let rows: Vec<i64> =
        sqlx::query_scalar("SELECT guild_id FROM guild_boosts WHERE user_id = ? ORDER BY guild_id")
            .bind(user_id.as_u64() as i64)
            .fetch_all(pool)
            .await?;
    Ok(rows
        .into_iter()
        .map(|id| GuildId::from_u64(id as u64))
        .collect())
}

pub async fn used(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<BoostLimits> {
    let (emojis, stickers, sounds) = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT (SELECT COUNT(*) FROM custom_emojis WHERE guild_id = ?1),
                (SELECT COUNT(*) FROM guild_stickers WHERE guild_id = ?1),
                (SELECT COUNT(*) FROM guild_sounds WHERE guild_id = ?1)",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(BoostLimits {
        emojis: small(emojis),
        stickers: small(stickers),
        sounds: small(sounds),
    })
}

struct Standing {
    born: i64,
    here: Option<(u32, i64)>,
    elsewhere: u32,
    resting: u32,
    next_at: Option<i64>,
}

async fn standing(
    connection: &mut SqliteConnection,
    guild: i64,
    user: i64,
    now: i64,
) -> sqlx::Result<Option<Standing>> {
    let born = sqlx::query_as::<_, (i64,)>(
        "SELECT COALESCE(CAST(strftime('%s', u.created_at) AS INTEGER), 0)
         FROM users u JOIN guild_members m ON m.user_id = u.id AND m.guild_id = ?
         WHERE u.id = ? AND u.is_disabled = 0 AND u.deleted_at IS NULL
           AND u.is_bot = 0 AND u.is_system = 0",
    )
    .bind(guild)
    .bind(user)
    .fetch_optional(&mut *connection)
    .await?;
    let Some((born,)) = born else {
        return Ok(None);
    };
    let here = sqlx::query_as::<_, (i64, i64)>(
        "SELECT slots, updated_at FROM guild_boosts WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild)
    .bind(user)
    .fetch_optional(&mut *connection)
    .await?;
    let (elsewhere, moving_at) = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT COALESCE(SUM(slots), 0), MIN(updated_at) FROM guild_boosts
         WHERE user_id = ? AND guild_id <> ?",
    )
    .bind(user)
    .bind(guild)
    .fetch_one(&mut *connection)
    .await?;
    let (resting, ready_at) = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT COALESCE(SUM(slots), 0), MIN(ready_at) FROM guild_boost_rests
         WHERE user_id = ? AND guild_id <> ? AND ready_at > ?",
    )
    .bind(user)
    .bind(guild)
    .bind(now)
    .fetch_one(&mut *connection)
    .await?;
    let moving_at = moving_at
        .map(|at| at.saturating_add(BOOST_REST_SECS))
        .filter(|at| *at > now);
    Ok(Some(Standing {
        born,
        here: here.map(|(slots, at)| (small(slots), at)),
        elsewhere: small(elsewhere),
        resting: small(resting),
        next_at: [ready_at, moving_at].into_iter().flatten().min(),
    }))
}

fn room(policy: &BoostPolicy, standing: &Standing) -> u32 {
    policy
        .per_user
        .saturating_sub(standing.elsewhere)
        .saturating_sub(standing.resting)
}

pub async fn own(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    policy: &BoostPolicy,
    now: i64,
) -> sqlx::Result<OwnBoosts> {
    let mut connection = pool.acquire().await?;
    let found = standing(
        &mut connection,
        guild_id.as_u64() as i64,
        user_id.as_u64() as i64,
        now,
    )
    .await?;
    let Some(found) = found else {
        return Ok(OwnBoosts::default());
    };
    let placed = found.here.map_or(0, |(slots, _)| slots);
    Ok(OwnBoosts {
        placed,
        available: room(policy, &found).saturating_sub(placed),
        per_user: policy.per_user,
        movable_at: found
            .here
            .map(|(_, at)| at.saturating_add(BOOST_REST_SECS))
            .filter(|at| *at > now),
        next_at: found.next_at,
        account_ready_at: Some(found.born.saturating_add(policy.account_age_secs()))
            .filter(|at| *at > now),
    })
}

async fn settle_rests(
    connection: &mut SqliteConnection,
    guild: i64,
    user: i64,
    taken: u32,
    now: i64,
) -> sqlx::Result<()> {
    let (resting, ready_at) = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT COALESCE(SUM(slots), 0), MAX(ready_at) FROM guild_boost_rests
         WHERE user_id = ? AND guild_id = ? AND ready_at > ?",
    )
    .bind(user)
    .bind(guild)
    .bind(now)
    .fetch_one(&mut *connection)
    .await?;
    sqlx::query(
        "DELETE FROM guild_boost_rests WHERE user_id = ? AND (guild_id = ? OR ready_at <= ?)",
    )
    .bind(user)
    .bind(guild)
    .bind(now)
    .execute(&mut *connection)
    .await?;
    let left = resting.saturating_sub(i64::from(taken));
    if let Some(ready_at) = ready_at.filter(|_| left > 0) {
        sqlx::query(
            "INSERT INTO guild_boost_rests (user_id, guild_id, slots, ready_at) VALUES (?, ?, ?, ?)",
        )
        .bind(user)
        .bind(guild)
        .bind(left)
        .bind(ready_at)
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

pub async fn place(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    slots: u32,
    policy: &BoostPolicy,
    now: i64,
) -> sqlx::Result<Placement> {
    let guild = guild_id.as_u64() as i64;
    let user = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let Some(found) = standing(&mut tx, guild, user, now).await? else {
        tx.rollback().await?;
        return Ok(Placement::Unknown);
    };
    let before = found.here.map_or(0, |(placed, _)| placed);
    if slots == before {
        tx.rollback().await?;
        return Ok(Placement::Kept);
    }
    if slots > before {
        let ready_at = found.born.saturating_add(policy.account_age_secs());
        if ready_at > now {
            tx.rollback().await?;
            return Ok(Placement::TooYoung(ready_at));
        }
        if slots > room(policy, &found) {
            tx.rollback().await?;
            return Ok(Placement::NoneLeft(found.next_at));
        }
        sqlx::query(
            "INSERT INTO guild_boosts (guild_id, user_id, slots, updated_at) VALUES (?, ?, ?, ?)
             ON CONFLICT (guild_id, user_id) DO UPDATE SET
                 slots = excluded.slots, updated_at = excluded.updated_at",
        )
        .bind(guild)
        .bind(user)
        .bind(slots)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        settle_rests(&mut tx, guild, user, slots - before, now).await?;
    } else if slots == 0 {
        sqlx::query("DELETE FROM guild_boosts WHERE guild_id = ? AND user_id = ?")
            .bind(guild)
            .bind(user)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query("UPDATE guild_boosts SET slots = ? WHERE guild_id = ? AND user_id = ?")
            .bind(slots)
            .bind(guild)
            .bind(user)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Placement::Placed { before })
}

pub async fn exported(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ExportedBoost>> {
    let rows = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT guild_id, slots, updated_at FROM guild_boosts WHERE user_id = ? ORDER BY guild_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild_id, slots, updated_at)| ExportedBoost {
            guild_id: GuildId::from_u64(guild_id as u64),
            slots: small(slots),
            updated_at,
        })
        .collect())
}
