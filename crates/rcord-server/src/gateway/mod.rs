pub mod connection;
pub mod dispatcher;
pub mod presence;
pub mod resume;

use crate::state::AppState;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

pub async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    match state.ws_connections.clone().try_acquire_owned() {
        Ok(permit) => ws.on_upgrade(move |socket| async move {
            let _permit = permit;
            connection::handle(socket, state).await;
        }),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}
