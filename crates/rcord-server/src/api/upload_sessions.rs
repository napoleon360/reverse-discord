use super::messages::now_secs;
use super::uploads::{
    authorize, io_failure, normalized_content_type, present, quota_rooms, sanitized_filename,
    sealed_upload, store, Staged, Target, ENCRYPTED_FILENAME,
};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::storage::media;
use crate::storage::signed_url::UrlScope;
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::header::CONTENT_LENGTH;
use axum::http::HeaderMap;
use axum::{Json, RequestExt};
use futures_util::StreamExt;
use rcord_db::repos::attachments;
use rcord_db::repos::upload_sessions::{
    self, Admission, Completion, Lease, ReceivedChunk, Refusal, SessionRecord,
};
use rcord_proto::hardening::{INSTANCE_STORAGE_FULL, USER_STORAGE_FULL};
use rcord_proto::ids::{AttachmentId, Snowflake, UserId};
use rcord_proto::rest::{spoiler_filename, Attachment};
use rcord_proto::uploads::{
    chunk_count, chunk_len, chunk_offset, normalized_sha256, valid_chunk_size, CreateUploadSession,
    UploadChunkReceipt, UploadLimits, UploadSession, UploadSessionState, DIRECT_UPLOAD_MAX_BYTES,
    MIB, UPLOAD_CHUNKS_IN_FLIGHT, UPLOAD_CHUNK_CONFLICT, UPLOAD_CHUNK_CONFLICT_CODE,
    UPLOAD_CHUNK_MAX_BYTES, UPLOAD_CHUNK_MIN_BYTES, UPLOAD_DIGEST_MISMATCH,
    UPLOAD_DIGEST_MISMATCH_CODE, UPLOAD_DISK_FULL, UPLOAD_INCOMPLETE, UPLOAD_INCOMPLETE_CODE,
    UPLOAD_SESSIONS_PER_USER, UPLOAD_SESSION_IDLE_SECS, UPLOAD_SESSION_LIFETIME_SECS,
    UPLOAD_SESSION_LIMIT, UPLOAD_SESSION_LIMIT_CODE,
};
use rcord_proto::ProtoError;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{Read, SeekFrom};
use std::path::{Path as FilePath, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

pub const SESSIONS_DIR: &str = "sessions";
pub const PART_SUFFIX: &str = "_part";
pub const CHUNK_REQUEST_BYTES: usize = UPLOAD_CHUNK_MAX_BYTES as usize + 64 * 1024;
pub const DISK_MARGIN_BYTES: i64 = 64 * MIB;
pub const ORPHAN_GRACE_SECS: i64 = 120;
pub const MAX_UPLOAD_ENV: &str = "RCORD_MAX_UPLOAD_MB";
const SESSION_LIMIT: u32 = 30;
const SESSION_WINDOW: Duration = Duration::from_secs(600);
const CHUNK_LIMIT: u32 = 3_000;
const CHUNK_WINDOW: Duration = Duration::from_secs(120);
const COMPLETE_LIMIT: u32 = 60;
const COMPLETE_WINDOW: Duration = Duration::from_secs(600);
const READ_BUFFER: usize = 1024 * 1024;

pub fn ceiling_from_env() -> anyhow::Result<i64> {
    let raw = std::env::var(MAX_UPLOAD_ENV).unwrap_or_default();
    let megabytes = rcord_proto::uploads::parse_ceiling_mb(&raw).map_err(anyhow::Error::msg)?;
    Ok(rcord_proto::uploads::ceiling_bytes(megabytes))
}

#[derive(Default)]
pub struct ChunkGate {
    writing: Mutex<HashMap<u64, HashSet<u32>>>,
    finishing: Mutex<HashSet<u64>>,
}

pub struct ChunkPass {
    gate: Arc<ChunkGate>,
    session: u64,
    index: u32,
}

pub struct FinishPass {
    gate: Arc<ChunkGate>,
    session: u64,
}

fn gate_lock(gate: &ChunkGate) -> MutexGuard<'_, HashMap<u64, HashSet<u32>>> {
    gate.writing.lock().unwrap_or_else(PoisonError::into_inner)
}

fn finishing_lock(gate: &ChunkGate) -> MutexGuard<'_, HashSet<u64>> {
    gate.finishing
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

