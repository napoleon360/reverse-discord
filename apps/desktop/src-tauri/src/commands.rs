use rcord_client_core::api::RestClient;
use rcord_proto::ids::{ChannelId, GuildId, MessageId};
use rcord_proto::rest::ChannelType;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt::Display;
use tokio::sync::Mutex;

pub type CommandResult = Result<Value, String>;

pub const COMMAND_NAMES: [&str; 15] = [
    "register",
    "login",
    "logout",
    "me",
    "list_guilds",
    "create_guild",
    "list_channels",
    "create_channel",
    "create_invite",
    "join_invite",
    "list_messages",
    "send_message",
    "edit_message",
    "delete_message",
    "join_voice",
];

pub struct DesktopState {
    api: Mutex<RestClient>,
}

impl DesktopState {
    pub fn new(base_url: &str, token: Option<String>) -> Result<Self, String> {
        let mut api = RestClient::new(base_url).map_err(|error| error.to_string())?;
        if let Some(token) = token {
            api.set_token(token);
        }
        Ok(Self {
            api: Mutex::new(api),
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "command", content = "args", rename_all = "snake_case")]
pub enum Command {
    Register {
        username: String,
        password: String,
    },
    Login {
        username: String,
        password: String,
    },
    Logout {},
    Me {},
    ListGuilds {},
    CreateGuild {
        name: String,
    },
    ListChannels {
        guild_id: GuildId,
    },
    CreateChannel {
        guild_id: GuildId,
        name: String,
        #[serde(default)]
        voice: bool,
    },
    CreateInvite {
        guild_id: GuildId,
        #[serde(default)]
        max_uses: Option<i64>,
        #[serde(default)]
        ttl_secs: Option<i64>,
    },
    JoinInvite {
        code: String,
    },
    ListMessages {
        channel_id: ChannelId,
        #[serde(default)]
        before: Option<MessageId>,
        #[serde(default = "default_limit")]
        limit: u32,
    },
    SendMessage {
        channel_id: ChannelId,
        content: String,
    },
    EditMessage {
        channel_id: ChannelId,
        message_id: MessageId,
        content: String,
    },
    DeleteMessage {
        channel_id: ChannelId,
        message_id: MessageId,
    },
    JoinVoice {
        guild_id: GuildId,
        channel_id: ChannelId,
    },
}

fn default_limit() -> u32 {
    50
}

fn reply<T: Serialize, E: Display>(result: Result<T, E>) -> CommandResult {
    let value = result.map_err(|error| format!("{error:#}"))?;
    serde_json::to_value(value).map_err(|error| error.to_string())
}

pub fn parse(name: &str, raw_args: &str) -> Result<Command, String> {
    let args: Value =
        serde_json::from_str(raw_args).map_err(|error| format!("invalid arguments: {error}"))?;
    serde_json::from_value(serde_json::json!({ "command": name, "args": args }))
        .map_err(|error| format!("invalid command `{name}`: {error}"))
}

pub async fn register(state: &DesktopState, username: String, password: String) -> CommandResult {
    reply(state.api.lock().await.register(&username, &password).await)
}

pub async fn login(state: &DesktopState, username: String, password: String) -> CommandResult {
    reply(state.api.lock().await.login(&username, &password).await)
}

pub async fn logout(state: &DesktopState) -> CommandResult {
    reply(state.api.lock().await.logout().await)
}

pub async fn me(state: &DesktopState) -> CommandResult {
    reply(state.api.lock().await.me().await)
}

pub async fn list_guilds(state: &DesktopState) -> CommandResult {
    reply(state.api.lock().await.list_guilds().await)
}

pub async fn create_guild(state: &DesktopState, name: String) -> CommandResult {
    reply(state.api.lock().await.create_guild(&name).await)
}

pub async fn list_channels(state: &DesktopState, guild_id: GuildId) -> CommandResult {
    reply(state.api.lock().await.list_channels(guild_id).await)
}

pub async fn create_channel(
    state: &DesktopState,
    guild_id: GuildId,
    name: String,
    voice: bool,
) -> CommandResult {
    let kind = if voice {
        ChannelType::Voice
    } else {
        ChannelType::Text
    };
    let api = state.api.lock().await;
    reply(api.create_channel(guild_id, &name, kind, None).await)
}

pub async fn create_invite(
    state: &DesktopState,
    guild_id: GuildId,
    max_uses: Option<i64>,
    ttl_secs: Option<i64>,
) -> CommandResult {
    let api = state.api.lock().await;
    reply(api.create_invite(guild_id, max_uses, ttl_secs).await)
}

pub async fn join_invite(state: &DesktopState, code: String) -> CommandResult {
    reply(state.api.lock().await.join_invite(&code).await)
}

pub async fn list_messages(
    state: &DesktopState,
    channel_id: ChannelId,
    before: Option<MessageId>,
    limit: u32,
) -> CommandResult {
    let api = state.api.lock().await;
    reply(api.list_messages(channel_id, before, limit).await)
}

pub async fn send_message(
    state: &DesktopState,
    channel_id: ChannelId,
    content: String,
) -> CommandResult {
    let api = state.api.lock().await;
    reply(api.send_message(channel_id, &content).await)
}

pub async fn edit_message(
    state: &DesktopState,
    channel_id: ChannelId,
    message_id: MessageId,
    content: String,
) -> CommandResult {
    let api = state.api.lock().await;
    reply(api.edit_message(channel_id, message_id, &content).await)
}

pub async fn delete_message(
    state: &DesktopState,
    channel_id: ChannelId,
    message_id: MessageId,
) -> CommandResult {
    let api = state.api.lock().await;
    reply(api.delete_message(channel_id, message_id).await)
}

pub async fn join_voice(
    state: &DesktopState,
    guild_id: GuildId,
    channel_id: ChannelId,
) -> CommandResult {
    let api = state.api.lock().await;
    reply(api.join_voice(guild_id, channel_id).await)
}

pub async fn invoke(state: &DesktopState, command: Command) -> CommandResult {
    match command {
        Command::Register { username, password } => register(state, username, password).await,
        Command::Login { username, password } => login(state, username, password).await,
        Command::Logout {} => logout(state).await,
        Command::Me {} => me(state).await,
        Command::ListGuilds {} => list_guilds(state).await,
        Command::CreateGuild { name } => create_guild(state, name).await,
        Command::ListChannels { guild_id } => list_channels(state, guild_id).await,
        Command::CreateChannel {
            guild_id,
            name,
            voice,
        } => create_channel(state, guild_id, name, voice).await,
        Command::CreateInvite {
            guild_id,
            max_uses,
            ttl_secs,
        } => create_invite(state, guild_id, max_uses, ttl_secs).await,
        Command::JoinInvite { code } => join_invite(state, code).await,
        Command::ListMessages {
            channel_id,
            before,
            limit,
        } => list_messages(state, channel_id, before, limit).await,
        Command::SendMessage {
            channel_id,
            content,
        } => send_message(state, channel_id, content).await,
        Command::EditMessage {
            channel_id,
            message_id,
            content,
        } => edit_message(state, channel_id, message_id, content).await,
        Command::DeleteMessage {
            channel_id,
            message_id,
        } => delete_message(state, channel_id, message_id).await,
        Command::JoinVoice {
            guild_id,
            channel_id,
        } => join_voice(state, guild_id, channel_id).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_listed_command() {
        let samples = [
            r#"{"username":"alice","password":"secret"}"#,
            r#"{"username":"alice","password":"secret"}"#,
            "{}",
            "{}",
            "{}",
            r#"{"name":"guild"}"#,
            r#"{"guild_id":1}"#,
            r#"{"guild_id":1,"name":"general"}"#,
            r#"{"guild_id":1}"#,
            r#"{"code":"abc"}"#,
            r#"{"channel_id":2}"#,
            r#"{"channel_id":2,"content":"hello"}"#,
            r#"{"channel_id":2,"message_id":3,"content":"edited"}"#,
            r#"{"channel_id":2,"message_id":3}"#,
            r#"{"guild_id":1,"channel_id":2}"#,
        ];
        for (name, args) in COMMAND_NAMES.iter().zip(samples) {
            assert!(parse(name, args).is_ok(), "{name}");
        }
    }

    #[test]
    fn applies_defaults_and_rejects_bad_input() {
        let parsed = parse("list_messages", r#"{"channel_id":2}"#);
        assert!(matches!(
            parsed,
            Ok(Command::ListMessages {
                channel_id,
                before: None,
                limit: 50
            }) if channel_id == ChannelId::from_u64(2)
        ));
        let parsed = parse(
            "create_channel",
            r#"{"guild_id":1,"name":"vocal","voice":true}"#,
        );
        assert!(matches!(
            parsed,
            Ok(Command::CreateChannel { voice: true, .. })
        ));
        assert!(parse("unknown", "{}").is_err());
        assert!(parse("login", "{}").is_err());
        assert!(parse("me", "not json").is_err());
    }

    #[test]
    fn identifiers_are_accepted_as_strings_and_returned_as_strings() {
        let parsed = parse(
            "list_messages",
            r#"{"channel_id":"9007199254740993","before":"9007199254740994","limit":10}"#,
        );
        assert!(matches!(
            parsed,
            Ok(Command::ListMessages {
                channel_id,
                before: Some(before),
                limit: 10
            }) if channel_id == ChannelId::from_u64(9_007_199_254_740_993)
                && before == MessageId::from_u64(9_007_199_254_740_994)
        ));
        let parsed = parse("join_voice", r#"{"guild_id":"12","channel_id":"34"}"#);
        assert!(matches!(
            parsed,
            Ok(Command::JoinVoice { guild_id, channel_id })
                if guild_id == GuildId::from_u64(12) && channel_id == ChannelId::from_u64(34)
        ));
        assert!(parse("list_channels", r#"{"guild_id":"douze"}"#).is_err());
        assert!(parse("list_channels", r#"{"guild_id":-1}"#).is_err());

        let listed = reply::<_, String>(Ok(vec![GuildId::from_u64(9_007_199_254_740_993)]));
        assert_eq!(listed, Ok(serde_json::json!(["9007199254740993"])));
    }

    #[test]
    fn password_is_not_part_of_error_messages() {
        let failure = parse("login", r#"{"password":"hunter2-secret"}"#);
        let message = failure.err().unwrap_or_default();
        assert!(message.contains("login"));
        assert!(!message.contains("hunter2-secret"));
    }
}
