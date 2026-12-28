use super::begin_immediate;
use rcord_proto::identity::{AppIcon, TypingIndicator};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use rcord_proto::preferences::{
    pruned_guild_folders, AvatarMotion, DmPrivacy, FriendRequestPrivacy, GuildFolder,
    NotificationLevel, NotificationScope, NotificationSetting, NotificationTarget, StreamerMode,
    Theme, UiPreferences, UserSettings, DEFAULT_FONT_SCALE, DEFAULT_PTT_RELEASE_MS,
    MAX_NOTIFICATION_SETTINGS,
};
use sqlx::{SqliteConnection, SqlitePool};
use std::collections::{BTreeMap, HashSet};

type UiRow = (
    String,
    i64,
    i64,
    String,
    i64,
    f64,
    Option<i64>,
    String,
    String,
    i64,
    i64,
    i64,
    i64,
    String,
    String,
    i64,
);

type NotificationRow = (String, i64, String, Option<i64>, i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateOutcome {
    Applied,
    TooManySettings,
}

#[derive(Clone, Copy, Debug)]
pub struct SettingsUpdate<'a> {
    pub ui: Option<&'a UiPreferences>,
    pub notifications: &'a [NotificationSetting],
    pub reset: &'a [NotificationTarget],
    pub now: i64,
}

fn scope_key(target: NotificationTarget) -> i64 {
    match target.scope {
        NotificationScope::Global => 0,
        NotificationScope::Guild | NotificationScope::Channel | NotificationScope::Dm => {
            target.scope_id.map_or(0, |id| id.as_u64() as i64)
        }
    }
}

fn map_ui(row: UiRow) -> UiPreferences {
    let (
        theme,
        font_scale,
        ptt_enabled,
        ptt_key,
        ptt_release_ms,
        vad_threshold,
        accent_color,
        dm_privacy,
        friend_request_privacy,
        dnd_allow_close_friends,
        receive_system_announcements,
        onboarding_completed,
        data_saver_mode,
        guild_folders,
        user_volumes,
        updated_at,
    ) = row;
    UiPreferences {
        theme: Theme::parse(&theme).unwrap_or_default(),
        font_scale: u16::try_from(font_scale).unwrap_or(DEFAULT_FONT_SCALE),
        ptt_enabled: ptt_enabled != 0,
        ptt_key,
        ptt_release_ms: u16::try_from(ptt_release_ms).unwrap_or(DEFAULT_PTT_RELEASE_MS),
        vad_threshold,
        accent_color: accent_color.and_then(|value| u32::try_from(value).ok()),
        dm_privacy: DmPrivacy::parse(&dm_privacy).unwrap_or_default(),
        friend_request_privacy: FriendRequestPrivacy::parse(&friend_request_privacy)
            .unwrap_or_default(),
        dnd_allow_close_friends: dnd_allow_close_friends != 0,
        receive_system_announcements: receive_system_announcements != 0,
        onboarding_completed: onboarding_completed != 0,
        data_saver_mode: data_saver_mode != 0,
        guild_folders: serde_json::from_str::<Vec<GuildFolder>>(&guild_folders).unwrap_or_default(),
        user_volumes: serde_json::from_str::<BTreeMap<UserId, u16>>(&user_volumes)
            .unwrap_or_default(),
        avatar_motion: None,
        app_icon: None,
        typing_indicator: None,
        friend_online_alerts: true,
        missed_digest: true,
        streamer_mode: None,
        message_requests_offer: false,
        updated_at: (updated_at > 0).then_some(updated_at),
    }
}

fn stored_dm_privacy(level: &str, requests: bool) -> DmPrivacy {
    match DmPrivacy::parse(level) {
        Some(DmPrivacy::GuildMembers) if requests => DmPrivacy::Requests,
        Some(level) => level,
        None => DmPrivacy::default(),
    }
}

