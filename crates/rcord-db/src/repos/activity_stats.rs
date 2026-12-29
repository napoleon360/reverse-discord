use super::begin_immediate;
use rcord_proto::activity::ActivityStatsEntry;
use rcord_proto::ids::{GuildId, UserId};
use sqlx::SqlitePool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatLine {
    pub user_id: UserId,
    pub won: bool,
    pub score: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Broken {
    pub user_id: UserId,
    pub score: i64,
    pub previous: Option<i64>,
    pub server: bool,
}

type EntryRow = (i64, i64, i64, Option<i64>, i64);

fn raw(id: u64) -> i64 {
    i64::try_from(id).unwrap_or(i64::MAX)
}

fn count(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

fn map_entry(row: EntryRow) -> ActivityStatsEntry {
    let (user_id, games_played, wins, best_score, rank) = row;
    ActivityStatsEntry {
        user_id: UserId::from_u64(u64::try_from(user_id).unwrap_or_default()),
        games_played: count(games_played),
        wins: count(wins),
        best_score,
        rank: count(rank),
    }
}

pub async fn enabled(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<bool> {
    let stored = sqlx::query_scalar::<_, i64>(
        "SELECT stats_enabled FROM guild_activity_settings WHERE guild_id = ?",
    )
    .bind(raw(guild_id.as_u64()))
    .fetch_optional(pool)
    .await?;
    Ok(stored.is_none_or(|flag| flag != 0))
}

pub async fn set_enabled(
    pool: &SqlitePool,
    guild_id: GuildId,
    enabled: bool,
    now: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO guild_activity_settings (guild_id, stats_enabled, updated_at) VALUES (?, ?, ?)
         ON CONFLICT (guild_id) DO UPDATE SET stats_enabled = excluded.stats_enabled, updated_at = excluded.updated_at",
    )
    .bind(raw(guild_id.as_u64()))
    .bind(i64::from(enabled))
    .bind(now.max(0))
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn record(
    pool: &SqlitePool,
    guild_id: GuildId,
    game_id: &str,
    lines: &[StatLine],
    now: i64,
) -> sqlx::Result<Option<Vec<Broken>>> {
    let mut tx = begin_immediate(pool).await?;
    let guild = raw(guild_id.as_u64());
    let flag = sqlx::query_scalar::<_, i64>(
        "SELECT stats_enabled FROM guild_activity_settings WHERE guild_id = ?",
    )
    .bind(guild)
    .fetch_optional(&mut *tx)
    .await?;
    if flag.is_some_and(|flag| flag == 0) {
        tx.rollback().await?;
        return Ok(None);
    }
    let server_best = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT MAX(best_score) FROM activity_stats WHERE guild_id = ? AND game_id = ?",
    )
    .bind(guild)
    .bind(game_id)
    .fetch_one(&mut *tx)
    .await?;
    let top = lines.iter().filter_map(|line| line.score).max();
    let mut broken = Vec::new();
    for line in lines {
        let user = raw(line.user_id.as_u64());
        let previous = sqlx::query_scalar::<_, Option<i64>>(
            "SELECT best_score FROM activity_stats WHERE guild_id = ? AND game_id = ? AND user_id = ?",
        )
        .bind(guild)
        .bind(game_id)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        sqlx::query(
            "INSERT INTO activity_stats (guild_id, game_id, user_id, games_played, wins, best_score, updated_at)
             VALUES (?, ?, ?, 1, ?, ?, ?)
             ON CONFLICT (guild_id, game_id, user_id) DO UPDATE SET
                 games_played = games_played + 1,
                 wins = wins + excluded.wins,
                 best_score = CASE
                     WHEN excluded.best_score IS NULL THEN best_score
                     WHEN best_score IS NULL OR excluded.best_score > best_score THEN excluded.best_score
                     ELSE best_score
                 END,
                 updated_at = excluded.updated_at",
        )
        .bind(guild)
        .bind(game_id)
        .bind(user)
        .bind(i64::from(line.won))
        .bind(line.score)
        .bind(now.max(0))
        .execute(&mut *tx)
        .await?;
        if let Some(score) = line.score {
            let personal = previous.is_some_and(|best| score > best);
            let server = server_best.is_some_and(|best| score > best) && Some(score) == top;
            if personal || server {
                broken.push(Broken {
                    user_id: line.user_id,
                    score,
                    previous,
                    server,
                });
            }
        }
    }
    tx.commit().await?;
    Ok(Some(broken))
}

const RANKED: &str = "SELECT user_id, games_played, wins, best_score, rank FROM (
    SELECT s.user_id, s.games_played, s.wins, s.best_score,
           ROW_NUMBER() OVER (ORDER BY s.wins DESC, s.best_score DESC, s.games_played DESC, s.user_id ASC) AS rank
    FROM activity_stats s
    JOIN guild_members m ON m.guild_id = s.guild_id AND m.user_id = s.user_id
    WHERE s.guild_id = ?1 AND s.game_id = ?2
      AND (s.user_id = ?3
           OR NOT EXISTS (SELECT 1 FROM account_safety a WHERE a.user_id = s.user_id AND a.protected = 1)
           OR EXISTS (SELECT 1 FROM relationships r
                      WHERE r.user_id = ?3 AND r.target_id = s.user_id AND r.kind = 'friend'))
)";

pub async fn board(
    pool: &SqlitePool,
    guild_id: GuildId,
    game_id: &str,
    viewer: UserId,
    limit: u32,
) -> sqlx::Result<Vec<ActivityStatsEntry>> {
    let rows = sqlx::query_as::<_, EntryRow>(&format!("{RANKED} WHERE rank <= ?4 ORDER BY rank"))
        .bind(raw(guild_id.as_u64()))
        .bind(game_id)
        .bind(raw(viewer.as_u64()))
        .bind(i64::from(limit))
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(map_entry).collect())
}

pub async fn standing_of(
    pool: &SqlitePool,
    guild_id: GuildId,
    game_id: &str,
    user_id: UserId,
) -> sqlx::Result<Option<ActivityStatsEntry>> {
    let row = sqlx::query_as::<_, EntryRow>(&format!("{RANKED} WHERE user_id = ?3"))
        .bind(raw(guild_id.as_u64()))
        .bind(game_id)
        .bind(raw(user_id.as_u64()))
        .fetch_optional(pool)
        .await?;
    Ok(row.map(map_entry))
}

pub async fn reset(
    pool: &SqlitePool,
    guild_id: GuildId,
    game_id: Option<&str>,
) -> sqlx::Result<u64> {
    let done = match game_id {
        Some(game_id) => {
            sqlx::query("DELETE FROM activity_stats WHERE guild_id = ? AND game_id = ?")
                .bind(raw(guild_id.as_u64()))
                .bind(game_id)
                .execute(pool)
                .await?
        }
        None => {
            sqlx::query("DELETE FROM activity_stats WHERE guild_id = ?")
                .bind(raw(guild_id.as_u64()))
                .execute(pool)
                .await?
        }
    };
    Ok(done.rows_affected())
}

pub async fn rows_of_guild(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM activity_stats WHERE guild_id = ?")
        .bind(raw(guild_id.as_u64()))
        .fetch_one(pool)
        .await
}
