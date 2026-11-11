use super::guilds::require_member;
use super::roles::require_channel_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::storage::local_fs;
use axum::body::Bytes;
use axum::extract::multipart::MultipartError;
use axum::extract::{Multipart, Path, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_db::repos::{attachments, channels, messages};
use rcord_proto::ids::{AttachmentId, MessageId};
use rcord_proto::rest::Attachment;
use rcord_proto::Permissions;
use std::io::ErrorKind;
use std::time::Duration;

pub const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_REQUEST_BYTES: usize = MAX_FILE_BYTES + 64 * 1024;
const MAX_ATTACHMENTS_PER_MESSAGE: usize = 10;
const UPLOAD_LIMIT: u32 = 30;
const UPLOAD_WINDOW: Duration = Duration::from_secs(600);
const FILENAME_MAX_CHARS: usize = 255;
const DEFAULT_CONTENT_TYPE: &str = "application/octet-stream";

struct UploadedFile {
    filename: String,
    content_type: Option<String>,
    bytes: Bytes,
}

pub async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<Attachment>> {
    state.throttle(&format!("upload:{}", user.id), UPLOAD_LIMIT, UPLOAD_WINDOW)?;
    let mut message_id = None;
    let mut file = None;
    while let Some(field) = multipart.next_field().await.map_err(invalid_multipart)? {
        let name = field.name().map(str::to_owned);
        match name.as_deref() {
            Some("message_id") => {
                let text = field.text().await.map_err(invalid_multipart)?;
                let id = text.trim().parse::<u64>().map_err(|_| {
                    AppError::BadRequest("message_id must be an unsigned integer".into())
                })?;
                message_id = Some(MessageId::from_u64(id));
            }
            Some("file") => {
                if file.is_some() {
                    return Err(AppError::BadRequest(
                        "only one file field is allowed".into(),
                    ));
                }
                let filename = sanitized_filename(field.file_name());
                let content_type = field.content_type().and_then(normalized_content_type);
                let bytes = field.bytes().await.map_err(invalid_multipart)?;
                file = Some(UploadedFile {
                    filename,
                    content_type,
                    bytes,
                });
            }
            _ => {}
        }
    }
    let message_id =
        message_id.ok_or_else(|| AppError::BadRequest("message_id field is required".into()))?;
    let file = file.ok_or_else(|| AppError::BadRequest("file field is required".into()))?;
    if file.bytes.is_empty() {
        return Err(AppError::BadRequest("file must not be empty".into()));
    }
    if file.bytes.len() > MAX_FILE_BYTES {
        return Err(AppError::PayloadTooLarge);
    }

    let message = messages::get(&state.db.pool, message_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let channel = channels::get(&state.db.pool, message.channel_id)
        .await?
        .ok_or(AppError::NotFound)?;
    require_channel_permission(&state, &channel, user.id, Permissions::ATTACH_FILES).await?;
    if message.author_id != user.id {
        return Err(AppError::Forbidden);
    }
    let existing = attachments::list_for_message(&state.db.pool, message_id).await?;
    if existing.len() >= MAX_ATTACHMENTS_PER_MESSAGE {
        return Err(AppError::BadRequest(format!(
            "a message cannot hold more than {MAX_ATTACHMENTS_PER_MESSAGE} attachments"
        )));
    }

    let id = state.next_id().await;
    let stored_name = id.to_string();
    let path = state.config.attachment_dir.join(&stored_name);
    let size_bytes = file.bytes.len() as i64;
    local_fs::write_bytes(&path, &file.bytes)
        .await
        .map_err(anyhow::Error::from)?;
    let inserted = attachments::insert(
        &state.db.pool,
        id,
        message_id,
        &file.filename,
        &stored_name,
        file.content_type.as_deref(),
        size_bytes,
    )
    .await;
    if let Err(err) = inserted {
        let _ = local_fs::remove(&path).await;
        return Err(err.into());
    }
    Ok(Json(Attachment {
        id,
        message_id,
        filename: file.filename,
        content_type: file.content_type,
        size_bytes,
        url: attachment_url(id),
    }))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<Vec<Attachment>>> {
    let message = messages::get(&state.db.pool, MessageId::from_u64(message_id))
        .await?
        .filter(|message| message.channel_id.as_u64() == channel_id)
        .ok_or(AppError::NotFound)?;
    let channel = channels::get(&state.db.pool, message.channel_id)
        .await?
        .ok_or(AppError::NotFound)?;
    require_member(&state, channel.guild_id, user.id).await?;
    let stored = attachments::list_for_message(&state.db.pool, message.id).await?;
    Ok(Json(
        stored
            .into_iter()
            .map(|attachment| Attachment {
                id: attachment.id,
                message_id: attachment.message_id,
                filename: attachment.filename,
                content_type: attachment.content_type,
                size_bytes: attachment.size_bytes,
                url: attachment_url(attachment.id),
            })
            .collect(),
    ))
}

pub async fn download(
    State(state): State<AppState>,
    user: AuthUser,
    Path(attachment_id): Path<u64>,
) -> AppResult<Response> {
    let attachment = attachments::get(&state.db.pool, AttachmentId::from_u64(attachment_id))
        .await?
        .ok_or(AppError::NotFound)?;
    require_member(&state, attachment.guild_id, user.id).await?;
    let path = state.config.attachment_dir.join(&attachment.stored_name);
    let bytes = match local_fs::read_bytes(&path).await {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Err(AppError::NotFound),
        Err(err) => return Err(anyhow::Error::from(err).into()),
    };
    let disposition = content_disposition(&attachment.filename);
    let content_type = attachment
        .content_type
        .unwrap_or_else(|| DEFAULT_CONTENT_TYPE.to_string());
    let headers = [
        (CONTENT_TYPE, content_type),
        (CONTENT_DISPOSITION, disposition),
        (X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
    ];
    Ok((headers, bytes).into_response())
}

fn attachment_url(id: AttachmentId) -> String {
    format!("/api/v1/attachments/{id}")
}

fn invalid_multipart(err: MultipartError) -> AppError {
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

fn content_disposition(filename: &str) -> String {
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
    format!("attachment; filename=\"{ascii}\"")
}
