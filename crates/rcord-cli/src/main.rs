use clap::{Parser, Subcommand};
use rcord_client_core::api::RestClient;

#[derive(Parser)]
#[command(name = "rcord", about = "rcord test CLI")]
struct Cli {
    #[arg(long, env = "RCORD_URL", default_value = "http://127.0.0.1:8080")]
    url: String,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Register {
        username: String,
        password: String,
    },
    Login {
        username: String,
        password: String,
    },
    Guild {
        token: String,
        name: String,
    },
    Send {
        token: String,
        channel_id: u64,
        content: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let cli = Cli::parse();
    let mut api = RestClient::new(cli.url);
    match cli.command {
        Commands::Register { username, password } => {
            let session = api.register(&username, &password).await?;
            println!("{}", session.token);
        }
        Commands::Login { username, password } => {
            let session = api.login(&username, &password).await?;
            println!("{}", session.token);
        }
        Commands::Guild { token, name } => {
            api.set_token(token);
            let guild = api.create_guild(&name).await?;
            println!("{} {}", guild.id, guild.name);
        }
        Commands::Send {
            token,
            channel_id,
            content,
        } => {
            api.set_token(token);
            let msg = api
                .send_message(rcord_proto::ids::ChannelId::from_u64(channel_id), &content)
                .await?;
            println!("{}", msg.id);
        }
    }
    Ok(())
}
