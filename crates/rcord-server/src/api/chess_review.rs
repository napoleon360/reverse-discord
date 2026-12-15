use super::activities::{player_names, seat_names, sees};
use crate::activities::games::chess;
use crate::activities::games::chess::review::annotate::annotated_pgn;
use crate::activities::games::chess::review::game::ReviewGame;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::{activity_results, chess_reviews, friends};
use rcord_proto::activity::{GameResult, CHESS_ACTIVITY};
use rcord_proto::chess_review::{
    ChessReport, ChessResultTarget, ChessReviewCard, ChessReviewCardOpening, ChessReviewCardPlayer,
    ChessReviewPgn, ChessReviewProgress, ChessReviewRequest, ChessReviewState,
    CHESS_REVIEW_UNAVAILABLE, CHESS_REVIEW_UNAVAILABLE_CODE,
};
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::ProtoError;
use serde::Deserialize;
use std::time::Duration;

pub const LAUNCH_LIMIT: u32 = 10;
pub const LAUNCH_WINDOW: Duration = Duration::from_secs(600);
const NAME_ATTEMPTS: usize = 3;
pub const READ_LIMIT: u32 = 120;
pub const READ_WINDOW: Duration = Duration::from_secs(60);
pub const BODY_MAX: usize = 256;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/activities/results/{result_id}/review",
            get(read).post(launch),
        )
        .route("/activities/results/{result_id}/review/status", get(status))
        .route("/activities/results/{result_id}/review/pgn", get(pgn))
        .route("/activities/results/{result_id}/review/card", get(card))
        .route("/activities/{session_id}/result", get(session_result))
        .layer(DefaultBodyLimit::max(BODY_MAX))
}

fn unreviewable() -> AppError {
    AppError::Proto(ProtoError::new(
        CHESS_REVIEW_UNAVAILABLE_CODE,
        CHESS_REVIEW_UNAVAILABLE,
    ))
}

fn seated(result: &GameResult, user_id: UserId) -> bool {
    seats(result).contains(&user_id)
}

fn seats(result: &GameResult) -> Vec<UserId> {
    result
        .summary
        .get("seats")
        .and_then(|seats| serde_json::from_value::<Vec<UserId>>(seats.clone()).ok())
        .unwrap_or_default()
}

async fn blocked_by_a_player(state: &AppState, result: &GameResult, user_id: UserId) -> bool {
    for seat in seats(result) {
        if seat == user_id {
            continue;
        }
        if friends::blocked_between(&state.db.pool, user_id, seat)
            .await
            .unwrap_or(true)
        {
            return true;
        }
    }
    false
}

pub(crate) async fn may_follow(state: &AppState, result: &GameResult, user_id: UserId) -> bool {
    seated(result, user_id)
        || (sees(state, result.channel_id, result.guild_id, user_id).await
            && !blocked_by_a_player(state, result, user_id).await)
}

async fn reachable(state: &AppState, result_id: u64, user_id: UserId) -> AppResult<GameResult> {
    let result = activity_results::get(&state.db.pool, Snowflake::from_u64(result_id))
        .await?
        .ok_or(AppError::Forbidden)?;
    if may_follow(state, &result, user_id).await {
        Ok(result)
    } else {
        Err(AppError::Forbidden)
    }
}

fn read_throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("chess-review-read:{user_id}"),
        READ_LIMIT,
        READ_WINDOW,
    )
}

async fn progress_of(
    state: &AppState,
    result_id: Snowflake,
    user_id: UserId,
) -> AppResult<Option<ChessReviewProgress>> {
    if let Some(live) = state.reviews.watch(result_id, user_id) {
        return Ok(Some(live));
    }
    Ok(chess_reviews::stored(&state.db.pool, result_id)
        .await?
        .map(crate::chess_review::progress_of))
}

async fn report_of(state: &AppState, result_id: Snowflake) -> AppResult<Option<ChessReport>> {
    Ok(chess_reviews::report(&state.db.pool, result_id)
        .await?
        .and_then(|raw| serde_json::from_str(&raw).ok()))
}

pub async fn launch(
    State(state): State<AppState>,
    user: AuthUser,
    Path(result_id): Path<u64>,
    body: Bytes,
) -> AppResult<Json<ChessReviewProgress>> {
    state.throttle(
        &format!("chess-review-launch:{}", user.id),
        LAUNCH_LIMIT,
        LAUNCH_WINDOW,
    )?;
    let request: ChessReviewRequest = if body.iter().all(u8::is_ascii_whitespace) {
        ChessReviewRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|_| AppError::BadRequest("invalid review request".into()))?
    };
    let result = reachable(&state, result_id, user.id).await?;
    if result.activity_id != CHESS_ACTIVITY {
        return Err(unreviewable());
    }
    for _ in 0..NAME_ATTEMPTS {
        let (names, seats) = seat_names(&state, &result.summary).await;
        let game = ReviewGame::from_summary(&result.summary, &names).ok_or_else(unreviewable)?;
        let requested = crate::chess_review::request(
            &state,
            result.result_id,
            game,
            request.profile,
            user.id,
            &seats,
        )
        .await?;
        if let Some(progress) = requested {
            return Ok(Json(progress));
        }
    }
    Err(AppError::Unavailable)
}

