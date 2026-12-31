use super::close_friends;
use super::users::map_columns;
use super::{begin_immediate, id_list};
use rcord_proto::ids::UserId;
use rcord_proto::rest::User;
use rcord_proto::social::RelationshipKind;
use sqlx::{Sqlite, SqlitePool, Transaction};

pub const MAX_RELATIONSHIPS: i64 = 1000;

type RelationshipRow = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestOutcome {
    Requested,
    Accepted,
    AlreadyPending,
    AlreadyFriends,
    BlockedByCaller,
    Refused,
    LimitReached,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removal {
    pub previous: RelationshipKind,
    pub mirrored: bool,
    pub severed: Vec<UserId>,
    pub alerts_severed: Vec<UserId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blocking {
    pub mirrored: bool,
    pub severed: Vec<UserId>,
    pub alerts_severed: Vec<UserId>,
}

pub fn resolve_request(
    mine: Option<RelationshipKind>,
    theirs: Option<RelationshipKind>,
) -> RequestOutcome {
    match (mine, theirs) {
        (Some(RelationshipKind::Blocked), _) => RequestOutcome::BlockedByCaller,
        (_, Some(RelationshipKind::Blocked)) => RequestOutcome::Refused,
        (Some(RelationshipKind::Friend), _) => RequestOutcome::AlreadyFriends,
        (Some(RelationshipKind::PendingOut), _) => RequestOutcome::AlreadyPending,
        (Some(RelationshipKind::PendingIn), _) => RequestOutcome::Accepted,
        (None, _) => RequestOutcome::Requested,
    }
}

async fn kind_in(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<Option<RelationshipKind>> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT kind FROM relationships WHERE user_id = ? AND target_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(target_id.as_u64() as i64)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.and_then(|(kind,)| RelationshipKind::parse(&kind)))
}

async fn count_in(tx: &mut Transaction<'static, Sqlite>, user_id: UserId) -> sqlx::Result<i64> {
    let (count,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM relationships WHERE user_id = ?")
            .bind(user_id.as_u64() as i64)
            .fetch_one(&mut **tx)
            .await?;
    Ok(count)
}

async fn upsert(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
    target_id: UserId,
    kind: RelationshipKind,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO relationships (user_id, target_id, kind) VALUES (?, ?, ?)
         ON CONFLICT (user_id, target_id) DO UPDATE SET kind = excluded.kind,
             friend_nickname = CASE WHEN excluded.kind = 'friend' THEN friend_nickname ELSE NULL END",
    )
    .bind(user_id.as_u64() as i64)
    .bind(target_id.as_u64() as i64)
    .bind(kind.as_str())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn delete_unblocked_mirror(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<bool> {
    let deleted = sqlx::query(
        "DELETE FROM relationships WHERE user_id = ? AND target_id = ? AND kind <> 'blocked'",
    )
    .bind(target_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .execute(&mut **tx)
    .await?;
    Ok(deleted.rows_affected() > 0)
}

pub async fn request(
    pool: &SqlitePool,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<RequestOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let mine = kind_in(&mut tx, user_id, target_id).await?;
    let theirs = kind_in(&mut tx, target_id, user_id).await?;
    let mut outcome = resolve_request(mine, theirs);
    match outcome {
        RequestOutcome::Accepted => {
            upsert(&mut tx, user_id, target_id, RelationshipKind::Friend).await?;
            upsert(&mut tx, target_id, user_id, RelationshipKind::Friend).await?;
        }
        RequestOutcome::Requested => {
            let full = count_in(&mut tx, user_id).await? >= MAX_RELATIONSHIPS
                || count_in(&mut tx, target_id).await? >= MAX_RELATIONSHIPS;
            if full {
                outcome = RequestOutcome::LimitReached;
            } else {
                upsert(&mut tx, user_id, target_id, RelationshipKind::PendingOut).await?;
                upsert(&mut tx, target_id, user_id, RelationshipKind::PendingIn).await?;
            }
        }
        RequestOutcome::AlreadyPending
        | RequestOutcome::AlreadyFriends
        | RequestOutcome::BlockedByCaller
        | RequestOutcome::Refused
        | RequestOutcome::LimitReached => {}
    }
    tx.commit().await?;
    Ok(outcome)
}

pub async fn accept(pool: &SqlitePool, user_id: UserId, target_id: UserId) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let accepted = sqlx::query(
        "UPDATE relationships SET kind = 'friend'
         WHERE user_id = ? AND target_id = ? AND kind = 'pending_in'",
    )
    .bind(user_id.as_u64() as i64)
    .bind(target_id.as_u64() as i64)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if accepted {
        upsert(&mut tx, target_id, user_id, RelationshipKind::Friend).await?;
        tx.commit().await?;
    } else {
        tx.rollback().await?;
    }
    Ok(accepted)
}

pub async fn remove(
    pool: &SqlitePool,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<Option<Removal>> {
    let mut tx = begin_immediate(pool).await?;
    let Some(previous) = kind_in(&mut tx, user_id, target_id).await? else {
        tx.rollback().await?;
        return Ok(None);
    };
    sqlx::query("DELETE FROM relationships WHERE user_id = ? AND target_id = ?")
        .bind(user_id.as_u64() as i64)
        .bind(target_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    let mirrored = if previous == RelationshipKind::Blocked {
        false
    } else {
        delete_unblocked_mirror(&mut tx, user_id, target_id).await?
    };
    let severed = close_friends::sever(&mut tx, user_id, target_id).await?;
    let alerts_severed = super::online_alerts::sever(&mut tx, user_id, target_id).await?;
    tx.commit().await?;
    Ok(Some(Removal {
        previous,
        mirrored,
        severed,
        alerts_severed,
    }))
}

pub async fn block(
    pool: &SqlitePool,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<Blocking> {
    let mut tx = begin_immediate(pool).await?;
    upsert(&mut tx, user_id, target_id, RelationshipKind::Blocked).await?;
    let mirrored = delete_unblocked_mirror(&mut tx, user_id, target_id).await?;
    let severed = close_friends::sever(&mut tx, user_id, target_id).await?;
    let alerts_severed = super::online_alerts::sever(&mut tx, user_id, target_id).await?;
    tx.commit().await?;
    Ok(Blocking {
        mirrored,
        severed,
        alerts_severed,
    })
}

pub async fn list(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<(User, RelationshipKind)>> {
    let rows = sqlx::query_as::<_, RelationshipRow>(
        "SELECT u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, r.kind
         FROM relationships r
         JOIN users u ON u.id = r.target_id
         WHERE r.user_id = ?
         ORDER BY u.username COLLATE NOCASE",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, username, display_name, avatar, banner, bio, kind)| {
            let user = map_columns((id, username, display_name, avatar, banner, bio));
            RelationshipKind::parse(&kind).map(|kind| (user, kind))
        })
        .collect())
}

pub async fn kind(
    pool: &SqlitePool,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<Option<RelationshipKind>> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT kind FROM relationships WHERE user_id = ? AND target_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(target_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(kind,)| RelationshipKind::parse(&kind)))
}

pub async fn set_nickname(
    pool: &SqlitePool,
    user_id: UserId,
    target_id: UserId,
    nickname: Option<&str>,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE relationships SET friend_nickname = ?
         WHERE user_id = ? AND target_id = ? AND kind = 'friend'",
    )
    .bind(nickname)
    .bind(user_id.as_u64() as i64)
    .bind(target_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn nickname(
    pool: &SqlitePool,
    user_id: UserId,
    target_id: UserId,
) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT friend_nickname FROM relationships
         WHERE user_id = ? AND target_id = ? AND kind = 'friend'",
    )
    .bind(user_id.as_u64() as i64)
    .bind(target_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(nickname,)| nickname))
}

pub async fn nicknames(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<(UserId, String)>> {
    let rows = sqlx::query_as::<_, (i64, String)>(
        "SELECT target_id, friend_nickname FROM relationships
         WHERE user_id = ? AND kind = 'friend' AND friend_nickname IS NOT NULL",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(target, nickname)| (UserId::from_u64(target as u64), nickname))
        .collect())
}

pub async fn friend_ids(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT target_id FROM relationships WHERE user_id = ? AND kind = 'friend'",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect())
}

pub async fn blocked_between(pool: &SqlitePool, left: UserId, right: UserId) -> sqlx::Result<bool> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM relationships
         WHERE kind = 'blocked'
           AND ((user_id = ? AND target_id = ?) OR (user_id = ? AND target_id = ?))
         LIMIT 1",
    )
    .bind(left.as_u64() as i64)
    .bind(right.as_u64() as i64)
    .bind(right.as_u64() as i64)
    .bind(left.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

pub async fn blocking_among(
    pool: &SqlitePool,
    people: &[UserId],
    target: UserId,
) -> sqlx::Result<Vec<UserId>> {
    if people.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT user_id FROM relationships
         WHERE target_id = ? AND kind = 'blocked'
           AND user_id IN (SELECT value FROM json_each(?))",
    )
    .bind(target.as_u64() as i64)
    .bind(super::id_list(people))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|id| UserId::from_u64(id as u64))
        .collect())
}

