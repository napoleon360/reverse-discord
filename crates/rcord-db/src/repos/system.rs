use super::begin_immediate;
use super::read_states;
use super::users::{map_user, UserRow};
use rcord_proto::ids::{ChannelId, MessageId, Snowflake, UserId};
use rcord_proto::notices::SystemCard;
use rcord_proto::rest::User;
use rcord_proto::system::{
    AnnouncementSeverity, SystemAnnouncement, SystemNoticeKind, SYSTEM_DISPLAY_NAME,
    SYSTEM_FALLBACK_USERNAME, SYSTEM_PASSWORD_HASH, SYSTEM_USERNAME,
};
use sqlx::SqlitePool;

const USER_FIELDS: &str = "u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status, u.is_bot + 2 * u.is_official, u.is_system";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seeded {
    pub id: UserId,
    pub username: String,
    pub created: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub user_id: UserId,
    pub new_dm_id: ChannelId,
    pub message_id: MessageId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub user_id: UserId,
    pub dm_id: ChannelId,
    pub message_id: MessageId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewAnnouncement<'a> {
    pub id: Snowflake,
    pub author_id: Option<UserId>,
    pub severity: AnnouncementSeverity,
    pub title: &'a str,
    pub body: &'a str,
    pub target_user_id: Option<UserId>,
    pub created_at: i64,
}

type AnnouncementRow = (
    i64,
    Option<i64>,
    String,
    String,
    String,
    Option<i64>,
    i64,
    i64,
);

fn map_announcement(row: AnnouncementRow) -> SystemAnnouncement {
    let (id, author_id, severity, title, body, target_user_id, recipient_count, created_at) = row;
    SystemAnnouncement {
        id: Snowflake::from_u64(id as u64),
        author_id: author_id.map(|id| UserId::from_u64(id as u64)),
        severity: AnnouncementSeverity::parse(&severity).unwrap_or_default(),
        title,
        body,
        target_user_id: target_user_id.map(|id| UserId::from_u64(id as u64)),
        recipient_count,
        created_at,
    }
}

pub async fn ensure_account(pool: &SqlitePool, new_id: UserId) -> sqlx::Result<Seeded> {
    let mut tx = begin_immediate(pool).await?;
    let existing =
        sqlx::query_as::<_, (i64, String)>("SELECT id, username FROM users WHERE is_system = 1")
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((id, username)) = existing {
        sqlx::query(
            "UPDATE users
             SET password_hash = ?, display_name = ?, is_instance_admin = 0, is_disabled = 0,
                 deleted_at = NULL, is_bot = 0, totp_enabled = 0, totp_secret = NULL
             WHERE id = ?",
        )
        .bind(SYSTEM_PASSWORD_HASH)
        .bind(SYSTEM_DISPLAY_NAME)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM sessions WHERE user_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Seeded {
            id: UserId::from_u64(id as u64),
            username,
            created: false,
        });
    }
    let taken = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM users WHERE username = ? COLLATE NOCASE",
    )
    .bind(SYSTEM_USERNAME)
    .fetch_one(&mut *tx)
    .await?
        > 0;
    let username = if taken {
        SYSTEM_FALLBACK_USERNAME
    } else {
        SYSTEM_USERNAME
    };
    sqlx::query(
        "INSERT INTO users (id, username, username_canonical, password_hash, display_name, is_system)
         VALUES (?, ?, ?, ?, ?, 1)",
    )
    .bind(new_id.as_u64() as i64)
    .bind(username)
    .bind(rcord_proto::canonical::canonical_username(username))
    .bind(SYSTEM_PASSWORD_HASH)
    .bind(SYSTEM_DISPLAY_NAME)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Seeded {
        id: new_id,
        username: username.to_string(),
        created: true,
    })
}

pub async fn account_id(pool: &SqlitePool) -> sqlx::Result<Option<UserId>> {
    let id = sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE is_system = 1")
        .fetch_optional(pool)
        .await?;
    Ok(id.map(|id| UserId::from_u64(id as u64)))
}

pub async fn account(pool: &SqlitePool) -> sqlx::Result<Option<User>> {
    let row = sqlx::query_as::<_, UserRow>(&format!(
        "SELECT {USER_FIELDS} FROM users u WHERE u.is_system = 1"
    ))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_user))
}

