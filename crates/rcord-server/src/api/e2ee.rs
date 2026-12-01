use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::e2ee_keys::{self, PublishOutcome, StoredKey};
use rcord_db::repos::{dms, users};
use rcord_proto::e2ee::{
    raw_point, validated_public_jwk, E2eeKey, E2eeKeyUpdateEvent, OpenSecretRequest, PublicKeyJwk,
    PublishKeyRequest, E2EE_KEY_CODE, E2EE_KEY_MISSING, E2EE_KEY_UPDATE,
};
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::social::DmChannel;
use rcord_proto::ProtoError;
use sha2::{Digest, Sha256};
use std::time::Duration;

const PUBLISH_LIMIT: u32 = 10;
const PUBLISH_WINDOW: Duration = Duration::from_secs(3_600);
const LOOKUP_LIMIT: u32 = 120;
const LOOKUP_WINDOW: Duration = Duration::from_secs(60);
const OPEN_LIMIT: u32 = 30;
const OPEN_WINDOW: Duration = Duration::from_secs(600);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/e2ee-key", get(own_key).put(publish))
        .route("/users/{user_id}/e2ee-key", get(peer_key))
        .route("/dms/secret", post(open_secret))
}

pub fn key_id(jwk: &PublicKeyJwk) -> Option<String> {
    let point = raw_point(jwk)?;
    let digest = Sha256::digest(&point);
    Some(hex::encode(&digest[..8]))
}

fn presented(stored: StoredKey) -> AppResult<E2eeKey> {
    let public_key_jwk: PublicKeyJwk = serde_json::from_str(&stored.public_key_jwk)
        .map_err(|error| AppError::Anyhow(error.into()))?;
    let key_id = key_id(&public_key_jwk)
        .ok_or_else(|| AppError::Anyhow(anyhow::anyhow!("stored e2ee key is malformed")))?;
    Ok(E2eeKey {
        user_id: stored.user_id,
        public_key_jwk,
        key_id,
        updated_at: stored.updated_at,
    })
}

pub(crate) async fn current_key(state: &AppState, user_id: UserId) -> AppResult<Option<E2eeKey>> {
    match e2ee_keys::get(&state.db.pool, user_id).await? {
        Some(stored) => presented(stored).map(Some),
        None => Ok(None),
    }
}

fn missing_key() -> AppError {
    AppError::Proto(ProtoError::new(E2EE_KEY_CODE, E2EE_KEY_MISSING))
}

pub async fn own_key(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Option<E2eeKey>>> {
    Ok(Json(current_key(&state, user.id).await?))
}

fn announce_key(state: &AppState, user_id: UserId, key_id: &str, partners: &[(ChannelId, UserId)]) {
    let mut recipients: Vec<UserId> = vec![user_id];
    for (_, partner) in partners {
        if !recipients.contains(partner) {
            recipients.push(*partner);
        }
    }
    let event = E2eeKeyUpdateEvent {
        user_id,
        key_id: Some(key_id.to_string()),
        dm_ids: partners.iter().map(|(dm_id, _)| *dm_id).collect(),
    };
    let payload = GatewayEvent::payload(&event);
    for delivery in GatewayEvent::users(&recipients, E2EE_KEY_UPDATE, &payload) {
        let _ = state.events.send(delivery);
    }
}

pub async fn publish(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PublishKeyRequest>,
) -> AppResult<Json<E2eeKey>> {
    state.throttle(
        &format!("e2ee-publish:{}", user.id),
        PUBLISH_LIMIT,
        PUBLISH_WINDOW,
    )?;
    let jwk = validated_public_jwk(&body.public_key_jwk)
        .map_err(|issue| AppError::BadRequest(issue.message()))?;
    let canonical = serde_json::to_string(&jwk).map_err(|error| AppError::Anyhow(error.into()))?;
    let replacing = e2ee_keys::get(&state.db.pool, user.id)
        .await?
        .is_some_and(|stored| stored.public_key_jwk != canonical);
    if replacing {
        crate::hardening::require_sudo(&user)?;
    }
    let now = crate::api::messages::now_secs();
    let outcome = e2ee_keys::publish(&state.db.pool, user.id, &canonical, now).await?;
    let key = current_key(&state, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    if outcome != PublishOutcome::Unchanged {
        let partners: Vec<(ChannelId, UserId)> =
            e2ee_keys::secret_partners(&state.db.pool, user.id)
                .await?
                .into_iter()
                .map(|partner| (partner.dm_id, partner.user_id))
                .collect();
        announce_key(&state, user.id, &key.key_id, &partners);
    }
    Ok(Json(key))
}

pub async fn peer_key(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<u64>,
) -> AppResult<Json<E2eeKey>> {
    state.throttle(
        &format!("e2ee-lookup:{}", user.id),
        LOOKUP_LIMIT,
        LOOKUP_WINDOW,
    )?;
    let target = UserId::from_u64(user_id);
    let shares_secret = e2ee_keys::secret_partners(&state.db.pool, user.id)
        .await?
        .iter()
        .any(|partner| partner.user_id == target);
    if !shares_secret && !users::profile_visible(&state.db.pool, user.id, target).await? {
        return Err(AppError::NotFound);
    }
    current_key(&state, target)
        .await?
        .map(Json)
        .ok_or(AppError::NotFound)
}

pub async fn open_secret(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<OpenSecretRequest>,
) -> AppResult<Json<DmChannel>> {
    if body.recipient_id == user.id {
        return Err(AppError::BadRequest(
            "a secret conversation needs another participant".into(),
        ));
    }
    state.throttle(&format!("dm-open:{}", user.id), OPEN_LIMIT, OPEN_WINDOW)?;
    super::dms::admit_direct(&state, user.id, body.recipient_id).await?;
    if current_key(&state, user.id).await?.is_none()
        || current_key(&state, body.recipient_id).await?.is_none()
    {
        return Err(missing_key());
    }
    let new_id = state.next_id().await;
    let (dm_id, _) = dms::open_secret(&state.db.pool, new_id, user.id, body.recipient_id).await?;
    let channel = dms::get(&state.db.pool, dm_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(channel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_ids_are_the_first_eight_bytes_of_the_sha256_of_the_raw_point() {
        let jwk = PublicKeyJwk {
            kty: "EC".into(),
            crv: "P-256".into(),
            x: "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU".into(),
            y: "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0".into(),
        };
        assert_eq!(key_id(&jwk).as_deref(), Some("dcd2446ca98830c8"));
        let broken = PublicKeyJwk {
            x: "AAAA".into(),
            ..jwk
        };
        assert_eq!(key_id(&broken), None);
    }
}
