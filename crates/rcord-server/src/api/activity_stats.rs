use super::audit::Audit;
use super::guilds::{require_member, require_permission};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::activities::Conclusion;
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::activity_stats::{self, Broken, StatLine};
use rcord_proto::activity::{
    ranked_game, ActivityStatsBoard, ActivityStatsReset, ActivityStatsSettings,
    ActivityStatsUpdateEvent, ACTIVITY_STATS_TOP, GUILD_ACTIVITY_STATS_UPDATE,
};
use rcord_proto::ids::GuildId;
use rcord_proto::moderation::AuditActionType;
use rcord_proto::Permissions;
use serde::Deserialize;
use serde_json::{json, Value};
use tracing::warn;

const UNKNOWN_GAME: &str = "this game keeps no leaderboard";

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameQuery {
    #[serde(default)]
    pub game_id: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/guilds/{guild_id}/activity-stats",
            get(settings).patch(update).delete(reset),
        )
        .route("/guilds/{guild_id}/activity-stats/board", get(board))
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn known_game(game_id: &str) -> AppResult<()> {
    if ranked_game(game_id) {
        Ok(())
    } else {
        Err(AppError::BadRequest(UNKNOWN_GAME.into()))
    }
}

fn announce(state: &AppState, guild_id: GuildId, game_id: Option<String>, enabled: bool) {
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_ACTIVITY_STATS_UPDATE,
        GatewayEvent::payload(&ActivityStatsUpdateEvent {
            guild_id,
            game_id,
            enabled,
        }),
    ));
}

pub async fn settings(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<ActivityStatsSettings>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let enabled = activity_stats::enabled(&state.db.pool, guild_id).await?;
    Ok(Json(ActivityStatsSettings { enabled }))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<ActivityStatsSettings>,
) -> AppResult<Json<ActivityStatsSettings>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let before = activity_stats::enabled(&state.db.pool, guild_id).await?;
    activity_stats::set_enabled(&state.db.pool, guild_id, body.enabled, now_secs()).await?;
    if before != body.enabled {
        Audit::new(guild_id, user.id, AuditActionType::GuildUpdate)
            .target(guild_id)
            .changes(json!({ "activity_stats_enabled": { "old": before, "new": body.enabled } }))
            .record(&state)
            .await;
        announce(&state, guild_id, None, body.enabled);
    }
    Ok(Json(ActivityStatsSettings {
        enabled: body.enabled,
    }))
}

pub async fn reset(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Query(query): Query<GameQuery>,
) -> AppResult<Json<ActivityStatsReset>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    if let Some(game_id) = query.game_id.as_deref() {
        known_game(game_id)?;
    }
    let removed = activity_stats::reset(&state.db.pool, guild_id, query.game_id.as_deref()).await?;
    Audit::new(guild_id, user.id, AuditActionType::GuildUpdate)
        .target(guild_id)
        .changes(json!({
            "activity_stats_reset": { "game_id": query.game_id, "removed": removed }
        }))
        .record(&state)
        .await;
    let enabled = activity_stats::enabled(&state.db.pool, guild_id).await?;
    announce(&state, guild_id, query.game_id, enabled);
    Ok(Json(ActivityStatsReset { removed }))
}

pub async fn board(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Query(query): Query<GameQuery>,
) -> AppResult<Json<ActivityStatsBoard>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let game_id = query
        .game_id
        .ok_or_else(|| AppError::BadRequest(UNKNOWN_GAME.into()))?;
    known_game(&game_id)?;
    let enabled = activity_stats::enabled(&state.db.pool, guild_id).await?;
    if !enabled {
        return Ok(Json(ActivityStatsBoard {
            guild_id,
            game_id,
            enabled,
            entries: Vec::new(),
            you: None,
        }));
    }
    let entries = activity_stats::board(
        &state.db.pool,
        guild_id,
        &game_id,
        user.id,
        ACTIVITY_STATS_TOP,
    )
    .await?;
    let you = activity_stats::standing_of(&state.db.pool, guild_id, &game_id, user.id).await?;
    Ok(Json(ActivityStatsBoard {
        guild_id,
        game_id,
        enabled,
        entries,
        you,
    }))
}

fn records_value(broken: &[Broken]) -> Value {
    Value::Array(
        broken
            .iter()
            .map(|record| {
                json!({
                    "user_id": record.user_id,
                    "score": record.score,
                    "previous": record.previous,
                    "server": record.server,
                })
            })
            .collect(),
    )
}

pub async fn record_stats(state: &AppState, conclusion: &Conclusion) -> Option<Value> {
    let guild_id = conclusion.place.guild_id?;
    if conclusion.standings.len() < 2 || !ranked_game(&conclusion.activity_id) {
        return None;
    }
    let lines: Vec<StatLine> = conclusion
        .standings
        .iter()
        .map(|standing| StatLine {
            user_id: standing.user_id,
            won: standing.won,
            score: standing.score,
        })
        .collect();
    match activity_stats::record(
        &state.db.pool,
        guild_id,
        &conclusion.activity_id,
        &lines,
        now_secs(),
    )
    .await
    {
        Ok(Some(broken)) => {
            announce(state, guild_id, Some(conclusion.activity_id.clone()), true);
            Some(records_value(&broken))
        }
        Ok(None) => None,
        Err(error) => {
            warn!(%error, session_id = %conclusion.session_id, "game stats not recorded");
            None
        }
    }
}
