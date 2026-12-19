use super::begin_immediate;
use rcord_proto::ids::{AttachmentId, ChannelId, Snowflake, UserId};
use rcord_proto::uploads::UploadSessionState;
use sqlx::SqlitePool;
use std::collections::HashSet;

const COLUMNS: &str = "id, user_id, channel_id, dm_id, filename, content_type, total_size, chunk_size, chunk_count, sha256, encrypted | (spoiler << 1), state, attachment_id, created_at, expires_at";
const LIVE: &str = "state IN ('open', 'completing')";
const ENCRYPTED_FLAG: i64 = 1;
const SPOILER_FLAG: i64 = 2;

type SessionRow = (
    i64,
    i64,
    Option<i64>,
    Option<i64>,
    String,
    Option<String>,
    i64,
    i64,
    i64,
    String,
    i64,
    String,
    Option<i64>,
    i64,
    i64,
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRecord {
    pub id: Snowflake,
    pub user_id: UserId,
    pub channel_id: Option<ChannelId>,
    pub dm_id: Option<ChannelId>,
    pub filename: String,
    pub content_type: Option<String>,
    pub total_size: i64,
    pub chunk_size: i64,
    pub chunk_count: u32,
    pub sha256: String,
    pub encrypted: bool,
    pub spoiler: bool,
    pub state: UploadSessionState,
    pub attachment_id: Option<AttachmentId>,
    pub created_at: i64,
    pub expires_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Admission {
    pub personal_room: Option<i64>,
    pub shared_room: Option<i64>,
    pub personal_seen: i64,
    pub shared_seen: i64,
    pub held_mine: i64,
    pub held_total: i64,
    pub max_open: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    TooMany,
    PersonalFull,
    SharedFull,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Completion {
    Started(SessionRecord),
    Missing(u32),
    Busy,
    Done(Option<AttachmentId>),
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceivedChunk<'a> {
    pub index: u32,
    pub size: i64,
    pub digest: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lease {
    pub now: i64,
    pub idle_secs: i64,
    pub lifetime_secs: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub count: u32,
    pub bytes: i64,
    pub expires_at: i64,
}

fn id(raw: Option<i64>) -> Option<Snowflake> {
    raw.map(|value| Snowflake::from_u64(value as u64))
}

fn map(row: SessionRow) -> SessionRecord {
    let (
        session_id,
        user_id,
        channel_id,
        dm_id,
        filename,
        content_type,
        total_size,
        chunk_size,
        chunk_count,
        sha256,
        flags,
        state,
        attachment_id,
        created_at,
        expires_at,
    ) = row;
    SessionRecord {
        id: Snowflake::from_u64(session_id as u64),
        user_id: UserId::from_u64(user_id as u64),
        channel_id: id(channel_id),
        dm_id: id(dm_id),
        filename,
        content_type,
        total_size,
        chunk_size,
        chunk_count: u32::try_from(chunk_count).unwrap_or(u32::MAX),
        sha256,
        encrypted: flags & ENCRYPTED_FLAG != 0,
        spoiler: flags & SPOILER_FLAG != 0,
        state: UploadSessionState::parse(&state).unwrap_or(UploadSessionState::Open),
        attachment_id: id(attachment_id),
        created_at,
        expires_at,
    }
}

pub async fn reserved(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<(i64, i64)> {
    let (mine, total) = sqlx::query_as::<_, (i64, i64)>(&format!(
        "SELECT COALESCE(SUM(CASE WHEN user_id = ? THEN total_size ELSE 0 END), 0),
                COALESCE(SUM(total_size), 0)
         FROM upload_sessions WHERE {LIVE}"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok((mine, total))
}

pub async fn reserved_total(pool: &SqlitePool) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(&format!(
        "SELECT COALESCE(SUM(total_size), 0) FROM upload_sessions WHERE {LIVE}"
    ))
    .fetch_one(pool)
    .await
}

pub async fn open_count(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(&format!(
        "SELECT COUNT(*) FROM upload_sessions WHERE user_id = ? AND {LIVE}"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_one(pool)
    .await
}

pub async fn unwritten_bytes(pool: &SqlitePool) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(&format!(
        "SELECT COALESCE(SUM(s.total_size - COALESCE(
                    (SELECT SUM(c.size) FROM upload_session_chunks c WHERE c.session_id = s.id), 0)), 0)
         FROM upload_sessions s WHERE s.{LIVE}"
    ))
    .fetch_one(pool)
    .await
}

pub async fn open(
    pool: &SqlitePool,
    session: &SessionRecord,
    admission: Admission,
) -> sqlx::Result<Result<(), Refusal>> {
    let mut tx = begin_immediate(pool).await?;
    let user = session.user_id.as_u64() as i64;
    let (open, mine, total, used, stored) =
        sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(&format!(
            "SELECT COALESCE(SUM(CASE WHEN user_id = ?1 THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN user_id = ?1 THEN total_size ELSE 0 END), 0),
                    COALESCE(SUM(total_size), 0),
                    COALESCE((SELECT storage_used_bytes FROM users WHERE id = ?1), 0),
                    CASE WHEN ?2 THEN (SELECT COALESCE(SUM(size_bytes), 0) FROM attachments)
                         ELSE 0 END
             FROM upload_sessions WHERE {LIVE}"
        ))
        .bind(user)
        .bind(admission.shared_room.is_some())
        .fetch_one(&mut *tx)
        .await?;
    let grown_mine = used.saturating_sub(admission.personal_seen).max(0);
    let grown_total = stored.saturating_sub(admission.shared_seen).max(0);
    let refusal = if open >= admission.max_open {
        Some(Refusal::TooMany)
    } else if admission.personal_room.is_some_and(|room| {
        mine.saturating_add(admission.held_mine)
            .saturating_add(grown_mine)
            .saturating_add(session.total_size)
            > room
    }) {
        Some(Refusal::PersonalFull)
    } else if admission.shared_room.is_some_and(|room| {
        total
            .saturating_add(admission.held_total)
            .saturating_add(grown_total)
            .saturating_add(session.total_size)
            > room
    }) {
        Some(Refusal::SharedFull)
    } else {
        None
    };
    if let Some(refusal) = refusal {
        tx.rollback().await?;
        return Ok(Err(refusal));
    }
    let flags =
        i64::from(session.encrypted) * ENCRYPTED_FLAG + i64::from(session.spoiler) * SPOILER_FLAG;
    sqlx::query(
        "INSERT INTO upload_sessions (id, user_id, channel_id, dm_id, filename, content_type,
             total_size, chunk_size, chunk_count, sha256, encrypted, spoiler, state,
             created_at, updated_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'open', ?, ?, ?)",
    )
    .bind(session.id.as_u64() as i64)
    .bind(user)
    .bind(session.channel_id.map(|value| value.as_u64() as i64))
    .bind(session.dm_id.map(|value| value.as_u64() as i64))
    .bind(&session.filename)
    .bind(&session.content_type)
    .bind(session.total_size)
    .bind(session.chunk_size)
    .bind(i64::from(session.chunk_count))
    .bind(&session.sha256)
    .bind(flags & ENCRYPTED_FLAG)
    .bind((flags & SPOILER_FLAG) >> 1)
    .bind(session.created_at)
    .bind(session.created_at)
    .bind(session.expires_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Ok(()))
}

pub async fn get(pool: &SqlitePool, session_id: Snowflake) -> sqlx::Result<Option<SessionRecord>> {
    let row = sqlx::query_as::<_, SessionRow>(&format!(
        "SELECT {COLUMNS} FROM upload_sessions WHERE id = ?"
    ))
    .bind(session_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map))
}

pub async fn list_for(
    pool: &SqlitePool,
    user_id: UserId,
    now: i64,
) -> sqlx::Result<Vec<SessionRecord>> {
    let rows = sqlx::query_as::<_, SessionRow>(&format!(
        "SELECT {COLUMNS} FROM upload_sessions
         WHERE user_id = ? AND expires_at > ? ORDER BY id"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(now)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map).collect())
}

pub async fn chunks(pool: &SqlitePool, session_id: Snowflake) -> sqlx::Result<Vec<(u32, i64)>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT chunk_index, size FROM upload_session_chunks
         WHERE session_id = ? ORDER BY chunk_index",
    )
    .bind(session_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(index, size)| (u32::try_from(index).unwrap_or(u32::MAX), size))
        .collect())
}

pub async fn chunk_digest(
    pool: &SqlitePool,
    session_id: Snowflake,
    index: u32,
) -> sqlx::Result<Option<Vec<u8>>> {
    sqlx::query_scalar::<_, Vec<u8>>(
        "SELECT sha256 FROM upload_session_chunks WHERE session_id = ? AND chunk_index = ?",
    )
    .bind(session_id.as_u64() as i64)
    .bind(i64::from(index))
    .fetch_optional(pool)
    .await
}

pub async fn record_chunk(
    pool: &SqlitePool,
    session_id: Snowflake,
    chunk: ReceivedChunk<'_>,
    lease: Lease,
) -> sqlx::Result<Option<Progress>> {
    let mut tx = begin_immediate(pool).await?;
    let session = session_id.as_u64() as i64;
    let touched = sqlx::query(
        "UPDATE upload_sessions
         SET updated_at = ?2,
             expires_at = MIN(created_at + ?3, MAX(expires_at, ?2 + ?4))
         WHERE id = ?1 AND state = 'open' AND expires_at > ?2",
    )
    .bind(session)
    .bind(lease.now)
    .bind(lease.lifetime_secs)
    .bind(lease.idle_secs)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if touched == 0 {
        tx.rollback().await?;
        return Ok(None);
    }
    sqlx::query(
        "INSERT INTO upload_session_chunks (session_id, chunk_index, size, sha256)
         VALUES (?, ?, ?, ?) ON CONFLICT (session_id, chunk_index) DO NOTHING",
    )
    .bind(session)
    .bind(i64::from(chunk.index))
    .bind(chunk.size)
    .bind(chunk.digest)
    .execute(&mut *tx)
    .await?;
    let (count, bytes, expires_at) = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT (SELECT COUNT(*) FROM upload_session_chunks WHERE session_id = ?1),
                (SELECT COALESCE(SUM(size), 0) FROM upload_session_chunks WHERE session_id = ?1),
                expires_at
         FROM upload_sessions WHERE id = ?1",
    )
    .bind(session)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(Progress {
        count: u32::try_from(count).unwrap_or(u32::MAX),
        bytes,
        expires_at,
    }))
}

