use rcord_proto::chess_review::{ChessReviewProfile, ChessReviewProgress, ChessReviewStatus};
use rcord_proto::ids::{Snowflake, UserId};
use sqlx::SqlitePool;

type ProgressRow = (
    i64,
    String,
    i64,
    String,
    i64,
    i64,
    i64,
    i64,
    Option<String>,
    i64,
    i64,
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queued<'a> {
    pub result_id: Snowflake,
    pub algorithm: u32,
    pub profile: ChessReviewProfile,
    pub depth: u32,
    pub movetime_ms: u64,
    pub pgn: &'a str,
    pub total_plies: u32,
    pub now: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finished<'a> {
    pub result_id: Snowflake,
    pub status: ChessReviewStatus,
    pub engine: Option<&'a str>,
    pub eco: Option<&'a str>,
    pub opening: Option<&'a str>,
    pub white_accuracy: Option<f64>,
    pub black_accuracy: Option<f64>,
    pub white_acpl: Option<f64>,
    pub black_acpl: Option<f64>,
    pub analyzed_plies: u32,
    pub evals: Option<&'a str>,
    pub report: &'a str,
    pub now: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub progress: ChessReviewProgress,
    pub movetime_ms: u64,
    pub has_report: bool,
}

fn raw(id: Snowflake) -> i64 {
    i64::try_from(id.as_u64()).unwrap_or(i64::MAX)
}

fn unsigned(value: i64) -> u32 {
    u32::try_from(value).unwrap_or_default()
}

