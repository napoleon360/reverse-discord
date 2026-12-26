use super::admin::{throttle, InstanceAdmin};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_rights::Cut;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::{notices as repo, sessions};
use rcord_proto::ids::MessageId;
use rcord_proto::notices::{
    Changelog, HealthReportPatch, HealthReportSent, HealthReportSettings, LoginAlertState,
    SystemCard, SystemCardAction, SystemCardUpdateEvent, SYSTEM_CARD_UPDATE,
};
use serde::Deserialize;
use std::time::Duration;
use tracing::info;

const NOTICE_LIMIT: u32 = 20;
const MINUTE: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/system/notices/{message_id}/acknowledge",
            post(acknowledge_notice),
        )
        .route(
            "/system/notices/{message_id}/revoke-session",
            post(revoke_notice_session),
        )
        .route("/system/changelog", get(changelog))
        .route(
            "/admin/health-report",
            get(health_settings).patch(update_health_settings),
        )
        .route("/admin/health-report/send", post(send_health_report))
}

async fn owned_login_card(
    state: &AppState,
    user: &AuthUser,
    message_id: u64,
) -> AppResult<repo::LoginCard> {
    state.throttle(&format!("system-notice:{}", user.id), NOTICE_LIMIT, MINUTE)?;
    let card = repo::login_card(&state.db.pool, MessageId::from_u64(message_id))
        .await?
        .ok_or(AppError::NotFound)?;
    if card.owner != user.id {
        return Err(AppError::Forbidden);
    }
    Ok(card)
}

fn announce_card(state: &AppState, user: &AuthUser, action: &SystemCardAction) {
    let _ = state.events.send(GatewayEvent::user(
        user.id,
        SYSTEM_CARD_UPDATE,
        GatewayEvent::payload(&SystemCardUpdateEvent {
            dm_id: action.dm_id,
            message_id: action.message_id,
            card: action.card.clone(),
        }),
    ));
}

async fn settled(
    state: &AppState,
    user: &AuthUser,
    message_id: u64,
    signed_out: bool,
) -> AppResult<SystemCardAction> {
    let card = repo::login_card(&state.db.pool, MessageId::from_u64(message_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let action = SystemCardAction {
        dm_id: card.dm_id,
        message_id: MessageId::from_u64(message_id),
        card: SystemCard::LoginAlert {
            session_id: card.session_id,
            state: card.state,
        },
        signed_out,
    };
    announce_card(state, user, &action);
    Ok(action)
}

async fn acknowledge_notice(
    State(state): State<AppState>,
    user: AuthUser,
    Path(message_id): Path<u64>,
) -> AppResult<Json<SystemCardAction>> {
    owned_login_card(&state, &user, message_id).await?;
    repo::set_login_state(
        &state.db.pool,
        MessageId::from_u64(message_id),
        &[LoginAlertState::Pending],
        LoginAlertState::Acknowledged,
        AppState::now_secs() as i64,
    )
    .await?;
    Ok(Json(settled(&state, &user, message_id, false).await?))
}

async fn revoke_notice_session(
    State(state): State<AppState>,
    user: AuthUser,
    Path(message_id): Path<u64>,
) -> AppResult<Json<SystemCardAction>> {
    let card = owned_login_card(&state, &user, message_id).await?;
    let revoked = Change::of(&state, Mark::Person(user.id))
        .write(sessions::revoke_by_id(
            &state.db.pool,
            user.id,
            card.session_id,
        ))
        .await?;
    if revoked {
        super::account::announce_revocation(&state, user.id, Cut::Session(card.session_id));
        info!(user_id = %user.id, session_id = %card.session_id, "session revoked from a login alert");
    }
    repo::set_login_state(
        &state.db.pool,
        MessageId::from_u64(message_id),
        &[LoginAlertState::Pending, LoginAlertState::Acknowledged],
        LoginAlertState::Revoked,
        AppState::now_secs() as i64,
    )
    .await?;
    let signed_out = card.session_id == user.session_id;
    Ok(Json(settled(&state, &user, message_id, signed_out).await?))
}

#[derive(Debug, Default, Deserialize)]
struct ChangelogQuery {
    since: Option<String>,
}

async fn changelog(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(query): Query<ChangelogQuery>,
) -> Json<Changelog> {
    Json(crate::changelog::changelog_for(
        &state.server_version,
        query.since.as_deref(),
    ))
}

async fn health_settings(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<HealthReportSettings>> {
    throttle(&state, &admin)?;
    Ok(Json(repo::health_report_settings(&state.db.pool).await?))
}

async fn update_health_settings(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Json(patch): Json<HealthReportPatch>,
) -> AppResult<Json<HealthReportSettings>> {
    throttle(&state, &admin)?;
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "enabled or interval_days is required".into(),
        ));
    }
    let current = repo::health_report_settings(&state.db.pool).await?;
    let next = patch
        .apply_to(&current, AppState::now_secs() as i64)
        .map_err(|issue| AppError::BadRequest(issue.into()))?;
    repo::save_health_report_settings(&state.db.pool, &next).await?;
    info!(admin_id = %admin.id, enabled = next.enabled, interval_days = next.interval_days, "health report settings changed");
    Ok(Json(next))
}

async fn send_health_report(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<HealthReportSent>> {
    throttle(&state, &admin)?;
    state.throttle(&format!("health-report:{}", admin.id), 3, MINUTE)?;
    Ok(Json(crate::health::send_and_announce(&state).await?))
}
