use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use rcord_db::repos::e2ee_devices::{
    self as repo, ListOutcome, NewOneTimePrekey, NewSignedPrekey, PrekeyRefusal, Stock,
    StoredDevice, StoredDeviceList,
};
use rcord_db::repos::e2ee_keys;
use rcord_proto::e2ee::{
    decode_base64url, is_key_id, raw_point, validated_public_jwk, PublicKeyJwk, E2EE_KEY_CODE,
    E2EE_KEY_MISSING,
};
use rcord_proto::e2ee_devices::{
    parse_device_list, prekey_statement, valid_prekey_id, ClaimBundlesRequest, ClaimedBundles,
    E2eeDeviceList, E2eeDevicesUpdateEvent, E2eePrekeysLowEvent, OneTimePrekey, PrekeyBundle,
    PrekeyStock, PublishPrekeysRequest, SignedDeviceList, SignedPrekey, E2EE_BAD_SIGNATURE,
    E2EE_DEVICES_MAX, E2EE_DEVICES_UPDATE, E2EE_DEVICE_CODE, E2EE_DEVICE_NOT_LISTED,
    E2EE_LIST_MISMATCH, E2EE_LIST_ROLLBACK, E2EE_ONE_TIME_UPLOAD_MAX, E2EE_PREKEYS_LOW,
    E2EE_PREKEYS_LOW_MARK, E2EE_PREKEY_STOCK_FULL, E2EE_PREKEY_TAKEN, E2EE_SIGNATURE_BYTES,
    E2EE_SIGNING_MISSING,
};
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::ProtoError;
use std::time::Duration;

const LIST_LIMIT: u32 = 30;
const LIST_WINDOW: Duration = Duration::from_secs(3_600);
const PREKEY_LIMIT: u32 = 60;
const PREKEY_WINDOW: Duration = Duration::from_secs(3_600);
const CLAIM_LIMIT: u32 = 30;
const CLAIM_WINDOW: Duration = Duration::from_secs(600);
const CLAIM_PAIR_LIMIT: u32 = 10;
const CLAIM_PAIR_WINDOW: Duration = Duration::from_secs(600);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/users/@me/e2ee-devices",
            get(own_devices).put(publish_devices),
        )
        .route("/users/{user_id}/e2ee-devices", get(peer_devices))
        .route(
            "/users/@me/e2ee-devices/{device_id}/prekeys",
            get(own_prekeys).put(publish_prekeys),
        )
        .route("/users/{user_id}/e2ee-bundles", post(claim_bundles))
}

fn device_error(message: &str) -> AppError {
    AppError::Proto(ProtoError::new(E2EE_DEVICE_CODE, message))
}

pub fn signature_verifies(signer: &PublicKeyJwk, message: &[u8], signature: &[u8]) -> bool {
    let Some(point) = raw_point(signer) else {
        return false;
    };
    let Ok(key) = VerifyingKey::from_sec1_bytes(&point) else {
        return false;
    };
    let Ok(signature) = Signature::from_slice(signature) else {
        return false;
    };
    key.verify(message, &signature).is_ok()
}

struct Identity {
    key_id: String,
    signing: PublicKeyJwk,
    signing_id: String,
}

async fn identity(state: &AppState, user_id: UserId) -> AppResult<Identity> {
    let stored = e2ee_keys::get(&state.db.pool, user_id)
        .await?
        .ok_or_else(|| AppError::Proto(ProtoError::new(E2EE_KEY_CODE, E2EE_KEY_MISSING)))?;
    let (_, key_id) = super::e2ee::stored_jwk(&stored.public_key_jwk)?;
    let signing_text = stored
        .signing_key_jwk
        .ok_or_else(|| device_error(E2EE_SIGNING_MISSING))?;
    let (signing, signing_id) = super::e2ee::stored_jwk(&signing_text)?;
    Ok(Identity {
        key_id,
        signing,
        signing_id,
    })
}