impl Drop for FinishPass {
    fn drop(&mut self) {
        finishing_lock(&self.gate).remove(&self.session);
    }
}

impl ChunkGate {
    pub fn finish(self: &Arc<Self>, session: u64) -> Option<FinishPass> {
        finishing_lock(self).insert(session).then(|| FinishPass {
            gate: Arc::clone(self),
            session,
        })
    }

    pub fn is_finishing(&self, session: u64) -> bool {
        finishing_lock(self).contains(&session)
    }

    pub fn enter(self: &Arc<Self>, session: u64, index: u32) -> Option<ChunkPass> {
        let mut writing = gate_lock(self);
        let busy = writing.entry(session).or_default();
        if busy.contains(&index) || busy.len() >= UPLOAD_CHUNKS_IN_FLIGHT {
            if busy.is_empty() {
                writing.remove(&session);
            }
            return None;
        }
        busy.insert(index);
        Some(ChunkPass {
            gate: Arc::clone(self),
            session,
            index,
        })
    }

    pub fn in_flight(&self, session: u64) -> usize {
        gate_lock(self).get(&session).map_or(0, HashSet::len)
    }
}

impl Drop for ChunkPass {
    fn drop(&mut self) {
        let mut writing = gate_lock(&self.gate);
        if let Some(busy) = writing.get_mut(&self.session) {
            busy.remove(&self.index);
            if busy.is_empty() {
                writing.remove(&self.session);
            }
        }
    }
}

pub fn sessions_dir(state: &AppState) -> PathBuf {
    state.config.attachment_dir.join(SESSIONS_DIR)
}

pub fn part_path(state: &AppState, session_id: Snowflake) -> PathBuf {
    sessions_dir(state).join(format!("{session_id}{PART_SUFFIX}"))
}

fn part_id(name: &str) -> Option<u64> {
    name.strip_suffix(PART_SUFFIX)
        .filter(|digits| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|digits| digits.parse().ok())
}

pub fn disk_admits(free: u64, unwritten: i64, incoming: i64) -> bool {
    let needed = unwritten
        .max(0)
        .saturating_add(incoming)
        .saturating_add(DISK_MARGIN_BYTES);
    i64::try_from(free).unwrap_or(i64::MAX) >= needed
}

fn refused(code: i32, message: &str) -> AppError {
    AppError::Proto(ProtoError::new(code, message))
}

fn target_of(record: &SessionRecord) -> Option<Target> {
    match (record.channel_id, record.dm_id) {
        (Some(channel_id), None) => Some(Target::Channel(channel_id)),
        (None, Some(dm_id)) => Some(Target::Dm(dm_id)),
        _ => None,
    }
}

async fn owned(
    state: &AppState,
    session_id: Snowflake,
    user_id: UserId,
) -> AppResult<SessionRecord> {
    upload_sessions::get(&state.db.pool, session_id)
        .await?
        .filter(|record| record.user_id == user_id && record.expires_at > now_secs())
        .ok_or(AppError::NotFound)
}

async fn pending_attachment(
    state: &AppState,
    user_id: UserId,
    attachment_id: Option<AttachmentId>,
) -> AppResult<Option<Attachment>> {
    let Some(attachment_id) = attachment_id else {
        return Ok(None);
    };
    let stored = attachments::get(&state.db.pool, attachment_id).await?;
    Ok(stored
        .filter(|stored| {
            stored.uploader_id == Some(user_id)
                && stored.message_id.is_none()
                && stored.dm_message_id.is_none()
        })
        .map(|stored| present(state, UrlScope::Private, &stored)))
}

async fn presented(state: &AppState, record: &SessionRecord) -> AppResult<UploadSession> {
    let received = upload_sessions::chunks(&state.db.pool, record.id).await?;
    let attachment = if record.state == UploadSessionState::Done {
        pending_attachment(state, record.user_id, record.attachment_id).await?
    } else {
        None
    };
    let received_bytes = if record.state == UploadSessionState::Done {
        record.total_size
    } else {
        received.iter().map(|(_, size)| size).sum()
    };
    Ok(UploadSession {
        id: record.id,
        filename: record.filename.clone(),
        content_type: record.content_type.clone(),
        total_size: record.total_size,
        chunk_size: record.chunk_size,
        chunk_count: record.chunk_count,
        sha256: record.sha256.clone(),
        channel_id: record.channel_id,
        dm_id: record.dm_id,
        encrypted: record.encrypted,
        spoiler: record.spoiler,
        received: received.into_iter().map(|(index, _)| index).collect(),
        received_bytes,
        state: record.state,
        created_at: record.created_at,
        expires_at: record.expires_at,
        attachment,
    })
}

