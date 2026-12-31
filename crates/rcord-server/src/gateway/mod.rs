pub mod activities;
pub mod activity_log;
pub mod admission;
pub mod bot_voice;
pub mod bots;
pub mod calls;
pub mod connection;
pub mod dispatcher;
pub mod presence;
pub mod relay;
pub mod relay_census;
pub mod resume;
pub mod shards;
pub mod voice_mls;
pub mod voice_places;
pub mod voice_rights;
pub mod voice_round;
pub mod voice_sight;
pub mod voice_state;
pub mod voice_verdict;
pub mod watch;
pub mod whiteboard;

use crate::middleware::client_ip::ClientIp;
use crate::middleware::security_headers::websocket_origin_allowed;
use crate::state::AppState;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Extension;

const MAX_FRAME_BYTES: usize = 64 * 1024;

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    client: Option<Extension<ClientIp>>,
    State(state): State<AppState>,
) -> Response {
    if !websocket_origin_allowed(&state.http, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let network = admission::network_of(client.as_deref());
    match state.ws_lobby.enter(network) {
        Some(ticket) => ws
            .max_message_size(MAX_FRAME_BYTES)
            .max_frame_size(MAX_FRAME_BYTES)
            .on_upgrade(move |socket| async move {
                let _active = crate::metrics::ws_connection_opened();
                connection::handle(socket, state, ticket).await;
            }),
        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}