fn presented_list(user_id: UserId, stored: StoredDeviceList) -> E2eeDeviceList {
    E2eeDeviceList {
        user_id,
        version: stored.version,
        payload: stored.payload,
        signature: stored.signature,
        updated_at: stored.updated_at,
    }
}

fn presented_stock(device_id: &str, stock: Stock) -> PrekeyStock {
    PrekeyStock {
        device_id: device_id.to_string(),
        signed_prekey_id: stock.signed_prekey_id,
        signed_prekey_created_at: stock.signed_prekey_created_at,
        one_time_prekeys: stock.one_time_prekeys,
        highest_one_time_prekey_id: stock.one_time_high,
    }
}

fn checked_device_id(device_id: &str) -> AppResult<()> {
    if is_key_id(device_id) {
        Ok(())
    } else {
        Err(AppError::BadRequest(
            "device ids are 16 lowercase hexadecimal characters".into(),
        ))
    }
}

pub async fn own_devices(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Option<E2eeDeviceList>>> {
    Ok(Json(
        repo::device_list(&state.db.pool, user.id)
            .await?
            .map(|stored| presented_list(user.id, stored)),
    ))
}

pub async fn peer_devices(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<u64>,
) -> AppResult<Json<Option<E2eeDeviceList>>> {
    super::e2ee::lookup_throttle(&state, user.id)?;
    let target = UserId::from_u64(user_id);
    if !super::e2ee::key_visible(&state, user.id, target).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(
        repo::device_list(&state.db.pool, target)
            .await?
            .map(|stored| presented_list(target, stored)),
    ))
}

fn announce_devices(
    state: &AppState,
    user_id: UserId,
    version: u64,
    partners: &[(ChannelId, UserId)],
) {
    let mut recipients: Vec<UserId> = vec![user_id];
    for (_, partner) in partners {
        if !recipients.contains(partner) {
            recipients.push(*partner);
        }
    }
    let event = E2eeDevicesUpdateEvent {
        user_id,
        version: Some(version),
        dm_ids: partners.iter().map(|(dm_id, _)| *dm_id).collect(),
    };
    let payload = GatewayEvent::payload(&event);
    for delivery in GatewayEvent::users(&recipients, E2EE_DEVICES_UPDATE, &payload) {
        let _ = state.events.send(delivery);
    }
}

pub async fn publish_devices(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SignedDeviceList>,
) -> AppResult<Json<E2eeDeviceList>> {
    state.throttle(
        &format!("e2ee-devices:{}", user.id),
        LIST_LIMIT,
        LIST_WINDOW,
    )?;
    let parsed = parse_device_list(&body).map_err(|issue| device_error(issue.message()))?;
    let identity = identity(&state, user.id).await?;
    if parsed.user_id != user.id.as_u64().to_string()
        || parsed.identity_key_id != identity.key_id
        || parsed.signing_key_id != identity.signing_id
    {
        return Err(device_error(E2EE_LIST_MISMATCH));
    }
    if parsed
        .devices
        .iter()
        .any(|device| super::e2ee::key_id(&device.key).as_deref() != Some(device.id.as_str()))
    {
        return Err(device_error(
            "each device id must be the key id of its device key",
        ));
    }
    if !signature_verifies(&identity.signing, &parsed.bytes, &parsed.signature) {
        return Err(device_error(E2EE_BAD_SIGNATURE));
    }
    let mut listed = Vec::with_capacity(parsed.devices.len());
    for device in &parsed.devices {
        listed.push(StoredDevice {
            device_id: device.id.clone(),
            public_key_jwk: serde_json::to_string(&device.key)
                .map_err(|error| AppError::Anyhow(error.into()))?,
            added_at: device.added_at,
        });
    }
    let stored = StoredDeviceList {
        version: parsed.version,
        payload: body.payload,
        signature: body.signature,
        updated_at: crate::api::messages::now_secs(),
    };
    match repo::publish_list(&state.db.pool, user.id, &stored, &listed).await? {
        ListOutcome::Stale => return Err(device_error(E2EE_LIST_ROLLBACK)),
        ListOutcome::Unchanged => {}
        ListOutcome::Stored => {
            let partners: Vec<(ChannelId, UserId)> =
                e2ee_keys::secret_partners(&state.db.pool, user.id)
                    .await?
                    .into_iter()
                    .map(|partner| (partner.dm_id, partner.user_id))
                    .collect();
            announce_devices(&state, user.id, parsed.version, &partners);
        }
    }
    repo::device_list(&state.db.pool, user.id)
        .await?
        .map(|list| Json(presented_list(user.id, list)))
        .ok_or(AppError::NotFound)
}

