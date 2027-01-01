use super::attachments::flatten_names;
use super::begin_immediate;
use super::erasing::ERASED_ROOMS;
use super::users::{self, map_columns};
use rcord_proto::admin::{
    AdminGuild, AdminUser, AdminUserPatch, InstanceInvite, InstanceSettings, PrivacyNotice,
    RegistrationMode,
};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::instance_ai::InstanceAiSettings;
use rcord_proto::rest::Guild;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, SqliteExecutor, SqlitePool};
use std::collections::HashSet;
use std::path::Path;

const REGISTRATION_MODE: &str = "registration_mode";
const DEFAULT_STORAGE_QUOTA: &str = "default_storage_quota_bytes";
const MAX_FILE_BYTES: &str = "max_file_bytes";
const MAX_GUILDS_PER_USER: &str = "max_guilds_per_user";
const PENDING_UPLOAD_RETENTION: &str = "pending_upload_retention_hours";
const MESSAGE_RETENTION: &str = "message_retention_days";
const ATTACHMENT_RETENTION: &str = "attachment_retention_days";
const AUDIT_LOG_RETENTION: &str = "audit_log_retention_days";
const INSTANCE_STORAGE_QUOTA: &str = "instance_storage_quota_bytes";
const LINK_PREVIEWS_ENABLED: &str = "link_previews_enabled";
const PRIVACY_POLICY: &str = "privacy_policy";
const PRIVACY_POLICY_UPDATED_AT: &str = "privacy_policy_updated_at";
const INSTANCE_AI_ENABLED: &str = "instance_ai_enabled";
const INSTANCE_AI_ENDPOINT: &str = "instance_ai_endpoint";
const INSTANCE_AI_MODEL: &str = "instance_ai_model";
const INSTANCE_AI_SUMMARY_WINDOW: &str = "instance_ai_summary_window_minutes";
const INSTANCE_AI_SUMMARY_BURST: &str = "instance_ai_summary_burst_messages";
const INSTANCE_AI_SUMMARY_RETENTION: &str = "instance_ai_summary_retention_days";
const INSTANCE_AI_AUTOMOD: &str = "instance_ai_automod";
const INSTANCE_AI_EXTERNAL: &str = "instance_ai_external";
const INSTANCE_AI_EXTERNAL_CONFIRMED: &str = "instance_ai_external_confirmed";
const INSTANCE_AI_EXTERNAL_EPOCH: &str = "instance_ai_external_epoch";
const INSTANCE_AI_EXTERNAL_SERVICE: &str = "instance_ai_external_service";
const INVITE_LIST_LIMIT: i64 = 500;
const GUILD_LIST_LIMIT: i64 = 1_000;

type AdminUserRow = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
    Option<i64>,
    i64,
    Option<i64>,
    i64,
    i64,
    i64,
);

type InviteRow = (String, Option<i64>, Option<i64>, i64, Option<i64>, i64);

type AdminGuildRow = (
    i64,
    String,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
    i64,
);

