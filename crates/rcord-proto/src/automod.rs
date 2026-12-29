use crate::ids::{ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use crate::instance_ai::{AiPause, AiPlace};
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
pub const AUTOMOD_SPAM_COUNT_MIN: u32 = 2;
pub const AUTOMOD_SPAM_COUNT_MAX: u32 = 20;
pub const AUTOMOD_DEFAULT_SPAM_COUNT: u32 = 4;
pub const AUTOMOD_SPAM_WINDOW_MIN_SECS: u32 = 5;
pub const AUTOMOD_SPAM_WINDOW_MAX_SECS: u32 = 600;
pub const AUTOMOD_DEFAULT_SPAM_WINDOW_SECS: u32 = 30;
pub const AUTOMOD_SIMILARITY_MIN: u32 = 50;
pub const AUTOMOD_SIMILARITY_MAX: u32 = 100;
pub const AUTOMOD_DEFAULT_SIMILARITY: u32 = 85;
pub const AUTOMOD_SPAM_MIN_CHARS: usize = 3;
pub const AUTOMOD_SPAM_COMPARED_CHARS: usize = 256;
pub const AUTOMOD_RAID_JOINS_MIN: u32 = 3;
pub const AUTOMOD_RAID_JOINS_MAX: u32 = 500;
pub const AUTOMOD_DEFAULT_RAID_JOINS: u32 = 10;
pub const AUTOMOD_RAID_WINDOW_MIN_SECS: u32 = 10;
pub const AUTOMOD_RAID_WINDOW_MAX_SECS: u32 = 3_600;
pub const AUTOMOD_DEFAULT_RAID_WINDOW_SECS: u32 = 60;
pub const AUTOMOD_LOCKDOWN_MIN_SECS: u32 = 60;
pub const AUTOMOD_LOCKDOWN_MAX_SECS: u32 = 86_400;
pub const AUTOMOD_DEFAULT_LOCKDOWN_SECS: u32 = 900;
pub const AUTOMOD_POLICY_MAX_CHARS: usize = 400;
pub const AUTOMOD_CONFIDENCE_MIN: u32 = 70;
pub const AUTOMOD_CONFIDENCE_MAX: u32 = 95;
pub const AUTOMOD_DEFAULT_CONFIDENCE: u32 = 85;
pub const AUTOMOD_REASON_MAX_CHARS: usize = 200;
pub const AUTOMOD_AI_RULES_MAX: i64 = 3;
pub const AUTOMOD_AI_OFF_CODE: i32 = 40190;
pub const AUTOMOD_AI_OFF: &str = "AutoMod by AI is not available on this instance";
pub const AUTOMOD_AI_HELD_CODE: i32 = 40191;
pub const AUTOMOD_AI_HELD: &str =
    "this server holds messages back while its AI does not answer: try again in a moment";
pub const GUILD_AUTOMOD_UPDATE: &str = "GUILD_AUTOMOD_UPDATE";
pub const INVITES_PAUSED_CODE: i32 = 40101;
pub const INVITES_PAUSED: &str = "this server paused its invitations after a wave of arrivals";
pub const NEWCOMER_HOLD_CODE: i32 = 40102;
pub const NEWCOMER_HOLD: &str =
    "new members are on hold while this server recovers from a wave of arrivals";
pub const GUILD_RAID_UPDATE: &str = "GUILD_RAID_UPDATE";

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
    Spam,
    Raid,
    AiPolicy,
}

