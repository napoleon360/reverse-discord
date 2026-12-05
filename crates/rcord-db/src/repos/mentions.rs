use super::id_list;
use super::users::{map_columns, map_user, UserRow};
use rcord_proto::ids::{GuildId, MessageId, RoleId, UserId};
use rcord_proto::rest::{Message, User};
use rcord_proto::social::DmMessage;
use sqlx::SqlitePool;
use std::collections::HashMap;

type MentionRow = (
    i64,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn map_mention(row: MentionRow) -> (MessageId, User) {
    let (message_id, id, username, display_name, avatar, banner, bio, custom_status) = row;
    let user = map_columns((
        id,
        username,
        display_name,
        avatar,
        banner,
        bio,
        custom_status,
    ));
    (MessageId::from_u64(message_id as u64), user)
}

async fn mentioned_users(
    pool: &SqlitePool,
    table: &str,
    message_ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, Vec<User>>> {
    let mut grouped: HashMap<MessageId, Vec<User>> = HashMap::new();
    if message_ids.is_empty() {
        return Ok(grouped);
    }
    let rows = sqlx::query_as::<_, MentionRow>(&format!(
        "SELECT x.message_id, u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status
         FROM {table} x
         JOIN users u ON u.id = x.user_id
         WHERE x.message_id IN (SELECT value FROM json_each(?))
         ORDER BY x.message_id, u.id"
    ))
    .bind(id_list(message_ids))
    .fetch_all(pool)
    .await?;
    for (message_id, user) in rows.into_iter().map(map_mention) {
        grouped.entry(message_id).or_default().push(user);
    }
    Ok(grouped)
}

pub async fn attach(pool: &SqlitePool, messages: &mut [Message]) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = messages.iter().map(|message| message.id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let mut users = mentioned_users(pool, "message_mentions", &ids).await?;
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT message_id, role_id FROM message_role_mentions
         WHERE message_id IN (SELECT value FROM json_each(?))
         ORDER BY message_id, role_id",
    )
    .bind(id_list(&ids))
    .fetch_all(pool)
    .await?;
    let mut roles: HashMap<MessageId, Vec<RoleId>> = HashMap::new();
    for (message_id, role_id) in rows {
        roles
            .entry(MessageId::from_u64(message_id as u64))
            .or_default()
            .push(RoleId::from_u64(role_id as u64));
    }
    for message in messages {
        message.mentions = users.remove(&message.id).unwrap_or_default();
        message.mention_roles = roles.remove(&message.id).unwrap_or_default();
    }
    Ok(())
}

pub async fn attach_dm(pool: &SqlitePool, messages: &mut [DmMessage]) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = messages.iter().map(|message| message.id).collect();
    let mut users = mentioned_users(pool, "dm_message_mentions", &ids).await?;
    for message in messages {
        message.mentions = users.remove(&message.id).unwrap_or_default();
    }
    Ok(())
}

pub async fn members_named(
    pool: &SqlitePool,
    guild_id: GuildId,
    names: &[String],
) -> sqlx::Result<Vec<User>> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let listed = serde_json::to_string(names).unwrap_or_else(|_| "[]".to_string());
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status, u.is_bot + 2 * u.is_official, u.is_system
         FROM guild_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.guild_id = ?
           AND u.username COLLATE NOCASE IN (SELECT value FROM json_each(?))
         ORDER BY u.id",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(listed)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_user).collect())
}

pub async fn members_among(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_ids: &[UserId],
) -> sqlx::Result<Vec<User>> {
    if user_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status, u.is_bot + 2 * u.is_official, u.is_system
         FROM guild_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.guild_id = ? AND u.id IN (SELECT value FROM json_each(?))
         ORDER BY u.id",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(id_list(user_ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_user).collect())
}

pub async fn role_holders(
    pool: &SqlitePool,
    guild_id: GuildId,
    role_ids: &[RoleId],
) -> sqlx::Result<Vec<UserId>> {
    if role_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT DISTINCT user_id FROM member_roles
         WHERE guild_id = ? AND role_id IN (SELECT value FROM json_each(?))
         ORDER BY user_id",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(id_list(role_ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}

pub async fn member_ids(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM guild_members WHERE guild_id = ? ORDER BY user_id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}
