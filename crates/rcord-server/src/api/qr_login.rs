use super::auth::passwordless_session;
use crate::auth::session::SessionContext;
use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use rcord_db::repos::qr_logins::{self, NewQrLogin, QrState};
use rcord_db::repos::sessions;
use rcord_proto::account::{
    browser_label, qr_token_of, well_formed_token, QrDecisionRequest, QrLoginStart, QrLoginState,
    QrPoll, QrPollRequest, QrRequester, QrScan, QrScanRequest, QR_LOGIN_EXPIRED,
    QR_LOGIN_EXPIRED_CODE, QR_LOGIN_PREFIX, QR_LOGIN_TTL_SECS,
};
use rcord_proto::ids::Snowflake;
use rcord_proto::rest::SessionResponse;
use rcord_proto::ProtoError;
use std::collections::HashMap;
use std::sync::Mutex;

pub const DELIVERY_WINDOW_SECS: i64 = 60;

struct Pending {
    headers: HeaderMap,
    session: SessionResponse,
    until: i64,
}

#[derive(Default)]
pub struct Deliveries {
    pending: Mutex<HashMap<i64, Pending>>,
}

impl Deliveries {
    fn put(&self, id: i64, headers: HeaderMap, session: SessionResponse, until: i64) {
        let now = AppState::now_secs() as i64;
        let mut pending = self
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        pending.retain(|_, waiting| waiting.until > now);
        pending.insert(
            id,
            Pending {
                headers,
                session,
                until,
            },
        );
    }

    fn take(&self, id: i64) -> Option<(HeaderMap, SessionResponse)> {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&id)
            .map(|waiting| (waiting.headers, waiting.session))
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/qr/start", post(start))
        .route("/auth/qr/poll", post(poll))
        .route("/auth/qr/withdraw", post(withdraw))
        .route("/auth/qr/scan", post(scan))
        .route("/auth/qr/approve", post(approve))
        .route("/auth/qr/cancel", post(cancel))
}

fn expired() -> AppError {
    AppError::Proto(ProtoError::new(QR_LOGIN_EXPIRED_CODE, QR_LOGIN_EXPIRED))
}

fn digest(secret: &str) -> String {
    sessions::token_hash(secret)
}

fn raw_id(id: Snowflake) -> i64 {
    id.as_u64() as i64
}

pub async fn start(
    State(state): State<AppState>,
    context: SessionContext,
) -> AppResult<Json<QrLoginStart>> {
    let qr_token = generate_token();
    let poll_secret = generate_token();
    let id = state.next_id().await;
    let now = AppState::now_secs() as i64;
    let expires_at = now.saturating_add(QR_LOGIN_TTL_SECS);
    qr_logins::insert(
        &state.db.pool,
        NewQrLogin {
            id: raw_id(id),
            qr_hash: &digest(&qr_token),
            poll_hash: &digest(&poll_secret),
            requester_ip: context.ip_addr.as_deref(),
            requester_agent: context.user_agent.as_deref(),
            now,
            expires_at,
        },
    )
    .await?;
    Ok(Json(QrLoginStart {
        challenge_id: id,
        qr_uri: format!("{QR_LOGIN_PREFIX}{qr_token}"),
        qr_token,
        poll_secret,
        expires_at,
    }))
}

fn reported(state: QrState, expires_at: i64, now: i64) -> QrLoginState {
    match state {
        QrState::Cancelled => QrLoginState::Cancelled,
        QrState::Consumed => QrLoginState::Expired,
        _ if expires_at <= now => QrLoginState::Expired,
        QrState::Pending => QrLoginState::Pending,
        QrState::Scanned => QrLoginState::Scanned,
        QrState::Approved => QrLoginState::Pending,
    }
}

