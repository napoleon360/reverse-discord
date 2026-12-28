use super::messages::channel_message;
use super::moderation::require_participation;
use super::roles::channel_access;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::maintenance::UPLOAD_SUFFIX;
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::media::{self, Detected, ImageKind, Processed};
use crate::storage::signed_url::{self, Presented, UrlScope, Variant};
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
use rcord_db::repos::{dms, instance, upload_sessions};
use rcord_proto::admin::InstanceSettings;
use rcord_proto::admin::MAX_FILE_BYTES_CEILING;
use rcord_proto::hardening::{INSTANCE_STORAGE_FULL, USER_STORAGE_FULL};
use rcord_proto::ids::{AttachmentId, ChannelId, MessageId, UserId};
use rcord_proto::rest::{
    spoiler_filename, Attachment, UpdateUploadRequest, VOICE_MESSAGE_MAX_DURATION_MS,
    VOICE_WAVEFORM_MAX_BYTES,
};
use rcord_proto::uploads::DIRECT_UPLOAD_MAX_BYTES;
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
pub const DIRECT_REQUEST_BYTES: usize = DIRECT_UPLOAD_MAX_BYTES as usize + 64 * 1024;
const MAX_PENDING_UPLOADS: i64 = 20;
const UPLOAD_LIMIT: u32 = 30;
const UPLOAD_WINDOW: Duration = Duration::from_secs(600);
const FILENAME_MAX_CHARS: usize = 255;
pub(super) const IMAGE_QUEUE_TIMEOUT: Duration = Duration::from_secs(20);
const CACHE_MAX_AGE_SECS: u64 = 86_400;
const VOICE_FIELD_MAX_BYTES: usize = 512;
pub const ENCRYPTED_FILENAME: &str = "encrypted.bin";
const ENCRYPTED_MIN_BYTES: u64 = 17;
const FILE_POLICY: &str =
    "default-src 'none'; img-src 'self'; media-src 'self'; style-src 'unsafe-inline'; sandbox";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Channel(ChannelId),
    Dm(ChannelId),
}

pub(super) struct Staged {
    pub(super) filename: String,
    declared: Option<String>,
    head: Vec<u8>,
    pub(super) size: u64,
    voice: Option<VoiceNote>,
    pub(super) spoiler: bool,
    encrypted: bool,
    pub(super) description: Option<String>,
}

impl Staged {
    pub(super) fn detected(&self) -> Detected {
        media::sniff(&self.head, self.declared.as_deref())
    }

    pub(super) fn declared(&self) -> Option<&str> {
        self.declared.as_deref()
    }

