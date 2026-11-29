use crate::ids::{ApplicationId, AutomationId, CommandId, GuildId, RoleId};
use crate::permissions::Permissions;
use crate::rest::User;
use bitflags::bitflags;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const BOT_TOKEN_PREFIX: &str = "Bot ";
pub const BOT_TOKEN_BYTES: usize = 32;
pub const BOT_USERNAME_MARK: char = '~';
pub const APPLICATION_NAME_MIN_CHARS: usize = 2;
pub const APPLICATION_NAME_MAX_CHARS: usize = 32;
pub const APPLICATION_DESCRIPTION_MAX_CHARS: usize = 400;
pub const MAX_APPLICATIONS_PER_USER: usize = 10;
pub const MAX_COMMANDS_PER_APPLICATION: usize = 50;
pub const MAX_COMMAND_OPTIONS: usize = 10;
pub const COMMAND_NAME_MAX_CHARS: usize = 32;
pub const COMMAND_DESCRIPTION_MAX_CHARS: usize = 100;
pub const BOT_REST_LIMIT: u32 = 20;
pub const BOT_REST_WINDOW_SECS: u64 = 10;
pub const BOT_GATEWAY_FRAME_LIMIT: u32 = 120;
pub const BOT_GATEWAY_FRAME_WINDOW_SECS: u64 = 60;
pub const BOT_GATEWAY_SESSIONS_MAX: usize = 2;
pub const BOT_IDENTIFY_BURST: usize = 3;
pub const BOT_IDENTIFY_WINDOW_SECS: u64 = 30;
pub const BOT_BACKOFF_MAX_SECS: u64 = 300;
pub const BOT_STABLE_SESSION_SECS: u64 = 60;
pub const APPLICATION_COMMANDS_UPDATE: &str = "APPLICATION_COMMANDS_UPDATE";
pub const APPLICATION_LIMIT_CODE: i32 = 40040;
pub const APPLICATION_OFFLINE_CODE: i32 = 40041;
pub const COMMAND_LIMIT_CODE: i32 = 40047;
pub const BOT_PEER_REFUSED_CODE: i32 = 40048;
pub const APPLICATION_LIMIT: &str = "an account cannot own more than 10 applications";
pub const APPLICATION_OFFLINE: &str = "the application is not connected to the gateway";
pub const COMMAND_LIMIT: &str = "an application cannot register more than 50 commands";
pub const BOT_PEER_REFUSED: &str =
    "bot accounts cannot be friends, direct message recipients or guild owners";

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Intents: u64 {
        const GUILDS             = 1 << 0;
        const GUILD_MEMBERS      = 1 << 1;
        const GUILD_VOICE_STATES = 1 << 7;
        const GUILD_MESSAGES     = 1 << 9;
        const GUILD_REACTIONS    = 1 << 10;
        const DIRECT_MESSAGES    = 1 << 12;
        const MESSAGE_CONTENT    = 1 << 15;
    }
}

impl Default for Intents {
    fn default() -> Self {
        Self::GUILDS | Self::GUILD_MESSAGES
    }
}

impl Serialize for Intents {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(self.bits())
    }
}