pub async fn poll(
    State(state): State<AppState>,
    Json(body): Json<QrPollRequest>,
) -> AppResult<(HeaderMap, Json<QrPoll>)> {
    let secret = body.poll_secret.trim().to_ascii_lowercase();
    if !well_formed_token(&secret) {
        return Err(expired());
    }
    let id = raw_id(body.challenge_id);
    let now = AppState::now_secs() as i64;
    let polled = qr_logins::poll(&state.db.pool, id, &digest(&secret), now)
        .await?
        .ok_or_else(expired)?;
    if polled.session_id.is_some() {
        return match state.qr_deliveries.take(id) {
            Some((headers, session)) => Ok((
                headers,
                Json(QrPoll {
                    state: QrLoginState::Approved,
                    expires_at: polled.expires_at,
                    session: Some(session),
                }),
            )),
            None => {
                qr_logins::revoke_undelivered(&state.db.pool, id).await?;
                Ok((
                    HeaderMap::new(),
                    Json(QrPoll {
                        state: QrLoginState::Expired,
                        expires_at: polled.expires_at,
                        session: None,
                    }),
                ))
            }
        };
    }
    if polled.state == QrState::Approved && polled.expires_at <= now {
        state.qr_deliveries.take(id);
        qr_logins::revoke_undelivered(&state.db.pool, id).await?;
    }
    Ok((
        HeaderMap::new(),
        Json(QrPoll {
            state: reported(polled.state, polled.expires_at, now),
            expires_at: polled.expires_at,
            session: None,
        }),
    ))
}

pub async fn withdraw(
    State(state): State<AppState>,
    Json(body): Json<QrPollRequest>,
) -> AppResult<StatusCode> {
    let secret = body.poll_secret.trim().to_ascii_lowercase();
    if !well_formed_token(&secret) {
        return Err(expired());
    }
    let now = AppState::now_secs() as i64;
    qr_logins::cancel_by_requester(
        &state.db.pool,
        raw_id(body.challenge_id),
        &digest(&secret),
        now,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn scan(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<QrScanRequest>,
) -> AppResult<Json<QrScan>> {
    let token = qr_token_of(&body.qr_token).ok_or_else(expired)?;
    let now = AppState::now_secs() as i64;
    let scanned = qr_logins::scan(&state.db.pool, &digest(&token), user.id, now)
        .await?
        .ok_or_else(expired)?;
    Ok(Json(QrScan {
        challenge_id: Snowflake::from_u64(scanned.id as u64),
        requester: QrRequester {
            browser: browser_label(scanned.requester_agent.as_deref()),
            ip_addr: scanned.requester_ip,
            user_agent: scanned.requester_agent,
        },
        expires_at: scanned.expires_at,
    }))
}

pub async fn approve(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<QrDecisionRequest>,
) -> AppResult<StatusCode> {
    let id = raw_id(body.challenge_id);
    let now = AppState::now_secs() as i64;
    let until = now.saturating_add(DELIVERY_WINDOW_SECS);
    let claimed = qr_logins::claim(&state.db.pool, id, user.id, now, until)
        .await?
        .ok_or_else(expired)?;
    let context = SessionContext {
        user_agent: claimed.requester_agent.clone(),
        ip_addr: claimed.requester_ip.clone(),
    };
    let issued = match passwordless_session(&state, user.id, &context, None, false).await {
        Ok(issued) => issued,
        Err(error) => {
            qr_logins::abandon(&state.db.pool, id).await?;
            return Err(error);
        }
    };
    let (session_id, (headers, Json(session))) = issued;
    state.qr_deliveries.put(id, headers, session, until);
    qr_logins::attach_session(&state.db.pool, id, session_id).await?;
    crate::system::notify(
        &state,
        user.id,
        crate::system::Notice::QrLoginApproved {
            address: claimed.requester_ip,
            agent: claimed.requester_agent,
        },
    );
    Ok(StatusCode::NO_CONTENT)
}

pub async fn cancel(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<QrDecisionRequest>,
) -> AppResult<StatusCode> {
    let now = AppState::now_secs() as i64;
    let cancelled =
        qr_logins::cancel_by_scanner(&state.db.pool, raw_id(body.challenge_id), user.id, now)
            .await?;
    if cancelled {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(expired())
    }
}