async fn ensure_disk_room(state: &AppState, incoming: i64) -> AppResult<()> {
    let directory = sessions_dir(state);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(io_failure)?;
    let Some((free, _)) = crate::health::disk_space(&directory).await else {
        return Ok(());
    };
    let unwritten = upload_sessions::unwritten_bytes(&state.db.pool).await?;
    if disk_admits(free, unwritten, incoming) {
        Ok(())
    } else {
        Err(AppError::StorageFull(UPLOAD_DISK_FULL))
    }
}

async fn preallocate(path: &FilePath, size: u64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let file = tokio::fs::File::create(path).await?;
    file.set_len(size).await?;
    file.sync_all().await
}

async fn remove_part(path: &FilePath) {
    match tokio::fs::remove_file(path).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => tracing::warn!(%error, "an upload session file could not be removed"),
    }
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateUploadSession>,
) -> AppResult<Json<UploadSession>> {
    state.throttle(
        &format!("upload-session:{}", user.id),
        SESSION_LIMIT,
        SESSION_WINDOW,
    )?;
    let sha256 = normalized_sha256(&body.sha256)
        .ok_or_else(|| AppError::BadRequest("sha256 must be 64 hexadecimal characters".into()))?;
    if !valid_chunk_size(body.chunk_size) {
        return Err(AppError::BadRequest(format!(
            "chunk_size must be between {UPLOAD_CHUNK_MIN_BYTES} and {UPLOAD_CHUNK_MAX_BYTES}"
        )));
    }
    let count = chunk_count(body.total_size, body.chunk_size)
        .ok_or_else(|| AppError::BadRequest("total_size must be positive".into()))?;
    let target = match (body.channel_id, body.dm_id) {
        (Some(channel_id), None) => Target::Channel(channel_id),
        (None, Some(dm_id)) => Target::Dm(dm_id),
        _ => {
            return Err(AppError::BadRequest(
                "exactly one of channel_id and dm_id is required".into(),
            ))
        }
    };
    let secret = authorize(&state, user.id, target).await?;
    let mut probe = Staged::assembled(
        sanitized_filename(Some(&body.filename)),
        body.content_type
            .as_deref()
            .and_then(normalized_content_type),
        Vec::new(),
        u64::try_from(body.total_size).unwrap_or(0),
        body.spoiler,
    );
    sealed_upload(&mut probe, secret, body.encrypted, body.spoiler)?;
    let rooms = quota_rooms(&state, user.id).await?;
    if body.total_size > rooms.per_file {
        return Err(AppError::PayloadTooLarge);
    }
    ensure_disk_room(&state, body.total_size).await?;
    let mut ticket = state.uploads.reserve(user.id);
    let incoming = body.total_size as u64;
    let (mine, total) = state.uploads.hold(&mut ticket, incoming);
    let (personal_room, shared_room) = rooms.committed_rooms();
    let (personal_seen, shared_seen) = rooms.committed_seen();
    let admission = Admission {
        personal_room,
        shared_room,
        personal_seen,
        shared_seen,
        held_mine: i64::try_from(mine.saturating_sub(incoming)).unwrap_or(i64::MAX),
        held_total: i64::try_from(total.saturating_sub(incoming)).unwrap_or(i64::MAX),
        max_open: UPLOAD_SESSIONS_PER_USER,
    };
    let now = now_secs();
    let id = state.next_id().await;
    let (filename, content_type) = if body.encrypted {
        (ENCRYPTED_FILENAME.to_string(), None)
    } else {
        (probe.filename.clone(), probe.declared().map(str::to_owned))
    };
    let record = SessionRecord {
        id,
        user_id: user.id,
        channel_id: body.channel_id,
        dm_id: body.dm_id,
        filename,
        content_type,
        total_size: body.total_size,
        chunk_size: body.chunk_size,
        chunk_count: count,
        sha256,
        encrypted: body.encrypted,
        spoiler: !body.encrypted && body.spoiler,
        state: UploadSessionState::Open,
        attachment_id: None,
        created_at: now,
        expires_at: now + UPLOAD_SESSION_IDLE_SECS,
    };
    let admitted = upload_sessions::open(&state.db.pool, &record, admission).await?;
    drop(ticket);
    match admitted {
        Ok(()) => {}
        Err(Refusal::TooMany) => {
            return Err(refused(UPLOAD_SESSION_LIMIT_CODE, UPLOAD_SESSION_LIMIT))
        }
        Err(Refusal::PersonalFull) => return Err(AppError::StorageFull(USER_STORAGE_FULL)),
        Err(Refusal::SharedFull) => return Err(AppError::StorageFull(INSTANCE_STORAGE_FULL)),
    }
    if let Err(error) = preallocate(&part_path(&state, id), incoming).await {
        upload_sessions::remove(&state.db.pool, id).await?;
        remove_part(&part_path(&state, id)).await;
        return Err(io_failure(error));
    }
    Ok(Json(presented(&state, &record).await?))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
) -> AppResult<Json<UploadSession>> {
    let record = owned(&state, Snowflake::from_u64(session_id), user.id).await?;
    Ok(Json(presented(&state, &record).await?))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<UploadSession>>> {
    let records = upload_sessions::list_for(&state.db.pool, user.id, now_secs()).await?;
    let mut listed = Vec::with_capacity(records.len());
    for record in &records {
        listed.push(presented(&state, record).await?);
    }
    Ok(Json(listed))
}

pub async fn limits(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<UploadLimits>> {
    let rooms = quota_rooms(&state, user.id).await?;
    let open = upload_sessions::open_count(&state.db.pool, user.id).await?;
    Ok(Json(UploadLimits {
        max_file_bytes: rooms.per_file,
        ceiling_bytes: state.max_upload_bytes,
        direct_max_bytes: DIRECT_UPLOAD_MAX_BYTES.min(rooms.per_file),
        chunk_min_bytes: UPLOAD_CHUNK_MIN_BYTES,
        chunk_max_bytes: UPLOAD_CHUNK_MAX_BYTES,
        allowance_bytes: rooms.allowance().max(0),
        storage_quota_bytes: rooms.personal_quota(),
        storage_remaining_bytes: rooms.personal_remaining(),
        open_sessions: open,
        sessions_max: UPLOAD_SESSIONS_PER_USER,
    }))
}

fn declared_length(headers: &HeaderMap) -> AppResult<Option<i64>> {
    match headers.get(CONTENT_LENGTH) {
        None => Ok(None),
        Some(value) => value
            .to_str()
            .ok()
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .map(Some)
            .ok_or_else(|| AppError::BadRequest("invalid Content-Length".into())),
    }
}

async fn drain(
    body: Body,
    expected: i64,
    mut sink: Option<tokio::fs::File>,
) -> AppResult<[u8; 32]> {
    let mut stream = body.into_data_stream();
    let mut hasher = Sha256::new();
    let mut seen: i64 = 0;
    while let Some(frame) = stream.next().await {
        let bytes =
            frame.map_err(|_| AppError::BadRequest("the chunk body was interrupted".into()))?;
        seen = seen.saturating_add(i64::try_from(bytes.len()).unwrap_or(i64::MAX));
        if seen > expected {
            return Err(AppError::PayloadTooLarge);
        }
        hasher.update(&bytes);
        if let Some(file) = sink.as_mut() {
            file.write_all(&bytes).await.map_err(io_failure)?;
        }
    }
    if seen != expected {
        return Err(AppError::BadRequest(format!(
            "this chunk must hold exactly {expected} bytes"
        )));
    }
    if let Some(mut file) = sink {
        file.flush().await.map_err(io_failure)?;
        file.sync_data().await.map_err(io_failure)?;
    }
    Ok(hasher.finalize().into())
}

async fn positioned(path: &FilePath, offset: u64) -> AppResult<tokio::fs::File> {
    let mut file = match tokio::fs::OpenOptions::new().write(true).open(path).await {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::NotFound)
        }
        Err(error) => return Err(io_failure(error)),
    };
    file.seek(SeekFrom::Start(offset))
        .await
        .map_err(io_failure)?;
    Ok(file)
}