const ADMIN_USER_COLUMNS: &str = "u.id, u.username, u.display_name, u.avatar_path, u.banner_path,
     u.bio, u.is_instance_admin, u.is_disabled, u.deleted_at,
     u.storage_used_bytes, u.storage_quota_bytes,
     (SELECT COUNT(*) FROM guilds g WHERE g.owner_id = u.id AND g.id <> 0),
     (SELECT COUNT(*) FROM sessions s
      WHERE s.user_id = u.id AND s.revoked = 0
        AND s.expires_at > CAST(strftime('%s', 'now') AS INTEGER)),
     COALESCE(CAST(strftime('%s', u.created_at) AS INTEGER), 0)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountFlags {
    pub is_instance_admin: bool,
    pub is_disabled: bool,
    pub deleted: bool,
    pub storage_used_bytes: i64,
    pub storage_quota_bytes: Option<i64>,
    pub totp_enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstanceCounts {
    pub users: i64,
    pub disabled_users: i64,
    pub deleted_users: i64,
    pub admins: i64,
    pub guilds: i64,
    pub channels: i64,
    pub messages: i64,
    pub attachments: i64,
    pub attachment_bytes: i64,
    pub database_bytes: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeletedAccount {
    pub guild_ids: Vec<GuildId>,
    pub contacts: Vec<UserId>,
    pub stored: Vec<String>,
    pub media_paths: Vec<String>,
    pub close_friend_owners: Vec<UserId>,
    pub online_alert_owners: Vec<UserId>,
    pub family: Vec<super::family::Pair>,
    pub stale_summaries: Vec<(GuildId, ChannelId)>,
    pub renamed_notices: Vec<(MessageId, ChannelId)>,
    pub marketplace_files: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountDeletion {
    Deleted(Box<DeletedAccount>),
    OwnsGuilds,
    Unknown,
}

fn map_admin_user(row: AdminUserRow) -> AdminUser {
    let (
        id,
        username,
        display_name,
        avatar,
        banner,
        bio,
        is_admin,
        is_disabled,
        deleted_at,
        used,
        quota,
        guilds_owned,
        active_sessions,
        created_at,
    ) = row;
    AdminUser {
        user: map_columns((id, username, display_name, avatar, banner, bio)),
        is_instance_admin: is_admin != 0,
        is_disabled: is_disabled != 0,
        deleted: deleted_at.is_some(),
        storage_used_bytes: used,
        storage_quota_bytes: quota,
        guilds_owned,
        active_sessions,
        created_at,
    }
}

fn map_invite(row: InviteRow) -> InstanceInvite {
    let (code, created_by, max_uses, uses, expires_at, created_at) = row;
    InstanceInvite {
        code,
        created_by: created_by.map(|id| Snowflake::from_u64(id as u64)),
        max_uses,
        uses,
        expires_at,
        created_at,
    }
}

fn parsed<T: std::str::FromStr>(raw: Option<&String>) -> Option<T> {
    raw.and_then(|value| value.trim().parse().ok())
}

pub async fn settings(pool: &SqlitePool) -> sqlx::Result<InstanceSettings> {
    let rows = sqlx::query_as::<_, (String, String)>("SELECT key, value FROM instance_settings")
        .fetch_all(pool)
        .await?;
    let lookup = |key: &str| rows.iter().find(|(name, _)| name == key).map(|(_, v)| v);
    let defaults = InstanceSettings::default();
    Ok(InstanceSettings {
        registration_mode: lookup(REGISTRATION_MODE)
            .and_then(|raw| RegistrationMode::parse(raw))
            .unwrap_or(defaults.registration_mode),
        default_storage_quota_bytes: parsed(lookup(DEFAULT_STORAGE_QUOTA)),
        max_file_bytes: parsed(lookup(MAX_FILE_BYTES)).unwrap_or(defaults.max_file_bytes),
        max_guilds_per_user: parsed(lookup(MAX_GUILDS_PER_USER)),
        pending_upload_retention_hours: parsed(lookup(PENDING_UPLOAD_RETENTION))
            .unwrap_or(defaults.pending_upload_retention_hours),
        message_retention_days: parsed(lookup(MESSAGE_RETENTION)),
        attachment_retention_days: parsed(lookup(ATTACHMENT_RETENTION)),
        audit_log_retention_days: parsed(lookup(AUDIT_LOG_RETENTION)),
        instance_storage_quota_bytes: parsed(lookup(INSTANCE_STORAGE_QUOTA)),
        link_previews_enabled: parsed(lookup(LINK_PREVIEWS_ENABLED))
            .unwrap_or(defaults.link_previews_enabled),
    })
}

pub async fn media_owners(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<u64>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "SELECT ?1
         UNION SELECT id FROM guilds WHERE owner_id = ?1
         UNION SELECT bot_user_id FROM applications WHERE owner_id = ?1
         UNION SELECT id FROM dm_channels WHERE owner_id = ?1",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id as u64).collect())
}

pub async fn attachment_bytes(pool: &SqlitePool) -> sqlx::Result<i64> {
    let (used,) =
        sqlx::query_as::<_, (i64,)>("SELECT COALESCE(SUM(size_bytes), 0) FROM attachments")
            .fetch_one(pool)
            .await?;
    Ok(used)
}

pub async fn privacy_notice(pool: &SqlitePool) -> sqlx::Result<PrivacyNotice> {
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT key, value FROM instance_settings WHERE key IN (?, ?)",
    )
    .bind(PRIVACY_POLICY)
    .bind(PRIVACY_POLICY_UPDATED_AT)
    .fetch_all(pool)
    .await?;
    let lookup = |key: &str| rows.iter().find(|(name, _)| name == key).map(|(_, v)| v);
    let settings = settings(pool).await?;
    Ok(PrivacyNotice {
        policy: lookup(PRIVACY_POLICY).cloned().unwrap_or_default(),
        updated_at: parsed(lookup(PRIVACY_POLICY_UPDATED_AT)),
        message_retention_days: settings.message_retention_days,
        attachment_retention_days: settings.attachment_retention_days,
        audit_log_retention_days: settings.audit_log_retention_days,
        pending_upload_retention_hours: settings.pending_upload_retention_hours,
    })
}

pub async fn save_privacy_policy(pool: &SqlitePool, policy: &str, now: i64) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    for (key, value) in [
        (PRIVACY_POLICY, policy.to_string()),
        (PRIVACY_POLICY_UPDATED_AT, now.to_string()),
    ] {
        sqlx::query(
            "INSERT INTO instance_settings (key, value) VALUES (?, ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(value)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn save_settings(pool: &SqlitePool, settings: &InstanceSettings) -> sqlx::Result<()> {
    let entries: [(&str, Option<String>); 10] = [
        (
            REGISTRATION_MODE,
            Some(settings.registration_mode.as_str().to_string()),
        ),
        (
            DEFAULT_STORAGE_QUOTA,
            settings.default_storage_quota_bytes.map(|v| v.to_string()),
        ),
        (MAX_FILE_BYTES, Some(settings.max_file_bytes.to_string())),
        (
            MAX_GUILDS_PER_USER,
            settings.max_guilds_per_user.map(|v| v.to_string()),
        ),
        (
            PENDING_UPLOAD_RETENTION,
            Some(settings.pending_upload_retention_hours.to_string()),
        ),
        (
            MESSAGE_RETENTION,
            settings.message_retention_days.map(|v| v.to_string()),
        ),
        (
            ATTACHMENT_RETENTION,
            settings.attachment_retention_days.map(|v| v.to_string()),
        ),
        (
            AUDIT_LOG_RETENTION,
            settings.audit_log_retention_days.map(|v| v.to_string()),
        ),
        (
            INSTANCE_STORAGE_QUOTA,
            settings.instance_storage_quota_bytes.map(|v| v.to_string()),
        ),
        (
            LINK_PREVIEWS_ENABLED,
            Some(settings.link_previews_enabled.to_string()),
        ),
    ];
    let mut tx = begin_immediate(pool).await?;
    for (key, value) in entries {
        match value {
            Some(value) => {
                sqlx::query(
                    "INSERT INTO instance_settings (key, value) VALUES (?, ?)
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                )
                .bind(key)
                .bind(value)
                .execute(&mut *tx)
                .await?;
            }
            None => {
                sqlx::query("DELETE FROM instance_settings WHERE key = ?")
                    .bind(key)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    tx.commit().await
}

pub async fn ai_settings<'a, E: SqliteExecutor<'a>>(
    executor: E,
) -> sqlx::Result<InstanceAiSettings> {
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT key, value FROM instance_settings WHERE key IN (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(INSTANCE_AI_ENABLED)
    .bind(INSTANCE_AI_ENDPOINT)
    .bind(INSTANCE_AI_MODEL)
    .bind(INSTANCE_AI_SUMMARY_WINDOW)
    .bind(INSTANCE_AI_SUMMARY_BURST)
    .bind(INSTANCE_AI_SUMMARY_RETENTION)
    .bind(INSTANCE_AI_AUTOMOD)
    .bind(INSTANCE_AI_EXTERNAL)
    .bind(INSTANCE_AI_EXTERNAL_CONFIRMED)
    .bind(INSTANCE_AI_EXTERNAL_EPOCH)
    .bind(INSTANCE_AI_EXTERNAL_SERVICE)
    .fetch_all(executor)
    .await?;
    let lookup = |key: &str| rows.iter().find(|(name, _)| name == key).map(|(_, v)| v);
    let defaults = InstanceAiSettings::default();
    let number = |key: &str, fallback: u32| {
        lookup(key)
            .and_then(|raw| raw.parse::<u32>().ok())
            .unwrap_or(fallback)
    };
    let on = |key: &str| lookup(key).is_some_and(|raw| raw == "true");
    Ok(InstanceAiSettings {
        enabled: on(INSTANCE_AI_ENABLED),
        endpoint: lookup(INSTANCE_AI_ENDPOINT).cloned(),
        model: lookup(INSTANCE_AI_MODEL).cloned(),
        summary_window_minutes: number(INSTANCE_AI_SUMMARY_WINDOW, defaults.summary_window_minutes),
        summary_burst_messages: number(INSTANCE_AI_SUMMARY_BURST, defaults.summary_burst_messages),
        summary_retention_days: number(
            INSTANCE_AI_SUMMARY_RETENTION,
            defaults.summary_retention_days,
        ),
        automod: on(INSTANCE_AI_AUTOMOD),
        external: on(INSTANCE_AI_EXTERNAL),
        external_confirmed: on(INSTANCE_AI_EXTERNAL_CONFIRMED),
        external_epoch: lookup(INSTANCE_AI_EXTERNAL_EPOCH)
            .and_then(|raw| raw.parse().ok())
            .unwrap_or_default(),
        external_service: lookup(INSTANCE_AI_EXTERNAL_SERVICE).cloned(),
    })
}

pub async fn save_ai_settings(
    pool: &SqlitePool,
    settings: &InstanceAiSettings,
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    write_ai_settings(&mut tx, settings).await?;
    tx.commit().await
}

pub async fn change_ai_settings(
    pool: &SqlitePool,
    read: &InstanceAiSettings,
    next: &InstanceAiSettings,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    if ai_settings(&mut *tx).await? != *read {
        tx.rollback().await?;
        return Ok(false);
    }
    write_ai_settings(&mut tx, next).await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn forget_external_ai_in(database: &Path) -> sqlx::Result<bool> {
    let mut connection = SqliteConnectOptions::new()
        .filename(database)
        .create_if_missing(false)
        .connect()
        .await?;
    let known: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'instance_settings')",
    )
    .fetch_one(&mut connection)
    .await?;
    let forgotten = known
        && sqlx::query("DELETE FROM instance_settings WHERE key = ? AND value = 'true'")
            .bind(INSTANCE_AI_EXTERNAL_CONFIRMED)
            .execute(&mut connection)
            .await?
            .rows_affected()
            > 0;
    connection.close().await?;
    Ok(forgotten)
}

async fn write_ai_settings(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    settings: &InstanceAiSettings,
) -> sqlx::Result<()> {
    let entries: [(&str, Option<String>); 11] = [
        (INSTANCE_AI_ENABLED, Some(settings.enabled.to_string())),
        (INSTANCE_AI_ENDPOINT, settings.endpoint.clone()),
        (INSTANCE_AI_MODEL, settings.model.clone()),
        (
            INSTANCE_AI_SUMMARY_WINDOW,
            Some(settings.summary_window_minutes.to_string()),
        ),
        (
            INSTANCE_AI_SUMMARY_BURST,
            Some(settings.summary_burst_messages.to_string()),
        ),
        (
            INSTANCE_AI_SUMMARY_RETENTION,
            Some(settings.summary_retention_days.to_string()),
        ),
        (INSTANCE_AI_AUTOMOD, Some(settings.automod.to_string())),
        (INSTANCE_AI_EXTERNAL, Some(settings.external.to_string())),
        (
            INSTANCE_AI_EXTERNAL_CONFIRMED,
            Some(settings.external_confirmed.to_string()),
        ),
        (
            INSTANCE_AI_EXTERNAL_EPOCH,
            Some(settings.external_epoch.to_string()),
        ),
        (
            INSTANCE_AI_EXTERNAL_SERVICE,
            settings.external_service.clone(),
        ),
    ];
    for (key, value) in entries {
        match value {
            Some(value) => {
                sqlx::query(
                    "INSERT INTO instance_settings (key, value) VALUES (?, ?)
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                )
                .bind(key)
                .bind(value)
                .execute(&mut **tx)
                .await?;
            }
            None => {
                sqlx::query("DELETE FROM instance_settings WHERE key = ?")
                    .bind(key)
                    .execute(&mut **tx)
                    .await?;
            }
        }
    }
    Ok(())
}

pub async fn create_invite(
    pool: &SqlitePool,
    code: &str,
    created_by: Option<UserId>,
    max_uses: Option<i64>,
    expires_at: Option<i64>,
) -> sqlx::Result<InstanceInvite> {
    let row = sqlx::query_as::<_, InviteRow>(
        "INSERT INTO instance_invites (code, created_by, max_uses, expires_at)
         VALUES (?, ?, ?, ?)
         RETURNING code, created_by, max_uses, uses, expires_at, created_at",
    )
    .bind(code)
    .bind(created_by.map(|id| id.as_u64() as i64))
    .bind(max_uses)
    .bind(expires_at)
    .fetch_one(pool)
    .await?;
    Ok(map_invite(row))
}

pub async fn invites(pool: &SqlitePool) -> sqlx::Result<Vec<InstanceInvite>> {
    let rows = sqlx::query_as::<_, InviteRow>(
        "SELECT code, created_by, max_uses, uses, expires_at, created_at
         FROM instance_invites
         ORDER BY created_at DESC, code
         LIMIT ?",
    )
    .bind(INVITE_LIST_LIMIT)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_invite).collect())
}

pub async fn revoke_invite(pool: &SqlitePool, code: &str) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM instance_invites WHERE code = ?")
        .bind(code)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected() == 1)
}

pub async fn invite_usable(pool: &SqlitePool, code: &str, now: i64) -> sqlx::Result<bool> {
    let found = sqlx::query_scalar::<_, i64>(
        "SELECT 1 FROM instance_invites
         WHERE code = ?
           AND (expires_at IS NULL OR expires_at > ?)
           AND (max_uses IS NULL OR uses < max_uses)",
    )
    .bind(code)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InviteRegistration {
    Registered,
    Refused,
    Twin,
}

pub async fn register_with_invite(
    pool: &SqlitePool,
    code: &str,
    account: &users::NewAccount<'_>,
    now: i64,
) -> sqlx::Result<InviteRegistration> {
    let mut tx = begin_immediate(pool).await?;
    let redeemed = sqlx::query_as::<_, (String,)>(
        "UPDATE instance_invites SET uses = uses + 1
         WHERE code = ?
           AND (expires_at IS NULL OR expires_at > ?)
           AND (max_uses IS NULL OR uses < max_uses)
         RETURNING code",
    )
    .bind(code)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?;
    if redeemed.is_none() {
        tx.rollback().await?;
        return Ok(InviteRegistration::Refused);
    }
    if users::twin_exists(&mut tx, account.username, users::Bearer::Newcomer).await? {
        tx.rollback().await?;
        return Ok(InviteRegistration::Twin);
    }
    users::write_account(&mut tx, account).await?;
    tx.commit().await?;
    Ok(InviteRegistration::Registered)
}

pub async fn account(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<AccountFlags>> {
    let row = sqlx::query_as::<_, (i64, i64, Option<i64>, i64, Option<i64>, i64)>(
        "SELECT is_instance_admin, is_disabled, deleted_at, storage_used_bytes, storage_quota_bytes,
                totp_enabled
         FROM users WHERE id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(admin, disabled, deleted_at, used, quota, totp)| AccountFlags {
            is_instance_admin: admin != 0,
            is_disabled: disabled != 0,
            deleted: deleted_at.is_some(),
            storage_used_bytes: used,
            storage_quota_bytes: quota,
            totp_enabled: totp != 0,
        },
    ))
}

pub async fn set_admin_by_username(
    pool: &SqlitePool,
    username: &str,
    admin: bool,
) -> sqlx::Result<Option<UserId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "UPDATE users SET is_instance_admin = ?
         WHERE username = ? COLLATE NOCASE AND deleted_at IS NULL AND is_system = 0
         RETURNING id",
    )
    .bind(admin)
    .bind(username)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| UserId::from_u64(id as u64)))
}

