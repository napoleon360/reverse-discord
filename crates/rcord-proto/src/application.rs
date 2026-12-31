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
pub const MAX_SUBCOMMANDS: usize = 25;
pub const COMMAND_CHOICES_MAX: usize = 25;
pub const COMMAND_CHOICE_MAX_CHARS: usize = 100;
pub const COMMAND_OPTIONS_JSON_MAX_BYTES: usize = 16_384;
pub const COMMAND_NAME_MAX_CHARS: usize = 32;
pub const COMMAND_DESCRIPTION_MAX_CHARS: usize = 100;
pub const CONTEXT_COMMANDS_PER_TYPE: usize = 5;
pub const CONTEXT_COMMAND_LIMIT_CODE: i32 = 40105;
pub const CONTEXT_COMMAND_LIMIT: &str =
    "an application cannot register more than 5 user commands and 5 message commands per scope";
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
pub const BOT_DM_OPEN_LIMIT: u32 = 5;
pub const BOT_DM_OPEN_WINDOW_SECS: u64 = 60;
pub const BOT_DM_SEND_LIMIT: u32 = 1;
pub const BOT_DM_SEND_WINDOW_SECS: u64 = 1;
pub const BOT_DM_NO_SHARED_GUILD_CODE: i32 = 40106;
pub const BOT_DM_NO_SHARED_GUILD: &str = "the application shares no server with this member";
pub const BOT_DM_BLOCKED_CODE: i32 = 40107;
pub const BOT_DM_BLOCKED: &str = "this member has blocked the application";
pub const BOT_DM_CLOSED_CODE: i32 = 40108;
pub const BOT_DM_CLOSED: &str = "this member does not accept direct messages from server members";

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
        "READY"
        | "RESUMED"
        | "INTERACTION_CREATE"
        | "SESSIONS_REVOKED"
        | crate::bot_voice::VOICE_SERVER_UPDATE
        | crate::bot_voice::VOICE_STATE_REFUSED => EventGate::Always,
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
        | "GUILD_SCREENING_UPDATE"
        | crate::onboarding::GUILD_ONBOARDING_UPDATE
        | crate::super_reactions::GUILD_SUPER_REACTIONS_UPDATE => {
            EventGate::Intent(Intents::GUILDS)
        }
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
        | crate::e2ee_devices::E2EE_DEVICES_UPDATE
        | crate::e2ee_devices::E2EE_PREKEYS_LOW
        | "APPLICATION_COMMANDS_UPDATE"
        | "GUILD_AUTOMATIONS_UPDATE"
        | "SYSTEM_CARD_UPDATE"
        | "GIF_FAVORITES_UPDATE"
        | "MEMBER_SCREENING_UPDATE"
        | "USER_GUILD_SETTINGS_UPDATE"
        | "USER_KEYBINDS_UPDATE"
        | "VOICE_INVITE_CREATE"
        | "VOICE_STREAM_REQUEST"
        | crate::voice::VOICE_CODEC_UPDATE
        | crate::voice::VOICE_RIGHTS_UPDATE
        | crate::voice::VOICE_AGREEMENTS
        | crate::voice_mls::VOICE_MLS_EXTERNAL_SENDER
        | crate::voice_mls::VOICE_MLS_CREATE
        | crate::voice_mls::VOICE_MLS_PROPOSALS
        | crate::voice_mls::VOICE_MLS_COMMIT
        | crate::voice_mls::VOICE_MLS_WELCOME
        | crate::voice_mls::VOICE_MLS_REJECTED
        | crate::voice_mls::VOICE_MLS_RESET
        | crate::activity::ACTIVITY_SESSION_CREATE
        | crate::activity::ACTIVITY_SESSION_UPDATE
        | crate::activity::ACTIVITY_SESSION_DELETE
        | crate::activity::ACTIVITY_STATE_PATCH
        | crate::activity::ACTIVITY_ACTION
        | crate::activity::ACTIVITY_REJECTED
        | crate::activity::ACTIVITY_CHANNEL_UPDATE
        | crate::activity::GUILD_ACTIVITY_STATS_UPDATE
        | crate::interaction::INTERACTION_MODAL_CREATE
        | crate::interaction::INTERACTION_DEFERRED
        | crate::personal_apps::USER_APPLICATIONS_UPDATE
        | crate::personal_apps::INTERACTION_REFUSED
        | crate::full_profile::FRIEND_NICKNAME_UPDATE
        | crate::connections::USER_CONNECTIONS_UPDATE
        | crate::automod::GUILD_RAID_UPDATE
        | crate::automod::GUILD_AUTOMOD_UPDATE
        | crate::scheduled::SCHEDULED_MESSAGE_CREATE
        | crate::scheduled::SCHEDULED_MESSAGE_UPDATE
        | crate::scheduled::SCHEDULED_MESSAGE_DELETE
        | crate::summaries::CHANNEL_SUMMARIES_UPDATE
        | crate::summaries::FRIEND_ONLINE
        | crate::summaries::ONLINE_ALERTS_UPDATE
        | crate::ignores::USER_IGNORES_UPDATE
        | crate::ignores::MESSAGE_REQUEST_UPDATE
        | crate::chess_review::CHESS_REVIEW_UPDATE
        | crate::admission::MEMBER_APPLICATION_UPDATE
        | crate::admission::GUILD_APPLICATIONS_UPDATE
        | crate::guide::GUILD_GUIDE_UPDATE
        | crate::guide::MEMBER_GUIDE_UPDATE
        | crate::boosts::GUILD_BOOSTS_UPDATE
        | crate::public_web::GUILD_PUBLIC_WEB_UPDATE
        | crate::insights::GUILD_INSIGHTS_UPDATE
        | crate::gateway::ATTACHMENT_LINKS_CLOSED
        | crate::marketplace::MOD_REVOKED => EventGate::Never,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<crate::activity::ApplicationActivity>,
    #[serde(default = "guild_install")]
    pub integration_types: Vec<IntegrationType>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integration_types: Option<Vec<IntegrationType>>,
}

