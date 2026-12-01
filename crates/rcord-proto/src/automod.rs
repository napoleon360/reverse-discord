use crate::ids::{ChannelId, GuildId, RoleId, Snowflake, UserId};
use serde::{Deserialize, Serialize};

pub type AutomodRuleId = Snowflake;

pub const AUTOMOD_RULES_MAX: i64 = 25;
pub const AUTOMOD_RULE_NAME_MAX_CHARS: usize = 100;
pub const AUTOMOD_KEYWORDS_MAX: usize = 100;
pub const AUTOMOD_KEYWORD_MAX_CHARS: usize = 60;
pub const AUTOMOD_ALLOW_LIST_MAX: usize = 50;
pub const AUTOMOD_EXEMPT_MAX: usize = 50;
pub const AUTOMOD_ACTIONS_MAX: usize = 3;
pub const AUTOMOD_MENTION_LIMIT_MIN: u32 = 1;
pub const AUTOMOD_MENTION_LIMIT_MAX: u32 = 50;
pub const AUTOMOD_DEFAULT_MENTION_LIMIT: u32 = 5;
pub const AUTOMOD_BLOCKED_CODE: i32 = 40034;
pub const AUTOMOD_ALERT_EXCERPT_CHARS: usize = 1_000;

const URL_SCHEMES: [&str; 2] = ["http://", "https://"];
const INVITE_SCHEME: &str = "rcord://invite/";
const INVITE_PATH: &str = "/invite/";
const INVITE_CODE_MAX: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutomodTrigger {
    Keyword,
    Link,
    Invite,
    MentionSpam,
}

