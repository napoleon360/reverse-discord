use crate::application::CommandChoice;
use crate::embed::is_false;
use crate::ids::{
    ApplicationId, AttachmentId, AutomationId, ChannelId, CommandId, GuildId, InteractionId,
    MessageId, ModalId, RoleId, UserId, WebhookId,
};
use crate::rest::{ChannelType, Message, User};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const INTERACTION_CREATE: &str = "INTERACTION_CREATE";
pub const INTERACTION_MODAL_CREATE: &str = "INTERACTION_MODAL_CREATE";
pub const INTERACTION_DEFERRED: &str = "INTERACTION_DEFERRED";
pub const INTERACTION_DEADLINE_MS: u64 = 5_000;
pub const CONTEXT_DEADLINE_MS: u64 = 3_000;
pub const INTERACTION_TOKEN_TTL_SECS: u64 = 900;
pub const INTERACTION_TOKEN_BYTES: usize = 32;
pub const EPHEMERAL_KEEP_SECS: u64 = 900;
pub const FOLLOWUPS_MAX: usize = 10;
pub const MODAL_TTL_SECS: u64 = 600;
pub const MODAL_TITLE_MAX_CHARS: usize = 45;
pub const MODAL_FIELDS_MAX: usize = 5;
pub const TEXT_INPUT_LABEL_MAX_CHARS: usize = 45;
pub const TEXT_INPUT_PLACEHOLDER_MAX_CHARS: usize = 100;
pub const TEXT_INPUT_VALUE_MAX_CHARS: usize = 4_000;
pub const AUTOCOMPLETE_WAIT_MS: u64 = 3_000;
pub const AUTOCOMPLETE_VALUE_MAX_CHARS: usize = 100;
pub const MAX_RICH_EMBEDS: usize = 10;
pub const RICH_TITLE_MAX_CHARS: usize = 256;
pub const RICH_AUTHOR_MAX_CHARS: usize = 256;
pub const RICH_DESCRIPTION_MAX_CHARS: usize = 4_096;
pub const RICH_FIELDS_MAX: usize = 25;
pub const RICH_FIELD_NAME_MAX_CHARS: usize = 256;
pub const RICH_FIELD_VALUE_MAX_CHARS: usize = 1_024;
pub const RICH_FOOTER_MAX_CHARS: usize = 2_048;
pub const RICH_TOTAL_MAX_CHARS: usize = 6_000;
pub const RICH_URL_MAX_CHARS: usize = 2_000;
pub const RICH_COLOR_MAX: u32 = 0x00FF_FFFF;
pub const RICH_TIMESTAMP_MAX_MS: i64 = 253_402_300_799_999;
pub const MAX_ACTION_ROWS: usize = 5;
pub const MAX_ROW_COMPONENTS: usize = 5;
pub const CUSTOM_ID_MAX_CHARS: usize = 100;
pub const BUTTON_LABEL_MAX_CHARS: usize = 80;
pub const SELECT_PLACEHOLDER_MAX_CHARS: usize = 150;
pub const SELECT_OPTIONS_MAX: usize = 25;
pub const SELECT_OPTION_MAX_CHARS: usize = 100;
pub const COMPONENT_EMOJI_MAX_CHARS: usize = 32;
pub const OPTION_STRING_MAX_CHARS: usize = 1_000;
pub const APP_ONLY_CODE: i32 = 40044;
pub const APP_CHANNEL_REFUSED_CODE: i32 = 40045;
pub const MEDIA_URL_REFUSED_CODE: i32 = 40046;
pub const INTERACTION_ANSWERED_CODE: i32 = 40049;
pub const FOLLOWUP_LIMIT_CODE: i32 = 40089;
pub const MODAL_INVALID_CODE: i32 = 40090;
pub const MESSAGE_FILES_MAX: usize = 10;
pub const ATTACHMENT_DESCRIPTION_MAX_CHARS: usize = 1_024;
pub const ATTACHMENT_SCHEME: &str = "attachment://";
pub const BOT_FILES_LIMIT: u32 = 60;
pub const BOT_FILES_WINDOW_SECS: u64 = 60;
pub const EMBED_FILE_TYPE_CODE: i32 = 40109;
pub const EMBED_FILE_TYPE: &str =
    "attachment:// must name a png, jpeg, gif or webp file of this message";
pub const FILES_LIMIT_CODE: i32 = 40110;
pub const FILES_LIMIT: &str = "a message carries at most 10 files";
pub const EPHEMERAL_FILES_CODE: i32 = 40111;
pub const EPHEMERAL_FILES: &str = "ephemeral responses cannot carry files";
pub const APP_ONLY: &str = "only applications and webhooks can send embeds or components";
pub const APP_CHANNEL_REFUSED: &str = "the application cannot see this channel";
pub const MEDIA_URL_REFUSED: &str =
    "image URLs must be https on a public host or point to this server's own media";
