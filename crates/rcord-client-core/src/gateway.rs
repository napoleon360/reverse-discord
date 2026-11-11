use crate::state::ClientState;
use futures_util::{Sink, SinkExt, StreamExt};
use rcord_proto::gateway::{GatewayFrame, Identify, Opcode, Resume};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::{interval_at, Instant, Interval, MissedTickBehavior};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

const DEFAULT_HEARTBEAT_MS: u64 = 45_000;
const MIN_HEARTBEAT_MS: u64 = 1_000;

pub struct GatewayClient {
    url: String,
    token: String,
}

fn control(op: Opcode, data: serde_json::Value) -> GatewayFrame {
    GatewayFrame {
        op,
        d: Some(data),
        s: None,
        t: None,
    }
}

fn heartbeat_frame(last_seq: u64) -> GatewayFrame {
    GatewayFrame::heartbeat((last_seq > 0).then_some(last_seq))
}

fn heartbeat_period(hello: &GatewayFrame) -> Duration {
    let millis = hello
        .d
        .as_ref()
        .and_then(|data| data.get("heartbeat_interval"))
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(DEFAULT_HEARTBEAT_MS);
    Duration::from_millis(millis.max(MIN_HEARTBEAT_MS))
}

async fn send<S>(sink: &mut S, frame: &GatewayFrame) -> anyhow::Result<()>
where
    S: Sink<Message> + Unpin,
    S::Error: std::error::Error + Send + Sync + 'static,
{
    sink.send(Message::Text(serde_json::to_string(frame)?.into()))
        .await?;
    Ok(())
}

async fn next_beat(heartbeat: &mut Option<Interval>) {
    match heartbeat {
        Some(timer) => {
            timer.tick().await;
        }
        None => std::future::pending().await,
    }
}

impl GatewayClient {
    pub fn new(url: impl Into<String>, token: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            token: token.into(),
        }
    }

    async fn handshake(&self, state: &Mutex<ClientState>) -> anyhow::Result<(GatewayFrame, bool)> {
        let guard = state.lock().await;
        let handshake = match &guard.session_id {
            Some(session_id) => (
                control(
                    Opcode::RESUME,
                    serde_json::to_value(Resume {
                        token: self.token.clone(),
                        session_id: session_id.clone(),
                        seq: guard.last_seq,
                    })?,
                ),
                true,
            ),
            None => (
                control(
                    Opcode::IDENTIFY,
                    serde_json::to_value(Identify {
                        token: self.token.clone(),
                        compress: false,
                    })?,
                ),
                false,
            ),
        };
        Ok(handshake)
    }

    pub async fn run(&self) -> anyhow::Result<()> {
        self.run_with_state(Arc::new(Mutex::new(ClientState::default())))
            .await
    }

    pub async fn run_with_state(
        &self,
        state: Arc<tokio::sync::Mutex<ClientState>>,
    ) -> anyhow::Result<()> {
        self.run_with_handler(state, |_| {}).await
    }

    pub async fn run_with_handler<F>(
        &self,
        state: Arc<Mutex<ClientState>>,
        mut on_event: F,
    ) -> anyhow::Result<()>
    where
        F: FnMut(&GatewayFrame),
    {
        let (ws, _) = connect_async(&self.url).await?;
        let (mut sink, mut stream) = ws.split();
        let mut heartbeat: Option<Interval> = None;
        let mut resuming = false;
        let mut acked = true;

        loop {
            tokio::select! {
                incoming = stream.next() => {
                    let Some(message) = incoming else { break };
                    let text = match message? {
                        Message::Text(text) => text,
                        Message::Close(_) => break,
                        _ => continue,
                    };
                    let frame: GatewayFrame = serde_json::from_str(&text)?;
                    match frame.op {
                        Opcode::HELLO => {
                            let period = heartbeat_period(&frame);
                            let mut timer = interval_at(Instant::now() + period, period);
                            timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
                            heartbeat = Some(timer);
                            acked = true;
                            let (handshake, resume) = self.handshake(&state).await?;
                            resuming = resume;
                            send(&mut sink, &handshake).await?;
                        }
                        Opcode::HEARTBEAT => {
                            let last_seq = state.lock().await.last_seq;
                            send(&mut sink, &heartbeat_frame(last_seq)).await?;
                        }
                        Opcode::HEARTBEAT_ACK => acked = true,
                        Opcode::DISPATCH => {
                            state.lock().await.apply_dispatch(&frame);
                            on_event(&frame);
                        }
                        Opcode::INVALID_SESSION => {
                            anyhow::ensure!(resuming, "gateway rejected the session token");
                            state.lock().await.reset_session();
                            let (handshake, resume) = self.handshake(&state).await?;
                            resuming = resume;
                            send(&mut sink, &handshake).await?;
                        }
                        Opcode::RECONNECT => break,
                        _ => {}
                    }
                }
                _ = next_beat(&mut heartbeat) => {
                    anyhow::ensure!(acked, "gateway heartbeat timed out");
                    acked = false;
                    let last_seq = state.lock().await.last_seq;
                    send(&mut sink, &heartbeat_frame(last_seq)).await?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_period_follows_hello_and_is_clamped() {
        assert_eq!(
            heartbeat_period(&GatewayFrame::hello(30_000)),
            Duration::from_millis(30_000)
        );
        assert_eq!(
            heartbeat_period(&GatewayFrame::hello(5)),
            Duration::from_millis(MIN_HEARTBEAT_MS)
        );
        assert_eq!(
            heartbeat_period(&GatewayFrame::heartbeat_ack()),
            Duration::from_millis(DEFAULT_HEARTBEAT_MS)
        );
    }

    #[test]
    fn heartbeat_carries_the_last_sequence() {
        assert!(heartbeat_frame(0).d.is_none());
        assert_eq!(heartbeat_frame(42).d, Some(serde_json::json!(42)));
    }

    #[tokio::test]
    async fn handshake_resumes_only_with_a_known_session() {
        let client = GatewayClient::new("ws://localhost/gateway", "token");
        let state = Mutex::new(ClientState::default());
        let (frame, resume) = client.handshake(&state).await.expect("identify");
        assert_eq!(frame.op, Opcode::IDENTIFY);
        assert!(!resume);

        {
            let mut guard = state.lock().await;
            guard.session_id = Some("s1".into());
            guard.last_seq = 9;
        }
        let (frame, resume) = client.handshake(&state).await.expect("resume");
        assert_eq!(frame.op, Opcode::RESUME);
        assert!(resume);
        let data = frame.d.unwrap_or_default();
        assert_eq!(data["session_id"], "s1");
        assert_eq!(data["seq"], 9);
    }
}