pub async fn queue(
    pool: &SqlitePool,
    queued: &Queued<'_>,
    seats: &[(UserId, &str)],
) -> sqlx::Result<bool> {
    let seats = serde_json::to_string(
        &seats
            .iter()
            .map(|(user_id, name)| (i64::try_from(user_id.as_u64()).unwrap_or(i64::MAX), *name))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".into());
    let done = sqlx::query(
        "INSERT INTO chess_game_reviews
             (result_id, status, algorithm, profile, depth, movetime_ms, pgn, total_plies,
              analyzed_plies, created_at, updated_at)
         SELECT ?, 'queued', ?, ?, ?, ?, ?, ?, 0, ?, ?
         WHERE NOT EXISTS (
             SELECT 1 FROM json_each(?) seat
             JOIN users u ON u.id = json_extract(seat.value, '$[0]')
             WHERE u.username IS NOT json_extract(seat.value, '$[1]'))
         ON CONFLICT (result_id) DO UPDATE SET
             status = 'queued',
             algorithm = excluded.algorithm,
             profile = excluded.profile,
             depth = excluded.depth,
             movetime_ms = excluded.movetime_ms,
             pgn = excluded.pgn,
             total_plies = excluded.total_plies,
             analyzed_plies = 0,
             error = NULL,
             started_at = NULL,
             completed_at = NULL,
             updated_at = excluded.updated_at",
    )
    .bind(raw(queued.result_id))
    .bind(i64::from(queued.algorithm))
    .bind(queued.profile.as_str())
    .bind(i64::from(queued.depth))
    .bind(i64::try_from(queued.movetime_ms).unwrap_or(i64::MAX))
    .bind(queued.pgn)
    .bind(i64::from(queued.total_plies))
    .bind(queued.now)
    .bind(queued.now)
    .bind(seats)
    .execute(pool)
    .await?;
    Ok(done.rows_affected() > 0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restored {
    pub result_id: Snowflake,
    pub status: ChessReviewStatus,
    pub profile: ChessReviewProfile,
    pub depth: u32,
    pub analyzed_plies: u32,
    pub now: i64,
}

pub async fn restore(pool: &SqlitePool, restored: &Restored) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE chess_game_reviews SET
             status = ?, profile = ?, depth = ?, analyzed_plies = ?, error = NULL,
             updated_at = ?
         WHERE result_id = ? AND status = 'failed' AND report IS NOT NULL",
    )
    .bind(restored.status.as_str())
    .bind(restored.profile.as_str())
    .bind(i64::from(restored.depth))
    .bind(i64::from(restored.analyzed_plies))
    .bind(restored.now)
    .bind(raw(restored.result_id))
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn start(pool: &SqlitePool, result_id: Snowflake, now: i64) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE chess_game_reviews SET status = 'running', started_at = MAX(?, created_at), updated_at = ?
         WHERE result_id = ? AND status = 'queued'",
    )
    .bind(now)
    .bind(now)
    .bind(raw(result_id))
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn finish(pool: &SqlitePool, finished: &Finished<'_>) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE chess_game_reviews SET
             status = ?, engine = ?, eco = ?, opening = ?,
             white_accuracy = ?, black_accuracy = ?, white_acpl = ?, black_acpl = ?,
             analyzed_plies = ?, evals = ?, report = ?, error = NULL,
             completed_at = ?, updated_at = ?
         WHERE result_id = ? AND status IN ('queued', 'running')",
    )
    .bind(finished.status.as_str())
    .bind(finished.engine)
    .bind(finished.eco)
    .bind(finished.opening)
    .bind(finished.white_accuracy)
    .bind(finished.black_accuracy)
    .bind(finished.white_acpl)
    .bind(finished.black_acpl)
    .bind(i64::from(finished.analyzed_plies))
    .bind(finished.evals)
    .bind(finished.report)
    .bind(finished.now)
    .bind(finished.now)
    .bind(raw(finished.result_id))
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn fail(
    pool: &SqlitePool,
    result_id: Snowflake,
    error: &str,
    now: i64,
) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE chess_game_reviews SET status = 'failed', error = ?, completed_at = ?, updated_at = ?
         WHERE result_id = ? AND status IN ('queued', 'running')",
    )
    .bind(error)
    .bind(now)
    .bind(now)
    .bind(raw(result_id))
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn settle_interrupted(pool: &SqlitePool, error: &str, now: i64) -> sqlx::Result<u64> {
    let done = sqlx::query(
        "UPDATE chess_game_reviews SET status = 'failed', error = ?, completed_at = ?, updated_at = ?
         WHERE status IN ('queued', 'running')",
    )
    .bind(error)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

pub async fn stored(pool: &SqlitePool, result_id: Snowflake) -> sqlx::Result<Option<Stored>> {
    let row = sqlx::query_as::<_, ProgressRow>(
        "SELECT result_id, status, algorithm, profile, depth, movetime_ms, analyzed_plies,
                total_plies, error, updated_at, report IS NOT NULL
         FROM chess_game_reviews WHERE result_id = ?",
    )
    .bind(raw(result_id))
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|row| {
        let (
            id,
            status,
            algorithm,
            profile,
            depth,
            movetime_ms,
            analyzed,
            total,
            error,
            updated_at,
            has_report,
        ) = row;
        Some(Stored {
            progress: ChessReviewProgress {
                result_id: Snowflake::from_u64(u64::try_from(id).ok()?),
                status: ChessReviewStatus::parse(&status)?,
                profile: ChessReviewProfile::parse(&profile)?,
                depth: unsigned(depth),
                analyzed_plies: unsigned(analyzed),
                total_plies: unsigned(total),
                algorithm: unsigned(algorithm),
                error,
                updated_at,
            },
            movetime_ms: u64::try_from(movetime_ms).unwrap_or_default(),
            has_report: has_report != 0,
        })
    }))
}

pub async fn report(pool: &SqlitePool, result_id: Snowflake) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT report FROM chess_game_reviews WHERE result_id = ?",
    )
    .bind(raw(result_id))
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(report,)| report))
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardFacts {
    pub status: ChessReviewStatus,
    pub eco: Option<String>,
    pub opening: Option<String>,
    pub white_accuracy: Option<f64>,
    pub black_accuracy: Option<f64>,
    pub total_plies: u32,
}

type CardRow = (
    String,
    Option<String>,
    Option<String>,
    Option<f64>,
    Option<f64>,
    i64,
);

pub async fn card_facts(
    pool: &SqlitePool,
    result_id: Snowflake,
) -> sqlx::Result<Option<CardFacts>> {
    let row = sqlx::query_as::<_, CardRow>(
        "SELECT status, eco, opening, white_accuracy, black_accuracy, total_plies
         FROM chess_game_reviews WHERE result_id = ?",
    )
    .bind(raw(result_id))
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(
        |(status, eco, opening, white_accuracy, black_accuracy, total)| {
            Some(CardFacts {
                status: ChessReviewStatus::parse(&status)?,
                eco,
                opening,
                white_accuracy,
                black_accuracy,
                total_plies: unsigned(total),
            })
        },
    ))
}
