use super::begin_immediate;
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::rest::User;
use rcord_proto::safety::{
    FamilyLink, FamilyNewcomer, FamilyOverview, FamilyRole, FamilySetting, FamilySettingChange,
    FAMILY_LIST_MAX, FAMILY_PARENTS_MAX, FAMILY_REQUEST_TTL_SECS, FAMILY_WINDOW_DAYS,
    FAMILY_YOUTHS_MAX,
};
use sqlx::{Sqlite, SqliteExecutor, SqlitePool, Transaction};

const DAY_SECS: i64 = 86_400;
const WINDOW_SECS: i64 = FAMILY_WINDOW_DAYS as i64 * DAY_SECS;

const ELIGIBLE: &str = "SELECT 1 FROM users u
    WHERE u.id = ? AND u.is_bot = 0 AND u.is_system = 0 AND u.is_disabled = 0 AND u.deleted_at IS NULL";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Free,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joined {
    Requested {
        link_id: Snowflake,
        youth_id: UserId,
    },
    ParentRefused,
    CodeRefused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accepted {
    Linked { parent_id: UserId },
    Refused,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub link_id: Snowflake,
    pub parent_id: UserId,
    pub youth_id: UserId,
    pub active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    Friend(UserId),
    Guild(Snowflake),
    VoiceCall,
    Setting(FamilySetting),
}

fn raw(id: Snowflake) -> i64 {
    id.as_u64() as i64
}

fn day_start(now: i64) -> i64 {
    now - now.rem_euclid(DAY_SECS)
}

fn window_start(now: i64) -> i64 {
    day_start(now) - WINDOW_SECS
}

fn pair((id, parent, youth, active): (i64, i64, i64, bool)) -> Pair {
    Pair {
        link_id: Snowflake::from_u64(id as u64),
        parent_id: UserId::from_u64(parent as u64),
        youth_id: UserId::from_u64(youth as u64),
        active,
    }
}

async fn eligible<'c>(executor: impl SqliteExecutor<'c>, user_id: UserId) -> sqlx::Result<bool> {
    Ok(sqlx::query_scalar::<_, i64>(ELIGIBLE)
        .bind(raw(user_id))
        .fetch_optional(executor)
        .await?
        .is_some())
}

async fn youth_standing(
    tx: &mut Transaction<'static, Sqlite>,
    youth: UserId,
) -> sqlx::Result<Standing> {
    if !eligible(&mut **tx, youth).await? {
        return Ok(Standing::Refused);
    }
    let (as_parent, parents) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT (SELECT COUNT(*) FROM family_links WHERE parent_id = ?1),
                (SELECT COUNT(*) FROM family_links WHERE youth_id = ?1)",
    )
    .bind(raw(youth))
    .fetch_one(&mut **tx)
    .await?;
    Ok(if as_parent == 0 && parents < FAMILY_PARENTS_MAX {
        Standing::Free
    } else {
        Standing::Refused
    })
}

async fn parent_standing(
    tx: &mut Transaction<'static, Sqlite>,
    parent: UserId,
) -> sqlx::Result<Standing> {
    if !eligible(&mut **tx, parent).await? {
        return Ok(Standing::Refused);
    }
    let (as_youth, youths, protected) = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT (SELECT COUNT(*) FROM family_links WHERE youth_id = ?1),
                (SELECT COUNT(*) FROM family_links WHERE parent_id = ?1),
                (SELECT COUNT(*) FROM account_safety WHERE user_id = ?1 AND protected = 1)",
    )
    .bind(raw(parent))
    .fetch_one(&mut **tx)
    .await?;
    Ok(
        if as_youth == 0 && youths < FAMILY_YOUTHS_MAX && protected == 0 {
            Standing::Free
        } else {
            Standing::Refused
        },
    )
}

pub async fn issue_code(
    pool: &SqlitePool,
    youth: UserId,
    code_hash: &str,
    now: i64,
    expires_at: i64,
) -> sqlx::Result<Standing> {
    let mut tx = begin_immediate(pool).await?;
    drop_stale(&mut tx, now).await?;
    let standing = youth_standing(&mut tx, youth).await?;
    if standing == Standing::Free {
        sqlx::query(
            "INSERT INTO family_codes (youth_id, code_hash, expires_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (youth_id) DO UPDATE SET
                 code_hash = excluded.code_hash, expires_at = excluded.expires_at",
        )
        .bind(raw(youth))
        .bind(code_hash)
        .bind(expires_at)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(standing)
}

pub async fn cancel_code<'c>(
    executor: impl SqliteExecutor<'c>,
    youth: UserId,
) -> sqlx::Result<bool> {
    let dropped = sqlx::query("DELETE FROM family_codes WHERE youth_id = ?")
        .bind(raw(youth))
        .execute(executor)
        .await?;
    Ok(dropped.rows_affected() == 1)
}

