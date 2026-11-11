use super::begin_immediate;
use super::users::map_user;
use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::rest::User;
use rcord_proto::social::{DmChannel, DmMessage};
use sqlx::SqlitePool;
use std::collections::HashMap;

const LIST_LIMIT: i64 = 200;

type DmRow = (i64, i32, Option<String>);
type DmMessageRow = (i64, i64, i64, String, i32);
type RecipientRow = (
    i64,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn map_recipient(row: RecipientRow) -> (i64, User) {
    let (dm_id, id, username, display_name, avatar, banner, bio, custom_status) = row;
    let user = map_user((
        id,
        username,
        display_name,
        avatar,
        banner,
        bio,
        custom_status,
    ));
    (dm_id, user)
}

fn map_message(row: DmMessageRow) -> DmMessage {
    let (id, dm_id, author_id, content, edited) = row;
    DmMessage {
        id: MessageId::from_u64(id as u64),
        dm_id: ChannelId::from_u64(dm_id as u64),
        author_id: UserId::from_u64(author_id as u64),
        content,
        edited: edited != 0,
    }
}

pub async fn open_direct(
    pool: &SqlitePool,
    new_id: ChannelId,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<ChannelId> {
    let mut tx = begin_immediate(pool).await?;
    let existing = sqlx::query_as::<_, (i64,)>(
        "SELECT d.id
         FROM dm_channels d
         JOIN dm_recipients a ON a.dm_id = d.id AND a.user_id = ?
         JOIN dm_recipients b ON b.dm_id = d.id AND b.user_id = ?
         WHERE d.is_group = 0
         LIMIT 1",
    )
    .bind(user_id.as_u64() as i64)
    .bind(target_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id,)) = existing {
        tx.rollback().await?;
        return Ok(ChannelId::from_u64(id as u64));
    }
    sqlx::query("INSERT INTO dm_channels (id, is_group) VALUES (?, 0)")
        .bind(new_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    for member in [user_id, target_id] {
        sqlx::query("INSERT INTO dm_recipients (dm_id, user_id) VALUES (?, ?)")
            .bind(new_id.as_u64() as i64)
            .bind(member.as_u64() as i64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(new_id)
}

pub async fn create_group(
    pool: &SqlitePool,
    id: ChannelId,
    name: Option<&str>,
    members: &[UserId],
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("INSERT INTO dm_channels (id, is_group, name) VALUES (?, 1, ?)")
        .bind(id.as_u64() as i64)
        .bind(name)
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
    let row = sqlx::query_as::<_, DmRow>("SELECT id, is_group, name FROM dm_channels WHERE id = ?")
        .bind(dm_id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    let Some((id, is_group, name)) = row else {
        return Ok(None);
    };
    let recipients = sqlx::query_as::<_, RecipientRow>(
        "SELECT r.dm_id, u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status
         FROM dm_recipients r
         JOIN users u ON u.id = r.user_id
         WHERE r.dm_id = ?
         ORDER BY u.username COLLATE NOCASE",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(Some(DmChannel {
        id: ChannelId::from_u64(id as u64),
        is_group: is_group != 0,
        name,
        recipients: recipients
            .into_iter()
            .map(|row| map_recipient(row).1)
            .collect(),
    }))
}

pub async fn list_for_user(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<DmChannel>> {
    let channels = sqlx::query_as::<_, DmRow>(
        "SELECT d.id, d.is_group, d.name
         FROM dm_channels d
         JOIN dm_recipients r ON r.dm_id = d.id
         WHERE r.user_id = ?
         ORDER BY COALESCE((SELECT MAX(m.id) FROM dm_messages m WHERE m.dm_id = d.id), d.id) DESC
         LIMIT ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(LIST_LIMIT)
    .fetch_all(pool)
    .await?;
    let recipients = sqlx::query_as::<_, RecipientRow>(
        "SELECT r.dm_id, u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status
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
    Ok(channels
        .into_iter()
        .map(|(id, is_group, name)| DmChannel {
            id: ChannelId::from_u64(id as u64),
            is_group: is_group != 0,
            name,
            recipients: by_channel.remove(&id).unwrap_or_default(),
        })
        .collect())
}

pub async fn insert_message(pool: &SqlitePool, message: &DmMessage) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (?, ?, ?, ?)")
        .bind(message.id.as_u64() as i64)
        .bind(message.dm_id.as_u64() as i64)
        .bind(message.author_id.as_u64() as i64)
        .bind(&message.content)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn list_before(
    pool: &SqlitePool,
    dm_id: ChannelId,
    before: Option<MessageId>,
    limit: i64,
) -> sqlx::Result<Vec<DmMessage>> {
    let upper = before.map_or(i64::MAX, |id| id.as_u64() as i64);
    let rows = sqlx::query_as::<_, DmMessageRow>(
        "SELECT id, dm_id, author_id, content, edited FROM dm_messages
         WHERE dm_id = ? AND deleted = 0 AND id < ?
         ORDER BY id DESC LIMIT ?",
    )
    .bind(dm_id.as_u64() as i64)
    .bind(upper)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_message).collect())
}
