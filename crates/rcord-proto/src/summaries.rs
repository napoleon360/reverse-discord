use crate::embed::is_false;
use crate::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use crate::instance_ai::AiPause;
use crate::rest::User;
use crate::social::DmChannel;
use serde::{Deserialize, Serialize};

pub const CHANNEL_SUMMARIES_UPDATE: &str = "CHANNEL_SUMMARIES_UPDATE";
pub const FRIEND_ONLINE: &str = "FRIEND_ONLINE";
pub const ONLINE_ALERTS_UPDATE: &str = "ONLINE_ALERTS_UPDATE";

pub const SUMMARY_TOPIC_MAX_CHARS: usize = 80;
pub const SUMMARY_TEXT_MAX_CHARS: usize = 600;
pub const SUMMARY_PAGE_DEFAULT: u32 = 10;
pub const SUMMARY_PAGE_MAX: u32 = 25;
pub const SUMMARY_REPORTS_TO_WITHDRAW: i64 = 3;

pub const SUMMARY_WINDOW_DEFAULT_MINUTES: u32 = 60;
pub const SUMMARY_WINDOW_MIN_MINUTES: u32 = 10;
pub const SUMMARY_WINDOW_MAX_MINUTES: u32 = 1_440;
pub const SUMMARY_BURST_DEFAULT: u32 = 25;
pub const SUMMARY_BURST_MIN: u32 = 10;
pub const SUMMARY_BURST_MAX: u32 = 500;
pub const SUMMARY_RETENTION_DEFAULT_DAYS: u32 = 30;
pub const SUMMARY_RETENTION_MIN_DAYS: u32 = 1;
pub const SUMMARY_RETENTION_MAX_DAYS: u32 = 365;

pub const SUMMARIES_SECRET_CODE: i32 = 40142;
pub const SUMMARIES_SECRET: &str = "secret conversations are never summarized";
pub const SUMMARIES_UNAVAILABLE_CODE: i32 = 40143;
pub const SUMMARIES_UNAVAILABLE: &str =
    "the instance AI is not available: conversation summaries cannot be turned on";

pub const ONLINE_ALERTS_MAX: usize = 100;

pub const INACTIVE_GROUP_DAYS_MIN: u32 = 7;
pub const INACTIVE_GROUP_DAYS_MAX: u32 = 365;
pub const INACTIVE_GROUP_DAYS_DEFAULT: u32 = 30;
pub const LEAVE_GROUPS_MAX: usize = 100;

