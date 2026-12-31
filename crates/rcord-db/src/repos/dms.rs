use super::ignores::heard_dm_message;
use super::message_requests::{self, Charge};
use super::reactions::Board;
use super::reactions::MAX_PINS;
use super::users::map_user;
use super::{attachments, begin_immediate, bookmarks, id_list, polls, read_states, reminders};
use rcord_proto::e2ee::EncryptedPayload;
use rcord_proto::ids::{AttachmentId, ChannelId, MessageId, UserId};
use rcord_proto::layout;
use rcord_proto::rest::{HistoryWindow, User};
use rcord_proto::social::{DmChannel, DmMessage};
use rcord_proto::summaries::GroupEvent;
use rcord_proto::system::SystemNoticeKind;
use sqlx::{Sqlite, SqlitePool, Transaction};
use std::collections::HashMap;

const LIST_LIMIT: i64 = 200;
const MESSAGE_COLUMNS: &str =
    "id, dm_id, author_id, content, edited, reply_to_id, pinned, mention_everyone, embeds_suppressed, silent, expires_at, CASE WHEN ciphertext IS NULL OR nonce IS NULL OR sender_key_id IS NULL THEN NULL ELSE json_patch(json_object('ciphertext', ciphertext, 'nonce', nonce, 'sender_key_id', sender_key_id), COALESCE(e2ee_envelope, '{}')) END, system_notice_kind, group_event";

type DmRow = (
    i64,
    i32,
    Option<String>,
    Option<i64>,
    Option<String>,
    i32,
    i32,
    i32,
);

