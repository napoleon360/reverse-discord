use super::emojis::{stored_reaction, usable_reaction};
use super::messages::{channel_message, hydrate};
use super::moderation::require_participation;
use super::roles::channel_access;
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::reactions::{self, AddOutcome, Board, PinOutcome};
use rcord_proto::chat::{
    frequent_reactions, FrequentReactions, ReactionsClearedEvent, FREQUENT_REACTIONS,
    MESSAGE_REACTION_REMOVE_ALL,
};
use rcord_proto::ids::{MessageId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::Message;
use rcord_proto::social::{
    ChannelPinsUpdateEvent, ReactionEvent, ReactionSummary, ReactionUsers, CHANNEL_PINS_UPDATE,
    REACTION_ADD, REACTION_REMOVE, REACTION_USERS_MAX,
};
use rcord_proto::Permissions;
use std::time::Duration;

const EMOJI_MAX_BYTES: usize = 32;
const REACTION_LIMIT: u32 = 40;
const REACTION_WINDOW: Duration = Duration::from_secs(10);
const PIN_LIMIT: u32 = 30;
const PIN_WINDOW: Duration = Duration::from_secs(60);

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
) -> AppResult<Json<ReactionUsers>> {
    let (count, users) = reactions::users(
        &state.db.pool,
        board,
        message_id,
        &emoji,
        REACTION_USERS_MAX as i64,
    )
    .await?;
    Ok(Json(ReactionUsers {
        emoji,
        count,
        users,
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
) -> AppResult<Json<Vec<ReactionSummary>>> {
    stored_reaction(&emoji)?;
    throttle_reactions(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::ADD_REACTIONS)?;
    require_participation(&state, access.channel.guild_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    let emoji = usable_reaction(&state, user.id, &emoji).await?;
    match reactions::add(&state.db.pool, Board::Channel, message.id, user.id, &emoji).await? {
        AddOutcome::Added => {
            let payload = ReactionEvent {
                guild_id: access.channel.guild_id,
                channel_id: access.channel.id,
                message_id: message.id,
                user_id: user.id,
                emoji,
            };
            let _ = state.events.send(GatewayEvent::channel(
                access.channel.guild_id,
                access.channel.id,
                REACTION_ADD,
                GatewayEvent::payload(&payload),
            ));
            super::automation_engine::reaction_changed(
                &state,
                &access.channel,
                message.id,
                user.id,
                &payload.emoji,
                true,
            );
        }
        AddOutcome::AlreadyPresent => {}
        AddOutcome::TooManyEmojis => return Err(too_many_emojis()),
    }
    summary(&state, Board::Channel, message.id, user.id).await
}

pub async fn remove(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id, emoji)): Path<(u64, u64, String)>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    let emoji = stored_reaction(&emoji).map_err(|_| AppError::NotFound)?;
    throttle_reactions(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    if !reactions::remove(&state.db.pool, Board::Channel, message.id, user.id, &emoji).await? {
        return Err(AppError::NotFound);
    }
    let payload = ReactionEvent {
        guild_id: access.channel.guild_id,
        channel_id: access.channel.id,
        message_id: message.id,
        user_id: user.id,
        emoji,
    };
    let _ = state.events.send(GatewayEvent::channel(
        access.channel.guild_id,
        access.channel.id,
        REACTION_REMOVE,
        GatewayEvent::payload(&payload),
    ));
    super::automation_engine::reaction_changed(
        &state,
        &access.channel,
        message.id,
        user.id,
        &payload.emoji,
        false,
    );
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
        let (count, users) = reactions::users(
            &state.db.pool,
            board,
            message_id,
            &summary.emoji,
            REACTION_USERS_MAX as i64,
        )
        .await?;
        listed.push(ReactionUsers {
            emoji: summary.emoji,
            count,
            users,
        });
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
) -> AppResult<Json<ReactionUsers>> {
    let emoji = stored_reaction(&emoji).map_err(|_| AppError::NotFound)?;
    throttle_reactions(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    reactors(&state, Board::Channel, message.id, emoji).await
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
}
