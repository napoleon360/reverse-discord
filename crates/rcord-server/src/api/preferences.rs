use super::dms::recipient_channel;
use super::guilds::require_member;
use super::roles::listed_channel;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::family::Moment;
use rcord_db::repos::preferences::{self, SettingsUpdate, UpdateOutcome};
use rcord_proto::ids::UserId;
use rcord_proto::preferences::{
    is_accent_color, is_font_scale, is_ptt_key, is_vad_threshold, validated_guild_folders,
    validated_user_volumes, NotificationScope, NotificationSetting, NotificationTarget,
    UiPreferencesPatch, UserSettings, UserSettingsPatch, MAX_MUTED_UNTIL, MAX_NOTIFICATION_CHANGES,
    MAX_PTT_RELEASE_MS, USER_SETTINGS_UPDATE,
};
use rcord_proto::rest::ChannelType;
use rcord_proto::safety::FamilySetting;
use std::collections::HashSet;
use std::time::Duration;

const SETTINGS_LIMIT: u32 = 30;
const SETTINGS_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/settings", get(show).patch(update))
        .route("/users/@me/preferences", get(show).patch(update))
}

fn invalid(reason: &str) -> AppError {
    AppError::BadRequest(reason.into())
}

fn validated_ui(patch: &mut UiPreferencesPatch) -> AppResult<()> {
    if let Some(folders) = patch.guild_folders.as_deref() {
        let kept = validated_guild_folders(folders).map_err(|issue| invalid(&issue.reason()))?;
        patch.guild_folders = Some(kept);
    }
    if let Some(volumes) = patch.user_volumes.as_ref() {
        let kept = validated_user_volumes(volumes).map_err(|issue| invalid(&issue.reason()))?;
        patch.user_volumes = Some(kept);
    }
    if patch.font_scale.is_some_and(|scale| !is_font_scale(scale)) {
        return Err(invalid("font_scale must be 90, 100, 110 or 125"));
    }
    if patch.ptt_key.as_deref().is_some_and(|key| !is_ptt_key(key)) {
        return Err(invalid(
            "ptt_key must be a KeyboardEvent.code of 1 to 32 letters or digits",
        ));
    }
    if patch
        .ptt_release_ms
        .is_some_and(|delay| delay > MAX_PTT_RELEASE_MS)
    {
        return Err(invalid("ptt_release_ms must be between 0 and 500"));
    }
    if patch
        .vad_threshold
        .is_some_and(|threshold| !is_vad_threshold(threshold))
    {
        return Err(invalid("vad_threshold must be between 0 and 1"));
    }
    if patch
        .accent_color
        .flatten()
        .is_some_and(|color| !is_accent_color(color))
    {
        return Err(invalid("accent_color must be between 0 and 16777215"));
    }
    Ok(())
}

async fn validated_target(
    state: &AppState,
    user_id: UserId,
    target: NotificationTarget,
) -> AppResult<()> {
    match (target.scope, target.scope_id) {
        (NotificationScope::Global, None) => Ok(()),
        (NotificationScope::Global, Some(_)) => {
            Err(invalid("a global notification setting has no scope_id"))
        }
        (NotificationScope::Guild | NotificationScope::Channel | NotificationScope::Dm, None) => {
            Err(invalid(
                "a guild, channel or dm notification setting needs a scope_id",
            ))
        }
        (NotificationScope::Dm, Some(dm_id)) => recipient_channel(state, dm_id.as_u64(), user_id)
            .await
            .map(|_| ()),
        (NotificationScope::Guild, Some(guild_id)) => {
            require_member(state, guild_id, user_id).await
        }
        (NotificationScope::Channel, Some(channel_id)) => {
            let channel = listed_channel(state, channel_id.as_u64(), user_id).await?;
            if channel.kind == ChannelType::Category {
                Err(invalid(
                    "notification settings apply to text and voice channels",
                ))
            } else {
                Ok(())
            }
        }
    }
}

fn validated_setting(setting: &NotificationSetting) -> AppResult<()> {
    if setting
        .muted_until
        .is_some_and(|until| !(0..=MAX_MUTED_UNTIL).contains(&until))
    {
        return Err(invalid("muted_until must be a Unix time in seconds"));
    }
    Ok(())
}

async fn validated_patch(
    state: &AppState,
    user_id: UserId,
    patch: &mut UserSettingsPatch,
) -> AppResult<()> {
    if let Some(ui) = patch.ui.as_mut() {
        validated_ui(ui)?;
    }
    if patch.notifications.len() > MAX_NOTIFICATION_CHANGES
        || patch.reset.len() > MAX_NOTIFICATION_CHANGES
    {
        return Err(invalid("at most 100 notification changes per request"));
    }
    let mut seen = HashSet::new();
    for target in patch
        .notifications
        .iter()
        .map(NotificationSetting::target)
        .chain(patch.reset.iter().copied())
    {
        if !seen.insert(target) {
            return Err(invalid("each notification scope may appear only once"));
        }
    }
    for setting in &patch.notifications {
        validated_setting(setting)?;
        validated_target(state, user_id, setting.target()).await?;
    }
    for target in &patch.reset {
        if target.scope == NotificationScope::Global && target.scope_id.is_some() {
            return Err(invalid("a global notification setting has no scope_id"));
        }
        if target.scope != NotificationScope::Global && target.scope_id.is_none() {
            return Err(invalid(
                "a guild, channel or dm notification setting needs a scope_id",
            ));
        }
    }
    Ok(())
}

pub async fn show(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<UserSettings>> {
    Ok(Json(preferences::settings(&state.db.pool, user.id).await?))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Json(mut patch): Json<UserSettingsPatch>,
) -> AppResult<Json<UserSettings>> {
    validated_patch(&state, user.id, &mut patch).await?;
    state.throttle(
        &format!("settings:{}", user.id),
        SETTINGS_LIMIT,
        SETTINGS_WINDOW,
    )?;
    let pool = &state.db.pool;
    let before = preferences::privacy(pool, user.id).await?;
    let merged = match patch.ui.as_ref().filter(|ui| !ui.is_empty()) {
        Some(ui) => Some(ui.apply_to(&preferences::ui(pool, user.id).await?)),
        None => None,
    };
    let outcome = preferences::update(
        pool,
        user.id,
        SettingsUpdate {
            ui: merged.as_ref(),
            notifications: &patch.notifications,
            reset: &patch.reset,
            now: i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX),
        },
    )
    .await?;
    if outcome == UpdateOutcome::TooManySettings {
        return Err(invalid("at most 500 notification settings per account"));
    }
    let after = preferences::privacy(pool, user.id).await?;
    if before != after {
        super::family::witness(&state, user.id, Moment::Setting(FamilySetting::Privacy)).await;
    }
    let settings = preferences::settings(pool, user.id).await?;
    let _ = state.events.send(GatewayEvent::user(
        user.id,
        USER_SETTINGS_UPDATE,
        serde_json::to_value(&settings).unwrap_or_default(),
    ));
    Ok(Json(settings))
}
