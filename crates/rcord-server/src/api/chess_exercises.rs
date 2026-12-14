use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rcord_db::repos::chess_exercises::{self, Attempt, NewExercise, StoredExercise};
use rcord_db::repos::users;
use rcord_proto::activity::GameResult;
use rcord_proto::chess_review::{
    exercise_schedule, ChessExercise, ChessExerciseAttempt, ChessExerciseList, ChessReport,
    ReviewLine, ReviewSide, CHESS_EXERCISES_LISTED, CHESS_EXERCISE_CLASSES,
    CHESS_EXERCISE_MASTERED_STREAK,
};
use rcord_proto::ids::{Snowflake, UserId};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;
use tracing::warn;

pub const LIST_LIMIT: u32 = 60;
pub const ATTEMPT_LIMIT: u32 = 120;
pub const WINDOW: Duration = Duration::from_secs(60);
pub const BODY_MAX: usize = 256;
pub const LINES_MAX_BYTES: usize = 4096;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/activities/chess/exercises", get(list))
        .route(
            "/activities/chess/exercises/{result_id}/{ply}",
            delete(dismiss),
        )
        .route(
            "/activities/chess/exercises/{result_id}/{ply}/attempts",
            post(attempt),
        )
        .layer(DefaultBodyLimit::max(BODY_MAX))
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

fn seat_of(summary: &Value, side: ReviewSide) -> Option<usize> {
    let white = summary
        .get("record")
        .and_then(|record| record.get("white"))
        .and_then(Value::as_u64)
        .and_then(|seat| usize::try_from(seat).ok())
        .filter(|seat| *seat < 2)?;
    Some(match side {
        ReviewSide::White => white,
        ReviewSide::Black => 1 - white,
    })
}

fn bot_seat(summary: &Value) -> Option<usize> {
    summary
        .get("bot")
        .and_then(|bot| bot.get("seat"))
        .and_then(Value::as_u64)
        .and_then(|seat| usize::try_from(seat).ok())
}

fn player_at(summary: &Value, side: ReviewSide) -> Option<UserId> {
    let seat = seat_of(summary, side)?;
    if bot_seat(summary) == Some(seat) {
        return None;
    }
    let seats: Vec<UserId> = summary
        .get("seats")
        .and_then(|seats| serde_json::from_value(seats.clone()).ok())?;
    seats.get(seat).copied()
}

fn lines_json(best: &ReviewLine, alternatives: &[ReviewLine]) -> Option<String> {
    let mut lines: Vec<&ReviewLine> = std::iter::once(best).chain(alternatives).collect();
    while !lines.is_empty() {
        let encoded = serde_json::to_string(&lines).ok()?;
        if encoded.len() <= LINES_MAX_BYTES {
            return Some(encoded);
        }
        lines.pop();
    }
    None
}

pub fn exercises_of(
    report: &ChessReport,
    side: ReviewSide,
    result_id: Snowflake,
) -> Vec<NewExercise> {
    report
        .plies
        .iter()
        .enumerate()
        .filter(|(_, ply)| ply.side == side)
        .filter_map(|(index, ply)| {
            let class = ply
                .class
                .filter(|class| CHESS_EXERCISE_CLASSES.contains(class))?;
            let best = ply.best.as_ref().filter(|line| !line.uci.is_empty())?;
            if best.uci.first() == Some(&ply.uci) {
                return None;
            }
            let fen = match index.checked_sub(1) {
                Some(previous) => report.plies.get(previous)?.fen.clone(),
                None => report.start_fen.clone(),
            };
            Some(NewExercise {
                result_id,
                ply: ply.ply,
                move_number: ply.move_number.max(1),
                side,
                fen,
                played_uci: ply.uci.clone(),
                played_san: ply.san.clone(),
                class,
                lines: lines_json(best, &ply.alternatives)?,
            })
        })
        .collect()
}

pub async fn remember(
    state: &AppState,
    result: &GameResult,
    report: &ChessReport,
    only: Option<UserId>,
) {
    if report.analyzed_plies == 0 {
        return;
    }
    let now = now_secs();
    for side in [ReviewSide::White, ReviewSide::Black] {
        let Some(user_id) = player_at(&result.summary, side) else {
            continue;
        };
        if only.is_some_and(|only| only != user_id) {
            continue;
        }
        if only.is_some() {
            match chess_exercises::has_any(&state.db.pool, user_id, result.result_id).await {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => {
                    warn!(%error, result_id = %result.result_id, "chess exercises could not be probed");
                    continue;
                }
            }
        }
        let found = exercises_of(report, side, result.result_id);
        if let Err(error) = chess_exercises::ensure(&state.db.pool, user_id, &found, now).await {
            warn!(%error, result_id = %result.result_id, "chess exercises could not be stored");
        }
    }
}