const DM_COLUMNS: &str =
    "d.id, d.is_group, d.name, d.owner_id, d.icon_path, d.saved_notes, d.is_encrypted, d.call_encrypted";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddOutcome {
    Added,
    AlreadyPresent,
    Full,
    NotGroup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shelf {
    Everything,
    Reachable,
    Open,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Posting {
    Stored { settled: Vec<ChannelId> },
    ForeignAttachment,
    AwaitingAcceptance,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Departure {
    pub owner_id: Option<UserId>,
    pub emptied: bool,
    pub stored: Vec<String>,
    pub icon_path: Option<String>,
    pub notice: Option<DmMessage>,
}

#[derive(Clone, Copy, Debug)]
pub struct DepartureNotice<'a> {
    pub id: MessageId,
    pub name: &'a str,
}

fn map_channel(row: DmRow, recipients: Vec<User>) -> DmChannel {
    let (id, is_group, name, owner_id, icon_url, saved_notes, is_encrypted, call_encrypted) = row;
    let is_system_dm = is_group == 0 && recipients.iter().any(|member| member.system);
    DmChannel {
        id: ChannelId::from_u64(id as u64),
        is_group: is_group != 0,
        name,
        recipients,
        owner_id: owner_id.map(|owner| UserId::from_u64(owner as u64)),
        icon_url,
        saved_notes: saved_notes != 0,
        is_encrypted: is_encrypted != 0,
        is_system_dm,
        call_encrypted: call_encrypted != 0,
    }
}
pub(crate) type DmMessageRow = (
    i64,
    i64,
    i64,
    String,
    i32,
    Option<i64>,
    i32,
    i32,
    i32,
    i32,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
);

pub struct NewDmMessage<'a> {
    pub message: &'a DmMessage,
    pub attachment_ids: &'a [AttachmentId],
}
type RecipientRow = (
    i64,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
);

fn map_recipient(row: RecipientRow) -> (i64, User) {
    let (dm_id, id, username, display_name, avatar, banner, bio, bot, system) = row;
    let user = map_user((id, username, display_name, avatar, banner, bio, bot, system));
    (dm_id, user)
}

fn envelope_of(sealed: &EncryptedPayload) -> Option<String> {
    match (sealed.v, &sealed.sender_device_id, &sealed.keys) {
        (Some(version), Some(device), Some(keys)) => Some(
            serde_json::json!({ "v": version, "sender_device_id": device, "keys": keys })
                .to_string(),
        ),
        _ => None,
    }
}

pub(crate) fn map_message(row: DmMessageRow) -> DmMessage {
    let (
        id,
        dm_id,
        author_id,
        content,
        edited,
        reply_to,
        pinned,
        mention_everyone,
        embeds_suppressed,
        silent,
        expires_at,
        sealed,
        system_notice_kind,
        group_event,
    ) = row;
    let encrypted = sealed
        .and_then(|json| serde_json::from_str::<EncryptedPayload>(&json).ok())
        .map(Box::new);
    DmMessage {
        edited: edited != 0,
        reply_to: reply_to.map(|id| MessageId::from_u64(id as u64)),
        pinned: pinned != 0,
        mention_everyone: mention_everyone != 0,
        embeds_suppressed: embeds_suppressed != 0,
        silent: silent != 0,
        expires_at,
        encrypted,
        system_notice_kind: system_notice_kind
            .as_deref()
            .and_then(SystemNoticeKind::parse),
        group_event: group_event.as_deref().and_then(GroupEvent::parse),
        ..DmMessage::plain(
            MessageId::from_u64(id as u64),
            ChannelId::from_u64(dm_id as u64),
            UserId::from_u64(author_id as u64),
            content,
        )
    }
}

async fn replace_mentions(
    tx: &mut Transaction<'static, Sqlite>,
    message: &DmMessage,
) -> sqlx::Result<()> {
    let id = message.id.as_u64() as i64;
    sqlx::query("DELETE FROM dm_message_mentions WHERE message_id = ?")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    let user_ids: Vec<UserId> = message.mentions.iter().map(|user| user.id).collect();
    if !user_ids.is_empty() {
        sqlx::query(
            "INSERT OR IGNORE INTO dm_message_mentions (message_id, user_id)
             SELECT ?, value FROM json_each(?)",
        )
        .bind(id)
        .bind(id_list(&user_ids))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn open_pair(
    pool: &SqlitePool,
    new_id: ChannelId,
    user_id: UserId,
    target_id: UserId,
    encrypted: bool,
) -> sqlx::Result<(ChannelId, bool)> {
    let mut tx = begin_immediate(pool).await?;
    let existing = sqlx::query_as::<_, (i64,)>(
        "SELECT d.id
         FROM dm_channels d
         JOIN dm_recipients a ON a.dm_id = d.id AND a.user_id = ?
         JOIN dm_recipients b ON b.dm_id = d.id AND b.user_id = ?
         WHERE d.is_group = 0 AND d.saved_notes = 0 AND d.is_encrypted = ?
         LIMIT 1",
    )
    .bind(user_id.as_u64() as i64)
    .bind(target_id.as_u64() as i64)
    .bind(i32::from(encrypted))
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id,)) = existing {
        tx.rollback().await?;
        return Ok((ChannelId::from_u64(id as u64), false));
    }
    let held = message_requests::opening_status(&mut tx, user_id, target_id).await?;
    sqlx::query("INSERT INTO dm_channels (id, is_group, is_encrypted) VALUES (?, 0, ?)")
        .bind(new_id.as_u64() as i64)
        .bind(i32::from(encrypted))
        .execute(&mut *tx)
        .await?;
    for (member, status) in [(user_id, None), (target_id, held)] {
        sqlx::query("INSERT INTO dm_recipients (dm_id, user_id, request_status) VALUES (?, ?, ?)")
            .bind(new_id.as_u64() as i64)
            .bind(member.as_u64() as i64)
            .bind(status)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok((new_id, true))
}

pub async fn open_direct(
    pool: &SqlitePool,
    new_id: ChannelId,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<ChannelId> {
    Ok(open_pair(pool, new_id, user_id, target_id, false).await?.0)
}

pub async fn open_secret(
    pool: &SqlitePool,
    new_id: ChannelId,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<(ChannelId, bool)> {
    open_pair(pool, new_id, user_id, target_id, true).await
}

pub async fn saved_channel_id(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Option<ChannelId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT id FROM dm_channels WHERE saved_notes = 1 AND owner_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| ChannelId::from_u64(id as u64)))
}

pub async fn ensure_saved_channel(
    pool: &SqlitePool,
    new_id: ChannelId,
    user_id: UserId,
) -> sqlx::Result<(ChannelId, bool)> {
    let owner = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let existing = sqlx::query_as::<_, (i64,)>(
        "SELECT id FROM dm_channels WHERE saved_notes = 1 AND owner_id = ?",
    )
    .bind(owner)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id,)) = existing {
        tx.rollback().await?;
        return Ok((ChannelId::from_u64(id as u64), false));
    }
    sqlx::query(
        "INSERT INTO dm_channels (id, is_group, owner_id, saved_notes) VALUES (?, 0, ?, 1)",
    )
    .bind(new_id.as_u64() as i64)
    .bind(owner)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO dm_recipients (dm_id, user_id) VALUES (?, ?)")
        .bind(new_id.as_u64() as i64)
        .bind(owner)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((new_id, true))
}

