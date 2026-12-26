use super::audit::Audit;
use super::guilds::require_permission;
use crate::auth::AuthUser;
use crate::automod_watch::joins_within;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::automod::{self as rules, Lockdown};
use rcord_db::repos::guilds;
use rcord_proto::automod::{
    raid_reached, AutomodRule, AutomodTrigger, RaidState, AUTOMOD_DEFAULT_LOCKDOWN_SECS,
    AUTOMOD_DEFAULT_RAID_WINDOW_SECS, GUILD_RAID_UPDATE, INVITES_PAUSED, INVITES_PAUSED_CODE,
    NEWCOMER_HOLD, NEWCOMER_HOLD_CODE,
};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::{Permissions, ProtoError};
use std::time::{Duration, Instant};

const LIFT_LIMIT: u32 = 10;
const LIFT_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new().route("/guilds/{guild_id}/automod/raid", get(show).delete(lift))
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub(super) fn hold_refusal(until: i64) -> AppError {
    AppError::Refused(ProtoError::new(
        NEWCOMER_HOLD_CODE,
        format!("{NEWCOMER_HOLD} until {until}"),
    ))
}

fn invites_refusal() -> AppError {
    AppError::Refused(ProtoError::new(INVITES_PAUSED_CODE, INVITES_PAUSED))
}

pub(super) async fn invites_paused(state: &AppState, guild_id: GuildId) -> AppResult<bool> {
    Ok(rules::invites_paused(&state.db.pool, guild_id, now()).await?)
}

pub(super) async fn require_open(state: &AppState, guild_id: GuildId) -> AppResult<()> {
    if invites_paused(state, guild_id).await? {
        Err(invites_refusal())
    } else {
        Ok(())
    }
}

async fn current(state: &AppState, guild_id: GuildId) -> AppResult<RaidState> {
    let at = now();
    Ok(rules::lockdown(&state.db.pool, guild_id)
        .await?
        .map_or_else(
            || RaidState::idle(guild_id),
            |found| found.view(guild_id, at),
        ))
}

async fn announce(state: &AppState, raid: &RaidState) {
    match guilds::members_with(&state.db.pool, raid.guild_id, Permissions::MANAGE_GUILD).await {
        Ok(moderators) => {
            let payload = GatewayEvent::payload(raid);
            for event in GatewayEvent::users(&moderators, GUILD_RAID_UPDATE, &payload) {
                let _ = state.events.send(event);
            }
        }
        Err(error) => tracing::warn!(%error, "raid moderators could not be listed"),
    }
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<RaidState>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    Ok(Json(current(&state, guild_id).await?))
}

pub async fn lift(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<RaidState>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    state.throttle(&format!("raid-lift:{}", user.id), LIFT_LIMIT, LIFT_WINDOW)?;
    let before = current(&state, guild_id).await?;
    if !rules::lift_lockdown(&state.db.pool, guild_id, now()).await? {
        return Ok(Json(RaidState::idle(guild_id)));
    }
    state.joins.clear(guild_id);
    Audit::new(guild_id, user.id, AuditActionType::AutomodRaidLift)
        .changes(serde_json::json!({
            "joins": before.joins,
            "until": before.until,
            "pause_invites": before.pause_invites,
            "hold_newcomers": before.hold_newcomers,
        }))
        .record(&state)
        .await;
    let idle = RaidState::idle(guild_id);
    announce(&state, &idle).await;
    Ok(Json(idle))
}

fn window_of(rule: &AutomodRule) -> u32 {
    rule.trigger_metadata
        .join_window_secs
        .unwrap_or(AUTOMOD_DEFAULT_RAID_WINDOW_SECS)
}

async fn observe_join(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<()> {
    let pool = &state.db.pool;
    let raid_rules: Vec<AutomodRule> = rules::enabled(pool, guild_id)
        .await?
        .into_iter()
        .filter(|rule| rule.trigger_type == AutomodTrigger::Raid)
        .collect();
    if raid_rules.is_empty() {
        return Ok(());
    }
    let ages = state.joins.record(guild_id, Instant::now());
    let at = now();
    if rules::lockdown(pool, guild_id)
        .await?
        .is_some_and(|found| found.active(at))
    {
        rules::count_lockdown_join(pool, guild_id, at).await?;
        return Ok(());
    }
    let tripped = raid_rules.iter().find_map(|rule| {
        let window = window_of(rule);
        let joins = joins_within(&ages, Duration::from_secs(u64::from(window)));
        raid_reached(joins, rule.trigger_metadata.join_threshold).then_some((rule, joins, window))
    });
    let Some((rule, joins, window)) = tripped else {
        return Ok(());
    };
    let lockdown_secs = rule
        .trigger_metadata
        .lockdown_secs
        .unwrap_or(AUTOMOD_DEFAULT_LOCKDOWN_SECS);
    let lockdown = Lockdown {
        rule_id: Some(rule.id),
        started_at: at,
        since: at.saturating_sub(i64::from(window)),
        until: at.saturating_add(i64::from(lockdown_secs)),
        joins: u32::try_from(joins).unwrap_or(u32::MAX),
        pause_invites: rule.pauses_invites(),
        hold_newcomers: rule.holds_newcomers(),
    };
    let change = Change::of(state, Mark::Guild(guild_id));
    let started = change.write(rules::start_lockdown(pool, guild_id, &lockdown, at));
    if !started.await? {
        return Ok(());
    }
    if lockdown.hold_newcomers {
        change.followed().await;
    }
    Audit::system(guild_id, AuditActionType::AutomodRaidLockdown)
        .target(rule.id)
        .changes(serde_json::json!({
            "rule_name": rule.name,
            "joins": lockdown.joins,
            "window_secs": window,
            "until": lockdown.until,
            "pause_invites": lockdown.pause_invites,
            "hold_newcomers": lockdown.hold_newcomers,
        }))
        .record(state)
        .await;
    announce(state, &lockdown.view(guild_id, at)).await;
    super::automod::post_raid_alert(state, rule, user_id, format!("{joins}/{window}s")).await
}

pub(super) async fn after_join(state: &AppState, guild_id: GuildId, user_id: UserId) {
    if let Err(error) = observe_join(state, guild_id, user_id).await {
        tracing::warn!(%error, %guild_id, "raid protection could not observe an arrival");
    }
}
