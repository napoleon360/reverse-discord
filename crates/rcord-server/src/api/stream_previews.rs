use super::roles::require_channel_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::stream_preview::{StoreRefusal, StoredPreview};
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::HeaderValue;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::channels;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::voice_pro::{
    PreviewFormat, StreamPreviewReceipt, STREAM_PREVIEW_FORMAT, STREAM_PREVIEW_INTERVAL_SECS,
    STREAM_PREVIEW_MAX_BYTES, STREAM_PREVIEW_NOT_STREAMING, STREAM_PREVIEW_NOT_STREAMING_CODE,
};
use rcord_proto::{Permissions, ProtoError};
use std::time::{Duration, Instant};

const PUBLISH_LIMIT: u32 = 12;
const PUBLISH_WINDOW: Duration = Duration::from_secs(60);
const VIEW_LIMIT: u32 = 240;
const VIEW_WINDOW: Duration = Duration::from_secs(60);
const BODY_LIMIT: usize = 4 * STREAM_PREVIEW_MAX_BYTES;
const PRIVATE_CACHE: &str = "private, no-store";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/voice/stream-preview",
            post(publish).layer(DefaultBodyLimit::max(BODY_LIMIT)),
        )
        .route(
            "/channels/{channel_id}/stream-previews/{user_id}",
            get(show),
        )
}

fn not_streaming() -> AppError {
    AppError::Proto(ProtoError::new(
        STREAM_PREVIEW_NOT_STREAMING_CODE,
        STREAM_PREVIEW_NOT_STREAMING,
    ))
}

fn streams_in(state: &AppState, user_id: UserId, channel_id: ChannelId) -> bool {
    state.voice.get(user_id).is_some_and(|current| {
        current.channel_id == channel_id
            && current.guild_id.is_some()
            && current.self_stream
            && !current.encrypted
    })
}

async fn voice_channel(state: &AppState, channel_id: ChannelId) -> AppResult<Channel> {
    channels::get(&state.db.pool, channel_id)
        .await?
        .filter(|channel| matches!(channel.kind, ChannelType::Voice | ChannelType::Stage))
        .ok_or(AppError::NotFound)
}

pub fn sweep(state: &AppState) -> usize {
    state.previews.sweep(Instant::now(), |user_id, channel_id| {
        streams_in(state, user_id, channel_id)
    })
}

pub async fn publish(
    State(state): State<AppState>,
    user: AuthUser,
    body: Bytes,
) -> AppResult<Json<StreamPreviewReceipt>> {
    state.throttle(
        &format!("stream-preview:{}", user.id),
        PUBLISH_LIMIT,
        PUBLISH_WINDOW,
    )?;
    if body.len() > STREAM_PREVIEW_MAX_BYTES {
        return Err(AppError::PayloadTooLarge);
    }
    let format = PreviewFormat::sniff(&body)
        .ok_or_else(|| AppError::BadRequest(STREAM_PREVIEW_FORMAT.into()))?;
    let current = state.voice.get(user.id).ok_or_else(not_streaming)?;
    if current.guild_id.is_none() || !current.self_stream {
        return Err(not_streaming());
    }
    if current.encrypted {
        return Err(AppError::BadRequest(
            "an encrypted call has no preview: the server would see the screen".into(),
        ));
    }
    let channel = voice_channel(&state, current.channel_id).await?;
    require_channel_permission(
        &state,
        &channel,
        user.id,
        Permissions::CONNECT | Permissions::STREAM,
    )
    .await?;
    let captured_unix = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    let bytes = body.len();
    state
        .previews
        .store(
            user.id,
            StoredPreview {
                channel_id: channel.id,
                format,
                bytes: body,
                captured_at: Instant::now(),
                captured_unix,
            },
        )
        .map_err(|refusal| match refusal {
            StoreRefusal::TooSoon(_) => AppError::TooManyRequests,
        })?;
    Ok(Json(StreamPreviewReceipt {
        channel_id: channel.id,
        user_id: user.id,
        bytes,
        captured_at: captured_unix,
        next_after_secs: STREAM_PREVIEW_INTERVAL_SECS,
    }))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, streamer_id)): Path<(u64, u64)>,
) -> AppResult<Response> {
    state.throttle(
        &format!("stream-preview-view:{}", user.id),
        VIEW_LIMIT,
        VIEW_WINDOW,
    )?;
    let channel = voice_channel(&state, ChannelId::from_u64(channel_id)).await?;
    require_channel_permission(&state, &channel, user.id, Permissions::CONNECT).await?;
    let streamer = UserId::from_u64(streamer_id);
    if !streams_in(&state, streamer, channel.id) {
        state.previews.forget_in(streamer, channel.id);
        return Err(AppError::NotFound);
    }
    let preview = state
        .previews
        .get(streamer, channel.id, Instant::now())
        .ok_or(AppError::NotFound)?;
    let mut response = Response::new(Body::from(preview.bytes));
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static(preview.format.mime()),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(PRIVATE_CACHE));
    if let Ok(stamp) = HeaderValue::from_str(&preview.captured_unix.to_string()) {
        headers.insert("x-rcord-captured-at", stamp);
    }
    Ok(response)
}
