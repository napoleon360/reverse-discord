use super::auth::{confirm_fresh, passwordless_session};
use crate::auth::session::SessionContext;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::webauthn::{self, Refused};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rand::RngCore;
use rcord_db::repos::passkeys::{self, Challenge, CounterUpdate, NewPasskey, Registration};
use rcord_db::repos::{sessions, users};
use rcord_proto::account::{
    AuthenticatorSelection, ConfirmPassword, CreationOptions, CredentialDescriptor,
    CredentialParameter, PasskeyCeremony, PasskeyInfo, PasskeyLoginFinish, PasskeyRegisterFinish,
    PasskeySudoFinish, PasskeyUser, RelyingParty, RequestOptions, MAX_PASSKEYS, PASSKEY_CLONED,
    PASSKEY_CLONED_CODE, PASSKEY_LABEL_MAX_CHARS, PASSKEY_LIMIT, PASSKEY_LIMIT_CODE,
    PASSKEY_REFUSED, PASSKEY_REFUSED_CODE, WEBAUTHN_CHALLENGE_TTL_SECS, WEBAUTHN_TIMEOUT_MS,
};
use rcord_proto::hardening::{SudoGrant, SUDO_WINDOW_SECS};
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::rest::SessionResponse;
use rcord_proto::ProtoError;
use std::time::Duration;

const REGISTER_LIMIT: u32 = 20;
const REGISTER_WINDOW: Duration = Duration::from_secs(600);
const REQUIRED: &str = "required";
const PUBLIC_KEY: &str = "public-key";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/passkeys", get(list))
        .route("/auth/passkeys/{id}", delete(remove))
        .route("/auth/passkeys/register/start", post(register_start))
        .route("/auth/passkeys/register/finish", post(register_finish))
        .route("/auth/passkeys/login/start", post(login_start))
        .route("/auth/passkeys/login/finish", post(login_finish))
        .route("/auth/sudo/passkey/options", post(sudo_options))
        .route("/auth/sudo/passkey", post(sudo_finish))
}

fn refused() -> AppError {
    AppError::Proto(ProtoError::new(PASSKEY_REFUSED_CODE, PASSKEY_REFUSED))
}

fn rejected(refusal: Refused) -> AppError {
    tracing::debug!(reason = refusal.0, "passkey ceremony refused");
    refused()
}

fn policy(state: &AppState) -> AppResult<(&str, &str)> {
    match (state.webauthn.rp_id(), state.webauthn.origin()) {
        (Some(rp_id), Some(origin)) => Ok((rp_id, origin)),
        _ => Err(refused()),
    }
}

fn info(passkey: passkeys::StoredPasskey) -> PasskeyInfo {
    PasskeyInfo {
        id: Snowflake::from_u64(passkey.id as u64),
        label: passkey.label,
        algorithm: passkey.algorithm,
        transports: passkey.transports,
        created_at: passkey.created_at,
        last_used_at: passkey.last_used_at,
    }
}

fn descriptor(passkey: &passkeys::StoredPasskey) -> CredentialDescriptor {
    CredentialDescriptor {
        kind: PUBLIC_KEY.into(),
        id: webauthn::encode(&passkey.credential_id),
        transports: passkey.transports.clone(),
    }
}

async fn open_challenge(state: &AppState, purpose: &str, owner: Challenge) -> AppResult<String> {
    let mut challenge = [0u8; webauthn::CHALLENGE_BYTES];
    rand::thread_rng().fill_bytes(&mut challenge);
    let now = AppState::now_secs() as i64;
    passkeys::open_challenge(
        &state.db.pool,
        &webauthn::challenge_key(&challenge),
        purpose,
        owner,
        now,
        now.saturating_add(WEBAUTHN_CHALLENGE_TTL_SECS),
    )
    .await?;
    Ok(webauthn::encode(&challenge))
}

async fn take_challenge(state: &AppState, challenge: &[u8], purpose: &str) -> AppResult<Challenge> {
    passkeys::take_challenge(
        &state.db.pool,
        &webauthn::challenge_key(challenge),
        purpose,
        AppState::now_secs() as i64,
    )
    .await?
    .ok_or_else(refused)
}

fn clean_label(raw: &str) -> AppResult<String> {
    let label: String = raw.chars().filter(|c| !c.is_control()).collect();
    let label = label.trim().to_string();
    let count = label.chars().count();
    if count == 0 || count > PASSKEY_LABEL_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "label: 1 to {PASSKEY_LABEL_MAX_CHARS} characters"
        )));
    }
    Ok(label)
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<PasskeyInfo>>> {
    let stored = passkeys::list(&state.db.pool, user.id).await?;
    Ok(Json(stored.into_iter().map(info).collect()))
}

