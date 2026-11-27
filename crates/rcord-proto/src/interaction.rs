use crate::embed::is_false;
use crate::ids::{
    ApplicationId, AutomationId, ChannelId, CommandId, GuildId, InteractionId, MessageId, UserId,
    WebhookId,
};
use crate::rest::{Message, User};
use serde::{Deserialize, Serialize};

pub const INTERACTION_CREATE: &str = "INTERACTION_CREATE";
pub const INTERACTION_DEADLINE_MS: u64 = 5_000;
pub const INTERACTION_TOKEN_BYTES: usize = 32;
pub const EPHEMERAL_KEEP_SECS: u64 = 900;
pub const MAX_RICH_EMBEDS: usize = 10;
pub const RICH_TITLE_MAX_CHARS: usize = 256;
pub const RICH_DESCRIPTION_MAX_CHARS: usize = 4_096;
pub const RICH_FIELDS_MAX: usize = 25;
pub const RICH_FIELD_NAME_MAX_CHARS: usize = 256;
pub const RICH_FIELD_VALUE_MAX_CHARS: usize = 1_024;
pub const RICH_FOOTER_MAX_CHARS: usize = 2_048;
pub const RICH_TOTAL_MAX_CHARS: usize = 6_000;
pub const RICH_URL_MAX_CHARS: usize = 2_000;
pub const RICH_COLOR_MAX: u32 = 0x00FF_FFFF;
pub const MAX_ACTION_ROWS: usize = 5;
pub const MAX_ROW_COMPONENTS: usize = 5;
pub const CUSTOM_ID_MAX_CHARS: usize = 100;
pub const BUTTON_LABEL_MAX_CHARS: usize = 80;
pub const SELECT_PLACEHOLDER_MAX_CHARS: usize = 150;
pub const SELECT_OPTIONS_MAX: usize = 25;
pub const SELECT_OPTION_MAX_CHARS: usize = 100;
pub const OPTION_STRING_MAX_CHARS: usize = 1_000;
pub const APP_ONLY_CODE: i32 = 40044;
pub const APP_CHANNEL_REFUSED_CODE: i32 = 40045;
pub const MEDIA_URL_REFUSED_CODE: i32 = 40046;
pub const INTERACTION_ANSWERED_CODE: i32 = 40049;
pub const APP_ONLY: &str = "only applications and webhooks can send embeds or components";
pub const APP_CHANNEL_REFUSED: &str = "the application cannot see this channel";
pub const MEDIA_URL_REFUSED: &str =
    "image URLs must be https on a public host or point to this server's own media";
pub const INTERACTION_ANSWERED: &str = "this interaction has already been answered";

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
                .fields
                .iter()
                .map(|field| field.name.chars().count() + field.value.chars().count())
                .sum::<usize>()
    }

    pub fn is_blank(&self) -> bool {
        self.text_length() == 0 && self.thumbnail.is_none()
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
    #[serde(default, skip_serializing_if = "is_false")]
    pub default: bool,
}

