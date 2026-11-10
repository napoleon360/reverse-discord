use futures_util::{SinkExt, StreamExt};
use rcord_proto::gateway::{GatewayFrame, Identify, Opcode};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

pub struct GatewayClient {
    url: String,
    token: String,
}

impl GatewayClient {
    pub fn new(url: impl Into<String>, token: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            token: token.into(),
        }
    }

    pub async fn run(&self) -> anyhow::Result<()> {
        let (ws, _) = connect_async(&self.url).await?;
        let (mut sink, mut stream) = ws.split();
        while let Some(msg) = stream.next().await {
            let Message::Text(text) = msg? else { continue };
            let frame: GatewayFrame = serde_json::from_str(&text)?;
            if frame.op == Opcode::HELLO {
                let identify = GatewayFrame {
                    op: Opcode::IDENTIFY,
                    d: Some(serde_json::to_value(Identify {
                        token: self.token.clone(),
                        compress: false,
                    })?),
                    s: None,
                    t: None,
                };
                sink.send(Message::Text(serde_json::to_string(&identify)?.into()))
                    .await?;
            }
            if frame.op == Opcode::HEARTBEAT {
                let hb = GatewayFrame {
                    op: Opcode::HEARTBEAT,
                    d: None,
                    s: None,
                    t: None,
                };
                sink.send(Message::Text(serde_json::to_string(&hb)?.into()))
                    .await?;
            }
        }
        Ok(())
    }
}