async fn with_current_names(state: &AppState, result: &GameResult, report: &mut ChessReport) {
    let names = player_names(state, &result.summary).await;
    if let Some(parts) = chess::pgn_parts(&result.summary, &names) {
        report.white.name = parts.headers.white;
        report.black.name = parts.headers.black;
    }
}

pub async fn read(
    State(state): State<AppState>,
    user: AuthUser,
    Path(result_id): Path<u64>,
) -> AppResult<Json<ChessReviewState>> {
    read_throttle(&state, user.id)?;
    let result = reachable(&state, result_id, user.id).await?;
    let progress = progress_of(&state, result.result_id, user.id).await?;
    let mut report = report_of(&state, result.result_id).await?;
    if let Some(report) = report.as_mut() {
        if seated(&result, user.id) {
            super::chess_exercises::remember(&state, &result, report, Some(user.id)).await;
        }
        with_current_names(&state, &result, report).await;
    }
    Ok(Json(ChessReviewState { progress, report }))
}

pub async fn status(
    State(state): State<AppState>,
    user: AuthUser,
    Path(result_id): Path<u64>,
) -> AppResult<Json<Option<ChessReviewProgress>>> {
    read_throttle(&state, user.id)?;
    let result = reachable(&state, result_id, user.id).await?;
    Ok(Json(progress_of(&state, result.result_id, user.id).await?))
}

pub async fn pgn(
    State(state): State<AppState>,
    user: AuthUser,
    Path(result_id): Path<u64>,
) -> AppResult<Json<ChessReviewPgn>> {
    read_throttle(&state, user.id)?;
    let result = reachable(&state, result_id, user.id).await?;
    let report = report_of(&state, result.result_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let names = player_names(&state, &result.summary).await;
    let parts = chess::pgn_parts(&result.summary, &names).ok_or(AppError::NotFound)?;
    Ok(Json(ChessReviewPgn {
        pgn: annotated_pgn(&parts.headers, &report),
    }))
}

pub async fn card(
    State(state): State<AppState>,
    user: AuthUser,
    Path(result_id): Path<u64>,
) -> AppResult<Json<ChessReviewCard>> {
    read_throttle(&state, user.id)?;
    let result = reachable(&state, result_id, user.id).await?;
    if result.activity_id != CHESS_ACTIVITY {
        return Err(unreviewable());
    }
    let names = player_names(&state, &result.summary).await;
    let parts = chess::pgn_parts(&result.summary, &names).ok_or_else(unreviewable)?;
    let facts = chess_reviews::card_facts(&state.db.pool, result.result_id).await?;
    let played = u32::try_from(parts.moves.len()).unwrap_or(u32::MAX);
    let (status, opening, white, black, total) = match facts {
        Some(facts) => (
            Some(facts.status),
            facts
                .eco
                .zip(facts.opening)
                .map(|(eco, name)| ChessReviewCardOpening { eco, name }),
            facts.white_accuracy,
            facts.black_accuracy,
            facts.total_plies,
        ),
        None => (None, None, None, None, played),
    };
    Ok(Json(ChessReviewCard {
        result_id: result.result_id,
        status,
        white: ChessReviewCardPlayer {
            name: parts.headers.white,
            accuracy: white,
        },
        black: ChessReviewCardPlayer {
            name: parts.headers.black,
            accuracy: black,
        },
        opening,
        total_plies: total,
    }))
}

#[derive(Debug, Default, Deserialize)]
pub struct SessionResultQuery {
    #[serde(default, rename = "match")]
    pub match_no: Option<u32>,
}

pub async fn session_result(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
    Query(query): Query<SessionResultQuery>,
) -> AppResult<Json<ChessResultTarget>> {
    read_throttle(&state, user.id)?;
    let Some(result) = activity_results::latest_for_session(
        &state.db.pool,
        Snowflake::from_u64(session_id),
        CHESS_ACTIVITY,
        query.match_no,
    )
    .await?
    else {
        return Ok(Json(ChessResultTarget::default()));
    };
    let allowed = may_follow(&state, &result, user.id).await;
    Ok(Json(ChessResultTarget {
        result_id: allowed.then_some(result.result_id),
    }))
}
