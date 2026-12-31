use super::auth::{confirm_fresh, hash_blocking, password_rules};
use super::profile_media::{self, ProfileImage};
use super::users::announce_profile;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_rights::Cut;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::gateway::{activity_log, voice_state};
use crate::state::AppState;
use crate::storage::local_fs;
use axum::extract::{DefaultBodyLimit, Multipart, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::instance::{self, AccountDeletion};
use rcord_db::repos::{admission, applications, security, users};
use rcord_proto::admin::{
    Account, ChangePasswordRequest, DeleteAccountRequest, InstanceInfo, RevokedSessions,
    DELETED_USER_NAME,
};
use rcord_proto::gateway::USER_UPDATE;
use rcord_proto::ids::UserId;
use rcord_proto::moderation::SESSIONS_REVOKED;
use rcord_proto::rest::User;
use rcord_proto::social::UpdateProfileRequest;
use std::time::Duration;

const PASSWORD_LIMIT: u32 = 5;
const PASSWORD_WINDOW: Duration = Duration::from_secs(300);
const DELETE_LIMIT: u32 = 5;
const DELETE_WINDOW: Duration = Duration::from_secs(300);
const AVATAR_LIMIT: u32 = 10;
const AVATAR_WINDOW: Duration = Duration::from_secs(600);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/password", post(change_password))
        .route(
            "/users/@me",
            get(super::users::me)
                .patch(super::users::update_me)
                .delete(delete_account),
        )
        .route("/users/@me/account", get(account))
        .route(
            "/users/@me/avatar",
            post(upload_avatar)
                .delete(remove_avatar)
                .layer(DefaultBodyLimit::max(ProfileImage::Avatar.body_limit())),
        )
        .route(
            "/users/@me/banner",
            post(upload_banner)
                .delete(remove_banner)
                .layer(DefaultBodyLimit::max(ProfileImage::Banner.body_limit())),
        )
        .route("/avatars/{name}", get(profile_media::serve))
        .route("/instance", get(instance_info))
}

pub(crate) fn announce_revocation(state: &AppState, user_id: UserId, cut: Cut) {
    state.rights.cut(user_id, cut);
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        SESSIONS_REVOKED,
        serde_json::json!({}),
    ));
    crate::gateway::voice_state::drop_revoked(state, user_id);
}

pub(super) fn bearer(headers: &HeaderMap) -> AppResult<&str> {
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthorized)
}

