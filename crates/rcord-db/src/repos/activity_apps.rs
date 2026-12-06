use super::begin_immediate;
use rcord_proto::activity::ActivityApproval;
use rcord_proto::ids::{ApplicationId, Snowflake, UserId};
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityAppRecord {
    pub application_id: ApplicationId,
    pub owner_id: UserId,
    pub name: String,
    pub icon_hash: Option<String>,
    pub bot_user_id: UserId,
    pub entry_url: Option<String>,
    pub description: String,
    pub max_players: u16,
    pub enabled: bool,
    pub approval: ActivityApproval,
    pub approved_url: Option<String>,
    pub reviewed_at: Option<i64>,
}

impl ActivityAppRecord {
    pub fn mountable(&self) -> bool {
        self.enabled
            && self.approval == ActivityApproval::Approved
            && self.entry_url.is_some()
            && self.entry_url == self.approved_url
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityConfig<'a> {
    pub entry_url: Option<&'a str>,
    pub description: &'a str,
    pub max_players: u16,
    pub enabled: bool,
}

type ActivityRow = (
    i64,
    i64,
    String,
    Option<String>,
    i64,
    Option<String>,
    String,
    i64,
    i64,
    String,
    Option<String>,
    Option<i64>,
);

const ACTIVITY_COLUMNS: &str =
    "a.id, a.owner_id, a.name, a.icon_hash, a.bot_user_id, a.activity_entry_url, a.activity_description,
     a.activity_max_players, a.activity_enabled, a.activity_approval, a.activity_approved_url, a.activity_reviewed_at";

const LIVE_OWNER: &str =
    "JOIN users o ON o.id = a.owner_id AND o.is_disabled = 0 AND o.deleted_at IS NULL";

fn map_record(row: ActivityRow) -> ActivityAppRecord {
    let (
        id,
        owner_id,
        name,
        icon_hash,
        bot_user_id,
        entry_url,
        description,
        max_players,
        enabled,
        approval,
        approved_url,
        reviewed_at,
    ) = row;
    ActivityAppRecord {
        application_id: Snowflake::from_u64(id as u64),
        owner_id: Snowflake::from_u64(owner_id as u64),
        name,
        icon_hash,
        bot_user_id: Snowflake::from_u64(bot_user_id as u64),
        entry_url,
        description,
        max_players: u16::try_from(max_players).unwrap_or(1),
        enabled: enabled != 0,
        approval: ActivityApproval::parse(&approval),
        approved_url,
        reviewed_at,
    }
}

pub fn next_approval(
    current: &ActivityAppRecord,
    entry_url: Option<&str>,
    enabled: bool,
) -> ActivityApproval {
    let Some(url) = entry_url else {
        return ActivityApproval::None;
    };
    let same_url = current.entry_url.as_deref() == Some(url);
    let still_approved = current.approval == ActivityApproval::Approved
        && current.approved_url.as_deref() == Some(url);
    if still_approved {
        ActivityApproval::Approved
    } else if !enabled {
        ActivityApproval::None
    } else if same_url && current.enabled && current.approval == ActivityApproval::Rejected {
        ActivityApproval::Rejected
    } else {
        ActivityApproval::Pending
    }
}

pub async fn get(pool: &SqlitePool, id: ApplicationId) -> sqlx::Result<Option<ActivityAppRecord>> {
    let row = sqlx::query_as::<_, ActivityRow>(&format!(
        "SELECT {ACTIVITY_COLUMNS} FROM applications a WHERE a.id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_record))
}

pub async fn configure(
    pool: &SqlitePool,
    id: ApplicationId,
    config: &ActivityConfig<'_>,
) -> sqlx::Result<Option<(ActivityAppRecord, ActivityAppRecord)>> {
    let mut tx = begin_immediate(pool).await?;
    let row = sqlx::query_as::<_, ActivityRow>(&format!(
        "SELECT {ACTIVITY_COLUMNS} FROM applications a WHERE a.id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(before) = row.map(map_record) else {
        return Ok(None);
    };
    let enabled = config.enabled && config.entry_url.is_some();
    let approval = next_approval(&before, config.entry_url, enabled);
    let keeps_review = approval == ActivityApproval::Approved
        || (approval == ActivityApproval::Rejected
            && before.approval == ActivityApproval::Rejected);
    sqlx::query(
        "UPDATE applications SET
             activity_entry_url = ?,
             activity_description = ?,
             activity_max_players = ?,
             activity_enabled = ?,
             activity_approval = ?,
             activity_approved_url = CASE WHEN ? = 'approved' THEN activity_approved_url ELSE NULL END,
             activity_reviewed_by = CASE WHEN ? THEN activity_reviewed_by ELSE NULL END,
             activity_reviewed_at = CASE WHEN ? THEN activity_reviewed_at ELSE NULL END
         WHERE id = ?",
    )
    .bind(config.entry_url)
    .bind(config.description)
    .bind(i64::from(config.max_players))
    .bind(i64::from(enabled))
    .bind(approval.as_str())
    .bind(approval.as_str())
    .bind(keeps_review)
    .bind(keeps_review)
    .bind(id.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    let after = sqlx::query_as::<_, ActivityRow>(&format!(
        "SELECT {ACTIVITY_COLUMNS} FROM applications a WHERE a.id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await
    .map(map_record)?;
    tx.commit().await?;
    Ok(Some((before, after)))
}

pub async fn review(
    pool: &SqlitePool,
    id: ApplicationId,
    approved: bool,
    reviewer: UserId,
    now: i64,
) -> sqlx::Result<Option<ActivityAppRecord>> {
    let mut tx = begin_immediate(pool).await?;
    let decision = if approved {
        ActivityApproval::Approved
    } else {
        ActivityApproval::Rejected
    };
    let updated = sqlx::query(
        "UPDATE applications SET
             activity_approval = ?,
             activity_approved_url = CASE WHEN ? THEN activity_entry_url ELSE NULL END,
             activity_reviewed_by = ?,
             activity_reviewed_at = ?
         WHERE id = ? AND activity_entry_url IS NOT NULL AND activity_enabled = 1",
    )
    .bind(decision.as_str())
    .bind(approved)
    .bind(reviewer.as_u64() as i64)
    .bind(now)
    .bind(id.as_u64() as i64)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Ok(None);
    }
    let after = sqlx::query_as::<_, ActivityRow>(&format!(
        "SELECT {ACTIVITY_COLUMNS} FROM applications a WHERE a.id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await
    .map(map_record)?;
    tx.commit().await?;
    Ok(Some(after))
}

pub async fn mountable(pool: &SqlitePool, limit: i64) -> sqlx::Result<Vec<ActivityAppRecord>> {
    let rows = sqlx::query_as::<_, ActivityRow>(&format!(
        "SELECT {ACTIVITY_COLUMNS} FROM applications a {LIVE_OWNER}
         WHERE a.activity_enabled = 1 AND a.activity_approval = 'approved'
           AND a.activity_entry_url IS NOT NULL AND a.activity_entry_url = a.activity_approved_url
         ORDER BY a.activity_reviewed_at, a.id
         LIMIT ?"
    ))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_record).collect())
}

pub async fn reviewable(pool: &SqlitePool, limit: i64) -> sqlx::Result<Vec<ActivityAppRecord>> {
    let rows = sqlx::query_as::<_, ActivityRow>(&format!(
        "SELECT {ACTIVITY_COLUMNS} FROM applications a {LIVE_OWNER}
         WHERE a.activity_entry_url IS NOT NULL AND a.activity_approval <> 'none'
         ORDER BY CASE a.activity_approval WHEN 'pending' THEN 0 WHEN 'approved' THEN 1 ELSE 2 END, a.name, a.id
         LIMIT ?"
    ))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_record).collect())
}