pub async fn join(
    pool: &SqlitePool,
    parent: UserId,
    code_hash: &str,
    link_id: Snowflake,
    now: i64,
) -> sqlx::Result<Joined> {
    let mut tx = begin_immediate(pool).await?;
    drop_stale(&mut tx, now).await?;
    if parent_standing(&mut tx, parent).await? == Standing::Refused {
        tx.commit().await?;
        return Ok(Joined::ParentRefused);
    }
    let named = sqlx::query_scalar::<_, i64>(
        "DELETE FROM family_codes WHERE code_hash = ?1 AND expires_at > ?2 RETURNING youth_id",
    )
    .bind(code_hash)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?
    .map(|youth| UserId::from_u64(youth as u64));
    let joined = match named {
        Some(youth_id)
            if youth_id != parent && youth_standing(&mut tx, youth_id).await? == Standing::Free =>
        {
            let created = sqlx::query(
                "INSERT INTO family_links (id, parent_id, youth_id, created_at) VALUES (?, ?, ?, ?)
                 ON CONFLICT (parent_id, youth_id) DO NOTHING",
            )
            .bind(raw(link_id))
            .bind(raw(parent))
            .bind(raw(youth_id))
            .bind(now)
            .execute(&mut *tx)
            .await?;
            if created.rows_affected() == 1 {
                Joined::Requested { link_id, youth_id }
            } else {
                Joined::CodeRefused
            }
        }
        _ => Joined::CodeRefused,
    };
    tx.commit().await?;
    Ok(joined)
}

pub async fn accept(
    pool: &SqlitePool,
    youth: UserId,
    link_id: Snowflake,
    now: i64,
) -> sqlx::Result<Accepted> {
    let mut tx = begin_immediate(pool).await?;
    let waiting = sqlx::query_scalar::<_, i64>(
        "SELECT parent_id FROM family_links
         WHERE id = ?1 AND youth_id = ?2 AND accepted_at IS NULL AND created_at > ?3",
    )
    .bind(raw(link_id))
    .bind(raw(youth))
    .bind(now - FAMILY_REQUEST_TTL_SECS)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(parent) = waiting else {
        tx.rollback().await?;
        return Ok(Accepted::Unknown);
    };
    let parent_id = UserId::from_u64(parent as u64);
    let sound = sqlx::query_scalar::<_, bool>(
        "SELECT NOT EXISTS (SELECT 1 FROM account_safety WHERE user_id = ?1 AND protected = 1)
            AND NOT EXISTS (SELECT 1 FROM family_links WHERE youth_id = ?1)
            AND NOT EXISTS (SELECT 1 FROM family_links WHERE parent_id = ?2)",
    )
    .bind(parent)
    .bind(raw(youth))
    .fetch_one(&mut *tx)
    .await?;
    if !sound || !eligible(&mut *tx, parent_id).await? || !eligible(&mut *tx, youth).await? {
        sqlx::query("DELETE FROM family_links WHERE id = ?")
            .bind(raw(link_id))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Accepted::Refused);
    }
    sqlx::query("UPDATE family_links SET accepted_at = ? WHERE id = ?")
        .bind(now)
        .bind(raw(link_id))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Accepted::Linked { parent_id })
}

pub async fn end(
    pool: &SqlitePool,
    member: UserId,
    link_id: Snowflake,
) -> sqlx::Result<Option<Pair>> {
    let row = sqlx::query_as::<_, (i64, i64, i64, bool)>(
        "DELETE FROM family_links WHERE id = ?1 AND (parent_id = ?2 OR youth_id = ?2)
         RETURNING id, parent_id, youth_id, accepted_at IS NOT NULL",
    )
    .bind(raw(link_id))
    .bind(raw(member))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(pair))
}

