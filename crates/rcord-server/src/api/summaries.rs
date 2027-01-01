use super::audit::Audit;
use super::guilds::{announce_update, require_permission};
use super::roles::channel_access;
use crate::ai_place::{Look, Standing};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rcord_common::time::unix_now_secs;
use rcord_db::repos::summaries::{self, AdultSwitch, ReportOutcome};
use rcord_db::repos::{channels, dms, guilds, instance, safety};
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::instance_ai::{AiPause, InstanceAiSettings};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{Channel, ChannelType, Guild};
use rcord_proto::safety::{PROTECTED_ACCOUNT, PROTECTED_ACCOUNT_CODE};
use rcord_proto::summaries::{
    AdultSummariesRequest, ChannelSummaries, GuildSummariesRequest, GuildSummarySettings,
    SummaryQuery, SummaryReportOutcome, SummaryState, SUMMARIES_SECRET, SUMMARIES_SECRET_CODE,
    SUMMARIES_UNAVAILABLE, SUMMARIES_UNAVAILABLE_CODE, SUMMARY_REPORTS_TO_WITHDRAW,
};
use rcord_proto::{Permissions, ProtoError};
use sqlx::SqlitePool;
use std::time::Duration;

const READ_LIMIT: u32 = 60;
const READ_WINDOW: Duration = Duration::from_secs(60);
const REPORT_LIMIT: u32 = 20;
const REPORT_WINDOW: Duration = Duration::from_secs(600);
const SETTING_LIMIT: u32 = 10;
const SETTING_WINDOW: Duration = Duration::from_secs(60);
const SUMMARIES_ARE_OFF: &str = "turn on the conversation summaries first";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/channels/{channel_id}/summaries", get(list))
        .route(
            "/channels/{channel_id}/summaries/{summary_id}",
            delete(withdraw),
        )
        .route(
            "/channels/{channel_id}/summaries/{summary_id}/report",
            post(report),
        )
        .route(
            "/guilds/{guild_id}/summaries",
            get(show_guild).patch(set_guild).put(set_adult_rooms),
        )
}

pub fn unavailable() -> AppError {
    AppError::Refused(ProtoError::new(
        SUMMARIES_UNAVAILABLE_CODE,
        SUMMARIES_UNAVAILABLE,
    ))
}

pub fn summarizable_kind(channel: &Channel) -> bool {
    channel.kind == ChannelType::Text
}

fn reads(channel: &Channel, adult_rooms: bool) -> bool {
    !channel.summaries_disabled && (!channel.nsfw || adult_rooms)
}

pub fn state_of(ai: Standing, guild: &GuildSummarySettings, channel: &Channel) -> SummaryState {
    if !summarizable_kind(channel) {
        SummaryState::Unsupported
    } else if ai == Standing::Off {
        SummaryState::Unavailable
    } else if !guild.enabled {
        SummaryState::GuildOff
    } else if !reads(channel, guild.adult_rooms) {
        SummaryState::ChannelOff
    } else if channel.default_spoiler {
        SummaryState::Spoiler
    } else {
        SummaryState::Active
    }
}

fn empty(
    state: SummaryState,
    ai_pause: Option<AiPause>,
    settings: &InstanceAiSettings,
) -> ChannelSummaries {
    ChannelSummaries {
        state,
        ai_pause,
        topics: Vec::new(),
        has_more: false,
        moderator: false,
        window_minutes: settings.summary_window_minutes,
        burst_messages: settings.summary_burst_messages,
    }
}