    pub(super) fn assembled(
        filename: String,
        declared: Option<String>,
        head: Vec<u8>,
        size: u64,
        spoiler: bool,
    ) -> Self {
        Self {
            filename,
            declared,
            head,
            size,
            voice: None,
            spoiler,
            encrypted: false,
            description: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct VoiceNote {
    duration_ms: u32,
    waveform: String,
}

fn waveform_bytes(raw: &str) -> Option<usize> {
    let bytes = raw.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let padding = bytes.iter().rev().take_while(|byte| **byte == b'=').count();
    let body = &bytes[..bytes.len() - padding];
    let alphabet = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(*byte, b'+' | b'/');
    (padding <= 2 && body.iter().all(alphabet)).then(|| bytes.len() / 4 * 3 - padding)
}

fn voice_note(duration: Option<String>, waveform: Option<String>) -> AppResult<Option<VoiceNote>> {
    let (duration, waveform) = match (duration, waveform) {
        (None, None) => return Ok(None),
        (Some(duration), Some(waveform)) => (duration, waveform),
        _ => {
            return Err(AppError::BadRequest(
                "duration_ms and waveform go together".into(),
            ))
        }
    };
    let duration_ms = duration
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|ms| (1..=VOICE_MESSAGE_MAX_DURATION_MS).contains(ms))
        .ok_or_else(|| {
            AppError::BadRequest(format!(
                "duration_ms must be between 1 and {VOICE_MESSAGE_MAX_DURATION_MS}"
            ))
        })?;
    let waveform = waveform.trim().to_string();
    if !waveform_bytes(&waveform).is_some_and(|size| size <= VOICE_WAVEFORM_MAX_BYTES) {
        return Err(AppError::BadRequest(format!(
            "waveform must be base64 of 1 to {VOICE_WAVEFORM_MAX_BYTES} bytes"
        )));
    }
    Ok(Some(VoiceNote {
        duration_ms,
        waveform,
    }))
}

async fn short_text(field: Field<'_>, name: &str) -> AppResult<String> {
    let text = field.text().await.map_err(invalid_multipart)?;
    if text.len() > VOICE_FIELD_MAX_BYTES {
        return Err(AppError::BadRequest(format!("{name} is too long")));
    }
    Ok(text)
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

pub(super) fn sanitized_filename(raw: Option<&str>) -> String {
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

pub(super) fn normalized_content_type(raw: &str) -> Option<String> {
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

pub(super) fn present(state: &AppState, scope: UrlScope, stored: &StoredAttachment) -> Attachment {
    let secret = &state.config.attachment_url_secret;
    let exp = signed_url::expiry(AppState::now_secs(), state.config.attachment_url_ttl_secs);
    let stamp = state.access.stamp(scope);
    Attachment {
        id: stored.id,
        message_id: stored.owner_message(),
        filename: stored.filename.clone(),
        content_type: stored.content_type.clone(),
        size_bytes: stored.size_bytes,
        width: stored.width,
        height: stored.height,
        url: signed_url::path(secret, stored.id, Variant::Original, exp, &stamp),
        thumb_url: stored
            .thumb_path
            .as_ref()
            .map(|_| signed_url::path(secret, stored.id, Variant::Thumbnail, exp, &stamp)),
        duration_ms: stored.duration_ms,
        waveform: stored.waveform.clone(),
        spoiler: stored.spoiler,
        sensitive: stored.sensitive,
        encrypted: stored.encrypted,
        animated: stored.animated,
        description: stored.description.clone(),
    }
}

pub(super) fn present_grouped(
    state: &AppState,
    grouped: HashMap<MessageId, Vec<StoredAttachment>>,
    scope_of: impl Fn(MessageId) -> UrlScope,
) -> HashMap<MessageId, Vec<Attachment>> {
    grouped
        .into_iter()
        .map(|(message_id, stored)| {
            let scope = scope_of(message_id);
            let listed = stored
                .iter()
                .map(|entry| present(state, scope, entry))
                .collect();
            (message_id, listed)
        })
        .collect()
}

pub(super) fn url_scope(scope: Option<&AttachmentScope>) -> UrlScope {
    match scope {
        Some(AttachmentScope::Channel { guild_id, .. })
        | Some(AttachmentScope::Removed(Some(guild_id))) => UrlScope::Guild(*guild_id),
        Some(AttachmentScope::Dm(dm_id)) => UrlScope::Dm(*dm_id),
        Some(AttachmentScope::Pending(_)) | Some(AttachmentScope::Removed(None)) | None => {
            UrlScope::Private
        }
    }
}

pub(super) async fn authorize(
    state: &AppState,
    user_id: UserId,
    target: Target,
) -> AppResult<bool> {
    match target {
        Target::Channel(channel_id) => {
            let access = channel_access(state, channel_id.as_u64(), user_id).await?;
            access.require(Permissions::ATTACH_FILES)?;
            require_participation(state, access.channel.guild_id, user_id).await?;
            Ok(false)
        }
        Target::Dm(dm_id) => {
            let channel = super::dms::writable_channel(state, dm_id.as_u64(), user_id).await?;
            Ok(channel.is_encrypted)
        }
    }
}

pub(super) fn sealed_upload(
    staged: &mut Staged,
    secret: bool,
    encrypted: bool,
    extras: bool,
) -> AppResult<()> {
    match (secret, encrypted) {
        (true, false) => return Err(super::dms::plaintext_refused()),
        (false, true) => return Err(super::dms::ciphertext_outside()),
        (false, false) => return Ok(()),
        (true, true) => {}
    }
    if extras {
        return Err(AppError::BadRequest(
            "an encrypted upload carries no duration_ms, waveform or spoiler field".into(),
        ));
    }
    if staged.size < ENCRYPTED_MIN_BYTES {
        return Err(AppError::BadRequest(
            "an encrypted upload holds at least its authentication tag".into(),
        ));
    }
    staged.filename = ENCRYPTED_FILENAME.to_string();
    staged.declared = None;
    staged.encrypted = true;
    Ok(())
}

fn allowance(per_file: i64, quotas: [Option<(i64, i64)>; 2]) -> i64 {
    quotas
        .into_iter()
        .flatten()
        .map(|(quota, used)| quota.saturating_sub(used))
        .fold(per_file, i64::min)
}

pub async fn media_footprint(state: &AppState, user_id: UserId) -> AppResult<u64> {
    let owners = instance::media_owners(&state.db.pool, user_id).await?;
    let prefixes: Vec<String> = owners
        .into_iter()
        .map(|owner| format!("{owner}_"))
        .collect();
    let directory = crate::maintenance::avatar_dir(&state.config);
    Ok(tokio::task::spawn_blocking(move || {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .filter(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                prefixes
                    .iter()
                    .any(|prefix| name.starts_with(prefix.as_str()))
            })
            .filter_map(|entry| entry.metadata().ok())
            .filter(|metadata| metadata.is_file())
            .map(|metadata| metadata.len())
            .sum()
    })
    .await
    .unwrap_or_default())
}

pub async fn storage_admission(state: &AppState, payer: UserId, incoming: u64) -> AppResult<()> {
    let settings = instance::settings(&state.db.pool).await?;
    let (mine, total) = upload_sessions::reserved(&state.db.pool, payer).await?;
    let account = instance::account(&state.db.pool, payer)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let incoming = i64::try_from(incoming).unwrap_or(i64::MAX);
    if let Some(quota) = account
        .storage_quota_bytes
        .or(settings.default_storage_quota_bytes)
    {
        let media = i64::try_from(media_footprint(state, payer).await?).unwrap_or(i64::MAX);
        let used = account
            .storage_used_bytes
            .saturating_add(media)
            .saturating_add(mine);
        if used.saturating_add(incoming) > quota {
            return Err(AppError::StorageFull(USER_STORAGE_FULL));
        }
    }
    if let Some(quota) = settings.instance_storage_quota_bytes {
        let on_disk = i64::try_from(state.disk.usage(&state.config).await).unwrap_or(i64::MAX);
        let used = on_disk
            .max(instance::attachment_bytes(&state.db.pool).await?)
            .saturating_add(total);
        if used.saturating_add(incoming) > quota {
            return Err(AppError::StorageFull(INSTANCE_STORAGE_FULL));
        }
    }
    Ok(())
}

pub async fn instance_room(state: &AppState) -> AppResult<()> {
    let settings = instance::settings(&state.db.pool).await?;
    if let Some(quota) = settings.instance_storage_quota_bytes {
        let on_disk = i64::try_from(state.disk.usage(&state.config).await).unwrap_or(i64::MAX);
        let reserved = upload_sessions::reserved_total(&state.db.pool).await?;
        if on_disk.saturating_add(reserved) >= quota {
            return Err(AppError::StorageFull(INSTANCE_STORAGE_FULL));
        }
    }
    Ok(())
}

pub const UPLOADS_IN_FLIGHT: usize = 3;
pub const UPLOAD_SLOT_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

#[derive(Default)]
pub struct UploadLedger {
    inner: std::sync::Mutex<LedgerState>,
}

#[derive(Default)]
struct LedgerState {
    slots: std::collections::HashMap<UserId, std::sync::Arc<tokio::sync::Semaphore>>,
    reserved: std::collections::HashMap<UserId, u64>,
    total: u64,
}

impl LedgerState {
    fn unhold(&mut self, user_id: UserId, bytes: u64) {
        self.total = self.total.saturating_sub(bytes);
        if let Some(mine) = self.reserved.get_mut(&user_id) {
            *mine = mine.saturating_sub(bytes);
            if *mine == 0 {
                self.reserved.remove(&user_id);
            }
        }
    }

    fn forget_idle(&mut self, user_id: UserId) {
        if self
            .slots
            .get(&user_id)
            .is_some_and(|slots| std::sync::Arc::strong_count(slots) == 1)
        {
            self.slots.remove(&user_id);
        }
    }
}

pub struct UploadTicket {
    ledger: std::sync::Arc<UploadLedger>,
    user_id: UserId,
    bytes: u64,
    permit: Option<tokio::sync::OwnedSemaphorePermit>,
}

fn ledger_lock(ledger: &UploadLedger) -> std::sync::MutexGuard<'_, LedgerState> {
    ledger
        .inner
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl UploadLedger {
    pub async fn enter(
        self: &std::sync::Arc<Self>,
        user_id: UserId,
        max: usize,
        wait: std::time::Duration,
    ) -> Option<UploadTicket> {
        let slots = {
            let mut state = ledger_lock(self);
            std::sync::Arc::clone(
                state
                    .slots
                    .entry(user_id)
                    .or_insert_with(|| std::sync::Arc::new(tokio::sync::Semaphore::new(max))),
            )
        };
        let acquired = tokio::time::timeout(wait, slots.acquire_owned()).await;
        match acquired {
            Ok(Ok(permit)) => Some(UploadTicket {
                ledger: std::sync::Arc::clone(self),
                user_id,
                bytes: 0,
                permit: Some(permit),
            }),
            _ => {
                ledger_lock(self).forget_idle(user_id);
                None
            }
        }
    }

    pub fn reserve(self: &std::sync::Arc<Self>, user_id: UserId) -> UploadTicket {
        UploadTicket {
            ledger: std::sync::Arc::clone(self),
            user_id,
            bytes: 0,
            permit: None,
        }
    }

    pub fn hold(&self, ticket: &mut UploadTicket, bytes: u64) -> (u64, u64) {
        let mut state = ledger_lock(self);
        let mine = state.reserved.entry(ticket.user_id).or_default();
        *mine = mine.saturating_add(bytes);
        let mine = *mine;
        state.total = state.total.saturating_add(bytes);
        ticket.bytes = ticket.bytes.saturating_add(bytes);
        (mine, state.total)
    }

    pub fn release(&self, ticket: &mut UploadTicket) {
        ledger_lock(self).unhold(ticket.user_id, ticket.bytes);
        ticket.bytes = 0;
    }
}

impl Drop for UploadTicket {
    fn drop(&mut self) {
        drop(self.permit.take());
        let mut state = ledger_lock(&self.ledger);
        state.unhold(self.user_id, self.bytes);
        state.forget_idle(self.user_id);
    }
}

pub(super) struct QuotaRooms {
    pub(super) per_file: i64,
    personal: Option<(i64, i64)>,
    shared: Option<(i64, i64)>,
    reserved: (i64, i64),
    seen: (i64, i64),
}

impl QuotaRooms {
    fn personal_used(&self) -> Option<(i64, i64)> {
        self.personal
            .map(|(quota, used)| (quota, used.saturating_add(self.reserved.0)))
    }

    fn shared_used(&self) -> Option<(i64, i64)> {
        self.shared
            .map(|(quota, used)| (quota, used.saturating_add(self.reserved.1)))
    }

    fn personal_room(&self) -> Option<u64> {
        self.personal_used()
            .map(|(quota, used)| u64::try_from(quota.saturating_sub(used)).unwrap_or(0))
    }

    fn shared_room(&self) -> Option<u64> {
        self.shared_used()
            .map(|(quota, used)| u64::try_from(quota.saturating_sub(used)).unwrap_or(0))
    }

    pub(super) fn committed_rooms(&self) -> (Option<i64>, Option<i64>) {
        (
            self.personal
                .map(|(quota, used)| quota.saturating_sub(used)),
            self.shared.map(|(quota, used)| quota.saturating_sub(used)),
        )
    }

    pub(super) fn committed_seen(&self) -> (i64, i64) {
        self.seen
    }

    pub(super) fn personal_quota(&self) -> Option<i64> {
        self.personal.map(|(quota, _)| quota)
    }

    pub(super) fn personal_remaining(&self) -> Option<i64> {
        self.personal_used()
            .map(|(quota, used)| quota.saturating_sub(used).max(0))
    }

    pub(super) fn allowance(&self) -> i64 {
        allowance(self.per_file, [self.personal_used(), self.shared_used()])
    }
}

pub(super) fn per_file_limit(state: &AppState, settings: &InstanceSettings) -> i64 {
    settings
        .max_file_bytes
        .clamp(1, MAX_FILE_BYTES_CEILING)
        .min(state.max_upload_bytes)
}

pub(super) async fn upload_allowance(state: &AppState, user_id: UserId) -> AppResult<u64> {
    let rooms = quota_rooms(state, user_id).await?;
    if rooms
        .personal_used()
        .is_some_and(|(quota, used)| used >= quota)
    {
        return Err(AppError::StorageFull(USER_STORAGE_FULL));
    }
    if rooms
        .shared_used()
        .is_some_and(|(quota, used)| used >= quota)
    {
        return Err(AppError::StorageFull(INSTANCE_STORAGE_FULL));
    }
    let allowance = rooms.allowance();
    if allowance <= 0 {
        return Err(AppError::PayloadTooLarge);
    }
    Ok(allowance as u64)
}

pub(super) async fn quota_rooms(state: &AppState, user_id: UserId) -> AppResult<QuotaRooms> {
    let settings = instance::settings(&state.db.pool).await?;
    let reserved = upload_sessions::reserved(&state.db.pool, user_id).await?;
    let account = instance::account(&state.db.pool, user_id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let per_file = per_file_limit(state, &settings);
    let personal = account
        .storage_quota_bytes
        .or(settings.default_storage_quota_bytes)
        .map(|quota| (quota, account.storage_used_bytes));
    let personal = match personal {
        Some((quota, used)) => {
            let media = i64::try_from(media_footprint(state, user_id).await?).unwrap_or(i64::MAX);
            Some((quota, used.saturating_add(media)))
        }
        None => None,
    };
    let mut stored = 0;
    let shared = match settings.instance_storage_quota_bytes {
        Some(quota) => {
            let on_disk = i64::try_from(state.disk.usage(&state.config).await).unwrap_or(i64::MAX);
            stored = instance::attachment_bytes(&state.db.pool).await?;
            Some((quota, on_disk.max(stored)))
        }
        None => None,
    };
    Ok(QuotaRooms {
        per_file,
        personal,
        shared,
        reserved,
        seen: (account.storage_used_bytes, stored),
    })
}

pub(super) async fn stage(
    mut field: Field<'_>,
    temp_path: &FilePath,
    limit: u64,
) -> AppResult<Staged> {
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
        voice: None,
        spoiler: false,
        encrypted: false,
        description: None,
    })
}

async fn receive(
    state: &AppState,
    user_id: UserId,
    multipart: &mut Multipart,
    temp_path: &FilePath,
) -> AppResult<Staged> {
    let limit = upload_allowance(state, user_id)
        .await?
        .min(DIRECT_UPLOAD_MAX_BYTES as u64);
    let mut target: Option<Target> = None;
    let mut staged: Option<Staged> = None;
    let mut duration: Option<String> = None;
    let mut waveform: Option<String> = None;
    let mut spoiler: Option<String> = None;
    let mut encrypted: Option<String> = None;
    let mut secret = false;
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
                secret = authorize(state, user_id, wanted).await?;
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
            Some("duration_ms") => duration = Some(short_text(field, "duration_ms").await?),
            Some("waveform") => waveform = Some(short_text(field, "waveform").await?),
            Some("spoiler") => spoiler = Some(short_text(field, "spoiler").await?),
            Some("encrypted") => encrypted = Some(short_text(field, "encrypted").await?),
            _ => {}
        }
    }
    if target.is_none() {
        return Err(AppError::BadRequest(
            "channel_id or dm_id field is required".into(),
        ));
    }
    let mut staged = staged.ok_or_else(|| AppError::BadRequest("file field is required".into()))?;
    if staged.size == 0 {
        return Err(AppError::BadRequest("file must not be empty".into()));
    }
    let sealed = flag_field(encrypted.as_deref(), "encrypted")?;
    let extras = duration.is_some() || waveform.is_some() || spoiler.is_some();
    sealed_upload(&mut staged, secret, sealed, extras)?;
    if staged.encrypted {
        return Ok(staged);
    }
    staged.voice = voice_note(duration, waveform)?;
    staged.spoiler = spoiler_field(spoiler.as_deref())? || spoiler_filename(&staged.filename);
    Ok(staged)
}

fn flag_field(raw: Option<&str>, name: &str) -> AppResult<bool> {
    match raw.map(str::trim) {
        None | Some("" | "0" | "false") => Ok(false),
        Some("1" | "true") => Ok(true),
        Some(_) => Err(AppError::BadRequest(format!(
            "{name} must be true or false"
        ))),
    }
}

fn spoiler_field(raw: Option<&str>) -> AppResult<bool> {
    flag_field(raw, "spoiler")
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
    outcome.map_err(super::profile_media::media_refusal)
}

pub(super) async fn store(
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
    let detected = if staged.encrypted {
        Detected::Other(media::OCTET_STREAM)
    } else {
        media::sniff(&staged.head, staged.declared.as_deref())
    };
    if staged.voice.is_some() && !detected.content_type().starts_with("audio/") {
        return Err(AppError::BadRequest(
            "a voice message must be an audio file".into(),
        ));
    }
    let voice = staged.voice.clone();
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
        duration_ms: voice.as_ref().map(|note| note.duration_ms),
        waveform: voice.map(|note| note.waveform),
        spoiler: staged.spoiler,
        sensitive: false,
        encrypted: staged.encrypted,
        animated: false,
        description: staged.description,
    };
    match detected {
        Detected::Image(kind) => {
            let processed =
                process_image(state, kind, temp_path.to_path_buf(), stored_name).await?;
            record.size_bytes = i64::try_from(processed.size_bytes).unwrap_or(i64::MAX);
            record.width = Some(processed.width);
            record.height = Some(processed.height);
            record.thumb_path = Some(processed.thumb_name);
            record.animated = processed.animated;
            let _ = local_fs::remove(temp_path).await;
        }
        Detected::Other(_) => {
            let target = state.config.attachment_dir.join(&stored_name);
            tokio::fs::rename(temp_path, &target)
                .await
                .map_err(io_failure)?;
        }
    }
    let kept =
        attachments::insert_pending_within(&state.db.pool, &record, MAX_PENDING_UPLOADS).await?;
    if !kept {
        return Err(AppError::BadRequest(format!(
            "at most {MAX_PENDING_UPLOADS} uploads can wait for their message"
        )));
    }
    Ok(present(state, UrlScope::Private, &record))
}

