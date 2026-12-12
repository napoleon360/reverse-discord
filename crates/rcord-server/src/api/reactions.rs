use super::emojis::{stored_reaction, usable_reaction};
use super::messages::{channel_message, hydrate};
use super::moderation::require_participation;
use super::roles::channel_access;
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::reactions::{self, AddOutcome, Board, BurstAllowance, PinOutcome};
use rcord_proto::chat::{
    frequent_reactions, FrequentReactions, ReactionsClearedEvent, FREQUENT_REACTIONS,
    MESSAGE_REACTION_REMOVE_ALL,
};
use rcord_proto::ids::{GuildId, MessageId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::Message;
use rcord_proto::social::{
    ChannelPinsUpdateEvent, ReactionEvent, ReactionSummary, ReactionUsers, CHANNEL_PINS_UPDATE,
    REACTION_ADD, REACTION_REMOVE, REACTION_USERS_MAX,
};
use rcord_proto::super_reactions::{
    effective_limit, valid_guild_limit, GuildSuperReactions, ReactionQuery, SuperReactionQuota,
    SuperReactionQuotaQuery, SuperReactionScope, UpdateGuildSuperReactions,
    GUILD_SUPER_REACTIONS_UPDATE, SUPER_REACTIONS_CEILING, SUPER_REACTIONS_DEFAULT_PER_HOUR,
    SUPER_REACTIONS_UNAVAILABLE, SUPER_REACTIONS_UNAVAILABLE_CODE, SUPER_REACTION_LIMIT,
    SUPER_REACTION_LIMIT_CODE, SUPER_REACTION_WINDOW_SECS,
};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const EMOJI_MAX_BYTES: usize = 32;
const REACTION_LIMIT: u32 = 40;
const REACTION_WINDOW: Duration = Duration::from_secs(10);
const PIN_LIMIT: u32 = 30;
const PIN_WINDOW: Duration = Duration::from_secs(60);
const SETTING_LIMIT: u32 = 10;
const SETTING_WINDOW: Duration = Duration::from_secs(60);
pub const PER_HOUR_VAR: &str = "RCORD_SUPER_REACTIONS_PER_HOUR";

pub fn parse_per_hour(raw: &str) -> anyhow::Result<u32> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(SUPER_REACTIONS_DEFAULT_PER_HOUR);
    }
    let value = raw
        .parse::<u32>()
        .map_err(|_| anyhow::anyhow!("{PER_HOUR_VAR} must be a whole number"))?;
    anyhow::ensure!(
        value <= SUPER_REACTIONS_CEILING,
        "{PER_HOUR_VAR} must be between 0 and {SUPER_REACTIONS_CEILING}"
    );
    Ok(value)
}

pub fn per_hour_from_env() -> anyhow::Result<u32> {
    parse_per_hour(&std::env::var(PER_HOUR_VAR).unwrap_or_default())
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn unavailable() -> AppError {
    AppError::Refused(ProtoError::new(
        SUPER_REACTIONS_UNAVAILABLE_CODE,
        SUPER_REACTIONS_UNAVAILABLE,
    ))
}

pub(super) fn limit_reached() -> AppError {
    AppError::Proto(ProtoError::new(
        SUPER_REACTION_LIMIT_CODE,
        SUPER_REACTION_LIMIT,
    ))
}

pub(super) async fn burst_allowance(
    state: &AppState,
    bot: bool,
    guild_id: Option<GuildId>,
    wanted: bool,
) -> AppResult<Option<BurstAllowance>> {
    if !wanted {
        return Ok(None);
    }
    if bot {
        return Err(unavailable());
    }
    let instance_limit = state.super_reactions_per_hour;
    let guild_limit = match guild_id {
        Some(guild_id) => reactions::guild_burst_limit(&state.db.pool, guild_id).await?,
        None => None,
    };
    if effective_limit(instance_limit, guild_limit) == 0 {
        return Err(unavailable());
    }
    Ok(Some(BurstAllowance {
        now: now_secs(),
        instance_limit,
        guild_id,
        guild_limit,
    }))
}

pub(super) fn valid_emoji(emoji: &str) -> bool {
    !emoji.is_empty()
        && emoji.len() <= EMOJI_MAX_BYTES
        && emoji.chars().all(|c| !c.is_control() && !c.is_whitespace())
        && !emoji.is_ascii()
}

pub(super) fn throttle_reactions(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("reaction:{user_id}"),
        REACTION_LIMIT,
        REACTION_WINDOW,
    )
}

