use super::begin_immediate;
use super::users::{map_columns, map_user, UserRow};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::moderation::{
    AuditActionType, AuditLogEntry, AuditLogQuery, GuildBan, MemberTimeout, Report, ReportStatus,
    REPORT_LIST_MAX,
};
use rcord_proto::rest::User;
use sqlx::SqlitePool;

type BanRow = (
    i64,
    Option<i64>,
    Option<String>,
    i64,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

type AuditRow = (
    i64,
    i64,
    Option<i64>,
    Option<i64>,
    String,
    Option<String>,
    Option<String>,
    i64,
);

type ReportRow = (
    i64,
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<String>,
    String,
    String,
    Option<i64>,
    Option<i64>,
    i64,
    i64,
    i64,
);

const BAN_COLUMNS: &str = "b.guild_id, b.moderator_id, b.reason, b.created_at,
     u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio";
const AUDIT_COLUMNS: &str =
    "id, guild_id, actor_id, target_id, action_type, changes_json, reason, created_at";
const ADULT_ROOMS: &str = "WITH adult_rooms (id) AS MATERIALIZED (
         SELECT id FROM channels WHERE guild_id = ?1 AND nsfw = 1
         UNION
         SELECT target_id FROM audit_logs
         WHERE guild_id = ?1 AND action_type = 'channel_delete'
           AND json_extract(changes_json, '$.old.nsfw') = 1)";
const ADULT_ENTRY: &str = "(COALESCE(json_extract(audit_logs.changes_json, '$.old.nsfw'), 0) = 1
      OR COALESCE(json_extract(audit_logs.changes_json, '$.new.nsfw'), 0) = 1
      OR json_type(audit_logs.changes_json, '$.summaries_adult_rooms') IS NOT NULL
      OR EXISTS (SELECT 1 FROM adult_rooms r WHERE r.id IN (
                 audit_logs.target_id,
                 CAST(json_extract(audit_logs.changes_json, '$.channel_id') AS INTEGER),
                 CAST(json_extract(audit_logs.changes_json, '$.channel_id.old') AS INTEGER),
                 CAST(json_extract(audit_logs.changes_json, '$.channel_id.new') AS INTEGER),
                 (SELECT t.parent_channel_id FROM threads t WHERE t.id = audit_logs.target_id),
                 (SELECT f.channel_id FROM forum_tags f WHERE f.id = audit_logs.target_id))))";
const REPORT_COLUMNS: &str = "id, guild_id, reporter_id, target_user_id, target_message_id,
     channel_id, message_content, reason, status, resolved_by, resolved_at, created_at,
     message_spoiler, adult_room";

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

fn map_ban(row: BanRow) -> GuildBan {
    let (
        guild_id,
        moderator_id,
        reason,
        created_at,
        id,
        username,
        display_name,
        avatar,
        banner,
        bio,
    ) = row;
    GuildBan {
        guild_id: snowflake(guild_id),
        user: map_columns((id, username, display_name, avatar, banner, bio)),
        moderator_id: moderator_id.map(snowflake),
        reason,
        created_at,
    }
}

fn map_audit(row: AuditRow) -> Option<AuditLogEntry> {
    let (id, guild_id, actor_id, target_id, action, changes, reason, created_at) = row;
    Some(AuditLogEntry {
        id: snowflake(id),
        guild_id: snowflake(guild_id),
        actor_id: actor_id.map(snowflake),
        target_id: target_id.map(snowflake),
        action_type: AuditActionType::parse(&action)?,
        changes: changes.and_then(|raw| serde_json::from_str(&raw).ok()),
        reason,
        created_at,
    })
}

fn map_report(row: ReportRow) -> Report {
    let (
        id,
        guild_id,
        reporter_id,
        target_user_id,
        target_message_id,
        channel_id,
        message_content,
        reason,
        status,
        resolved_by,
        resolved_at,
        created_at,
        message_spoiler,
        adult_room,
    ) = row;
    Report {
        id: snowflake(id),
        guild_id: snowflake(guild_id),
        reporter_id: reporter_id.map(snowflake),
        target_user_id: target_user_id.map(snowflake),
        target_message_id: target_message_id.map(snowflake),
        channel_id: channel_id.map(snowflake),
        message_content,
        message_spoiler: message_spoiler != 0,
        adult_room: adult_room != 0,
        reason,
        status: ReportStatus::parse(&status).unwrap_or_default(),
        resolved_by: resolved_by.map(snowflake),
        resolved_at,
        created_at,
    }
}

