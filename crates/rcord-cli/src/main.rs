use clap::Parser;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let cli = rcord_cli::Cli::parse();
    let mut stdout = std::io::stdout();
    rcord_cli::execute(cli, None, &mut stdout).await
}