pub async fn own_prekeys(
    State(state): State<AppState>,
    user: AuthUser,
    Path(device_id): Path<String>,
) -> AppResult<Json<PrekeyStock>> {
    checked_device_id(&device_id)?;
    super::e2ee::lookup_throttle(&state, user.id)?;
    repo::stock(&state.db.pool, user.id, &device_id)
        .await?
        .map(|stock| Json(presented_stock(&device_id, stock)))
        .ok_or(AppError::NotFound)
}

fn prekey_jwk(value: &serde_json::Value) -> AppResult<(PublicKeyJwk, String)> {
    let jwk = validated_public_jwk(value).map_err(|issue| AppError::BadRequest(issue.message()))?;
    let text = serde_json::to_string(&jwk).map_err(|error| AppError::Anyhow(error.into()))?;
    Ok((jwk, text))
}

pub async fn publish_prekeys(
    State(state): State<AppState>,
    user: AuthUser,
    Path(device_id): Path<String>,
    Json(body): Json<PublishPrekeysRequest>,
) -> AppResult<Json<PrekeyStock>> {
    checked_device_id(&device_id)?;
    state.throttle(
        &format!("e2ee-prekeys:{}", user.id),
        PREKEY_LIMIT,
        PREKEY_WINDOW,
    )?;
    if body.signed_prekey.is_none() && body.one_time_prekeys.is_empty() {
        return Err(AppError::BadRequest(
            "send a signed_prekey, one_time_prekeys or both".into(),
        ));
    }
    if body.one_time_prekeys.len() > E2EE_ONE_TIME_UPLOAD_MAX {
        return Err(AppError::BadRequest(
            "one_time_prekeys is limited to 50 per request".into(),
        ));
    }
    let identity = identity(&state, user.id).await?;
    let signed = match &body.signed_prekey {
        Some(upload) => {
            if !valid_prekey_id(upload.id) {
                return Err(AppError::BadRequest(
                    "prekey ids go from 1 to 2147483647".into(),
                ));
            }
            let (jwk, text) = prekey_jwk(&upload.public_key_jwk)?;
            let signature = decode_base64url(&upload.signature)
                .filter(|bytes| bytes.len() == E2EE_SIGNATURE_BYTES)
                .ok_or_else(|| device_error(E2EE_BAD_SIGNATURE))?;
            let point = raw_point(&jwk).ok_or_else(|| device_error(E2EE_BAD_SIGNATURE))?;
            let statement = prekey_statement(user.id, &device_id, upload.id, &point);
            if !signature_verifies(&identity.signing, &statement, &signature) {
                return Err(device_error(E2EE_BAD_SIGNATURE));
            }
            Some((upload.id, text, upload.signature.clone()))
        }
        None => None,
    };
    let mut one_time = Vec::with_capacity(body.one_time_prekeys.len());
    for upload in &body.one_time_prekeys {
        if !valid_prekey_id(upload.id) {
            return Err(AppError::BadRequest(
                "prekey ids go from 1 to 2147483647".into(),
            ));
        }
        one_time.push((upload.id, prekey_jwk(&upload.public_key_jwk)?.1));
    }
    let signed_row = signed
        .as_ref()
        .map(|(prekey_id, jwk, signature)| NewSignedPrekey {
            prekey_id: *prekey_id,
            public_key_jwk: jwk,
            signature,
        });
    let one_time_rows: Vec<NewOneTimePrekey> = one_time
        .iter()
        .map(|(prekey_id, jwk)| NewOneTimePrekey {
            prekey_id: *prekey_id,
            public_key_jwk: jwk,
        })
        .collect();
    let stock = repo::publish_prekeys(
        &state.db.pool,
        user.id,
        &device_id,
        signed_row.as_ref(),
        &one_time_rows,
        crate::api::messages::now_secs(),
    )
    .await?
    .map_err(|refusal| {
        device_error(match refusal {
            PrekeyRefusal::NotListed => E2EE_DEVICE_NOT_LISTED,
            PrekeyRefusal::StockFull => E2EE_PREKEY_STOCK_FULL,
            PrekeyRefusal::IdTaken => E2EE_PREKEY_TAKEN,
        })
    })?;
    Ok(Json(presented_stock(&device_id, stock)))
}

