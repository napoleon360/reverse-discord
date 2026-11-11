use rcord_voice::sfu::{self, SfuConfig};
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let config = SfuConfig::from_env()?;
    info!(
        media = %config.bind,
        control = %config.control_bind,
        candidate = %config.candidate,
        "starting rcord-voice (WebRTC SFU: ICE-lite, DTLS-SRTP, single UDP port)"
    );
    sfu::run(config).await
}