impl UpdateApplicationRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.description.is_none() && self.integration_types.is_none()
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads_messages: Option<bool>,
    #[serde(default = "guild_install")]
    pub integration_types: Vec<IntegrationType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal: Option<crate::personal_apps::PersonalInstallPreview>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildMemberDetail {
    pub user: User,
    #[serde(default)]
    pub role_ids: Vec<RoleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nick: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_out_until: Option<i64>,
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
    Role,
    Number,
    Mentionable,
    Subcommand,
    SubcommandGroup,
}

impl CommandOptionType {
    pub const fn is_subcommand(self) -> bool {
        matches!(self, Self::Subcommand | Self::SubcommandGroup)
    }

    pub const fn takes_choices(self) -> bool {
        matches!(self, Self::String | Self::Integer | Self::Number)
    }

    pub const fn is_numeric(self) -> bool {
        matches!(self, Self::Integer | Self::Number)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandChoice {
    pub name: String,
    pub value: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOption {
    pub name: String,
    pub description: String,
    #[serde(rename = "type")]
    pub kind: CommandOptionType,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<CommandChoice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<CommandOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_value: Option<serde_json::Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_value: Option<serde_json::Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u16>,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub autocomplete: bool,
}

impl CommandOption {
    pub fn simple(name: &str, description: &str, kind: CommandOptionType, required: bool) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            kind,
            required,
            choices: Vec::new(),
            options: Vec::new(),
            min_value: None,
            max_value: None,
            min_length: None,
            max_length: None,
            autocomplete: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CommandType {
    #[default]
    ChatInput,
    User,
    Message,
}

impl CommandType {
    pub const ALL: [Self; 3] = [Self::ChatInput, Self::User, Self::Message];

    pub const fn code(self) -> u8 {
        match self {
            Self::ChatInput => 1,
            Self::User => 2,
            Self::Message => 3,
        }
    }

    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::ChatInput),
            2 => Some(Self::User),
            3 => Some(Self::Message),
            _ => None,
        }
    }

    pub const fn is_context_menu(self) -> bool {
        matches!(self, Self::User | Self::Message)
    }
}

impl Serialize for CommandType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.code())
    }
}