pub async fn count_friends_among(
    pool: &SqlitePool,
    user_id: UserId,
    candidates: &[UserId],
) -> sqlx::Result<i64> {
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM relationships
         WHERE user_id = ? AND kind = 'friend'
           AND target_id IN (SELECT value FROM json_each(?))",
    )
    .bind(user_id.as_u64() as i64)
    .bind(id_list(candidates))
    .fetch_one(pool)
    .await?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_resolve_from_both_sides_of_the_relationship() {
        use RelationshipKind::{Blocked, Friend, PendingIn, PendingOut};
        assert_eq!(resolve_request(None, None), RequestOutcome::Requested);
        assert_eq!(
            resolve_request(Some(PendingIn), Some(PendingOut)),
            RequestOutcome::Accepted
        );
        assert_eq!(
            resolve_request(Some(PendingOut), Some(PendingIn)),
            RequestOutcome::AlreadyPending
        );
        assert_eq!(
            resolve_request(Some(Friend), Some(Friend)),
            RequestOutcome::AlreadyFriends
        );
        assert_eq!(
            resolve_request(Some(Blocked), None),
            RequestOutcome::BlockedByCaller
        );
        assert_eq!(
            resolve_request(Some(Blocked), Some(Blocked)),
            RequestOutcome::BlockedByCaller
        );
        assert_eq!(
            resolve_request(None, Some(Blocked)),
            RequestOutcome::Refused
        );
    }
}