pub async fn put_chunk(
    State(state): State<AppState>,
    user: AuthUser,
    Path((session_id, index)): Path<(u64, u32)>,
    request: Request,
) -> AppResult<Json<UploadChunkReceipt>> {
    state.throttle(
        &format!("upload-chunk:{}", user.id),
        CHUNK_LIMIT,
        CHUNK_WINDOW,
    )?;
    let session_id = Snowflake::from_u64(session_id);
    let record = owned(&state, session_id, user.id).await?;
    if record.state != UploadSessionState::Open {
        return Err(AppError::BadRequest(
            "this upload no longer accepts chunks".into(),
        ));
    }
    let expected = chunk_len(record.total_size, record.chunk_size, index)
        .ok_or_else(|| AppError::BadRequest("chunk index out of range".into()))?;
    if let Some(length) = declared_length(request.headers())? {
        if length > expected {
            return Err(AppError::PayloadTooLarge);
        }
        if length != expected {
            return Err(AppError::BadRequest(format!(
                "this chunk must hold exactly {expected} bytes"
            )));
        }
    }
    let _pass = state
        .chunk_writes
        .enter(session_id.as_u64(), index)
        .ok_or(AppError::TooManyRequests)?;
    let body = request.into_limited_body();
    let known = upload_sessions::chunk_digest(&state.db.pool, session_id, index).await?;
    let digest = match known {
        Some(stored) => {
            let digest = drain(body, expected, None).await?;
            if stored.as_slice() != digest.as_slice() {
                return Err(refused(UPLOAD_CHUNK_CONFLICT_CODE, UPLOAD_CHUNK_CONFLICT));
            }
            digest
        }
        None => {
            let offset = chunk_offset(record.chunk_size, index)
                .ok_or_else(|| AppError::BadRequest("chunk index out of range".into()))?;
            let file = positioned(&part_path(&state, session_id), offset).await?;
            drain(body, expected, Some(file)).await?
        }
    };
    let progress = upload_sessions::record_chunk(
        &state.db.pool,
        session_id,
        ReceivedChunk {
            index,
            size: expected,
            digest: &digest,
        },
        Lease {
            now: now_secs(),
            idle_secs: UPLOAD_SESSION_IDLE_SECS,
            lifetime_secs: UPLOAD_SESSION_LIFETIME_SECS,
        },
    )
    .await?
    .ok_or(AppError::NotFound)?;
    Ok(Json(UploadChunkReceipt {
        index,
        received_count: progress.count,
        received_bytes: progress.bytes,
        expires_at: progress.expires_at,
    }))
}