impl<'de> Deserialize<'de> for Intents {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let bits = u64::deserialize(deserializer)?;
        Ok(Self::from_bits_truncate(bits))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventGate {
    Always,
    Intent(Intents),
    Never,
    Unclassified,
}

pub fn event_gate(event: &str) -> EventGate {
    match event {
        "READY" | "RESUMED" | "INTERACTION_CREATE" | "SESSIONS_REVOKED" => EventGate::Always,
        "GUILD_CREATE"
        | "GUILD_UPDATE"
        | "GUILD_DELETE"
        | "GUILD_ROLE_CREATE"
        | "GUILD_ROLE_UPDATE"
        | "GUILD_ROLE_DELETE"
        | "GUILD_EMOJIS_UPDATE"
        | "GUILD_STICKERS_UPDATE"
        | "CHANNEL_CREATE"
        | "CHANNEL_UPDATE"
        | "CHANNEL_DELETE"
        | "CHANNEL_OVERWRITE_UPDATE"
        | "CHANNEL_OVERWRITE_DELETE"
        | "CHANNEL_PERMISSIONS_SYNC"
        | "CHANNEL_PINS_UPDATE"
        | "THREAD_CREATE"
        | "THREAD_UPDATE"
        | "FORUM_UPDATE"
        | "FORUM_POST_UPDATE"
        | "GUILD_SCREENING_UPDATE" => EventGate::Intent(Intents::GUILDS),
        "GUILD_MEMBER_ADD"
        | "GUILD_MEMBER_UPDATE"
        | "GUILD_MEMBER_REMOVE"
        | "GUILD_MEMBER_PROFILE_UPDATE"
        | "GUILD_BAN_ADD"
        | "GUILD_BAN_REMOVE" => EventGate::Intent(Intents::GUILD_MEMBERS),
        "VOICE_STATE_UPDATE" | "STAGE_STATE_UPDATE" | "VOICE_CHANNEL_STATUS_UPDATE" => {
            EventGate::Intent(Intents::GUILD_VOICE_STATES)
        }
        "MESSAGE_CREATE"
        | "MESSAGE_UPDATE"
        | "MESSAGE_DELETE"
        | "MESSAGE_DELETE_BULK"
        | "TYPING_START"
        | "POLL_VOTE_UPDATE"
        | "MESSAGE_CROSSPOSTED" => EventGate::Intent(Intents::GUILD_MESSAGES),
        "REACTION_ADD" | "REACTION_REMOVE" | "MESSAGE_REACTION_REMOVE_ALL" => {
            EventGate::Intent(Intents::GUILD_REACTIONS)
        }
        "DM_MESSAGE_CREATE" | "DM_MESSAGE_UPDATE" | "DM_MESSAGE_DELETE" | "DM_PINS_UPDATE"
        | "DM_REACTION_ADD" | "DM_REACTION_REMOVE" | "DM_UPDATE" | "DM_DELETE" => {
            EventGate::Intent(Intents::DIRECT_MESSAGES)
        }
        "PRESENCE_UPDATE"
        | "USER_UPDATE"
        | "USER_SETTINGS_UPDATE"
        | "MESSAGE_ACK"
        | "FRIEND_UPDATE"
        | "CLOSE_FRIENDS_UPDATE"
        | "BOOKMARK_CREATE"
        | "BOOKMARK_DELETE"
        | "REMINDER_CREATE"
        | "REMINDER_DELETE"
        | "REMINDER_TRIGGERED"
        | "CALL_RINGING"
        | "CALL_UPDATE"
        | "CALL_ENDED"
        | "AUDIT_LOG_ENTRY_CREATE"
        | "GUILD_EVENT_CREATE"
        | "GUILD_EVENT_UPDATE"
        | "GUILD_EVENT_DELETE"
        | "GUILD_EVENT_USER_ADD"
        | "GUILD_EVENT_USER_REMOVE"
        | "GUILD_EVENT_REMINDER"
        | "VOICE_MODE_UPDATE"
        | "VOICE_WHISPER_UPDATE"
        | "VOICE_SPEAKING"
        | "VOICE_SIGNAL"
        | "VOICE_SOUNDBOARD"
        | "WATCH_STATE_UPDATE"
        | "WHITEBOARD_OP"
        | "WHITEBOARD_PRESENCE"
        | "WHITEBOARD_REJECTED"
        | "E2EE_KEY_UPDATE"
        | "APPLICATION_COMMANDS_UPDATE"
        | "GUILD_AUTOMATIONS_UPDATE"
        | "AFK_NOTICE"
        | "AFK_RETURN"
        | "SYSTEM_CARD_UPDATE"
        | "GIF_FAVORITES_UPDATE"
        | "MEMBER_SCREENING_UPDATE"
        | "USER_GUILD_SETTINGS_UPDATE"
        | "USER_KEYBINDS_UPDATE"
        | "VOICE_INVITE_CREATE"
        | "VOICE_STREAM_REQUEST" => EventGate::Never,
        _ => EventGate::Unclassified,
    }
}

pub fn admits(event: &str, intents: Intents) -> bool {
    match event_gate(event) {
        EventGate::Always => true,
        EventGate::Intent(required) => intents.contains(required),
        EventGate::Never | EventGate::Unclassified => false,
    }
}

pub fn carries_message_content(event: &str) -> bool {
    matches!(
        event,
        "MESSAGE_CREATE" | "MESSAGE_UPDATE" | "DM_MESSAGE_CREATE" | "DM_MESSAGE_UPDATE"
    )
}

pub fn bot_token_of(header: &str) -> Option<&str> {
    header
        .strip_prefix(BOT_TOKEN_PREFIX)
        .map(str::trim)
        .filter(|token| !token.is_empty())
}

pub fn valid_application_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let length = name.chars().count();
    let printable = name.chars().all(|c| !c.is_control());
    ((APPLICATION_NAME_MIN_CHARS..=APPLICATION_NAME_MAX_CHARS).contains(&length) && printable)
        .then(|| name.to_string())
}

