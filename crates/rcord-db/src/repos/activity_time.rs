use super::begin_immediate;
use rcord_proto::full_profile::ActivityTotals;
use rcord_proto::ids::UserId;
use sqlx::SqlitePool;

pub const DELTA_MAX_SECS: i64 = 15 * 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeDelta {
    pub user_id: UserId,
    pub voice_secs: i64,
    pub stream_secs: i64,
    pub game_secs: i64,
}

impl TimeDelta {
    pub fn is_empty(&self) -> bool {
        self.voice_secs <= 0 && self.stream_secs <= 0 && self.game_secs <= 0
    }
}

fn bounded(secs: i64) -> i64 {
    secs.clamp(0, DELTA_MAX_SECS)
}

pub async fn add(pool: &SqlitePool, deltas: &[TimeDelta], now: i64) -> sqlx::Result<usize> {
    let kept: Vec<&TimeDelta> = deltas.iter().filter(|delta| !delta.is_empty()).collect();
    if kept.is_empty() {
        return Ok(0);
    }
    let mut tx = begin_immediate(pool).await?;
    let mut written = 0;
    for delta in kept {
        written += sqlx::query(
            "INSERT INTO user_activity_time (user_id, voice_secs, stream_secs, game_secs, updated_at)
             SELECT ?1, ?2, ?3, ?4, ?5
             WHERE EXISTS (
                 SELECT 1 FROM users
                 WHERE id = ?1 AND is_bot = 0 AND is_system = 0 AND deleted_at IS NULL
             )
             ON CONFLICT (user_id) DO UPDATE SET
                 voice_secs = voice_secs + excluded.voice_secs,
                 stream_secs = stream_secs + excluded.stream_secs,
                 game_secs = game_secs + excluded.game_secs,
                 updated_at = excluded.updated_at",
        )
        .bind(delta.user_id.as_u64() as i64)
        .bind(bounded(delta.voice_secs))
        .bind(bounded(delta.stream_secs))
        .bind(bounded(delta.game_secs))
        .bind(now.max(0))
        .execute(&mut *tx)
        .await?
        .rows_affected() as usize;
    }
    tx.commit().await?;
    Ok(written)
}

pub async fn totals(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<ActivityTotals> {
    let id = user_id.as_u64() as i64;
    let time = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT voice_secs, stream_secs, game_secs FROM user_activity_time WHERE user_id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .unwrap_or_default();
    let (wins,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COALESCE(SUM(s.wins), 0)
         FROM activity_stats s
         LEFT JOIN guild_activity_settings g ON g.guild_id = s.guild_id
         WHERE s.user_id = ? AND COALESCE(g.stats_enabled, 1) = 1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(ActivityTotals {
        voice_secs: time.0,
        stream_secs: time.1,
        game_secs: time.2,
        wins,
    })
}

pub async fn hidden(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<bool> {
    let flag = sqlx::query_scalar::<_, i64>("SELECT hide_activity_badges FROM users WHERE id = ?")
        .bind(user_id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(flag.unwrap_or(0) != 0)
}
