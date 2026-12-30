use super::begin_immediate;
use rcord_proto::admission::{
    ApplicationAnswer, ApplicationQuestion, ApplicationSource, ApplicationStatus,
    ExportedApplication, MemberApplication, OwnApplication, PublicPerson, UpdateAdmissionRequest,
    APPLICATIONS_PAGE_MAX, APPLICATIONS_PENDING_MAX, APPLICATION_COOLDOWN_SECS,
    APPLICATION_KEEP_DAYS, APPLICATION_WAIT_DAYS, OWN_APPLICATIONS_PENDING_MAX,
};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use sqlx::{Sqlite, SqliteConnection, SqlitePool, Transaction};
use std::collections::HashMap;

const DAY_SECS: i64 = 86_400;
const APPLICATION_REQUIRED_MARK: &str = "application_required";
const STATUS_EXPIRED: &str = "expired";
const WITHOUT_LIMIT: i64 = -1;
const OWN_COLUMNS: &str = "p.id, p.guild_id, g.name, g.icon_path, p.status, p.note, p.created_at, p.expires_at, p.decided_at, p.answers_json";
const TEAM_COLUMNS: &str =
    "p.id, p.user_id, p.status, p.source, p.answers_json, p.reviewer_id, p.note, p.contacted_by, p.contacted_at, p.created_at, p.expires_at, p.decided_at";

type OwnRow = (
    i64,
    i64,
    String,
    Option<String>,
    String,
    String,
    i64,
    i64,
    Option<i64>,
    String,
);

type TeamRow = (
    i64,
    i64,
    String,
    String,
    String,
    Option<i64>,
    String,
    Option<i64>,
    Option<i64>,
    i64,
    i64,
    Option<i64>,
);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredAdmission {
    pub applications: bool,
    pub questions: Vec<ApplicationQuestion>,
    pub updated_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Joined,
    Already,
    ApplicationRequired,
    Banned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Submission {
    Sent,
    Waiting,
    Member,
    NotRequired,
    Cooldown(i64),
    Full,
    TooMany,
    DoorClosed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Approved(UserId),
    Rejected(UserId),
    AlreadyMember(UserId),
    Settled,
    Unknown,
    Unavailable,
}

#[derive(Clone, Debug)]
pub struct NewApplication<'a> {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub user_id: UserId,
    pub source: ApplicationSource,
    pub code: Option<&'a str>,
    pub answers: &'a [ApplicationAnswer],
    pub now: i64,
}

fn questions_of(raw: &str) -> Vec<ApplicationQuestion> {
    serde_json::from_str(raw).unwrap_or_default()
}

fn answers_of(raw: &str) -> Vec<ApplicationAnswer> {
    serde_json::from_str(raw).unwrap_or_default()
}

fn status_at(raw: &str, expires_at: i64, now: i64) -> ApplicationStatus {
    match ApplicationStatus::parse(raw).unwrap_or_default() {
        ApplicationStatus::Pending if expires_at <= now => ApplicationStatus::Expired,
        status => status,
    }
}

fn map_own(row: OwnRow, now: i64) -> OwnApplication {
    let (id, guild_id, name, icon, status, note, created_at, expires_at, decided_at, answers) = row;
    let status = status_at(&status, expires_at, now);
    OwnApplication {
        id: Snowflake::from_u64(id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        guild_name: name,
        guild_icon_url: icon,
        status,
        note,
        created_at,
        expires_at,
        decided_at,
        reapply_at: decided_at
            .filter(|_| status == ApplicationStatus::Rejected)
            .map(|at| at.saturating_add(APPLICATION_COOLDOWN_SECS))
            .filter(|at| *at > now),
        answers: if status == ApplicationStatus::Expired {
            Vec::new()
        } else {
            answers_of(&answers)
        },
    }
}

fn wants_an_application(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|refusal| refusal.message().contains(APPLICATION_REQUIRED_MARK))
}

