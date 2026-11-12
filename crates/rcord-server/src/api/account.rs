use super::auth::{hash_blocking, password_rules, verify_blocking};
use super::uploads::{invalid_multipart, io_failure, IMAGE_QUEUE_TIMEOUT};
use super::users::announce_profile;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_state;
use crate::maintenance::{avatar_dir, AVATAR_ROUTE, UPLOAD_SUFFIX};
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::media::{self, Detected, MediaError};
use axum::extract::{DefaultBodyLimit, Multipart, Path, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use rand::RngCore;
use rcord_db::repos::instance::{self, AccountDeletion};
use rcord_db::repos::{security, sessions, users};
use rcord_proto::admin::{
    Account, ChangePasswordRequest, DeleteAccountRequest, InstanceInfo, RevokedSessions,
    AVATAR_MAX_BYTES, AVATAR_MAX_EDGE, DELETED_USER_NAME,
};
use rcord_proto::gateway::USER_UPDATE;
use rcord_proto::ids::UserId;
use rcord_proto::moderation::SESSIONS_REVOKED;
use rcord_proto::rest::User;
use rcord_proto::social::UpdateProfileRequest;
use std::path::Path as FilePath;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tower::ServiceExt;
use tower_http::services::ServeFile;

const PASSWORD_LIMIT: u32 = 5;
const PASSWORD_WINDOW: Duration = Duration::from_secs(300);
const DELETE_LIMIT: u32 = 5;
const DELETE_WINDOW: Duration = Duration::from_secs(300);
const AVATAR_LIMIT: u32 = 10;
const AVATAR_WINDOW: Duration = Duration::from_secs(600);
const AVATAR_POLICY: &str = "default-src 'none'; img-src 'self'; sandbox";
const AVATAR_CACHE: &str = "public, max-age=31536000, immutable";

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
                .layer(DefaultBodyLimit::max(AVATAR_MAX_BYTES + 64 * 1024)),
        )
        .route("/avatars/{name}", get(serve_avatar))
        .route("/instance", get(instance_info))
}

pub(crate) fn announce_revocation(state: &AppState, user_id: UserId) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        SESSIONS_REVOKED,
        serde_json::json!({}),
    ));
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
    let hash = users::password_hash(&state.db.pool, user_id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    if verify_blocking(password, hash).await? {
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
    password_rules(&body.new_password)?;
    state.throttle(
        &format!("password:{}", user.id),
        PASSWORD_LIMIT,
        PASSWORD_WINDOW,
    )?;
    let token = bearer(&headers)?.to_string();
    require_password(&state, user.id, body.current_password).await?;
    let hash = hash_blocking(body.new_password).await?;
    if !users::set_password_hash(&state.db.pool, user.id, &hash).await? {
        return Err(AppError::NotFound);
    }
    let revoked_sessions = sessions::revoke_others(&state.db.pool, user.id, &token).await?;
    announce_revocation(&state, user.id);
    Ok(Json(RevokedSessions { revoked_sessions }))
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
    require_password(&state, user.id, body.password).await?;
    let tombstone = format!("deleted:{}", user.id);
    let outcome = instance::delete_account(
        &state.db.pool,
        user.id,
        &tombstone,
        DELETED_USER_NAME,
        AppState::now_secs() as i64,
    )
    .await?;
    let deleted = match outcome {
        AccountDeletion::Deleted(deleted) => deleted,
        AccountDeletion::OwnsGuilds => {
            return Err(AppError::BadRequest(
                "transfer or delete the servers you own before deleting your account".into(),
            ))
        }
        AccountDeletion::Unknown => return Err(AppError::NotFound),
    };
    voice_state::leave(&state, user.id);
    announce_revocation(&state, user.id);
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
    local_fs::remove_all(&state.config.attachment_dir, &deleted.stored).await;
    if let Some(name) = deleted
        .avatar_path
        .as_deref()
        .and_then(|path| path.strip_prefix(AVATAR_ROUTE))
    {
        local_fs::remove_all(&avatar_dir(&state.config), &[name.to_string()]).await;
    }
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
    Ok(Json(Account {
        user: profile,
        is_instance_admin: flags.is_instance_admin,
        storage_used_bytes: flags.storage_used_bytes,
        storage_quota_bytes: flags
            .storage_quota_bytes
            .or(settings.default_storage_quota_bytes),
        max_file_bytes: settings.max_file_bytes,
        totp_enabled,
    }))
}

pub async fn instance_info(State(state): State<AppState>) -> AppResult<Json<InstanceInfo>> {
    let settings = instance::settings(&state.db.pool).await?;
    Ok(Json(InstanceInfo {
        registration_mode: settings.registration_mode,
        max_file_bytes: settings.max_file_bytes,
    }))
}

fn avatar_name(user_id: UserId) -> String {
    let mut bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("{user_id}_{}", hex::encode(bytes))
}

async fn stage_avatar(multipart: &mut Multipart, temp_path: &FilePath) -> AppResult<Vec<u8>> {
    while let Some(mut field) = multipart.next_field().await.map_err(invalid_multipart)? {
        if field.name() != Some("file") {
            continue;
        }
        let mut out = tokio::fs::File::create(temp_path)
            .await
            .map_err(io_failure)?;
        let mut head = Vec::with_capacity(media::SNIFF_BYTES);
        let mut size = 0usize;
        while let Some(chunk) = field.chunk().await.map_err(invalid_multipart)? {
            size += chunk.len();
            if size > AVATAR_MAX_BYTES {
                return Err(AppError::PayloadTooLarge);
            }
            let wanted = media::SNIFF_BYTES
                .saturating_sub(head.len())
                .min(chunk.len());
            head.extend_from_slice(&chunk[..wanted]);
            out.write_all(&chunk).await.map_err(io_failure)?;
        }
        out.flush().await.map_err(io_failure)?;
        if size == 0 {
            return Err(AppError::BadRequest("file must not be empty".into()));
        }
        return Ok(head);
    }
    Err(AppError::BadRequest("file field is required".into()))
}

async fn reencode_avatar(
    state: &AppState,
    head: &[u8],
    source: &FilePath,
    target: &FilePath,
) -> AppResult<()> {
    let Detected::Image(kind) = media::sniff(head, None) else {
        return Err(AppError::BadRequest(
            "an avatar must be a PNG, JPEG, GIF or WebP image".into(),
        ));
    };
    let permit = tokio::time::timeout(
        IMAGE_QUEUE_TIMEOUT,
        state.image_jobs.clone().acquire_owned(),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .ok_or(AppError::Unavailable)?;
    let (source, target) = (source.to_path_buf(), target.to_path_buf());
    let outcome = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        media::avatar(kind, &source, &target, AVATAR_MAX_EDGE)
    })
    .await
    .map_err(anyhow::Error::from)?;
    outcome.map(|_| ()).map_err(|error| match error {
        MediaError::Io(error) => io_failure(error),
        refused => AppError::BadRequest(refused.to_string()),
    })
}