pub async fn end_all<'c>(
    executor: impl SqliteExecutor<'c>,
    user_id: UserId,
) -> sqlx::Result<Vec<Pair>> {
    let rows = sqlx::query_as::<_, (i64, i64, i64, bool)>(
        "DELETE FROM family_links WHERE parent_id = ?1 OR youth_id = ?1
         RETURNING id, parent_id, youth_id, accepted_at IS NOT NULL",
    )
    .bind(raw(user_id))
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(pair).collect())
}

pub async fn set_locked(
    pool: &SqlitePool,
    parent: UserId,
    link_id: Snowflake,
    locked: bool,
) -> sqlx::Result<Option<Pair>> {
    let row = sqlx::query_as::<_, (i64, i64, i64, bool)>(
        "UPDATE family_links SET locked = ?3
         WHERE id = ?1 AND parent_id = ?2 AND accepted_at IS NOT NULL
           AND (?3 = 0 OR EXISTS (SELECT 1 FROM account_safety s
                                  WHERE s.user_id = family_links.youth_id AND s.protected = 1))
         RETURNING id, parent_id, youth_id, 1",
    )
    .bind(raw(link_id))
    .bind(raw(parent))
    .bind(locked)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(pair))
}

pub async fn active(
    pool: &SqlitePool,
    member: UserId,
    link_id: Snowflake,
) -> sqlx::Result<Option<Pair>> {
    let row = sqlx::query_as::<_, (i64, i64, i64, bool)>(
        "SELECT id, parent_id, youth_id, 1 FROM family_links
         WHERE id = ?1 AND accepted_at IS NOT NULL AND (parent_id = ?2 OR youth_id = ?2)",
    )
    .bind(raw(link_id))
    .bind(raw(member))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(pair))
}

pub async fn links(pool: &SqlitePool, user_id: UserId, now: i64) -> sqlx::Result<Vec<FamilyLink>> {
    type Row = (
        i64,
        bool,
        i64,
        Option<i64>,
        bool,
        i64,
        String,
        Option<String>,
        Option<String>,
    );
    let rows = sqlx::query_as::<_, Row>(
        "SELECT l.id, l.parent_id = ?1, l.created_at, l.accepted_at, l.locked,
                u.id, u.username, u.display_name, u.avatar_path
         FROM family_links l
         JOIN users u ON u.id = CASE WHEN l.parent_id = ?1 THEN l.youth_id ELSE l.parent_id END
         WHERE (l.parent_id = ?1 OR l.youth_id = ?1)
           AND (l.accepted_at IS NOT NULL OR l.created_at > ?2)
         ORDER BY l.created_at, l.id",
    )
    .bind(raw(user_id))
    .bind(now - FAMILY_REQUEST_TTL_SECS)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, parent, created_at, accepted_at, locked, other, username, name, avatar)| {
                FamilyLink {
                    id: Snowflake::from_u64(id as u64),
                    role: if parent {
                        FamilyRole::Parent
                    } else {
                        FamilyRole::Youth
                    },
                    other: User {
                        display_name: name,
                        avatar_url: avatar,
                        ..User::named(UserId::from_u64(other as u64), username)
                    },
                    created_at,
                    accepted_at,
                    locked,
                }
            },
        )
        .collect())
}

pub async fn record(
    pool: &SqlitePool,
    youth: UserId,
    moment: Moment,
    now: i64,
) -> sqlx::Result<bool> {
    let (kind, subject, setting) = match moment {
        Moment::Friend(friend) => ("friend", Some(raw(friend)), None),
        Moment::Guild(guild) => ("guild", Some(raw(guild)), None),
        Moment::VoiceCall => ("voice_call", None, None),
        Moment::Setting(setting) => ("setting", None, Some(setting.as_str())),
    };
    let recorded = sqlx::query(
        "INSERT INTO family_events (link_id, kind, subject_id, setting, happened_at)
         SELECT id, ?2, ?3, ?4, ?5 FROM family_links
         WHERE youth_id = ?1 AND accepted_at IS NOT NULL",
    )
    .bind(raw(youth))
    .bind(kind)
    .bind(subject)
    .bind(setting)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(recorded.rows_affected() > 0)
}

pub async fn call_became_video(pool: &SqlitePool, youth: UserId, now: i64) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE family_events SET kind = 'video_call'
         WHERE kind = 'voice_call' AND id IN (
             SELECT MAX(e.id) FROM family_events e
             JOIN family_links l ON l.id = e.link_id
             WHERE l.youth_id = ? AND e.kind IN ('voice_call', 'video_call')
               AND e.happened_at >= ?
             GROUP BY e.link_id)",
    )
    .bind(raw(youth))
    .bind(day_start(now))
    .execute(pool)
    .await?;
    Ok(changed.rows_affected() > 0)
}

