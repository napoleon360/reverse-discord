use crate::application::{valid_command_description, valid_command_name};
use crate::ids::{AutomationId, ChannelId, GuildId, MessageId, RoleId, UserId};
use serde::{Deserialize, Serialize};

pub const AUTOMATIONS_MAX: usize = 25;
pub const AUTOMATION_NAME_MAX_CHARS: usize = 100;
pub const AUTOMATION_ACTIONS_MAX: usize = 5;
pub const AUTOMATION_KEYWORDS_MAX: usize = 10;
pub const AUTOMATION_KEYWORD_MAX_CHARS: usize = 60;
pub const AUTOMATION_TEXT_MAX_CHARS: usize = 2_000;
pub const AUTOMATION_TITLE_MAX_CHARS: usize = 256;
pub const AUTOMATION_OUTPUT_MAX_CHARS: usize = 4_000;
pub const AUTOMATION_EMOJI_MAX_BYTES: usize = 64;
pub const AUTOMATION_COOLDOWN_MAX_SECS: u32 = 86_400;
pub const KEYWORD_COOLDOWN_MIN_SECS: u32 = 5;
pub const AUTOMATION_COLOR_MAX: u32 = 0x00FF_FFFF;
pub const AUTOMATION_AUTHOR_NAME: &str = "Automatisations";
pub const GUILD_AUTOMATIONS_UPDATE: &str = "GUILD_AUTOMATIONS_UPDATE";
pub const AUTOMATION_LIMIT_CODE: i32 = 40050;
pub const AUTOMATION_ROLE_REFUSED_CODE: i32 = 40051;
pub const AUTOMATION_COMMAND_TAKEN_CODE: i32 = 40052;
pub const AUTOMATION_COOLDOWN_CODE: i32 = 40053;
pub const AUTOMATION_LIMIT: &str = "a guild holds at most 25 automations";
pub const AUTOMATION_ROLE_REFUSED: &str =
    "an automation cannot manage the everyone role, a role at or above your highest role, or a role carrying permissions you lack";
pub const AUTOMATION_COMMAND_TAKEN: &str = "this command name is already used in this server";
pub const AUTOMATION_COOLDOWN: &str = "this command is cooling down, try again in a few seconds";

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerKind {
    MemberJoin,
    SlashCommand,
    KeywordMatch,
    ReactionAdd,
}

impl TriggerKind {
    pub const ALL: [Self; 4] = [
        Self::MemberJoin,
        Self::SlashCommand,
        Self::KeywordMatch,
        Self::ReactionAdd,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MemberJoin => "member_join",
            Self::SlashCommand => "slash_command",
            Self::KeywordMatch => "keyword_match",
            Self::ReactionAdd => "reaction_add",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }

    pub const fn default_cooldown_secs(self) -> u32 {
        match self {
            Self::KeywordMatch => 30,
            Self::SlashCommand => 3,
            Self::MemberJoin | Self::ReactionAdd => 0,
        }
    }

    pub const fn minimum_cooldown_secs(self) -> u32 {
        match self {
            Self::KeywordMatch => KEYWORD_COOLDOWN_MIN_SECS,
            Self::SlashCommand | Self::MemberJoin | Self::ReactionAdd => 0,
        }
    }