const fn one() -> u8 {
    1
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
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Component {
    Button(Button),
    Select(SelectMenu),
}

impl Component {
    pub fn custom_id(&self) -> Option<&str> {
        match self {
            Self::Button(button) => button.custom_id.as_deref(),
            Self::Select(select) => Some(select.custom_id.as_str()),
        }
    }

    pub const fn kind(&self) -> ComponentKind {
        match self {
            Self::Button(_) => ComponentKind::Button,
            Self::Select(_) => ComponentKind::Select,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentKind {
    Button,
    Select,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionRow {
    pub components: Vec<Component>,
}

pub fn find_component<'a>(rows: &'a [ActionRow], custom_id: &str) -> Option<&'a Component> {
    rows.iter()
        .flat_map(|row| row.components.iter())
        .find(|component| component.custom_id() == Some(custom_id))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageInteraction {
    pub id: InteractionId,
    pub name: String,
    pub user_id: UserId,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interaction: Option<MessageInteraction>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub ephemeral: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionValue {
    pub name: String,
    pub value: serde_json::Value,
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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedOption {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: crate::application::CommandOptionType,
    pub value: serde_json::Value,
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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionCreate {
    pub id: InteractionId,
    pub token: String,
    pub application_id: ApplicationId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub user: User,
    pub data: InteractionData,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<Box<Message>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionMessage {
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub embeds: Vec<RichEmbed>,
    #[serde(default)]
    pub components: Vec<ActionRow>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub ephemeral: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InteractionResponse {
    ChannelMessage { data: InteractionMessage },
    UpdateMessage { data: InteractionMessage },
}

fn within(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(|c| c.is_control() && c != '\n')
}

fn filled(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && within(text, max)
}

fn optional(text: &Option<String>, max: usize) -> bool {
    text.as_deref().is_none_or(|text| filled(text, max))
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
                "an embed needs a title, a description, a field, a footer or a thumbnail".into(),
            );
        }
        let shaped = optional(&embed.title, RICH_TITLE_MAX_CHARS)
            && optional(&embed.description, RICH_DESCRIPTION_MAX_CHARS)
            && embed
                .footer
                .as_ref()
                .is_none_or(|footer| filled(&footer.text, RICH_FOOTER_MAX_CHARS))
            && embed.fields.len() <= RICH_FIELDS_MAX
            && embed.fields.iter().all(|field| {
                filled(&field.name, RICH_FIELD_NAME_MAX_CHARS)
                    && filled(&field.value, RICH_FIELD_VALUE_MAX_CHARS)
            })
            && embed.color.is_none_or(|color| color <= RICH_COLOR_MAX)
            && embed.url.as_deref().is_none_or(is_https_link);
        if !shaped {
            return Some("an embed exceeds its limits (title 256, description 4096, 25 fields of 256 and 1024, footer 2048, color 0 to 16777215, https url)".into());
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
    if !optional(&button.label, BUTTON_LABEL_MAX_CHARS) || !optional(&button.emoji, 32) {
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
            && !select.options[..index]
                .iter()
                .any(|earlier| earlier.value == option.value)
    });
    if !shaped {
        return Some("select options need distinct values and labels of 1 to 100 characters");
    }
    let count = select.options.len();
    let bounded = select.min_values <= select.max_values
        && usize::from(select.max_values) <= count
        && select.max_values >= 1;
    (!bounded).then_some("select menus need 0 <= min_values <= max_values <= options")
}

pub fn components_problem(rows: &[ActionRow]) -> Option<String> {
    if rows.len() > MAX_ACTION_ROWS {
        return Some(format!(
            "a message holds at most {MAX_ACTION_ROWS} rows of components"
        ));
    }
    let mut seen: Vec<&str> = Vec::new();
    for row in rows {
        if row.components.is_empty() || row.components.len() > MAX_ROW_COMPONENTS {
            return Some(format!("a row holds 1 to {MAX_ROW_COMPONENTS} components"));
        }
        let selects = row
            .components
            .iter()
            .filter(|component| matches!(component, Component::Select(_)))
            .count();
        if selects > 0 && row.components.len() > 1 {
            return Some("a select menu fills its row alone".into());
        }
        for component in &row.components {
            let problem = match component {
                Component::Button(button) => button_problem(button),
                Component::Select(select) => select_problem(select),
            };
            if let Some(problem) = problem {
                return Some(problem.into());
            }
            if let Some(custom_id) = component.custom_id() {
                if seen.contains(&custom_id) {
                    return Some(format!("custom_id {custom_id} appears twice"));
                }
                seen.push(custom_id);
            }
        }
    }
    None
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
                    default: false,
                })
                .collect(),
            min_values: 1,
            max_values: 1,
            disabled: false,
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
            }),
            thumbnail: None,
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
        assert!(embeds_problem(&vec![embed; MAX_RICH_EMBEDS + 1]).is_some());
        let wire = serde_json::to_value(RichEmbed {
            title: Some("t".into()),
            ..RichEmbed::default()
        })
        .expect("json");
        assert_eq!(wire, json!({ "title": "t" }));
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
    fn interaction_payloads_are_tagged_by_type() {
        let request: InteractionRequest = serde_json::from_value(json!({
            "type": "command",
            "channel_id": "5",
            "command_id": "9",
            "options": [{ "name": "text", "value": "salut" }]
        }))
        .expect("command request");
        assert!(matches!(request, InteractionRequest::Command { .. }));
        let click: InteractionRequest = serde_json::from_value(json!({
            "type": "component",
            "channel_id": "5",
            "message_id": "6",
            "custom_id": "again"
        }))
        .expect("component request");
        assert!(matches!(click, InteractionRequest::Component { values, .. } if values.is_empty()));
        let response: InteractionResponse = serde_json::from_value(json!({
            "type": "channel_message",
            "data": { "content": "chut", "ephemeral": true }
        }))
        .expect("response");
        assert!(matches!(
            response,
            InteractionResponse::ChannelMessage { data } if data.ephemeral && data.content == "chut"
        ));
        assert!(serde_json::from_value::<InteractionResponse>(json!({ "type": "pong" })).is_err());
        assert!(is_https_link("https://example.org/a?b=c"));
        assert!(!is_https_link("https://user@example.org/"));
        assert!(!is_https_link("http://example.org/"));
        assert!(!is_https_link("https:///x"));
    }
}