impl<'de> Deserialize<'de> for CommandType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = u8::deserialize(deserializer)?;
        Self::from_code(code).ok_or_else(|| {
            serde::de::Error::custom(format!("command type must be 1, 2 or 3, not {code}"))
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSpec {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub options: Vec<CommandOption>,
    #[serde(rename = "type", default)]
    pub kind: CommandType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_member_permissions: Option<Permissions>,
    #[serde(default = "guild_contexts", skip_serializing_if = "is_guild_only")]
    pub contexts: Vec<InteractionContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integration_types: Option<Vec<IntegrationType>>,
}

impl CommandSpec {
    pub fn chat_input(name: &str, description: &str, options: Vec<CommandOption>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            options,
            kind: CommandType::ChatInput,
            default_member_permissions: None,
            contexts: guild_contexts(),
            integration_types: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationType {
    #[default]
    GuildInstall,
    UserInstall,
}

impl IntegrationType {
    pub const fn is_guild_install(&self) -> bool {
        matches!(self, Self::GuildInstall)
    }

    pub const fn bit(self) -> i64 {
        match self {
            Self::GuildInstall => 1,
            Self::UserInstall => 2,
        }
    }

    pub fn from_bits(bits: i64) -> Vec<Self> {
        let listed: Vec<Self> = [Self::GuildInstall, Self::UserInstall]
            .into_iter()
            .filter(|kind| bits & kind.bit() != 0)
            .collect();
        if listed.is_empty() {
            guild_install()
        } else {
            listed
        }
    }

    pub fn bits_of(kinds: &[Self]) -> i64 {
        kinds.iter().fold(0, |bits, kind| bits | kind.bit())
    }
}

pub fn guild_install() -> Vec<IntegrationType> {
    vec![IntegrationType::GuildInstall]
}

pub fn integration_problem(kinds: &[IntegrationType]) -> Option<&'static str> {
    let distinct: std::collections::HashSet<IntegrationType> = kinds.iter().copied().collect();
    if kinds.is_empty() {
        Some("integration_types needs at least one of guild_install and user_install")
    } else if distinct.len() != kinds.len() {
        Some("integration_types lists an installation twice")
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionContext {
    #[default]
    Guild,
    BotDm,
    PrivateChannel,
}

impl InteractionContext {
    pub const fn is_guild(&self) -> bool {
        matches!(self, Self::Guild)
    }

    pub const fn bit(self) -> i64 {
        match self {
            Self::Guild => 1,
            Self::BotDm => 2,
            Self::PrivateChannel => 4,
        }
    }

    pub fn from_bits(bits: i64) -> Vec<Self> {
        let listed: Vec<Self> = [Self::Guild, Self::BotDm, Self::PrivateChannel]
            .into_iter()
            .filter(|context| bits & context.bit() != 0)
            .collect();
        if listed.is_empty() {
            vec![Self::Guild]
        } else {
            listed
        }
    }

    pub fn bits_of(contexts: &[Self]) -> i64 {
        contexts
            .iter()
            .fold(0, |bits, context| bits | context.bit())
    }
}

pub fn guild_contexts() -> Vec<InteractionContext> {
    vec![InteractionContext::Guild]
}

pub fn is_guild_only(contexts: &[InteractionContext]) -> bool {
    contexts == [InteractionContext::Guild]
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationCommand {
    pub id: CommandId,
    pub application_id: ApplicationId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub options: Vec<CommandOption>,
    #[serde(rename = "type", default)]
    pub kind: CommandType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_member_permissions: Option<Permissions>,
    #[serde(default = "guild_contexts", skip_serializing_if = "is_guild_only")]
    pub contexts: Vec<InteractionContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integration_types: Option<Vec<IntegrationType>>,
}

impl ApplicationCommand {
    pub fn runs_in(&self, context: InteractionContext) -> bool {
        self.contexts.contains(&context)
    }

    pub fn is_offered_to(&self, kind: IntegrationType) -> bool {
        self.integration_types
            .as_ref()
            .is_none_or(|own| own.contains(&kind))
    }

    pub fn usable_with(&self, granted: Permissions) -> bool {
        match self.default_member_permissions {
            None => true,
            Some(required) if required.is_empty() => granted.contains(Permissions::ADMINISTRATOR),
            Some(required) => granted.grants(required),
        }
    }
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
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub personal: bool,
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

pub fn choice_problem(choice: &CommandChoice) -> Option<&'static str> {
    let named = !choice.name.trim().is_empty()
        && choice.name.chars().count() <= COMMAND_CHOICE_MAX_CHARS
        && !choice.name.chars().any(char::is_control);
    if !named {
        return Some("a choice needs a name of 1 to 100 characters");
    }
    let valued = match &choice.value {
        serde_json::Value::String(text) => {
            !text.is_empty() && text.chars().count() <= COMMAND_CHOICE_MAX_CHARS
        }
        serde_json::Value::Number(number) => number.as_f64().is_some_and(f64::is_finite),
        _ => false,
    };
    (!valued).then_some("a choice value is a text of 1 to 100 characters or a number")
}

fn choice_fits(kind: CommandOptionType, value: &serde_json::Value) -> bool {
    match kind {
        CommandOptionType::String => value.is_string(),
        CommandOptionType::Integer => value.is_i64(),
        CommandOptionType::Number => value.is_number(),
        _ => false,
    }
}

fn number_of(value: &Option<serde_json::Number>) -> Option<f64> {
    value.as_ref().and_then(serde_json::Number::as_f64)
}

fn leaf_problem(command: &str, option: &CommandOption) -> Option<String> {
    let kind = option.kind;
    if !option.options.is_empty() {
        return Some(format!(
            "option {} of {command} cannot hold options",
            option.name
        ));
    }
    if !option.choices.is_empty() {
        if !kind.takes_choices() {
            return Some(format!(
                "option {} of {command} cannot offer choices",
                option.name
            ));
        }
        if option.autocomplete {
            return Some(format!(
                "option {} of {command} cannot offer both choices and autocomplete",
                option.name
            ));
        }
        if option.choices.len() > COMMAND_CHOICES_MAX {
            return Some(format!(
                "option {} of {command} offers at most {COMMAND_CHOICES_MAX} choices",
                option.name
            ));
        }
        for (index, choice) in option.choices.iter().enumerate() {
            if let Some(problem) = choice_problem(choice) {
                return Some(format!("option {} of {command}: {problem}", option.name));
            }
            if !choice_fits(kind, &choice.value) {
                return Some(format!(
                    "a choice of {} must match the option type",
                    option.name
                ));
            }
            if option.choices[..index]
                .iter()
                .any(|earlier| earlier.name == choice.name || earlier.value == choice.value)
            {
                return Some(format!("option {} repeats a choice", option.name));
            }
        }
    }
    if option.autocomplete && !kind.takes_choices() {
        return Some(format!(
            "option {} of {command} cannot use autocomplete",
            option.name
        ));
    }
    if option.min_value.is_some() || option.max_value.is_some() {
        if !kind.is_numeric() {
            return Some(format!(
                "only numbers take min_value and max_value ({})",
                option.name
            ));
        }
        let integral = |value: &Option<serde_json::Number>| {
            kind != CommandOptionType::Integer
                || value.as_ref().is_none_or(serde_json::Number::is_i64)
        };
        let ordered = match (number_of(&option.min_value), number_of(&option.max_value)) {
            (Some(min), Some(max)) => min <= max,
            _ => true,
        };
        if !integral(&option.min_value) || !integral(&option.max_value) || !ordered {
            return Some(format!(
                "option {} needs min_value <= max_value of its type",
                option.name
            ));
        }
    }
    if option.min_length.is_some() || option.max_length.is_some() {
        if kind != CommandOptionType::String {
            return Some(format!(
                "only texts take min_length and max_length ({})",
                option.name
            ));
        }
        let max = option.max_length.map_or(1_000, usize::from);
        let min = option.min_length.map_or(0, usize::from);
        if max == 0 || max > 1_000 || min > max {
            return Some(format!(
                "option {} needs 0 <= min_length <= max_length <= 1000",
                option.name
            ));
        }
    }
    None
}

fn named_problem(command: &str, options: &[CommandOption]) -> Option<String> {
    for (index, option) in options.iter().enumerate() {
        if !valid_command_name(&option.name) || !valid_command_description(&option.description) {
            return Some(format!(
                "option {:?} of {command} needs a valid name and a description",
                option.name
            ));
        }
        if options[..index]
            .iter()
            .any(|earlier| earlier.name == option.name)
        {
            return Some(format!("option {} appears twice in {command}", option.name));
        }
    }
    None
}

fn leaves_problem(command: &str, options: &[CommandOption]) -> Option<String> {
    if options.len() > MAX_COMMAND_OPTIONS {
        return Some(format!(
            "{command} cannot have more than {MAX_COMMAND_OPTIONS} options"
        ));
    }
    if let Some(problem) = named_problem(command, options) {
        return Some(problem);
    }
    let mut optional_seen = false;
    for option in options {
        if option.kind.is_subcommand() {
            return Some(format!(
                "{} cannot be nested at this depth in {command}",
                option.name
            ));
        }
        if let Some(problem) = leaf_problem(command, option) {
            return Some(problem);
        }
        if option.required && optional_seen {
            return Some(format!(
                "required options of {command} must come before optional ones"
            ));
        }
        optional_seen |= !option.required;
    }
    None
}

fn branches_problem(command: &str, options: &[CommandOption], depth: usize) -> Option<String> {
    if options.len() > MAX_SUBCOMMANDS {
        return Some(format!(
            "{command} cannot have more than {MAX_SUBCOMMANDS} subcommands"
        ));
    }
    if let Some(problem) = named_problem(command, options) {
        return Some(problem);
    }
    for option in options {
        if option.required
            || !option.choices.is_empty()
            || option.autocomplete
            || option.min_value.is_some()
            || option.max_value.is_some()
            || option.min_length.is_some()
            || option.max_length.is_some()
        {
            return Some(format!(
                "subcommand {} of {command} takes only a name, a description and options",
                option.name
            ));
        }
        let path = format!("{command} {}", option.name);
        let problem = match option.kind {
            CommandOptionType::Subcommand => leaves_problem(&path, &option.options),
            CommandOptionType::SubcommandGroup if depth == 0 => {
                if option.options.is_empty()
                    || option
                        .options
                        .iter()
                        .any(|inner| inner.kind != CommandOptionType::Subcommand)
                {
                    Some(format!("group {path} holds subcommands only"))
                } else {
                    branches_problem(&path, &option.options, depth + 1)
                }
            }
            _ => Some(format!("{path} mixes subcommands with ordinary options")),
        };
        if problem.is_some() {
            return problem;
        }
    }
    None
}

pub fn valid_context_name(name: &str) -> bool {
    let count = name.chars().count();
    (1..=COMMAND_NAME_MAX_CHARS).contains(&count)
        && name.trim() == name
        && !name.chars().any(char::is_control)
}

fn context_problem(spec: &CommandSpec) -> Option<String> {
    if !valid_context_name(&spec.name) {
        return Some(format!(
            "context menu name {:?} must be 1 to 32 characters without surrounding spaces",
            spec.name
        ));
    }
    if !spec.description.is_empty() || !spec.options.is_empty() {
        return Some(format!(
            "context menu {} takes neither a description nor options",
            spec.name
        ));
    }
    None
}

pub fn contexts_problem(
    spec: &CommandSpec,
    guild_scoped: bool,
    application: &[IntegrationType],
) -> Option<String> {
    let personal = IntegrationType::UserInstall;
    if let Some(own) = &spec.integration_types {
        if let Some(problem) = integration_problem(own) {
            return Some(format!("command {}: {problem}", spec.name));
        }
        if guild_scoped && own.contains(&personal) {
            return Some(format!(
                "command {} is scoped to a server and cannot be installed by a person",
                spec.name
            ));
        }
        if own.iter().any(|kind| !application.contains(kind)) {
            return Some(format!(
                "command {} asks for an installation that its application does not offer",
                spec.name
            ));
        }
    }
    if spec.contexts.is_empty() {
        return Some(format!("command {} needs at least one context", spec.name));
    }
    let distinct: std::collections::HashSet<InteractionContext> =
        spec.contexts.iter().copied().collect();
    if distinct.len() != spec.contexts.len() {
        return Some(format!("command {} lists a context twice", spec.name));
    }
    let direct = spec.contexts.contains(&InteractionContext::BotDm);
    if direct && guild_scoped {
        return Some(format!(
            "command {} is scoped to a server and cannot run in direct messages",
            spec.name
        ));
    }
    if spec.contexts.contains(&InteractionContext::PrivateChannel) {
        if guild_scoped {
            return Some(format!(
                "command {} is scoped to a server and cannot run in private conversations",
                spec.name
            ));
        }
        if !spec
            .integration_types
            .as_deref()
            .unwrap_or(application)
            .contains(&personal)
        {
            return Some(format!(
                "command {} runs in private conversations only when a person can install it",
                spec.name
            ));
        }
    }
    if direct && spec.kind.is_context_menu() {
        return Some(format!(
            "context menu {} cannot run in direct messages",
            spec.name
        ));
    }
    None
}

pub fn command_problem(spec: &CommandSpec) -> Option<String> {
    if spec.kind.is_context_menu() {
        return context_problem(spec);
    }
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
    let encoded = serde_json::to_string(&spec.options).map_or(usize::MAX, |json| json.len());
    if encoded > COMMAND_OPTIONS_JSON_MAX_BYTES {
        return Some(format!(
            "the options of {} exceed {COMMAND_OPTIONS_JSON_MAX_BYTES} bytes",
            spec.name
        ));
    }
    let branching = spec
        .options
        .iter()
        .any(|option| option.kind.is_subcommand());
    if branching {
        branches_problem(&spec.name, &spec.options, 0)
    } else {
        leaves_problem(&spec.name, &spec.options)
    }
}

pub fn find_option<'a>(options: &'a [CommandOption], name: &str) -> Option<&'a CommandOption> {
    options.iter().find(|option| option.name == name)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialBotStatus {
    #[serde(default)]
    pub user: Option<crate::rest::User>,
    pub online: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KNOWN_EVENTS: &[&str] = &[
        "READY",
        "RESUMED",
        "INTERACTION_CREATE",
        crate::personal_apps::USER_APPLICATIONS_UPDATE,
        crate::personal_apps::INTERACTION_REFUSED,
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
        crate::voice::VOICE_CODEC_UPDATE,
        crate::voice::VOICE_RIGHTS_UPDATE,
        crate::voice::VOICE_AGREEMENTS,
        crate::voice_mls::VOICE_MLS_EXTERNAL_SENDER,
        crate::voice_mls::VOICE_MLS_CREATE,
        crate::voice_mls::VOICE_MLS_PROPOSALS,
        crate::voice_mls::VOICE_MLS_COMMIT,
        crate::voice_mls::VOICE_MLS_WELCOME,
        crate::voice_mls::VOICE_MLS_REJECTED,
        crate::voice_mls::VOICE_MLS_RESET,
        "WATCH_STATE_UPDATE",
        "WHITEBOARD_OP",
        "WHITEBOARD_PRESENCE",
        "WHITEBOARD_REJECTED",
        crate::activity::ACTIVITY_SESSION_CREATE,
        crate::activity::ACTIVITY_SESSION_UPDATE,
        crate::activity::ACTIVITY_SESSION_DELETE,
        crate::activity::ACTIVITY_STATE_PATCH,
        crate::activity::ACTIVITY_ACTION,
        crate::activity::ACTIVITY_REJECTED,
        crate::activity::ACTIVITY_CHANNEL_UPDATE,
        crate::activity::GUILD_ACTIVITY_STATS_UPDATE,
        "E2EE_KEY_UPDATE",
        crate::e2ee_devices::E2EE_DEVICES_UPDATE,
        crate::e2ee_devices::E2EE_PREKEYS_LOW,
        "APPLICATION_COMMANDS_UPDATE",
        "GUILD_AUTOMATIONS_UPDATE",
        crate::notices::SYSTEM_CARD_UPDATE,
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
            crate::gateway::ATTACHMENT_LINKS_CLOSED,
            crate::gateway::VOICE_STATE_UPDATE,
            crate::gateway::VOICE_MODE_UPDATE,
            crate::gateway::VOICE_WHISPER_UPDATE,
            crate::e2ee::E2EE_KEY_UPDATE,
            crate::e2ee_devices::E2EE_DEVICES_UPDATE,
            crate::e2ee_devices::E2EE_PREKEYS_LOW,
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
            crate::voice::VOICE_CODEC_UPDATE,
            crate::voice::VOICE_RIGHTS_UPDATE,
            crate::voice::VOICE_AGREEMENTS,
            crate::bot_voice::VOICE_SERVER_UPDATE,
            crate::bot_voice::VOICE_STATE_REFUSED,
            crate::interaction::INTERACTION_MODAL_CREATE,
            crate::interaction::INTERACTION_DEFERRED,
            crate::full_profile::FRIEND_NICKNAME_UPDATE,
            crate::connections::USER_CONNECTIONS_UPDATE,
            crate::ignores::USER_IGNORES_UPDATE,
            crate::ignores::MESSAGE_REQUEST_UPDATE,
            crate::onboarding::GUILD_ONBOARDING_UPDATE,
            crate::automod::GUILD_RAID_UPDATE,
            crate::automod::GUILD_AUTOMOD_UPDATE,
            crate::scheduled::SCHEDULED_MESSAGE_CREATE,
            crate::scheduled::SCHEDULED_MESSAGE_UPDATE,
            crate::scheduled::SCHEDULED_MESSAGE_DELETE,
            crate::super_reactions::GUILD_SUPER_REACTIONS_UPDATE,
            crate::summaries::CHANNEL_SUMMARIES_UPDATE,
            crate::summaries::FRIEND_ONLINE,
            crate::summaries::ONLINE_ALERTS_UPDATE,
            crate::chess_review::CHESS_REVIEW_UPDATE,
            crate::marketplace::MOD_REVOKED,
        ] {
            assert_ne!(event_gate(constant), EventGate::Unclassified, "{constant}");
        }
        for private in [
            crate::summaries::CHANNEL_SUMMARIES_UPDATE,
            crate::summaries::FRIEND_ONLINE,
            crate::summaries::ONLINE_ALERTS_UPDATE,
            crate::chess_review::CHESS_REVIEW_UPDATE,
            crate::e2ee_devices::E2EE_DEVICES_UPDATE,
            crate::e2ee_devices::E2EE_PREKEYS_LOW,
            crate::marketplace::MOD_REVOKED,
        ] {
            assert!(!admits(private, Intents::all()), "{private}");
        }
        assert!(!admits(
            crate::scheduled::SCHEDULED_MESSAGE_UPDATE,
            Intents::all()
        ));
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
        assert!(admits("VOICE_SERVER_UPDATE", Intents::empty()));
        assert!(admits("VOICE_STATE_REFUSED", Intents::empty()));
        assert!(!admits("INTERACTION_MODAL_CREATE", Intents::all()));
        assert!(!admits("USER_CONNECTIONS_UPDATE", Intents::all()));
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
        assert!(bot_username("Atlas", 9).contains(BOT_USERNAME_MARK));
    }

    #[test]
    fn commands_are_validated_before_registration() {
        let option = |name: &str, required: bool| {
            CommandOption::simple(name, "un texte", CommandOptionType::String, required)
        };
        let spec = |name: &str, options: Vec<CommandOption>| {
            CommandSpec::chat_input(name, "Répète le texte", options)
        };
        assert_eq!(
            command_problem(&spec("echo", vec![option("text", true)])),
            None
        );
        assert!(command_problem(&spec("Atlas", Vec::new())).is_some());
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
            "options": [{ "name": "n", "description": "N", "type": "float" }]
        }))
        .is_err());
    }

    #[test]
    fn subcommands_choices_bounds_and_autocomplete_are_validated() {
        let parse = |value: serde_json::Value| -> CommandSpec {
            serde_json::from_value(value).expect("spec")
        };
        let moderation = parse(json!({
            "name": "mod",
            "description": "Modération",
            "options": [
                { "name": "ban", "description": "Bannir", "type": "subcommand", "options": [
                    { "name": "user", "description": "Membre", "type": "user", "required": true },
                    { "name": "days", "description": "Jours", "type": "integer", "min_value": 0, "max_value": 7 }
                ] },
                { "name": "role", "description": "Rôles", "type": "subcommand_group", "options": [
                    { "name": "add", "description": "Ajouter", "type": "subcommand", "options": [
                        { "name": "role", "description": "Rôle", "type": "role", "required": true }
                    ] }
                ] }
            ]
        }));
        assert_eq!(command_problem(&moderation), None);
        let music = parse(json!({
            "name": "play",
            "description": "Musique",
            "options": [
                { "name": "song", "description": "Titre", "type": "string", "required": true, "autocomplete": true, "max_length": 100 },
                { "name": "volume", "description": "Volume", "type": "number", "min_value": 0.0, "max_value": 1.5 },
                { "name": "mode", "description": "Mode", "type": "string", "choices": [
                    { "name": "Boucle", "value": "loop" }, { "name": "Aléatoire", "value": "shuffle" }
                ] }
            ]
        }));
        assert_eq!(command_problem(&music), None);
        let broken = |options: serde_json::Value| {
            command_problem(&parse(
                json!({ "name": "x", "description": "X", "options": options }),
            ))
        };
        assert!(broken(json!([
            { "name": "a", "description": "A", "type": "subcommand" },
            { "name": "b", "description": "B", "type": "string" }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "g", "description": "G", "type": "subcommand_group", "options": [
                { "name": "h", "description": "H", "type": "subcommand_group", "options": [] }
            ] }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "a", "description": "A", "type": "subcommand", "required": true }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "c", "description": "C", "type": "boolean", "choices": [{ "name": "Oui", "value": "yes" }] }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "c", "description": "C", "type": "integer", "choices": [{ "name": "Un", "value": "1" }] }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "c", "description": "C", "type": "string", "autocomplete": true,
              "choices": [{ "name": "Un", "value": "1" }] }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "c", "description": "C", "type": "integer", "min_value": 5, "max_value": 2 }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "c", "description": "C", "type": "integer", "min_value": 1.5 }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "c", "description": "C", "type": "user", "max_length": 4 }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "c", "description": "C", "type": "string", "min_length": 9, "max_length": 3 }
        ]))
        .is_some());
        assert!(broken(json!([
            { "name": "c", "description": "C", "type": "boolean", "autocomplete": true }
        ]))
        .is_some());
        let many: Vec<serde_json::Value> = (0..=COMMAND_CHOICES_MAX)
            .map(|index| json!({ "name": format!("n{index}"), "value": format!("v{index}") }))
            .collect();
        assert!(broken(json!([
            { "name": "c", "description": "C", "type": "string", "choices": many }
        ]))
        .is_some());
        assert!(choice_problem(&CommandChoice {
            name: "ok".into(),
            value: json!(true)
        })
        .is_some());
        assert_eq!(
            find_option(&music.options, "volume").map(|option| option.kind),
            Some(CommandOptionType::Number)
        );
    }

    #[test]
    fn context_menus_take_a_free_name_without_description_or_options() {
        let parse = |value: serde_json::Value| -> CommandSpec {
            serde_json::from_value(value).expect("spec")
        };
        let user = parse(json!({ "name": "Voir le profil", "type": 2 }));
        assert_eq!(user.kind, CommandType::User);
        assert_eq!(command_problem(&user), None);
        let message = parse(json!({
            "name": "Signaler à la modération",
            "type": 3,
            "default_member_permissions": Permissions::MANAGE_MESSAGES.bits()
        }));
        assert_eq!(message.kind, CommandType::Message);
        assert_eq!(
            message.default_member_permissions,
            Some(Permissions::MANAGE_MESSAGES)
        );
        assert_eq!(command_problem(&message), None);
        let slash = parse(json!({ "name": "ping", "description": "Pong" }));
        assert_eq!(slash.kind, CommandType::ChatInput);
        assert_eq!(
            serde_json::to_value(&slash).expect("json")["type"],
            json!(1)
        );
        assert!(command_problem(&parse(json!({ "name": "é".repeat(32), "type": 2 }))).is_none());
        assert!(command_problem(&parse(json!({ "name": "é".repeat(33), "type": 2 }))).is_some());
        assert!(command_problem(&parse(json!({ "name": " Voir", "type": 2 }))).is_some());
        assert!(command_problem(&parse(json!({ "name": "", "type": 3 }))).is_some());
        assert!(command_problem(&parse(
            json!({ "name": "Voir", "type": 2, "description": "x" })
        ))
        .is_some());
        assert!(command_problem(&parse(json!({
            "name": "Voir",
            "type": 3,
            "options": [{ "name": "a", "description": "A", "type": "string" }]
        })))
        .is_some());
        assert!(serde_json::from_value::<CommandSpec>(json!({ "name": "x", "type": 4 })).is_err());
        let gated = ApplicationCommand {
            id: CommandId::from_u64(1),
            application_id: ApplicationId::from_u64(2),
            guild_id: None,
            name: "Bannir".into(),
            description: String::new(),
            options: Vec::new(),
            kind: CommandType::User,
            default_member_permissions: Some(Permissions::BAN_MEMBERS),
            contexts: guild_contexts(),
            integration_types: None,
        };
        assert!(!gated.usable_with(Permissions::everyone_default()));
        assert!(gated.usable_with(Permissions::BAN_MEMBERS));
        assert!(gated.usable_with(Permissions::ADMINISTRATOR));
        let admins_only = ApplicationCommand {
            default_member_permissions: Some(Permissions::empty()),
            ..gated.clone()
        };
        assert!(!admins_only.usable_with(Permissions::all() - Permissions::ADMINISTRATOR));
        assert!(admins_only.usable_with(Permissions::ADMINISTRATOR));
        let open = ApplicationCommand {
            default_member_permissions: None,
            ..gated
        };
        assert!(open.usable_with(Permissions::empty()));
    }
}