fn dm_privacy_columns(level: DmPrivacy) -> (&'static str, bool) {
    match level {
        DmPrivacy::Requests => (DmPrivacy::GuildMembers.as_str(), true),
        other => (other.as_str(), false),
    }
}

pub async fn privacy(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<(DmPrivacy, FriendRequestPrivacy)> {
    let row = sqlx::query_as::<_, (String, String, i64)>(
        "SELECT dm_privacy, friend_request_privacy, dm_requests FROM user_ui_preferences WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    let (dm, friend) = row.map_or_else(Default::default, |(dm, friend, requests)| {
        (
            stored_dm_privacy(&dm, requests != 0),
            FriendRequestPrivacy::parse(&friend).unwrap_or_default(),
        )
    });
    let sheltered = super::safety::is_protected(pool, user_id).await?;
    Ok((if sheltered { dm.sheltered() } else { dm }, friend))
}

fn map_notification(row: NotificationRow) -> Option<NotificationSetting> {
    let (scope, scope_id, level, muted_until, suppress_everyone) = row;
    let scope = NotificationScope::parse(&scope)?;
    let scope_id = match scope {
        NotificationScope::Global => None,
        NotificationScope::Guild | NotificationScope::Channel | NotificationScope::Dm => {
            Some(Snowflake::from_u64(scope_id as u64))
        }
    };
    Some(NotificationSetting {
        scope,
        scope_id,
        level: NotificationLevel::parse(&level)?,
        muted_until,
        suppress_everyone: suppress_everyone != 0,
    })
}