fn digest_of(path: &FilePath, expected: u64) -> std::io::Result<Option<(String, Vec<u8>)>> {
    let mut file = std::fs::File::open(path)?;
    if file.metadata()?.len() != expected {
        return Ok(None);
    }
    let mut hasher = Sha256::new();
    let mut head = Vec::with_capacity(media::SNIFF_BYTES);
    let mut buffer = vec![0u8; READ_BUFFER];
    let mut seen = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let wanted = media::SNIFF_BYTES.saturating_sub(head.len()).min(read);
        head.extend_from_slice(&buffer[..wanted]);
        hasher.update(&buffer[..read]);
        seen += read as u64;
    }
    Ok((seen == expected).then(|| (hex::encode(hasher.finalize()), head)))
}

enum Promotion {
    Stored(Attachment),
    Retry(AppError),
    Drop(AppError),
}

async fn promote(state: &AppState, record: &SessionRecord) -> Promotion {
    let Some(target) = target_of(record) else {
        return Promotion::Drop(AppError::NotFound);
    };
    let secret = match authorize(state, record.user_id, target).await {
        Ok(secret) => secret,
        Err(error) => return Promotion::Drop(error),
    };
    let path = part_path(state, record.id);
    let expected = u64::try_from(record.total_size).unwrap_or(0);
    let checked = {
        let path = path.clone();
        tokio::task::spawn_blocking(move || digest_of(&path, expected)).await
    };
    let (digest, head) = match checked {
        Ok(Ok(Some(found))) => found,
        Ok(Ok(None)) => {
            return Promotion::Drop(refused(UPLOAD_DIGEST_MISMATCH_CODE, UPLOAD_DIGEST_MISMATCH))
        }
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Promotion::Drop(AppError::NotFound)
        }
        Ok(Err(error)) => return Promotion::Retry(io_failure(error)),
        Err(error) => return Promotion::Retry(AppError::Anyhow(error.into())),
    };
    if digest != record.sha256 {
        return Promotion::Drop(refused(UPLOAD_DIGEST_MISMATCH_CODE, UPLOAD_DIGEST_MISMATCH));
    }
    let mut staged = Staged::assembled(
        record.filename.clone(),
        record.content_type.clone(),
        head,
        expected,
        false,
    );
    if let Err(error) = sealed_upload(&mut staged, secret, record.encrypted, false) {
        return Promotion::Drop(error);
    }
    if !record.encrypted {
        staged.spoiler = record.spoiler || spoiler_filename(&staged.filename);
    }
    let attachment_id = state.next_id().await;
    match store(state, record.user_id, attachment_id, staged, &path).await {
        Ok(attachment) => Promotion::Stored(attachment),
        Err(error) => {
            super::uploads::discard(state, attachment_id).await;
            if tokio::fs::try_exists(&path).await.unwrap_or(false) {
                Promotion::Retry(error)
            } else {
                Promotion::Drop(error)
            }
        }
    }
}

