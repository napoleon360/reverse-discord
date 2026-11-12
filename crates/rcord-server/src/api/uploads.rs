use super::messages::channel_message;
use super::moderation::require_not_timed_out;
use super::roles::channel_access;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::maintenance::UPLOAD_SUFFIX;
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::media::{self, Detected, ImageKind, MediaError, Processed};
use crate::storage::signed_url::{self, Variant};
use axum::extract::multipart::{Field, MultipartError};
use axum::extract::{Multipart, Path, Query, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::Json;
use rcord_db::repos::attachments::{self, AttachmentScope, StoredAttachment};
use rcord_db::repos::{dms, instance};
use rcord_proto::admin::MAX_FILE_BYTES_CEILING;
use rcord_proto::ids::{AttachmentId, ChannelId, MessageId, UserId};
use rcord_proto::rest::Attachment;
use rcord_proto::{Permissions, Snowflake};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path as FilePath, PathBuf};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tower::ServiceExt;
use tower_http::services::ServeFile;

pub const MAX_FILE_BYTES: usize = MAX_FILE_BYTES_CEILING as usize;
pub const MAX_REQUEST_BYTES: usize = MAX_FILE_BYTES + 64 * 1024;
const MAX_PENDING_UPLOADS: i64 = 20;
const UPLOAD_LIMIT: u32 = 30;
const UPLOAD_WINDOW: Duration = Duration::from_secs(600);
const FILENAME_MAX_CHARS: usize = 255;
pub(super) const IMAGE_QUEUE_TIMEOUT: Duration = Duration::from_secs(20);
const CACHE_MAX_AGE_SECS: u64 = 86_400;
const FILE_POLICY: &str =
    "default-src 'none'; img-src 'self'; media-src 'self'; style-src 'unsafe-inline'; sandbox";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Channel(ChannelId),
    Dm(ChannelId),
}

struct Staged {
    filename: String,
    declared: Option<String>,
    head: Vec<u8>,
    size: u64,
}

#[derive(Deserialize)]
pub struct SignedQuery {
    exp: u64,
    sig: String,
    #[serde(default)]
    thumb: Option<String>,
}

impl SignedQuery {
    fn variant(&self) -> Variant {
        match self.thumb.as_deref() {
            Some("1" | "true") => Variant::Thumbnail,
            _ => Variant::Original,
        }
    }
}

pub(super) fn io_failure(error: std::io::Error) -> AppError {
    AppError::Anyhow(error.into())
}

pub(super) fn invalid_multipart(err: MultipartError) -> AppError {
    if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
        AppError::PayloadTooLarge
    } else {
        AppError::BadRequest(err.body_text())
    }
}

fn sanitized_filename(raw: Option<&str>) -> String {
    let base = raw
        .unwrap_or_default()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control())
        .take(FILENAME_MAX_CHARS)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "file".to_string()
    } else {
        cleaned.to_string()
    }
}

fn normalized_content_type(raw: &str) -> Option<String> {
    let essence = raw
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let (kind, subtype) = essence.split_once('/')?;
    let is_token = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"!#$&-^_.+".contains(&byte))
    };
    (essence.len() <= 127 && is_token(kind) && is_token(subtype)).then_some(essence)
}