pub(super) fn throttle_pins(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("pin:{user_id}"), PIN_LIMIT, PIN_WINDOW)
}

pub(super) fn too_many_emojis() -> AppError {
    AppError::BadRequest(format!(
        "a message cannot carry more than {} different emojis",
        reactions::MAX_DISTINCT_EMOJIS
    ))
}

pub(super) fn too_many_pins() -> AppError {
    AppError::BadRequest(format!(
        "a conversation cannot have more than {} pinned messages",
        reactions::MAX_PINS
    ))
}

pub(super) async fn summary(
    state: &AppState,
    board: Board,
    message_id: MessageId,
    viewer: UserId,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    let mut grouped = reactions::summaries(&state.db.pool, board, &[message_id], viewer).await?;
    Ok(Json(grouped.remove(&message_id).unwrap_or_default()))
}

pub(super) async fn reactors(
    state: &AppState,
    board: Board,
    message_id: MessageId,
    emoji: String,
    burst: bool,
) -> AppResult<Json<ReactionUsers>> {
    let (count, users) = reactions::users(
        &state.db.pool,
        board,
        message_id,
        &emoji,
        burst,
        REACTION_USERS_MAX as i64,
    )
    .await?;
    Ok(Json(ReactionUsers {
        emoji,
        count,
        users,
        burst,
    }))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}",
            put(add).delete(remove).get(users),
        )
        .route(
            "/channels/{channel_id}/messages/{message_id}/reactions",
            get(details).delete(clear),
        )
        .route(
            "/dms/{dm_id}/messages/{message_id}/reactions",
            get(dm_details),
        )
        .route("/users/@me/reactions/frequent", get(frequent))
        .route("/users/@me/super-reactions", get(quota))
        .route(
            "/guilds/{guild_id}/super-reactions",
            get(guild_setting).put(update_guild_setting),
        )
        .route("/channels/{channel_id}/pins", get(pins))
        .route(
            "/channels/{channel_id}/pins/{message_id}",
            put(pin).delete(unpin),
        )
}

pub async fn add(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id, emoji)): Path<(u64, u64, String)>,
    Query(query): Query<ReactionQuery>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    stored_reaction(&emoji)?;
    throttle_reactions(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::ADD_REACTIONS)?;
    require_participation(&state, access.channel.guild_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    let emoji = usable_reaction(&state, user.id, &emoji).await?;
    let allowance = burst_allowance(
        &state,
        user.is_bot(),
        Some(access.channel.guild_id),
        query.burst,
    )
    .await?;
    match reactions::add(
        &state.db.pool,
        Board::Channel,
        message.id,
        user.id,
        &emoji,
        allowance,
    )
    .await?
    {
        AddOutcome::Added => {
            let payload = ReactionEvent {
                guild_id: access.channel.guild_id,
                channel_id: access.channel.id,
                message_id: message.id,
                user_id: user.id,
                emoji,
                burst: query.burst,
            };
            let _ = state.events.send(GatewayEvent::channel(
                access.channel.guild_id,
                access.channel.id,
                REACTION_ADD,
                GatewayEvent::payload(&payload),
            ));
            let held = reactions::kinds_held(
                &state.db.pool,
                Board::Channel,
                message.id,
                user.id,
                &payload.emoji,
            )
            .await?;
            if held == 1 {
                super::automation_engine::reaction_changed(
                    &state,
                    &access.channel,
                    message.id,
                    user.id,
                    &payload.emoji,
                    true,
                );
            }
        }
        AddOutcome::AlreadyPresent => {}
        AddOutcome::TooManyEmojis => return Err(too_many_emojis()),
        AddOutcome::LimitReached => return Err(limit_reached()),
    }
    summary(&state, Board::Channel, message.id, user.id).await
}