async fn opponents(state: &AppState, stored: &[StoredExercise]) -> Vec<String> {
    let mut names: HashMap<UserId, String> = HashMap::new();
    let mut found = Vec::with_capacity(stored.len());
    for exercise in stored {
        let summary = serde_json::json!({
            "seats": exercise.seats.as_deref().and_then(|raw| serde_json::from_str::<Value>(raw).ok()),
            "record": { "white": exercise.white_seat },
            "bot": { "seat": exercise.bot_seat },
        });
        let opponent_side = match exercise.side {
            ReviewSide::White => ReviewSide::Black,
            ReviewSide::Black => ReviewSide::White,
        };
        let seat = seat_of(&summary, opponent_side);
        if seat.is_some() && seat == bot_seat(&summary) {
            found.push(exercise.bot_label.clone().unwrap_or_else(|| "Bot".into()));
            continue;
        }
        let name = match player_at(&summary, opponent_side) {
            Some(user_id) => match names.get(&user_id) {
                Some(name) => name.clone(),
                None => {
                    let name = users::find_by_id(&state.db.pool, user_id)
                        .await
                        .ok()
                        .flatten()
                        .map_or_else(|| "?".to_string(), |user| user.username);
                    names.insert(user_id, name.clone());
                    name
                }
            },
            None => "?".to_string(),
        };
        found.push(name);
    }
    found
}

