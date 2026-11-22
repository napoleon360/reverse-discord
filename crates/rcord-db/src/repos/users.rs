use rcord_proto::gateway::PresenceStatus;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::rest::User;
use rcord_proto::social::{MutualGuild, UpdateProfileRequest};
use sqlx::SqlitePool;

pub const MUTUAL_FRIENDS_MAX: i64 = 100;

pub(crate) type UserRow = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

type CredentialRow = (
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

pub(crate) fn map_user(row: UserRow) -> User {
    let (id, username, display_name, avatar_url, banner_url, bio, custom_status) = row;
    User {
        id: UserId::from_u64(id as u64),
        username,
        display_name,
        avatar_url,
        banner_url,
        bio,
        custom_status,
    }
}

pub async fn insert(
    pool: &SqlitePool,
    id: UserId,
    username: &str,
    password_hash: &str,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (?, ?, ?)")
        .bind(id.as_u64() as i64)
        .bind(username)
        .bind(password_hash)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn find_by_username(
    pool: &SqlitePool,
    username: &str,
) -> sqlx::Result<Option<(User, String)>> {
    let row = sqlx::query_as::<_, CredentialRow>(
        "SELECT id, username, password_hash, display_name, avatar_path, banner_path, bio, custom_status
         FROM users WHERE username = ? COLLATE NOCASE",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(
        |(id, username, hash, display_name, avatar_url, banner_url, bio, custom_status)| {
            let user = map_user((
                id,
                username,
                display_name,
                avatar_url,
                banner_url,
                bio,
                custom_status,
            ));
            (user, hash)
        },
    ))
}

pub async fn find_by_id(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<User>> {
    let row = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, display_name, avatar_path, banner_path, bio, custom_status
         FROM users WHERE id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_user))
}

pub async fn password_hash(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT password_hash FROM users WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(hash,)| hash))
}

