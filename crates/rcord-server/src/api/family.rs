use super::safety::{refusal, tell};
use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use crate::system::{self, Notice};
use axum::extract::{Path, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderName, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use rcord_db::repos::family::{self, Accepted, Joined, Moment, Pair, Standing};
use rcord_db::repos::{safety, sessions, users};
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::safety::{
    family_code_of, FamilyCode, FamilyLink, FamilyOverview, FamilySetting, FamilyUpdateEvent,
    JoinFamilyRequest, UpdateFamilyLinkRequest, FAMILY_CODE_INVALID, FAMILY_CODE_INVALID_CODE,
    FAMILY_CODE_PREFIX, FAMILY_CODE_TTL_SECS, FAMILY_REFUSED, FAMILY_REFUSED_CODE, FAMILY_UPDATE,
};
use std::time::Duration;

const CODE_LIMIT: u32 = 6;
const JOIN_LIMIT: u32 = 8;
const LINK_LIMIT: u32 = 20;
const VIEW_LIMIT: u32 = 60;
const WINDOW: Duration = Duration::from_secs(600);
const PRIVATE: [(HeaderName, &str); 1] = [(CACHE_CONTROL, "private, no-store")];

type Unkept<T> = ([(HeaderName, &'static str); 1], Json<T>);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/family/links", get(list).post(join))
        .route("/family/code", post(issue).delete(withdraw))
        .route("/family/links/{link_id}", put(lock).delete(end))
        .route("/family/links/{link_id}/accept", post(accept))
        .route("/family/links/{link_id}/overview", get(overview))
}

fn now() -> i64 {
    AppState::now_secs() as i64
}

fn invalid_code() -> AppError {
    refusal(FAMILY_CODE_INVALID_CODE, FAMILY_CODE_INVALID)
}

fn refused() -> AppError {
    refusal(FAMILY_REFUSED_CODE, FAMILY_REFUSED)
}

async fn name_of(state: &AppState, user_id: UserId) -> AppResult<String> {
    Ok(users::find_by_id(&state.db.pool, user_id)
        .await?
        .map(|user| user.display_name.unwrap_or(user.username))
        .unwrap_or_default())
}

async fn announce(state: &AppState, pair: Pair, ended: bool) -> AppResult<()> {
    let payload = GatewayEvent::payload(&FamilyUpdateEvent {
        link_id: pair.link_id,
        ended,
    });
    for event in GatewayEvent::users(&[pair.parent_id, pair.youth_id], FAMILY_UPDATE, &payload) {
        let _ = state.events.send(event);
    }
    let settings = safety::settings(&state.db.pool, pair.youth_id).await?;
    tell(state, pair.youth_id, settings);
    Ok(())
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Unkept<Vec<FamilyLink>>> {
    let links = family::links(&state.db.pool, user.id, now()).await?;
    Ok((PRIVATE, Json(links)))
}

pub async fn issue(State(state): State<AppState>, user: AuthUser) -> AppResult<Unkept<FamilyCode>> {
    state.throttle(&format!("family-code:{}", user.id), CODE_LIMIT, WINDOW)?;
    let code = generate_token();
    let now = now();
    let expires_at = now.saturating_add(FAMILY_CODE_TTL_SECS);
    let hash = sessions::token_hash(&code);
    match family::issue_code(&state.db.pool, user.id, &hash, now, expires_at).await? {
        Standing::Refused => Err(refused()),
        Standing::Free => Ok((
            PRIVATE,
            Json(FamilyCode {
                qr_text: format!("{FAMILY_CODE_PREFIX}{code}"),
                code,
                expires_at,
            }),
        )),
    }
}

pub async fn withdraw(State(state): State<AppState>, user: AuthUser) -> AppResult<StatusCode> {
    family::cancel_code(&state.db.pool, user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<JoinFamilyRequest>,
) -> AppResult<StatusCode> {
    state.throttle(&format!("family-join:{}", user.id), JOIN_LIMIT, WINDOW)?;
    let code = family_code_of(&body.code).ok_or_else(invalid_code)?;
    let link_id = state.next_id().await;
    let hash = sessions::token_hash(&code);
    match family::join(&state.db.pool, user.id, &hash, link_id, now()).await? {
        Joined::ParentRefused => Err(refused()),
        Joined::CodeRefused => Err(invalid_code()),
        Joined::Requested { link_id, youth_id } => {
            let pair = Pair {
                link_id,
                parent_id: user.id,
                youth_id,
                active: false,
            };
            announce(&state, pair, false).await?;
            let name = name_of(&state, user.id).await?;
            system::notify(&state, youth_id, Notice::FamilyRequested { name });
            Ok(StatusCode::NO_CONTENT)
        }
    }
}

pub async fn accept(
    State(state): State<AppState>,
    user: AuthUser,
    Path(link_id): Path<u64>,
) -> AppResult<StatusCode> {
    state.throttle(&format!("family-link:{}", user.id), LINK_LIMIT, WINDOW)?;
    let link_id = Snowflake::from_u64(link_id);
    match family::accept(&state.db.pool, user.id, link_id, now()).await? {
        Accepted::Unknown => Err(AppError::Forbidden),
        Accepted::Refused => Err(refused()),
        Accepted::Linked { parent_id } => {
            let pair = Pair {
                link_id,
                parent_id,
                youth_id: user.id,
                active: true,
            };
            announce(&state, pair, false).await?;
            for (told, other) in [(parent_id, user.id), (user.id, parent_id)] {
                let name = name_of(&state, other).await?;
                system::notify(&state, told, Notice::FamilyLinked { name });
            }
            Ok(StatusCode::NO_CONTENT)
        }
    }
}

pub async fn end(
    State(state): State<AppState>,
    user: AuthUser,
    Path(link_id): Path<u64>,
) -> AppResult<StatusCode> {
    let ended = family::end(&state.db.pool, user.id, Snowflake::from_u64(link_id))
        .await?
        .ok_or(AppError::Forbidden)?;
    farewell(&state, &[ended]).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn farewell(state: &AppState, ended: &[Pair]) -> AppResult<()> {
    for pair in ended {
        announce(state, *pair, true).await?;
        for (told, other) in [
            (pair.parent_id, pair.youth_id),
            (pair.youth_id, pair.parent_id),
        ] {
            let name = name_of(state, other).await?;
            system::notify(
                state,
                told,
                Notice::FamilyEnded {
                    name,
                    linked: pair.active,
                },
            );
        }
    }
    Ok(())
}

pub async fn lock(
    State(state): State<AppState>,
    user: AuthUser,
    Path(link_id): Path<u64>,
    Json(body): Json<UpdateFamilyLinkRequest>,
) -> AppResult<StatusCode> {
    state.throttle(&format!("family-link:{}", user.id), LINK_LIMIT, WINDOW)?;
    let link_id = Snowflake::from_u64(link_id);
    let pool = &state.db.pool;
    if family::active(pool, user.id, link_id)
        .await?
        .is_none_or(|pair| pair.parent_id != user.id)
    {
        return Err(AppError::Forbidden);
    }
    let pair = family::set_locked(pool, user.id, link_id, body.locked)
        .await?
        .ok_or_else(refused)?;
    announce(&state, pair, false).await?;
    let name = name_of(&state, user.id).await?;
    system::notify(
        &state,
        pair.youth_id,
        Notice::FamilyLock {
            name,
            locked: body.locked,
        },
    );
    Ok(StatusCode::NO_CONTENT)
}

pub async fn overview(
    State(state): State<AppState>,
    user: AuthUser,
    Path(link_id): Path<u64>,
) -> AppResult<Unkept<FamilyOverview>> {
    state.throttle(&format!("family-view:{}", user.id), VIEW_LIMIT, WINDOW)?;
    let pair = family::active(&state.db.pool, user.id, Snowflake::from_u64(link_id))
        .await?
        .ok_or(AppError::Forbidden)?;
    let shared = family::overview(&state.db.pool, pair.link_id, now())
        .await?
        .ok_or(AppError::Forbidden)?;
    Ok((PRIVATE, Json(shared)))
}

pub(crate) async fn witness(state: &AppState, youth: UserId, moment: Moment) {
    if let Err(error) = family::record(&state.db.pool, youth, moment, now()).await {
        tracing::warn!(%error, "a shared family moment could not be kept");
    }
}

pub(crate) async fn befriended(state: &AppState, one: UserId, other: UserId) {
    witness(state, one, Moment::Friend(other)).await;
    witness(state, other, Moment::Friend(one)).await;
}

pub(crate) async fn call_filmed(state: &AppState, youth: UserId) {
    if let Err(error) = family::call_became_video(&state.db.pool, youth, now()).await {
        tracing::warn!(%error, "a shared family call could not be counted as video");
    }
}

pub(crate) const fn setting_of(notice: &Notice) -> Option<FamilySetting> {
    match notice {
        Notice::PasswordChanged { .. }
        | Notice::PasswordReset
        | Notice::PasswordResetByEmail { .. } => Some(FamilySetting::Password),
        Notice::TotpEnabled | Notice::TotpDisabled | Notice::BackupCodesRegenerated => {
            Some(FamilySetting::TwoFactor)
        }
        Notice::EmailChanged | Notice::EmailRemoved => Some(FamilySetting::Email),
        Notice::PasskeyAdded { .. } | Notice::PasskeyRemoved { .. } => {
            Some(FamilySetting::Passkeys)
        }
        _ => None,
    }
}
