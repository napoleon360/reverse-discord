use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::push::{decoded_key, send_to_user, valid_subscription_keys};
use crate::state::AppState;
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::push::{self as push_repo, NewSubscription, SubscribeOutcome};
use rcord_proto::push::{
    PushPayload, PushSubscribeRequest, PushSubscribed, PushUnsubscribeRequest, VapidPublicKey,
    PUSH_ENDPOINT_MAX_CHARS, PUSH_ENDPOINT_REFUSED_CODE, PUSH_KEY_REFUSED_CODE,
};
use rcord_proto::ProtoError;
use reqwest::Url;
use std::time::Duration;

const SUBSCRIBE_LIMIT: u32 = 10;
const SUBSCRIBE_WINDOW: Duration = Duration::from_secs(60);
const TEST_LIMIT: u32 = 3;
const TEST_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/push/vapid-public-key", get(public_key))
        .route("/push/subscribe", post(subscribe).delete(unsubscribe))
        .route("/push/test", post(test))
}

fn endpoint_refused(reason: impl Into<String>) -> AppError {
    AppError::Proto(ProtoError::new(PUSH_ENDPOINT_REFUSED_CODE, reason))
}

async fn checked_endpoint(state: &AppState, raw: &str) -> AppResult<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > PUSH_ENDPOINT_MAX_CHARS {
        return Err(endpoint_refused(format!(
            "the endpoint holds 1 to {PUSH_ENDPOINT_MAX_CHARS} characters"
        )));
    }
    let url = Url::parse(trimmed).map_err(|_| endpoint_refused("the endpoint is not a URL"))?;
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err(endpoint_refused(
            "the endpoint carries credentials or a fragment",
        ));
    }
    state
        .outbound
        .admits_resolved(&url)
        .await
        .map_err(|refusal| endpoint_refused(format!("the endpoint is refused: {refusal}")))?;
    Ok(url)
}

async fn public_key(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<VapidPublicKey>> {
    let key = state.push.key(&state).await?;
    Ok(Json(VapidPublicKey {
        public_key: key.public_base64(),
    }))
}

async fn subscribe(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PushSubscribeRequest>,
) -> AppResult<Json<PushSubscribed>> {
    state.throttle(
        &format!("push-subscribe:{}", user.id),
        SUBSCRIBE_LIMIT,
        SUBSCRIBE_WINDOW,
    )?;
    let endpoint = checked_endpoint(&state, &body.endpoint).await?;
    let p256dh = decoded_key(&body.keys.p256dh).unwrap_or_default();
    let auth = decoded_key(&body.keys.auth).unwrap_or_default();
    if !valid_subscription_keys(&p256dh, &auth) {
        return Err(AppError::Proto(ProtoError::new(
            PUSH_KEY_REFUSED_CODE,
            "p256dh must be an uncompressed P-256 point and auth 16 bytes",
        )));
    }
    let outcome = push_repo::subscribe(
        &state.db.pool,
        &NewSubscription {
            id: state.next_id().await,
            user_id: user.id,
            session_id: user.session_id,
            endpoint: endpoint.as_str(),
            p256dh: &p256dh,
            auth: &auth,
            now: i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX),
        },
    )
    .await?;
    match outcome {
        SubscribeOutcome::Stored { subscriptions } => Ok(Json(PushSubscribed { subscriptions })),
        SubscribeOutcome::Taken => Err(AppError::Forbidden),
    }
}

async fn unsubscribe(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PushUnsubscribeRequest>,
) -> AppResult<Json<PushSubscribed>> {
    let endpoint = Url::parse(body.endpoint.trim())
        .map(|url| url.to_string())
        .unwrap_or_else(|_| body.endpoint.trim().to_string());
    if !push_repo::unsubscribe(&state.db.pool, user.id, &endpoint).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(PushSubscribed {
        subscriptions: push_repo::count_for(&state.db.pool, user.id).await?,
    }))
}

async fn test(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<PushSubscribed>> {
    state.throttle(&format!("push-test:{}", user.id), TEST_LIMIT, TEST_WINDOW)?;
    let payload = PushPayload {
        title: "rcord".into(),
        body: "Les notifications fonctionnent sur cet appareil.".into(),
        url: "/".into(),
        tag: "push-test".into(),
        vip: false,
        silent: false,
    };
    let sent = send_to_user(&state, user.id, &payload).await?;
    Ok(Json(PushSubscribed {
        subscriptions: sent,
    }))
}
