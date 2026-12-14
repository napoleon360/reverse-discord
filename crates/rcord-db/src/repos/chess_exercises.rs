use rcord_proto::chess_review::{
    MoveClass, ReviewSide, CHESS_EXERCISES_KEPT, CHESS_EXERCISE_MASTERED_STREAK,
};
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::security::ExportedChessExercise;
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewExercise {
    pub result_id: Snowflake,
    pub ply: u32,
    pub move_number: u32,
    pub side: ReviewSide,
    pub fen: String,
    pub played_uci: String,
    pub played_san: String,
    pub class: MoveClass,
    pub lines: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredExercise {
    pub result_id: Snowflake,
    pub ply: u32,
    pub move_number: u32,
    pub side: ReviewSide,
    pub fen: String,
    pub played_uci: String,
    pub played_san: String,
    pub class: MoveClass,
    pub lines: String,
    pub attempts: u32,
    pub successes: u32,
    pub streak: u32,
    pub due_at: i64,
    pub last_attempt_at: Option<i64>,
    pub created_at: i64,
    pub seats: Option<String>,
    pub white_seat: Option<i64>,
    pub bot_seat: Option<i64>,
    pub bot_label: Option<String>,
    pub opening: Option<String>,
    pub eco: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExerciseCounts {
    pub total: u32,
    pub due: u32,
    pub mastered: u32,
}

#[derive(sqlx::FromRow)]
struct ExerciseRow {
    result_id: i64,
    ply: i64,
    move_number: i64,
    side: String,
    fen: String,
    played_uci: String,
    played_san: String,
    class: String,
    lines: String,
    attempts: i64,
    successes: i64,
    streak: i64,
    due_at: i64,
    last_attempt_at: Option<i64>,
    created_at: i64,
    seats: Option<String>,
    white_seat: Option<i64>,
    bot_seat: Option<i64>,
    bot_label: Option<String>,
    opening: Option<String>,
    eco: Option<String>,
}

const EXERCISE_SELECT: &str =
    "SELECT e.result_id, e.ply, e.move_number, e.side, e.fen, e.played_uci,
        e.played_san, e.class, e.lines, e.attempts, e.successes, e.streak, e.due_at,
        e.last_attempt_at, e.created_at,
        CASE WHEN json_type(a.summary, '$.seats') = 'array'
             THEN json_extract(a.summary, '$.seats') END AS seats,
        json_extract(a.summary, '$.record.white') AS white_seat,
        json_extract(a.summary, '$.bot.seat') AS bot_seat,
        json_extract(a.summary, '$.bot.label') AS bot_label,
        r.opening AS opening, r.eco AS eco
     FROM chess_exercises e
     JOIN activity_results a ON a.id = e.result_id
     LEFT JOIN chess_game_reviews r ON r.result_id = e.result_id";

fn raw(id: Snowflake) -> i64 {
    i64::try_from(id.as_u64()).unwrap_or(i64::MAX)
}

fn unsigned(value: i64) -> u32 {
    u32::try_from(value).unwrap_or_default()
}

const fn side_name(side: ReviewSide) -> &'static str {
    match side {
        ReviewSide::White => "white",
        ReviewSide::Black => "black",
    }
}

fn side_of(raw: &str) -> Option<ReviewSide> {
    match raw {
        "white" => Some(ReviewSide::White),
        "black" => Some(ReviewSide::Black),
        _ => None,
    }
}

fn class_of(raw: &str) -> Option<MoveClass> {
    MoveClass::ALL
        .into_iter()
        .find(|class| class.as_str() == raw)
}

fn map_row(row: ExerciseRow) -> Option<StoredExercise> {
    Some(StoredExercise {
        result_id: Snowflake::from_u64(u64::try_from(row.result_id).ok()?),
        ply: unsigned(row.ply),
        move_number: unsigned(row.move_number),
        side: side_of(&row.side)?,
        fen: row.fen,
        played_uci: row.played_uci,
        played_san: row.played_san,
        class: class_of(&row.class)?,
        lines: row.lines,
        attempts: unsigned(row.attempts),
        successes: unsigned(row.successes),
        streak: unsigned(row.streak),
        due_at: row.due_at,
        last_attempt_at: row.last_attempt_at,
        created_at: row.created_at,
        seats: row.seats,
        white_seat: row.white_seat,
        bot_seat: row.bot_seat,
        bot_label: row.bot_label,
        opening: row.opening,
        eco: row.eco,
    })
}

pub async fn has_any(
    pool: &SqlitePool,
    user_id: UserId,
    result_id: Snowflake,
) -> sqlx::Result<bool> {
    let (found,): (i64,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM chess_exercises WHERE user_id = ? AND result_id = ?)",
    )
    .bind(raw(user_id))
    .bind(raw(result_id))
    .fetch_one(pool)
    .await?;
    Ok(found != 0)
}