pub async fn counts(pool: &SqlitePool) -> sqlx::Result<InstanceCounts> {
    let (users, disabled_users, deleted_users, admins) = sqlx::query_as::<_, (i64, i64, i64, i64)>(
        "SELECT
                 COUNT(*) FILTER (WHERE deleted_at IS NULL),
                 COUNT(*) FILTER (WHERE deleted_at IS NULL AND is_disabled = 1),
                 COUNT(*) FILTER (WHERE deleted_at IS NOT NULL),
                 COUNT(*) FILTER (WHERE deleted_at IS NULL AND is_instance_admin = 1)
             FROM users WHERE is_system = 0",
    )
    .fetch_one(pool)
    .await?;
    let (guilds,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM guilds WHERE id <> 0")
        .fetch_one(pool)
        .await?;
    let (channels,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM channels WHERE guild_id <> 0")
            .fetch_one(pool)
            .await?;
    let (messages,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT (SELECT COUNT(*) FROM messages WHERE deleted = 0)
              - (SELECT COUNT(*) FROM messages WHERE deleted = 0 AND channel_id IN {ERASED_ROOMS})"
    ))
    .fetch_one(pool)
    .await?;
    let (attachments, attachment_bytes) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COUNT(*), COALESCE(SUM(size_bytes), 0) FROM attachments",
    )
    .fetch_one(pool)
    .await?;
    let (page_count,) = sqlx::query_as::<_, (i64,)>("PRAGMA page_count")
        .fetch_one(pool)
        .await?;
    let (page_size,) = sqlx::query_as::<_, (i64,)>("PRAGMA page_size")
        .fetch_one(pool)
        .await?;
    Ok(InstanceCounts {
        users,
        disabled_users,
        deleted_users,
        admins,
        guilds,
        channels,
        messages,
        attachments,
        attachment_bytes,
        database_bytes: page_count.saturating_mul(page_size),
    })
}

