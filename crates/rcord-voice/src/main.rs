use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let bind = rcord_common::config::env_or("RCORD_VOICE_BIND", "0.0.0.0:50000");
    info!(%bind, "starting rcord-voice (plain RTP relay, single UDP port)");
    rcord_voice::sfu::run(&bind).await
}