pub async fn ensure(
    pool: &SqlitePool,
    user_id: UserId,
    exercises: &[NewExercise],
    now: i64,
) -> sqlx::Result<u64> {
    if exercises.is_empty() {
        return Ok(0);
    }
    let mut tx = pool.begin().await?;
    let mut added = 0;
    for exercise in exercises {
        let done = sqlx::query(
            "INSERT OR IGNORE INTO chess_exercises
                (user_id, result_id, ply, move_number, side, fen, played_uci, played_san, class,
                 lines, due_at, created_at)
             SELECT ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?
             WHERE EXISTS (SELECT 1 FROM activity_results WHERE id = ?)",
        )
        .bind(raw(user_id))
        .bind(raw(exercise.result_id))
        .bind(i64::from(exercise.ply))
        .bind(i64::from(exercise.move_number))
        .bind(side_name(exercise.side))
        .bind(&exercise.fen)
        .bind(&exercise.played_uci)
        .bind(&exercise.played_san)
        .bind(exercise.class.as_str())
        .bind(&exercise.lines)
        .bind(now)
        .bind(now)
        .bind(raw(exercise.result_id))
        .execute(&mut *tx)
        .await?;
        added += done.rows_affected();
    }
    sqlx::query(
        "DELETE FROM chess_exercises
         WHERE user_id = ?1 AND rowid IN (
             SELECT rowid FROM chess_exercises WHERE user_id = ?1
             ORDER BY created_at DESC, result_id DESC, ply DESC
             LIMIT -1 OFFSET ?2)",
    )
    .bind(raw(user_id))
    .bind(i64::try_from(CHESS_EXERCISES_KEPT).unwrap_or(i64::MAX))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(added)
}

pub async fn list(
    pool: &SqlitePool,
    user_id: UserId,
    limit: usize,
) -> sqlx::Result<Vec<StoredExercise>> {
    let rows = sqlx::query_as::<_, ExerciseRow>(&format!(
        "{EXERCISE_SELECT}
         WHERE e.user_id = ? AND e.dismissed = 0
         ORDER BY e.streak >= ?, e.due_at, e.created_at DESC, e.result_id DESC, e.ply
         LIMIT ?"
    ))
    .bind(raw(user_id))
    .bind(i64::from(CHESS_EXERCISE_MASTERED_STREAK))
    .bind(i64::try_from(limit).unwrap_or(i64::MAX))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_row).collect())
}

pub async fn get(
    pool: &SqlitePool,
    user_id: UserId,
    result_id: Snowflake,
    ply: u32,
) -> sqlx::Result<Option<StoredExercise>> {
    let row = sqlx::query_as::<_, ExerciseRow>(&format!(
        "{EXERCISE_SELECT}
         WHERE e.user_id = ? AND e.result_id = ? AND e.ply = ? AND e.dismissed = 0"
    ))
    .bind(raw(user_id))
    .bind(raw(result_id))
    .bind(i64::from(ply))
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_row))
}

pub async fn counts(pool: &SqlitePool, user_id: UserId, now: i64) -> sqlx::Result<ExerciseCounts> {
    let (total, due, mastered): (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*),
                COALESCE(SUM(CASE WHEN streak < ?2 AND due_at <= ?3 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN streak >= ?2 THEN 1 ELSE 0 END), 0)
         FROM chess_exercises WHERE user_id = ?1 AND dismissed = 0",
    )
    .bind(raw(user_id))
    .bind(i64::from(CHESS_EXERCISE_MASTERED_STREAK))
    .bind(now)
    .fetch_one(pool)
    .await?;
    Ok(ExerciseCounts {
        total: unsigned(total),
        due: unsigned(due),
        mastered: unsigned(mastered),
    })
}

pub struct Attempt {
    pub solved: bool,
    pub streak: u32,
    pub due_at: i64,
    pub now: i64,
}

pub async fn record(
    pool: &SqlitePool,
    user_id: UserId,
    result_id: Snowflake,
    ply: u32,
    attempt: &Attempt,
) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE chess_exercises
         SET attempts = attempts + 1, successes = successes + ?, streak = ?, due_at = ?,
             last_attempt_at = ?
         WHERE user_id = ? AND result_id = ? AND ply = ? AND dismissed = 0 AND attempts < 100000",
    )
    .bind(i64::from(attempt.solved))
    .bind(i64::from(
        attempt.streak.min(CHESS_EXERCISE_MASTERED_STREAK),
    ))
    .bind(attempt.due_at)
    .bind(attempt.now)
    .bind(raw(user_id))
    .bind(raw(result_id))
    .bind(i64::from(ply))
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn dismiss(
    pool: &SqlitePool,
    user_id: UserId,
    result_id: Snowflake,
    ply: u32,
) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE chess_exercises SET dismissed = 1
         WHERE user_id = ? AND result_id = ? AND ply = ? AND dismissed = 0",
    )
    .bind(raw(user_id))
    .bind(raw(result_id))
    .bind(i64::from(ply))
    .execute(pool)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn exported(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<ExportedChessExercise>> {
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            i64,
            String,
            String,
            String,
            i64,
            i64,
            i64,
            i64,
            Option<i64>,
            i64,
            i64,
        ),
    >(
        "SELECT result_id, ply, fen, played_san, class, attempts, successes, streak, due_at,
                last_attempt_at, dismissed, created_at
         FROM chess_exercises WHERE user_id = ? ORDER BY created_at, result_id, ply",
    )
    .bind(raw(user_id))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(
            |(
                result_id,
                ply,
                fen,
                played_san,
                class,
                attempts,
                successes,
                streak,
                due_at,
                last,
                dismissed,
                created_at,
            )| {
                Some(ExportedChessExercise {
                    result_id: Snowflake::from_u64(u64::try_from(result_id).ok()?),
                    ply: unsigned(ply),
                    fen,
                    played_san,
                    class: class_of(&class)?,
                    attempts: unsigned(attempts),
                    successes: unsigned(successes),
                    streak: unsigned(streak),
                    due_at,
                    last_attempt_at: last,
                    dismissed: dismissed != 0,
                    created_at,
                })
            },
        )
        .collect())
}