pub async fn claim_bundles(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<u64>,
    Json(body): Json<ClaimBundlesRequest>,
) -> AppResult<Json<ClaimedBundles>> {
    if body.device_ids.is_empty() || body.device_ids.len() > E2EE_DEVICES_MAX {
        return Err(AppError::BadRequest(
            "device_ids names between 1 and 5 devices".into(),
        ));
    }
    for (index, device_id) in body.device_ids.iter().enumerate() {
        checked_device_id(device_id)?;
        if body.device_ids[..index].contains(device_id) {
            return Err(AppError::BadRequest(
                "a device appears twice in device_ids".into(),
            ));
        }
    }
    let target = UserId::from_u64(user_id);
    if target != user.id && !super::e2ee::shares_secret(&state, user.id, target).await? {
        return Err(AppError::NotFound);
    }
    state.throttle(
        &format!("e2ee-claim:{}", user.id),
        CLAIM_LIMIT,
        CLAIM_WINDOW,
    )?;
    state.throttle(
        &format!("e2ee-claim:{}:{target}", user.id),
        CLAIM_PAIR_LIMIT,
        CLAIM_PAIR_WINDOW,
    )?;
    let (claimed, missing) = repo::claim_bundles(&state.db.pool, target, &body.device_ids).await?;
    let mut bundles = Vec::with_capacity(claimed.len());
    for bundle in claimed {
        if bundle.remaining < E2EE_PREKEYS_LOW_MARK {
            let event = E2eePrekeysLowEvent {
                device_id: bundle.device_id.clone(),
                remaining: bundle.remaining,
            };
            let payload = GatewayEvent::payload(&event);
            for delivery in GatewayEvent::users(&[target], E2EE_PREKEYS_LOW, &payload) {
                let _ = state.events.send(delivery);
            }
        }
        let one_time_prekey = match bundle.one_time {
            Some(prekey) => Some(OneTimePrekey {
                id: prekey.prekey_id,
                public_key_jwk: super::e2ee::stored_jwk(&prekey.public_key_jwk)?.0,
            }),
            None => None,
        };
        bundles.push(PrekeyBundle {
            device_id: bundle.device_id,
            device_key: super::e2ee::stored_jwk(&bundle.device_key_jwk)?.0,
            signed_prekey: SignedPrekey {
                id: bundle.signed_prekey_id,
                public_key_jwk: super::e2ee::stored_jwk(&bundle.signed_prekey_jwk)?.0,
                signature: bundle.signed_prekey_signature,
            },
            one_time_prekey,
        });
    }
    Ok(Json(ClaimedBundles {
        user_id: target,
        bundles,
        missing,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::SigningKey;
    use rcord_proto::e2ee::encode_base64url;

    fn jwk_of(key: &SigningKey) -> PublicKeyJwk {
        let point = key.verifying_key().to_sec1_point(false);
        let bytes = point.as_bytes();
        PublicKeyJwk {
            kty: "EC".into(),
            crv: "P-256".into(),
            x: encode_base64url(&bytes[1..33]),
            y: encode_base64url(&bytes[33..65]),
        }
    }

    #[test]
    fn web_crypto_signatures_verify_with_a_low_or_a_high_s() {
        let key = SigningKey::from_slice(&[7u8; 32]).expect("key");
        let signer = jwk_of(&key);
        let message = b"rcord-e2ee-spk-v3:42:0123456789abcdef:1:";
        let signature: Signature = key.sign(message);
        let (r, s) = signature.split_scalars();
        let high = Signature::from_scalars(r.to_bytes(), (-*s).to_bytes()).expect("high s");
        assert_ne!(signature.to_bytes(), high.to_bytes());
        assert!(signature_verifies(&signer, message, &signature.to_bytes()));
        assert!(signature_verifies(&signer, message, &high.to_bytes()));
        assert!(!signature_verifies(
            &signer,
            b"another message",
            &signature.to_bytes()
        ));
        assert!(!signature_verifies(
            &signer,
            message,
            &signature.to_bytes()[..63]
        ));
        let other = jwk_of(&SigningKey::from_slice(&[9u8; 32]).expect("key"));
        assert!(!signature_verifies(&other, message, &signature.to_bytes()));
    }

    fn public_of(private: &serde_json::Value) -> PublicKeyJwk {
        PublicKeyJwk {
            kty: "EC".into(),
            crv: "P-256".into(),
            x: private["x"].as_str().expect("x").into(),
            y: private["y"].as_str().expect("y").into(),
        }
    }

    #[test]
    fn the_shared_vectors_verify_with_the_server_implementation() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/protocol/e2ee-v3-vectors.json"
        ))
        .expect("vectors");
        let vectors: serde_json::Value = serde_json::from_str(&text).expect("json");
        assert_eq!(vectors["version"], 1);
        for name in ["alice", "bob"] {
            let user = &vectors["users"][name];
            let signed: SignedDeviceList =
                serde_json::from_value(user["device_list"].clone()).expect("signed list");
            let parsed = parse_device_list(&signed).expect("parsed list");
            let signing = public_of(&user["signing"]);
            assert!(
                signature_verifies(&signing, &parsed.bytes, &parsed.signature),
                "{name}"
            );
            assert_eq!(parsed.user_id, user["user_id"].as_str().expect("user id"));
            assert_eq!(
                Some(parsed.identity_key_id.clone()),
                super::super::e2ee::key_id(&public_of(&user["identity"]))
            );
            assert_eq!(
                Some(parsed.signing_key_id.clone()),
                super::super::e2ee::key_id(&signing)
            );
            let device = public_of(&user["device"]);
            assert_eq!(parsed.devices[0].key, device);
            assert_eq!(
                Some(parsed.devices[0].id.clone()),
                super::super::e2ee::key_id(&device)
            );
            let mut forged = parsed.bytes.clone();
            forged[10] ^= 1;
            assert!(
                !signature_verifies(&signing, &forged, &parsed.signature),
                "{name}"
            );
        }
        for message in vectors["conversation"]["messages"]
            .as_array()
            .expect("messages")
        {
            let sealed: rcord_proto::e2ee::EncryptedPayload =
                serde_json::from_value(message["sealed"].clone()).expect("sealed payload");
            assert_eq!(
                rcord_proto::e2ee::validated_payload(&sealed),
                Ok(()),
                "{message}"
            );
            assert_eq!(sealed.v, Some(3));
        }
        let bob = &vectors["users"]["bob"];
        let prekey = &bob["signed_prekey"];
        let point = raw_point(&public_of(&prekey["key"])).expect("point");
        let user_id = UserId::from_u64(bob["user_id"].as_str().expect("id").parse().expect("u64"));
        let statement = prekey_statement(
            user_id,
            bob["device_id"].as_str().expect("device"),
            u32::try_from(prekey["id"].as_u64().expect("id")).expect("u32"),
            &point,
        );
        assert_eq!(
            statement
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            vectors["signed_prekey_statement"]
                .as_str()
                .expect("statement")
        );
        let signature =
            decode_base64url(prekey["signature"].as_str().expect("signature")).expect("bytes");
        assert!(signature_verifies(
            &public_of(&bob["signing"]),
            &statement,
            &signature
        ));
        assert!(!signature_verifies(
            &public_of(&vectors["users"]["alice"]["signing"]),
            &statement,
            &signature
        ));
    }
}