pub async fn is_system(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<bool> {
    let flag = sqlx::query_scalar::<_, i64>("SELECT is_system FROM users WHERE id = ?")
        .bind(user_id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(flag == Some(1))
}

pub async fn includes_system(pool: &SqlitePool, user_ids: &[UserId]) -> sqlx::Result<bool> {
    if user_ids.is_empty() {
        return Ok(false);
    }
    let found = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM users WHERE is_system = 1 AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(super::id_list(user_ids))
    .fetch_one(pool)
    .await?;
    Ok(found > 0)
}

pub async fn wants_announcements(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<bool> {
    let flag = sqlx::query_scalar::<_, i64>(
        "SELECT receive_system_announcements FROM user_ui_preferences WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(flag.is_none_or(|flag| flag != 0))
}

pub async fn reachable(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<User>> {
    let row = sqlx::query_as::<_, UserRow>(&format!(
        "SELECT {USER_FIELDS} FROM users u
         WHERE u.id = ? AND u.is_system = 0 AND u.is_bot = 0 AND u.deleted_at IS NULL"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_user))
}

pub async fn audience_page(
    pool: &SqlitePool,
    forced: bool,
    after: Option<UserId>,
    limit: usize,
) -> sqlx::Result<Vec<User>> {
    let rows = sqlx::query_as::<_, UserRow>(&format!(
        "SELECT {USER_FIELDS}
         FROM users u
         LEFT JOIN user_ui_preferences p ON p.user_id = u.id
         WHERE u.is_system = 0 AND u.is_bot = 0 AND u.deleted_at IS NULL AND u.is_disabled = 0
           AND (?1 = 1 OR COALESCE(p.receive_system_announcements, 1) = 1)
           AND u.id > ?2
         ORDER BY u.id
         LIMIT ?3"
    ))
    .bind(i64::from(forced))
    .bind(after.map_or(0, |id| id.as_u64() as i64))
    .bind(limit.max(1) as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_user).collect())
}

pub async fn deliver(
    pool: &SqlitePool,
    system_id: UserId,
    slots: &[Slot],
    kind: SystemNoticeKind,
    content: &str,
) -> sqlx::Result<Vec<Placed>> {
    deliver_with_card(pool, system_id, slots, kind, content, None, 0).await
}

pub async fn deliver_with_card(
    pool: &SqlitePool,
    system_id: UserId,
    slots: &[Slot],
    kind: SystemNoticeKind,
    content: &str,
    card: Option<&SystemCard>,
    now: i64,
) -> sqlx::Result<Vec<Placed>> {
    let mut placed = Vec::with_capacity(slots.len());
    if slots.is_empty() {
        return Ok(placed);
    }
    let mut tx = begin_immediate(pool).await?;
    for slot in slots {
        let existing = sqlx::query_scalar::<_, i64>(
            "SELECT d.id
             FROM dm_recipients b
             JOIN dm_channels d ON d.id = b.dm_id
             JOIN dm_recipients a ON a.dm_id = d.id AND a.user_id = ?
             WHERE b.user_id = ? AND d.is_group = 0 AND d.saved_notes = 0 AND d.is_encrypted = 0
             LIMIT 1",
        )
        .bind(system_id.as_u64() as i64)
        .bind(slot.user_id.as_u64() as i64)
        .fetch_optional(&mut *tx)
        .await?;
        let dm_id = match existing {
            Some(id) => ChannelId::from_u64(id as u64),
            None => {
                sqlx::query(
                    "INSERT INTO dm_channels (id, is_group, is_encrypted) VALUES (?, 0, 0)",
                )
                .bind(slot.new_dm_id.as_u64() as i64)
                .execute(&mut *tx)
                .await?;
                for member in [system_id, slot.user_id] {
                    sqlx::query("INSERT INTO dm_recipients (dm_id, user_id) VALUES (?, ?)")
                        .bind(slot.new_dm_id.as_u64() as i64)
                        .bind(member.as_u64() as i64)
                        .execute(&mut *tx)
                        .await?;
                }
                slot.new_dm_id
            }
        };
        sqlx::query(
            "INSERT INTO dm_messages (id, dm_id, author_id, content, system_notice_kind)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(slot.message_id.as_u64() as i64)
        .bind(dm_id.as_u64() as i64)
        .bind(system_id.as_u64() as i64)
        .bind(content)
        .bind(kind.as_str())
        .execute(&mut *tx)
        .await?;
        if let Some(card) = card {
            super::notices::insert_card(&mut tx, slot.message_id, slot.user_id, card, now).await?;
        }
        read_states::advance_dm_author(&mut tx, dm_id, system_id, slot.message_id).await?;
        read_states::bump_dm_unread(&mut tx, dm_id, system_id).await?;
        placed.push(Placed {
            user_id: slot.user_id,
            dm_id,
            message_id: slot.message_id,
        });
    }
    tx.commit().await?;
    Ok(placed)
}

pub async fn insert_announcement(
    pool: &SqlitePool,
    announcement: &NewAnnouncement<'_>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO system_announcements
             (id, author_id, severity, title, body, target_user_id, recipient_count, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 0, ?)",
    )
    .bind(announcement.id.as_u64() as i64)
    .bind(announcement.author_id.map(|id| id.as_u64() as i64))
    .bind(announcement.severity.as_str())
    .bind(announcement.title)
    .bind(announcement.body)
    .bind(announcement.target_user_id.map(|id| id.as_u64() as i64))
    .bind(announcement.created_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_recipient_count(
    pool: &SqlitePool,
    id: Snowflake,
    recipient_count: i64,
) -> sqlx::Result<Option<SystemAnnouncement>> {
    let row = sqlx::query_as::<_, AnnouncementRow>(
        "UPDATE system_announcements SET recipient_count = ? WHERE id = ?
         RETURNING id, author_id, severity, title, body, target_user_id, recipient_count, created_at",
    )
    .bind(recipient_count)
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_announcement))
}

pub async fn announcements(pool: &SqlitePool, limit: i64) -> sqlx::Result<Vec<SystemAnnouncement>> {
    let rows = sqlx::query_as::<_, AnnouncementRow>(
        "SELECT id, author_id, severity, title, body, target_user_id, recipient_count, created_at
         FROM system_announcements ORDER BY created_at DESC, id DESC LIMIT ?",
    )
    .bind(limit.max(1))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_announcement).collect())
}

pub async fn last_global_at(pool: &SqlitePool) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar::<_, Option<i64>>(
        "SELECT MAX(created_at) FROM system_announcements WHERE target_user_id IS NULL",
    )
    .fetch_one(pool)
    .await
}