pub async fn set_password_hash(
    pool: &SqlitePool,
    id: UserId,
    password_hash: &str,
) -> sqlx::Result<bool> {
    let updated =
        sqlx::query("UPDATE users SET password_hash = ? WHERE id = ? AND deleted_at IS NULL")
            .bind(password_hash)
            .bind(id.as_u64() as i64)
            .execute(pool)
            .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn presence_status(pool: &SqlitePool, id: UserId) -> sqlx::Result<PresenceStatus> {
    let row = sqlx::query_as::<_, (String,)>("SELECT presence_status FROM users WHERE id = ?")
        .bind(id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(row
        .and_then(|(raw,)| PresenceStatus::parse(&raw))
        .unwrap_or_default())
}

pub async fn set_presence_status(
    pool: &SqlitePool,
    id: UserId,
    status: PresenceStatus,
) -> sqlx::Result<bool> {
    let updated =
        sqlx::query("UPDATE users SET presence_status = ? WHERE id = ? AND deleted_at IS NULL")
            .bind(status.as_str())
            .bind(id.as_u64() as i64)
            .execute(pool)
            .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn avatar_path(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (Option<String>,)>("SELECT avatar_path FROM users WHERE id = ?")
        .bind(id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(row.and_then(|(path,)| path))
}

pub async fn banner_path(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (Option<String>,)>("SELECT banner_path FROM users WHERE id = ?")
        .bind(id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(row.and_then(|(path,)| path))
}

pub async fn update_profile(
    pool: &SqlitePool,
    id: UserId,
    update: &UpdateProfileRequest,
) -> sqlx::Result<Option<User>> {
    let row = sqlx::query_as::<_, UserRow>(
        "UPDATE users SET
             display_name = CASE WHEN ? THEN ? ELSE display_name END,
             avatar_path = CASE WHEN ? THEN ? ELSE avatar_path END,
             banner_path = CASE WHEN ? THEN ? ELSE banner_path END,
             bio = CASE WHEN ? THEN ? ELSE bio END,
             custom_status = CASE WHEN ? THEN ? ELSE custom_status END
         WHERE id = ?
         RETURNING id, username, display_name, avatar_path, banner_path, bio, custom_status",
    )
    .bind(update.display_name.is_some())
    .bind(update.display_name.clone().flatten())
    .bind(update.avatar_url.is_some())
    .bind(update.avatar_url.clone().flatten())
    .bind(update.banner_url.is_some())
    .bind(update.banner_url.clone().flatten())
    .bind(update.bio.is_some())
    .bind(update.bio.clone().flatten())
    .bind(update.custom_status.is_some())
    .bind(update.custom_status.clone().flatten())
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_user))
}

pub async fn profile_visible(
    pool: &SqlitePool,
    viewer: UserId,
    target: UserId,
) -> sqlx::Result<bool> {
    let viewer = viewer.as_u64() as i64;
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT 1 FROM users t
         WHERE t.id = ?1
           AND (t.id = ?2
                OR t.deleted_at IS NOT NULL
                OR EXISTS (SELECT 1 FROM relationships r
                           WHERE r.user_id = ?2 AND r.target_id = t.id AND r.kind = 'friend')
                OR EXISTS (SELECT 1 FROM guild_members a
                           JOIN guild_members b ON b.guild_id = a.guild_id
                           WHERE a.user_id = ?2 AND b.user_id = t.id))",
    )
    .bind(target.as_u64() as i64)
    .bind(viewer)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

pub async fn mutual_guilds(
    pool: &SqlitePool,
    viewer: UserId,
    target: UserId,
) -> sqlx::Result<Vec<MutualGuild>> {
    let rows = sqlx::query_as::<_, (i64, String, Option<String>)>(
        "SELECT g.id, g.name, g.icon_path
         FROM guilds g
         JOIN guild_members a ON a.guild_id = g.id AND a.user_id = ?
         JOIN guild_members b ON b.guild_id = g.id AND b.user_id = ?
         ORDER BY g.name COLLATE NOCASE, g.id",
    )
    .bind(viewer.as_u64() as i64)
    .bind(target.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, icon_url)| MutualGuild {
            id: GuildId::from_u64(id as u64),
            name,
            icon_url,
        })
        .collect())
}

pub async fn mutual_friends(
    pool: &SqlitePool,
    viewer: UserId,
    target: UserId,
) -> sqlx::Result<Vec<User>> {
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status
         FROM relationships mine
         JOIN relationships theirs
           ON theirs.target_id = mine.target_id AND theirs.user_id = ? AND theirs.kind = 'friend'
         JOIN users u ON u.id = mine.target_id
         WHERE mine.user_id = ? AND mine.kind = 'friend' AND u.deleted_at IS NULL
         ORDER BY u.username COLLATE NOCASE
         LIMIT ?",
    )
    .bind(target.as_u64() as i64)
    .bind(viewer.as_u64() as i64)
    .bind(MUTUAL_FRIENDS_MAX)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_user).collect())
}

pub async fn authored_channels(
    pool: &SqlitePool,
    viewer: UserId,
    author: UserId,
    limit: i64,
) -> sqlx::Result<Vec<(GuildId, ChannelId)>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT DISTINCT c.guild_id, m.channel_id
         FROM messages m
         JOIN channels c ON c.id = m.channel_id
         JOIN guild_members gm ON gm.guild_id = c.guild_id AND gm.user_id = ?
         WHERE m.author_id = ? AND m.deleted = 0
         LIMIT ?",
    )
    .bind(viewer.as_u64() as i64)
    .bind(author.as_u64() as i64)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild, channel)| {
            (
                GuildId::from_u64(guild as u64),
                ChannelId::from_u64(channel as u64),
            )
        })
        .collect())
}

pub async fn created_within(pool: &SqlitePool, seconds: i64) -> sqlx::Result<i64> {
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM users WHERE created_at > datetime('now', ?)",
    )
    .bind(format!("-{} seconds", seconds.max(0)))
    .fetch_one(pool)
    .await?;
    Ok(count)
}