pub async fn admit(
    connection: &mut SqliteConnection,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Entry> {
    let inserted = sqlx::query(
        "INSERT OR IGNORE INTO guild_members (guild_id, user_id)
         SELECT ?1, ?2
         WHERE NOT EXISTS (SELECT 1 FROM guild_bans WHERE guild_id = ?1 AND user_id = ?2)",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .execute(&mut *connection)
    .await;
    match inserted {
        Ok(done) if done.rows_affected() == 1 => Ok(Entry::Joined),
        Ok(_) => {
            let (member,) = sqlx::query_as::<_, (bool,)>(
                "SELECT EXISTS (SELECT 1 FROM guild_members WHERE guild_id = ? AND user_id = ?)",
            )
            .bind(guild_id.as_u64() as i64)
            .bind(user_id.as_u64() as i64)
            .fetch_one(connection)
            .await?;
            Ok(if member {
                Entry::Already
            } else {
                Entry::Banned
            })
        }
        Err(error) if wants_an_application(&error) => Ok(Entry::ApplicationRequired),
        Err(error) => Err(error),
    }
}

pub async fn settings(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<StoredAdmission> {
    let row = sqlx::query_as::<_, (bool, String, i64)>(
        "SELECT applications, questions_json, updated_at FROM guild_admission WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row
        .map(|(applications, questions, updated_at)| StoredAdmission {
            applications,
            questions: questions_of(&questions),
            updated_at: Some(updated_at),
        })
        .unwrap_or_default())
}

pub async fn reviewed_guilds(pool: &SqlitePool) -> sqlx::Result<Vec<GuildId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT guild_id FROM guild_admission WHERE applications = 1 ORDER BY guild_id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| GuildId::from_u64(id as u64))
        .collect())
}

pub async fn save(
    pool: &SqlitePool,
    guild_id: GuildId,
    request: &UpdateAdmissionRequest,
    now: i64,
) -> sqlx::Result<StoredAdmission> {
    let questions = serde_json::to_string(&request.questions).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "INSERT INTO guild_admission (guild_id, applications, questions_json, updated_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT (guild_id) DO UPDATE SET
             applications = excluded.applications,
             questions_json = excluded.questions_json,
             updated_at = excluded.updated_at",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(request.applications)
    .bind(questions)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(StoredAdmission {
        applications: request.applications,
        questions: request.questions.clone(),
        updated_at: Some(now),
    })
}

pub async fn pending_count(pool: &SqlitePool, guild_id: GuildId, now: i64) -> sqlx::Result<i64> {
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM guild_applications
         WHERE guild_id = ? AND status = 'pending' AND expires_at > ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(now)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

async fn expire_in(connection: &mut SqliteConnection, now: i64) -> sqlx::Result<u64> {
    let expired = sqlx::query(
        "UPDATE guild_applications SET status = ?, answers_json = '[]', decided_at = expires_at
         WHERE status = 'pending' AND expires_at <= ?",
    )
    .bind(STATUS_EXPIRED)
    .bind(now)
    .execute(connection)
    .await?;
    Ok(expired.rows_affected())
}

async fn waiting_in(
    connection: &mut SqliteConnection,
    column: &str,
    id: Snowflake,
) -> sqlx::Result<i64> {
    let (count,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COUNT(*) FROM guild_applications WHERE {column} = ? AND status = 'pending'"
    ))
    .bind(id.as_u64() as i64)
    .fetch_one(connection)
    .await?;
    Ok(count)
}

async fn standing(
    tx: &mut Transaction<'static, Sqlite>,
    application: &NewApplication<'_>,
) -> sqlx::Result<Submission> {
    let guild = application.guild_id.as_u64() as i64;
    let user = application.user_id.as_u64() as i64;
    let (member, reviewed, waiting, refused_at) =
        sqlx::query_as::<_, (bool, bool, bool, Option<i64>)>(
            "SELECT EXISTS (SELECT 1 FROM guild_members WHERE guild_id = ?1 AND user_id = ?2),
                    EXISTS (SELECT 1 FROM guild_admission WHERE guild_id = ?1 AND applications = 1),
                    EXISTS (SELECT 1 FROM guild_applications
                            WHERE guild_id = ?1 AND user_id = ?2 AND status = 'pending'),
                    (SELECT MAX(decided_at) FROM guild_applications
                     WHERE guild_id = ?1 AND user_id = ?2 AND status = 'rejected')",
        )
        .bind(guild)
        .bind(user)
        .fetch_one(&mut **tx)
        .await?;
    if member {
        return Ok(Submission::Member);
    }
    if waiting {
        return Ok(Submission::Waiting);
    }
    if !reviewed {
        return Ok(Submission::NotRequired);
    }
    let reopens = refused_at.map(|at| at.saturating_add(APPLICATION_COOLDOWN_SECS));
    if let Some(at) = reopens.filter(|at| *at > application.now) {
        return Ok(Submission::Cooldown(at));
    }
    if waiting_in(tx, "guild_id", application.guild_id).await? >= APPLICATIONS_PENDING_MAX {
        return Ok(Submission::Full);
    }
    if waiting_in(tx, "user_id", application.user_id).await? >= OWN_APPLICATIONS_PENDING_MAX {
        return Ok(Submission::TooMany);
    }
    Ok(Submission::Sent)
}