pub async fn begin_completion(
    pool: &SqlitePool,
    session_id: Snowflake,
    user_id: UserId,
    now: i64,
) -> sqlx::Result<Completion> {
    let mut tx = begin_immediate(pool).await?;
    let session = session_id.as_u64() as i64;
    let row = sqlx::query_as::<_, SessionRow>(&format!(
        "SELECT {COLUMNS} FROM upload_sessions WHERE id = ? AND user_id = ? AND expires_at > ?"
    ))
    .bind(session)
    .bind(user_id.as_u64() as i64)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(record) = row.map(map) else {
        tx.rollback().await?;
        return Ok(Completion::Gone);
    };
    let outcome = match record.state {
        UploadSessionState::Done => Completion::Done(record.attachment_id),
        UploadSessionState::Completing => Completion::Busy,
        UploadSessionState::Open => {
            let received = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM upload_session_chunks WHERE session_id = ?",
            )
            .bind(session)
            .fetch_one(&mut *tx)
            .await?;
            let received = u32::try_from(received).unwrap_or(0);
            if received < record.chunk_count {
                Completion::Missing(record.chunk_count - received)
            } else {
                sqlx::query(
                    "UPDATE upload_sessions SET state = 'completing', updated_at = ? WHERE id = ?",
                )
                .bind(now)
                .bind(session)
                .execute(&mut *tx)
                .await?;
                Completion::Started(SessionRecord {
                    state: UploadSessionState::Completing,
                    ..record
                })
            }
        }
    };
    tx.commit().await?;
    Ok(outcome)
}