pub async fn is_banned(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM guild_bans WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

pub async fn ban(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    moderator_id: UserId,
    reason: Option<&str>,
) -> sqlx::Result<Option<GuildBan>> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "INSERT INTO guild_bans (guild_id, user_id, moderator_id, reason)
         SELECT ?1, ?2, ?3, ?4
         WHERE NOT EXISTS (SELECT 1 FROM guilds WHERE id = ?1 AND owner_id = ?2)
         ON CONFLICT (guild_id, user_id) DO UPDATE SET
             moderator_id = excluded.moderator_id,
             reason = excluded.reason",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(moderator_id.as_u64() as i64)
    .bind(reason)
    .execute(&mut *tx)
    .await?;
    let row = sqlx::query_as::<_, BanRow>(&format!(
        "SELECT {BAN_COLUMNS} FROM guild_bans b JOIN users u ON u.id = b.user_id
         WHERE b.guild_id = ? AND b.user_id = ?"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(row.map(map_ban))
}

pub async fn unban(pool: &SqlitePool, guild_id: GuildId, user_id: UserId) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM guild_bans WHERE guild_id = ? AND user_id = ?")
        .bind(guild_id.as_u64() as i64)
        .bind(user_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected() == 1)
}

pub async fn bans(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<GuildBan>> {
    let rows = sqlx::query_as::<_, BanRow>(&format!(
        "SELECT {BAN_COLUMNS} FROM guild_bans b JOIN users u ON u.id = b.user_id
         WHERE b.guild_id = ?
         ORDER BY b.created_at DESC, b.user_id"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_ban).collect())
}

pub async fn timeout_of(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Option<Option<i64>>> {
    let row = sqlx::query_as::<_, (Option<i64>,)>(
        "SELECT s.communication_disabled_until
         FROM guild_members m
         LEFT JOIN guild_member_sanctions s ON s.guild_id = m.guild_id AND s.user_id = m.user_id
         WHERE m.guild_id = ? AND m.user_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(until,)| until))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Participation {
    pub timed_out_until: Option<i64>,
    pub screening_pending: bool,
    pub held_until: Option<i64>,
}

pub async fn participation(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<Participation> {
    let (timed_out_until, screening_pending, held_until) =
        sqlx::query_as::<_, (Option<i64>, bool, Option<i64>)>(
            "SELECT
             (SELECT s.communication_disabled_until FROM guild_member_sanctions s
              WHERE s.guild_id = ?1 AND s.user_id = ?2),
             EXISTS (SELECT 1 FROM guild_screening_pending p
                     JOIN guilds g ON g.id = p.guild_id
                     WHERE p.guild_id = ?1 AND p.user_id = ?2 AND g.owner_id <> p.user_id),
             (SELECT r.until FROM guild_raid_states r
              JOIN guild_members m ON m.guild_id = r.guild_id AND m.user_id = ?2
              JOIN guilds g ON g.id = r.guild_id
              JOIN users u ON u.id = m.user_id
              WHERE r.guild_id = ?1 AND r.hold_newcomers = 1 AND g.owner_id <> m.user_id
                AND u.is_bot = 0
                AND CAST(strftime('%s', m.joined_at) AS INTEGER) >= r.since)",
        )
        .bind(guild_id.as_u64() as i64)
        .bind(user_id.as_u64() as i64)
        .fetch_one(pool)
        .await?;
    Ok(Participation {
        timed_out_until,
        screening_pending,
        held_until,
    })
}

pub(crate) async fn prune_sanction(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM guild_member_sanctions
         WHERE guild_id = ? AND user_id = ?
           AND communication_disabled_until IS NULL AND server_mute = 0 AND server_deaf = 0",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn prune_expired_sanctions(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    sqlx::query(
        "UPDATE guild_member_sanctions SET communication_disabled_until = NULL
         WHERE communication_disabled_until IS NOT NULL AND communication_disabled_until <= ?",
    )
    .bind(now)
    .execute(pool)
    .await?;
    let removed = sqlx::query(
        "DELETE FROM guild_member_sanctions
         WHERE communication_disabled_until IS NULL AND server_mute = 0 AND server_deaf = 0",
    )
    .execute(pool)
    .await?;
    Ok(removed.rows_affected())
}

pub async fn set_timeout(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    until: Option<i64>,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "INSERT INTO guild_member_sanctions (guild_id, user_id, communication_disabled_until)
         SELECT ?1, ?2, ?3
         WHERE EXISTS (SELECT 1 FROM guild_members WHERE guild_id = ?1 AND user_id = ?2)
         ON CONFLICT (guild_id, user_id)
         DO UPDATE SET communication_disabled_until = excluded.communication_disabled_until",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(until)
    .execute(pool)
    .await?;
    if updated.rows_affected() != 1 {
        return Ok(false);
    }
    if until.is_none() {
        prune_sanction(pool, guild_id, user_id).await?;
    }
    Ok(true)
}

pub async fn active_timeouts(
    pool: &SqlitePool,
    guild_id: GuildId,
    now: i64,
) -> sqlx::Result<Vec<MemberTimeout>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT s.user_id, s.communication_disabled_until
         FROM guild_member_sanctions s
         JOIN guild_members m ON m.guild_id = s.guild_id AND m.user_id = s.user_id
         WHERE s.guild_id = ? AND s.communication_disabled_until > ?
         ORDER BY s.user_id",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(now)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(user_id, until)| MemberTimeout {
            user_id: snowflake(user_id),
            communication_disabled_until: until,
        })
        .collect())
}

pub async fn record(pool: &SqlitePool, entry: &AuditLogEntry) -> sqlx::Result<AuditLogEntry> {
    let changes = entry.changes.as_ref().map(serde_json::Value::to_string);
    let (created_at,) = sqlx::query_as::<_, (i64,)>(
        "INSERT INTO audit_logs (id, guild_id, actor_id, target_id, action_type, changes_json, reason)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         RETURNING created_at",
    )
    .bind(entry.id.as_u64() as i64)
    .bind(entry.guild_id.as_u64() as i64)
    .bind(entry.actor_id.map(|id| id.as_u64() as i64))
    .bind(entry.target_id.map(|id| id.as_u64() as i64))
    .bind(entry.action_type.as_str())
    .bind(changes)
    .bind(entry.reason.as_deref())
    .fetch_one(pool)
    .await?;
    Ok(AuditLogEntry {
        created_at,
        ..entry.clone()
    })
}

pub async fn audit_log(
    pool: &SqlitePool,
    guild_id: GuildId,
    query: &AuditLogQuery,
    sheltered: bool,
) -> sqlx::Result<Vec<AuditLogEntry>> {
    let action = query.action_type.map(AuditActionType::as_str);
    let actor = query.actor_id.map(|id| id.as_u64() as i64);
    let target = query.target_id.map(|id| id.as_u64() as i64);
    let before = query.before.map(|id| id.as_u64() as i64);
    let after = query.after.map(|id| id.as_u64() as i64);
    let order = if after.is_some() { "ASC" } else { "DESC" };
    let (rooms, shown) = if sheltered {
        (ADULT_ROOMS, format!("AND NOT {ADULT_ENTRY}"))
    } else {
        ("", String::new())
    };
    let rows = sqlx::query_as::<_, AuditRow>(&format!(
        "{rooms} SELECT {AUDIT_COLUMNS} FROM audit_logs
         WHERE guild_id = ?1
           AND (?2 IS NULL OR action_type = ?2)
           AND (?3 IS NULL OR actor_id = ?3)
           AND (?4 IS NULL OR target_id = ?4)
           AND (?5 IS NULL OR id < ?5)
           AND (?6 IS NULL OR id > ?6)
           {shown}
         ORDER BY id {order}
         LIMIT ?7"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(action)
    .bind(actor)
    .bind(target)
    .bind(before)
    .bind(after)
    .bind(query.bounded_limit())
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_audit).collect())
}

pub async fn tells_of_an_adult_room(
    pool: &SqlitePool,
    guild_id: GuildId,
    entry_id: Snowflake,
) -> sqlx::Result<bool> {
    sqlx::query_scalar::<_, bool>(&format!(
        "{ADULT_ROOMS} SELECT EXISTS (SELECT 1 FROM audit_logs WHERE id = ?2 AND {ADULT_ENTRY})"
    ))
    .bind(guild_id.as_u64() as i64)
    .bind(entry_id.as_u64() as i64)
    .fetch_one(pool)
    .await
}

pub async fn users_named(pool: &SqlitePool, ids: &[Snowflake]) -> sqlx::Result<Vec<User>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, UserRow>(
        "SELECT id, username, display_name, avatar_path, banner_path, bio, is_bot + 2 * is_official, is_system
         FROM users WHERE id IN (SELECT value FROM json_each(?))
         ORDER BY id",
    )
    .bind(super::id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_user).collect())
}