pub async fn submit(
    pool: &SqlitePool,
    application: &NewApplication<'_>,
) -> sqlx::Result<Submission> {
    let mut tx = begin_immediate(pool).await?;
    expire_in(&mut tx, application.now).await?;
    let standing = standing(&mut tx, application).await?;
    if standing != Submission::Sent {
        tx.commit().await?;
        return Ok(standing);
    }
    let open = match application.code {
        Some(code) => {
            super::invites::spend(&mut tx, code, application.user_id).await?
                == Some(application.guild_id)
        }
        None => {
            let banned = sqlx::query_as::<_, (i64,)>(
                "SELECT 1 FROM guild_bans WHERE guild_id = ? AND user_id = ?",
            )
            .bind(application.guild_id.as_u64() as i64)
            .bind(application.user_id.as_u64() as i64)
            .fetch_optional(&mut *tx)
            .await?;
            banned.is_none()
        }
    };
    if !open {
        tx.rollback().await?;
        return Ok(Submission::DoorClosed);
    }
    let door = match application.code {
        Some(code) => super::insights::stored_door(&mut tx, application.guild_id, code).await?,
        None => None,
    };
    sqlx::query(
        "INSERT INTO guild_applications (id, guild_id, user_id, source, answers_json, created_at, expires_at, invite_code)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
                 (SELECT ?8 FROM guild_insights WHERE guild_id = ?2 AND enabled = 1))",
    )
    .bind(application.id.as_u64() as i64)
    .bind(application.guild_id.as_u64() as i64)
    .bind(application.user_id.as_u64() as i64)
    .bind(application.source.as_str())
    .bind(serde_json::to_string(application.answers).unwrap_or_else(|_| "[]".into()))
    .bind(application.now)
    .bind(
        application
            .now
            .saturating_add(APPLICATION_WAIT_DAYS * DAY_SECS),
    )
    .bind(door.map(|(code, _)| code))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Submission::Sent)
}

async fn unsettled(
    tx: &mut Transaction<'static, Sqlite>,
    guild_id: GuildId,
    id: Snowflake,
) -> sqlx::Result<Verdict> {
    let known = sqlx::query_as::<_, (i64,)>(
        "SELECT 1 FROM guild_applications WHERE id = ? AND guild_id = ?",
    )
    .bind(id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(if known.is_some() {
        Verdict::Settled
    } else {
        Verdict::Unknown
    })
}

async fn settle(
    tx: &mut Transaction<'static, Sqlite>,
    guild_id: GuildId,
    id: Snowflake,
    reviewer: UserId,
    status: ApplicationStatus,
    note: &str,
    now: i64,
) -> sqlx::Result<Option<UserId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "UPDATE guild_applications
         SET status = ?, reviewer_id = ?, note = ?, decided_at = ?
         WHERE id = ? AND guild_id = ? AND status = 'pending' AND expires_at > ?
         RETURNING user_id",
    )
    .bind(status.as_str())
    .bind(reviewer.as_u64() as i64)
    .bind(note)
    .bind(now)
    .bind(id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .bind(now)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|(user_id,)| UserId::from_u64(user_id as u64)))
}