async fn replace_avatar(
    state: &AppState,
    user_id: UserId,
    next: Option<String>,
) -> AppResult<User> {
    let previous = users::avatar_path(&state.db.pool, user_id).await?;
    let update = UpdateProfileRequest {
        avatar_url: Some(next),
        ..UpdateProfileRequest::default()
    };
    let updated = users::update_profile(&state.db.pool, user_id, &update)
        .await?
        .ok_or(AppError::NotFound)?;
    if let Some(name) = previous
        .as_deref()
        .and_then(|path| path.strip_prefix(AVATAR_ROUTE))
    {
        local_fs::remove_all(&avatar_dir(&state.config), &[name.to_string()]).await;
    }
    announce_profile(state, &updated).await?;
    Ok(updated)
}

pub async fn upload_avatar(
    State(state): State<AppState>,
    user: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<User>> {
    state.throttle(&format!("avatar:{}", user.id), AVATAR_LIMIT, AVATAR_WINDOW)?;
    let directory = avatar_dir(&state.config);
    local_fs::ensure(&directory).await.map_err(io_failure)?;
    let name = avatar_name(user.id);
    let temp_path = directory.join(format!("{name}{UPLOAD_SUFFIX}"));
    let target = directory.join(&name);
    let written = match stage_avatar(&mut multipart, &temp_path).await {
        Ok(head) => reencode_avatar(&state, &head, &temp_path, &target).await,
        Err(error) => Err(error),
    };
    let _ = local_fs::remove(&temp_path).await;
    if let Err(error) = written {
        let _ = local_fs::remove(&target).await;
        return Err(error);
    }
    match replace_avatar(&state, user.id, Some(format!("{AVATAR_ROUTE}{name}"))).await {
        Ok(updated) => Ok(Json(updated)),
        Err(error) => {
            let _ = local_fs::remove(&target).await;
            Err(error)
        }
    }
}

pub async fn remove_avatar(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<User>> {
    state.throttle(&format!("avatar:{}", user.id), AVATAR_LIMIT, AVATAR_WINDOW)?;
    Ok(Json(replace_avatar(&state, user.id, None).await?))
}

pub async fn serve_avatar(
    State(state): State<AppState>,
    Path(name): Path<String>,
    request: Request,
) -> AppResult<Response> {
    if !local_fs::is_plain_name(&name) || name.ends_with(UPLOAD_SUFFIX) {
        return Err(AppError::NotFound);
    }
    let path = avatar_dir(&state.config).join(&name);
    let served = match ServeFile::new(&path).oneshot(request).await {
        Ok(served) => served,
        Err(never) => match never {},
    };
    if served.status() == StatusCode::NOT_FOUND {
        return Err(AppError::NotFound);
    }
    let mut response = served.map(axum::body::Body::new);
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("image/png"));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(AVATAR_POLICY),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(AVATAR_CACHE));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avatar_names_are_plain_and_change_every_time() {
        let user_id = UserId::from_u64(42);
        let first = avatar_name(user_id);
        let second = avatar_name(user_id);
        assert_ne!(first, second);
        assert!(first.starts_with("42_"));
        assert!(local_fs::is_plain_name(&first));
        assert_eq!(first.len(), "42_".len() + 16);
    }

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