pub async fn remove(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id, emoji)): Path<(u64, u64, String)>,
    Query(query): Query<ReactionQuery>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    let emoji = stored_reaction(&emoji).map_err(|_| AppError::NotFound)?;
    throttle_reactions(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    if !reactions::remove(
        &state.db.pool,
        Board::Channel,
        message.id,
        user.id,
        &emoji,
        query.burst,
    )
    .await?
    {
        return Err(AppError::NotFound);
    }
    let payload = ReactionEvent {
        guild_id: access.channel.guild_id,
        channel_id: access.channel.id,
        message_id: message.id,
        user_id: user.id,
        emoji,
        burst: query.burst,
    };
    let _ = state.events.send(GatewayEvent::channel(
        access.channel.guild_id,
        access.channel.id,
        REACTION_REMOVE,
        GatewayEvent::payload(&payload),
    ));
    let held = reactions::kinds_held(
        &state.db.pool,
        Board::Channel,
        message.id,
        user.id,
        &payload.emoji,
    )
    .await?;
    if held == 0 {
        super::automation_engine::reaction_changed(
            &state,
            &access.channel,
            message.id,
            user.id,
            &payload.emoji,
            false,
        );
    }
    summary(&state, Board::Channel, message.id, user.id).await
}

async fn everyone(
    state: &AppState,
    board: Board,
    message_id: MessageId,
    viewer: UserId,
) -> AppResult<Json<Vec<ReactionUsers>>> {
    let mut grouped = reactions::summaries(&state.db.pool, board, &[message_id], viewer).await?;
    let mut listed = Vec::new();
    for summary in grouped.remove(&message_id).unwrap_or_default() {
        for (burst, present) in [
            (false, summary.count_details.normal > 0),
            (true, summary.count_details.burst > 0),
        ] {
            if !present {
                continue;
            }
            let (count, users) = reactions::users(
                &state.db.pool,
                board,
                message_id,
                &summary.emoji,
                burst,
                REACTION_USERS_MAX as i64,
            )
            .await?;
            listed.push(ReactionUsers {
                emoji: summary.emoji.clone(),
                count,
                users,
                burst,
            });
        }
    }
    Ok(Json(listed))
}

