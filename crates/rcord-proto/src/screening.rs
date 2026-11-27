use crate::ids::{GuildId, UserId};
use serde::{Deserialize, Serialize};

pub const SCREENING_RULES_MAX: usize = 16;
pub const SCREENING_RULE_MAX_CHARS: usize = 300;
pub const SCREENING_DESCRIPTION_MAX_CHARS: usize = 300;
pub const SCREENING_REQUIRED_CODE: i32 = 40079;
pub const SCREENING_REQUIRED: &str = "accept the server rules before taking part";
pub const GUILD_SCREENING_UPDATE: &str = "GUILD_SCREENING_UPDATE";
pub const MEMBER_SCREENING_UPDATE: &str = "MEMBER_SCREENING_UPDATE";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screening {
    pub guild_id: GuildId,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub rules: Vec<String>,
    #[serde(default)]
    pub pending: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateScreeningRequest {
    pub enabled: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub rules: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildScreeningEvent {
    pub guild_id: GuildId,
    pub enabled: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub rules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

impl From<&Screening> for GuildScreeningEvent {
    fn from(screening: &Screening) -> Self {
        Self {
            guild_id: screening.guild_id,
            enabled: screening.enabled,
            description: screening.description.clone(),
            rules: screening.rules.clone(),
            updated_at: screening.updated_at,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberScreeningEvent {
    pub guild_id: GuildId,
    pub user_id: UserId,
    pub pending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreeningIssue {
    TooManyRules,
    RuleTooLong,
    DescriptionTooLong,
    NoRules,
}

impl ScreeningIssue {
    pub fn reason(self) -> String {
        match self {
            Self::TooManyRules => format!("rules holds at most {SCREENING_RULES_MAX} entries"),
            Self::RuleTooLong => {
                format!("each rule holds at most {SCREENING_RULE_MAX_CHARS} characters")
            }
            Self::DescriptionTooLong => {
                format!("description holds at most {SCREENING_DESCRIPTION_MAX_CHARS} characters")
            }
            Self::NoRules => "an enabled screening needs at least one rule".to_string(),
        }
    }
}

pub fn validated_screening(
    request: &UpdateScreeningRequest,
) -> Result<UpdateScreeningRequest, ScreeningIssue> {
    let rules: Vec<String> = request
        .rules
        .iter()
        .map(|rule| rule.trim().to_string())
        .filter(|rule| !rule.is_empty())
        .collect();
    if rules.len() > SCREENING_RULES_MAX {
        return Err(ScreeningIssue::TooManyRules);
    }
    if rules
        .iter()
        .any(|rule| rule.chars().count() > SCREENING_RULE_MAX_CHARS)
    {
        return Err(ScreeningIssue::RuleTooLong);
    }
    let description = request.description.trim().to_string();
    if description.chars().count() > SCREENING_DESCRIPTION_MAX_CHARS {
        return Err(ScreeningIssue::DescriptionTooLong);
    }
    if request.enabled && rules.is_empty() {
        return Err(ScreeningIssue::NoRules);
    }
    Ok(UpdateScreeningRequest {
        enabled: request.enabled,
        description,
        rules,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(enabled: bool, rules: &[&str]) -> UpdateScreeningRequest {
        UpdateScreeningRequest {
            enabled,
            description: "  Bienvenue  ".into(),
            rules: rules.iter().map(|rule| rule.to_string()).collect(),
        }
    }

    #[test]
    fn rules_are_trimmed_blank_ones_dropped_and_bounds_enforced() {
        let cleaned =
            validated_screening(&request(true, &["  Soyez courtois ", "", "  "])).expect("valid");
        assert_eq!(cleaned.rules, vec!["Soyez courtois".to_string()]);
        assert_eq!(cleaned.description, "Bienvenue");
        assert_eq!(
            validated_screening(&request(true, &["", " "])),
            Err(ScreeningIssue::NoRules)
        );
        assert!(validated_screening(&request(false, &[])).is_ok());
        let many: Vec<String> = (0..=SCREENING_RULES_MAX).map(|i| format!("r{i}")).collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        assert_eq!(
            validated_screening(&request(true, &refs)),
            Err(ScreeningIssue::TooManyRules)
        );
        let long = "a".repeat(SCREENING_RULE_MAX_CHARS + 1);
        assert_eq!(
            validated_screening(&request(true, &[long.as_str()])),
            Err(ScreeningIssue::RuleTooLong)
        );
        let wordy = UpdateScreeningRequest {
            description: "d".repeat(SCREENING_DESCRIPTION_MAX_CHARS + 1),
            ..request(false, &[])
        };
        assert_eq!(
            validated_screening(&wordy),
            Err(ScreeningIssue::DescriptionTooLong)
        );
        assert!(ScreeningIssue::NoRules.reason().contains("rule"));
        let shown = Screening {
            enabled: true,
            rules: vec!["Soyez courtois".into()],
            pending: true,
            ..Screening::default()
        };
        let event = serde_json::to_value(GuildScreeningEvent::from(&shown)).expect("json");
        assert!(event.get("pending").is_none(), "{event}");
        assert_eq!(event["rules"][0], "Soyez courtois");
    }
}