async fn refuse_direct(
    state: &AppState,
    channel_id: ChannelId,
    user: &AuthUser,
) -> AppResult<ChannelSummaries> {
    let pool = &state.db.pool;
    if !dms::is_recipient(pool, channel_id, user.id).await? {
        return Err(AppError::NotFound);
    }
    let direct = dms::get(pool, channel_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if direct.is_encrypted {
        return Err(AppError::Refused(ProtoError::new(
            SUMMARIES_SECRET_CODE,
            SUMMARIES_SECRET,
        )));
    }
    let settings = instance::ai_settings(pool).await?;
    Ok(empty(SummaryState::Unsupported, None, &settings))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Query(query): Query<SummaryQuery>,
) -> AppResult<Json<ChannelSummaries>> {
    state.throttle(
        &format!("summaries-read:{}", user.id),
        READ_LIMIT,
        READ_WINDOW,
    )?;
    let pool = &state.db.pool;
    let id = ChannelId::from_u64(channel_id);
    if channels::get(pool, id).await?.is_none() {
        return Ok(Json(refuse_direct(&state, id, &user).await?));
    }
    let access = channel_access(&state, channel_id, user.id).await?;
    let settings = instance::ai_settings(pool).await?;
    let guild = summaries::settings(pool, access.channel.guild_id).await?;
    let ai = state.engine_watch.standing(&settings, Look::PAGE).await;
    let shown = state_of(ai, &guild, &access.channel);
    if shown != SummaryState::Active {
        let ai_pause = ai.pause().filter(|_| shown == SummaryState::GuildOff);
        return Ok(Json(empty(shown, ai_pause, &settings)));
    }
    let moderator = access.granted.contains(Permissions::MANAGE_MESSAGES);
    let (topics, has_more) = summaries::list(
        pool,
        id,
        user.id,
        moderator,
        query.before,
        query.after,
        query.bounded_limit(),
    )
    .await?;
    Ok(Json(ChannelSummaries {
        state: shown,
        ai_pause: ai.pause(),
        topics,
        has_more,
        moderator,
        window_minutes: settings.summary_window_minutes,
        burst_messages: settings.summary_burst_messages,
    }))
}

async fn withdrawn(
    state: &AppState,
    channel: &Channel,
    summary_id: Snowflake,
    actor: UserId,
    reports: u32,
) -> AppResult<()> {
    if !summaries::delete(&state.db.pool, summary_id, channel.id).await? {
        return Err(AppError::NotFound);
    }
    crate::summaries::announce_channel(state, channel.guild_id, channel.id);
    Audit::new(channel.guild_id, actor, AuditActionType::ChannelUpdate)
        .target(channel.id)
        .changes(serde_json::json!({
            "summary_withdrawn": { "id": summary_id, "reports": reports }
        }))
        .record(state)
        .await;
    Ok(())
}

pub async fn report(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, summary_id)): Path<(u64, u64)>,
) -> AppResult<Json<SummaryReportOutcome>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    state.throttle(
        &format!("summary-report:{}", user.id),
        REPORT_LIMIT,
        REPORT_WINDOW,
    )?;
    let summary_id = Snowflake::from_u64(summary_id);
    let outcome = summaries::report(
        &state.db.pool,
        summary_id,
        access.channel.id,
        user.id,
        unix_now_secs() as i64,
    )
    .await?;
    let reports = match outcome {
        ReportOutcome::Missing => return Err(AppError::NotFound),
        ReportOutcome::Counted(count) | ReportOutcome::AlreadyReported(count) => count,
    };
    let moderator = access.granted.contains(Permissions::MANAGE_MESSAGES);
    let withdraw = moderator || i64::from(reports) >= SUMMARY_REPORTS_TO_WITHDRAW;
    if withdraw {
        withdrawn(&state, &access.channel, summary_id, user.id, reports).await?;
    } else if matches!(outcome, ReportOutcome::Counted(_)) {
        crate::summaries::announce_channel(&state, access.channel.guild_id, access.channel.id);
    }
    Ok(Json(SummaryReportOutcome {
        withdrawn: withdraw,
        reports,
    }))
}