fn like_pattern(raw: &str) -> String {
    let escaped: String = raw
        .chars()
        .flat_map(|c| match c {
            '%' | '_' | '\\' => vec!['\\', c],
            other => vec![other],
        })
        .collect();
    format!("%{escaped}%")
}

pub async fn admin_users(
    pool: &SqlitePool,
    query: Option<&str>,
    limit: i64,
    offset: i64,
) -> sqlx::Result<Vec<AdminUser>> {
    let pattern = query
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(like_pattern);
    let rows = sqlx::query_as::<_, AdminUserRow>(&format!(
        "SELECT {ADMIN_USER_COLUMNS} FROM users u
         WHERE u.is_system = 0
           AND (? IS NULL OR u.username LIKE ? ESCAPE '\\' OR u.display_name LIKE ? ESCAPE '\\')
         ORDER BY u.deleted_at IS NOT NULL, u.username COLLATE NOCASE
         LIMIT ? OFFSET ?"
    ))
    .bind(pattern.as_deref())
    .bind(pattern.as_deref())
    .bind(pattern.as_deref())
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_admin_user).collect())
}

pub async fn admin_user<'c>(
    executor: impl SqliteExecutor<'c>,
    user_id: UserId,
) -> sqlx::Result<Option<AdminUser>> {
    let row = sqlx::query_as::<_, AdminUserRow>(&format!(
        "SELECT {ADMIN_USER_COLUMNS} FROM users u WHERE u.id = ?"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_optional(executor)
    .await?;
    Ok(row.map(map_admin_user))
}

pub async fn update_admin_user(
    pool: &SqlitePool,
    user_id: UserId,
    patch: &AdminUserPatch,
) -> sqlx::Result<Option<AdminUser>> {
    let mut tx = begin_immediate(pool).await?;
    let updated = sqlx::query(
        "UPDATE users SET
             is_disabled = COALESCE(?, is_disabled),
             storage_quota_bytes = CASE WHEN ? THEN ? ELSE storage_quota_bytes END
         WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(patch.is_disabled)
    .bind(patch.storage_quota_bytes.is_some())
    .bind(patch.storage_quota_bytes.flatten())
    .bind(user_id.as_u64() as i64)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        tx.rollback().await?;
        return Ok(None);
    }
    let user = admin_user(&mut *tx, user_id).await?;
    tx.commit().await?;
    Ok(user)
}

pub async fn admin_guilds(pool: &SqlitePool) -> sqlx::Result<Vec<AdminGuild>> {
    let rows = sqlx::query_as::<_, AdminGuildRow>(
        "SELECT g.id, g.name, g.owner_id, g.icon_path, g.banner_path,
                u.username, u.display_name, u.avatar_path, u.banner_path, u.bio,
                (SELECT COUNT(*) FROM guild_members m WHERE m.guild_id = g.id),
                (SELECT COUNT(*) FROM channels c WHERE c.guild_id = g.id),
                (SELECT COUNT(*) FROM messages msg JOIN channels c ON c.id = msg.channel_id
                 WHERE c.guild_id = g.id AND msg.deleted = 0)
         FROM guilds g
         LEFT JOIN users u ON u.id = g.owner_id
         WHERE g.id <> 0
         ORDER BY g.id
         LIMIT ?",
    )
    .bind(GUILD_LIST_LIMIT)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                name,
                owner_id,
                icon,
                banner_url,
                username,
                display_name,
                avatar,
                banner,
                bio,
                members,
                channels,
                messages,
            )| {
                let owner = username.map(|username| {
                    map_columns((owner_id, username, display_name, avatar, banner, bio))
                });
                AdminGuild {
                    guild: Guild {
                        id: GuildId::from_u64(id as u64),
                        name,
                        owner_id: UserId::from_u64(owner_id as u64),
                        icon_url: icon,
                        banner_url,
                        summaries_enabled: false,
                    },
                    owner,
                    members,
                    channels,
                    messages,
                }
            },
        )
        .collect())
}

