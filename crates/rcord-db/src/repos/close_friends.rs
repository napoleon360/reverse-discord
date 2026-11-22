use super::begin_immediate;
use rcord_proto::ids::UserId;
use rcord_proto::security::ExportedCloseFriend;
use rcord_proto::social::CLOSE_FRIENDS_MAX;
use sqlx::{SqliteConnection, SqlitePool};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddOutcome {
    Added,
    AlreadyClose,
    NotFriend,
    LimitReached,
}

fn owners(rows: Vec<(i64,)>, except: Option<UserId>) -> Vec<UserId> {
    let mut found: Vec<UserId> = rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .filter(|id| Some(*id) != except)
        .collect();
    found.sort();
    found.dedup();
    found
}

pub async fn list(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT friend_id FROM user_close_friends WHERE user_id = ? ORDER BY created_at, friend_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}

pub async fn add(
    pool: &SqlitePool,
    user_id: UserId,
    friend_id: UserId,
    now: i64,
) -> sqlx::Result<AddOutcome> {
    let owner = user_id.as_u64() as i64;
    let friend = friend_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let (mutual,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM relationships
         WHERE kind = 'friend'
           AND ((user_id = ?1 AND target_id = ?2) OR (user_id = ?2 AND target_id = ?1))",
    )
    .bind(owner)
    .bind(friend)
    .fetch_one(&mut *tx)
    .await?;
    if owner == friend || mutual < 2 {
        tx.rollback().await?;
        return Ok(AddOutcome::NotFriend);
    }
    let known = sqlx::query_as::<_, (i64,)>(
        "SELECT 1 FROM user_close_friends WHERE user_id = ? AND friend_id = ?",
    )
    .bind(owner)
    .bind(friend)
    .fetch_optional(&mut *tx)
    .await?;
    if known.is_some() {
        tx.rollback().await?;
        return Ok(AddOutcome::AlreadyClose);
    }
    let (listed,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM user_close_friends WHERE user_id = ?")
            .bind(owner)
            .fetch_one(&mut *tx)
            .await?;
    if listed >= CLOSE_FRIENDS_MAX as i64 {
        tx.rollback().await?;
        return Ok(AddOutcome::LimitReached);
    }
    sqlx::query("INSERT INTO user_close_friends (user_id, friend_id, created_at) VALUES (?, ?, ?)")
        .bind(owner)
        .bind(friend)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(AddOutcome::Added)
}

pub async fn remove(pool: &SqlitePool, user_id: UserId, friend_id: UserId) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM user_close_friends WHERE user_id = ? AND friend_id = ?")
        .bind(user_id.as_u64() as i64)
        .bind(friend_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected() > 0)
}

pub async fn sever(
    connection: &mut SqliteConnection,
    left: UserId,
    right: UserId,
) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "DELETE FROM user_close_friends
         WHERE (user_id = ?1 AND friend_id = ?2) OR (user_id = ?2 AND friend_id = ?1)
         RETURNING user_id",
    )
    .bind(left.as_u64() as i64)
    .bind(right.as_u64() as i64)
    .fetch_all(&mut *connection)
    .await?;
    Ok(owners(rows, None))
}

pub async fn forget_user(
    connection: &mut SqliteConnection,
    user_id: UserId,
) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "DELETE FROM user_close_friends WHERE user_id = ?1 OR friend_id = ?1 RETURNING user_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(&mut *connection)
    .await?;
    Ok(owners(rows, Some(user_id)))
}

pub async fn exported(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<ExportedCloseFriend>> {
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT c.friend_id, u.username, c.created_at
         FROM user_close_friends c JOIN users u ON u.id = c.friend_id
         WHERE c.user_id = ? ORDER BY c.created_at, c.friend_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(friend, username, created_at)| ExportedCloseFriend {
            user_id: UserId::from_u64(friend as u64),
            username,
            created_at,
        })
        .collect())
}
