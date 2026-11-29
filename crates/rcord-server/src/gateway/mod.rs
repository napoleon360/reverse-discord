pub mod activity_log;
pub mod bot_voice;
pub mod bots;
pub mod calls;
pub mod connection;
pub mod dispatcher;
pub mod presence;
pub mod relay;
pub mod resume;
pub mod voice_state;
pub mod watch;
pub mod whiteboard;

use crate::middleware::security_headers::websocket_origin_allowed;
use crate::state::AppState;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

const MAX_FRAME_BYTES: usize = 64 * 1024;

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Response {
    if !websocket_origin_allowed(&state.http, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match state.ws_connections.clone().try_acquire_owned() {
        Ok(permit) => ws
            .max_message_size(MAX_FRAME_BYTES)
            .max_frame_size(MAX_FRAME_BYTES)
            .on_upgrade(move |socket| async move {
                let _permit = permit;
                let _active = crate::metrics::ws_connection_opened();
                connection::handle(socket, state).await;
            }),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}
