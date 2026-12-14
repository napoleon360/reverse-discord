use super::activities::{player_names, sees};
use crate::activities::games::chess;
use crate::activities::games::chess::review::annotate::annotated_pgn;
use crate::activities::games::chess::review::game::ReviewGame;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::{activity_results, chess_reviews};
use rcord_proto::activity::{GameResult, CHESS_ACTIVITY};
use rcord_proto::chess_review::{
    ChessReport, ChessReviewPgn, ChessReviewProgress, ChessReviewRequest, ChessReviewState,
    CHESS_REVIEW_UNAVAILABLE, CHESS_REVIEW_UNAVAILABLE_CODE,
};
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::ProtoError;
use std::time::Duration;

pub const LAUNCH_LIMIT: u32 = 10;
pub const LAUNCH_WINDOW: Duration = Duration::from_secs(600);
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
        .layer(DefaultBodyLimit::max(BODY_MAX))
}

fn unreviewable() -> AppError {
    AppError::Proto(ProtoError::new(
        CHESS_REVIEW_UNAVAILABLE_CODE,
        CHESS_REVIEW_UNAVAILABLE,
    ))
}

fn seated(result: &GameResult, user_id: UserId) -> bool {
    result
        .summary
        .get("seats")
        .and_then(|seats| serde_json::from_value::<Vec<UserId>>(seats.clone()).ok())
        .is_some_and(|seats| seats.contains(&user_id))
}

async fn reachable(state: &AppState, result_id: u64, user_id: UserId) -> AppResult<GameResult> {
    let result = activity_results::get(&state.db.pool, Snowflake::from_u64(result_id))
        .await?
        .ok_or(AppError::Forbidden)?;
    if seated(&result, user_id) || sees(state, result.channel_id, result.guild_id, user_id).await {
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
    let names = player_names(&state, &result.summary).await;
    let game = ReviewGame::from_summary(&result.summary, &names).ok_or_else(unreviewable)?;
    let progress =
        crate::chess_review::request(&state, result.result_id, game, request.profile, user.id)
            .await?;
    Ok(Json(progress))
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