pub async fn create_group(
    pool: &SqlitePool,
    id: ChannelId,
    name: Option<&str>,
    members: &[UserId],
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("INSERT INTO dm_channels (id, is_group, name, owner_id) VALUES (?, 1, ?, ?)")
        .bind(id.as_u64() as i64)
        .bind(name)
        .bind(members.first().map(|owner| owner.as_u64() as i64))
        .execute(&mut *tx)
        .await?;
    for member in members {
        sqlx::query("INSERT OR IGNORE INTO dm_recipients (dm_id, user_id) VALUES (?, ?)")
            .bind(id.as_u64() as i64)
            .bind(member.as_u64() as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

pub async fn is_recipient(
    pool: &SqlitePool,
    dm_id: ChannelId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM dm_recipients WHERE dm_id = ? AND user_id = ?",
    )
    .bind(dm_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

pub async fn get(pool: &SqlitePool, dm_id: ChannelId) -> sqlx::Result<Option<DmChannel>> {
    let row = sqlx::query_as::<_, DmRow>(&format!(
        "SELECT {DM_COLUMNS} FROM dm_channels d WHERE d.id = ?"
    ))
    .bind(dm_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let id = row.0;
    let recipients = sqlx::query_as::<_, RecipientRow>(
        "SELECT r.dm_id, u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.is_bot + 2 * u.is_official, u.is_system
         FROM dm_recipients r
         JOIN users u ON u.id = r.user_id
         WHERE r.dm_id = ?
         ORDER BY u.username COLLATE NOCASE",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let mut recipients: Vec<User> = recipients
        .into_iter()
        .map(|row| map_recipient(row).1)
        .collect();
    super::users::dress_all(pool, recipients.iter_mut()).await?;
    Ok(Some(map_channel(row, recipients)))
}

pub async fn list_for_user(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<DmChannel>> {
    listed_for_user(pool, user_id, Shelf::Everything).await
}

pub async fn list_reachable_for_user(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<DmChannel>> {
    listed_for_user(pool, user_id, Shelf::Reachable).await
}

pub async fn list_open_for_user(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<DmChannel>> {
    listed_for_user(pool, user_id, Shelf::Open).await
}

pub async fn group_count(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<u32> {
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM dm_channels d
         JOIN dm_recipients r ON r.dm_id = d.id
         WHERE r.user_id = ? AND d.is_group = 1 AND d.saved_notes = 0",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

pub async fn close(pool: &SqlitePool, user_id: UserId, dm_id: ChannelId) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO dm_closures (user_id, dm_id, closed_through)
         VALUES (?1, ?2, COALESCE((SELECT MAX(id) FROM dm_messages WHERE dm_id = ?2), 0))
         ON CONFLICT (user_id, dm_id) DO UPDATE SET closed_through = excluded.closed_through",
    )
    .bind(user_id.as_u64() as i64)
    .bind(dm_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn reopen(pool: &SqlitePool, user_id: UserId, dm_id: ChannelId) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM dm_closures WHERE user_id = ? AND dm_id = ?")
        .bind(user_id.as_u64() as i64)
        .bind(dm_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected() > 0)
}

pub async fn reopen_for_everyone(pool: &SqlitePool, dm_id: ChannelId) -> sqlx::Result<u64> {
    let removed = sqlx::query(
        "DELETE FROM dm_closures
         WHERE dm_id = ?1
           AND NOT EXISTS (
               SELECT 1 FROM user_ignores i
               JOIN dm_recipients r ON r.dm_id = ?1 AND r.user_id = i.target_user_id
               JOIN dm_channels d ON d.id = ?1 AND d.is_group = 0
               WHERE i.user_id = dm_closures.user_id
           )",
    )
    .bind(dm_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(removed.rows_affected())
}

async fn listed_for_user(
    pool: &SqlitePool,
    user_id: UserId,
    shelf: Shelf,
) -> sqlx::Result<Vec<DmChannel>> {
    let newest = format!(
        "(SELECT MAX(m.id) FROM dm_messages m
          WHERE m.dm_id = d.id AND m.group_event IS NULL AND {})",
        heard_dm_message("?1")
    );
    let channels = sqlx::query_as::<_, DmRow>(&format!(
        "SELECT {DM_COLUMNS}
         FROM dm_channels d
         JOIN dm_recipients r ON r.dm_id = d.id
         WHERE r.user_id = ?1
           AND (?3 = 0 OR NOT EXISTS (
               SELECT 1 FROM dm_closures k
               WHERE k.user_id = ?1 AND k.dm_id = d.id
                 AND k.closed_through >= COALESCE({newest}, 0)
           ))
           AND (?4 = 0 OR r.request_status IS NULL)
         ORDER BY d.saved_notes DESC, COALESCE({newest}, d.id) DESC
         LIMIT ?2"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(LIST_LIMIT)
    .bind(i64::from(shelf == Shelf::Open))
    .bind(i64::from(shelf != Shelf::Everything))
    .fetch_all(pool)
    .await?;
    let recipients = sqlx::query_as::<_, RecipientRow>(
        "SELECT r.dm_id, u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.is_bot + 2 * u.is_official, u.is_system
         FROM dm_recipients mine
         JOIN dm_recipients r ON r.dm_id = mine.dm_id
         JOIN users u ON u.id = r.user_id
         WHERE mine.user_id = ?
         ORDER BY u.username COLLATE NOCASE",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    let mut by_channel: HashMap<i64, Vec<User>> = HashMap::new();
    for row in recipients {
        let (dm_id, user) = map_recipient(row);
        by_channel.entry(dm_id).or_default().push(user);
    }
    super::users::dress_all(pool, by_channel.values_mut().flatten()).await?;
    Ok(channels
        .into_iter()
        .map(|row| {
            let recipients = by_channel.remove(&row.0).unwrap_or_default();
            map_channel(row, recipients)
        })
        .collect())
}

pub async fn rename(pool: &SqlitePool, dm_id: ChannelId, name: Option<&str>) -> sqlx::Result<bool> {
    let updated = sqlx::query("UPDATE dm_channels SET name = ? WHERE id = ? AND is_group = 1")
        .bind(name)
        .bind(dm_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn encrypt_calls(
    pool: &SqlitePool,
    dm_id: ChannelId,
    encrypted: bool,
) -> sqlx::Result<bool> {
    let updated =
        sqlx::query("UPDATE dm_channels SET call_encrypted = ? WHERE id = ? AND saved_notes = 0")
            .bind(i64::from(encrypted))
            .bind(dm_id.as_u64() as i64)
            .execute(pool)
            .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn replace_icon(
    pool: &SqlitePool,
    dm_id: ChannelId,
    icon_path: Option<&str>,
) -> sqlx::Result<Option<Option<String>>> {
    let mut tx = begin_immediate(pool).await?;
    let previous = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT icon_path FROM dm_channels WHERE id = ? AND is_group = 1",
    )
    .bind(dm_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((previous,)) = previous else {
        tx.rollback().await?;
        return Ok(None);
    };
    sqlx::query("UPDATE dm_channels SET icon_path = ? WHERE id = ?")
        .bind(icon_path)
        .bind(dm_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(previous))
}

pub async fn add_recipient(
    pool: &SqlitePool,
    dm_id: ChannelId,
    user_id: UserId,
    capacity: i64,
) -> sqlx::Result<AddOutcome> {
    let dm = dm_id.as_u64() as i64;
    let user = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let group = sqlx::query_as::<_, (i64,)>("SELECT is_group FROM dm_channels WHERE id = ?")
        .bind(dm)
        .fetch_optional(&mut *tx)
        .await?;
    if !group.is_some_and(|(is_group,)| is_group != 0) {
        tx.rollback().await?;
        return Ok(AddOutcome::NotGroup);
    }
    let members = sqlx::query_as::<_, (i64,)>("SELECT user_id FROM dm_recipients WHERE dm_id = ?")
        .bind(dm)
        .fetch_all(&mut *tx)
        .await?;
    if members.iter().any(|(member,)| *member == user) {
        tx.rollback().await?;
        return Ok(AddOutcome::AlreadyPresent);
    }
    if members.len() as i64 >= capacity {
        tx.rollback().await?;
        return Ok(AddOutcome::Full);
    }
    sqlx::query("INSERT INTO dm_recipients (dm_id, user_id) VALUES (?, ?)")
        .bind(dm)
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let (newest,) =
        sqlx::query_as::<_, (i64,)>("SELECT COALESCE(MAX(id), 0) FROM dm_messages WHERE dm_id = ?")
            .bind(dm)
            .fetch_one(&mut *tx)
            .await?;
    sqlx::query(
        "INSERT INTO dm_read_states (user_id, dm_id, last_read_message_id, unread_count)
         VALUES (?, ?, ?, 0)
         ON CONFLICT (user_id, dm_id) DO UPDATE SET
             last_read_message_id = excluded.last_read_message_id,
             unread_count = 0",
    )
    .bind(user)
    .bind(dm)
    .bind(newest)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(AddOutcome::Added)
}

pub async fn remove_recipient(
    pool: &SqlitePool,
    dm_id: ChannelId,
    user_id: UserId,
) -> sqlx::Result<Option<Departure>> {
    leave_group(pool, dm_id, user_id, None).await
}

pub async fn leave_group(
    pool: &SqlitePool,
    dm_id: ChannelId,
    user_id: UserId,
    notice: Option<DepartureNotice<'_>>,
) -> sqlx::Result<Option<Departure>> {
    let dm = dm_id.as_u64() as i64;
    let user = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let group = sqlx::query_as::<_, (Option<i64>, Option<String>)>(
        "SELECT owner_id, icon_path FROM dm_channels WHERE id = ? AND is_group = 1",
    )
    .bind(dm)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((owner, icon_path)) = group else {
        tx.rollback().await?;
        return Ok(None);
    };
    let removed = sqlx::query("DELETE FROM dm_recipients WHERE dm_id = ? AND user_id = ?")
        .bind(dm)
        .bind(user)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 1;
    if !removed {
        tx.rollback().await?;
        return Ok(None);
    }
    sqlx::query("DELETE FROM dm_read_states WHERE dm_id = ? AND user_id = ?")
        .bind(dm)
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let (heir,) = sqlx::query_as::<_, (Option<i64>,)>(
        "SELECT MIN(user_id) FROM dm_recipients WHERE dm_id = ?",
    )
    .bind(dm)
    .fetch_one(&mut *tx)
    .await?;
    let Some(heir) = heir else {
        let stored = sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT a.stored_name, a.thumb_path
             FROM attachments a
             JOIN dm_messages m ON m.id = a.dm_message_id
             WHERE m.dm_id = ?
             ORDER BY a.id",
        )
        .bind(dm)
        .fetch_all(&mut *tx)
        .await?;
        for statement in [
            "DELETE FROM dm_messages WHERE dm_id = ?",
            "DELETE FROM dm_channels WHERE id = ?",
        ] {
            sqlx::query(statement).bind(dm).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        return Ok(Some(Departure {
            owner_id: None,
            emptied: true,
            stored: attachments::flatten_names(stored),
            icon_path,
            notice: None,
        }));
    };
    let next_owner = match owner {
        Some(current) if current == user => {
            sqlx::query("UPDATE dm_channels SET owner_id = ? WHERE id = ?")
                .bind(heir)
                .bind(dm)
                .execute(&mut *tx)
                .await?;
            Some(heir)
        }
        other => other,
    };
    let notice = match notice {
        Some(notice) => {
            sqlx::query(
                "INSERT INTO dm_messages (id, dm_id, author_id, content, group_event)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(notice.id.as_u64() as i64)
            .bind(dm)
            .bind(user)
            .bind(notice.name)
            .bind(GroupEvent::Leave.as_str())
            .execute(&mut *tx)
            .await?;
            Some(DmMessage {
                group_event: Some(GroupEvent::Leave),
                ..DmMessage::plain(notice.id, dm_id, user_id, notice.name.to_string())
            })
        }
        None => None,
    };
    tx.commit().await?;
    Ok(Some(Departure {
        owner_id: next_owner.map(|owner| UserId::from_u64(owner as u64)),
        emptied: false,
        stored: Vec::new(),
        icon_path: None,
        notice,
    }))
}

pub async fn inactive_groups(
    pool: &SqlitePool,
    user_id: UserId,
    quiet_before: i64,
) -> sqlx::Result<Vec<(DmChannel, i64)>> {
    let found = sqlx::query_as::<_, (i64, i64)>(
        "SELECT d.id,
                COALESCE((SELECT MAX(m.id) FROM dm_messages m
                          WHERE m.dm_id = d.id AND m.deleted = 0 AND m.group_event IS NULL), d.id) AS last_id
         FROM dm_channels d
         JOIN dm_recipients r ON r.dm_id = d.id
         WHERE r.user_id = ? AND d.is_group = 1 AND d.saved_notes = 0
           AND COALESCE((SELECT MAX(m.id) FROM dm_messages m
                         WHERE m.dm_id = d.id AND m.deleted = 0 AND m.group_event IS NULL), d.id) < ?
         ORDER BY last_id ASC, d.id ASC
         LIMIT ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(quiet_before)
    .bind(LIST_LIMIT)
    .fetch_all(pool)
    .await?;
    let mut groups = Vec::with_capacity(found.len());
    for (id, last_id) in found {
        if let Some(channel) = get(pool, ChannelId::from_u64(id as u64)).await? {
            groups.push((channel, last_id));
        }
    }
    Ok(groups)
}

pub async fn create_message(pool: &SqlitePool, draft: &NewDmMessage<'_>) -> sqlx::Result<bool> {
    create_rich_message(pool, draft, None).await
}

pub async fn create_rich_message(
    pool: &SqlitePool,
    draft: &NewDmMessage<'_>,
    app: Option<&rcord_proto::interaction::AppMessage>,
) -> sqlx::Result<bool> {
    Ok(matches!(
        post_message(pool, draft, app).await?,
        Posting::Stored { .. }
    ))
}

pub async fn post_message(
    pool: &SqlitePool,
    draft: &NewDmMessage<'_>,
    app: Option<&rcord_proto::interaction::AppMessage>,
) -> sqlx::Result<Posting> {
    let message = draft.message;
    let mut tx = begin_immediate(pool).await?;
    let settled =
        message_requests::settle_by_answer(&mut tx, message.dm_id, message.author_id).await?;
    if message_requests::charge(&mut tx, message.dm_id, message.author_id).await? == Charge::Full {
        tx.rollback().await?;
        return Ok(Posting::AwaitingAcceptance);
    }
    sqlx::query(
        "INSERT INTO dm_messages (id, dm_id, author_id, content, reply_to_id, mention_everyone, silent, expires_at, ciphertext, nonce, sender_key_id, system_notice_kind, e2ee_envelope)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(message.id.as_u64() as i64)
    .bind(message.dm_id.as_u64() as i64)
    .bind(message.author_id.as_u64() as i64)
    .bind(&message.content)
    .bind(message.reply_to.map(|id| id.as_u64() as i64))
    .bind(message.mention_everyone as i32)
    .bind(message.silent as i32)
    .bind(message.expires_at)
    .bind(message.encrypted.as_ref().map(|sealed| sealed.ciphertext.as_str()))
    .bind(message.encrypted.as_ref().map(|sealed| sealed.nonce.as_str()))
    .bind(message.encrypted.as_ref().map(|sealed| sealed.sender_key_id.as_str()))
    .bind(message.system_notice_kind.map(SystemNoticeKind::as_str))
    .bind(message.encrypted.as_deref().and_then(envelope_of))
    .execute(&mut *tx)
    .await?;
    replace_mentions(&mut tx, message).await?;
    if let Some(poll) = &message.poll {
        polls::insert(&mut tx, Board::Dm, message.id, poll).await?;
    }
    let linked = attachments::link_to_dm_message(
        &mut tx,
        draft.attachment_ids,
        message.author_id,
        message.id,
        message.encrypted.is_some(),
    )
    .await?;
    if !linked {
        tx.rollback().await?;
        return Ok(Posting::ForeignAttachment);
    }
    if let Some(app) = app {
        super::dm_apps::save(&mut *tx, message.id, app).await?;
        veil_cited(&mut tx, message.id, app).await?;
    }
    read_states::advance_dm_author(&mut tx, message.dm_id, message.author_id, message.id).await?;
    read_states::bump_dm_unread(
        &mut tx,
        message.dm_id,
        message.author_id,
        app.and_then(rcord_proto::interaction::AppMessage::launched_by),
    )
    .await?;
    tx.commit().await?;
    Ok(Posting::Stored { settled })
}

pub async fn messages_by_ids(pool: &SqlitePool, ids: &[MessageId]) -> sqlx::Result<Vec<DmMessage>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, DmMessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM dm_messages
         WHERE deleted = 0 AND id IN (SELECT value FROM json_each(?))"
    ))
    .bind(id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_message).collect())
}

pub async fn removed_in(pool: &SqlitePool, id: MessageId, dm_id: ChannelId) -> sqlx::Result<bool> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM dm_messages WHERE id = ? AND dm_id = ? AND deleted = 1")
            .bind(id.as_u64() as i64)
            .bind(dm_id.as_u64() as i64)
            .fetch_optional(pool)
            .await?;
    Ok(found.is_some())
}

pub async fn get_message(pool: &SqlitePool, id: MessageId) -> sqlx::Result<Option<DmMessage>> {
    let row = sqlx::query_as::<_, DmMessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM dm_messages WHERE id = ? AND deleted = 0"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_message))
}

async fn older(
    pool: &SqlitePool,
    dm_id: ChannelId,
    before: i64,
    limit: i64,
) -> sqlx::Result<Vec<DmMessage>> {
    let rows = sqlx::query_as::<_, DmMessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM dm_messages
         WHERE dm_id = ? AND deleted = 0 AND id < ?
         ORDER BY id DESC LIMIT ?"
    ))
    .bind(dm_id.as_u64() as i64)
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let mut listed: Vec<DmMessage> = rows.into_iter().map(map_message).collect();
    listed.reverse();
    Ok(listed)
}

async fn newer(
    pool: &SqlitePool,
    dm_id: ChannelId,
    from: i64,
    inclusive: bool,
    limit: i64,
) -> sqlx::Result<Vec<DmMessage>> {
    let rows = sqlx::query_as::<_, DmMessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM dm_messages
         WHERE dm_id = ? AND deleted = 0 AND (id > ? OR (? AND id = ?))
         ORDER BY id ASC LIMIT ?"
    ))
    .bind(dm_id.as_u64() as i64)
    .bind(from)
    .bind(inclusive)
    .bind(from)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_message).collect())
}

pub async fn history(
    pool: &SqlitePool,
    dm_id: ChannelId,
    window: HistoryWindow,
    limit: i64,
) -> sqlx::Result<Vec<DmMessage>> {
    match window {
        HistoryWindow::Latest => older(pool, dm_id, i64::MAX, limit).await,
        HistoryWindow::Before(id) => older(pool, dm_id, id.as_u64() as i64, limit).await,
        HistoryWindow::After(id) => newer(pool, dm_id, id.as_u64() as i64, false, limit).await,
        HistoryWindow::Around(id) => {
            let (before, from_target) = super::messages::around_split(limit);
            let anchor = id.as_u64() as i64;
            let mut listed = older(pool, dm_id, anchor, before).await?;
            listed.extend(newer(pool, dm_id, anchor, true, from_target).await?);
            Ok(listed)
        }
    }
}

pub async fn edit_message(pool: &SqlitePool, message: &DmMessage) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "UPDATE dm_messages SET content = ?, edited = 1, mention_everyone = ? WHERE id = ?",
    )
    .bind(&message.content)
    .bind(message.mention_everyone as i32)
    .bind(message.id.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    replace_mentions(&mut tx, message).await?;
    tx.commit().await
}

async fn veil_cited(
    tx: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
    app: &rcord_proto::interaction::AppMessage,
) -> sqlx::Result<()> {
    let hidden = layout::cited_files(&app.layout, true);
    attachments::veil_named(tx, "dm_message_id", message_id, &hidden).await
}

pub async fn rewrite_rich_message(
    pool: &SqlitePool,
    message: &DmMessage,
    app: &rcord_proto::interaction::AppMessage,
    added: &[AttachmentId],
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    if app.layout.is_empty() && super::dm_apps::is_laid_out(&mut tx, message.id).await? {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query(
        "UPDATE dm_messages SET content = ?, edited = ?, mention_everyone = ? WHERE id = ? AND deleted = 0",
    )
    .bind(&message.content)
    .bind(message.edited as i32)
    .bind(message.mention_everyone as i32)
    .bind(message.id.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    replace_mentions(&mut tx, message).await?;
    let lifted =
        super::message_apps::lifted_files(&mut tx, "dm_message_app_data", message.id, app).await?;
    super::dm_apps::save(&mut *tx, message.id, app).await?;
    let linked =
        attachments::link_to_dm_message(&mut tx, added, message.author_id, message.id, false)
            .await?;
    attachments::unveil_named(&mut tx, "dm_message_id", message.id, &lifted).await?;
    let cited = layout::cited_files(&app.layout, false);
    if !linked || !attachments::holds_all(&mut tx, "dm_message_id", message.id, &cited).await? {
        tx.rollback().await?;
        return Ok(false);
    }
    veil_cited(&mut tx, message.id, app).await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn set_message_embeds_suppressed(
    pool: &SqlitePool,
    id: MessageId,
    suppressed: bool,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE dm_messages SET embeds_suppressed = ? WHERE id = ? AND deleted = 0")
        .bind(suppressed as i32)
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn soft_delete_message(
    pool: &SqlitePool,
    message: &DmMessage,
) -> sqlx::Result<Vec<String>> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "UPDATE dm_messages SET deleted = 1, pinned = 0, ciphertext = NULL, nonce = NULL, sender_key_id = NULL, e2ee_envelope = NULL
         WHERE id = ?",
    )
        .bind(message.id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    polls::discard(&mut tx, message.id).await?;
    super::chat::discard(&mut tx, message.id).await?;
    bookmarks::discard(&mut tx, message.id).await?;
    reminders::discard(&mut tx, message.id).await?;
    let stored = attachments::detach_from_message(&mut tx, "dm_message_id", message.id).await?;
    read_states::recount_dm(&mut tx, message.dm_id).await?;
    tx.commit().await?;
    Ok(stored)
}

pub async fn list_pinned(pool: &SqlitePool, dm_id: ChannelId) -> sqlx::Result<Vec<DmMessage>> {
    let rows = sqlx::query_as::<_, DmMessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM dm_messages
         WHERE dm_id = ? AND pinned = 1 AND deleted = 0
         ORDER BY id DESC LIMIT ?"
    ))
    .bind(dm_id.as_u64() as i64)
    .bind(MAX_PINS)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_message).collect())
}

pub async fn conversation_ids(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ChannelId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT dm_id FROM dm_recipients WHERE user_id = ? AND request_status IS NULL ORDER BY dm_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| ChannelId::from_u64(id as u64))
        .collect())
}

pub async fn direct_ids(
    pool: &SqlitePool,
    user_id: UserId,
    other_id: UserId,
) -> sqlx::Result<Vec<ChannelId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT d.id
         FROM dm_recipients a
         JOIN dm_recipients b ON b.dm_id = a.dm_id AND b.user_id = ?
         JOIN dm_channels d ON d.id = a.dm_id AND d.is_group = 0
         WHERE a.user_id = ?
         ORDER BY d.id",
    )
    .bind(other_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| ChannelId::from_u64(id as u64))
        .collect())
}

pub async fn partner_ids(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT DISTINCT r.user_id FROM dm_recipients r
         WHERE r.user_id <> ?1
           AND r.dm_id IN (SELECT dm_id FROM dm_recipients WHERE user_id = ?1)
         ORDER BY r.user_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}

pub async fn recipient_ids(pool: &SqlitePool, dm_id: ChannelId) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM dm_recipients WHERE dm_id = ? ORDER BY user_id",
    )
    .bind(dm_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}