pub async fn approve(
    pool: &SqlitePool,
    guild_id: GuildId,
    id: Snowflake,
    reviewer: UserId,
    now: i64,
) -> sqlx::Result<Verdict> {
    let mut tx = begin_immediate(pool).await?;
    let door = sqlx::query_as::<_, (String, String)>(
        "SELECT invite_code, source FROM guild_applications
         WHERE id = ? AND guild_id = ? AND invite_code IS NOT NULL",
    )
    .bind(id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let settled = settle(
        &mut tx,
        guild_id,
        id,
        reviewer,
        ApplicationStatus::Approved,
        "",
        now,
    )
    .await?;
    let Some(user_id) = settled else {
        let verdict = unsettled(&mut tx, guild_id, id).await?;
        tx.rollback().await?;
        return Ok(verdict);
    };
    let (barred,) = sqlx::query_as::<_, (bool,)>(
        "SELECT EXISTS (SELECT 1 FROM guild_bans WHERE guild_id = ?1 AND user_id = ?2)
             OR NOT EXISTS (SELECT 1 FROM users WHERE id = ?2 AND is_disabled = 0 AND deleted_at IS NULL)",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_one(&mut *tx)
    .await?;
    if barred {
        tx.rollback().await?;
        return Ok(Verdict::Unavailable);
    }
    let entry = admit(&mut tx, guild_id, user_id).await?;
    if let Some((code, source)) = door.filter(|_| entry == Entry::Joined) {
        let vanity = source == ApplicationSource::Vanity.as_str();
        super::insights::arrived_by(&mut tx, guild_id, user_id, &code, vanity).await?;
    }
    sqlx::query("UPDATE guild_applications SET joined_at = COALESCE(joined_at, ?) WHERE id = ?")
        .bind(now)
        .bind(id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(match entry {
        Entry::Joined => Verdict::Approved(user_id),
        Entry::Already | Entry::ApplicationRequired => Verdict::AlreadyMember(user_id),
        Entry::Banned => Verdict::Unavailable,
    })
}

pub async fn reject(
    pool: &SqlitePool,
    guild_id: GuildId,
    id: Snowflake,
    reviewer: UserId,
    note: &str,
    now: i64,
) -> sqlx::Result<Verdict> {
    let mut tx = begin_immediate(pool).await?;
    let settled = settle(
        &mut tx,
        guild_id,
        id,
        reviewer,
        ApplicationStatus::Rejected,
        note,
        now,
    )
    .await?;
    let verdict = match settled {
        Some(user_id) => Verdict::Rejected(user_id),
        None => unsettled(&mut tx, guild_id, id).await?,
    };
    tx.commit().await?;
    Ok(verdict)
}

pub async fn withdraw(
    pool: &SqlitePool,
    user_id: UserId,
    id: Snowflake,
    now: i64,
) -> sqlx::Result<Option<GuildId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "UPDATE guild_applications SET status = 'withdrawn', answers_json = '[]', decided_at = ?
         WHERE id = ? AND user_id = ? AND status = 'pending' AND expires_at > ?
         RETURNING guild_id",
    )
    .bind(now)
    .bind(id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(guild_id,)| GuildId::from_u64(guild_id as u64)))
}

pub async fn waiting(
    pool: &SqlitePool,
    guild_id: GuildId,
    id: Snowflake,
    now: i64,
) -> sqlx::Result<Option<UserId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM guild_applications
         WHERE id = ? AND guild_id = ? AND status = 'pending' AND expires_at > ?",
    )
    .bind(id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(user_id,)| UserId::from_u64(user_id as u64)))
}

pub async fn waiting_of(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<Snowflake>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT id FROM guild_applications
         WHERE guild_id = ? AND user_id = ? AND status = 'pending'",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| Snowflake::from_u64(id as u64)))
}

pub async fn waited_on(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<GuildId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT guild_id FROM guild_applications WHERE user_id = ? AND status = 'pending'",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id,)| GuildId::from_u64(id as u64))
        .collect())
}

pub async fn note_contact(
    pool: &SqlitePool,
    guild_id: GuildId,
    id: Snowflake,
    author: UserId,
    now: i64,
) -> sqlx::Result<bool> {
    let noted = sqlx::query(
        "UPDATE guild_applications SET contacted_by = ?, contacted_at = ?
         WHERE id = ? AND guild_id = ? AND status = 'pending'",
    )
    .bind(author.as_u64() as i64)
    .bind(now)
    .bind(id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(noted.rows_affected() == 1)
}

pub async fn people(
    pool: &SqlitePool,
    ids: &[UserId],
) -> sqlx::Result<HashMap<UserId, PublicPerson>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, (i64, String, Option<String>, Option<String>)>(
        "SELECT id, username, display_name, avatar_path FROM users
         WHERE deleted_at IS NULL AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(super::id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, username, display_name, avatar_url)| {
            let id = UserId::from_u64(id as u64);
            (
                id,
                PublicPerson {
                    id,
                    username,
                    display_name,
                    avatar_url,
                },
            )
        })
        .collect())
}