pub struct NewReport<'a> {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub reporter_id: UserId,
    pub target_user_id: Option<UserId>,
    pub target_message_id: Option<MessageId>,
    pub channel_id: Option<ChannelId>,
    pub message_content: Option<&'a str>,
    pub message_spoiler: bool,
    pub reason: &'a str,
}

pub async fn file_report(pool: &SqlitePool, draft: &NewReport<'_>) -> sqlx::Result<Report> {
    let row = sqlx::query_as::<_, ReportRow>(&format!(
        "INSERT INTO reports (id, guild_id, reporter_id, target_user_id, target_message_id,
             channel_id, message_content, message_spoiler, reason, adult_room)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
             COALESCE((SELECT nsfw FROM channels WHERE id = ?6), 0))
         RETURNING {REPORT_COLUMNS}"
    ))
    .bind(draft.id.as_u64() as i64)
    .bind(draft.guild_id.as_u64() as i64)
    .bind(draft.reporter_id.as_u64() as i64)
    .bind(draft.target_user_id.map(|id| id.as_u64() as i64))
    .bind(draft.target_message_id.map(|id| id.as_u64() as i64))
    .bind(draft.channel_id.map(|id| id.as_u64() as i64))
    .bind(draft.message_content)
    .bind(draft.message_spoiler)
    .bind(draft.reason)
    .fetch_one(pool)
    .await?;
    Ok(map_report(row))
}