pub async fn complete(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
) -> AppResult<Json<Attachment>> {
    state.throttle(
        &format!("upload-complete:{}", user.id),
        COMPLETE_LIMIT,
        COMPLETE_WINDOW,
    )?;
    let session_id = Snowflake::from_u64(session_id);
    owned(&state, session_id, user.id).await?;
    let Some(pass) = state.chunk_writes.finish(session_id.as_u64()) else {
        return Err(AppError::BadRequest(
            "this upload is already being completed".into(),
        ));
    };
    let now = now_secs();
    let record =
        match upload_sessions::begin_completion(&state.db.pool, session_id, user.id, now).await? {
            Completion::Gone | Completion::Done(None) => return Err(AppError::NotFound),
            Completion::Busy => {
                return Err(AppError::BadRequest(
                    "this upload is already being completed".into(),
                ))
            }
            Completion::Missing(missing) => {
                return Err(refused(
                    UPLOAD_INCOMPLETE_CODE,
                    &format!("{UPLOAD_INCOMPLETE} ({missing})"),
                ))
            }
            Completion::Done(Some(attachment_id)) => {
                return pending_attachment(&state, user.id, Some(attachment_id))
                    .await?
                    .map(Json)
                    .ok_or(AppError::NotFound)
            }
            Completion::Started(record) => record,
        };
    let detached = state.clone();
    let settled = tokio::spawn(async move {
        let _pass = pass;
        settle(&detached, &record).await
    })
    .await
    .map_err(|error| AppError::Anyhow(error.into()))??;
    Ok(Json(settled))
}

async fn settle(state: &AppState, record: &SessionRecord) -> AppResult<Attachment> {
    let session_id = record.id;
    match promote(state, record).await {
        Promotion::Stored(attachment) => {
            upload_sessions::finish(&state.db.pool, session_id, attachment.id, now_secs()).await?;
            state
                .disk
                .add(u64::try_from(attachment.size_bytes).unwrap_or_default());
            Ok(attachment)
        }
        Promotion::Retry(error) => {
            upload_sessions::reopen(&state.db.pool, session_id).await?;
            Err(error)
        }
        Promotion::Drop(error) => {
            upload_sessions::remove(&state.db.pool, session_id).await?;
            remove_part(&part_path(state, session_id)).await;
            Err(error)
        }
    }
}

pub async fn cancel(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
) -> AppResult<&'static str> {
    let session_id = Snowflake::from_u64(session_id);
    match upload_sessions::cancel(&state.db.pool, session_id, user.id).await? {
        Some(UploadSessionState::Done) => Ok("ok"),
        Some(_) => {
            remove_part(&part_path(&state, session_id)).await;
            Ok("ok")
        }
        None => {
            let busy = upload_sessions::get(&state.db.pool, session_id)
                .await?
                .is_some_and(|record| {
                    record.user_id == user.id && record.state == UploadSessionState::Completing
                });
            if busy {
                Err(AppError::BadRequest(
                    "this upload is being completed and can no longer be cancelled".into(),
                ))
            } else {
                Err(AppError::NotFound)
            }
        }
    }
}

