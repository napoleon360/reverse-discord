use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use rcord_db::repos::sessions;
use rcord_proto::gateway::{GatewayFrame, Identify, Opcode, ReadyEvent, ReadyUser};
use tracing::{debug, warn};

pub async fn handle(socket: WebSocket, state: AppState) {
    let (mut sink, mut stream) = socket.split();
    let hello = GatewayFrame::hello(45_000);
    if sink
        .send(Message::Text(
            serde_json::to_string(&hello).unwrap_or_default().into(),
        ))
        .await
        .is_err()
    {
        return;
    }

    let mut identified = false;
    let mut events = state.events.subscribe();

    loop {
        tokio::select! {
            incoming = stream.next() => {
                let Some(Ok(msg)) = incoming else { break };
                let Message::Text(text) = msg else { continue };
                let Ok(frame) = serde_json::from_str::<GatewayFrame>(&text) else {
                    warn!("invalid gateway frame");
                    continue;
                };
                if frame.op == Opcode::HEARTBEAT {
                    let ack = GatewayFrame::heartbeat_ack();
                    let _ = sink
                        .send(Message::Text(serde_json::to_string(&ack).unwrap_or_default().into()))
                        .await;
                    continue;
                }
                if frame.op == Opcode::IDENTIFY {
                    let Some(data) = frame.d else { continue };
                    let Ok(identify) = serde_json::from_value::<Identify>(data) else { continue };
                    let Ok(Some(user_id)) = sessions::user_id_for_token(&state.db.pool, &identify.token).await else {
                        continue;
                    };
                    identified = true;
                    let ready = ReadyEvent {
                        session_id: uuid::Uuid::new_v4().to_string(),
                        resume_gateway_url: "/gateway".into(),
                        user: ReadyUser {
                            id: user_id,
                            username: String::new(),
                        },
                    };
                    let dispatch = GatewayFrame::dispatch(
                        1,
                        "READY",
                        serde_json::to_value(ready).unwrap_or_default(),
                    );
                    let _ = sink
                        .send(Message::Text(serde_json::to_string(&dispatch).unwrap_or_default().into()))
                        .await;
                }
            }
            event = events.recv() => {
                if !identified {
                    continue;
                }
                if let Ok(frame) = event {
                    if sink
                        .send(Message::Text(serde_json::to_string(&frame).unwrap_or_default().into()))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    }
    debug!("gateway connection closed");
}