fn content_disposition(filename: &str, inline: bool) -> String {
    let kind = if inline { "inline" } else { "attachment" };
    let ascii: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = filename
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'~') {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();
    format!("{kind}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

fn cache_control(exp: Option<u64>, now_secs: u64) -> String {
    match exp {
        Some(exp) => {
            let remaining = exp.saturating_sub(now_secs).min(CACHE_MAX_AGE_SECS);
            format!("private, max-age={remaining}")
        }
        None => "private, no-store".to_string(),
    }
}

fn header(value: &str) -> HeaderValue {
    HeaderValue::from_str(value).unwrap_or_else(|_| HeaderValue::from_static("attachment"))
}

pub(super) fn present(state: &AppState, stored: &StoredAttachment) -> Attachment {
    let secret = &state.config.attachment_url_secret;
    let exp = signed_url::expiry(AppState::now_secs(), state.config.attachment_url_ttl_secs);
    Attachment {
        id: stored.id,
        message_id: stored.owner_message(),
        filename: stored.filename.clone(),
        content_type: stored.content_type.clone(),
        size_bytes: stored.size_bytes,
        width: stored.width,
        height: stored.height,
        url: signed_url::path(secret, stored.id, Variant::Original, exp),
        thumb_url: stored
            .thumb_path
            .as_ref()
            .map(|_| signed_url::path(secret, stored.id, Variant::Thumbnail, exp)),
    }
}

pub(super) fn present_grouped(
    state: &AppState,
    grouped: HashMap<MessageId, Vec<StoredAttachment>>,
) -> HashMap<MessageId, Vec<Attachment>> {
    grouped
        .into_iter()
        .map(|(message_id, stored)| {
            let listed = stored.iter().map(|entry| present(state, entry)).collect();
            (message_id, listed)
        })
        .collect()
}

async fn authorize(state: &AppState, user_id: UserId, target: Target) -> AppResult<()> {
    match target {
        Target::Channel(channel_id) => {
            let access = channel_access(state, channel_id.as_u64(), user_id).await?;
            access.require(Permissions::ATTACH_FILES)?;
            require_not_timed_out(state, access.channel.guild_id, user_id).await
        }
        Target::Dm(dm_id) => {
            if dms::is_recipient(&state.db.pool, dm_id, user_id).await? {
                Ok(())
            } else {
                Err(AppError::NotFound)
            }
        }
    }
}

pub(super) async fn upload_allowance(state: &AppState, user_id: UserId) -> AppResult<u64> {
    let settings = instance::settings(&state.db.pool).await?;
    let account = instance::account(&state.db.pool, user_id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let per_file = settings.max_file_bytes.clamp(1, MAX_FILE_BYTES_CEILING);
    let allowance = match account
        .storage_quota_bytes
        .or(settings.default_storage_quota_bytes)
    {
        Some(quota) => per_file.min(quota.saturating_sub(account.storage_used_bytes)),
        None => per_file,
    };
    if allowance <= 0 {
        return Err(AppError::PayloadTooLarge);
    }
    Ok(allowance as u64)
}

async fn stage(mut field: Field<'_>, temp_path: &FilePath, limit: u64) -> AppResult<Staged> {
    let filename = sanitized_filename(field.file_name());
    let declared = field.content_type().and_then(normalized_content_type);
    let mut out = tokio::fs::File::create(temp_path)
        .await
        .map_err(io_failure)?;
    let mut head = Vec::with_capacity(media::SNIFF_BYTES);
    let mut size = 0u64;
    while let Some(chunk) = field.chunk().await.map_err(invalid_multipart)? {
        size += chunk.len() as u64;
        if size > limit {
            return Err(AppError::PayloadTooLarge);
        }
        let wanted = media::SNIFF_BYTES
            .saturating_sub(head.len())
            .min(chunk.len());
        head.extend_from_slice(&chunk[..wanted]);
        out.write_all(&chunk).await.map_err(io_failure)?;
    }
    out.flush().await.map_err(io_failure)?;
    Ok(Staged {
        filename,
        declared,
        head,
        size,
    })
}

async fn receive(
    state: &AppState,
    user_id: UserId,
    multipart: &mut Multipart,
    temp_path: &FilePath,
) -> AppResult<Staged> {
    let limit = upload_allowance(state, user_id).await?;
    let mut target: Option<Target> = None;
    let mut staged: Option<Staged> = None;
    while let Some(field) = multipart.next_field().await.map_err(invalid_multipart)? {
        let name = field.name().map(str::to_owned);
        match name.as_deref() {
            Some(kind @ ("channel_id" | "dm_id")) => {
                let text = field.text().await.map_err(invalid_multipart)?;
                let id = Snowflake::parse_decimal(text.trim()).ok_or_else(|| {
                    AppError::BadRequest(format!("{kind} must be a decimal identifier"))
                })?;
                if target.is_some() {
                    return Err(AppError::BadRequest(
                        "only one of channel_id and dm_id is allowed".into(),
                    ));
                }
                let wanted = if kind == "dm_id" {
                    Target::Dm(id)
                } else {
                    Target::Channel(id)
                };
                authorize(state, user_id, wanted).await?;
                target = Some(wanted);
            }
            Some("file") => {
                if staged.is_some() {
                    return Err(AppError::BadRequest(
                        "only one file field is allowed".into(),
                    ));
                }
                staged = Some(stage(field, temp_path, limit).await?);
            }
            _ => {}
        }
    }
    if target.is_none() {
        return Err(AppError::BadRequest(
            "channel_id or dm_id field is required".into(),
        ));
    }
    let staged = staged.ok_or_else(|| AppError::BadRequest("file field is required".into()))?;
    if staged.size == 0 {
        return Err(AppError::BadRequest("file must not be empty".into()));
    }
    Ok(staged)
}

async fn process_image(
    state: &AppState,
    kind: ImageKind,
    source: PathBuf,
    stored_name: String,
) -> AppResult<Processed> {
    let slots = state.image_jobs.clone();
    let permit = tokio::time::timeout(IMAGE_QUEUE_TIMEOUT, slots.acquire_owned())
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or(AppError::Unavailable)?;
    let directory = state.config.attachment_dir.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        media::process(kind, &source, &directory, &stored_name)
    })
    .await
    .map_err(anyhow::Error::from)?;
    outcome.map_err(|error| match error {
        MediaError::Io(error) => io_failure(error),
        refused => AppError::BadRequest(refused.to_string()),
    })
}

async fn store(
    state: &AppState,
    user_id: UserId,
    id: AttachmentId,
    staged: Staged,
    temp_path: &FilePath,
) -> AppResult<Attachment> {
    let pending = attachments::count_pending(&state.db.pool, user_id).await?;
    if pending >= MAX_PENDING_UPLOADS {
        return Err(AppError::BadRequest(format!(
            "at most {MAX_PENDING_UPLOADS} uploads can wait for their message"
        )));
    }
    let stored_name = id.to_string();
    let detected = media::sniff(&staged.head, staged.declared.as_deref());
    let mut record = StoredAttachment {
        id,
        message_id: None,
        dm_message_id: None,
        uploader_id: Some(user_id),
        filename: staged.filename,
        stored_name: stored_name.clone(),
        content_type: Some(detected.content_type().to_string()),
        size_bytes: i64::try_from(staged.size).unwrap_or(i64::MAX),
        width: None,
        height: None,
        thumb_path: None,
    };
    match detected {
        Detected::Image(kind) => {
            let processed =
                process_image(state, kind, temp_path.to_path_buf(), stored_name).await?;
            record.size_bytes = i64::try_from(processed.size_bytes).unwrap_or(i64::MAX);
            record.width = Some(processed.width);
            record.height = Some(processed.height);
            record.thumb_path = Some(processed.thumb_name);
            let _ = local_fs::remove(temp_path).await;
        }
        Detected::Other(_) => {
            let target = state.config.attachment_dir.join(&stored_name);
            tokio::fs::rename(temp_path, &target)
                .await
                .map_err(io_failure)?;
        }
    }
    attachments::insert_pending(&state.db.pool, &record).await?;
    Ok(present(state, &record))
}

async fn discard(state: &AppState, id: AttachmentId) {
    let stored_name = id.to_string();
    let names = [
        format!("{stored_name}{UPLOAD_SUFFIX}"),
        media::thumbnail_name(&stored_name, false),
        media::thumbnail_name(&stored_name, true),
        stored_name,
    ];
    local_fs::remove_all(&state.config.attachment_dir, &names).await;
}

pub async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<Attachment>> {
    state.throttle(&format!("upload:{}", user.id), UPLOAD_LIMIT, UPLOAD_WINDOW)?;
    local_fs::ensure(&state.config.attachment_dir)
        .await
        .map_err(io_failure)?;
    let id = state.next_id().await;
    let temp_path = state
        .config
        .attachment_dir
        .join(format!("{id}{UPLOAD_SUFFIX}"));
    let stored = match receive(&state, user.id, &mut multipart, &temp_path).await {
        Ok(staged) => store(&state, user.id, id, staged, &temp_path).await,
        Err(error) => Err(error),
    };
    if stored.is_err() {
        discard(&state, id).await;
    }
    stored.map(Json)
}

pub async fn cancel(
    State(state): State<AppState>,
    user: AuthUser,
    Path(attachment_id): Path<u64>,
) -> AppResult<&'static str> {
    let id = AttachmentId::from_u64(attachment_id);
    let names = attachments::delete_pending(&state.db.pool, id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    local_fs::remove_all(&state.config.attachment_dir, &names).await;
    Ok("ok")
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<Vec<Attachment>>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    let mut grouped = attachments::for_messages(&state.db.pool, &[message.id]).await?;
    let stored = grouped.remove(&message.id).unwrap_or_default();
    Ok(Json(
        stored.iter().map(|entry| present(&state, entry)).collect(),
    ))
}

async fn readable(state: &AppState, id: AttachmentId, user_id: UserId) -> AppResult<()> {
    let scope = attachments::scope(&state.db.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let allowed = match scope {
        AttachmentScope::Channel { channel_id, .. } => {
            channel_access(state, channel_id.as_u64(), user_id).await?;
            true
        }
        AttachmentScope::Dm(dm_id) => dms::is_recipient(&state.db.pool, dm_id, user_id).await?,
        AttachmentScope::Pending(uploader_id) => uploader_id == Some(user_id),
        AttachmentScope::Removed => false,
    };
    if allowed {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

async fn serve(
    state: &AppState,
    id: AttachmentId,
    variant: Variant,
    exp: Option<u64>,
    request: Request,
) -> AppResult<Response> {
    let pool = &state.db.pool;
    let scope = attachments::scope(pool, id).await?;
    if matches!(scope, None | Some(AttachmentScope::Removed)) {
        return Err(AppError::NotFound);
    }
    let stored = attachments::get(pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let (name, content_type) = match variant {
        Variant::Original => {
            let content_type = stored
                .content_type
                .clone()
                .unwrap_or_else(|| media::OCTET_STREAM.to_string());
            (stored.stored_name.clone(), content_type)
        }
        Variant::Thumbnail => {
            let thumb = stored.thumb_path.clone().ok_or(AppError::NotFound)?;
            let content_type = media::thumbnail_content_type(&thumb).to_string();
            (thumb, content_type)
        }
    };
    if !local_fs::is_plain_name(&name) {
        return Err(AppError::NotFound);
    }
    let path = state.config.attachment_dir.join(&name);
    let served = match ServeFile::new(&path).oneshot(request).await {
        Ok(served) => served,
        Err(never) => match never {},
    };
    if served.status() == StatusCode::NOT_FOUND {
        return Err(AppError::NotFound);
    }
    let inline = variant == Variant::Thumbnail || media::is_inline(&content_type);
    let mut response = served.map(axum::body::Body::new);
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, header(&content_type));
    headers.insert(
        CONTENT_DISPOSITION,
        header(&content_disposition(&stored.filename, inline)),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(FILE_POLICY),
    );
    headers.insert(
        CACHE_CONTROL,
        header(&cache_control(exp, AppState::now_secs())),
    );
    Ok(response)
}

pub async fn download(
    State(state): State<AppState>,
    Path(attachment_id): Path<u64>,
    Query(query): Query<SignedQuery>,
    request: Request,
) -> AppResult<Response> {
    let id = AttachmentId::from_u64(attachment_id);
    let variant = query.variant();
    let valid = signed_url::verify(
        &state.config.attachment_url_secret,
        id,
        variant,
        query.exp,
        &query.sig,
        AppState::now_secs(),
    );
    if !valid {
        return Err(AppError::Forbidden);
    }
    serve(&state, id, variant, Some(query.exp), request).await
}

pub async fn download_authenticated(
    State(state): State<AppState>,
    user: AuthUser,
    Path(attachment_id): Path<u64>,
    request: Request,
) -> AppResult<Response> {
    let id = AttachmentId::from_u64(attachment_id);
    readable(&state, id, user.id).await?;
    serve(&state, id, Variant::Original, None, request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_reduced_to_their_last_segment() {
        assert_eq!(sanitized_filename(Some("photo.png")), "photo.png");
        assert_eq!(
            sanitized_filename(Some("C:\\Users\\moi\\photo.png")),
            "photo.png"
        );
        assert_eq!(sanitized_filename(Some("../../etc/passwd")), "passwd");
        assert_eq!(
            sanitized_filename(Some("  rapport\u{7}.pdf ")),
            "rapport.pdf"
        );
        assert_eq!(sanitized_filename(Some("dossier/")), "file");
        assert_eq!(sanitized_filename(None), "file");
        let long = "é".repeat(FILENAME_MAX_CHARS + 20);
        assert_eq!(
            sanitized_filename(Some(&long)).chars().count(),
            FILENAME_MAX_CHARS
        );
    }

    #[test]
    fn declared_types_are_only_kept_when_they_are_plain_tokens() {
        assert_eq!(
            normalized_content_type("Audio/MP4; codecs=mp4a"),
            Some("audio/mp4".into())
        );
        assert_eq!(
            normalized_content_type("image/svg+xml"),
            Some("image/svg+xml".into())
        );
        assert_eq!(normalized_content_type("text"), None);
        assert_eq!(normalized_content_type("text/"), None);
        assert_eq!(normalized_content_type("te xt/html"), None);
        assert_eq!(
            normalized_content_type(&format!("a/{}", "b".repeat(200))),
            None
        );
    }

    #[test]
    fn dispositions_only_show_verified_media_inline() {
        assert_eq!(
            content_disposition("photo.png", true),
            "inline; filename=\"photo.png\"; filename*=UTF-8''photo.png"
        );
        assert_eq!(
            content_disposition("été \"2026\".html", false),
            "attachment; filename=\"_t_ _2026_.html\"; filename*=UTF-8''%C3%A9t%C3%A9%20%222026%22.html"
        );
        assert!(header(&content_disposition("a\r\nSet-Cookie: x=1", false))
            .to_str()
            .is_ok_and(|value| !value.contains('\r') && !value.contains('\n')));
        assert_eq!(header("bad\nvalue"), HeaderValue::from_static("attachment"));
    }

    #[test]
    fn signed_downloads_are_cached_until_their_link_expires() {
        assert_eq!(cache_control(Some(1_500), 1_000), "private, max-age=500");
        assert_eq!(cache_control(Some(900), 1_000), "private, max-age=0");
        assert_eq!(
            cache_control(Some(10_000_000), 1_000),
            format!("private, max-age={CACHE_MAX_AGE_SECS}")
        );
        assert_eq!(cache_control(None, 1_000), "private, no-store");
    }

    #[test]
    fn the_thumb_flag_selects_the_thumbnail() {
        let query = |thumb: Option<&str>| SignedQuery {
            exp: 1,
            sig: String::new(),
            thumb: thumb.map(str::to_string),
        };
        assert_eq!(query(None).variant(), Variant::Original);
        assert_eq!(query(Some("0")).variant(), Variant::Original);
        assert_eq!(query(Some("1")).variant(), Variant::Thumbnail);
        assert_eq!(query(Some("true")).variant(), Variant::Thumbnail);
    }
}