fn stale_parts(directory: &FilePath, known: &HashSet<u64>, grace: Duration) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(part_id) else {
                return false;
            };
            if known.contains(&id) {
                return false;
            }
            entry
                .metadata()
                .ok()
                .filter(std::fs::Metadata::is_file)
                .and_then(|metadata| metadata.modified().ok())
                .and_then(|modified| modified.elapsed().ok())
                .is_some_and(|age| age >= grace)
        })
        .map(|entry| entry.path())
        .collect()
}

pub async fn sweep(state: &AppState, now: i64) -> anyhow::Result<u64> {
    let pool = &state.db.pool;
    let mut removed = 0u64;
    for session_id in upload_sessions::take_expired(pool, now).await? {
        remove_part(&part_path(state, session_id)).await;
        removed += 1;
    }
    for session_id in upload_sessions::open_before(pool, now - ORPHAN_GRACE_SECS).await? {
        let path = part_path(state, session_id);
        if !tokio::fs::try_exists(&path).await.unwrap_or(true)
            && upload_sessions::remove(pool, session_id).await?
        {
            removed += 1;
        }
    }
    for session_id in upload_sessions::completing(pool).await? {
        if !state.chunk_writes.is_finishing(session_id.as_u64())
            && upload_sessions::reopen(pool, session_id).await?
        {
            removed += 1;
        }
    }
    let known = upload_sessions::known_ids(pool).await?;
    let directory = sessions_dir(state);
    let grace = Duration::from_secs(ORPHAN_GRACE_SECS as u64);
    let strays = tokio::task::spawn_blocking(move || stale_parts(&directory, &known, grace))
        .await
        .unwrap_or_default();
    for path in strays {
        remove_part(&path).await;
        removed += 1;
    }
    Ok(removed)
}

pub async fn recover(state: &AppState) -> anyhow::Result<u64> {
    Ok(upload_sessions::recover(&state.db.pool).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_files_are_named_after_their_session() {
        assert_eq!(part_id("123_part"), Some(123));
        assert_eq!(part_id("_part"), None);
        assert_eq!(part_id("12a_part"), None);
        assert_eq!(part_id("123_upload"), None);
        assert_eq!(part_id("123"), None);
    }

    #[test]
    fn the_disk_keeps_a_margin_beyond_every_unwritten_byte() {
        let margin = DISK_MARGIN_BYTES as u64;
        assert!(disk_admits(margin + 300, 200, 100));
        assert!(!disk_admits(margin + 299, 200, 100));
        assert!(disk_admits(margin + 100, -5, 100));
        assert!(!disk_admits(0, 0, 1));
    }

    #[test]
    fn a_chunk_is_written_once_at_a_time_and_three_at_most_per_session() {
        let gate = Arc::new(ChunkGate::default());
        let first = gate.enter(7, 0).expect("first");
        assert!(gate.enter(7, 0).is_none(), "the same chunk twice");
        let second = gate.enter(7, 1).expect("second");
        let third = gate.enter(7, 2).expect("third");
        assert!(gate.enter(7, 3).is_none(), "a fourth chunk in flight");
        assert!(
            gate.enter(8, 3).is_some(),
            "another session has its own slots"
        );
        assert_eq!(gate.in_flight(7), 3);
        drop((first, second, third));
        assert_eq!(gate.in_flight(7), 0);
        assert!(gate_lock(&gate).is_empty());
    }

    #[test]
    fn a_completion_runs_alone_and_frees_its_slot() {
        let gate = Arc::new(ChunkGate::default());
        let pass = gate.finish(9).expect("first completion");
        assert!(gate.finish(9).is_none(), "a second completion waits");
        assert!(gate.is_finishing(9));
        assert!(
            gate.finish(10).is_some(),
            "another session completes freely"
        );
        drop(pass);
        assert!(!gate.is_finishing(9));
        assert!(gate.finish(9).is_some());
    }
}