pub async fn ui(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<UiPreferences> {
    let row = sqlx::query_as::<_, UiRow>(
        "SELECT theme, font_scale, ptt_enabled, ptt_key, ptt_release_ms, vad_threshold, accent_color,
                dm_privacy, friend_request_privacy, dnd_allow_close_friends,
                receive_system_announcements, onboarding_completed, data_saver_mode, guild_folders_json,
                user_volumes_json, updated_at
         FROM user_ui_preferences WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    let mut preferences = row.map(map_ui).unwrap_or_default();
    let looks = sqlx::query_as::<
        _,
        (
            Option<String>,
            Option<String>,
            Option<String>,
            i64,
            i64,
            Option<String>,
            i64,
            i64,
        ),
    >(
        "SELECT avatar_motion, app_icon, typing_indicator, friend_online_alerts, missed_digest,
                streamer_mode, dm_requests, dm_requests_offer
         FROM user_ui_preferences WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?
    .unwrap_or((None, None, None, 1, 1, None, 1, 0));
    preferences.avatar_motion = looks.0.as_deref().and_then(AvatarMotion::parse);
    preferences.app_icon = looks.1.as_deref().and_then(AppIcon::parse);
    preferences.typing_indicator = looks.2.as_deref().and_then(TypingIndicator::parse);
    preferences.friend_online_alerts = looks.3 != 0;
    preferences.missed_digest = looks.4 != 0;
    preferences.streamer_mode = looks
        .5
        .as_deref()
        .and_then(|raw| serde_json::from_str::<StreamerMode>(raw).ok());
    preferences.dm_privacy = stored_dm_privacy(preferences.dm_privacy.as_str(), looks.6 != 0);
    preferences.message_requests_offer = looks.7 != 0;
    if !preferences.guild_folders.is_empty() {
        let joined: HashSet<GuildId> =
            sqlx::query_as::<_, (i64,)>("SELECT guild_id FROM guild_members WHERE user_id = ?")
                .bind(user_id.as_u64() as i64)
                .fetch_all(pool)
                .await?
                .into_iter()
                .map(|(id,)| GuildId::from_u64(id as u64))
                .collect();
        preferences.guild_folders =
            pruned_guild_folders(preferences.guild_folders, |id| joined.contains(&id));
    }
    Ok(preferences)
}

pub async fn notifications(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<NotificationSetting>> {
    let rows = sqlx::query_as::<_, NotificationRow>(
        "SELECT s.scope_type, s.scope_id, s.level, s.muted_until, s.suppress_everyone
         FROM user_notification_settings s
         WHERE s.user_id = ?1
           AND (
               s.scope_type = 'global'
               OR (s.scope_type = 'guild' AND EXISTS (
                   SELECT 1 FROM guild_members m
                   WHERE m.guild_id = s.scope_id AND m.user_id = s.user_id
               ))
               OR (s.scope_type = 'channel' AND EXISTS (
                   SELECT 1 FROM channels c
                   JOIN guild_members m ON m.guild_id = c.guild_id
                   WHERE c.id = s.scope_id AND m.user_id = s.user_id
               ))
               OR (s.scope_type = 'dm' AND EXISTS (
                   SELECT 1 FROM dm_recipients r
                   WHERE r.dm_id = s.scope_id AND r.user_id = s.user_id
               ))
           )
         ORDER BY CASE s.scope_type WHEN 'global' THEN 0 WHEN 'guild' THEN 1 WHEN 'channel' THEN 2 ELSE 3 END,
                  s.scope_id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_notification).collect())
}

pub async fn settings(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<UserSettings> {
    Ok(UserSettings {
        ui: ui(pool, user_id).await?,
        notifications: notifications(pool, user_id).await?,
    })
}

pub async fn update(
    pool: &SqlitePool,
    user_id: UserId,
    update: SettingsUpdate<'_>,
) -> sqlx::Result<UpdateOutcome> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    if let Some(ui) = update.ui {
        let (dm_privacy, dm_requests) = dm_privacy_columns(ui.dm_privacy);
        sqlx::query(
            "INSERT INTO user_ui_preferences
                 (user_id, theme, font_scale, ptt_enabled, ptt_key, ptt_release_ms, vad_threshold, accent_color,
                  dm_privacy, friend_request_privacy, dnd_allow_close_friends,
                  receive_system_announcements, onboarding_completed, data_saver_mode, guild_folders_json,
                  user_volumes_json, avatar_motion, app_icon, typing_indicator,
                  friend_online_alerts, missed_digest, streamer_mode, dm_requests,
                  dm_requests_offer, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (user_id) DO UPDATE SET
                 theme = excluded.theme,
                 font_scale = excluded.font_scale,
                 ptt_enabled = excluded.ptt_enabled,
                 ptt_key = excluded.ptt_key,
                 ptt_release_ms = excluded.ptt_release_ms,
                 vad_threshold = excluded.vad_threshold,
                 accent_color = excluded.accent_color,
                 dm_privacy = excluded.dm_privacy,
                 friend_request_privacy = excluded.friend_request_privacy,
                 dnd_allow_close_friends = excluded.dnd_allow_close_friends,
                 receive_system_announcements = excluded.receive_system_announcements,
                 onboarding_completed = excluded.onboarding_completed,
                 data_saver_mode = excluded.data_saver_mode,
                 guild_folders_json = excluded.guild_folders_json,
                 user_volumes_json = excluded.user_volumes_json,
                 avatar_motion = excluded.avatar_motion,
                 app_icon = excluded.app_icon,
                 typing_indicator = excluded.typing_indicator,
                 friend_online_alerts = excluded.friend_online_alerts,
                 missed_digest = excluded.missed_digest,
                 streamer_mode = excluded.streamer_mode,
                 dm_requests = excluded.dm_requests,
                 dm_requests_offer = excluded.dm_requests_offer,
                 updated_at = excluded.updated_at",
        )
        .bind(id)
        .bind(ui.theme.as_str())
        .bind(i64::from(ui.font_scale))
        .bind(i64::from(ui.ptt_enabled))
        .bind(&ui.ptt_key)
        .bind(i64::from(ui.ptt_release_ms))
        .bind(ui.vad_threshold)
        .bind(ui.accent_color.map(i64::from))
        .bind(dm_privacy)
        .bind(ui.friend_request_privacy.as_str())
        .bind(i64::from(ui.dnd_allow_close_friends))
        .bind(i64::from(ui.receive_system_announcements))
        .bind(i64::from(ui.onboarding_completed))
        .bind(i64::from(ui.data_saver_mode))
        .bind(serde_json::to_string(&ui.guild_folders).unwrap_or_else(|_| "[]".into()))
        .bind(serde_json::to_string(&ui.user_volumes).unwrap_or_else(|_| "{}".into()))
        .bind(ui.avatar_motion.map(AvatarMotion::as_str))
        .bind(ui.app_icon.map(AppIcon::as_str))
        .bind(ui.typing_indicator.map(TypingIndicator::as_str))
        .bind(i64::from(ui.friend_online_alerts))
        .bind(i64::from(ui.missed_digest))
        .bind(
            ui.streamer_mode
                .and_then(|mode| serde_json::to_string(&mode).ok()),
        )
        .bind(i64::from(dm_requests))
        .bind(i64::from(ui.message_requests_offer))
        .bind(update.now)
        .execute(&mut *tx)
        .await?;
    }
    for target in update.reset {
        sqlx::query(
            "DELETE FROM user_notification_settings
             WHERE user_id = ? AND scope_type = ? AND scope_id = ?",
        )
        .bind(id)
        .bind(target.scope.as_str())
        .bind(scope_key(*target))
        .execute(&mut *tx)
        .await?;
    }
    for setting in update.notifications {
        sqlx::query(
            "INSERT INTO user_notification_settings
                 (user_id, scope_type, scope_id, level, muted_until, suppress_everyone)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (user_id, scope_type, scope_id) DO UPDATE SET
                 level = excluded.level,
                 muted_until = excluded.muted_until,
                 suppress_everyone = excluded.suppress_everyone",
        )
        .bind(id)
        .bind(setting.scope.as_str())
        .bind(scope_key(setting.target()))
        .bind(setting.level.as_str())
        .bind(setting.muted_until)
        .bind(i64::from(setting.suppress_everyone))
        .execute(&mut *tx)
        .await?;
    }
    let (stored,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM user_notification_settings WHERE user_id = ?",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if stored > MAX_NOTIFICATION_SETTINGS {
        tx.rollback().await?;
        return Ok(UpdateOutcome::TooManySettings);
    }
    tx.commit().await?;
    Ok(UpdateOutcome::Applied)
}

pub async fn expire_mutes(pool: &SqlitePool, now: i64) -> sqlx::Result<Vec<UserId>> {
    let rows = sqlx::query_as::<_, (i64,)>(
        "UPDATE user_notification_settings SET muted_until = NULL
         WHERE muted_until IS NOT NULL AND muted_until <= ?
         RETURNING user_id",
    )
    .bind(now)
    .fetch_all(pool)
    .await?;
    let mut users: Vec<UserId> = rows
        .into_iter()
        .map(|(id,)| UserId::from_u64(id as u64))
        .collect();
    users.sort_unstable();
    users.dedup();
    Ok(users)
}

pub async fn muted_scopes(
    pool: &SqlitePool,
    user_id: UserId,
    now: i64,
) -> sqlx::Result<HashSet<(NotificationScope, i64)>> {
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT scope_type, scope_id FROM user_notification_settings
         WHERE user_id = ? AND muted_until IS NOT NULL AND muted_until > ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(now)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(scope, id)| NotificationScope::parse(&scope).map(|scope| (scope, id)))
        .collect())
}

pub async fn erase(connection: &mut SqliteConnection, user_id: UserId) -> sqlx::Result<()> {
    let id = user_id.as_u64() as i64;
    for statement in [
        "DELETE FROM user_notification_settings WHERE user_id = ?",
        "DELETE FROM user_ui_preferences WHERE user_id = ?",
    ] {
        sqlx::query(statement)
            .bind(id)
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
}