pub async fn owned_guild_count(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<i64> {
    let (count,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM guilds WHERE owner_id = ?")
        .bind(user_id.as_u64() as i64)
        .fetch_one(pool)
        .await?;
    Ok(count)
}

pub async fn delete_account(
    pool: &SqlitePool,
    user_id: UserId,
    tombstone: &str,
    display_name: &str,
    now: i64,
) -> sqlx::Result<AccountDeletion> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let current = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT avatar_path, banner_path FROM users WHERE id = ? AND deleted_at IS NULL AND is_system = 0",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((avatar_path, banner_path)) = current else {
        tx.rollback().await?;
        return Ok(AccountDeletion::Unknown);
    };
    let (owned,) = sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM guilds WHERE owner_id = ?")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if owned > 0 {
        tx.rollback().await?;
        return Ok(AccountDeletion::OwnsGuilds);
    }
    let guild_ids: Vec<GuildId> = sqlx::query_as::<_, (i64,)>(
        "SELECT guild_id FROM guild_members WHERE user_id = ? ORDER BY guild_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(guild_id,)| GuildId::from_u64(guild_id as u64))
    .collect();
    let mut contacts: Vec<UserId> = sqlx::query_as::<_, (i64,)>(
        "SELECT target_id FROM relationships WHERE user_id = ?
         UNION
         SELECT user_id FROM relationships WHERE target_id = ?
         UNION
         SELECT r.user_id FROM dm_recipients r
         WHERE r.user_id <> ? AND r.dm_id IN (SELECT dm_id FROM dm_recipients WHERE user_id = ?)",
    )
    .bind(id)
    .bind(id)
    .bind(id)
    .bind(id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(other,)| UserId::from_u64(other as u64))
    .collect();
    contacts.sort();
    contacts.dedup();
    let mut media_paths: Vec<String> = sqlx::query_as::<_, (String,)>(
        "SELECT guild_avatar_path FROM guild_members
         WHERE user_id = ? AND guild_avatar_path IS NOT NULL",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(path,)| path)
    .collect();
    media_paths.extend(avatar_path);
    media_paths.extend(banner_path);
    let close_friend_owners = super::close_friends::forget_user(&mut tx, user_id).await?;
    let online_alert_owners = super::online_alerts::forget_user(&mut tx, user_id).await?;
    super::family::cancel_code(&mut *tx, user_id).await?;
    let family = super::family::end_all(&mut *tx, user_id).await?;
    super::e2ee_keys::forget(&mut tx, user_id).await?;
    let notes = sqlx::query_as::<_, (String, Option<String>)>(
        "DELETE FROM attachments
         WHERE dm_message_id IN (
             SELECT m.id FROM dm_messages m
             JOIN dm_channels d ON d.id = m.dm_id
             WHERE d.saved_notes = 1 AND d.owner_id = ?)
         RETURNING stored_name, thumb_path",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    for statement in [
        "DELETE FROM dm_messages
         WHERE dm_id IN (SELECT r.dm_id FROM dm_recipients r
                         JOIN dm_recipients s ON s.dm_id = r.dm_id
                         JOIN users u ON u.id = s.user_id AND u.is_system = 1
                         WHERE r.user_id = ?1)",
        "DELETE FROM dm_channels
         WHERE is_group = 0
           AND id IN (SELECT r.dm_id FROM dm_recipients r
                      JOIN dm_recipients s ON s.dm_id = r.dm_id
                      JOIN users u ON u.id = s.user_id AND u.is_system = 1
                      WHERE r.user_id = ?1)",
        "DELETE FROM dm_messages
         WHERE dm_id IN (SELECT id FROM dm_channels WHERE saved_notes = 1 AND owner_id = ?1)",
        "DELETE FROM dm_channels WHERE saved_notes = 1 AND owner_id = ?1",
    ] {
        sqlx::query(statement).bind(id).execute(&mut *tx).await?;
    }
    for statement in [
        "DELETE FROM sessions WHERE user_id = ?1",
        "DELETE FROM voice_places WHERE user_id = ?1",
        "DELETE FROM user_backup_codes WHERE user_id = ?1",
        "DELETE FROM login_devices WHERE user_id = ?1",
        "DELETE FROM relationships WHERE user_id = ?1 OR target_id = ?1",
        "DELETE FROM user_ignores WHERE user_id = ?1 OR target_user_id = ?1",
        "DELETE FROM channel_overwrites WHERE target_kind = 'member' AND target_id = ?1",
        "DELETE FROM guild_members WHERE user_id = ?1",
        "DELETE FROM guild_boost_rests WHERE user_id = ?1",
        "DELETE FROM guild_member_sanctions WHERE user_id = ?1",
        "DELETE FROM channel_read_states WHERE user_id = ?1",
        "DELETE FROM dm_read_states WHERE user_id = ?1",
        "DELETE FROM bookmarks WHERE user_id = ?1",
        "DELETE FROM message_reminders WHERE user_id = ?1",
        "UPDATE attachments SET scheduled_message_id = NULL
         WHERE scheduled_message_id IN (SELECT id FROM scheduled_messages WHERE author_id = ?1)",
        "DELETE FROM scheduled_messages WHERE author_id = ?1",
        "DELETE FROM poll_votes WHERE user_id = ?1",
        "DELETE FROM dm_recipients
         WHERE user_id = ?1 AND dm_id IN (SELECT id FROM dm_channels WHERE is_group = 1)",
        "UPDATE dm_channels
         SET owner_id = (SELECT MIN(r.user_id) FROM dm_recipients r WHERE r.dm_id = dm_channels.id)
         WHERE owner_id = ?1",
        "DELETE FROM user_notes WHERE owner_id = ?1 OR target_id = ?1",
        "DELETE FROM guild_event_rsvps WHERE user_id = ?1",
        "DELETE FROM system_notice_cards WHERE user_id = ?1",
        "DELETE FROM push_subscriptions WHERE user_id = ?1",
        "DELETE FROM stage_speakers WHERE user_id = ?1",
        "DELETE FROM user_gif_favorites WHERE user_id = ?1",
        "DELETE FROM instance_gifs WHERE uploader_id = ?1",
        "DELETE FROM guild_onboarding_answers WHERE user_id = ?1",
        "DELETE FROM guild_applications WHERE user_id = ?1",
        "UPDATE guild_applications SET reviewer_id = NULL WHERE reviewer_id = ?1",
        "UPDATE guild_applications SET contacted_by = NULL WHERE contacted_by = ?1",
        "UPDATE guild_guides SET author_id = NULL WHERE author_id = ?1",
        "DELETE FROM user_guild_channel_prefs WHERE user_id = ?1",
        "DELETE FROM user_keybinds WHERE user_id = ?1",
        "DELETE FROM account_tokens WHERE user_id = ?1",
        "DELETE FROM user_passkeys WHERE user_id = ?1",
        "DELETE FROM webauthn_challenges WHERE user_id = ?1",
        "DELETE FROM qr_logins WHERE scanner_id = ?1",
        "DELETE FROM account_safety WHERE user_id = ?1",
        "DELETE FROM family_codes WHERE youth_id = ?1",
        "DELETE FROM family_events WHERE kind = 'friend' AND subject_id = ?1",
        "DELETE FROM application_discovery
         WHERE application_id IN (SELECT id FROM applications WHERE owner_id = ?1)",
        "UPDATE channel_follows SET created_by = NULL WHERE created_by = ?1",
        "UPDATE announcement_publications SET published_by = NULL WHERE published_by = ?1",
        "UPDATE guild_stickers SET creator_id = NULL WHERE creator_id = ?1",
        "UPDATE message_forwards SET source_author_id = NULL, author_name = '' WHERE source_author_id = ?1",
        "DELETE FROM chess_exercises WHERE user_id = ?1",
        "DELETE FROM chess_game_reviews
         WHERE result_id IN (
             SELECT r.id FROM activity_results r
             JOIN chess_game_reviews c ON c.result_id = r.id
             WHERE json_type(r.summary, '$.seats') = 'array' AND EXISTS (
                 SELECT 1 FROM json_each(r.summary, '$.seats') s
                 WHERE s.value = CAST(?1 AS TEXT)))",
    ] {
        sqlx::query(statement).bind(id).execute(&mut *tx).await?;
    }
    let mut stale_summaries: Vec<(GuildId, ChannelId)> = Vec::new();
    for (guild_id, channel_id) in sqlx::query_as::<_, (i64, i64)>(
        "UPDATE channel_summaries SET stale = 1
         WHERE stale = 0 AND EXISTS (
             SELECT 1 FROM messages m
             WHERE m.channel_id = channel_summaries.channel_id AND m.author_id = ?1
               AND m.thread_id IS NULL
               AND m.id BETWEEN channel_summaries.first_message_id AND channel_summaries.last_message_id)
         RETURNING guild_id, channel_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?
    {
        let pair = (
            GuildId::from_u64(guild_id as u64),
            ChannelId::from_u64(channel_id as u64),
        );
        if !stale_summaries.contains(&pair) {
            stale_summaries.push(pair);
        }
    }
    let renamed_notices = sqlx::query_as::<_, (i64, i64)>(
        "UPDATE dm_messages SET content = ? WHERE author_id = ? AND group_event IS NOT NULL
         RETURNING id, dm_id",
    )
    .bind(display_name)
    .bind(id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(message_id, dm_id)| {
        (
            MessageId::from_u64(message_id as u64),
            ChannelId::from_u64(dm_id as u64),
        )
    })
    .collect();
    super::preferences::erase(&mut tx, user_id).await?;
    super::full_profile::erase(&mut tx, user_id).await?;
    let marketplace_files = super::marketplace::erase(&mut tx, user_id, now).await?;
    let pending = sqlx::query_as::<_, (String, Option<String>)>(
        "DELETE FROM attachments
         WHERE uploader_id = ? AND message_id IS NULL AND dm_message_id IS NULL
         RETURNING stored_name, thumb_path",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE users SET
             username = ?,
             username_canonical = NULL,
             password_hash = '!',
             display_name = ?,
             avatar_path = NULL,
             banner_path = NULL,
             bio = NULL,
             custom_status = NULL,
             custom_status_text = NULL,
             custom_status_emoji = NULL,
             custom_status_expires_at = NULL,
             is_instance_admin = 0,
             is_disabled = 1,
             storage_quota_bytes = NULL,
             totp_secret = NULL,
             totp_enabled = 0,
             totp_last_step = 0,
             email = NULL,
             email_verified_at = NULL,
             pending_email = NULL,
             deleted_at = ?
         WHERE id = ?",
    )
    .bind(tombstone)
    .bind(display_name)
    .bind(now)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut stored = flatten_names(pending);
    stored.extend(flatten_names(notes));
    Ok(AccountDeletion::Deleted(Box::new(DeletedAccount {
        guild_ids,
        contacts,
        stored,
        media_paths,
        close_friend_owners,
        online_alert_owners,
        family,
        stale_summaries,
        renamed_notices,
        marketplace_files,
    })))
}

pub async fn referenced_files(pool: &SqlitePool) -> sqlx::Result<HashSet<String>> {
    let rows = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT stored_name, thumb_path FROM attachments",
    )
    .fetch_all(pool)
    .await?;
    Ok(flatten_names(rows).into_iter().collect())
}

pub async fn avatar_paths(pool: &SqlitePool) -> sqlx::Result<HashSet<String>> {
    let rows = sqlx::query_as::<_, (String,)>(
        "SELECT avatar_path FROM users WHERE avatar_path IS NOT NULL
         UNION SELECT banner_path FROM users WHERE banner_path IS NOT NULL
         UNION SELECT icon_path FROM guilds WHERE icon_path IS NOT NULL
         UNION SELECT banner_path FROM guilds WHERE banner_path IS NOT NULL
         UNION SELECT guild_avatar_path FROM guild_members WHERE guild_avatar_path IS NOT NULL
         UNION SELECT icon_path FROM dm_channels WHERE icon_path IS NOT NULL",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(path,)| path).collect())
}

pub async fn snapshot_into(pool: &SqlitePool, target: &Path) -> sqlx::Result<()> {
    sqlx::query("VACUUM INTO ?")
        .bind(target.to_string_lossy().into_owned())
        .execute(pool)
        .await?;
    Ok(())
}