impl AutomodTrigger {
    pub const ALL: [Self; 4] = [Self::Keyword, Self::Link, Self::Invite, Self::MentionSpam];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Keyword => "keyword",
            Self::Link => "link",
            Self::Invite => "invite",
            Self::MentionSpam => "mention_spam",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomodTriggerMetadata {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_list: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention_limit: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AutomodAction {
    BlockMessage,
    SendAlert { channel_id: ChannelId },
    Timeout { duration_secs: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomodRule {
    pub id: AutomodRuleId,
    pub guild_id: GuildId,
    pub name: String,
    pub enabled: bool,
    pub trigger_type: AutomodTrigger,
    #[serde(default)]
    pub trigger_metadata: AutomodTriggerMetadata,
    pub actions: Vec<AutomodAction>,
    #[serde(default)]
    pub exempt_role_ids: Vec<RoleId>,
    #[serde(default)]
    pub exempt_channel_ids: Vec<ChannelId>,
    #[serde(default)]
    pub creator_id: Option<UserId>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl AutomodRule {
    pub fn blocks(&self) -> bool {
        self.actions
            .iter()
            .any(|action| matches!(action, AutomodAction::BlockMessage))
    }

    pub fn alert_channel(&self) -> Option<ChannelId> {
        self.actions.iter().find_map(|action| match action {
            AutomodAction::SendAlert { channel_id } => Some(*channel_id),
            _ => None,
        })
    }

    pub fn timeout_secs(&self) -> Option<u32> {
        self.actions.iter().find_map(|action| match action {
            AutomodAction::Timeout { duration_secs } => Some(*duration_secs),
            _ => None,
        })
    }

    pub fn exempts(&self, channel_id: ChannelId, parent_id: Option<ChannelId>) -> bool {
        self.exempt_channel_ids
            .iter()
            .any(|exempt| *exempt == channel_id || Some(*exempt) == parent_id)
    }

    pub fn exempts_roles(&self, roles: &[RoleId]) -> bool {
        roles.iter().any(|role| self.exempt_role_ids.contains(role))
    }
}

fn enabled_by_default() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateAutomodRuleRequest {
    pub name: String,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    pub trigger_type: AutomodTrigger,
    #[serde(default)]
    pub trigger_metadata: AutomodTriggerMetadata,
    pub actions: Vec<AutomodAction>,
    #[serde(default)]
    pub exempt_role_ids: Vec<RoleId>,
    #[serde(default)]
    pub exempt_channel_ids: Vec<ChannelId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAutomodRuleRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_metadata: Option<AutomodTriggerMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actions: Option<Vec<AutomodAction>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exempt_role_ids: Option<Vec<RoleId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exempt_channel_ids: Option<Vec<ChannelId>>,
}

impl UpdateAutomodRuleRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.enabled.is_none()
            && self.trigger_metadata.is_none()
            && self.actions.is_none()
            && self.exempt_role_ids.is_none()
            && self.exempt_channel_ids.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomodAlert {
    pub rule_id: AutomodRuleId,
    pub rule_name: String,
    pub trigger_type: AutomodTrigger,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched: Option<String>,
    pub blocked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u32>,
}

pub fn blocked_message(rule_name: &str, matched: Option<&str>) -> String {
    match matched {
        Some(matched) => {
            format!("message blocked by the AutoMod rule \"{rule_name}\" ({matched})")
        }
        None => format!("message blocked by the AutoMod rule \"{rule_name}\""),
    }
}

pub fn rule_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let count = name.chars().count();
    ((1..=AUTOMOD_RULE_NAME_MAX_CHARS).contains(&count) && name.chars().all(|c| !c.is_control()))
        .then(|| name.to_string())
}

pub fn validated_metadata(
    trigger: AutomodTrigger,
    raw: &AutomodTriggerMetadata,
) -> Result<AutomodTriggerMetadata, String> {
    let mut keywords: Vec<String> = Vec::new();
    for keyword in &raw.keywords {
        let cleaned = keyword.trim().to_lowercase();
        let inner = cleaned.trim_matches('*');
        if inner.is_empty()
            || cleaned.chars().count() > AUTOMOD_KEYWORD_MAX_CHARS
            || cleaned.chars().any(char::is_control)
        {
            return Err(format!(
                "every keyword holds between 1 and {AUTOMOD_KEYWORD_MAX_CHARS} printable characters"
            ));
        }
        if !keywords.contains(&cleaned) {
            keywords.push(cleaned);
        }
    }
    if keywords.len() > AUTOMOD_KEYWORDS_MAX {
        return Err(format!(
            "a rule holds at most {AUTOMOD_KEYWORDS_MAX} keywords"
        ));
    }
    let mut allow_list: Vec<String> = Vec::new();
    for host in &raw.allow_list {
        let cleaned = host.trim().trim_start_matches("*.").to_lowercase();
        let valid = !cleaned.is_empty()
            && cleaned.len() <= 253
            && cleaned
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if !valid {
            return Err("the allow list holds domain names such as example.org".into());
        }
        if !allow_list.contains(&cleaned) {
            allow_list.push(cleaned);
        }
    }
    if allow_list.len() > AUTOMOD_ALLOW_LIST_MAX {
        return Err(format!(
            "the allow list holds at most {AUTOMOD_ALLOW_LIST_MAX} domains"
        ));
    }
    let metadata = match trigger {
        AutomodTrigger::Keyword => {
            if keywords.is_empty() {
                return Err("a keyword rule needs at least one keyword".into());
            }
            AutomodTriggerMetadata {
                keywords,
                ..AutomodTriggerMetadata::default()
            }
        }
        AutomodTrigger::Link => AutomodTriggerMetadata {
            allow_list,
            ..AutomodTriggerMetadata::default()
        },
        AutomodTrigger::Invite => AutomodTriggerMetadata::default(),
        AutomodTrigger::MentionSpam => {
            let limit = raw.mention_limit.unwrap_or(AUTOMOD_DEFAULT_MENTION_LIMIT);
            if !(AUTOMOD_MENTION_LIMIT_MIN..=AUTOMOD_MENTION_LIMIT_MAX).contains(&limit) {
                return Err(format!(
                    "mention_limit must be between {AUTOMOD_MENTION_LIMIT_MIN} and {AUTOMOD_MENTION_LIMIT_MAX}"
                ));
            }
            AutomodTriggerMetadata {
                mention_limit: Some(limit),
                ..AutomodTriggerMetadata::default()
            }
        }
    };
    Ok(metadata)
}

pub fn validated_actions(
    actions: &[AutomodAction],
    timeout_choices: &[u32],
) -> Result<Vec<AutomodAction>, String> {
    if actions.is_empty() || actions.len() > AUTOMOD_ACTIONS_MAX {
        return Err(format!(
            "a rule takes between 1 and {AUTOMOD_ACTIONS_MAX} actions"
        ));
    }
    let mut kept: Vec<AutomodAction> = Vec::with_capacity(actions.len());
    for action in actions {
        if kept
            .iter()
            .any(|other| std::mem::discriminant(other) == std::mem::discriminant(action))
        {
            return Err("each action type appears once".into());
        }
        if let AutomodAction::Timeout { duration_secs } = action {
            if !timeout_choices.contains(duration_secs) {
                return Err(format!(
                    "a timeout action lasts one of {timeout_choices:?} seconds"
                ));
            }
        }
        kept.push(action.clone());
    }
    Ok(kept)
}

fn latin_twin(c: char) -> char {
    match c {
        '\u{0430}' | '\u{03B1}' => 'a',
        '\u{0432}' | '\u{03B2}' => 'b',
        '\u{0441}' | '\u{03F2}' => 'c',
        '\u{0501}' => 'd',
        '\u{0435}' | '\u{03B5}' => 'e',
        '\u{04BB}' => 'h',
        '\u{0456}' | '\u{03B9}' | '\u{0131}' => 'i',
        '\u{0458}' => 'j',
        '\u{043A}' | '\u{03BA}' => 'k',
        '\u{04CF}' => 'l',
        '\u{043C}' => 'm',
        '\u{043F}' | '\u{03B7}' => 'n',
        '\u{043E}' | '\u{03BF}' => 'o',
        '\u{0440}' | '\u{03C1}' => 'p',
        '\u{0455}' => 's',
        '\u{0442}' | '\u{03C4}' => 't',
        '\u{03C5}' => 'u',
        '\u{03BD}' => 'v',
        '\u{0461}' | '\u{03C9}' => 'w',
        '\u{0445}' | '\u{03C7}' => 'x',
        '\u{0443}' | '\u{03B3}' => 'y',
        '\u{0437}' => 'z',
        other => other,
    }
}

pub fn normalized(content: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let folded = crate::canonical::screened_text(content);
    let bare: String = folded
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect();
    bare.nfc().map(latin_twin).collect()
}

fn words(content: &str) -> Vec<String> {
    content
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

pub fn keyword_hit(keywords: &[String], content: &str) -> Option<String> {
    let lowered = normalized(content);
    let tokens = words(&lowered);
    let joined = format!(" {} ", tokens.join(" "));
    keywords.iter().find_map(|keyword| {
        let leading = keyword.starts_with('*');
        let trailing = keyword.ends_with('*') && keyword.len() > 1;
        let normalized_keyword = normalized(keyword.trim_matches('*'));
        let inner = normalized_keyword.as_str();
        let phrase = words(inner).join(" ");
        if inner.is_empty() || phrase.is_empty() {
            return None;
        }
        let hit = match (leading, trailing) {
            (true, true) => lowered.contains(inner),
            (true, false) => tokens.iter().any(|word| word.ends_with(&phrase)),
            (false, true) => tokens.iter().any(|word| word.starts_with(&phrase)),
            (false, false) => joined.contains(&format!(" {phrase} ")),
        };
        hit.then(|| keyword.clone())
    })
}

fn candidates(content: &str) -> impl Iterator<Item = &str> {
    content
        .split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`' | '|'))
        .map(|token| {
            token
                .trim_start_matches(['(', '[', '\''])
                .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '\'', '"'])
        })
        .filter(|token| !token.is_empty())
}

fn host_of(rest: &str) -> Option<String> {
    let authority = rest.split(['/', '?', '#']).next()?;
    let without_user = authority.rsplit('@').next()?;
    let host = if let Some(stripped) = without_user.strip_prefix('[') {
        stripped.split(']').next()?
    } else {
        without_user.split(':').next()?
    };
    let host = host.trim_end_matches('.').to_lowercase();
    (!host.is_empty()).then_some(host)
}

fn after_scheme(token: &str) -> Option<&str> {
    let lowered = token.to_ascii_lowercase();
    URL_SCHEMES
        .iter()
        .find(|scheme| lowered.starts_with(**scheme))
        .map(|scheme| &token[scheme.len()..])
        .or_else(|| lowered.starts_with("www.").then_some(token))
}

pub fn link_hosts(content: &str) -> Vec<String> {
    let mut hosts: Vec<String> = Vec::new();
    for token in candidates(content) {
        if let Some(host) = after_scheme(token).and_then(host_of) {
            if !hosts.contains(&host) {
                hosts.push(host);
            }
        }
    }
    hosts
}

pub fn host_allowed(host: &str, allowed: &[String]) -> bool {
    allowed.iter().any(|entry| {
        let entry = entry.trim_start_matches("*.").to_lowercase();
        host == entry || host.ends_with(&format!(".{entry}"))
    })
}

pub fn link_hit(content: &str, allowed: &[String]) -> Option<String> {
    link_hosts(content)
        .into_iter()
        .find(|host| !host_allowed(host, allowed))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InviteLink {
    pub host: Option<String>,
    pub code: String,
}

fn invite_code(raw: &str) -> Option<String> {
    let code = raw.trim_end_matches('/');
    let valid = !code.is_empty()
        && code.len() <= INVITE_CODE_MAX
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    valid.then(|| code.to_string())
}

pub fn invite_links(content: &str) -> Vec<InviteLink> {
    let mut found: Vec<InviteLink> = Vec::new();
    for token in candidates(content) {
        let lowered = token.to_ascii_lowercase();
        let link = if lowered.starts_with(INVITE_SCHEME) {
            invite_code(&token[INVITE_SCHEME.len()..]).map(|code| InviteLink { host: None, code })
        } else if let Some(rest) = after_scheme(token) {
            let host = host_of(rest);
            let path_start = rest.find('/').unwrap_or(rest.len());
            let path = &rest[path_start..];
            path.strip_prefix(INVITE_PATH)
                .map(|tail| tail.split(['?', '#']).next().unwrap_or_default())
                .and_then(invite_code)
                .map(|code| InviteLink { host, code })
        } else {
            None
        };
        if let Some(link) = link {
            if !found.contains(&link) {
                found.push(link);
            }
        }
    }
    found
}

pub fn mention_spam(limit: Option<u32>, mentions: usize) -> bool {
    let limit = limit.unwrap_or(AUTOMOD_DEFAULT_MENTION_LIMIT) as usize;
    mentions > limit
}

pub fn alert_excerpt(content: &str) -> String {
    content.chars().take(AUTOMOD_ALERT_EXCERPT_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn invisible_wide_accented_and_homoglyph_spellings_still_match() {
        let keywords = vec!["arnaque".to_string(), "défense".to_string()];
        for disguised in [
            "arn\u{200B}aque",
            "\u{0430}rnaque",
            "\u{FF41}\u{FF52}\u{FF4E}\u{FF41}\u{FF51}\u{FF55}\u{FF45}",
            "ARN\u{00C0}QUE",
            "arn\u{00AD}aque",
            "\u{0430}rn\u{0430}qu\u{0435}",
        ] {
            assert_eq!(
                keyword_hit(&keywords, disguised).as_deref(),
                Some("arnaque"),
                "{disguised:?}"
            );
        }
        assert_eq!(
            keyword_hit(&keywords, "defense").as_deref(),
            Some("défense"),
            "accents are folded on both sides"
        );
        assert_eq!(keyword_hit(&keywords, "arnaques"), None);
        assert_eq!(keyword_hit(&keywords, "\u{043A}\u{043E}\u{0442}"), None);
    }

    #[test]
    fn keywords_match_words_phrases_and_wildcards_case_insensitively() {
        let keywords = list(&["arnaque", "carte bleue", "*coin", "spam*", "*xyz*"]);
        assert_eq!(
            keyword_hit(&keywords, "C'est une ARNAQUE !").as_deref(),
            Some("arnaque")
        );
        assert_eq!(keyword_hit(&keywords, "arnaques en série"), None);
        assert_eq!(
            keyword_hit(&keywords, "donne ta carte   bleue").as_deref(),
            Some("carte bleue")
        );
        assert_eq!(
            keyword_hit(&keywords, "achetez du Bitcoin").as_deref(),
            Some("*coin")
        );
        assert_eq!(keyword_hit(&keywords, "SPAMMEUR").as_deref(), Some("spam*"));
        assert_eq!(
            keyword_hit(&keywords, "abcxyzdef").as_deref(),
            Some("*xyz*")
        );
        assert_eq!(keyword_hit(&keywords, "rien à signaler"), None);
    }

    #[test]
    fn links_are_found_with_their_hosts_and_the_allow_list_applies_to_subdomains() {
        let content =
            "voir https://Docs.Example.org/page, (http://user@evil.test:8080/x) et www.autre.fr !";
        assert_eq!(
            link_hosts(content),
            list(&["docs.example.org", "evil.test", "www.autre.fr"])
        );
        let allowed = list(&["example.org", "autre.fr"]);
        assert_eq!(link_hit(content, &allowed).as_deref(), Some("evil.test"));
        assert_eq!(link_hit("https://example.org", &allowed), None);
        assert_eq!(
            link_hit("https://notexample.org", &allowed).as_deref(),
            Some("notexample.org")
        );
        assert_eq!(link_hit("aucun lien ici", &allowed), None);
        assert_eq!(link_hosts("http://[::1]:3000/x"), list(&["::1"]));
    }

    #[test]
    fn invite_links_are_read_from_pages_and_deep_links() {
        let content = "rejoins https://chat.example.org/invite/AbC-12_x ou rcord://invite/zz99 et https://example.org/invites/no";
        assert_eq!(
            invite_links(content),
            vec![
                InviteLink {
                    host: Some("chat.example.org".into()),
                    code: "AbC-12_x".into()
                },
                InviteLink {
                    host: None,
                    code: "zz99".into()
                },
            ]
        );
        assert!(invite_links("https://x.org/invite/").is_empty());
        assert!(invite_links("https://x.org/invite/a%20b").is_empty());
    }

    #[test]
    fn metadata_and_actions_are_normalized_and_bounded() {
        let keywords = validated_metadata(
            AutomodTrigger::Keyword,
            &AutomodTriggerMetadata {
                keywords: list(&["  Arnaque ", "arnaque", "*Coin"]),
                allow_list: list(&["ignored.org"]),
                mention_limit: Some(3),
            },
        )
        .expect("keywords");
        assert_eq!(keywords.keywords, list(&["arnaque", "*coin"]));
        assert!(keywords.allow_list.is_empty() && keywords.mention_limit.is_none());
        assert!(
            validated_metadata(AutomodTrigger::Keyword, &AutomodTriggerMetadata::default())
                .is_err()
        );
        assert!(validated_metadata(
            AutomodTrigger::Keyword,
            &AutomodTriggerMetadata {
                keywords: list(&["**"]),
                ..AutomodTriggerMetadata::default()
            }
        )
        .is_err());
        let links = validated_metadata(
            AutomodTrigger::Link,
            &AutomodTriggerMetadata {
                allow_list: list(&["*.Example.org"]),
                ..AutomodTriggerMetadata::default()
            },
        )
        .expect("links");
        assert_eq!(links.allow_list, list(&["example.org"]));
        assert!(validated_metadata(
            AutomodTrigger::Link,
            &AutomodTriggerMetadata {
                allow_list: list(&["exa mple.org"]),
                ..AutomodTriggerMetadata::default()
            }
        )
        .is_err());
        let spam = validated_metadata(
            AutomodTrigger::MentionSpam,
            &AutomodTriggerMetadata::default(),
        )
        .expect("spam");
        assert_eq!(spam.mention_limit, Some(AUTOMOD_DEFAULT_MENTION_LIMIT));
        assert!(validated_metadata(
            AutomodTrigger::MentionSpam,
            &AutomodTriggerMetadata {
                mention_limit: Some(0),
                ..AutomodTriggerMetadata::default()
            }
        )
        .is_err());
        let timeouts = [60, 600];
        assert!(validated_actions(&[], &timeouts).is_err());
        assert!(validated_actions(
            &[AutomodAction::BlockMessage, AutomodAction::BlockMessage],
            &timeouts
        )
        .is_err());
        assert!(
            validated_actions(&[AutomodAction::Timeout { duration_secs: 5 }], &timeouts).is_err()
        );
        assert_eq!(
            validated_actions(
                &[
                    AutomodAction::BlockMessage,
                    AutomodAction::Timeout { duration_secs: 60 }
                ],
                &timeouts
            )
            .expect("actions")
            .len(),
            2
        );
        assert!(mention_spam(Some(3), 4) && !mention_spam(Some(3), 3));
        assert_eq!(rule_name("  Liens  ").as_deref(), Some("Liens"));
        assert_eq!(rule_name(" "), None);
    }

    #[test]
    fn rules_have_stable_json_shapes_and_answer_their_actions() {
        let rule = AutomodRule {
            id: Snowflake::from_u64(3),
            guild_id: GuildId::from_u64(1),
            name: "Mots".into(),
            enabled: true,
            trigger_type: AutomodTrigger::Keyword,
            trigger_metadata: AutomodTriggerMetadata {
                keywords: list(&["arnaque"]),
                ..AutomodTriggerMetadata::default()
            },
            actions: vec![
                AutomodAction::BlockMessage,
                AutomodAction::SendAlert {
                    channel_id: ChannelId::from_u64(9),
                },
                AutomodAction::Timeout { duration_secs: 60 },
            ],
            exempt_role_ids: vec![RoleId::from_u64(4)],
            exempt_channel_ids: vec![ChannelId::from_u64(8)],
            creator_id: Some(UserId::from_u64(2)),
            created_at: 1,
            updated_at: 2,
        };
        let wire = serde_json::to_value(&rule).expect("rule json");
        assert_eq!(wire["trigger_type"], "keyword");
        assert_eq!(
            wire["actions"],
            json!([
                { "type": "block_message" },
                { "type": "send_alert", "channel_id": "9" },
                { "type": "timeout", "duration_secs": 60 }
            ])
        );
        assert!(rule.blocks());
        assert_eq!(rule.alert_channel(), Some(ChannelId::from_u64(9)));
        assert_eq!(rule.timeout_secs(), Some(60));
        assert!(rule.exempts(ChannelId::from_u64(8), None));
        assert!(rule.exempts(ChannelId::from_u64(5), Some(ChannelId::from_u64(8))));
        assert!(!rule.exempts(ChannelId::from_u64(5), None));
        assert!(rule.exempts_roles(&[RoleId::from_u64(4)]));
        assert!(!rule.exempts_roles(&[RoleId::from_u64(6)]));
        let request: CreateAutomodRuleRequest = serde_json::from_value(json!({
            "name": "Liens",
            "trigger_type": "link",
            "actions": [{ "type": "block_message" }]
        }))
        .expect("create");
        assert!(request.enabled);
        assert!(UpdateAutomodRuleRequest::default().is_empty());
        for kind in AutomodTrigger::ALL {
            assert_eq!(AutomodTrigger::parse(kind.as_str()), Some(kind));
        }
        assert!(blocked_message("Mots", Some("arnaque")).contains("Mots"));
    }
}