async fn newcomers(
    pool: &SqlitePool,
    link_id: Snowflake,
    kind: &str,
    names: &str,
    since: i64,
) -> sqlx::Result<Vec<FamilyNewcomer>> {
    let rows = sqlx::query_as::<_, (String, String)>(&format!(
        "SELECT n.name, date(MAX(e.happened_at), 'unixepoch') AS day FROM family_events e
         JOIN ({names}) n ON n.id = e.subject_id
         WHERE e.link_id = ? AND e.kind = ? AND e.happened_at >= ?
         GROUP BY e.subject_id ORDER BY day DESC, n.name, e.subject_id LIMIT ?"
    ))
    .bind(raw(link_id))
    .bind(kind)
    .bind(since)
    .bind(FAMILY_LIST_MAX)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(name, day)| FamilyNewcomer { name, day })
        .collect())
}

pub async fn overview(
    pool: &SqlitePool,
    link_id: Snowflake,
    now: i64,
) -> sqlx::Result<Option<FamilyOverview>> {
    let held = sqlx::query_as::<_, (i64, i64, bool, bool)>(
        "SELECT l.youth_id, l.accepted_at, l.locked, COALESCE(s.protected, 0)
         FROM family_links l LEFT JOIN account_safety s ON s.user_id = l.youth_id
         WHERE l.id = ? AND l.accepted_at IS NOT NULL",
    )
    .bind(raw(link_id))
    .fetch_optional(pool)
    .await?;
    let Some((youth, accepted_at, locked, protected)) = held else {
        return Ok(None);
    };
    let since = window_start(now);
    let new_friends = newcomers(
        pool,
        link_id,
        "friend",
        "SELECT id, COALESCE(NULLIF(display_name, ''), username) AS name FROM users
         WHERE deleted_at IS NULL",
        since,
    )
    .await?;
    let new_guilds =
        newcomers(pool, link_id, "guild", "SELECT id, name FROM guilds", since).await?;
    let (voice, video) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COUNT(CASE WHEN kind = 'voice_call' THEN 1 END),
                COUNT(CASE WHEN kind = 'video_call' THEN 1 END)
         FROM family_events WHERE link_id = ? AND happened_at >= ? AND happened_at < ?",
    )
    .bind(raw(link_id))
    .bind(since)
    .bind(day_start(now))
    .fetch_one(pool)
    .await?;
    let changes = sqlx::query_as::<_, (String, String)>(
        "SELECT setting, date(happened_at, 'unixepoch') AS day FROM family_events
         WHERE link_id = ? AND kind = 'setting' AND happened_at >= ?
         ORDER BY day DESC, setting LIMIT ?",
    )
    .bind(raw(link_id))
    .bind(since)
    .bind(FAMILY_LIST_MAX)
    .fetch_all(pool)
    .await?;
    Ok(Some(FamilyOverview {
        link_id,
        youth_id: UserId::from_u64(youth as u64),
        accepted_at,
        days: FAMILY_WINDOW_DAYS,
        protected,
        locked,
        new_friends,
        new_guilds,
        voice_calls: u32::try_from(voice).unwrap_or(u32::MAX),
        video_calls: u32::try_from(video).unwrap_or(u32::MAX),
        setting_changes: changes
            .into_iter()
            .filter_map(|(setting, day)| {
                Some(FamilySettingChange {
                    setting: FamilySetting::parse(&setting)?,
                    day,
                })
            })
            .collect(),
    }))
}

async fn drop_stale(tx: &mut Transaction<'static, Sqlite>, now: i64) -> sqlx::Result<()> {
    for (statement, limit) in [
        ("DELETE FROM family_codes WHERE expires_at <= ?", now),
        (
            "DELETE FROM family_links WHERE accepted_at IS NULL AND created_at <= ?",
            now - FAMILY_REQUEST_TTL_SECS,
        ),
        (
            "DELETE FROM family_events WHERE happened_at < ?",
            window_start(now),
        ),
    ] {
        sqlx::query(statement)
            .bind(limit)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub async fn purge(pool: &SqlitePool, now: i64) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    drop_stale(&mut tx, now).await?;
    tx.commit().await
}
