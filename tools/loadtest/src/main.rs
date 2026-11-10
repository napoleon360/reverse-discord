use clap::Parser;
use futures_util::{SinkExt, StreamExt};
use rcord_proto::gateway::{GatewayFrame, Opcode};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tracing::info;

#[derive(Parser)]
struct Args {
    #[arg(long, default_value = "ws://127.0.0.1:8080/gateway")]
    url: String,
    #[arg(long, default_value_t = 10)]
    clients: usize,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let args = Args::parse();
    info!(clients = args.clients, url = %args.url, "starting loadtest");
    let mut handles = Vec::new();
    for i in 0..args.clients {
        let url = args.url.clone();
        handles.push(tokio::spawn(async move {
            if let Err(e) = one_client(&url).await {
                tracing::warn!(i, error = %e, "client failed");
            }
        }));
    }
    for h in handles {
        let _ = h.await;
    }
    Ok(())
}

async fn one_client(url: &str) -> anyhow::Result<()> {
    let (ws, _) = connect_async(url).await?;
    let (mut sink, mut stream) = ws.split();
    while let Some(msg) = stream.next().await {
        let Message::Text(text) = msg? else { continue };
        let frame: GatewayFrame = serde_json::from_str(&text)?;
        if frame.op == Opcode::HELLO {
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