pub async fn reopen(pool: &SqlitePool, session_id: Snowflake) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE upload_sessions SET state = 'open' WHERE id = ? AND state = 'completing'",
    )
    .bind(session_id.as_u64() as i64)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(changed > 0)
}

pub async fn finish(
    pool: &SqlitePool,
    session_id: Snowflake,
    attachment_id: AttachmentId,
    now: i64,
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "UPDATE upload_sessions SET state = 'done', attachment_id = ?, updated_at = ? WHERE id = ?",
    )
    .bind(attachment_id.as_u64() as i64)
    .bind(now)
    .bind(session_id.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM upload_session_chunks WHERE session_id = ?")
        .bind(session_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub async fn remove(pool: &SqlitePool, session_id: Snowflake) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM upload_sessions WHERE id = ?")
        .bind(session_id.as_u64() as i64)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(removed > 0)
}

pub async fn cancel(
    pool: &SqlitePool,
    session_id: Snowflake,
    user_id: UserId,
) -> sqlx::Result<Option<UploadSessionState>> {
    let state = sqlx::query_scalar::<_, String>(
        "DELETE FROM upload_sessions WHERE id = ? AND user_id = ? AND state <> 'completing'
         RETURNING state",
    )
    .bind(session_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(state.and_then(|raw| UploadSessionState::parse(&raw)))
}

pub async fn take_expired(pool: &SqlitePool, now: i64) -> sqlx::Result<Vec<Snowflake>> {
    let ids = sqlx::query_scalar::<_, i64>(
        "DELETE FROM upload_sessions WHERE expires_at <= ? AND state <> 'completing' RETURNING id",
    )
    .bind(now)
    .fetch_all(pool)
    .await?;
    Ok(ids
        .into_iter()
        .map(|value| Snowflake::from_u64(value as u64))
        .collect())
}

pub async fn completing(pool: &SqlitePool) -> sqlx::Result<Vec<Snowflake>> {
    let ids =
        sqlx::query_scalar::<_, i64>("SELECT id FROM upload_sessions WHERE state = 'completing'")
            .fetch_all(pool)
            .await?;
    Ok(ids
        .into_iter()
        .map(|value| Snowflake::from_u64(value as u64))
        .collect())
}

pub async fn recover(pool: &SqlitePool) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("UPDATE upload_sessions SET state = 'open' WHERE state = 'completing'")
            .execute(pool)
            .await?
            .rows_affected(),
    )
}

pub async fn known_ids(pool: &SqlitePool) -> sqlx::Result<HashSet<u64>> {
    let ids = sqlx::query_scalar::<_, i64>("SELECT id FROM upload_sessions")
        .fetch_all(pool)
        .await?;
    Ok(ids.into_iter().map(|value| value as u64).collect())
}

pub async fn open_before(pool: &SqlitePool, before: i64) -> sqlx::Result<Vec<Snowflake>> {
    let ids = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM upload_sessions WHERE state = 'open' AND created_at < ?",
    )
    .bind(before)
    .fetch_all(pool)
    .await?;
    Ok(ids
        .into_iter()
        .map(|value| Snowflake::from_u64(value as u64))
        .collect())
}
