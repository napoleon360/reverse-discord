//! Token exchange with rcord-server. UDP media uses ICE-lite on a single port.

pub async fn listen_control() -> anyhow::Result<()> {
    tracing::info!("voice signaling stub (tokens validated here in phase 3)");
    Ok(())
}
