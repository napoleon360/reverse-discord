use super::uploads::{
    discard, invalid_multipart, io_failure, reserve_quota, sanitized_filename, stage, store,
    upload_allowance, Staged, UPLOADS_IN_FLIGHT, UPLOAD_SLOT_WAIT,
};
use crate::error::{AppError, AppResult};
use crate::maintenance::UPLOAD_SUFFIX;
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::media::Detected;
use axum::body::to_bytes;
use axum::extract::{FromRequest, Multipart, Request};
use axum::http::header::CONTENT_TYPE;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_db::repos::attachments;
use rcord_proto::hardening::{privileged_field, PRIVILEGED_FIELD_CODE, PRIVILEGED_FIELD_MESSAGE};
use rcord_proto::ids::{AttachmentId, UserId};
use rcord_proto::interaction::{
    AttachmentRef, MessageFile, ATTACHMENT_DESCRIPTION_MAX_CHARS, BOT_FILES_LIMIT,
    BOT_FILES_WINDOW_SECS, FILES_LIMIT, FILES_LIMIT_CODE, MESSAGE_FILES_MAX,
};
use rcord_proto::rest::spoiler_filename;
use rcord_proto::ProtoError;
use serde::de::DeserializeOwned;
use std::path::PathBuf;
use std::time::Duration;

pub const JSON_BODY_MAX_BYTES: usize = 2 * 1024 * 1024;
const PAYLOAD_JSON_MAX_BYTES: usize = 256 * 1024;
const FILE_INDEX_DIGITS: usize = 2;

pub struct Received {
    index: usize,
    id: AttachmentId,
    temp: PathBuf,
    staged: Staged,
}

pub struct Incoming<T> {
    pub body: T,
    pub files: Vec<Received>,
}

pub struct Committed {
    pub files: Vec<MessageFile>,
    pub kept: Vec<AttachmentId>,
}

fn is_multipart(request: &Request) -> bool {
    request
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("multipart/form-data")
        })
}

fn is_json(request: &Request) -> bool {
    request
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| {
            let kind = value.trim().to_ascii_lowercase();
            kind == "application/json"
                || (kind.starts_with("application/") && kind.ends_with("+json"))
        })
}

fn files_limit() -> AppError {
    AppError::Proto(ProtoError::new(FILES_LIMIT_CODE, FILES_LIMIT))
}

fn file_index(name: &str) -> Option<usize> {
    let inner = name.strip_prefix("files[")?.strip_suffix(']')?;
    if inner.is_empty()
        || inner.len() > FILE_INDEX_DIGITS
        || !inner.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    inner.parse().ok()
}

pub async fn drop_received(received: &[Received]) {
    for file in received {
        let _ = local_fs::remove(&file.temp).await;
    }
}

pub async fn read<T: DeserializeOwned>(
    state: &AppState,
    uploader: Option<UserId>,
    request: Request,
) -> AppResult<Result<Incoming<T>, Response>> {
    if !is_multipart(&request) {
        if !is_json(&request) {
            return Ok(Err((
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Expected request with `Content-Type: application/json`",
            )
                .into_response()));
        }
        let bytes = to_bytes(request.into_body(), JSON_BODY_MAX_BYTES)
            .await
            .map_err(|_| AppError::PayloadTooLarge)?;
        return Ok(match Json::<T>::from_bytes(&bytes) {
            Ok(Json(body)) => Ok(Incoming {
                body,
                files: Vec::new(),
            }),
            Err(rejection) => Err(rejection.into_response()),
        });
    }
    let uploader = uploader.ok_or_else(|| {
        AppError::BadRequest("only applications send files inside their message request".into())
    })?;
    let mut multipart = Multipart::from_request(request, state)
        .await
        .map_err(|rejection| AppError::BadRequest(rejection.body_text()))?;
    let mut received = Vec::new();
    let payload = match collect(state, uploader, &mut multipart, &mut received).await {
        Ok(payload) => payload,
        Err(error) => {
            drop_received(&received).await;
            return Err(error);
        }
    };
    let raw = payload.unwrap_or_else(|| b"{}".to_vec());
    let parsed = serde_json::from_slice::<serde_json::Value>(&raw)
        .map_err(|error| AppError::BadRequest(format!("invalid payload_json: {error}")))
        .and_then(|value| {
            if privileged_field(&value).is_some() {
                return Err(AppError::Refused(ProtoError::new(
                    PRIVILEGED_FIELD_CODE,
                    PRIVILEGED_FIELD_MESSAGE,
                )));
            }
            serde_json::from_value::<T>(value)
                .map_err(|error| AppError::BadRequest(format!("invalid payload_json: {error}")))
        });
    match parsed {
        Ok(body) => Ok(Ok(Incoming {
            body,
            files: received,
        })),
        Err(error) => {
            drop_received(&received).await;
            Err(error)
        }
    }
}