pub async fn withdraw(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, summary_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::MANAGE_MESSAGES)?;
    state.throttle(
        &format!("summary-report:{}", user.id),
        REPORT_LIMIT,
        REPORT_WINDOW,
    )?;
    let summary_id = Snowflake::from_u64(summary_id);
    let reports = summaries::get(&state.db.pool, summary_id, access.channel.id, user.id)
        .await?
        .and_then(|summary| summary.report_count)
        .ok_or(AppError::NotFound)?;
    withdrawn(&state, &access.channel, summary_id, user.id, reports).await?;
    Ok("ok")
}

pub async fn set_guild(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<GuildSummariesRequest>,
) -> AppResult<Json<Guild>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let settings = instance::ai_settings(&state.db.pool).await?;
    if body.enabled {
        let ai = state.engine_watch.standing(&settings, Look::PAGE).await;
        if !ai.offered() {
            return Err(unavailable());
        }
    }
    state.throttle(
        &format!("summaries-setting:{}", user.id),
        SETTING_LIMIT,
        SETTING_WINDOW,
    )?;
    let floor = crate::summaries::window_floor(&settings, crate::summaries::now_ms());
    let switched = summaries::set_guild_enabled(
        &state.db.pool,
        guild_id,
        body.enabled,
        floor,
        unix_now_secs() as i64,
    )
    .await?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if switched.changed {
        announce_update(&state, &guild);
        announce_adult_rooms(&state, guild_id).await?;
        for channel_id in switched.cleared {
            crate::summaries::announce_channel(&state, guild_id, channel_id);
        }
        Audit::new(guild_id, user.id, AuditActionType::GuildUpdate)
            .target(guild_id)
            .changes(serde_json::json!({
                "summaries_enabled": { "old": !body.enabled, "new": body.enabled }
            }))
            .record(&state)
            .await;
    }
    Ok(Json(guild))
}

pub async fn show_guild(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildSummarySettings>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    refuse_protected(&state.db.pool, user.id).await?;
    Ok(Json(summaries::settings(&state.db.pool, guild_id).await?))
}

pub async fn set_adult_rooms(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<AdultSummariesRequest>,
) -> AppResult<Json<GuildSummarySettings>> {
    let pool = &state.db.pool;
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    refuse_protected(pool, user.id).await?;
    state.throttle(
        &format!("summaries-setting:{}", user.id),
        SETTING_LIMIT,
        SETTING_WINDOW,
    )?;
    let switched = summaries::set_adult_rooms(
        pool,
        guild_id,
        body.adult_rooms,
        body.updated_at,
        from_now(),
        unix_now_secs() as i64,
    )
    .await?;
    let (settings, cleared) = match switched {
        AdultSwitch::Changed { settings, cleared } => (settings, cleared),
        AdultSwitch::Unchanged(settings) => return Ok(Json(settings)),
        AdultSwitch::ChangedMeanwhile => return Err(super::guide::settings_changed()),
        AdultSwitch::SummariesOff => return Err(AppError::BadRequest(SUMMARIES_ARE_OFF.into())),
    };
    if let Some(guild) = guilds::get(pool, guild_id).await? {
        announce_update(&state, &guild);
    }
    announce_adult_rooms(&state, guild_id).await?;
    for channel_id in cleared {
        crate::summaries::announce_channel(&state, guild_id, channel_id);
    }
    Audit::new(guild_id, user.id, AuditActionType::GuildUpdate)
        .target(guild_id)
        .changes(serde_json::json!({
            "summaries_adult_rooms": { "old": !body.adult_rooms, "new": body.adult_rooms }
        }))
        .record(&state)
        .await;
    Ok(Json(settings))
}

async fn refuse_protected(pool: &SqlitePool, user_id: UserId) -> AppResult<()> {
    if safety::is_protected(pool, user_id).await? {
        return Err(AppError::Refused(ProtoError::new(
            PROTECTED_ACCOUNT_CODE,
            PROTECTED_ACCOUNT,
        )));
    }
    Ok(())
}

