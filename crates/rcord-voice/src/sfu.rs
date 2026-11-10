use crate::rtp_router::RtpRouter;
use crate::signaling;
use std::net::SocketAddr;
use tokio::net::UdpSocket;
use tracing::{debug, info};

/// Dedicated UDP loop. Pre-allocated buffer; no per-packet heap alloc on the hot path.
pub async fn run(bind: &str) -> anyhow::Result<()> {
    let socket = UdpSocket::bind(bind).await?;
    info!(addr = %bind, "SFU UDP bound");
    signaling::listen_control().await?;

    let mut buf = [0u8; 2048];
    let router = RtpRouter::new();

    loop {
        let (n, from) = socket.recv_from(&mut buf).await?;
        debug!(%from, n, "rtp datagram");
        if let Some((payload, dests)) = router.route(&buf[..n], from) {
            for dest in dests {
                let _ = socket.send_to(payload, dest).await;
            }
        }
    }
}

pub fn parse_bind(bind: &str) -> anyhow::Result<SocketAddr> {
    Ok(bind.parse()?)
}