async fn collect(
    state: &AppState,
    uploader: UserId,
    multipart: &mut Multipart,
    received: &mut Vec<Received>,
) -> AppResult<Option<Vec<u8>>> {
    let limit = upload_allowance(state, uploader).await?;
    let mut payload: Option<Vec<u8>> = None;
    while let Some(field) = multipart.next_field().await.map_err(invalid_multipart)? {
        let name = field.name().map(str::to_owned).unwrap_or_default();
        if name == "payload_json" {
            if payload.is_some() {
                return Err(AppError::BadRequest(
                    "payload_json can only be sent once".into(),
                ));
            }
            let bytes = field.bytes().await.map_err(invalid_multipart)?;
            if bytes.len() > PAYLOAD_JSON_MAX_BYTES {
                return Err(AppError::PayloadTooLarge);
            }
            payload = Some(bytes.to_vec());
            continue;
        }
        let Some(index) = file_index(&name) else {
            continue;
        };
        if received.iter().any(|file| file.index == index) {
            return Err(AppError::BadRequest(format!(
                "files[{index}] is sent twice"
            )));
        }
        if received.len() >= MESSAGE_FILES_MAX {
            return Err(files_limit());
        }
        state.throttle(
            &format!("bot-files:{uploader}"),
            BOT_FILES_LIMIT,
            Duration::from_secs(BOT_FILES_WINDOW_SECS),
        )?;
        local_fs::ensure(&state.config.attachment_dir)
            .await
            .map_err(io_failure)?;
        let id: AttachmentId = state.next_id().await;
        let temp = state
            .config
            .attachment_dir
            .join(format!("{id}{UPLOAD_SUFFIX}"));
        let staged = match stage(field, &temp, limit).await {
            Ok(staged) => staged,
            Err(error) => {
                let _ = local_fs::remove(&temp).await;
                return Err(error);
            }
        };
        if staged.size == 0 {
            let _ = local_fs::remove(&temp).await;
            return Err(AppError::BadRequest(format!("files[{index}] is empty")));
        }
        received.push(Received {
            index,
            id,
            temp,
            staged,
        });
    }
    Ok(payload)
}

fn validated_description(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > ATTACHMENT_DESCRIPTION_MAX_CHARS
        || trimmed.chars().any(char::is_control)
    {
        return Err(AppError::BadRequest(format!(
            "an attachment description holds at most {ATTACHMENT_DESCRIPTION_MAX_CHARS} printable characters"
        )));
    }
    Ok(Some(trimmed.to_string()))
}

pub async fn forget(state: &AppState, uploader: UserId, files: &[MessageFile]) {
    for file in files {
        match attachments::delete_pending(&state.db.pool, file.id, uploader).await {
            Ok(_) => discard(state, file.id).await,
            Err(error) => tracing::warn!(%error, "pending application file could not be dropped"),
        }
    }
}