pub async fn list(
    pool: &SqlitePool,
    guild_id: GuildId,
    status: Option<ApplicationStatus>,
    before: Option<Snowflake>,
    now: i64,
) -> sqlx::Result<Vec<MemberApplication>> {
    let rows = sqlx::query_as::<_, TeamRow>(&format!(
        "SELECT {TEAM_COLUMNS} FROM guild_applications p
         WHERE p.guild_id = ?1
           AND (?2 IS NULL OR ?2 = CASE WHEN p.status = 'pending' AND p.expires_at <= ?4
                                        THEN 'expired' ELSE p.status END)
           AND (?3 IS NULL OR p.id < ?3)
         ORDER BY p.id DESC LIMIT ?5"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(status.map(ApplicationStatus::as_str))
    .bind(before.map(|id| id.as_u64() as i64))
    .bind(now)
    .bind(APPLICATIONS_PAGE_MAX)
    .fetch_all(pool)
    .await?;
    let named: Vec<UserId> = rows
        .iter()
        .flat_map(|row| [Some(row.1), row.5, row.7])
        .flatten()
        .map(|id| UserId::from_u64(id as u64))
        .collect();
    let people = people(pool, &named).await?;
    let person = |id: Option<i64>| {
        id.and_then(|id| people.get(&UserId::from_u64(id as u64)))
            .cloned()
    };
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let (
                id,
                user_id,
                status,
                source,
                answers,
                reviewer,
                note,
                contacted_by,
                contacted_at,
                created_at,
                expires_at,
                decided_at,
            ) = row;
            let status = status_at(&status, expires_at, now);
            Some(MemberApplication {
                id: Snowflake::from_u64(id as u64),
                guild_id,
                applicant: person(Some(user_id))?,
                status,
                source: ApplicationSource::parse(&source).unwrap_or(ApplicationSource::Invite),
                answers: if status == ApplicationStatus::Expired {
                    Vec::new()
                } else {
                    answers_of(&answers)
                },
                reviewer: person(reviewer),
                note,
                contacted_by: person(contacted_by),
                contacted_at,
                created_at,
                expires_at,
                decided_at,
            })
        })
        .collect())
}

pub async fn own(
    pool: &SqlitePool,
    user_id: UserId,
    guild_id: Option<GuildId>,
    now: i64,
) -> sqlx::Result<Vec<OwnApplication>> {
    own_up_to(pool, user_id, guild_id, now, APPLICATIONS_PAGE_MAX).await
}

async fn own_up_to(
    pool: &SqlitePool,
    user_id: UserId,
    guild_id: Option<GuildId>,
    now: i64,
    limit: i64,
) -> sqlx::Result<Vec<OwnApplication>> {
    let rows = sqlx::query_as::<_, OwnRow>(&format!(
        "SELECT {OWN_COLUMNS} FROM guild_applications p
         JOIN guilds g ON g.id = p.guild_id
         WHERE p.user_id = ?1 AND (?2 IS NULL OR p.guild_id = ?2)
         ORDER BY p.id DESC LIMIT ?3"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(guild_id.map(|id| id.as_u64() as i64))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|row| map_own(row, now)).collect())
}

pub async fn exported(
    pool: &SqlitePool,
    user_id: UserId,
    now: i64,
) -> sqlx::Result<Vec<ExportedApplication>> {
    Ok(own_up_to(pool, user_id, None, now, WITHOUT_LIMIT)
        .await?
        .into_iter()
        .map(|own| ExportedApplication {
            guild_id: own.guild_id,
            guild_name: own.guild_name,
            status: own.status,
            note: own.note,
            answers: own.answers,
            created_at: own.created_at,
            decided_at: own.decided_at,
        })
        .collect())
}

pub async fn purge(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let mut tx = begin_immediate(pool).await?;
    expire_in(&mut tx, now).await?;
    let purged = sqlx::query("DELETE FROM guild_applications WHERE decided_at <= ?")
        .bind(now.saturating_sub(APPLICATION_KEEP_DAYS * DAY_SECS))
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;
    Ok(purged)
}