pub const INTERACTION_ANSWERED: &str = "this interaction has already been answered";
pub const FOLLOWUP_LIMIT: &str = "an interaction accepts at most 10 follow-up messages";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbedFieldSpec {
    pub name: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub inline: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbedFooter {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbedAuthor {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbedMedia {
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichEmbed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<EmbedFieldSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer: Option<EmbedFooter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<EmbedMedia>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<EmbedMedia>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<EmbedAuthor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<i64>,
}

impl RichEmbed {
    pub fn text_length(&self) -> usize {
        let count = |text: &Option<String>| text.as_deref().map_or(0, |text| text.chars().count());
        count(&self.title)
            + count(&self.description)
            + self
                .footer
                .as_ref()
                .map_or(0, |footer| footer.text.chars().count())
            + self
                .author
                .as_ref()
                .map_or(0, |author| author.name.chars().count())
            + self
                .fields
                .iter()
                .map(|field| field.name.chars().count() + field.value.chars().count())
                .sum::<usize>()
    }

    pub fn is_blank(&self) -> bool {
        self.text_length() == 0 && self.thumbnail.is_none() && self.image.is_none()
    }

    pub fn texts(&self) -> Vec<&str> {
        let mut texts: Vec<&str> = [
            self.title.as_deref(),
            self.description.as_deref(),
            self.footer.as_ref().map(|footer| footer.text.as_str()),
            self.author.as_ref().map(|author| author.name.as_str()),
        ]
        .into_iter()
        .flatten()
        .collect();
        for field in &self.fields {
            texts.push(field.name.as_str());
            texts.push(field.value.as_str());
        }
        texts
    }

    pub fn media_urls(&self) -> Vec<&str> {
        [
            self.thumbnail.as_ref().map(|media| media.url.as_str()),
            self.image.as_ref().map(|media| media.url.as_str()),
            self.author
                .as_ref()
                .and_then(|author| author.icon_url.as_deref()),
            self.footer
                .as_ref()
                .and_then(|footer| footer.icon_url.as_deref()),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn media_urls_mut(&mut self) -> Vec<&mut String> {
        let mut urls = Vec::new();
        if let Some(thumbnail) = self.thumbnail.as_mut() {
            urls.push(&mut thumbnail.url);
        }
        if let Some(image) = self.image.as_mut() {
            urls.push(&mut image.url);
        }
        if let Some(icon) = self
            .author
            .as_mut()
            .and_then(|author| author.icon_url.as_mut())
        {
            urls.push(icon);
        }
        if let Some(icon) = self
            .footer
            .as_mut()
            .and_then(|footer| footer.icon_url.as_mut())
        {
            urls.push(icon);
        }
        urls
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Success,
    Danger,
    Link,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Button {
    pub style: ButtonStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectOption {
    pub label: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub default: bool,
}

const fn one() -> u8 {
    1
}

const fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectMenu {
    pub custom_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    pub options: Vec<SelectOption>,
    #[serde(default = "one")]
    pub min_values: u8,
    #[serde(default = "one")]
    pub max_values: u8,
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitySelect {
    pub custom_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default = "one")]
    pub min_values: u8,
    #[serde(default = "one")]
    pub max_values: u8,
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_types: Vec<ChannelType>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub default_values: Vec<String>,
}

impl EntitySelect {
    pub fn accepts_channel(&self, kind: ChannelType) -> bool {
        self.channel_types.is_empty() || self.channel_types.contains(&kind)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Component {
    Button(Button),
    Select(SelectMenu),
    UserSelect(EntitySelect),
    RoleSelect(EntitySelect),
    MentionableSelect(EntitySelect),
    ChannelSelect(EntitySelect),
}

impl Component {
    pub fn custom_id(&self) -> Option<&str> {
        match self {
            Self::Button(button) => button.custom_id.as_deref(),
            Self::Select(select) => Some(select.custom_id.as_str()),
            Self::UserSelect(select)
            | Self::RoleSelect(select)
            | Self::MentionableSelect(select)
            | Self::ChannelSelect(select) => Some(select.custom_id.as_str()),
        }
    }

    pub const fn kind(&self) -> ComponentKind {
        match self {
            Self::Button(_) => ComponentKind::Button,
            Self::Select(_) => ComponentKind::Select,
            Self::UserSelect(_) => ComponentKind::UserSelect,
            Self::RoleSelect(_) => ComponentKind::RoleSelect,
            Self::MentionableSelect(_) => ComponentKind::MentionableSelect,
            Self::ChannelSelect(_) => ComponentKind::ChannelSelect,
        }
    }

    pub const fn is_menu(&self) -> bool {
        !matches!(self, Self::Button(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentKind {
    Button,
    Select,
    UserSelect,
    RoleSelect,
    MentionableSelect,
    ChannelSelect,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionRow {
    pub components: Vec<Component>,
}

pub fn component_texts(rows: &[ActionRow]) -> Vec<&str> {
    let mut texts = Vec::new();
    for component in rows.iter().flat_map(|row| &row.components) {
        match component {
            Component::Button(button) => {
                texts.extend(button.label.as_deref());
                texts.extend(button.url.as_deref());
            }
            Component::Select(select) => {
                texts.extend(select.placeholder.as_deref());
                for option in &select.options {
                    texts.push(option.label.as_str());
                    texts.extend(option.description.as_deref());
                }
            }
            Component::UserSelect(select)
            | Component::RoleSelect(select)
            | Component::MentionableSelect(select)
            | Component::ChannelSelect(select) => texts.extend(select.placeholder.as_deref()),
        }
    }
    texts
}

pub fn find_component<'a>(rows: &'a [ActionRow], custom_id: &str) -> Option<&'a Component> {
    rows.iter()
        .flat_map(|row| row.components.iter())
        .find(|component| component.custom_id() == Some(custom_id))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextInputStyle {
    #[default]
    Short,
    Paragraph,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextInput {
    pub custom_id: String,
    pub label: String,
    #[serde(default)]
    pub style: TextInputStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default = "yes")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u16>,
}

impl TextInput {
    pub fn bounds(&self) -> (usize, usize) {
        let max = self
            .max_length
            .map_or(TEXT_INPUT_VALUE_MAX_CHARS, usize::from)
            .min(TEXT_INPUT_VALUE_MAX_CHARS);
        let min = self.min_length.map_or(0, usize::from).min(max);
        (min, max)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalSpec {
    pub custom_id: String,
    pub title: String,
    pub components: Vec<TextInput>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalValue {
    pub custom_id: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModalCreate {
    pub id: ModalId,
    pub interaction_id: InteractionId,
    pub application_id: ApplicationId,
    pub application_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_icon_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    pub custom_id: String,
    pub title: String,
    pub components: Vec<TextInput>,
    pub expires_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageInteraction {
    pub id: InteractionId,
    pub name: String,
    pub user_id: UserId,
    #[serde(default, skip_serializing_if = "is_false")]
    pub deferred: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub context_menu: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub personal: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<UsedControl>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsedControl {
    Button,
    Menu,
    Form,
}

impl UsedControl {
    pub fn of(data: &InteractionData) -> Option<Self> {
        match data {
            InteractionData::Component {
                component_type: ComponentKind::Button,
                ..
            } => Some(Self::Button),
            InteractionData::Component { .. } => Some(Self::Menu),
            InteractionData::ModalSubmit { .. } => Some(Self::Form),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppMessage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application_id: Option<ApplicationId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook_id: Option<WebhookId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_id: Option<AutomationId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed_id: Option<crate::feed::FeedId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_id: Option<crate::channel_tools::FollowId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub embeds: Vec<RichEmbed>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<ActionRow>,
    #[serde(
        default,
        deserialize_with = "crate::layout::known_components",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub layout: Vec<crate::layout::LayoutComponent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interaction: Option<MessageInteraction>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub ephemeral: bool,
}

impl AppMessage {
    pub fn flags(&self) -> u32 {
        if self.layout.is_empty() {
            0
        } else {
            crate::layout::IS_COMPONENTS_V2
        }
    }

    pub fn control(&self, custom_id: &str) -> Option<Component> {
        find_component(&self.components, custom_id)
            .cloned()
            .or_else(|| crate::layout::control(&self.layout, custom_id))
    }

    pub fn launched_by(&self) -> Option<UserId> {
        self.interaction
            .as_ref()
            .filter(|interaction| interaction.personal)
            .map(|interaction| interaction.user_id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionValue {
    pub name: String,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<OptionValue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InteractionRequest {
    Command {
        channel_id: ChannelId,
        command_id: CommandId,
        #[serde(default)]
        options: Vec<OptionValue>,
    },
    Component {
        channel_id: ChannelId,
        message_id: MessageId,
        custom_id: String,
        #[serde(default)]
        values: Vec<String>,
    },
    ModalSubmit {
        modal_id: ModalId,
        #[serde(default)]
        values: Vec<ModalValue>,
    },
    Autocomplete {
        channel_id: ChannelId,
        command_id: CommandId,
        #[serde(default)]
        options: Vec<OptionValue>,
        focused: String,
    },
    UserCommand {
        channel_id: ChannelId,
        command_id: CommandId,
        target_id: UserId,
    },
    MessageCommand {
        channel_id: ChannelId,
        command_id: CommandId,
        target_id: MessageId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionAccepted {
    pub id: InteractionId,
    pub application_id: ApplicationId,
    pub deadline_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_id: Option<AutomationId>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub completed: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub personal: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutocompleteChoices {
    #[serde(default)]
    pub choices: Vec<CommandChoice>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedOption {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: crate::application::CommandOptionType,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<ResolvedOption>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub focused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedMember {
    #[serde(default)]
    pub role_ids: Vec<RoleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nick: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_out_until: Option<i64>,
    #[serde(default = "crate::Permissions::empty")]
    pub permissions: crate::Permissions,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedData {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub users: BTreeMap<String, User>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub members: BTreeMap<String, ResolvedMember>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub messages: BTreeMap<String, Message>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InteractionData {
    Command {
        command_id: CommandId,
        name: String,
        #[serde(default)]
        options: Vec<ResolvedOption>,
    },
    Component {
        custom_id: String,
        component_type: ComponentKind,
        #[serde(default)]
        values: Vec<String>,
    },
    ModalSubmit {
        custom_id: String,
        #[serde(default)]
        fields: Vec<ModalValue>,
    },
    Autocomplete {
        command_id: CommandId,
        name: String,
        #[serde(default)]
        options: Vec<ResolvedOption>,
    },
    UserCommand {
        command_id: CommandId,
        name: String,
        target_id: UserId,
        #[serde(default)]
        resolved: ResolvedData,
    },
    MessageCommand {
        command_id: CommandId,
        name: String,
        target_id: MessageId,
        #[serde(default)]
        resolved: ResolvedData,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionCreate {
    pub id: InteractionId,
    pub token: String,
    pub application_id: ApplicationId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(
        default,
        skip_serializing_if = "crate::application::InteractionContext::is_guild"
    )]
    pub context: crate::application::InteractionContext,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    #[serde(
        default,
        skip_serializing_if = "crate::application::IntegrationType::is_guild_install"
    )]
    pub integration_type: crate::application::IntegrationType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    pub user: User,
    pub data: InteractionData,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<Box<Message>>,
    #[serde(default = "crate::Permissions::empty")]
    pub app_permissions: crate::Permissions,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentRef {
    pub id: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub spoiler: bool,
}

impl AttachmentRef {
    pub fn raw_id(&self) -> Option<u64> {
        match &self.id {
            serde_json::Value::Number(number) => number.as_u64(),
            serde_json::Value::String(text) => text.trim().parse().ok(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageFile {
    pub id: AttachmentId,
    pub filename: String,
    pub image: bool,
    pub video: bool,
}

pub fn attachment_name(url: &str) -> Option<&str> {
    url.strip_prefix(ATTACHMENT_SCHEME)
}

pub fn attachment_refs_problem(embeds: &[RichEmbed], files: &[MessageFile]) -> Option<String> {
    for embed in embeds {
        for url in embed.media_urls() {
            let Some(name) = attachment_name(url) else {
                continue;
            };
            if !files.iter().any(|file| file.filename == name && file.image) {
                return Some(format!("{EMBED_FILE_TYPE}: {name}"));
            }
        }
    }
    None
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionMessage {
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub embeds: Vec<RichEmbed>,
    #[serde(default)]
    pub components: crate::layout::Components,
    #[serde(
        default,
        deserialize_with = "crate::layout::any_flags",
        skip_serializing_if = "crate::layout::no_flags"
    )]
    pub flags: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub ephemeral: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<AttachmentRef>>,
    #[serde(skip)]
    pub files: Vec<MessageFile>,
    #[serde(skip)]
    pub kept: Vec<AttachmentId>,
}

impl InteractionMessage {
    pub fn listed(&self) -> &[AttachmentRef] {
        self.attachments.as_deref().unwrap_or_default()
    }

    pub fn carries_files(&self) -> bool {
        !self.files.is_empty() || !self.listed().is_empty()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeferredData {
    #[serde(default, skip_serializing_if = "is_false")]
    pub ephemeral: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InteractionResponse {
    ChannelMessage {
        data: InteractionMessage,
    },
    UpdateMessage {
        data: InteractionMessage,
    },
    DeferredChannelMessage {
        #[serde(default)]
        data: DeferredData,
    },
    DeferredUpdateMessage,
    Modal {
        data: ModalSpec,
    },
    AutocompleteResult {
        #[serde(default)]
        data: AutocompleteChoices,
    },
}

fn within(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(|c| c.is_control() && c != '\n')
}

fn filled(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && within(text, max)
}

pub(crate) fn optional(text: &Option<String>, max: usize) -> bool {
    text.as_deref().is_none_or(|text| filled(text, max))
}

fn single_line(text: &str, max: usize) -> bool {
    filled(text, max) && !text.contains('\n')
}

pub fn is_https_link(url: &str) -> bool {
    url.len() <= RICH_URL_MAX_CHARS
        && url.strip_prefix("https://").is_some_and(|rest| {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            !host.is_empty() && !host.contains('@') && !rest.chars().any(char::is_whitespace)
        })
}

pub fn embeds_problem(embeds: &[RichEmbed]) -> Option<String> {
    if embeds.len() > MAX_RICH_EMBEDS {
        return Some(format!("a message holds at most {MAX_RICH_EMBEDS} embeds"));
    }
    let mut total = 0;
    for embed in embeds {
        if embed.is_blank() {
            return Some(
                "an embed needs a title, a description, a field, a footer, an author or an image"
                    .into(),
            );
        }
        let shaped = optional(&embed.title, RICH_TITLE_MAX_CHARS)
            && optional(&embed.description, RICH_DESCRIPTION_MAX_CHARS)
            && embed
                .footer
                .as_ref()
                .is_none_or(|footer| filled(&footer.text, RICH_FOOTER_MAX_CHARS))
            && embed.author.as_ref().is_none_or(|author| {
                single_line(&author.name, RICH_AUTHOR_MAX_CHARS)
                    && author.url.as_deref().is_none_or(is_https_link)
            })
            && embed.fields.len() <= RICH_FIELDS_MAX
            && embed.fields.iter().all(|field| {
                filled(&field.name, RICH_FIELD_NAME_MAX_CHARS)
                    && filled(&field.value, RICH_FIELD_VALUE_MAX_CHARS)
            })
            && embed.color.is_none_or(|color| color <= RICH_COLOR_MAX)
            && embed
                .timestamp
                .is_none_or(|at| (0..=RICH_TIMESTAMP_MAX_MS).contains(&at))
            && embed.url.as_deref().is_none_or(is_https_link);
        if !shaped {
            return Some("an embed exceeds its limits (title 256, author 256 on one line, description 4096, 25 fields of 256 and 1024, footer 2048, color 0 to 16777215, timestamp in Unix milliseconds, https links)".into());
        }
        total += embed.text_length();
    }
    (total > RICH_TOTAL_MAX_CHARS)
        .then(|| format!("the embeds of a message hold at most {RICH_TOTAL_MAX_CHARS} characters"))
}

fn custom_id_ok(custom_id: &str) -> bool {
    filled(custom_id, CUSTOM_ID_MAX_CHARS)
}

fn button_problem(button: &Button) -> Option<&'static str> {
    if button.label.is_none() && button.emoji.is_none() {
        return Some("a button needs a label or an emoji");
    }
    if !optional(&button.label, BUTTON_LABEL_MAX_CHARS)
        || !optional(&button.emoji, COMPONENT_EMOJI_MAX_CHARS)
    {
        return Some("a button label holds at most 80 characters");
    }
    match (button.style, &button.custom_id, &button.url) {
        (ButtonStyle::Link, None, Some(url)) if is_https_link(url) => None,
        (ButtonStyle::Link, _, _) => Some("a link button needs an https url and no custom_id"),
        (_, Some(custom_id), None) if custom_id_ok(custom_id) => None,
        _ => Some("a button needs a custom_id of 1 to 100 characters and no url"),
    }
}

fn select_problem(select: &SelectMenu) -> Option<&'static str> {
    if !custom_id_ok(&select.custom_id) {
        return Some("a select menu needs a custom_id of 1 to 100 characters");
    }
    if !optional(&select.placeholder, SELECT_PLACEHOLDER_MAX_CHARS) {
        return Some("a select placeholder holds at most 150 characters");
    }
    if select.options.is_empty() || select.options.len() > SELECT_OPTIONS_MAX {
        return Some("a select menu holds 1 to 25 options");
    }
    let shaped = select.options.iter().enumerate().all(|(index, option)| {
        filled(&option.label, SELECT_OPTION_MAX_CHARS)
            && filled(&option.value, SELECT_OPTION_MAX_CHARS)
            && optional(&option.description, SELECT_OPTION_MAX_CHARS)
            && optional(&option.emoji, COMPONENT_EMOJI_MAX_CHARS)
            && !select.options[..index]
                .iter()
                .any(|earlier| earlier.value == option.value)
    });
    if !shaped {
        return Some("select options need distinct values, labels of 1 to 100 characters and emojis of at most 32");
    }
    let count = select.options.len();
    let bounded = select.min_values <= select.max_values
        && usize::from(select.max_values) <= count
        && select.max_values >= 1;
    (!bounded).then_some("select menus need 0 <= min_values <= max_values <= options")
}

fn entity_select_problem(select: &EntitySelect, channels: bool) -> Option<&'static str> {
    if !custom_id_ok(&select.custom_id) {
        return Some("a select menu needs a custom_id of 1 to 100 characters");
    }
    if !optional(&select.placeholder, SELECT_PLACEHOLDER_MAX_CHARS) {
        return Some("a select placeholder holds at most 150 characters");
    }
    let bounded = select.min_values <= select.max_values
        && select.max_values >= 1
        && usize::from(select.max_values) <= SELECT_OPTIONS_MAX;
    if !bounded {
        return Some("user, role and channel menus need 0 <= min_values <= max_values <= 25");
    }
    if !channels && !select.channel_types.is_empty() {
        return Some("channel_types only applies to a channel menu");
    }
    let distinct_kinds = select
        .channel_types
        .iter()
        .enumerate()
        .all(|(index, kind)| !select.channel_types[..index].contains(kind));
    if !distinct_kinds {
        return Some("channel_types lists each channel type once");
    }
    let defaults = select.default_values.len() <= usize::from(select.max_values)
        && select
            .default_values
            .iter()
            .enumerate()
            .all(|(index, value)| {
                crate::ids::Snowflake::parse_decimal(value).is_some()
                    && !select.default_values[..index].contains(value)
            });
    (!defaults).then_some("default_values holds at most max_values distinct identifiers")
}

pub(crate) fn row_problem(row: &ActionRow, seen: &mut Vec<String>) -> Option<String> {
    if row.components.is_empty() || row.components.len() > MAX_ROW_COMPONENTS {
        return Some(format!("a row holds 1 to {MAX_ROW_COMPONENTS} components"));
    }
    let menus = row
        .components
        .iter()
        .filter(|component| component.is_menu())
        .count();
    if menus > 0 && row.components.len() > 1 {
        return Some("a select menu fills its row alone".into());
    }
    for component in &row.components {
        let problem = match component {
            Component::Button(button) => button_problem(button),
            Component::Select(select) => select_problem(select),
            Component::UserSelect(select)
            | Component::RoleSelect(select)
            | Component::MentionableSelect(select) => entity_select_problem(select, false),
            Component::ChannelSelect(select) => entity_select_problem(select, true),
        };
        if let Some(problem) = problem {
            return Some(problem.into());
        }
        if let Some(custom_id) = component.custom_id() {
            if seen.iter().any(|earlier| earlier == custom_id) {
                return Some(format!("custom_id {custom_id} appears twice"));
            }
            seen.push(custom_id.to_string());
        }
    }
    None
}

pub fn components_problem(rows: &[ActionRow]) -> Option<String> {
    if rows.len() > MAX_ACTION_ROWS {
        return Some(format!(
            "a message holds at most {MAX_ACTION_ROWS} rows of components"
        ));
    }
    let mut seen = Vec::new();
    rows.iter().find_map(|row| row_problem(row, &mut seen))
}

pub fn select_values_problem(select: &SelectMenu, values: &[String]) -> Option<&'static str> {
    let count = values.len();
    if count < usize::from(select.min_values) || count > usize::from(select.max_values) {
        return Some("the number of chosen values is outside the menu bounds");
    }
    let known = values.iter().enumerate().all(|(index, value)| {
        select.options.iter().any(|option| &option.value == value)
            && !values[..index].contains(value)
    });
    (!known).then_some("chosen values must be distinct options of the menu")
}

pub fn entity_values_problem(select: &EntitySelect, values: &[String]) -> Option<&'static str> {
    let count = values.len();
    if count < usize::from(select.min_values) || count > usize::from(select.max_values) {
        return Some("the number of chosen values is outside the menu bounds");
    }
    let shaped = values.iter().enumerate().all(|(index, value)| {
        crate::ids::Snowflake::parse_decimal(value).is_some() && !values[..index].contains(value)
    });
    (!shaped).then_some("chosen values must be distinct identifiers")
}

pub fn modal_problem(modal: &ModalSpec) -> Option<String> {
    if !custom_id_ok(&modal.custom_id) {
        return Some("a modal needs a custom_id of 1 to 100 characters".into());
    }
    if !single_line(&modal.title, MODAL_TITLE_MAX_CHARS) {
        return Some("a modal needs a title of 1 to 45 characters on one line".into());
    }
    if modal.components.is_empty() || modal.components.len() > MODAL_FIELDS_MAX {
        return Some(format!("a modal holds 1 to {MODAL_FIELDS_MAX} text inputs"));
    }
    for (index, input) in modal.components.iter().enumerate() {
        if !custom_id_ok(&input.custom_id)
            || modal.components[..index]
                .iter()
                .any(|earlier| earlier.custom_id == input.custom_id)
        {
            return Some(
                "text inputs need distinct custom_id values of 1 to 100 characters".into(),
            );
        }
        if !single_line(&input.label, TEXT_INPUT_LABEL_MAX_CHARS) {
            return Some("a text input needs a label of 1 to 45 characters on one line".into());
        }
        if !optional(&input.placeholder, TEXT_INPUT_PLACEHOLDER_MAX_CHARS) {
            return Some("a text input placeholder holds at most 100 characters".into());
        }
        let max = input
            .max_length
            .map_or(TEXT_INPUT_VALUE_MAX_CHARS, usize::from);
        let min = input.min_length.map_or(0, usize::from);
        if max == 0 || max > TEXT_INPUT_VALUE_MAX_CHARS || min > max {
            return Some("text input lengths need 0 <= min_length <= max_length <= 4000".into());
        }
        if let Some(value) = input.value.as_deref() {
            let length = value.chars().count();
            let fits = within(value, max)
                && (input.style == TextInputStyle::Paragraph || !value.contains('\n'));
            if !fits || length > max {
                return Some("a prefilled value must fit its text input".into());
            }
        }
    }
    None
}

pub fn modal_values_problem(modal: &[TextInput], values: &[ModalValue]) -> Option<String> {
    for (index, value) in values.iter().enumerate() {
        if !modal.iter().any(|input| input.custom_id == value.custom_id)
            || values[..index]
                .iter()
                .any(|earlier| earlier.custom_id == value.custom_id)
        {
            return Some(format!("unknown or repeated field {}", value.custom_id));
        }
    }
    for input in modal {
        let given = values
            .iter()
            .find(|value| value.custom_id == input.custom_id)
            .map_or("", |value| value.value.as_str());
        let length = given.chars().count();
        let (min, max) = input.bounds();
        if given.trim().is_empty() {
            if input.required {
                return Some(format!("the field {} is required", input.label));
            }
            continue;
        }
        if length < min || length > max {
            return Some(format!(
                "the field {} holds {min} to {max} characters",
                input.label
            ));
        }
        let lines_allowed = input.style == TextInputStyle::Paragraph;
        if given
            .chars()
            .any(|c| c.is_control() && (c != '\n' || !lines_allowed))
        {
            return Some(format!(
                "the field {} holds characters it does not accept",
                input.label
            ));
        }
    }
    None
}

pub fn autocomplete_problem(choices: &[CommandChoice]) -> Option<String> {
    if choices.len() > crate::application::COMMAND_CHOICES_MAX {
        return Some("an autocomplete answer holds at most 25 choices".into());
    }
    choices
        .iter()
        .find_map(crate::application::choice_problem)
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn button(custom_id: &str) -> Component {
        Component::Button(Button {
            style: ButtonStyle::Primary,
            label: Some("Encore".into()),
            emoji: None,
            custom_id: Some(custom_id.into()),
            url: None,
            disabled: false,
        })
    }

    fn select(custom_id: &str, values: &[&str]) -> SelectMenu {
        SelectMenu {
            custom_id: custom_id.into(),
            placeholder: Some("Choisir".into()),
            options: values
                .iter()
                .map(|value| SelectOption {
                    label: value.to_uppercase(),
                    value: (*value).into(),
                    description: None,
                    emoji: None,
                    default: false,
                })
                .collect(),
            min_values: 1,
            max_values: 1,
            disabled: false,
        }
    }

    fn input(custom_id: &str, style: TextInputStyle) -> TextInput {
        TextInput {
            custom_id: custom_id.into(),
            label: "Sujet".into(),
            style,
            placeholder: None,
            value: None,
            required: true,
            min_length: Some(3),
            max_length: Some(20),
        }
    }

    #[test]
    fn rich_embeds_are_bounded_like_the_interface_draws_them() {
        let embed = RichEmbed {
            title: Some("Écho".into()),
            description: Some("bonjour".into()),
            url: Some("https://example.org/a".into()),
            color: Some(0x5865F2),
            fields: vec![EmbedFieldSpec {
                name: "Auteur".into(),
                value: "alice".into(),
                inline: true,
            }],
            footer: Some(EmbedFooter {
                text: "rcord".into(),
                icon_url: None,
            }),
            ..RichEmbed::default()
        };
        assert_eq!(embeds_problem(std::slice::from_ref(&embed)), None);
        assert_eq!(embed.text_length(), 4 + 7 + 5 + 6 + 5);
        let blank = RichEmbed::default();
        assert!(embeds_problem(&[blank]).is_some());
        let colored = RichEmbed {
            color: Some(0x0100_0000),
            ..embed.clone()
        };
        assert!(embeds_problem(&[colored]).is_some());
        let linked = RichEmbed {
            url: Some("javascript:alert(1)".into()),
            ..embed.clone()
        };
        assert!(embeds_problem(&[linked]).is_some());
        let crowded = RichEmbed {
            fields: vec![
                EmbedFieldSpec {
                    name: "n".into(),
                    value: "v".into(),
                    inline: false
                };
                RICH_FIELDS_MAX + 1
            ],
            ..embed.clone()
        };
        assert!(embeds_problem(&[crowded]).is_some());
        let heavy = RichEmbed {
            description: Some("x".repeat(RICH_DESCRIPTION_MAX_CHARS)),
            ..embed.clone()
        };
        assert!(embeds_problem(&[heavy.clone(), heavy]).is_some());
        assert!(embeds_problem(&vec![embed.clone(); MAX_RICH_EMBEDS + 1]).is_some());
        let wire = serde_json::to_value(RichEmbed {
            title: Some("t".into()),
            ..RichEmbed::default()
        })
        .expect("json");
        assert_eq!(wire, json!({ "title": "t" }));
        let authored = RichEmbed {
            author: Some(EmbedAuthor {
                name: "Modération".into(),
                url: Some("https://example.org/m".into()),
                icon_url: Some("https://example.org/i.png".into()),
            }),
            image: Some(EmbedMedia {
                url: "https://example.org/big.png".into(),
            }),
            timestamp: Some(1_795_000_000_000),
            ..RichEmbed::default()
        };
        assert_eq!(embeds_problem(std::slice::from_ref(&authored)), None);
        assert_eq!(authored.text_length(), 10);
        assert!(!RichEmbed {
            image: authored.image.clone(),
            ..RichEmbed::default()
        }
        .is_blank());
        let mut resolvable = authored.clone();
        resolvable.footer = Some(EmbedFooter {
            text: "pied".into(),
            icon_url: Some("https://example.org/f.png".into()),
        });
        assert_eq!(resolvable.media_urls_mut().len(), 3);
        assert_eq!(resolvable.texts(), vec!["pied", "Modération"]);
        let multiline = RichEmbed {
            author: Some(EmbedAuthor {
                name: "a\nb".into(),
                url: None,
                icon_url: None,
            }),
            ..RichEmbed::default()
        };
        assert!(embeds_problem(&[multiline]).is_some());
        let late = RichEmbed {
            timestamp: Some(RICH_TIMESTAMP_MAX_MS + 1),
            ..authored
        };
        assert!(embeds_problem(&[late]).is_some());
    }

    #[test]
    fn components_follow_rows_of_five_and_lone_select_menus() {
        let row = ActionRow {
            components: vec![button("a"), button("b")],
        };
        assert_eq!(components_problem(std::slice::from_ref(&row)), None);
        assert!(components_problem(&[ActionRow {
            components: vec![button("a"), button("a")]
        }])
        .is_some());
        assert!(components_problem(&[ActionRow {
            components: (0..6).map(|index| button(&format!("b{index}"))).collect()
        }])
        .is_some());
        assert!(components_problem(&vec![row.clone(); 6]).is_some());
        let menu = ActionRow {
            components: vec![Component::Select(select("menu", &["a", "b"]))],
        };
        assert_eq!(components_problem(&[row.clone(), menu.clone()]), None);
        assert!(components_problem(&[ActionRow {
            components: vec![Component::Select(select("menu", &["a"])), button("x")]
        }])
        .is_some());
        let link = Component::Button(Button {
            style: ButtonStyle::Link,
            label: Some("Doc".into()),
            emoji: None,
            custom_id: None,
            url: Some("https://example.org/doc".into()),
            disabled: false,
        });
        assert_eq!(
            components_problem(&[ActionRow {
                components: vec![link]
            }]),
            None
        );
        let hybrid = Component::Button(Button {
            style: ButtonStyle::Link,
            label: Some("Doc".into()),
            emoji: None,
            custom_id: Some("x".into()),
            url: Some("https://example.org/doc".into()),
            disabled: false,
        });
        assert!(components_problem(&[ActionRow {
            components: vec![hybrid]
        }])
        .is_some());
        let wire = serde_json::to_value(&menu).expect("json");
        assert_eq!(wire["components"][0]["type"], "select");
        assert_eq!(
            find_component(&[row, menu], "menu").map(Component::kind),
            Some(ComponentKind::Select)
        );
        let people = EntitySelect {
            custom_id: "who".into(),
            placeholder: Some("Membre".into()),
            min_values: 1,
            max_values: 3,
            disabled: false,
            channel_types: Vec::new(),
            default_values: Vec::new(),
        };
        let rows = [ActionRow {
            components: vec![Component::UserSelect(people.clone())],
        }];
        assert_eq!(components_problem(&rows), None);
        assert_eq!(
            serde_json::to_value(&rows[0]).expect("json")["components"][0]["type"],
            "user_select"
        );
        assert!(components_problem(&[ActionRow {
            components: vec![Component::RoleSelect(people.clone()), button("x")]
        }])
        .is_some());
        assert!(components_problem(&[ActionRow {
            components: vec![Component::ChannelSelect(EntitySelect {
                max_values: 26,
                ..people.clone()
            })]
        }])
        .is_some());
        assert_eq!(
            entity_values_problem(&people, &["12".into(), "13".into()]),
            None
        );
        assert!(entity_values_problem(&people, &["12".into(), "12".into()]).is_some());
        assert!(entity_values_problem(&people, &["douze".into()]).is_some());
        assert!(entity_values_problem(&people, &[]).is_some());
    }

    #[test]
    fn menus_carry_emojis_channel_types_and_default_values() {
        let mut colours = select("couleur", &["rouge", "vert"]);
        colours.options[0].emoji = Some("🔴".into());
        let menu = ActionRow {
            components: vec![Component::Select(colours.clone())],
        };
        assert_eq!(components_problem(std::slice::from_ref(&menu)), None);
        let wire = serde_json::to_value(&menu).expect("json");
        assert_eq!(wire["components"][0]["options"][0]["emoji"], "🔴");
        assert!(wire["components"][0]["options"][1].get("emoji").is_none());
        colours.options[1].emoji = Some("x".repeat(COMPONENT_EMOJI_MAX_CHARS + 1));
        assert!(components_problem(&[ActionRow {
            components: vec![Component::Select(colours)]
        }])
        .is_some());
        let logs = EntitySelect {
            custom_id: "logs".into(),
            placeholder: None,
            min_values: 0,
            max_values: 1,
            disabled: false,
            channel_types: vec![ChannelType::Text],
            default_values: vec!["42".into()],
        };
        let row = ActionRow {
            components: vec![Component::ChannelSelect(logs.clone())],
        };
        assert_eq!(components_problem(std::slice::from_ref(&row)), None);
        let wire = serde_json::to_value(&row).expect("json");
        assert_eq!(wire["components"][0]["channel_types"][0], "text");
        assert_eq!(wire["components"][0]["default_values"][0], "42");
        let back: ActionRow = serde_json::from_value(wire).expect("round trip");
        assert_eq!(back, row);
        assert!(logs.accepts_channel(ChannelType::Text));
        assert!(!logs.accepts_channel(ChannelType::Voice));
        let open = EntitySelect {
            channel_types: Vec::new(),
            ..logs.clone()
        };
        assert!(open.accepts_channel(ChannelType::Voice));
        let stored: EntitySelect = serde_json::from_value(serde_json::json!({
            "custom_id": "ancien"
        }))
        .expect("older menus still parse");
        assert!(stored.channel_types.is_empty() && stored.default_values.is_empty());
        for refused in [
            Component::RoleSelect(logs.clone()),
            Component::ChannelSelect(EntitySelect {
                default_values: vec!["1".into(), "2".into()],
                ..logs.clone()
            }),
            Component::ChannelSelect(EntitySelect {
                default_values: vec!["salon".into()],
                ..logs.clone()
            }),
            Component::ChannelSelect(EntitySelect {
                channel_types: vec![ChannelType::Text, ChannelType::Text],
                ..logs.clone()
            }),
        ] {
            assert!(components_problem(&[ActionRow {
                components: vec![refused]
            }])
            .is_some());
        }
    }

    #[test]
    fn chosen_values_must_belong_to_the_menu() {
        let menu = select("menu", &["rouge", "vert", "bleu"]);
        assert_eq!(select_values_problem(&menu, &["vert".into()]), None);
        assert!(select_values_problem(&menu, &[]).is_some());
        assert!(select_values_problem(&menu, &["noir".into()]).is_some());
        assert!(select_values_problem(&menu, &["vert".into(), "bleu".into()]).is_some());
        let wide = SelectMenu {
            max_values: 2,
            ..menu
        };
        assert_eq!(
            select_values_problem(&wide, &["vert".into(), "bleu".into()]),
            None
        );
        assert!(select_values_problem(&wide, &["vert".into(), "vert".into()]).is_some());
    }

    #[test]
    fn modals_hold_five_bounded_text_inputs_and_submissions_respect_them() {
        let modal = ModalSpec {
            custom_id: "ticket".into(),
            title: "Ouvrir un ticket".into(),
            components: vec![
                input("subject", TextInputStyle::Short),
                TextInput {
                    required: false,
                    min_length: None,
                    max_length: Some(200),
                    ..input("details", TextInputStyle::Paragraph)
                },
            ],
        };
        assert_eq!(modal_problem(&modal), None);
        assert!(modal_problem(&ModalSpec {
            title: "x".repeat(MODAL_TITLE_MAX_CHARS + 1),
            ..modal.clone()
        })
        .is_some());
        assert!(modal_problem(&ModalSpec {
            components: vec![input("a", TextInputStyle::Short); MODAL_FIELDS_MAX + 1],
            ..modal.clone()
        })
        .is_some());
        assert!(modal_problem(&ModalSpec {
            components: vec![
                input("a", TextInputStyle::Short),
                input("a", TextInputStyle::Short)
            ],
            ..modal.clone()
        })
        .is_some());
        assert!(modal_problem(&ModalSpec {
            components: vec![TextInput {
                min_length: Some(30),
                ..input("a", TextInputStyle::Short)
            }],
            ..modal.clone()
        })
        .is_some());
        assert!(modal_problem(&ModalSpec {
            components: vec![TextInput {
                value: Some("deux\nlignes".into()),
                ..input("a", TextInputStyle::Short)
            }],
            ..modal.clone()
        })
        .is_some());
        let value = |custom_id: &str, text: &str| ModalValue {
            custom_id: custom_id.into(),
            value: text.into(),
        };
        let fields = &modal.components;
        assert_eq!(
            modal_values_problem(fields, &[value("subject", "Remboursement")]),
            None
        );
        assert_eq!(
            modal_values_problem(
                fields,
                &[
                    value("subject", "Aide"),
                    value("details", "ligne 1\nligne 2")
                ]
            ),
            None
        );
        assert!(modal_values_problem(fields, &[]).is_some());
        assert!(modal_values_problem(fields, &[value("subject", "ab")]).is_some());
        assert!(modal_values_problem(fields, &[value("subject", &"x".repeat(21))]).is_some());
        assert!(modal_values_problem(fields, &[value("subject", "deux\nlignes")]).is_some());
        assert!(modal_values_problem(
            fields,
            &[value("subject", "Aide"), value("subject", "Aide")]
        )
        .is_some());
        assert!(
            modal_values_problem(fields, &[value("subject", "Aide"), value("x", "y")]).is_some()
        );
        let wire: InteractionResponse = serde_json::from_value(json!({
            "type": "modal",
            "data": {
                "custom_id": "ticket",
                "title": "Ticket",
                "components": [{ "custom_id": "subject", "label": "Sujet", "style": "paragraph" }]
            }
        }))
        .expect("modal response");
        let InteractionResponse::Modal { data } = wire else {
            panic!("expected a modal");
        };
        assert!(data.components[0].required);
        assert_eq!(data.components[0].style, TextInputStyle::Paragraph);
        assert_eq!(data.components[0].bounds(), (0, TEXT_INPUT_VALUE_MAX_CHARS));
    }

    #[test]
    fn interaction_payloads_are_tagged_by_type() {
        let request: InteractionRequest = serde_json::from_value(json!({
            "type": "command",
            "channel_id": "5",
            "command_id": "9",
            "options": [{ "name": "text", "value": "salut" }]
        }))
        .expect("command request");
        assert!(matches!(request, InteractionRequest::Command { .. }));
        let nested: InteractionRequest = serde_json::from_value(json!({
            "type": "command",
            "channel_id": "5",
            "command_id": "9",
            "options": [{ "name": "ban", "options": [{ "name": "user", "value": "3" }] }]
        }))
        .expect("subcommand request");
        let InteractionRequest::Command { options, .. } = nested else {
            panic!("expected a command");
        };
        assert!(options[0].value.is_null());
        assert_eq!(options[0].options[0].name, "user");
        let click: InteractionRequest = serde_json::from_value(json!({
            "type": "component",
            "channel_id": "5",
            "message_id": "6",
            "custom_id": "again"
        }))
        .expect("component request");
        assert!(matches!(click, InteractionRequest::Component { values, .. } if values.is_empty()));
        let submit: InteractionRequest = serde_json::from_value(json!({
            "type": "modal_submit",
            "modal_id": "12",
            "values": [{ "custom_id": "subject", "value": "Aide" }]
        }))
        .expect("modal submit");
        assert!(
            matches!(submit, InteractionRequest::ModalSubmit { values, .. } if values.len() == 1)
        );
        let typing: InteractionRequest = serde_json::from_value(json!({
            "type": "autocomplete",
            "channel_id": "5",
            "command_id": "9",
            "options": [{ "name": "song", "value": "bea" }],
            "focused": "song"
        }))
        .expect("autocomplete");
        assert!(
            matches!(typing, InteractionRequest::Autocomplete { focused, .. } if focused == "song")
        );
        let response: InteractionResponse = serde_json::from_value(json!({
            "type": "channel_message",
            "data": { "content": "chut", "ephemeral": true }
        }))
        .expect("response");
        assert!(matches!(
            response,
            InteractionResponse::ChannelMessage { data } if data.ephemeral && data.content == "chut"
        ));
        let deferred: InteractionResponse =
            serde_json::from_value(json!({ "type": "deferred_channel_message" }))
                .expect("deferred");
        assert_eq!(
            deferred,
            InteractionResponse::DeferredChannelMessage {
                data: DeferredData { ephemeral: false }
            }
        );
        let quiet: InteractionResponse =
            serde_json::from_value(json!({ "type": "deferred_update_message" })).expect("ack");
        assert_eq!(quiet, InteractionResponse::DeferredUpdateMessage);
        let suggestions: InteractionResponse = serde_json::from_value(json!({
            "type": "autocomplete_result",
            "data": { "choices": [{ "name": "Beatles", "value": "beatles" }] }
        }))
        .expect("autocomplete result");
        let InteractionResponse::AutocompleteResult { data } = suggestions else {
            panic!("expected choices");
        };
        assert_eq!(autocomplete_problem(&data.choices), None);
        assert!(serde_json::from_value::<InteractionResponse>(json!({ "type": "pong" })).is_err());
        assert!(is_https_link("https://example.org/a?b=c"));
        assert!(!is_https_link("https://user@example.org/"));
        assert!(!is_https_link("http://example.org/"));
        assert!(!is_https_link("https:///x"));
        let interaction = MessageInteraction {
            id: InteractionId::from_u64(1),
            name: "ping".into(),
            user_id: UserId::from_u64(2),
            deferred: false,
            context_menu: false,
            personal: false,
            control: None,
        };
        assert!(serde_json::to_value(&interaction)
            .expect("json")
            .get("deferred")
            .is_none());
    }
}