pub async fn register_start(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ConfirmPassword>,
) -> AppResult<Json<PasskeyCeremony<CreationOptions>>> {
    let (rp_id, origin) = policy(&state)?;
    let (rp_id, origin) = (rp_id.to_string(), origin.to_string());
    state.throttle(
        &format!("passkey-register:{}", user.id),
        REGISTER_LIMIT,
        REGISTER_WINDOW,
    )?;
    confirm_fresh(&state, &user, &body.password).await?;
    let pool = &state.db.pool;
    let existing = passkeys::list(pool, user.id).await?;
    if existing.len() as i64 >= MAX_PASSKEYS {
        return Err(AppError::Proto(ProtoError::new(
            PASSKEY_LIMIT_CODE,
            PASSKEY_LIMIT,
        )));
    }
    let profile = users::find_by_id(pool, user.id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let challenge = open_challenge(
        &state,
        passkeys::REGISTER,
        Challenge {
            user_id: Some(user.id),
            session_id: Some(user.session_id),
        },
    )
    .await?;
    Ok(Json(PasskeyCeremony {
        public_key: CreationOptions {
            rp: RelyingParty {
                id: rp_id,
                name: webauthn::RELYING_PARTY_NAME.into(),
            },
            user: PasskeyUser {
                id: webauthn::encode(&webauthn::user_handle(user.id)),
                display_name: profile
                    .display_name
                    .clone()
                    .unwrap_or_else(|| profile.username.clone()),
                name: profile.username,
            },
            challenge,
            pub_key_cred_params: webauthn::ALGORITHMS
                .iter()
                .map(|alg| CredentialParameter {
                    kind: PUBLIC_KEY.into(),
                    alg: *alg,
                })
                .collect(),
            timeout: WEBAUTHN_TIMEOUT_MS,
            exclude_credentials: existing.iter().map(descriptor).collect(),
            authenticator_selection: AuthenticatorSelection {
                resident_key: REQUIRED.into(),
                require_resident_key: true,
                user_verification: REQUIRED.into(),
            },
            attestation: "none".into(),
        },
        origin,
    }))
}

pub async fn register_finish(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PasskeyRegisterFinish>,
) -> AppResult<(StatusCode, Json<PasskeyInfo>)> {
    policy(&state)?;
    let label = clean_label(&body.label)?;
    let registration =
        webauthn::verify_registration(&state.webauthn, &body.credential).map_err(rejected)?;
    let challenge =
        take_challenge(&state, &registration.client.challenge, passkeys::REGISTER).await?;
    if challenge.user_id != Some(user.id) || challenge.session_id != Some(user.session_id) {
        return Err(refused());
    }
    let transports: Vec<String> = body
        .credential
        .response
        .transports
        .iter()
        .filter(|transport| {
            matches!(
                transport.as_str(),
                "usb" | "nfc" | "ble" | "internal" | "hybrid" | "smart-card"
            )
        })
        .take(6)
        .cloned()
        .collect();
    let id = state.next_id().await.as_u64() as i64;
    let now = AppState::now_secs() as i64;
    let stored = passkeys::insert(
        &state.db.pool,
        NewPasskey {
            id,
            user_id: user.id,
            credential_id: &registration.credential.id,
            public_key_cbor: &registration.credential.key_cbor,
            algorithm: registration.credential.algorithm,
            sign_count: i64::from(registration.sign_count),
            transports: &transports,
            label: &label,
            now,
        },
    )
    .await?;
    match stored {
        Registration::Stored => {}
        Registration::Limit => {
            return Err(AppError::Proto(ProtoError::new(
                PASSKEY_LIMIT_CODE,
                PASSKEY_LIMIT,
            )))
        }
        Registration::Duplicate => return Err(refused()),
    }
    crate::system::notify(
        &state,
        user.id,
        crate::system::Notice::PasskeyAdded {
            label: label.clone(),
        },
    );
    Ok((
        StatusCode::CREATED,
        Json(PasskeyInfo {
            id: Snowflake::from_u64(id as u64),
            label,
            algorithm: registration.credential.algorithm,
            transports,
            created_at: now,
            last_used_at: None,
        }),
    ))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<u64>,
    Json(body): Json<ConfirmPassword>,
) -> AppResult<StatusCode> {
    confirm_fresh(&state, &user, &body.password).await?;
    let label = passkeys::remove(&state.db.pool, user.id, id as i64)
        .await?
        .ok_or(AppError::NotFound)?;
    crate::system::notify(
        &state,
        user.id,
        crate::system::Notice::PasskeyRemoved { label },
    );
    Ok(StatusCode::NO_CONTENT)
}

fn request_options(
    rp_id: &str,
    challenge: String,
    allowed: Vec<CredentialDescriptor>,
) -> RequestOptions {
    RequestOptions {
        challenge,
        timeout: WEBAUTHN_TIMEOUT_MS,
        rp_id: rp_id.to_string(),
        allow_credentials: allowed,
        user_verification: REQUIRED.into(),
    }
}

pub async fn login_start(
    State(state): State<AppState>,
) -> AppResult<Json<PasskeyCeremony<RequestOptions>>> {
    let (rp_id, origin) = policy(&state)?;
    let (rp_id, origin) = (rp_id.to_string(), origin.to_string());
    let challenge = open_challenge(
        &state,
        passkeys::LOGIN,
        Challenge {
            user_id: None,
            session_id: None,
        },
    )
    .await?;
    Ok(Json(PasskeyCeremony {
        public_key: request_options(&rp_id, challenge, Vec::new()),
        origin,
    }))
}

async fn checked_assertion(
    state: &AppState,
    credential: &rcord_proto::account::AuthenticationCredential,
    purpose: &str,
) -> AppResult<(Challenge, passkeys::StoredPasskey)> {
    policy(state)?;
    let assertion = webauthn::read_assertion(&state.webauthn, credential).map_err(rejected)?;
    let challenge = take_challenge(state, &assertion.client.challenge, purpose).await?;
    let passkey = passkeys::by_credential(&state.db.pool, &assertion.credential_id)
        .await?
        .ok_or_else(refused)?;
    if let Some(handle) = &assertion.user_handle {
        if *handle != webauthn::user_handle(passkey.user_id) {
            return Err(refused());
        }
    }
    let count = assertion
        .verify(&state.webauthn, &passkey.public_key_cbor)
        .map_err(rejected)?;
    let now = AppState::now_secs() as i64;
    match passkeys::record_use(&state.db.pool, passkey.id, i64::from(count), now).await? {
        CounterUpdate::Updated => Ok((challenge, passkey)),
        CounterUpdate::Missing => Err(refused()),
        CounterUpdate::Cloned => {
            crate::system::notify(
                state,
                passkey.user_id,
                crate::system::Notice::PasskeyCloned {
                    label: passkey.label.clone(),
                },
            );
            Err(AppError::Proto(ProtoError::new(
                PASSKEY_CLONED_CODE,
                PASSKEY_CLONED,
            )))
        }
    }
}

pub async fn login_finish(
    State(state): State<AppState>,
    context: SessionContext,
    Json(body): Json<PasskeyLoginFinish>,
) -> AppResult<(HeaderMap, Json<SessionResponse>)> {
    let (_, passkey) = checked_assertion(&state, &body.credential, passkeys::LOGIN).await?;
    let (_, issued) = passwordless_session(
        &state,
        passkey.user_id,
        &context,
        body.device_token.as_deref(),
        true,
    )
    .await?;
    Ok(issued)
}

pub async fn sudo_options(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<PasskeyCeremony<RequestOptions>>> {
    let (rp_id, origin) = policy(&state)?;
    let (rp_id, origin) = (rp_id.to_string(), origin.to_string());
    let owned = passkeys::list(&state.db.pool, user.id).await?;
    if owned.is_empty() {
        return Err(refused());
    }
    let challenge = open_challenge(
        &state,
        passkeys::SUDO,
        Challenge {
            user_id: Some(user.id),
            session_id: Some(user.session_id),
        },
    )
    .await?;
    Ok(Json(PasskeyCeremony {
        public_key: request_options(&rp_id, challenge, owned.iter().map(descriptor).collect()),
        origin,
    }))
}

fn owned_by(challenge: &Challenge, user: &AuthUser, owner: UserId) -> bool {
    challenge.user_id == Some(user.id)
        && challenge.session_id == Some(user.session_id)
        && owner == user.id
}

pub async fn sudo_finish(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PasskeySudoFinish>,
) -> AppResult<Json<SudoGrant>> {
    let (challenge, passkey) = checked_assertion(&state, &body.credential, passkeys::SUDO).await?;
    if !owned_by(&challenge, &user, passkey.user_id) {
        return Err(refused());
    }
    let until = (AppState::now_secs() as i64).saturating_add(SUDO_WINDOW_SECS);
    sessions::grant_sudo(&state.db.pool, user.session_id, until).await?;
    Ok(Json(SudoGrant {
        sudo_until: Some(until),
    }))
}