pub async fn commit(
    state: &AppState,
    uploader: UserId,
    mut received: Vec<Received>,
    refs: &[AttachmentRef],
) -> AppResult<Committed> {
    received.sort_unstable_by_key(|file| file.index);
    let mut kept = Vec::new();
    for reference in refs {
        let raw = reference.raw_id().ok_or_else(|| {
            AppError::BadRequest("attachments[].id must be a file index or an attachment id".into())
        })?;
        let named = received
            .iter_mut()
            .find(|file| u64::try_from(file.index).is_ok_and(|index| index == raw));
        match named {
            Some(file) => {
                if let Some(filename) = reference.filename.as_deref() {
                    file.staged.filename = sanitized_filename(Some(filename));
                }
                file.staged.description = validated_description(reference.description.as_deref())?;
                file.staged.spoiler = reference.spoiler || spoiler_filename(&file.staged.filename);
            }
            None if matches!(reference.id, serde_json::Value::String(_)) => {
                validated_description(reference.description.as_deref())?;
                kept.push(AttachmentId::from_u64(raw));
            }
            None => {
                drop_received(&received).await;
                return Err(AppError::BadRequest(format!(
                    "attachments[].id {raw} does not match any files[n] part"
                )));
            }
        }
    }
    for file in &mut received {
        if !file.staged.spoiler {
            file.staged.spoiler = spoiler_filename(&file.staged.filename);
        }
    }
    if received.is_empty() {
        return Ok(Committed {
            files: Vec::new(),
            kept,
        });
    }
    let Some(mut ticket) = state
        .uploads
        .enter(uploader, UPLOADS_IN_FLIGHT, UPLOAD_SLOT_WAIT)
        .await
    else {
        drop_received(&received).await;
        return Err(AppError::TooManyRequests);
    };
    let mut stored: Vec<MessageFile> = Vec::with_capacity(received.len());
    let mut pending = received.into_iter();
    while let Some(file) = pending.next() {
        let image = matches!(file.staged.detected(), Detected::Image(_));
        let outcome = match reserve_quota(state, uploader, &mut ticket, file.staged.size).await {
            Ok(()) => store(state, uploader, file.id, file.staged, &file.temp).await,
            Err(error) => Err(error),
        };
        match outcome {
            Ok(attachment) => {
                state
                    .disk
                    .add(u64::try_from(attachment.size_bytes).unwrap_or_default());
                stored.push(MessageFile {
                    id: attachment.id,
                    filename: attachment.filename,
                    image,
                    video: super::messages::is_video(attachment.content_type.as_deref()),
                });
            }
            Err(error) => {
                discard(state, file.id).await;
                let rest: Vec<Received> = pending.collect();
                drop_received(&rest).await;
                drop(ticket);
                forget(state, uploader, &stored).await;
                return Err(error);
            }
        }
    }
    drop(ticket);
    Ok(Committed {
        files: stored,
        kept,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_parts_are_named_by_a_small_index() {
        assert_eq!(file_index("files[0]"), Some(0));
        assert_eq!(file_index("files[42]"), Some(42));
        assert_eq!(file_index("files[]"), None);
        assert_eq!(file_index("files[100]"), None);
        assert_eq!(file_index("files[a]"), None);
        assert_eq!(file_index("file"), None);
        assert_eq!(file_index("payload_json"), None);
    }

    #[test]
    fn descriptions_are_trimmed_and_bounded() {
        assert_eq!(validated_description(None).expect("none"), None);
        assert_eq!(validated_description(Some("  ")).expect("blank"), None);
        assert_eq!(
            validated_description(Some(" Un chat roux ")).expect("alt"),
            Some("Un chat roux".into())
        );
        assert!(validated_description(Some(&"é".repeat(ATTACHMENT_DESCRIPTION_MAX_CHARS))).is_ok());
        assert!(
            validated_description(Some(&"é".repeat(ATTACHMENT_DESCRIPTION_MAX_CHARS + 1))).is_err()
        );
        assert!(validated_description(Some("bip\u{7}")).is_err());
    }
}
