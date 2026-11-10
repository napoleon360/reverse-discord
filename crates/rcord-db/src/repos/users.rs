use rcord_proto::ids::UserId;
use rcord_proto::rest::User;
use sqlx::SqlitePool;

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
    let row = sqlx::query_as::<_, (i64, String, String, Option<String>, Option<String>)>(
        "SELECT id, username, password_hash, display_name, avatar_path FROM users WHERE username = ? COLLATE NOCASE",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|(id, username, hash, display_name, avatar)| {
        (
            User {
                id: UserId::from_u64(id as u64),
                username,
                display_name,
                avatar_url: avatar,
            },
            hash,
        )
    }))
}

pub async fn find_by_id(pool: &SqlitePool, id: UserId) -> sqlx::Result<Option<User>> {
    let row = sqlx::query_as::<_, (i64, String, Option<String>, Option<String>)>(
        "SELECT id, username, display_name, avatar_path FROM users WHERE id = ?",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|(id, username, display_name, avatar)| User {
        id: UserId::from_u64(id as u64),
        username,
        display_name,
        avatar_url: avatar,
    }))
}
