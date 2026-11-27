use super::admin::{throttle, InstanceAdmin};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::system::{self, Notice};
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::system as repo;
use rcord_proto::ids::UserId;
use rcord_proto::system::{
    announcement_problem, AdminWarningRequest, CreateSystemAnnouncementRequest, SystemAnnouncement,
    ANNOUNCEMENTS_LISTED, WARNING_REASON_MAX_CHARS,
};
use std::time::Duration;
use tracing::info;

const GLOBAL_LIMIT: u32 = 1;
const GLOBAL_WINDOW: Duration = Duration::from_secs(60);
const TARGETED_LIMIT: u32 = 30;
const TARGETED_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/system-announcements", get(history).post(create))
        .route("/admin/users/{user_id}/warnings", post(warn_user))
}

pub async fn history(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<Vec<SystemAnnouncement>>> {
    throttle(&state, &admin)?;
    Ok(Json(
        repo::announcements(&state.db.pool, ANNOUNCEMENTS_LISTED).await?,
    ))
}

pub async fn create(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Json(body): Json<CreateSystemAnnouncementRequest>,
) -> AppResult<Json<SystemAnnouncement>> {
    if body.target_user_id.is_none() {
        admin.require_sudo()?;
    }
    throttle(&state, &admin)?;
    if let Some(issue) = announcement_problem(&body.title, &body.body) {
        return Err(AppError::BadRequest(issue.message().into()));
    }
    match body.target_user_id {
        None => state.throttle("system-announcement:global", GLOBAL_LIMIT, GLOBAL_WINDOW)?,
        Some(_) => state.throttle(
            &format!("system-announcement:targeted:{}", admin.id),
            TARGETED_LIMIT,
            TARGETED_WINDOW,
        )?,
    }
    if system::account_id(&state).await?.is_none() {
        system::ensure(&state).await?;
    }
    Ok(Json(system::announce(&state, admin.id, &body).await?))
}

pub async fn warn_user(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(user_id): Path<u64>,
    Json(body): Json<AdminWarningRequest>,
) -> AppResult<&'static str> {
    let target = UserId::from_u64(user_id);
    let reason = body.reason.trim();
    if reason.is_empty() || reason.chars().count() > WARNING_REASON_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "reason: 1 to {WARNING_REASON_MAX_CHARS} characters"
        )));
    }
    throttle(&state, &admin)?;
    system::refuse_system(&state, target).await?;
    repo::reachable(&state.db.pool, target)
        .await?
        .ok_or(AppError::NotFound)?;
    if system::account_id(&state).await?.is_none() {
        system::ensure(&state).await?;
    }
    info!(admin_id = %admin.id, user_id = %target, "instance warning sent");
    system::notify(
        &state,
        target,
        Notice::Warned {
            reason: reason.to_string(),
        },
    );
    Ok("ok")
}