    pub const fn cools_per_member(self) -> bool {
        !matches!(self, Self::KeywordMatch)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AutomationTrigger {
    MemberJoin,
    SlashCommand {
        name: String,
        description: String,
    },
    KeywordMatch {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        channel_id: Option<ChannelId>,
        keywords: Vec<String>,
    },
    ReactionAdd {
        channel_id: ChannelId,
        message_id: MessageId,
        emoji: String,
        #[serde(default = "yes")]
        remove_on_unreact: bool,
    },
}

impl AutomationTrigger {
    pub const fn kind(&self) -> TriggerKind {
        match self {
            Self::MemberJoin => TriggerKind::MemberJoin,
            Self::SlashCommand { .. } => TriggerKind::SlashCommand,
            Self::KeywordMatch { .. } => TriggerKind::KeywordMatch,
            Self::ReactionAdd { .. } => TriggerKind::ReactionAdd,
        }
    }

    pub fn command_name(&self) -> Option<&str> {
        match self {
            Self::SlashCommand { name, .. } => Some(name),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AutomationAction {
    AssignRole {
        role_id: RoleId,
    },
    RemoveRole {
        role_id: RoleId,
    },
    SendMessage {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        channel_id: Option<ChannelId>,
        content: String,
    },
    SendEmbed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        channel_id: Option<ChannelId>,
        title: String,
        #[serde(default)]
        description: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<u32>,
    },
    ReplyEphemeral {
        content: String,
    },
    SendWelcomeDm {
        content: String,
    },
}

impl AutomationAction {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::AssignRole { .. } => "assign_role",
            Self::RemoveRole { .. } => "remove_role",
            Self::SendMessage { .. } => "send_message",
            Self::SendEmbed { .. } => "send_embed",
            Self::ReplyEphemeral { .. } => "reply_ephemeral",
            Self::SendWelcomeDm { .. } => "send_welcome_dm",
        }
    }

    pub const fn role_id(&self) -> Option<RoleId> {
        match self {
            Self::AssignRole { role_id } | Self::RemoveRole { role_id } => Some(*role_id),
            _ => None,
        }
    }

    pub const fn target_channel(&self) -> Option<ChannelId> {
        match self {
            Self::SendMessage { channel_id, .. } | Self::SendEmbed { channel_id, .. } => {
                *channel_id
            }
            _ => None,
        }
    }

    pub const fn answers(&self) -> bool {
        matches!(
            self,
            Self::SendMessage { .. } | Self::SendEmbed { .. } | Self::ReplyEphemeral { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Automation {
    pub id: AutomationId,
    pub guild_id: GuildId,
    pub name: String,
    pub enabled: bool,
    pub trigger: AutomationTrigger,
    pub actions: Vec<AutomationAction>,
    pub cooldown_secs: u32,
    #[serde(default)]
    pub created_by: Option<UserId>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredTrigger {
    #[serde(flatten)]
    pub trigger: AutomationTrigger,
    #[serde(default)]
    pub cooldown_secs: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateAutomationRequest {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub trigger: AutomationTrigger,
    pub actions: Vec<AutomationAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown_secs: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAutomationRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<AutomationTrigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<AutomationAction>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown_secs: Option<u32>,
}

impl UpdateAutomationRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.enabled.is_none()
            && self.trigger.is_none()
            && self.actions.is_none()
            && self.cooldown_secs.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationsUpdateEvent {
    pub guild_id: GuildId,
}

fn printable(text: &str) -> bool {
    !text.chars().any(|c| c.is_control() && c != '\n')
}

pub fn automation_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let length = name.chars().count();
    ((1..=AUTOMATION_NAME_MAX_CHARS).contains(&length) && !name.chars().any(char::is_control))
        .then(|| name.to_string())
}

pub fn normalized_trigger(trigger: AutomationTrigger) -> Result<AutomationTrigger, String> {
    match trigger {
        AutomationTrigger::MemberJoin => Ok(AutomationTrigger::MemberJoin),
        AutomationTrigger::SlashCommand { name, description } => {
            if !valid_command_name(&name) {
                return Err(format!(
                    "command name {name:?} must be 1 to 32 lowercase letters, digits, '-' or '_'"
                ));
            }
            if !valid_command_description(&description) {
                return Err("a command needs a description of 1 to 100 characters".into());
            }
            Ok(AutomationTrigger::SlashCommand {
                name,
                description: description.trim().to_string(),
            })
        }
        AutomationTrigger::KeywordMatch {
            channel_id,
            keywords,
        } => {
            let mut kept: Vec<String> = Vec::new();
            for raw in &keywords {
                let keyword = raw.trim().to_lowercase();
                let length = keyword.chars().count();
                if !(1..=AUTOMATION_KEYWORD_MAX_CHARS).contains(&length)
                    || keyword.chars().any(char::is_control)
                    || keyword.trim_matches('*').trim().is_empty()
                {
                    return Err(format!(
                        "keywords hold 1 to {AUTOMATION_KEYWORD_MAX_CHARS} printable characters"
                    ));
                }
                if !kept.contains(&keyword) {
                    kept.push(keyword);
                }
            }
            if kept.is_empty() || kept.len() > AUTOMATION_KEYWORDS_MAX {
                return Err(format!(
                    "a keyword rule watches 1 to {AUTOMATION_KEYWORDS_MAX} keywords"
                ));
            }
            Ok(AutomationTrigger::KeywordMatch {
                channel_id,
                keywords: kept,
            })
        }
        AutomationTrigger::ReactionAdd {
            channel_id,
            message_id,
            emoji,
            remove_on_unreact,
        } => {
            let emoji = emoji.trim().to_string();
            if emoji.is_empty()
                || emoji.len() > AUTOMATION_EMOJI_MAX_BYTES
                || emoji.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                return Err("a reaction rule needs one emoji".into());
            }
            Ok(AutomationTrigger::ReactionAdd {
                channel_id,
                message_id,
                emoji,
                remove_on_unreact,
            })
        }
    }
}

fn text_problem(label: &str, text: &str, max: usize, required: bool) -> Option<String> {
    let trimmed = text.trim();
    let length = trimmed.chars().count();
    if (required && length == 0) || length > max || !printable(trimmed) {
        let minimum = usize::from(required);
        return Some(format!(
            "{label} holds {minimum} to {max} printable characters"
        ));
    }
    None
}

pub fn actions_problem(kind: TriggerKind, actions: &[AutomationAction]) -> Option<String> {
    if actions.is_empty() || actions.len() > AUTOMATION_ACTIONS_MAX {
        return Some(format!(
            "an automation runs 1 to {AUTOMATION_ACTIONS_MAX} actions"
        ));
    }
    let mut replies = 0;
    let mut letters = 0;
    for action in actions {
        let problem = match action {
            AutomationAction::AssignRole { .. } | AutomationAction::RemoveRole { .. } => None,
            AutomationAction::SendMessage {
                channel_id,
                content,
            } => {
                if kind == TriggerKind::MemberJoin && channel_id.is_none() {
                    Some("a welcome message needs a channel".to_string())
                } else {
                    text_problem("content", content, AUTOMATION_TEXT_MAX_CHARS, true)
                }
            }
            AutomationAction::SendEmbed {
                channel_id,
                title,
                description,
                color,
            } => {
                if kind == TriggerKind::MemberJoin && channel_id.is_none() {
                    Some("a welcome embed needs a channel".to_string())
                } else if color.is_some_and(|color| color > AUTOMATION_COLOR_MAX) {
                    Some("color must be an RGB value up to 16777215".to_string())
                } else {
                    text_problem("title", title, AUTOMATION_TITLE_MAX_CHARS, true).or_else(|| {
                        text_problem("description", description, AUTOMATION_TEXT_MAX_CHARS, false)
                    })
                }
            }
            AutomationAction::ReplyEphemeral { content } => {
                replies += 1;
                if kind == TriggerKind::SlashCommand {
                    text_problem("content", content, AUTOMATION_TEXT_MAX_CHARS, true)
                } else {
                    Some("reply_ephemeral answers a slash command only".to_string())
                }
            }
            AutomationAction::SendWelcomeDm { content } => {
                letters += 1;
                if kind == TriggerKind::MemberJoin {
                    text_problem("content", content, AUTOMATION_TEXT_MAX_CHARS, true)
                } else {
                    Some("send_welcome_dm runs on member_join only".to_string())
                }
            }
        };
        if problem.is_some() {
            return problem;
        }
    }
    if replies > 1 || letters > 1 {
        return Some("an automation sends at most one ephemeral reply and one welcome DM".into());
    }
    if kind == TriggerKind::SlashCommand && !actions.iter().any(AutomationAction::answers) {
        return Some(
            "a slash command automation needs reply_ephemeral, send_message or send_embed".into(),
        );
    }
    let mut roles: Vec<RoleId> = Vec::new();
    for role_id in actions.iter().filter_map(AutomationAction::role_id) {
        if roles.contains(&role_id) {
            return Some("each role appears in one action at most".into());
        }
        roles.push(role_id);
    }
    None
}

pub fn cooldown_for(kind: TriggerKind, requested: Option<u32>) -> Result<u32, String> {
    let cooldown = requested.unwrap_or_else(|| kind.default_cooldown_secs());
    let minimum = kind.minimum_cooldown_secs();
    if (minimum..=AUTOMATION_COOLDOWN_MAX_SECS).contains(&cooldown) {
        Ok(cooldown)
    } else {
        Err(format!(
            "cooldown_secs must be between {minimum} and {AUTOMATION_COOLDOWN_MAX_SECS} for {}",
            kind.as_str()
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variables {
    pub user_id: UserId,
    pub username: String,
    pub server: String,
    pub member_count: usize,
}

fn inert(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(c, '@' | '<' | '>' | '`' | '\\') && !c.is_control())
        .collect()
}

impl Variables {
    fn value(&self, name: &str) -> Option<String> {
        match name {
            "user" => Some(format!("<@{}>", self.user_id)),
            "username" => Some(inert(&self.username)),
            "server" => Some(inert(&self.server)),
            "member_count" => Some(self.member_count.to_string()),
            _ => None,
        }
    }
}

pub fn render(template: &str, variables: &Variables, max_chars: usize) -> String {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        output.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let replaced = after.find('}').and_then(|close| {
            variables
                .value(&after[..close])
                .map(|value| (value, close + 1))
        });
        match replaced {
            Some((value, consumed)) => {
                output.push_str(&value);
                rest = &after[consumed..];
            }
            None => {
                output.push('{');
                rest = after;
            }
        }
    }
    output.push_str(rest);
    let trimmed = output.trim();
    if trimmed.chars().count() > max_chars {
        trimmed.chars().take(max_chars).collect()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn variables() -> Variables {
        Variables {
            user_id: UserId::from_u64(42),
            username: "Bob @everyone <@7>".into(),
            server: "Atelier".into(),
            member_count: 12,
        }
    }

    #[test]
    fn templates_substitute_safe_variables_in_a_single_pass() {
        let shown = render(
            "Bienvenue {user} ({username}) sur {server}, membre n°{member_count} {inconnu} {{server}",
            &variables(),
            AUTOMATION_OUTPUT_MAX_CHARS,
        );
        assert_eq!(
            shown,
            "Bienvenue <@42> (Bob everyone 7) sur Atelier, membre n°12 {inconnu} {Atelier"
        );
        let tricky = Variables {
            username: "{server}".into(),
            ..variables()
        };
        assert_eq!(render("{username}", &tricky, 100), "{server}");
        let slashed = Variables {
            username: "Zoé\\\\\\".into(),
            server: "Atelier\\".into(),
            ..variables()
        };
        assert_eq!(
            render(
                "{username}\\@everyone {server}<@7> {username}\\<@7>",
                &slashed,
                100
            ),
            "Zoé\\@everyone Atelier<@7> Zoé\\<@7>"
        );
        assert_eq!(render("{user", &variables(), 100), "{user");
        let flooded = render(&"{server}".repeat(500), &variables(), 4_000);
        assert_eq!(flooded.chars().count(), 3_500);
        assert_eq!(
            render(&"{server}".repeat(600), &variables(), 4_000)
                .chars()
                .count(),
            4_000
        );
    }

    #[test]
    fn triggers_round_trip_with_their_cooldown_and_are_normalized() {
        let stored = StoredTrigger {
            trigger: AutomationTrigger::ReactionAdd {
                channel_id: ChannelId::from_u64(5),
                message_id: MessageId::from_u64(6),
                emoji: "✅".into(),
                remove_on_unreact: true,
            },
            cooldown_secs: 0,
        };
        let wire = serde_json::to_value(&stored).expect("json");
        assert_eq!(
            wire,
            json!({ "type": "reaction_add", "channel_id": "5", "message_id": "6", "emoji": "✅", "remove_on_unreact": true, "cooldown_secs": 0 })
        );
        assert_eq!(
            serde_json::from_value::<StoredTrigger>(wire).expect("back"),
            stored
        );
        let joined: StoredTrigger =
            serde_json::from_value(json!({ "type": "member_join" })).expect("member join");
        assert_eq!(joined.trigger, AutomationTrigger::MemberJoin);
        assert_eq!(joined.cooldown_secs, 0);
        assert_eq!(
            serde_json::to_value(&joined).expect("json"),
            json!({ "type": "member_join", "cooldown_secs": 0 })
        );
        let keywords = normalized_trigger(AutomationTrigger::KeywordMatch {
            channel_id: None,
            keywords: vec!["  Aide ".into(), "aide".into(), "mot de passe".into()],
        })
        .expect("keywords");
        assert_eq!(
            keywords,
            AutomationTrigger::KeywordMatch {
                channel_id: None,
                keywords: vec!["aide".into(), "mot de passe".into()]
            }
        );
        assert!(normalized_trigger(AutomationTrigger::KeywordMatch {
            channel_id: None,
            keywords: vec!["**".into()],
        })
        .is_err());
        assert!(normalized_trigger(AutomationTrigger::SlashCommand {
            name: "Règles".into(),
            description: "Les règles".into(),
        })
        .is_err());
        assert!(normalized_trigger(AutomationTrigger::ReactionAdd {
            channel_id: ChannelId::from_u64(1),
            message_id: MessageId::from_u64(2),
            emoji: " ".into(),
            remove_on_unreact: false,
        })
        .is_err());
        assert_eq!(
            TriggerKind::parse("keyword_match"),
            Some(TriggerKind::KeywordMatch)
        );
        assert_eq!(TriggerKind::parse("other"), None);
    }

    #[test]
    fn actions_fit_their_trigger() {
        let message = |channel: Option<u64>| AutomationAction::SendMessage {
            channel_id: channel.map(ChannelId::from_u64),
            content: "Bienvenue {user}".into(),
        };
        let role = |id: u64| AutomationAction::AssignRole {
            role_id: RoleId::from_u64(id),
        };
        let reply = AutomationAction::ReplyEphemeral {
            content: "Les règles".into(),
        };
        let letter = AutomationAction::SendWelcomeDm {
            content: "Salut".into(),
        };
        assert_eq!(
            actions_problem(
                TriggerKind::MemberJoin,
                &[message(Some(1)), role(2), letter.clone()]
            ),
            None
        );
        assert!(actions_problem(TriggerKind::MemberJoin, &[message(None)]).is_some());
        assert!(actions_problem(TriggerKind::MemberJoin, &[]).is_some());
        assert!(actions_problem(TriggerKind::KeywordMatch, std::slice::from_ref(&reply)).is_some());
        assert!(
            actions_problem(TriggerKind::KeywordMatch, std::slice::from_ref(&letter)).is_some()
        );
        assert_eq!(
            actions_problem(TriggerKind::SlashCommand, std::slice::from_ref(&reply)),
            None
        );
        assert!(actions_problem(TriggerKind::SlashCommand, &[role(3)]).is_some());
        assert!(
            actions_problem(TriggerKind::SlashCommand, &[reply.clone(), reply.clone()]).is_some()
        );
        assert!(actions_problem(TriggerKind::ReactionAdd, &[role(4), role(4)]).is_some());
        assert!(actions_problem(TriggerKind::ReactionAdd, &vec![message(None); 6]).is_some());
        assert!(actions_problem(
            TriggerKind::KeywordMatch,
            &[AutomationAction::SendEmbed {
                channel_id: None,
                title: "Titre".into(),
                description: String::new(),
                color: Some(0x0100_0000),
            }]
        )
        .is_some());
        let parsed: AutomationAction =
            serde_json::from_value(json!({ "type": "send_embed", "title": "Règles" }))
                .expect("embed");
        assert_eq!(parsed.kind(), "send_embed");
        assert!(parsed.answers());
    }

    #[test]
    fn cooldowns_have_a_floor_for_keywords_and_a_ceiling_for_all() {
        assert_eq!(cooldown_for(TriggerKind::KeywordMatch, None), Ok(30));
        assert!(cooldown_for(TriggerKind::KeywordMatch, Some(4)).is_err());
        assert_eq!(cooldown_for(TriggerKind::KeywordMatch, Some(5)), Ok(5));
        assert_eq!(cooldown_for(TriggerKind::MemberJoin, None), Ok(0));
        assert_eq!(cooldown_for(TriggerKind::SlashCommand, None), Ok(3));
        assert!(cooldown_for(TriggerKind::ReactionAdd, Some(86_401)).is_err());
        assert!(TriggerKind::ReactionAdd.cools_per_member());
        assert!(!TriggerKind::KeywordMatch.cools_per_member());
        assert_eq!(
            automation_name("  Bienvenue  ").as_deref(),
            Some("Bienvenue")
        );
        assert_eq!(automation_name("   "), None);
        assert_eq!(automation_name(&"a".repeat(101)), None);
    }
}