pub async fn details(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<Vec<ReactionUsers>>> {
    throttle_reactions(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    everyone(&state, Board::Channel, message.id, user.id).await
}

pub async fn dm_details(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<Vec<ReactionUsers>>> {
    throttle_reactions(&state, user.id)?;
    let channel = super::dms::recipient_channel(&state, dm_id, user.id).await?;
    let message = super::dms::dm_message(&state, &channel, message_id).await?;
    everyone(&state, Board::Dm, message.id, user.id).await
}

pub async fn clear(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::MANAGE_MESSAGES)?;
    require_participation(&state, access.channel.guild_id, user.id).await?;
    throttle_reactions(&state, user.id)?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    let removed =
        rcord_db::repos::chat::clear_reactions(&state.db.pool, Board::Channel, message.id).await?;
    if removed > 0 {
        let payload = ReactionsClearedEvent {
            guild_id: access.channel.guild_id,
            channel_id: access.channel.id,
            message_id: message.id,
        };
        let _ = state.events.send(GatewayEvent::channel(
            access.channel.guild_id,
            access.channel.id,
            MESSAGE_REACTION_REMOVE_ALL,
            GatewayEvent::payload(&payload),
        ));
        super::audit::Audit::new(
            access.channel.guild_id,
            user.id,
            AuditActionType::MessageReactionsClear,
        )
        .target(message.id)
        .changes(serde_json::json!({ "channel_id": access.channel.id, "reactions": removed }))
        .record(&state)
        .await;
    }
    Ok(Json(Vec::new()))
}

pub async fn frequent(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<FrequentReactions>> {
    let ranked = rcord_db::repos::chat::ranked_reactions(
        &state.db.pool,
        user.id,
        FREQUENT_REACTIONS as i64 * 4,
    )
    .await?;
    Ok(Json(FrequentReactions {
        emojis: frequent_reactions(&ranked),
    }))
}

pub async fn users(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id, emoji)): Path<(u64, u64, String)>,
    Query(query): Query<ReactionQuery>,
) -> AppResult<Json<ReactionUsers>> {
    let emoji = stored_reaction(&emoji).map_err(|_| AppError::NotFound)?;
    throttle_reactions(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    reactors(&state, Board::Channel, message.id, emoji, query.burst).await
}

pub(super) fn quota_view(
    instance_limit: u32,
    guild_limit: Option<u32>,
    usage: reactions::BurstUsage,
) -> SuperReactionQuota {
    let instance_left = instance_limit.saturating_sub(usage.instance_used);
    let guild_left = guild_limit.map(|limit| limit.saturating_sub(usage.guild_used));
    let guild_binds = guild_left.is_some_and(|left| left <= instance_left);
    let (limit, used, oldest, scope) = match (guild_binds, guild_limit) {
        (true, Some(limit)) => (
            limit,
            usage.guild_used.min(limit),
            usage.guild_oldest,
            SuperReactionScope::Guild,
        ),
        _ => (
            instance_limit,
            usage.instance_used.min(instance_limit),
            usage.instance_oldest,
            SuperReactionScope::Instance,
        ),
    };
    SuperReactionQuota {
        limit,
        used,
        remaining: limit.saturating_sub(used),
        scope,
        reset_at: oldest
            .filter(|_| used > 0)
            .map(|at| at + SUPER_REACTION_WINDOW_SECS),
        instance_limit,
        guild_limit,
    }
}

pub async fn quota(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<SuperReactionQuotaQuery>,
) -> AppResult<Json<SuperReactionQuota>> {
    throttle_reactions(&state, user.id)?;
    let guild_limit = match query.guild_id {
        Some(guild_id) => {
            super::guilds::require_member(&state, guild_id, user.id).await?;
            reactions::guild_burst_limit(&state.db.pool, guild_id).await?
        }
        None => None,
    };
    let usage = reactions::burst_usage(&state.db.pool, user.id, query.guild_id, now_secs()).await?;
    Ok(Json(quota_view(
        state.super_reactions_per_hour,
        guild_limit,
        usage,
    )))
}

fn guild_view(state: &AppState, guild_id: GuildId, per_hour: Option<u32>) -> GuildSuperReactions {
    GuildSuperReactions {
        guild_id,
        per_hour,
        instance_limit: state.super_reactions_per_hour,
        effective: effective_limit(state.super_reactions_per_hour, per_hour),
    }
}

pub async fn guild_setting(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildSuperReactions>> {
    let guild_id = GuildId::from_u64(guild_id);
    super::guilds::require_member(&state, guild_id, user.id).await?;
    let per_hour = reactions::guild_burst_limit(&state.db.pool, guild_id).await?;
    Ok(Json(guild_view(&state, guild_id, per_hour)))
}

pub async fn update_guild_setting(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateGuildSuperReactions>,
) -> AppResult<Json<GuildSuperReactions>> {
    let guild_id = GuildId::from_u64(guild_id);
    super::guilds::require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    if !valid_guild_limit(body.per_hour, state.super_reactions_per_hour) {
        return Err(AppError::BadRequest(format!(
            "per_hour must be between 0 and {}, the limit of this instance",
            state.super_reactions_per_hour
        )));
    }
    state.throttle(
        &format!("super-reactions-setting:{}", user.id),
        SETTING_LIMIT,
        SETTING_WINDOW,
    )?;
    let previous = reactions::guild_burst_limit(&state.db.pool, guild_id).await?;
    let changed = reactions::set_guild_burst_limit(&state.db.pool, guild_id, body.per_hour).await?;
    let shown = guild_view(&state, guild_id, body.per_hour);
    if changed {
        let _ = state.events.send(GatewayEvent::guild(
            guild_id,
            GUILD_SUPER_REACTIONS_UPDATE,
            GatewayEvent::payload(&shown),
        ));
        super::audit::Audit::new(guild_id, user.id, AuditActionType::GuildUpdate)
            .target(guild_id)
            .changes(serde_json::json!({
                "super_reactions_per_hour": { "old": previous, "new": body.per_hour }
            }))
            .record(&state)
            .await;
    }
    Ok(Json(shown))
}

async fn set_pinned(
    state: &AppState,
    user_id: UserId,
    channel_id: u64,
    message_id: u64,
    pinned: bool,
) -> AppResult<&'static str> {
    let access = channel_access(state, channel_id, user_id).await?;
    access.require(Permissions::MANAGE_MESSAGES)?;
    throttle_pins(state, user_id)?;
    let message_id = MessageId::from_u64(message_id);
    let outcome = reactions::set_pinned(
        &state.db.pool,
        Board::Channel,
        access.channel.id,
        message_id,
        pinned,
    )
    .await?;
    match outcome {
        PinOutcome::Changed => {
            let payload = ChannelPinsUpdateEvent {
                guild_id: access.channel.guild_id,
                channel_id: access.channel.id,
                message_id,
                pinned,
            };
            let _ = state.events.send(GatewayEvent::channel(
                access.channel.guild_id,
                access.channel.id,
                CHANNEL_PINS_UPDATE,
                GatewayEvent::payload(&payload),
            ));
            Ok("ok")
        }
        PinOutcome::Unchanged => Ok("ok"),
        PinOutcome::LimitReached => Err(too_many_pins()),
        PinOutcome::Missing => Err(AppError::NotFound),
    }
}

pub async fn pin(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    set_pinned(&state, user.id, channel_id, message_id, true).await
}

pub async fn unpin(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    set_pinned(&state, user.id, channel_id, message_id, false).await
}

pub async fn pins(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<Vec<Message>>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    let mut pinned = reactions::list_pinned(&state.db.pool, access.channel.id).await?;
    hydrate(&state, &mut pinned, user.id).await?;
    super::messages::redact_for_bot(&state, &user, &mut pinned).await?;
    Ok(Json(pinned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_compact_non_ascii_emoji_sequences_are_accepted() {
        assert!(valid_emoji("👍"));
        assert!(valid_emoji("❤️"));
        assert!(valid_emoji("👨‍👩‍👧‍👦"));
        assert!(valid_emoji("1️⃣"));
        assert!(!valid_emoji(""));
        assert!(!valid_emoji("lol"));
        assert!(!valid_emoji("👍 👍"));
        assert!(!valid_emoji("👍\n"));
        assert!(!valid_emoji(&"👍".repeat(9)));
        assert!(stored_reaction("🎉").is_ok());
        assert!(matches!(
            stored_reaction("party"),
            Err(AppError::BadRequest(_))
        ));
    }

    #[test]
    fn the_instance_limit_reads_empty_as_default_and_refuses_nonsense() {
        assert_eq!(
            parse_per_hour("").expect("default"),
            SUPER_REACTIONS_DEFAULT_PER_HOUR
        );
        assert_eq!(
            parse_per_hour("   ").expect("blank"),
            SUPER_REACTIONS_DEFAULT_PER_HOUR
        );
        assert_eq!(parse_per_hour("0").expect("off"), 0);
        assert_eq!(parse_per_hour(" 500 ").expect("ceiling"), 500);
        assert!(parse_per_hour("501").is_err());
        assert!(parse_per_hour("-1").is_err());
        assert!(parse_per_hour("douze").is_err());
    }

    #[test]
    fn the_quota_reports_the_tighter_of_the_instance_and_the_guild() {
        let usage = reactions::BurstUsage {
            instance_used: 4,
            instance_oldest: Some(100),
            guild_used: 2,
            guild_oldest: Some(200),
        };
        let guild = quota_view(20, Some(3), usage);
        assert_eq!(guild.scope, SuperReactionScope::Guild);
        assert_eq!((guild.limit, guild.used, guild.remaining), (3, 2, 1));
        assert_eq!(guild.reset_at, Some(200 + SUPER_REACTION_WINDOW_SECS));
        let instance = quota_view(5, Some(10), usage);
        assert_eq!(instance.scope, SuperReactionScope::Instance);
        assert_eq!(
            (instance.limit, instance.used, instance.remaining),
            (5, 4, 1)
        );
        assert_eq!(instance.reset_at, Some(100 + SUPER_REACTION_WINDOW_SECS));
        let fresh = quota_view(20, None, reactions::BurstUsage::default());
        assert_eq!((fresh.remaining, fresh.reset_at), (20, None));
        let lowered = quota_view(2, None, usage);
        assert_eq!((lowered.used, lowered.remaining), (2, 0));
    }
}
