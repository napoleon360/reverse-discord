use crate::ids::{ChannelId, GuildId, RoleId};
use crate::Permissions;
use serde::{Deserialize, Serialize};

pub const ONBOARDING_PROMPTS_MAX: usize = 5;
pub const ONBOARDING_OPTIONS_MAX: usize = 12;
pub const ONBOARDING_OPTION_ROLES_MAX: usize = 5;
pub const ONBOARDING_OPTION_CHANNELS_MAX: usize = 5;
pub const ONBOARDING_DEFAULT_CHANNELS_MAX: usize = 10;
pub const ONBOARDING_TITLE_MAX_CHARS: usize = 100;
pub const ONBOARDING_LABEL_MAX_CHARS: usize = 50;
pub const ONBOARDING_DESCRIPTION_MAX_CHARS: usize = 120;
pub const ONBOARDING_ID_MAX_CHARS: usize = 16;
pub const ONBOARDING_ROLE_REFUSED_CODE: i32 = 40103;
pub const ONBOARDING_ROLE_REFUSED: &str =
    "an onboarding role can only open channels: it carries no moderation or administration permission";
pub const ONBOARDING_DISABLED: &str = "onboarding is not enabled on this server";
pub const GUILD_ONBOARDING_UPDATE: &str = "GUILD_ONBOARDING_UPDATE";

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub role_ids: Vec<RoleId>,
    #[serde(default)]
    pub channel_ids: Vec<ChannelId>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hidden_channels: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingPrompt {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub single_select: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
    #[serde(default)]
    pub options: Vec<OnboardingOption>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildOnboarding {
    pub guild_id: GuildId,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub prompts: Vec<OnboardingPrompt>,
    #[serde(default)]
    pub default_channel_ids: Vec<ChannelId>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hidden_default_channels: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateOnboardingRequest {
    pub enabled: bool,
    #[serde(default)]
    pub prompts: Vec<OnboardingPrompt>,
    #[serde(default)]
    pub default_channel_ids: Vec<ChannelId>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hidden_default_channels: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingAnswersRequest {
    #[serde(default)]
    pub option_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberOnboarding {
    pub guild_id: GuildId,
    pub onboarding: GuildOnboarding,
    #[serde(default)]
    pub option_ids: Vec<String>,
    #[serde(default)]
    pub granted_role_ids: Vec<RoleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<i64>,
    #[serde(default)]
    pub pending: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildOnboardingEvent {
    pub guild_id: GuildId,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

pub fn self_assignable() -> Permissions {
    Permissions::VIEW_CHANNEL
        | Permissions::SEND_MESSAGES
        | Permissions::CONNECT
        | Permissions::SPEAK
        | Permissions::ATTACH_FILES
        | Permissions::ADD_REACTIONS
        | Permissions::STREAM
}

pub fn grants_only_access(permissions: Permissions) -> bool {
    self_assignable().contains(permissions)
}

fn printable(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

fn bounded_text(raw: &str, name: &str, min: usize, max: usize) -> Result<String, String> {
    let text = raw.trim();
    let count = text.chars().count();
    if !(min..=max).contains(&count) || !printable(text) {
        return Err(format!(
            "{name} holds between {min} and {max} printable characters"
        ));
    }
    Ok(text.to_string())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= ONBOARDING_ID_MAX_CHARS
        && id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}

fn distinct<T: PartialEq + Copy>(items: &[T], max: usize, name: &str) -> Result<Vec<T>, String> {
    let mut kept: Vec<T> = Vec::with_capacity(items.len());
    for item in items {
        if !kept.contains(item) {
            kept.push(*item);
        }
    }
    if kept.len() > max {
        return Err(format!("{name} holds at most {max} entries"));
    }
    Ok(kept)
}

pub fn validated_onboarding(
    request: &UpdateOnboardingRequest,
) -> Result<(Vec<OnboardingPrompt>, Vec<ChannelId>), String> {
    if request.prompts.len() > ONBOARDING_PROMPTS_MAX {
        return Err(format!(
            "onboarding holds at most {ONBOARDING_PROMPTS_MAX} questions"
        ));
    }
    let mut seen: Vec<String> = Vec::new();
    let mut prompts = Vec::with_capacity(request.prompts.len());
    for prompt in &request.prompts {
        if !valid_id(&prompt.id) || seen.contains(&prompt.id) {
            return Err("each question and answer has a distinct id of 1 to 16 characters among a-z, 0-9, - and _".into());
        }
        seen.push(prompt.id.clone());
        let title = bounded_text(&prompt.title, "a question", 1, ONBOARDING_TITLE_MAX_CHARS)?;
        if prompt.options.is_empty() || prompt.options.len() > ONBOARDING_OPTIONS_MAX {
            return Err(format!(
                "a question offers between 1 and {ONBOARDING_OPTIONS_MAX} answers"
            ));
        }
        let mut options = Vec::with_capacity(prompt.options.len());
        for option in &prompt.options {
            if !valid_id(&option.id) || seen.contains(&option.id) {
                return Err("each question and answer has a distinct id of 1 to 16 characters among a-z, 0-9, - and _".into());
            }
            seen.push(option.id.clone());
            let label = bounded_text(&option.label, "an answer", 1, ONBOARDING_LABEL_MAX_CHARS)?;
            let description = bounded_text(
                &option.description,
                "an answer description",
                0,
                ONBOARDING_DESCRIPTION_MAX_CHARS,
            )?;
            let role_ids = distinct(
                &option.role_ids,
                ONBOARDING_OPTION_ROLES_MAX,
                "an answer's roles",
            )?;
            let channel_ids = distinct(
                &option.channel_ids,
                ONBOARDING_OPTION_CHANNELS_MAX,
                "an answer's channels",
            )?;
            if role_ids.is_empty() && channel_ids.is_empty() {
                return Err("each answer gives at least one role or one channel".into());
            }
            options.push(OnboardingOption {
                id: option.id.clone(),
                label,
                description,
                role_ids,
                channel_ids,
                hidden_channels: 0,
            });
        }
        prompts.push(OnboardingPrompt {
            id: prompt.id.clone(),
            title,
            single_select: prompt.single_select,
            required: prompt.required,
            options,
        });
    }
    let defaults = distinct(
        &request.default_channel_ids,
        ONBOARDING_DEFAULT_CHANNELS_MAX,
        "the recommended channels",
    )?;
    if request.enabled && prompts.is_empty() && defaults.is_empty() {
        return Err("an enabled onboarding asks a question or recommends a channel".into());
    }
    Ok((prompts, defaults))
}

pub fn selected_options<'a>(
    prompts: &'a [OnboardingPrompt],
    option_ids: &[String],
) -> Result<Vec<&'a OnboardingOption>, String> {
    let mut chosen: Vec<&OnboardingOption> = Vec::new();
    for id in option_ids {
        let found = prompts
            .iter()
            .flat_map(|prompt| prompt.options.iter())
            .find(|option| &option.id == id)
            .ok_or_else(|| format!("unknown answer {id}"))?;
        if !chosen.iter().any(|known| known.id == found.id) {
            chosen.push(found);
        }
    }
    for prompt in prompts {
        let picked = prompt
            .options
            .iter()
            .filter(|option| chosen.iter().any(|known| known.id == option.id))
            .count();
        if prompt.single_select && picked > 1 {
            return Err(format!("the question {} takes a single answer", prompt.id));
        }
        if prompt.required && picked == 0 {
            return Err(format!("the question {} needs an answer", prompt.id));
        }
    }
    Ok(chosen)
}

pub fn roles_of(options: &[&OnboardingOption]) -> Vec<RoleId> {
    let mut roles: Vec<RoleId> = Vec::new();
    for option in options {
        for role in &option.role_ids {
            if !roles.contains(role) {
                roles.push(*role);
            }
        }
    }
    roles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::Snowflake;
    use serde_json::json;

    fn option(id: &str, roles: &[u64], channels: &[u64]) -> OnboardingOption {
        OnboardingOption {
            id: id.into(),
            label: format!("  {id}  "),
            description: String::new(),
            role_ids: roles.iter().copied().map(Snowflake::from_u64).collect(),
            channel_ids: channels.iter().copied().map(Snowflake::from_u64).collect(),
            hidden_channels: 0,
        }
    }

    fn request(prompts: Vec<OnboardingPrompt>) -> UpdateOnboardingRequest {
        UpdateOnboardingRequest {
            enabled: true,
            prompts,
            default_channel_ids: vec![Snowflake::from_u64(70)],
            ..UpdateOnboardingRequest::default()
        }
    }

    #[test]
    fn onboarding_is_trimmed_bounded_and_distinct() {
        let prompt = OnboardingPrompt {
            id: "jeux".into(),
            title: " Quels jeux ? ".into(),
            single_select: false,
            required: true,
            options: vec![option("fps", &[1, 1, 2], &[]), option("mmo", &[], &[9])],
        };
        let (prompts, defaults) =
            validated_onboarding(&request(vec![prompt.clone()])).expect("valid");
        assert_eq!(prompts[0].title, "Quels jeux ?");
        assert_eq!(prompts[0].options[0].label, "fps");
        assert_eq!(prompts[0].options[0].role_ids.len(), 2);
        assert_eq!(defaults, vec![Snowflake::from_u64(70)]);
        let mut clash = prompt.clone();
        clash.options[1].id = "jeux".into();
        assert!(validated_onboarding(&request(vec![clash])).is_err());
        let mut empty = prompt.clone();
        empty.options.push(option("vide", &[], &[]));
        assert!(validated_onboarding(&request(vec![empty])).is_err());
        let mut shouting = prompt.clone();
        shouting.id = "JEUX".into();
        assert!(validated_onboarding(&request(vec![shouting])).is_err());
        let many: Vec<OnboardingPrompt> = (0..6)
            .map(|index| OnboardingPrompt {
                id: format!("q{index}"),
                options: vec![option(&format!("o{index}"), &[1], &[])],
                title: "Question".into(),
                ..OnboardingPrompt::default()
            })
            .collect();
        assert!(validated_onboarding(&request(many)).is_err());
        assert!(validated_onboarding(&UpdateOnboardingRequest {
            enabled: true,
            ..UpdateOnboardingRequest::default()
        })
        .is_err());
        assert!(validated_onboarding(&UpdateOnboardingRequest::default()).is_ok());
    }

    #[test]
    fn answers_respect_single_choice_and_required_questions() {
        let prompts = vec![
            OnboardingPrompt {
                id: "langue".into(),
                title: "Langue".into(),
                single_select: true,
                required: true,
                options: vec![option("fr", &[1], &[]), option("en", &[2], &[])],
            },
            OnboardingPrompt {
                id: "jeux".into(),
                title: "Jeux".into(),
                options: vec![option("fps", &[3, 1], &[]), option("mmo", &[], &[9])],
                ..OnboardingPrompt::default()
            },
        ];
        let ids = |list: &[&str]| list.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let chosen = selected_options(&prompts, &ids(&["fr", "fps", "fps"])).expect("answers");
        assert_eq!(chosen.len(), 2);
        assert_eq!(
            roles_of(&chosen),
            vec![Snowflake::from_u64(1), Snowflake::from_u64(3)]
        );
        assert!(selected_options(&prompts, &ids(&["fr", "en"])).is_err());
        assert!(selected_options(&prompts, &ids(&["fps"])).is_err());
        assert!(selected_options(&prompts, &ids(&["fr", "inconnu"])).is_err());
    }

    #[test]
    fn only_access_permissions_are_self_assignable() {
        assert!(grants_only_access(
            Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES
        ));
        assert!(grants_only_access(Permissions::empty()));
        assert!(!grants_only_access(Permissions::MANAGE_MESSAGES));
        assert!(!grants_only_access(Permissions::ADMINISTRATOR));
        assert!(!grants_only_access(Permissions::MENTION_EVERYONE));
        assert!(!grants_only_access(
            Permissions::VIEW_CHANNEL | Permissions::KICK_MEMBERS
        ));
        let event = GuildOnboardingEvent {
            guild_id: Snowflake::from_u64(4),
            enabled: true,
            updated_at: Some(10),
        };
        assert_eq!(
            serde_json::to_value(event).expect("event"),
            json!({ "guild_id": "4", "enabled": true, "updated_at": 10 })
        );
    }
}