pub async fn reports(
    pool: &SqlitePool,
    guild_id: Option<GuildId>,
    status: Option<ReportStatus>,
) -> sqlx::Result<Vec<Report>> {
    let guild = guild_id.map(|id| id.as_u64() as i64);
    let status = status.map(ReportStatus::as_str);
    let rows = sqlx::query_as::<_, ReportRow>(&format!(
        "SELECT {REPORT_COLUMNS} FROM reports
         WHERE (? IS NULL OR guild_id = ?)
           AND (? IS NULL OR status = ?)
         ORDER BY id DESC
         LIMIT ?"
    ))
    .bind(guild)
    .bind(guild)
    .bind(status)
    .bind(status)
    .bind(REPORT_LIST_MAX)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_report).collect())
}

pub async fn set_report_status(
    pool: &SqlitePool,
    guild_id: GuildId,
    report_id: Snowflake,
    status: ReportStatus,
    moderator_id: UserId,
) -> sqlx::Result<Option<Report>> {
    let open = status == ReportStatus::Open;
    let row = sqlx::query_as::<_, ReportRow>(&format!(
        "UPDATE reports SET
             status = ?,
             resolved_by = CASE WHEN ? THEN NULL ELSE ? END,
             resolved_at = CASE WHEN ? THEN NULL ELSE CAST(strftime('%s', 'now') AS INTEGER) END
         WHERE guild_id = ? AND id = ?
         RETURNING {REPORT_COLUMNS}"
    ))
    .bind(status.as_str())
    .bind(open)
    .bind(moderator_id.as_u64() as i64)
    .bind(open)
    .bind(guild_id.as_u64() as i64)
    .bind(report_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_report))
}

pub async fn open_reports(pool: &SqlitePool) -> sqlx::Result<i64> {
    let (count,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM reports WHERE status = 'open'")
            .fetch_one(pool)
            .await?;
    Ok(count)
}