pub fn bounded(value: u32, min: u32, max: u32) -> bool {
    (min..=max).contains(&value)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryState {
    Active,
    Unavailable,
    GuildOff,
    ChannelOff,
    Spoiler,
    Unsupported,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelSummary {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub topic: String,
    pub summary: String,
    pub first_message_id: MessageId,
    pub last_message_id: MessageId,
    pub message_count: u32,
    pub participant_count: u32,
    pub model: String,
    pub created_at: i64,
    pub started_at: i64,
    pub ended_at: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub reported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_count: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelSummaries {
    pub state: SummaryState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_pause: Option<AiPause>,
    pub topics: Vec<ChannelSummary>,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub moderator: bool,
    pub window_minutes: u32,
    pub burst_messages: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryQuery {
    #[serde(default)]
    pub before: Option<MessageId>,
    #[serde(default)]
    pub after: Option<MessageId>,
    #[serde(default)]
    pub limit: Option<u32>,
}

impl SummaryQuery {
    pub fn bounded_limit(&self) -> u32 {
        self.limit
            .unwrap_or(SUMMARY_PAGE_DEFAULT)
            .clamp(1, SUMMARY_PAGE_MAX)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelSummariesUpdateEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryReportOutcome {
    pub withdrawn: bool,
    pub reports: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildSummariesRequest {
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildSummarySettings {
    pub guild_id: GuildId,
    pub enabled: bool,
    pub adult_rooms: bool,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdultSummariesRequest {
    pub adult_rooms: bool,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendOnlineEvent {
    pub user_id: UserId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineAlertsUpdateEvent {
    pub online_alerts: Vec<UserId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupEvent {
    Leave,
}

impl GroupEvent {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Leave => "leave",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        (raw == "leave").then_some(Self::Leave)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveQuery {
    #[serde(default)]
    pub silent: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InactiveGroupsQuery {
    #[serde(default)]
    pub days: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InactiveGroup {
    pub id: ChannelId,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub owner_id: Option<UserId>,
    pub recipients: Vec<User>,
    pub last_activity_at: i64,
}

impl InactiveGroup {
    pub fn from_channel(channel: DmChannel, last_activity_at: i64) -> Self {
        Self {
            id: channel.id,
            name: channel.name,
            icon_url: channel.icon_url,
            owner_id: channel.owner_id,
            recipients: channel.recipients,
            last_activity_at,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InactiveGroups {
    pub days: u32,
    pub groups: Vec<InactiveGroup>,
    #[serde(default)]
    pub group_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveGroupsRequest {
    pub group_ids: Vec<ChannelId>,
    #[serde(default)]
    pub silent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeaveFailureReason {
    NotFound,
    NotGroup,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveFailure {
    pub id: ChannelId,
    pub reason: LeaveFailureReason,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveGroupsResponse {
    pub left: Vec<ChannelId>,
    pub failed: Vec<LeaveFailure>,
}

pub fn snowflake_ms(id: Snowflake) -> i64 {
    i64::try_from(id.timestamp_ms()).unwrap_or(i64::MAX)
}

pub fn first_id_at(unix_ms: i64) -> i64 {
    let since = unix_ms
        .saturating_sub(crate::ids::RCORD_EPOCH_MS as i64)
        .max(0);
    since
        .checked_shl(22)
        .filter(|value| *value >= 0)
        .unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn identifiers_and_times_round_trip_through_the_snowflake_clock() {
        let at = crate::ids::RCORD_EPOCH_MS as i64 + 90_000;
        let floor = first_id_at(at);
        assert_eq!(snowflake_ms(Snowflake::from_u64(floor as u64)), at);
        assert_eq!(first_id_at(0), 0);
        assert!(bounded(25, SUMMARY_BURST_MIN, SUMMARY_BURST_MAX));
        assert!(!bounded(5, SUMMARY_BURST_MIN, SUMMARY_BURST_MAX));
    }

    #[test]
    fn pages_are_bounded_and_flags_stay_out_of_the_payload_when_false() {
        assert_eq!(
            SummaryQuery::default().bounded_limit(),
            SUMMARY_PAGE_DEFAULT
        );
        let wide = SummaryQuery {
            limit: Some(999),
            ..SummaryQuery::default()
        };
        assert_eq!(wide.bounded_limit(), SUMMARY_PAGE_MAX);
        let summary = ChannelSummary {
            id: Snowflake::from_u64(1),
            guild_id: GuildId::from_u64(2),
            channel_id: ChannelId::from_u64(3),
            topic: "Sortie".into(),
            summary: "Organisation".into(),
            first_message_id: MessageId::from_u64(4),
            last_message_id: MessageId::from_u64(5),
            message_count: 26,
            participant_count: 3,
            model: "llama3.2".into(),
            created_at: 7,
            started_at: 8,
            ended_at: 9,
            reported: false,
            report_count: None,
        };
        let encoded = serde_json::to_value(&summary).expect("summary");
        assert!(encoded.get("reported").is_none());
        assert!(encoded.get("report_count").is_none());
        let leave: LeaveGroupsRequest =
            serde_json::from_value(json!({ "group_ids": ["10", "11"] })).expect("request");
        assert!(!leave.silent);
        assert_eq!(
            serde_json::to_value(LeaveFailureReason::NotGroup).expect("reason"),
            json!("not_group")
        );
        assert_eq!(GroupEvent::parse("leave"), Some(GroupEvent::Leave));
        assert_eq!(GroupEvent::parse("join"), None);
        assert_eq!(
            serde_json::to_value(SummaryState::GuildOff).expect("state"),
            json!("guild_off")
        );
    }
}
