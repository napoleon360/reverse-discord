use super::messages::channel_message;
use super::roles::channel_access;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::reactions::{self, AddOutcome, PinOutcome};
use rcord_proto::ids::{MessageId, UserId};
use rcord_proto::rest::Message;
use rcord_proto::social::{
    ChannelPinsUpdateEvent, ReactionEvent, ReactionSummary, CHANNEL_PINS_UPDATE, REACTION_ADD,
    REACTION_REMOVE,
};
use rcord_proto::Permissions;
use std::time::Duration;

const EMOJI_MAX_BYTES: usize = 32;
const REACTION_LIMIT: u32 = 40;
const REACTION_WINDOW: Duration = Duration::from_secs(10);
const PIN_LIMIT: u32 = 30;
const PIN_WINDOW: Duration = Duration::from_secs(60);

fn valid_emoji(emoji: &str) -> bool {
    !emoji.is_empty()
        && emoji.len() <= EMOJI_MAX_BYTES
        && emoji.chars().all(|c| !c.is_control() && !c.is_whitespace())
        && !emoji.is_ascii()
}

fn throttle_reactions(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("reaction:{user_id}"),
        REACTION_LIMIT,
        REACTION_WINDOW,
    )
}

async fn summary(
    state: &AppState,
    message_id: MessageId,
    viewer: UserId,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    let mut grouped = reactions::summaries(&state.db.pool, &[message_id], viewer).await?;
    Ok(Json(grouped.remove(&message_id).unwrap_or_default()))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/channels/{channel_id}/messages/{message_id}/reactions/{emoji}",
            put(add).delete(remove),
        )
        .route("/channels/{channel_id}/pins", get(pins))
        .route(
            "/channels/{channel_id}/pins/{message_id}",
            put(pin).delete(unpin),
        )
}

pub async fn add(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id, emoji)): Path<(u64, u64, String)>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    if !valid_emoji(&emoji) {
        return Err(AppError::BadRequest(
            "emoji must be a single emoji of at most 32 bytes".into(),
        ));
    }
    throttle_reactions(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::ADD_REACTIONS)?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    match reactions::add(&state.db.pool, message.id, user.id, &emoji).await? {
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
                serde_json::to_value(&payload).unwrap_or_default(),
            ));
        }
        AddOutcome::AlreadyPresent => {}
        AddOutcome::TooManyEmojis => {
            return Err(AppError::BadRequest(format!(
                "a message cannot carry more than {} different emojis",
                reactions::MAX_DISTINCT_EMOJIS
            )))
        }
    }
    summary(&state, message.id, user.id).await
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id, emoji)): Path<(u64, u64, String)>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    if !valid_emoji(&emoji) {
        return Err(AppError::NotFound);
    }
    throttle_reactions(&state, user.id)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    let message = channel_message(&state, &access.channel, message_id).await?;
    if !reactions::remove(&state.db.pool, message.id, user.id, &emoji).await? {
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
        serde_json::to_value(&payload).unwrap_or_default(),
    ));
    summary(&state, message.id, user.id).await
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
    state.throttle(&format!("pin:{user_id}"), PIN_LIMIT, PIN_WINDOW)?;
    let message_id = MessageId::from_u64(message_id);
    match reactions::set_pinned(&state.db.pool, access.channel.id, message_id, pinned).await? {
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
                serde_json::to_value(&payload).unwrap_or_default(),
            ));
            Ok("ok")
        }
        PinOutcome::Unchanged => Ok("ok"),
        PinOutcome::LimitReached => Err(AppError::BadRequest(format!(
            "a channel cannot have more than {} pinned messages",
            reactions::MAX_PINS
        ))),
        PinOutcome::Missing => Err(AppError::NotFound),
    }
}

pub async fn pin(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    set_pinned(&state, user.id, channel_id, message_id, true).await
}

pub async fn unpin(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    set_pinned(&state, user.id, channel_id, message_id, false).await
}

pub async fn pins(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<Vec<Message>>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    let mut pinned = reactions::list_pinned(&state.db.pool, access.channel.id).await?;
    reactions::attach(&state.db.pool, &mut pinned, user.id).await?;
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
    }
}
