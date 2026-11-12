use clap::{Parser, Subcommand};
use rcord_client_core::api::RestClient;
use rcord_client_core::gateway::{GatewayClient, GatewayError};
use rcord_client_core::state::ClientState;
use rcord_db::repos::instance;
use rcord_db::Db;
use rcord_proto::ids::{ChannelId, GuildId, MessageId};
use rcord_proto::rest::ChannelType;
use rcord_server::config::Config;
use rcord_server::maintenance;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

const RECONNECT_DELAY: Duration = Duration::from_secs(2);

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
    Guilds {
        token: String,
    },
    Channels {
        token: String,
        guild_id: u64,
    },
    CreateChannel {
        token: String,
        guild_id: u64,
        name: String,
        #[arg(long)]
        voice: bool,
    },
    Invite {
        token: String,
        guild_id: u64,
        #[arg(long)]
        max_uses: Option<i64>,
        #[arg(long)]
        ttl_secs: Option<i64>,
    },
    Join {
        token: String,
        code: String,
    },
    Send {
        token: String,
        channel_id: u64,
        content: String,
    },
    History {
        token: String,
        channel_id: u64,
        #[arg(long, default_value_t = 50)]
        limit: u32,
        #[arg(long)]
        before: Option<u64>,
    },
    Edit {
        token: String,
        channel_id: u64,
        message_id: u64,
        content: String,
    },
    Delete {
        token: String,
        channel_id: u64,
        message_id: u64,
    },
    VoiceJoin {
        token: String,
        guild_id: u64,
        channel_id: u64,
    },
    Listen {
        token: String,
    },
    Admin {
        #[command(subcommand)]
        action: AdminCommand,
    },
}

#[derive(Subcommand)]
enum AdminCommand {
    Promote {
        username: String,
    },
    Demote {
        username: String,
    },
    Backup,
    Restore {
        directory: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    Purge,
}

async fn set_admin(config: &Config, username: &str, granted: bool) -> anyhow::Result<()> {
    let db = Db::connect(&config.database_url).await?;
    let user_id = instance::set_admin_by_username(&db.pool, username, granted)
        .await?
        .ok_or_else(|| anyhow::anyhow!("no account is named {username}"))?;
    println!("{user_id} {}", if granted { "admin" } else { "member" });
    Ok(())
}

async fn administer(action: AdminCommand) -> anyhow::Result<()> {
    let config = Config::from_env()?;
    match action {
        AdminCommand::Promote { username } => set_admin(&config, &username, true).await,
        AdminCommand::Demote { username } => set_admin(&config, &username, false).await,
        AdminCommand::Backup => {
            let db = Db::connect(&config.database_url).await?;
            let report = maintenance::backup(&db.pool, &config).await?;
            println!(
                "{} {} {} {}",
                report.directory, report.database_bytes, report.files, report.archive_bytes
            );
            Ok(())
        }
        AdminCommand::Restore { directory, yes } => {
            anyhow::ensure!(
                yes,
                "restore overwrites the database and the stored files: stop rcord-server, then rerun with --yes"
            );
            let report = maintenance::restore(&config, &directory).await?;
            println!(
                "{} {} {}",
                report.database.display(),
                report.files,
                report.schema_version
            );
            Ok(())
        }
        AdminCommand::Purge => {
            let db = Db::connect(&config.database_url).await?;
            let report = maintenance::purge(&db.pool, &config).await?;
            println!(
                "{} {} {}",
                report.expired_sessions, report.orphan_uploads, report.stray_files
            );
            Ok(())
        }
    }
}

fn gateway_url(base: &str) -> String {
    let base = base.trim_end_matches('/');
    let socket = match base.strip_prefix("https://") {
        Some(rest) => format!("wss://{rest}"),
        None => match base.strip_prefix("http://") {
            Some(rest) => format!("ws://{rest}"),
            None => base.to_string(),
        },
    };
    format!("{socket}/gateway")
}

fn kind_label(kind: ChannelType) -> &'static str {
    match kind {
        ChannelType::Text => "text",
        ChannelType::Voice => "voice",
        ChannelType::Category => "category",
    }
}