pub fn bot_username(name: &str, id: u64) -> String {
    let slug: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(20)
        .collect();
    let stem = if slug.is_empty() {
        "bot"
    } else {
        slug.as_str()
    };
    format!("{stem}{BOT_USERNAME_MARK}{:06}", id % 1_000_000)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Application {
    pub id: ApplicationId,
    pub owner_id: crate::ids::UserId,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    pub bot: User,
    pub intents: Intents,
    pub created_at: i64,
    #[serde(default)]
    pub command_count: u32,
    #[serde(default)]
    pub guild_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateApplicationRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateApplicationRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl UpdateApplicationRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.description.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedApplication {
    pub application: Application,
    pub token: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotTokenReset {
    pub application_id: ApplicationId,
    pub token: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateIntentsRequest {
    pub intents: Intents,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallableGuild {
    pub id: GuildId,
    pub name: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub installed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallPreview {
    pub id: ApplicationId,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    pub bot: User,
    #[serde(default)]
    pub guilds: Vec<InstallableGuild>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallRequest {
    pub guild_id: GuildId,
    pub permissions: Permissions,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationInstall {
    pub guild_id: GuildId,
    pub application_id: ApplicationId,
    #[serde(default)]
    pub role_id: Option<RoleId>,
    pub permissions: Permissions,
    pub installed: bool,
    pub bot: User,
    pub name: String,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandOptionType {
    String,
    Integer,
    Boolean,
    User,
    Channel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOption {
    pub name: String,
    pub description: String,
    #[serde(rename = "type")]
    pub kind: CommandOptionType,
    #[serde(default)]
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSpec {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub options: Vec<CommandOption>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationCommand {
    pub id: CommandId,
    pub application_id: ApplicationId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub options: Vec<CommandOption>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvailableCommand {
    #[serde(flatten)]
    pub command: ApplicationCommand,
    pub application_name: String,
    #[serde(default)]
    pub application_icon_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_id: Option<AutomationId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandScope {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandsUpdateEvent {
    pub guild_id: GuildId,
    pub application_id: ApplicationId,
}

pub fn valid_command_name(name: &str) -> bool {
    (1..=COMMAND_NAME_MAX_CHARS).contains(&name.len())
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}

pub fn valid_command_description(description: &str) -> bool {
    let trimmed = description.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= COMMAND_DESCRIPTION_MAX_CHARS
        && !trimmed.chars().any(char::is_control)
}

pub fn command_problem(spec: &CommandSpec) -> Option<String> {
    if !valid_command_name(&spec.name) {
        return Some(format!(
            "command name {:?} must be 1 to 32 lowercase letters, digits, '-' or '_'",
            spec.name
        ));
    }
    if !valid_command_description(&spec.description) {
        return Some(format!(
            "command {} needs a description of 1 to 100 characters",
            spec.name
        ));
    }
    if spec.options.len() > MAX_COMMAND_OPTIONS {
        return Some(format!(
            "command {} cannot have more than {MAX_COMMAND_OPTIONS} options",
            spec.name
        ));
    }
    let mut optional_seen = false;
    for (index, option) in spec.options.iter().enumerate() {
        if !valid_command_name(&option.name) || !valid_command_description(&option.description) {
            return Some(format!(
                "option {:?} of {} needs a valid name and a description",
                option.name, spec.name
            ));
        }
        if spec.options[..index]
            .iter()
            .any(|earlier| earlier.name == option.name)
        {
            return Some(format!(
                "option {} appears twice in {}",
                option.name, spec.name
            ));
        }
        if option.required && optional_seen {
            return Some(format!(
                "required options of {} must come before optional ones",
                spec.name
            ));
        }
        optional_seen |= !option.required;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KNOWN_EVENTS: &[&str] = &[
        "READY",
        "RESUMED",
        "INTERACTION_CREATE",
        "SESSIONS_REVOKED",
        "GUILD_CREATE",
        "GUILD_UPDATE",
        "GUILD_DELETE",
        "GUILD_ROLE_CREATE",
        "GUILD_ROLE_UPDATE",
        "GUILD_ROLE_DELETE",
        "GUILD_EMOJIS_UPDATE",
        "CHANNEL_CREATE",
        "CHANNEL_UPDATE",
        "CHANNEL_DELETE",
        "CHANNEL_OVERWRITE_UPDATE",
        "CHANNEL_OVERWRITE_DELETE",
        "CHANNEL_PERMISSIONS_SYNC",
        "CHANNEL_PINS_UPDATE",
        "THREAD_CREATE",
        "THREAD_UPDATE",
        "FORUM_UPDATE",
        "FORUM_POST_UPDATE",
        "GUILD_MEMBER_ADD",
        "GUILD_MEMBER_UPDATE",
        "GUILD_MEMBER_REMOVE",
        "GUILD_MEMBER_PROFILE_UPDATE",
        "GUILD_BAN_ADD",
        "GUILD_BAN_REMOVE",
        "VOICE_STATE_UPDATE",
        crate::stage::STAGE_STATE_UPDATE,
        "MESSAGE_CREATE",
        "MESSAGE_UPDATE",
        "MESSAGE_DELETE",
        "MESSAGE_DELETE_BULK",
        "TYPING_START",
        "POLL_VOTE_UPDATE",
        "REACTION_ADD",
        "REACTION_REMOVE",
        "DM_MESSAGE_CREATE",
        "DM_MESSAGE_UPDATE",
        "DM_MESSAGE_DELETE",
        "DM_PINS_UPDATE",
        "DM_REACTION_ADD",
        "DM_REACTION_REMOVE",
        "DM_UPDATE",
        "DM_DELETE",
        "PRESENCE_UPDATE",
        "USER_UPDATE",
        "USER_SETTINGS_UPDATE",
        "MESSAGE_ACK",
        "FRIEND_UPDATE",
        "CLOSE_FRIENDS_UPDATE",
        "BOOKMARK_CREATE",
        "BOOKMARK_DELETE",
        "REMINDER_CREATE",
        "REMINDER_DELETE",
        "REMINDER_TRIGGERED",
        "CALL_RINGING",
        "CALL_UPDATE",
        "CALL_ENDED",
        "AUDIT_LOG_ENTRY_CREATE",
        "GUILD_EVENT_CREATE",
        "GUILD_EVENT_UPDATE",
        "GUILD_EVENT_DELETE",
        "GUILD_EVENT_USER_ADD",
        "GUILD_EVENT_USER_REMOVE",
        "GUILD_EVENT_REMINDER",
        "VOICE_MODE_UPDATE",
        "VOICE_WHISPER_UPDATE",
        "VOICE_SPEAKING",
        "VOICE_SIGNAL",
        "VOICE_SOUNDBOARD",
        "WATCH_STATE_UPDATE",
        "WHITEBOARD_OP",
        "WHITEBOARD_PRESENCE",
        "WHITEBOARD_REJECTED",
        "E2EE_KEY_UPDATE",
        "APPLICATION_COMMANDS_UPDATE",
        "GUILD_AUTOMATIONS_UPDATE",
        crate::echo::AFK_NOTICE,
        crate::echo::AFK_RETURN,
        crate::echo::SYSTEM_CARD_UPDATE,
    ];

    #[test]
    fn every_known_event_is_classified_and_unknown_ones_are_refused() {
        for event in KNOWN_EVENTS {
            assert_ne!(event_gate(event), EventGate::Unclassified, "{event}");
        }
        for constant in [
            crate::gateway::MESSAGE_CREATE,
            crate::gateway::MESSAGE_UPDATE,
            crate::gateway::MESSAGE_DELETE,
            crate::gateway::MESSAGE_ACK,
            crate::gateway::TYPING_START,
            crate::gateway::GUILD_UPDATE,
            crate::gateway::GUILD_DELETE,
            crate::gateway::GUILD_MEMBER_ADD,
            crate::gateway::GUILD_MEMBER_REMOVE,
            crate::gateway::GUILD_MEMBER_UPDATE,
            crate::gateway::GUILD_ROLE_CREATE,
            crate::gateway::GUILD_ROLE_UPDATE,
            crate::gateway::GUILD_ROLE_DELETE,
            crate::gateway::CHANNEL_UPDATE,
            crate::gateway::CHANNEL_DELETE,
            crate::gateway::CHANNEL_OVERWRITE_UPDATE,
            crate::gateway::CHANNEL_OVERWRITE_DELETE,
            crate::gateway::CHANNEL_PERMISSIONS_SYNC,
            crate::gateway::USER_UPDATE,
            crate::gateway::VOICE_STATE_UPDATE,
            crate::gateway::VOICE_MODE_UPDATE,
            crate::gateway::VOICE_WHISPER_UPDATE,
            crate::e2ee::E2EE_KEY_UPDATE,
            crate::interaction::INTERACTION_CREATE,
            APPLICATION_COMMANDS_UPDATE,
            crate::automation::GUILD_AUTOMATIONS_UPDATE,
            crate::chat::GUILD_STICKERS_UPDATE,
            crate::chat::MESSAGE_REACTION_REMOVE_ALL,
            crate::chat::GIF_FAVORITES_UPDATE,
            crate::channel_tools::VOICE_CHANNEL_STATUS_UPDATE,
            crate::channel_tools::USER_GUILD_SETTINGS_UPDATE,
            crate::channel_tools::MESSAGE_CROSSPOSTED,
            crate::screening::GUILD_SCREENING_UPDATE,
            crate::screening::MEMBER_SCREENING_UPDATE,
            crate::voice_pro::USER_KEYBINDS_UPDATE,
            crate::voice_pro::VOICE_INVITE_CREATE,
            crate::voice_pro::VOICE_STREAM_REQUEST,
        ] {
            assert_ne!(event_gate(constant), EventGate::Unclassified, "{constant}");
        }
        assert_eq!(event_gate("SOMETHING_NEW"), EventGate::Unclassified);
        assert!(!admits("SOMETHING_NEW", Intents::all()));
        assert!(!admits("PRESENCE_UPDATE", Intents::all()));
        assert!(admits("READY", Intents::empty()));
        assert!(admits("INTERACTION_CREATE", Intents::empty()));
        assert!(admits("MESSAGE_CREATE", Intents::GUILD_MESSAGES));
        assert!(!admits("MESSAGE_CREATE", Intents::GUILDS));
        assert!(!admits("GUILD_MEMBER_ADD", Intents::default()));
        assert!(admits("GUILD_MEMBER_ADD", Intents::GUILD_MEMBERS));
        assert!(admits("REACTION_ADD", Intents::GUILD_REACTIONS));
        assert!(admits("DM_MESSAGE_CREATE", Intents::DIRECT_MESSAGES));
        assert!(!admits("VOICE_STATE_UPDATE", Intents::GUILDS));
        assert!(carries_message_content("MESSAGE_UPDATE"));
        assert!(!carries_message_content("MESSAGE_DELETE"));
    }

    #[test]
    fn intents_keep_their_bits_and_default_to_guilds_and_messages() {
        assert_eq!(Intents::GUILDS.bits(), 1);
        assert_eq!(Intents::GUILD_MEMBERS.bits(), 2);
        assert_eq!(Intents::GUILD_VOICE_STATES.bits(), 128);
        assert_eq!(Intents::GUILD_MESSAGES.bits(), 512);
        assert_eq!(Intents::GUILD_REACTIONS.bits(), 1024);
        assert_eq!(Intents::DIRECT_MESSAGES.bits(), 4096);
        assert_eq!(Intents::MESSAGE_CONTENT.bits(), 32_768);
        assert_eq!(Intents::default().bits(), 513);
        let parsed: Intents =
            serde_json::from_value(json!(513_u64 | (1_u64 << 40))).expect("intents");
        assert_eq!(parsed, Intents::default());
        assert_eq!(
            serde_json::to_value(Intents::all()).expect("json"),
            json!(38_531)
        );
    }

    #[test]
    fn bot_tokens_and_names_are_well_formed() {
        assert_eq!(bot_token_of("Bot abc"), Some("abc"));
        assert_eq!(bot_token_of("Bot   "), None);
        assert_eq!(bot_token_of("Bearer abc"), None);
        assert_eq!(valid_application_name("  Écho  ").as_deref(), Some("Écho"));
        assert_eq!(valid_application_name("x"), None);
        assert_eq!(valid_application_name(&"a".repeat(33)), None);
        assert_eq!(valid_application_name("a\u{7}b"), None);
        assert_eq!(bot_username("Écho Bot!", 1_234_567_890), "choBot~567890");
        assert_eq!(bot_username("???", 42), "bot~000042");
        assert!(bot_username("Echo", 9).contains(BOT_USERNAME_MARK));
    }

    #[test]
    fn commands_are_validated_before_registration() {
        let option = |name: &str, required: bool| CommandOption {
            name: name.into(),
            description: "un texte".into(),
            kind: CommandOptionType::String,
            required,
        };
        let spec = |name: &str, options: Vec<CommandOption>| CommandSpec {
            name: name.into(),
            description: "Répète le texte".into(),
            options,
        };
        assert_eq!(
            command_problem(&spec("echo", vec![option("text", true)])),
            None
        );
        assert!(command_problem(&spec("Echo", Vec::new())).is_some());
        assert!(command_problem(&spec("é", Vec::new())).is_some());
        assert!(command_problem(&spec(&"a".repeat(33), Vec::new())).is_some());
        assert!(
            command_problem(&spec("echo", vec![option("a", false), option("b", true)])).is_some()
        );
        assert!(
            command_problem(&spec("echo", vec![option("a", true), option("a", true)])).is_some()
        );
        let crowded: Vec<CommandOption> = (0..=MAX_COMMAND_OPTIONS)
            .map(|index| option(&format!("o{index}"), false))
            .collect();
        assert!(command_problem(&spec("echo", crowded)).is_some());
        let wire: CommandSpec = serde_json::from_value(json!({
            "name": "echo",
            "description": "Répète",
            "options": [{ "name": "text", "description": "Texte", "type": "string", "required": true }]
        }))
        .expect("spec");
        assert_eq!(wire.options[0].kind, CommandOptionType::String);
        assert!(serde_json::from_value::<CommandSpec>(json!({
            "name": "echo",
            "description": "Répète",
            "options": [{ "name": "n", "description": "N", "type": "number" }]
        }))
        .is_err());
    }
}
