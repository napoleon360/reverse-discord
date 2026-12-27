use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::voice_round;
use crate::gateway::whiteboard::{self, JoinRefusal, Seat};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_proto::activity::WHITEBOARD_ACTIVITY;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::rest::ChannelType;
use rcord_proto::whiteboard::WhiteboardSnapshot;
use rcord_proto::Permissions;
use std::time::Duration;

const JOIN_LIMIT: u32 = 20;
const JOIN_WINDOW: Duration = Duration::from_secs(60);
const NOT_A_BOARD_CHANNEL: &str =
    "whiteboards open in text channels, voice channels and conversations";
const SECRET_HAS_NO_BOARD: &str =
    "secret conversations have no whiteboard: strokes would cross the server in clear";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/channels/{channel_id}/whiteboard",
            get(show_channel).post(join_channel).delete(leave_channel),
        )
        .route(
            "/dms/{dm_id}/whiteboard",
            get(show_dm).post(join_dm).delete(leave_dm),
        )
}

struct Place {
    channel_id: ChannelId,
    guild_id: Option<GuildId>,
    seat: Seat,
}

async fn channel_place(state: &AppState, channel_id: u64, user_id: UserId) -> AppResult<Place> {
    let access = super::roles::channel_access(state, channel_id, user_id).await?;
    let drawing = match access.channel.kind {
        ChannelType::Text => Permissions::SEND_MESSAGES,
        ChannelType::Voice | ChannelType::Stage => Permissions::CONNECT,
        ChannelType::Category | ChannelType::Forum | ChannelType::Media => {
            return Err(AppError::BadRequest(NOT_A_BOARD_CHANNEL.into()))
        }
    };
    let timed_out =
        super::moderation::require_participation(state, access.channel.guild_id, user_id)
            .await
            .is_err();
    let watching = state
        .activities
        .spectating(WHITEBOARD_ACTIVITY, access.channel.id, user_id);
    Ok(Place {
        channel_id: access.channel.id,
        guild_id: Some(access.channel.guild_id),
        seat: Seat {
            can_draw: access.granted.contains(drawing) && !timed_out && !watching,
            can_moderate: access.granted.contains(Permissions::MANAGE_MESSAGES),
        },
    })
}

async fn dm_place(state: &AppState, dm_id: u64, user_id: UserId) -> AppResult<Place> {
    let channel = super::dms::writable_channel(state, dm_id, user_id).await?;
    if channel.is_encrypted {
        return Err(AppError::BadRequest(SECRET_HAS_NO_BOARD.into()));
    }
    super::dms::refuse_blocked(state, &channel, user_id).await?;
    super::message_requests::refuse_held(state, channel.id, user_id).await?;
    let watching = state
        .activities
        .spectating(WHITEBOARD_ACTIVITY, channel.id, user_id);
    Ok(Place {
        channel_id: channel.id,
        guild_id: None,
        seat: Seat {
            can_draw: !watching,
            can_moderate: false,
        },
    })
}

fn join(state: &AppState, place: Place, user_id: UserId) -> AppResult<Json<WhiteboardSnapshot>> {
    state.throttle(
        &format!("whiteboard-join:{user_id}"),
        JOIN_LIMIT,
        JOIN_WINDOW,
    )?;
    let (snapshot, others) = state
        .whiteboards
        .join(place.channel_id, place.guild_id, user_id, place.seat)
        .map_err(|refusal| match refusal {
            JoinRefusal::Crowded => AppError::BadRequest("this whiteboard is full".into()),
            JoinRefusal::TooManyBoards => {
                AppError::BadRequest("leave another whiteboard before opening a new one".into())
            }
        })?;
    voice_round::look(state);
    whiteboard::announce_presence(state, place.channel_id, &others);
    Ok(Json(snapshot))
}

pub(crate) async fn follow_rights(state: &AppState, channel_id: ChannelId, user_id: UserId) {
    match channel_place(state, channel_id.as_u64(), user_id).await {
        Ok(place) => state
            .whiteboards
            .follow_rights(channel_id, user_id, place.seat),
        Err(error) => tracing::debug!(%error, "the rights over a whiteboard were not read again"),
    }
}

pub(super) async fn reseat(
    state: &AppState,
    channel_id: ChannelId,
    guild_id: Option<GuildId>,
    user_id: UserId,
) {
    if state.whiteboards.snapshot(channel_id, user_id).is_none() {
        return;
    }
    let place = match guild_id {
        Some(_) => channel_place(state, channel_id.as_u64(), user_id).await,
        None => dm_place(state, channel_id.as_u64(), user_id).await,
    };
    match place {
        Ok(place) => {
            let _ = state
                .whiteboards
                .join(place.channel_id, place.guild_id, user_id, place.seat);
            voice_round::look(state);
        }
        Err(error) if error.is_failure() => {
            if state
                .activities
                .spectating(WHITEBOARD_ACTIVITY, channel_id, user_id)
            {
                state.whiteboards.only_watches(channel_id, user_id);
            }
            voice_round::look(state);
        }
        Err(_) => whiteboard::evict(state, channel_id, user_id),
    }
}

fn show(state: &AppState, place: &Place, user_id: UserId) -> AppResult<Json<WhiteboardSnapshot>> {
    state
        .whiteboards
        .snapshot(place.channel_id, user_id)
        .map(Json)
        .ok_or(AppError::NotFound)
}

fn leave(state: &AppState, channel_id: ChannelId, user_id: UserId) -> &'static str {
    if let Some(remaining) = state.whiteboards.leave(channel_id, user_id) {
        whiteboard::announce_presence(state, channel_id, &remaining);
    }
    "ok"
}

pub async fn join_channel(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<WhiteboardSnapshot>> {
    let place = channel_place(&state, channel_id, user.id).await?;
    join(&state, place, user.id)
}

pub async fn show_channel(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<WhiteboardSnapshot>> {
    let place = channel_place(&state, channel_id, user.id).await?;
    show(&state, &place, user.id)
}

pub async fn leave_channel(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<&'static str> {
    Ok(leave(&state, ChannelId::from_u64(channel_id), user.id))
}

pub async fn join_dm(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<WhiteboardSnapshot>> {
    let place = dm_place(&state, dm_id, user.id).await?;
    join(&state, place, user.id)
}

pub async fn show_dm(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<WhiteboardSnapshot>> {
    let place = dm_place(&state, dm_id, user.id).await?;
    show(&state, &place, user.id)
}

pub async fn leave_dm(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<&'static str> {
    Ok(leave(&state, ChannelId::from_u64(dm_id), user.id))
}