fn shown(stored: StoredExercise, opponent: String) -> ChessExercise {
    let lines: Vec<ReviewLine> = serde_json::from_str(&stored.lines).unwrap_or_default();
    let opening = match (stored.opening, stored.eco) {
        (Some(name), Some(eco)) => Some(format!("{name} ({eco})")),
        (Some(name), None) => Some(name),
        _ => None,
    };
    ChessExercise {
        result_id: stored.result_id,
        ply: stored.ply,
        move_number: stored.move_number,
        side: stored.side,
        fen: stored.fen,
        played_uci: stored.played_uci,
        played_san: stored.played_san,
        class: stored.class,
        lines,
        opponent,
        opening,
        attempts: stored.attempts,
        successes: stored.successes,
        streak: stored.streak,
        mastered: stored.streak >= CHESS_EXERCISE_MASTERED_STREAK,
        due_at: stored.due_at,
        last_attempt_at: stored.last_attempt_at,
        created_at: stored.created_at,
    }
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<ChessExerciseList>> {
    state.throttle(
        &format!("chess-exercises-list:{}", user.id),
        LIST_LIMIT,
        WINDOW,
    )?;
    let now = now_secs();
    let counts = chess_exercises::counts(&state.db.pool, user.id, now).await?;
    let stored = chess_exercises::list(&state.db.pool, user.id, CHESS_EXERCISES_LISTED).await?;
    let names = opponents(&state, &stored).await;
    let exercises = stored
        .into_iter()
        .zip(names)
        .map(|(stored, opponent)| shown(stored, opponent))
        .collect();
    Ok(Json(ChessExerciseList {
        exercises,
        total: counts.total,
        due: counts.due,
        mastered: counts.mastered,
        now,
    }))
}

fn ply_of(raw: u32) -> AppResult<u32> {
    if (1..=300).contains(&raw) {
        Ok(raw)
    } else {
        Err(AppError::NotFound)
    }
}

pub async fn attempt(
    State(state): State<AppState>,
    user: AuthUser,
    Path((result_id, ply)): Path<(u64, u32)>,
    body: Bytes,
) -> AppResult<Json<ChessExercise>> {
    state.throttle(
        &format!("chess-exercises-attempt:{}", user.id),
        ATTEMPT_LIMIT,
        WINDOW,
    )?;
    let request: ChessExerciseAttempt = serde_json::from_slice(&body)
        .map_err(|_| AppError::BadRequest("invalid exercise attempt".into()))?;
    let ply = ply_of(ply)?;
    let result_id = Snowflake::from_u64(result_id);
    let current = chess_exercises::get(&state.db.pool, user.id, result_id, ply)
        .await?
        .ok_or(AppError::NotFound)?;
    let now = now_secs();
    let (streak, due_at) = exercise_schedule(current.streak, request, now);
    let recorded = chess_exercises::record(
        &state.db.pool,
        user.id,
        result_id,
        ply,
        &Attempt {
            solved: request.solved,
            streak,
            due_at,
            now,
        },
    )
    .await?;
    if !recorded {
        return Err(AppError::NotFound);
    }
    let updated = chess_exercises::get(&state.db.pool, user.id, result_id, ply)
        .await?
        .ok_or(AppError::NotFound)?;
    let names = opponents(&state, std::slice::from_ref(&updated)).await;
    let opponent = names.into_iter().next().unwrap_or_else(|| "?".into());
    Ok(Json(shown(updated, opponent)))
}

pub async fn dismiss(
    State(state): State<AppState>,
    user: AuthUser,
    Path((result_id, ply)): Path<(u64, u32)>,
) -> AppResult<StatusCode> {
    state.throttle(
        &format!("chess-exercises-attempt:{}", user.id),
        ATTEMPT_LIMIT,
        WINDOW,
    )?;
    let ply = ply_of(ply)?;
    if chess_exercises::dismiss(&state.db.pool, user.id, Snowflake::from_u64(result_id), ply)
        .await?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::chess_review::{
        ClassCounts, MoveClass, ReviewEval, ReviewPhases, ReviewPlayer, ReviewPly,
    };

    fn line(uci: &[&str]) -> ReviewLine {
        ReviewLine {
            eval: ReviewEval {
                cp: Some(30),
                ..ReviewEval::default()
            },
            uci: uci.iter().map(|entry| (*entry).to_string()).collect(),
            san: uci.iter().map(|entry| (*entry).to_string()).collect(),
        }
    }

    fn ply(
        number: u32,
        side: ReviewSide,
        uci: &str,
        class: MoveClass,
        best: Option<ReviewLine>,
    ) -> ReviewPly {
        ReviewPly {
            ply: number,
            move_number: number.div_ceil(2),
            side,
            san: uci.into(),
            uci: uci.into(),
            fen: format!("fen-after-{number}"),
            material: 0,
            phase: rcord_proto::chess_review::GamePhase::Opening,
            book: false,
            clock_ms: None,
            eval: None,
            win_chance: None,
            class: Some(class),
            accuracy: None,
            win_loss: None,
            cp_loss: None,
            best,
            alternatives: vec![line(&["a2a3"])],
            motifs: Vec::new(),
            explanation: None,
        }
    }

    fn player(side: ReviewSide) -> ReviewPlayer {
        ReviewPlayer {
            side,
            name: "x".into(),
            accuracy: None,
            acpl: None,
            performance: None,
            classes: ClassCounts::default(),
            phases: Vec::new(),
        }
    }

    #[test]
    fn only_the_movers_mistakes_misses_and_blunders_with_a_different_best_move_become_exercises() {
        let report = ChessReport {
            algorithm: 1,
            engine: None,
            depth: None,
            start_fen: "start".into(),
            result: "1-0".into(),
            termination: None,
            total_plies: 5,
            analyzed_plies: 5,
            truncated: false,
            opening: None,
            phases: ReviewPhases::default(),
            white: player(ReviewSide::White),
            black: player(ReviewSide::Black),
            key_moments: Vec::new(),
            plies: vec![
                ply(
                    1,
                    ReviewSide::White,
                    "e2e4",
                    MoveClass::Blunder,
                    Some(line(&["d2d4", "d7d5"])),
                ),
                ply(
                    2,
                    ReviewSide::Black,
                    "e7e5",
                    MoveClass::Mistake,
                    Some(line(&["c7c5"])),
                ),
                ply(
                    3,
                    ReviewSide::White,
                    "g1f3",
                    MoveClass::Inaccuracy,
                    Some(line(&["b1c3"])),
                ),
                ply(
                    4,
                    ReviewSide::Black,
                    "b8c6",
                    MoveClass::Blunder,
                    Some(line(&["b8c6"])),
                ),
                ply(5, ReviewSide::White, "f1c4", MoveClass::Miss, None),
            ],
        };
        let white = exercises_of(&report, ReviewSide::White, Snowflake::from_u64(9));
        assert_eq!(white.len(), 1);
        assert_eq!(white[0].ply, 1);
        assert_eq!(white[0].fen, "start");
        assert_eq!(white[0].class, MoveClass::Blunder);
        let lines: Vec<ReviewLine> = serde_json::from_str(&white[0].lines).expect("lines");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].uci, vec!["d2d4", "d7d5"]);
        let black = exercises_of(&report, ReviewSide::Black, Snowflake::from_u64(9));
        assert_eq!(black.len(), 1);
        assert_eq!(black[0].ply, 2);
        assert_eq!(black[0].fen, "fen-after-1");
    }

    #[test]
    fn seats_follow_the_white_seat_and_skip_the_bot() {
        let summary = serde_json::json!({
            "seats": ["11", "22"],
            "record": { "white": 1 },
            "bot": { "seat": 0, "label": "Bot" },
        });
        assert_eq!(
            player_at(&summary, ReviewSide::White),
            Some(Snowflake::from_u64(22))
        );
        assert_eq!(player_at(&summary, ReviewSide::Black), None);
        let lines = vec![line(&["e2e4"]); 200];
        let encoded = lines_json(&lines[0], &lines[1..]).expect("bounded");
        assert!(encoded.len() <= LINES_MAX_BYTES);
    }
}