impl AutomodTrigger {
    pub const ALL: [Self; 7] = [
        Self::Keyword,
        Self::Link,
        Self::Invite,
        Self::MentionSpam,
        Self::Spam,
        Self::Raid,
        Self::AiPolicy,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Keyword => "keyword",
            Self::Link => "link",
            Self::Invite => "invite",
            Self::MentionSpam => "mention_spam",
            Self::Spam => "spam",
            Self::Raid => "raid",
            Self::AiPolicy => "ai_policy",
        }
    }

    pub const fn screens_messages(self) -> bool {
        !matches!(self, Self::Raid)
    }

    pub const fn asks_an_ai(self) -> bool {
        matches!(self, Self::AiPolicy)
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiFallback {
    #[default]
    Allow,
    Hold,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomodTriggerMetadata {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_list: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention_limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spam_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spam_window_secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub similarity: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join_threshold: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join_window_secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lockdown_secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_confidence: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<AiFallback>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adult_channels: Option<bool>,
}

impl AutomodTriggerMetadata {
    pub fn confidence_floor(&self) -> u32 {
        self.min_confidence.unwrap_or(AUTOMOD_DEFAULT_CONFIDENCE)
    }

    pub fn holds_without_answer(&self) -> bool {
        self.fallback == Some(AiFallback::Hold)
    }

    pub fn reads_adult_channels(&self) -> bool {
        self.adult_channels == Some(true)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AutomodAction {
    BlockMessage,
    SendAlert { channel_id: ChannelId },
    Timeout { duration_secs: u32 },
    PauseInvites,
    HoldNewcomers,
    DeleteMessage,
}

impl AutomodAction {
    pub const fn fits(&self, trigger: AutomodTrigger) -> bool {
        match self {
            Self::DeleteMessage => trigger.asks_an_ai(),
            Self::SendAlert { .. } => true,
            Self::BlockMessage | Self::Timeout { .. } => trigger.screens_messages(),
            Self::PauseInvites | Self::HoldNewcomers => !trigger.screens_messages(),
        }
    }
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
    #[serde(skip)]
    pub outside_ack: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl AutomodRule {
    pub fn deletes(&self) -> bool {
        self.actions
            .iter()
            .any(|action| matches!(action, AutomodAction::DeleteMessage))
    }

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

    pub fn pauses_invites(&self) -> bool {
        self.actions
            .iter()
            .any(|action| matches!(action, AutomodAction::PauseInvites))
    }

    pub fn holds_newcomers(&self) -> bool {
        self.actions
            .iter()
            .any(|action| matches!(action, AutomodAction::HoldNewcomers))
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateAutomodRuleRequest {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    pub trigger_type: AutomodTrigger,
    #[serde(default)]
    pub trigger_metadata: AutomodTriggerMetadata,
    pub actions: Vec<AutomodAction>,
    #[serde(default)]
    pub exempt_role_ids: Vec<RoleId>,
    #[serde(default)]
    pub exempt_channel_ids: Vec<ChannelId>,
}

impl CreateAutomodRuleRequest {
    pub fn starts_enabled(&self) -> bool {
        !self.trigger_type.asks_an_ai() && self.enabled.unwrap_or(true)
    }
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirm_external: bool,
}

impl UpdateAutomodRuleRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.enabled.is_none()
            && self.trigger_metadata.is_none()
            && self.actions.is_none()
            && self.exempt_role_ids.is_none()
            && self.exempt_channel_ids.is_none()
            && !self.confirm_external
    }

    pub fn only_stops(&self) -> bool {
        self.enabled == Some(false)
            && Self {
                enabled: None,
                ..self.clone()
            }
            .is_empty()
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<MessageId>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub false_positive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomodReviewRequest {
    pub false_positive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildAutomodEvent {
    pub guild_id: GuildId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestAutomodRequest {
    pub content: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiSilence {
    Slow,
    Absent,
    Busy,
    Invalid,
    Paused,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomodTestResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silence: Option<AiSilence>,
    pub matched: bool,
    pub triggers: bool,
    pub confidence: u32,
    pub min_confidence: u32,
    pub reason: String,
    pub duration_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiGate {
    Open,
    NotConfigured,
    NotAllowed,
    AwaitingAdmin,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSilences {
    pub slow: u32,
    pub absent: u32,
    pub busy: u32,
    pub invalid: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiRuleState {
    pub rule_id: AutomodRuleId,
    pub awaiting_team: bool,
    pub read: u32,
    pub matched: u32,
    pub silences: AiSilences,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_silence: Option<AiSilence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_silence_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_p95_ms: Option<u64>,
    pub waits: u32,
    pub false_positives: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildAutomodAi {
    pub gate: AiGate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<AiPlace>,
    pub rules_max: i64,
    pub since: i64,
    pub rules: Vec<AiRuleState>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildAiNotice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<AiPlace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_pause: Option<AiPause>,
    pub automod_channel_ids: Vec<ChannelId>,
    pub summaries: bool,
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
        AutomodTrigger::Spam => AutomodTriggerMetadata {
            spam_count: Some(bounded(
                "spam_count",
                raw.spam_count,
                AUTOMOD_DEFAULT_SPAM_COUNT,
                AUTOMOD_SPAM_COUNT_MIN..=AUTOMOD_SPAM_COUNT_MAX,
            )?),
            spam_window_secs: Some(bounded(
                "spam_window_secs",
                raw.spam_window_secs,
                AUTOMOD_DEFAULT_SPAM_WINDOW_SECS,
                AUTOMOD_SPAM_WINDOW_MIN_SECS..=AUTOMOD_SPAM_WINDOW_MAX_SECS,
            )?),
            similarity: Some(bounded(
                "similarity",
                raw.similarity,
                AUTOMOD_DEFAULT_SIMILARITY,
                AUTOMOD_SIMILARITY_MIN..=AUTOMOD_SIMILARITY_MAX,
            )?),
            ..AutomodTriggerMetadata::default()
        },
        AutomodTrigger::Raid => AutomodTriggerMetadata {
            join_threshold: Some(bounded(
                "join_threshold",
                raw.join_threshold,
                AUTOMOD_DEFAULT_RAID_JOINS,
                AUTOMOD_RAID_JOINS_MIN..=AUTOMOD_RAID_JOINS_MAX,
            )?),
            join_window_secs: Some(bounded(
                "join_window_secs",
                raw.join_window_secs,
                AUTOMOD_DEFAULT_RAID_WINDOW_SECS,
                AUTOMOD_RAID_WINDOW_MIN_SECS..=AUTOMOD_RAID_WINDOW_MAX_SECS,
            )?),
            lockdown_secs: Some(bounded(
                "lockdown_secs",
                raw.lockdown_secs,
                AUTOMOD_DEFAULT_LOCKDOWN_SECS,
                AUTOMOD_LOCKDOWN_MIN_SECS..=AUTOMOD_LOCKDOWN_MAX_SECS,
            )?),
            ..AutomodTriggerMetadata::default()
        },
        AutomodTrigger::AiPolicy => AutomodTriggerMetadata {
            policy: Some(policy_text(raw.policy.as_deref().unwrap_or_default())?),
            min_confidence: Some(bounded(
                "min_confidence",
                raw.min_confidence,
                AUTOMOD_DEFAULT_CONFIDENCE,
                AUTOMOD_CONFIDENCE_MIN..=AUTOMOD_CONFIDENCE_MAX,
            )?),
            fallback: Some(raw.fallback.unwrap_or_default()),
            adult_channels: Some(raw.reads_adult_channels()),
            ..AutomodTriggerMetadata::default()
        },
    };
    Ok(metadata)
}

fn policy_text(raw: &str) -> Result<String, String> {
    let policy: String = raw
        .trim()
        .chars()
        .filter(|c| *c == '\n' || !(c.is_control() || hides_text(*c)))
        .collect();
    let policy = policy.trim();
    if policy.is_empty() || policy.chars().count() > AUTOMOD_POLICY_MAX_CHARS {
        return Err(format!(
            "policy must contain between 1 and {AUTOMOD_POLICY_MAX_CHARS} characters"
        ));
    }
    Ok(policy.to_string())
}

const fn hides_text(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{61c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

pub fn shown_reason(raw: &str) -> String {
    let plain: String = raw
        .chars()
        .filter(|c| !hides_text(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if plain.chars().count() <= AUTOMOD_REASON_MAX_CHARS {
        return plain;
    }
    let mut kept: String = plain.chars().take(AUTOMOD_REASON_MAX_CHARS - 1).collect();
    kept.push('…');
    kept
}

fn bounded(
    name: &str,
    value: Option<u32>,
    default: u32,
    range: std::ops::RangeInclusive<u32>,
) -> Result<u32, String> {
    let value = value.unwrap_or(default);
    if range.contains(&value) {
        Ok(value)
    } else {
        Err(format!(
            "{name} must be between {} and {}",
            range.start(),
            range.end()
        ))
    }
}

pub fn validated_actions(
    trigger: AutomodTrigger,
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
        if !action.fits(trigger) {
            return Err(if trigger.screens_messages() {
                "a message rule blocks, alerts or times out".into()
            } else {
                "a raid rule alerts, pauses invites or holds newcomers".into()
            });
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
    if trigger.asks_an_ai() {
        ai_actions_problem(&kept).map_or(Ok(()), |problem| Err(problem.to_string()))?;
    }
    Ok(kept)
}

fn ai_actions_problem(actions: &[AutomodAction]) -> Option<&'static str> {
    let has = |wanted: fn(&AutomodAction) -> bool| actions.iter().any(wanted);
    let blocks = has(|action| matches!(action, AutomodAction::BlockMessage));
    let deletes = has(|action| matches!(action, AutomodAction::DeleteMessage));
    let alerts = has(|action| matches!(action, AutomodAction::SendAlert { .. }));
    if blocks && deletes {
        return Some("an AI rule blocks a message or deletes it, not both");
    }
    (!blocks && !alerts).then_some("an AI rule that does not block tells the team in an alert")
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

const fn draws_no_letter(c: char) -> bool {
    matches!(
        c,
        '\u{C}'
            | '\r'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{0605}'
            | '\u{06E5}'
            | '\u{06E6}'
            | '\u{070F}'
            | '\u{1843}'
            | '\u{23E1}'
            | '\u{2E0F}'..='\u{2E11}'
            | '\u{A8FA}'
            | '\u{F301}'
            | '\u{FBB2}'..='\u{FBC1}'
            | '\u{FC5E}'..='\u{FC63}'
    )
}

pub fn keyword_hit(keywords: &[String], content: &str) -> Option<String> {
    keyword_in(keywords, content).or_else(|| {
        let drawn = content.replace(draws_no_letter, "");
        (drawn.len() < content.len())
            .then(|| keyword_in(keywords, &drawn))
            .flatten()
    })
}

fn keyword_in(keywords: &[String], content: &str) -> Option<String> {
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

pub fn spam_print(content: &str) -> Option<String> {
    let mut compact = String::new();
    let mut previous: Option<char> = None;
    let mut kept = 0usize;
    for c in normalized(content).chars().flat_map(char::to_lowercase) {
        if !c.is_alphanumeric() || previous == Some(c) {
            continue;
        }
        previous = Some(c);
        compact.push(c);
        kept += 1;
        if kept >= AUTOMOD_SPAM_COMPARED_CHARS {
            break;
        }
    }
    (kept >= AUTOMOD_SPAM_MIN_CHARS).then_some(compact)
}

fn trigrams(print: &str) -> Vec<u64> {
    let chars: Vec<char> = print.chars().collect();
    let mut grams: Vec<u64> = chars
        .windows(3)
        .map(|window| {
            (u64::from(u32::from(window[0])) << 42)
                | (u64::from(u32::from(window[1])) << 21)
                | u64::from(u32::from(window[2]))
        })
        .collect();
    grams.sort_unstable();
    grams.dedup();
    grams
}

pub fn similarity_percent(left: &str, right: &str) -> u32 {
    if left == right {
        return 100;
    }
    let (left, right) = (trigrams(left), trigrams(right));
    if left.is_empty() || right.is_empty() {
        return 0;
    }
    let mut shared = 0usize;
    let (mut i, mut j) = (0usize, 0usize);
    while i < left.len() && j < right.len() {
        match left[i].cmp(&right[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                shared += 1;
                i += 1;
                j += 1;
            }
        }
    }
    let union = left.len() + right.len() - shared;
    u32::try_from(shared * 100 / union).unwrap_or(0)
}

pub fn spam_burst(similar_before: usize, count: Option<u32>) -> bool {
    let count = count.unwrap_or(AUTOMOD_DEFAULT_SPAM_COUNT) as usize;
    similar_before + 1 >= count
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaidState {
    pub guild_id: GuildId,
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<AutomodRuleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
    #[serde(default)]
    pub joins: u32,
    #[serde(default)]
    pub pause_invites: bool,
    #[serde(default)]
    pub hold_newcomers: bool,
}

impl RaidState {
    pub fn idle(guild_id: GuildId) -> Self {
        Self {
            guild_id,
            ..Self::default()
        }
    }
}

pub fn raid_reached(joins: usize, threshold: Option<u32>) -> bool {
    joins >= threshold.unwrap_or(AUTOMOD_DEFAULT_RAID_JOINS) as usize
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
            "arn\u{2065}aque",
            "arn\u{FFF0}aque",
            "arn\u{E0080}aque",
            "arn\u{0}aque",
            "arn\u{1D}aque",
            "arn\u{2028}aque",
            "arn\u{2029}a\u{0}que",
            "arn\u{C}aque",
            "arn\raque",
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
        assert_eq!(
            keyword_hit(&keywords, "une arnaque\u{2028}gratuite").as_deref(),
            Some("arnaque"),
            "a line separator still ends a word"
        );
        assert_eq!(keyword_hit(&keywords, "arn\naque, arn aque"), None);
        assert_eq!(keyword_hit(&keywords, "arn\r\naque, arn\taque"), None);
    }

    #[test]
    fn a_word_cut_by_a_sign_drawn_over_its_neighbour_is_still_caught() {
        let shared: serde_json::Value =
            serde_json::from_str(include_str!("undrawn_vectors.json")).expect("the shared signs");
        let signs: Vec<char> = shared["undrawn"]
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|sign| u32::from_str_radix(sign.as_str()?, 16).ok())
            .filter_map(char::from_u32)
            .collect();
        let known: Vec<char> = ('\0'..=char::MAX)
            .filter(|sign| draws_no_letter(*sign))
            .collect();
        assert_eq!(known, signs);
        let keywords = list(&["arnaque"]);
        for sign in signs {
            let cut = format!("une arn{sign}aque");
            assert_eq!(
                keyword_hit(&keywords, &cut).as_deref(),
                Some("arnaque"),
                "{sign:?}"
            );
        }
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
                ..AutomodTriggerMetadata::default()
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
        let keyword = AutomodTrigger::Keyword;
        assert!(validated_actions(keyword, &[], &timeouts).is_err());
        assert!(validated_actions(
            keyword,
            &[AutomodAction::BlockMessage, AutomodAction::BlockMessage],
            &timeouts
        )
        .is_err());
        assert!(validated_actions(
            keyword,
            &[AutomodAction::Timeout { duration_secs: 5 }],
            &timeouts
        )
        .is_err());
        assert_eq!(
            validated_actions(
                keyword,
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
    fn an_ai_policy_is_bounded_plain_and_always_seen_by_a_person() {
        let policy = |text: &str| AutomodTriggerMetadata {
            policy: Some(text.into()),
            ..AutomodTriggerMetadata::default()
        };
        let kept = validated_metadata(
            AutomodTrigger::AiPolicy,
            &AutomodTriggerMetadata {
                keywords: list(&["ailleurs"]),
                ..policy("  Détecter les \u{202e}arnaques\u{0}.\nEt l'hameçonnage. ")
            },
        )
        .expect("policy");
        assert_eq!(
            kept.policy.as_deref(),
            Some("Détecter les arnaques.\nEt l'hameçonnage.")
        );
        assert_eq!(kept.confidence_floor(), AUTOMOD_DEFAULT_CONFIDENCE);
        assert!(kept.keywords.is_empty());
        assert!(!kept.holds_without_answer() && !kept.reads_adult_channels());
        let longest = "é".repeat(AUTOMOD_POLICY_MAX_CHARS);
        assert!(validated_metadata(AutomodTrigger::AiPolicy, &policy(&longest)).is_ok());
        for refused in [
            policy(" \u{200b} "),
            policy(&format!("{longest}e")),
            AutomodTriggerMetadata {
                min_confidence: Some(69),
                ..policy("x")
            },
            AutomodTriggerMetadata {
                min_confidence: Some(96),
                ..policy("x")
            },
            AutomodTriggerMetadata::default(),
        ] {
            assert!(validated_metadata(AutomodTrigger::AiPolicy, &refused).is_err());
        }
        let alert = AutomodAction::SendAlert {
            channel_id: ChannelId::from_u64(9),
        };
        let timeout = AutomodAction::Timeout { duration_secs: 60 };
        let checked = |actions: &[AutomodAction]| {
            validated_actions(AutomodTrigger::AiPolicy, actions, &[60]).is_ok()
        };
        assert!(checked(std::slice::from_ref(&alert)));
        assert!(checked(&[AutomodAction::BlockMessage]));
        assert!(checked(&[
            AutomodAction::DeleteMessage,
            alert.clone(),
            timeout.clone()
        ]));
        assert!(!checked(&[AutomodAction::DeleteMessage]));
        assert!(!checked(std::slice::from_ref(&timeout)));
        assert!(!checked(&[
            AutomodAction::BlockMessage,
            AutomodAction::DeleteMessage
        ]));
        assert!(!checked(&[AutomodAction::PauseInvites]));
        assert!(
            validated_actions(
                AutomodTrigger::Keyword,
                &[AutomodAction::DeleteMessage],
                &[60]
            )
            .is_err(),
            "only an AI rule deletes after the fact"
        );
        let request: CreateAutomodRuleRequest = serde_json::from_value(json!({
            "name": "IA", "enabled": true, "trigger_type": "ai_policy", "actions": []
        }))
        .expect("request");
        assert!(!request.starts_enabled(), "an AI rule always starts off");
    }

    #[test]
    fn a_reason_is_plain_text_and_bounded() {
        assert_eq!(
            shown_reason("Arnaque\u{202e} au\n\tplacement\u{0} "),
            "Arnaque au placement"
        );
        let long = shown_reason(&"é".repeat(AUTOMOD_REASON_MAX_CHARS * 3));
        assert_eq!(long.chars().count(), AUTOMOD_REASON_MAX_CHARS);
        assert!(long.ends_with('…'));
        assert_eq!(
            shown_reason("<b>**[x](https://e.org)**</b>"),
            "<b>**[x](https://e.org)**</b>"
        );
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
            outside_ack: Some(3),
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
        assert!(wire.get("outside_ack").is_none());
        assert!(rule.blocks() && !rule.deletes());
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
        assert!(request.starts_enabled());
        assert!(UpdateAutomodRuleRequest::default().is_empty());
        let stop = UpdateAutomodRuleRequest {
            enabled: Some(false),
            updated_at: Some(4),
            ..UpdateAutomodRuleRequest::default()
        };
        assert!(stop.only_stops());
        assert!(!UpdateAutomodRuleRequest {
            name: Some("x".into()),
            ..stop
        }
        .only_stops());
        for kind in AutomodTrigger::ALL {
            assert_eq!(AutomodTrigger::parse(kind.as_str()), Some(kind));
        }
        assert!(blocked_message("Mots", Some("arnaque")).contains("Mots"));
    }

    #[test]
    fn spam_and_raid_rules_are_bounded_and_paired_with_their_actions() {
        let spam = validated_metadata(AutomodTrigger::Spam, &AutomodTriggerMetadata::default())
            .expect("spam defaults");
        assert_eq!(spam.spam_count, Some(AUTOMOD_DEFAULT_SPAM_COUNT));
        assert_eq!(
            spam.spam_window_secs,
            Some(AUTOMOD_DEFAULT_SPAM_WINDOW_SECS)
        );
        assert_eq!(spam.similarity, Some(AUTOMOD_DEFAULT_SIMILARITY));
        assert!(spam.keywords.is_empty() && spam.join_threshold.is_none());
        for (count, window, similarity) in [
            (Some(1), None, None),
            (None, Some(4), None),
            (None, None, Some(30)),
        ] {
            assert!(validated_metadata(
                AutomodTrigger::Spam,
                &AutomodTriggerMetadata {
                    spam_count: count,
                    spam_window_secs: window,
                    similarity,
                    ..AutomodTriggerMetadata::default()
                }
            )
            .is_err());
        }
        let raid = validated_metadata(
            AutomodTrigger::Raid,
            &AutomodTriggerMetadata {
                join_threshold: Some(5),
                keywords: list(&["ignored"]),
                ..AutomodTriggerMetadata::default()
            },
        )
        .expect("raid");
        assert_eq!(raid.join_threshold, Some(5));
        assert_eq!(
            raid.join_window_secs,
            Some(AUTOMOD_DEFAULT_RAID_WINDOW_SECS)
        );
        assert_eq!(raid.lockdown_secs, Some(AUTOMOD_DEFAULT_LOCKDOWN_SECS));
        assert!(raid.keywords.is_empty());
        assert!(validated_metadata(
            AutomodTrigger::Raid,
            &AutomodTriggerMetadata {
                lockdown_secs: Some(10),
                ..AutomodTriggerMetadata::default()
            }
        )
        .is_err());
        let timeouts = [60];
        assert!(validated_actions(
            AutomodTrigger::Raid,
            &[AutomodAction::BlockMessage],
            &timeouts
        )
        .is_err());
        assert!(validated_actions(
            AutomodTrigger::Raid,
            &[AutomodAction::Timeout { duration_secs: 60 }],
            &timeouts
        )
        .is_err());
        assert!(validated_actions(
            AutomodTrigger::Spam,
            &[AutomodAction::PauseInvites],
            &timeouts
        )
        .is_err());
        assert!(validated_actions(
            AutomodTrigger::Keyword,
            &[AutomodAction::HoldNewcomers],
            &timeouts
        )
        .is_err());
        let kept = validated_actions(
            AutomodTrigger::Raid,
            &[
                AutomodAction::PauseInvites,
                AutomodAction::HoldNewcomers,
                AutomodAction::SendAlert {
                    channel_id: Snowflake::from_u64(9),
                },
            ],
            &timeouts,
        )
        .expect("raid actions");
        assert_eq!(kept.len(), 3);
        assert_eq!(
            serde_json::to_value(&kept[0]).expect("pause"),
            json!({ "type": "pause_invites" })
        );
        assert_eq!(
            serde_json::to_value(&kept[1]).expect("hold"),
            json!({ "type": "hold_newcomers" })
        );
        assert!(
            !AutomodTrigger::Raid.screens_messages() && AutomodTrigger::Spam.screens_messages()
        );
        assert_eq!(AutomodTrigger::parse("raid"), Some(AutomodTrigger::Raid));
        assert_eq!(AutomodTrigger::parse("spam"), Some(AutomodTrigger::Spam));
    }

    #[test]
    fn near_identical_messages_are_compared_by_their_trigrams() {
        let first =
            spam_print("Achetez des CRYPTOS ici !!! https://arnaque.example").expect("print");
        let second = spam_print("achetez des cryptos ICI https://arnaque.example").expect("print");
        assert_eq!(similarity_percent(&first, &second), 100);
        let shifted = spam_print("Achetez des cryptos ici maintenant https://arnaque.example")
            .expect("print");
        let close = similarity_percent(&first, &shifted);
        assert!((70..100).contains(&close), "{close}");
        let other = spam_print("On se retrouve ce soir pour la partie ?").expect("print");
        assert!(similarity_percent(&first, &other) < 20);
        assert_eq!(spam_print("ok"), None);
        assert_eq!(spam_print("!!! ... ???"), None);
        assert_eq!(spam_print("aaaaaaaaaaaa"), None);
        assert_eq!(spam_print("loooooool").as_deref(), Some("lol"));
        assert_eq!(
            spam_print("ｆｒｅｅ　ｎｉｔｒｏ").as_deref(),
            spam_print("free nitro").as_deref()
        );
        assert_eq!(
            spam_print(&"spam ".repeat(400)).map(|print| print.chars().count()),
            Some(AUTOMOD_SPAM_COMPARED_CHARS)
        );
        assert!(spam_burst(3, Some(4)) && !spam_burst(2, Some(4)));
        assert!(raid_reached(10, None) && !raid_reached(9, Some(10)));
        assert_eq!(
            serde_json::to_value(RaidState::idle(Snowflake::from_u64(3))).expect("idle"),
            json!({ "guild_id": "3", "active": false, "joins": 0, "pause_invites": false, "hold_newcomers": false })
        );
    }
}