pub(super) async fn reserve_quota(
    state: &AppState,
    user_id: UserId,
    ticket: &mut UploadTicket,
    size: u64,
) -> AppResult<()> {
    let (mine, total) = state.uploads.hold(ticket, size);
    let rooms = quota_rooms(state, user_id).await?;
    let personal_full = rooms.personal_room().is_some_and(|room| mine > room);
    let shared_full = rooms.shared_room().is_some_and(|room| total > room);
    if !personal_full && !shared_full {
        return Ok(());
    }
    state.uploads.release(ticket);
    Err(AppError::StorageFull(if personal_full {
        USER_STORAGE_FULL
    } else {
        INSTANCE_STORAGE_FULL
    }))
}

pub(super) async fn discard(state: &AppState, id: AttachmentId) {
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
    let mut ticket = state
        .uploads
        .enter(user.id, UPLOADS_IN_FLIGHT, UPLOAD_SLOT_WAIT)
        .await
        .ok_or(AppError::TooManyRequests)?;
    local_fs::ensure(&state.config.attachment_dir)
        .await
        .map_err(io_failure)?;
    let id = state.next_id().await;
    let temp_path = state
        .config
        .attachment_dir
        .join(format!("{id}{UPLOAD_SUFFIX}"));
    let stored = match receive(&state, user.id, &mut multipart, &temp_path).await {
        Ok(staged) => match reserve_quota(&state, user.id, &mut ticket, staged.size).await {
            Ok(()) => store(&state, user.id, id, staged, &temp_path).await,
            Err(error) => Err(error),
        },
        Err(error) => Err(error),
    };
    drop(ticket);
    match &stored {
        Ok(attachment) => state
            .disk
            .add(u64::try_from(attachment.size_bytes).unwrap_or_default()),
        Err(_) => discard(&state, id).await,
    }
    stored.map(Json)
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(attachment_id): Path<u64>,
    Json(body): Json<UpdateUploadRequest>,
) -> AppResult<Json<Attachment>> {
    state.throttle(
        &format!("upload-edit:{}", user.id),
        UPLOAD_LIMIT,
        UPLOAD_WINDOW,
    )?;
    let stored = attachments::set_pending_veil(
        &state.db.pool,
        AttachmentId::from_u64(attachment_id),
        user.id,
        body.spoiler,
        body.sensitive,
    )
    .await?
    .ok_or(AppError::NotFound)?;
    Ok(Json(present(&state, UrlScope::Private, &stored)))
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
    let scope = UrlScope::Guild(access.channel.guild_id);
    Ok(Json(
        stored
            .iter()
            .map(|entry| present(&state, scope, entry))
            .collect(),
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
        AttachmentScope::Removed(_) => false,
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
    if matches!(scope, None | Some(AttachmentScope::Removed(_))) {
        return Err(AppError::NotFound);
    }
    let stored = attachments::get(pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let opaque = stored.encrypted;
    let (name, content_type) = match variant {
        Variant::Original if opaque => {
            (stored.stored_name.clone(), media::OCTET_STREAM.to_string())
        }
        Variant::Original => {
            let content_type = stored
                .content_type
                .clone()
                .unwrap_or_else(|| media::OCTET_STREAM.to_string());
            (stored.stored_name.clone(), content_type)
        }
        Variant::Thumbnail if opaque => return Err(AppError::NotFound),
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
    let inline = !opaque && (variant == Variant::Thumbnail || media::is_inline(&content_type));
    let shown_name = if opaque {
        ENCRYPTED_FILENAME
    } else {
        stored.filename.as_str()
    };
    let mut response = served.map(axum::body::Body::new);
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, header(&content_type));
    headers.insert(
        CONTENT_DISPOSITION,
        header(&content_disposition(shown_name, inline)),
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
    let scope = url_scope(attachments::scope(&state.db.pool, id).await?.as_ref());
    let presented = Presented {
        variant,
        exp: query.exp,
        signature: &query.sig,
    };
    let valid = signed_url::verify(
        &state.config.attachment_url_secret,
        id,
        &presented,
        &state.access.stamp(scope),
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

    #[tokio::test]
    async fn parallel_uploads_wait_for_a_slot_and_reserve_their_bytes() {
        let ledger = std::sync::Arc::new(UploadLedger::default());
        let alice = UserId::from_u64(1);
        let bob = UserId::from_u64(2);
        let brief = std::time::Duration::from_millis(50);
        let mut first = ledger.enter(alice, 2, brief).await.expect("first slot");
        let second = ledger.enter(alice, 2, brief).await.expect("second slot");
        assert!(
            ledger.enter(alice, 2, brief).await.is_none(),
            "a third upload waits, then gives up"
        );
        let queued = {
            let ledger = std::sync::Arc::clone(&ledger);
            tokio::spawn(async move {
                ledger
                    .enter(alice, 2, std::time::Duration::from_secs(5))
                    .await
                    .is_some()
            })
        };
        tokio::time::sleep(brief).await;
        drop(second);
        assert!(
            queued.await.expect("queued upload"),
            "a freed slot goes to the waiting upload"
        );
        assert_eq!(ledger.hold(&mut first, 600), (600, 600));
        let mut other = ledger.enter(bob, 2, brief).await.expect("bob");
        assert_eq!(
            ledger.hold(&mut other, 50),
            (50, 650),
            "the instance sum counts every reservation"
        );
        ledger.release(&mut other);
        assert_eq!(ledger.hold(&mut first, 100), (700, 700));
        drop((first, other));
        let state = ledger_lock(&ledger);
        assert_eq!(state.total, 0);
        assert!(state.reserved.is_empty());
        assert!(state.slots.is_empty(), "idle accounts leave nothing behind");
    }

    #[test]
    fn the_allowance_is_the_smallest_of_the_file_limit_and_both_quotas() {
        assert_eq!(allowance(10_000, [None, None]), 10_000);
        assert_eq!(allowance(10_000, [Some((4_000, 1_000)), None]), 3_000);
        assert_eq!(allowance(10_000, [None, Some((50_000, 45_000))]), 5_000);
        assert_eq!(
            allowance(10_000, [Some((100_000, 0)), Some((50_000, 49_500))]),
            500
        );
        assert_eq!(allowance(10_000, [None, Some((50_000, 60_000))]), -10_000);
        assert_eq!(allowance(10_000, [Some((0, 0)), None]), 0);
    }

    #[test]
    fn the_spoiler_field_accepts_only_booleans() {
        assert_eq!(spoiler_field(None).ok(), Some(false));
        assert_eq!(spoiler_field(Some("")).ok(), Some(false));
        assert_eq!(spoiler_field(Some(" false ")).ok(), Some(false));
        assert_eq!(spoiler_field(Some("0")).ok(), Some(false));
        assert_eq!(spoiler_field(Some("true")).ok(), Some(true));
        assert_eq!(spoiler_field(Some("1")).ok(), Some(true));
        assert!(spoiler_field(Some("oui")).is_err());
    }

    #[test]
    fn voice_notes_need_a_bounded_duration_and_a_small_base64_waveform() {
        assert_eq!(waveform_bytes("AAECAw=="), Some(4));
        assert_eq!(waveform_bytes("AAEC"), Some(3));
        assert_eq!(waveform_bytes("AAE"), None);
        assert_eq!(waveform_bytes("AA=C"), None);
        assert_eq!(waveform_bytes("A==="), None);
        assert_eq!(waveform_bytes(""), None);
        assert_eq!(
            voice_note(Some(" 3250 ".into()), Some("AAECAw==".into())).expect("note"),
            Some(VoiceNote {
                duration_ms: 3_250,
                waveform: "AAECAw==".into(),
            })
        );
        assert_eq!(voice_note(None, None).expect("plain file"), None);
        let long = "A".repeat(4 * 86);
        for (duration, waveform) in [
            (Some("0"), Some("AAEC")),
            (Some("1200001"), Some("AAEC")),
            (Some("12"), None),
            (None, Some("AAEC")),
            (Some("12"), Some("pas du base64")),
            (Some("12"), Some(long.as_str())),
        ] {
            assert!(
                voice_note(duration.map(str::to_string), waveform.map(str::to_string)).is_err(),
                "{duration:?} {waveform:?}"
            );
        }
    }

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