fn is_fatal(error: &anyhow::Error) -> bool {
    error.downcast_ref::<GatewayError>() == Some(&GatewayError::Unauthorized)
}

async fn listen(url: &str, token: String) -> anyhow::Result<()> {
    let client = GatewayClient::new(gateway_url(url), token);
    let state = Arc::new(Mutex::new(ClientState::default()));
    loop {
        let outcome = client
            .run_with_handler(state.clone(), |frame| {
                let event = frame.t.as_deref().unwrap_or("UNKNOWN");
                let seq = frame.s.unwrap_or_default();
                match &frame.d {
                    Some(data) => println!("[{seq}] {event} {data}"),
                    None => println!("[{seq}] {event}"),
                }
            })
            .await;
        match outcome {
            Ok(()) => eprintln!("gateway closed, reconnecting"),
            Err(error) if is_fatal(&error) => return Err(error),
            Err(error) => eprintln!("gateway error ({error:#}), reconnecting"),
        }
        tokio::time::sleep(RECONNECT_DELAY).await;
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    rcord_common::logging::init();
    let cli = Cli::parse();
    let mut api = RestClient::new(cli.url.clone());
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
        Commands::Guilds { token } => {
            api.set_token(token);
            for guild in api.list_guilds().await? {
                println!("{} {}", guild.id, guild.name);
            }
        }
        Commands::Channels { token, guild_id } => {
            api.set_token(token);
            let guild = api.get_guild(GuildId::from_u64(guild_id)).await?;
            println!("# {} {}", guild.id, guild.name);
            for channel in api.list_channels(guild.id).await? {
                println!(
                    "{} {} {}",
                    channel.id,
                    kind_label(channel.kind),
                    channel.name
                );
            }
        }
        Commands::CreateChannel {
            token,
            guild_id,
            name,
            voice,
        } => {
            api.set_token(token);
            let kind = if voice {
                ChannelType::Voice
            } else {
                ChannelType::Text
            };
            let channel = api
                .create_channel(GuildId::from_u64(guild_id), &name, kind, None)
                .await?;
            println!(
                "{} {} {}",
                channel.id,
                kind_label(channel.kind),
                channel.name
            );
        }
        Commands::Invite {
            token,
            guild_id,
            max_uses,
            ttl_secs,
        } => {
            api.set_token(token);
            let invite = api
                .create_invite(GuildId::from_u64(guild_id), max_uses, ttl_secs)
                .await?;
            println!("{}", invite.code);
        }
        Commands::Join { token, code } => {
            api.set_token(token);
            let invite = api.join_invite(&code).await?;
            println!("{}", invite.guild_id);
        }
        Commands::Send {
            token,
            channel_id,
            content,
        } => {
            api.set_token(token);
            let msg = api
                .send_message(ChannelId::from_u64(channel_id), &content)
                .await?;
            println!("{}", msg.id);
        }
        Commands::History {
            token,
            channel_id,
            limit,
            before,
        } => {
            api.set_token(token);
            let messages = api
                .list_messages(
                    ChannelId::from_u64(channel_id),
                    before.map(MessageId::from_u64),
                    limit,
                )
                .await?;
            for message in messages {
                let edited = if message.edited { " (edited)" } else { "" };
                println!(
                    "{} {} {}{edited}",
                    message.id, message.author_id, message.content
                );
            }
        }
        Commands::Edit {
            token,
            channel_id,
            message_id,
            content,
        } => {
            api.set_token(token);
            api.edit_message(
                ChannelId::from_u64(channel_id),
                MessageId::from_u64(message_id),
                &content,
            )
            .await?;
            println!("ok");
        }
        Commands::Delete {
            token,
            channel_id,
            message_id,
        } => {
            api.set_token(token);
            api.delete_message(
                ChannelId::from_u64(channel_id),
                MessageId::from_u64(message_id),
            )
            .await?;
            println!("ok");
        }
        Commands::VoiceJoin {
            token,
            guild_id,
            channel_id,
        } => {
            api.set_token(token);
            let voice = api
                .join_voice(GuildId::from_u64(guild_id), ChannelId::from_u64(channel_id))
                .await?;
            println!(
                "{} {} {}",
                voice.endpoint.as_deref().unwrap_or("-"),
                voice.ssrc,
                voice.token.as_deref().unwrap_or("-")
            );
        }
        Commands::Listen { token } => {
            listen(&cli.url, token).await?;
        }
        Commands::Admin { action } => {
            administer(action).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_the_gateway_url_from_the_rest_url() {
        assert_eq!(
            gateway_url("http://127.0.0.1:8080"),
            "ws://127.0.0.1:8080/gateway"
        );
        assert_eq!(
            gateway_url("https://chat.example.org/"),
            "wss://chat.example.org/gateway"
        );
    }

    #[test]
    fn only_a_rejected_token_stops_the_listener() {
        assert!(is_fatal(&anyhow::Error::from(GatewayError::Unauthorized)));
        assert!(!is_fatal(&anyhow::Error::from(
            GatewayError::HeartbeatTimeout
        )));
        assert!(!is_fatal(&anyhow::anyhow!("connection reset by peer")));
    }

    #[test]
    fn identifiers_are_read_as_decimal_arguments_and_printed_as_decimal_text() {
        let args = ["rcord", "send", "tok", "9007199254740993", "salut"];
        let parsed = Cli::try_parse_from(args).map(|cli| cli.command);
        let Ok(Commands::Send { channel_id, .. }) = parsed else {
            panic!("send command expected");
        };
        let channel_id = ChannelId::from_u64(channel_id);
        assert_eq!(channel_id.to_string(), "9007199254740993");
        assert_eq!(
            ChannelId::parse_decimal("9007199254740993"),
            Some(channel_id)
        );
        assert!(Cli::try_parse_from(["rcord", "send", "tok", "abc", "salut"]).is_err());
    }

    #[test]
    fn parses_the_new_subcommands() {
        let args = ["rcord", "create-channel", "tok", "42", "general", "--voice"];
        let parsed = Cli::try_parse_from(args).map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::CreateChannel {
                voice: true,
                guild_id: 42,
                ..
            })
        ));
        let args = ["rcord", "history", "tok", "7", "--limit", "10"];
        let parsed = Cli::try_parse_from(args).map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::History {
                limit: 10,
                before: None,
                ..
            })
        ));
        assert!(Cli::try_parse_from(["rcord", "listen", "tok"]).is_ok());
        assert!(Cli::try_parse_from(["rcord", "voice-join", "tok", "1", "2"]).is_ok());
    }

    #[test]
    fn parses_the_administration_subcommands() {
        let parsed =
            Cli::try_parse_from(["rcord", "admin", "promote", "alice"]).map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::Admin {
                action: AdminCommand::Promote { ref username }
            }) if username == "alice"
        ));
        let parsed = Cli::try_parse_from(["rcord", "admin", "restore", "data/backups/x", "--yes"])
            .map(|cli| cli.command);
        assert!(matches!(
            parsed,
            Ok(Commands::Admin {
                action: AdminCommand::Restore { yes: true, .. }
            })
        ));
        for args in [
            &["rcord", "admin", "backup"][..],
            &["rcord", "admin", "purge"],
            &["rcord", "admin", "demote", "bob"],
        ] {
            assert!(Cli::try_parse_from(args).is_ok());
        }
        assert!(Cli::try_parse_from(["rcord", "admin", "promote"]).is_err());
    }
}