async fn announce_adult_rooms(state: &AppState, guild_id: GuildId) -> AppResult<()> {
    for channel in channels::list_guild(&state.db.pool, guild_id).await? {
        if channel.nsfw && channel.kind == ChannelType::Text {
            super::channels::announce_update(state, &channel).await;
        }
    }
    Ok(())
}

pub(super) async fn adult_rooms_summarized(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<bool> {
    let settings = summaries::settings(pool, guild_id).await?;
    Ok(settings.enabled && settings.adult_rooms)
}

fn from_now() -> i64 {
    rcord_proto::summaries::first_id_at(crate::summaries::now_ms()).saturating_sub(1)
}

pub async fn channel_changed(state: &AppState, before: &Channel, after: &Channel) -> AppResult<()> {
    let adult_rooms = (before.nsfw || after.nsfw)
        && summaries::settings(&state.db.pool, after.guild_id)
            .await?
            .adult_rooms;
    let was = !before.default_spoiler && reads(before, adult_rooms);
    let now = !after.default_spoiler && reads(after, adult_rooms);
    if was == now {
        return Ok(());
    }
    let floor = if before.nsfw || after.nsfw {
        from_now()
    } else {
        let settings = instance::ai_settings(&state.db.pool).await?;
        crate::summaries::window_floor(&settings, crate::summaries::now_ms())
    };
    summaries::channel_settled(&state.db.pool, after.id, floor).await?;
    crate::summaries::announce_channel(state, after.guild_id, after.id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text() -> Channel {
        Channel::new(
            ChannelId::from_u64(2),
            GuildId::from_u64(1),
            "general",
            ChannelType::Text,
            None,
            0,
        )
    }

    fn guild(enabled: bool, adult_rooms: bool) -> GuildSummarySettings {
        GuildSummarySettings {
            guild_id: GuildId::from_u64(1),
            enabled,
            adult_rooms,
            updated_at: 0,
        }
    }

    #[test]
    fn a_channel_is_summarized_only_when_every_switch_agrees() {
        let channel = text();
        let on = guild(true, false);
        assert_eq!(
            state_of(Standing::Ready, &on, &channel),
            SummaryState::Active
        );
        assert_eq!(
            state_of(Standing::Off, &on, &channel),
            SummaryState::Unavailable
        );
        for pause in [AiPause::AwaitingAdmin, AiPause::Unverified] {
            assert_eq!(
                state_of(Standing::Paused(pause), &on, &channel),
                SummaryState::Active,
                "what was written stays readable"
            );
        }
        assert_eq!(
            state_of(Standing::Ready, &guild(false, false), &channel),
            SummaryState::GuildOff
        );
        let off = Channel {
            summaries_disabled: true,
            ..text()
        };
        assert_eq!(
            state_of(Standing::Ready, &on, &off),
            SummaryState::ChannelOff
        );
        let spoiled = Channel {
            default_spoiler: true,
            ..text()
        };
        assert_eq!(
            state_of(Standing::Ready, &on, &spoiled),
            SummaryState::Spoiler
        );
        let adult = Channel {
            nsfw: true,
            ..text()
        };
        assert_eq!(
            state_of(Standing::Ready, &on, &adult),
            SummaryState::ChannelOff
        );
        assert_eq!(
            state_of(Standing::Ready, &guild(true, true), &adult),
            SummaryState::Active
        );
        assert_eq!(
            state_of(Standing::Ready, &guild(false, true), &adult),
            SummaryState::GuildOff
        );
        let voice = Channel {
            kind: ChannelType::Voice,
            ..text()
        };
        assert_eq!(
            state_of(Standing::Ready, &on, &voice),
            SummaryState::Unsupported
        );
        let forum = Channel {
            kind: ChannelType::Forum,
            ..text()
        };
        assert_eq!(
            state_of(Standing::Ready, &on, &forum),
            SummaryState::Unsupported
        );
    }
}
