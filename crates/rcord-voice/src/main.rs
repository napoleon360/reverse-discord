use rcord_proto::voice::SfuCommand;
use rcord_voice::sfu::{self, SfuConfig};
use std::time::Duration;
use tracing::info;

const STATUS_TIMEOUT: Duration = Duration::from_secs(5);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let config = SfuConfig::from_env()?;
    if std::env::args().nth(1).as_deref() == Some("status") {
        let reply = sfu::request(
            config.control_target(),
            &config.secret,
            &SfuCommand::Status,
            STATUS_TIMEOUT,
        )
        .await?;
        println!("{}", serde_json::to_string_pretty(&reply)?);
        return Ok(());
    }
    info!(
        media = %config.bind,
        control = %config.control_bind,
        candidate = %config.candidate,
        "starting rcord-voice (WebRTC SFU: ICE-lite, DTLS-SRTP, single UDP port, audio and simulcast video)"
    );
    sfu::run(config).await
}