pub(super) async fn require_password(
    state: &AppState,
    user_id: UserId,
    password: String,
) -> AppResult<()> {
    if super::auth::verify_current_password(state, user_id, password).await? {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

pub async fn change_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<ChangePasswordRequest>,
) -> AppResult<Json<RevokedSessions>> {
    let profile = users::find_by_id(&state.db.pool, user.id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    password_rules(&body.new_password, &profile.username)?;
    state.throttle(
        &format!("password:{}", user.id),
        PASSWORD_LIMIT,
        PASSWORD_WINDOW,
    )?;
    let token = bearer(&headers)?.to_string();
    confirm_fresh(&state, &user, &body.current_password).await?;
    let hash = hash_blocking(body.new_password).await?;
    let revoked_sessions = Change::of(&state, Mark::Person(user.id))
        .write(users::replace_password(
            &state.db.pool,
            user.id,
            &hash,
            Some(&token),
        ))
        .await?
        .ok_or(AppError::Unauthorized)?;
    announce_revocation(&state, user.id, Cut::Others(user.session_id));
    let device_token = super::auth::renew_devices(&state, user.id).await?;
    crate::system::notify(
        &state,
        user.id,
        crate::system::Notice::PasswordChanged { revoked_sessions },
    );
    Ok(Json(RevokedSessions {
        revoked_sessions,
        device_token: Some(device_token),
    }))
}

pub async fn delete_account(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<DeleteAccountRequest>,
) -> AppResult<&'static str> {
    state.throttle(
        &format!("account-delete:{}", user.id),
        DELETE_LIMIT,
        DELETE_WINDOW,
    )?;
    confirm_fresh(&state, &user, &body.password).await?;
    let owned = applications::list_for_owner(&state.db.pool, user.id).await?;
    let clients = super::personal_apps::clients_of(&state, user.id).await?;
    let waited = admission::waited_on(&state.db.pool, user.id).await?;
    let tombstone = format!("deleted:{}", user.id);
    let outcome = Change::of(&state, Mark::Person(user.id))
        .write(instance::delete_account(
            &state.db.pool,
            user.id,
            &tombstone,
            DELETED_USER_NAME,
            AppState::now_secs() as i64,
        ))
        .await?;
    let deleted = match outcome {
        AccountDeletion::Deleted(deleted) => *deleted,
        AccountDeletion::OwnsGuilds => {
            return Err(AppError::BadRequest(
                "transfer or delete the servers you own before deleting your account".into(),
            ))
        }
        AccountDeletion::Unknown => return Err(AppError::NotFound),
    };
    crate::chess_review::forget_erased(&state).await;
    voice_state::leave(&state, user.id);
    state.interactions.forget_user(user.id);
    activity_log::forget_user(user.id);
    crate::gateway::activities::forget(&state, user.id);
    state.activity_apps.forget_user(user.id);
    announce_revocation(&state, user.id, Cut::Everything);
    state.events.close_links();
    super::personal_apps::clients_left(&state, &clients);
    super::applications::remove_owned(&state, &owned).await;
    if let Some(anonymous) = users::find_by_id(&state.db.pool, user.id).await? {
        let payload = GatewayEvent::payload(&anonymous);
        for guild_id in &deleted.guild_ids {
            let _ = state
                .events
                .send(GatewayEvent::guild(*guild_id, USER_UPDATE, payload.clone()));
            super::guilds::announce_departure(&state, *guild_id, user.id);
        }
        for event in GatewayEvent::users(&deleted.contacts, USER_UPDATE, &payload) {
            let _ = state.events.send(event);
        }
    }
    for (guild_id, channel_id) in &deleted.stale_summaries {
        crate::summaries::announce_channel(&state, *guild_id, *channel_id);
    }
    super::dms::announce_renamed_notices(&state, &deleted.renamed_notices).await;
    super::close_friends::announce_all(&state, &deleted.close_friend_owners).await;
    super::online_alerts::announce_all(&state, &deleted.online_alert_owners).await;
    local_fs::remove_all(&state.config.attachment_dir, &deleted.stored).await;
    profile_media::discard_all(&state, &deleted.media_paths).await;
    super::marketplace::discard(&state, &deleted.marketplace_files).await;
    super::admission::applicant_gone(&state, &waited).await;
    super::family::farewell(&state, &deleted.family).await?;
    Ok("ok")
}

pub async fn account(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Account>> {
    let profile = users::find_by_id(&state.db.pool, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let flags = instance::account(&state.db.pool, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let settings = instance::settings(&state.db.pool).await?;
    let totp_enabled = security::totp_state(&state.db.pool, user.id)
        .await?
        .is_some_and(|totp| totp.enabled);
    let backup_codes_outdated =
        totp_enabled && security::has_outdated_backup_codes(&state.db.pool, user.id).await?;
    let email = rcord_db::repos::emails::state(&state.db.pool, user.id).await?;
    let passkey_count = rcord_db::repos::passkeys::count(&state.db.pool, user.id).await?;
    let cooldown = rcord_proto::account::cooldown_secs(state.username_cooldown_days);
    let username_available_at = email
        .username_changed_at
        .map(|changed| changed.saturating_add(cooldown))
        .filter(|available| *available > AppState::now_secs() as i64);
    Ok(Json(Account {
        user: profile,
        is_instance_admin: flags.is_instance_admin && state.security.admits_admin(user.id),
        storage_used_bytes: flags.storage_used_bytes,
        storage_quota_bytes: flags
            .storage_quota_bytes
            .or(settings.default_storage_quota_bytes),
        max_file_bytes: super::uploads::per_file_limit(&state, &settings),
        totp_enabled,
        backup_codes_outdated,
        email_verified: email.email.is_some() && email.verified_at.is_some(),
        email: email.email,
        pending_email: email.pending,
        username_changed_at: email.username_changed_at,
        username_available_at,
        passkey_count,
    }))
}

pub async fn instance_info(State(state): State<AppState>) -> AppResult<Json<InstanceInfo>> {
    let settings = instance::settings(&state.db.pool).await?;
    Ok(Json(InstanceInfo {
        registration_mode: state
            .security
            .effective_registration(settings.registration_mode),
        max_file_bytes: super::uploads::per_file_limit(&state, &settings),
        registration_locked: state.security.registration_mode.is_some(),
        password_min_chars: rcord_proto::hardening::PASSWORD_MIN_CHARS,
        email_enabled: state.mail.enabled(),
        passkeys_enabled: state.webauthn.enabled(),
        webauthn_rp_id: state.webauthn.rp_id().map(str::to_owned),
        webauthn_origin: state.webauthn.origin().map(str::to_owned),
        username_cooldown_days: state.username_cooldown_days,
        qr_login_enabled: true,
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UserMedia {
    Avatar,
    Banner,
}

impl UserMedia {
    const fn image(self) -> ProfileImage {
        match self {
            Self::Avatar => ProfileImage::Avatar,
            Self::Banner => ProfileImage::Banner,
        }
    }
}

pub(super) async fn replace_media(
    state: &AppState,
    user_id: UserId,
    media: UserMedia,
    next: Option<String>,
) -> AppResult<User> {
    let (previous, update) = match media {
        UserMedia::Avatar => (
            users::avatar_path(&state.db.pool, user_id).await?,
            UpdateProfileRequest {
                avatar_url: Some(next),
                ..UpdateProfileRequest::default()
            },
        ),
        UserMedia::Banner => (
            users::banner_path(&state.db.pool, user_id).await?,
            UpdateProfileRequest {
                banner_url: Some(next),
                ..UpdateProfileRequest::default()
            },
        ),
    };
    let updated = users::update_profile(&state.db.pool, user_id, &update)
        .await?
        .ok_or(AppError::NotFound)?;
    profile_media::discard(state, previous.as_deref()).await;
    announce_profile(state, &updated).await?;
    Ok(users::with_own_status(&state.db.pool, updated).await?)
}

pub(super) async fn upload_media(
    state: &AppState,
    user_id: UserId,
    payer: UserId,
    media: UserMedia,
    multipart: &mut Multipart,
) -> AppResult<User> {
    state.throttle(&format!("avatar:{user_id}"), AVATAR_LIMIT, AVATAR_WINDOW)?;
    let path = profile_media::receive(state, multipart, media.image(), user_id, payer).await?;
    match replace_media(state, user_id, media, Some(path.clone())).await {
        Ok(updated) => Ok(updated),
        Err(error) => {
            profile_media::discard(state, Some(&path)).await;
            Err(error)
        }
    }
}

async fn remove_media(state: &AppState, user_id: UserId, media: UserMedia) -> AppResult<User> {
    state.throttle(&format!("avatar:{user_id}"), AVATAR_LIMIT, AVATAR_WINDOW)?;
    replace_media(state, user_id, media, None).await
}

pub async fn upload_avatar(
    State(state): State<AppState>,
    user: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<User>> {
    Ok(Json(
        upload_media(&state, user.id, user.id, UserMedia::Avatar, &mut multipart).await?,
    ))
}

pub async fn remove_avatar(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<User>> {
    Ok(Json(
        remove_media(&state, user.id, UserMedia::Avatar).await?,
    ))
}

pub async fn upload_banner(
    State(state): State<AppState>,
    user: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<User>> {
    Ok(Json(
        upload_media(&state, user.id, user.id, UserMedia::Banner, &mut multipart).await?,
    ))
}

pub async fn remove_banner(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<User>> {
    Ok(Json(
        remove_media(&state, user.id, UserMedia::Banner).await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn bearer_tokens_are_read_from_the_authorization_header() {
        let mut headers = HeaderMap::new();
        assert!(matches!(bearer(&headers), Err(AppError::Unauthorized)));
        headers.insert(
            axum::http::header::AUTHORIZATION,
            HeaderValue::from_static("Bearer abc"),
        );
        assert_eq!(bearer(&headers).ok(), Some("abc"));
    }
}
