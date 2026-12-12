use crate::ids::{AttachmentId, ChannelId, GuildId, MessageId, Snowflake};
use crate::rest::Attachment;
use serde::{Deserialize, Serialize};

pub type ScheduledMessageId = Snowflake;

pub const SCHEDULED_MESSAGE_CREATE: &str = "SCHEDULED_MESSAGE_CREATE";
pub const SCHEDULED_MESSAGE_UPDATE: &str = "SCHEDULED_MESSAGE_UPDATE";
pub const SCHEDULED_MESSAGE_DELETE: &str = "SCHEDULED_MESSAGE_DELETE";

pub const SCHEDULED_MESSAGES_DEFAULT_MAX: u32 = 25;
pub const SCHEDULED_MESSAGES_CEILING: u32 = 100;
pub const SCHEDULED_MIN_LEAD_SECS: i64 = 60;
pub const SCHEDULED_MAX_LEAD_SECS: i64 = 30 * 86_400;
pub const SCHEDULED_LATE_GRACE_SECS: i64 = 15 * 60;
pub const SCHEDULED_HISTORY_KEEP_SECS: i64 = 7 * 86_400;

pub const SCHEDULED_LIMIT_CODE: i32 = 40134;
pub const SCHEDULED_LIMIT: &str = "too many scheduled messages are waiting";
pub const SCHEDULED_WINDOW_CODE: i32 = 40135;
pub const SCHEDULED_WINDOW: &str = "send_at must fall between one minute and thirty days from now";
pub const SCHEDULED_SECRET_CODE: i32 = 40136;
pub const SCHEDULED_SECRET: &str = "a secret conversation cannot hold scheduled messages";
pub const SCHEDULED_SETTLED_CODE: i32 = 40137;
pub const SCHEDULED_SETTLED: &str = "this scheduled message is no longer waiting";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduledStatus {
    #[default]
    Pending,
    Sending,
    Sent,
    Failed,
    Canceled,
}

impl ScheduledStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Sending => "sending",
            Self::Sent => "sent",
            Self::Failed => "failed",
            Self::Canceled => "canceled",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "pending" => Some(Self::Pending),
            "sending" => Some(Self::Sending),
            "sent" => Some(Self::Sent),
            "failed" => Some(Self::Failed),
            "canceled" => Some(Self::Canceled),
            _ => None,
        }
    }

    pub const fn is_waiting(self) -> bool {
        matches!(self, Self::Pending | Self::Sending)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduledFailure {
    Missed,
    Interrupted,
    Unavailable,
    Permission,
    TimedOut,
    Screening,
    DmRefused,
    Slowmode,
    Automod,
    Secret,
    Invalid,
    Internal,
    Suspended,
}

impl ScheduledFailure {
    pub const ALL: [Self; 13] = [
        Self::Missed,
        Self::Interrupted,
        Self::Unavailable,
        Self::Permission,
        Self::TimedOut,
        Self::Screening,
        Self::DmRefused,
        Self::Slowmode,
        Self::Automod,
        Self::Secret,
        Self::Invalid,
        Self::Internal,
        Self::Suspended,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Missed => "missed",
            Self::Interrupted => "interrupted",
            Self::Unavailable => "unavailable",
            Self::Permission => "permission",
            Self::TimedOut => "timed_out",
            Self::Screening => "screening",
            Self::DmRefused => "dm_refused",
            Self::Slowmode => "slowmode",
            Self::Automod => "automod",
            Self::Secret => "secret",
            Self::Invalid => "invalid",
            Self::Internal => "internal",
            Self::Suspended => "suspended",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|failure| failure.as_str() == raw)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledMessage {
    pub id: ScheduledMessageId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub content: String,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<MessageId>,
    #[serde(default = "mention_by_default")]
    pub mention_replied_user: bool,
    #[serde(default)]
    pub silent: bool,
    pub send_at: i64,
    pub status: ScheduledStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<ScheduledFailure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<MessageId>,
    pub created_at: i64,
    pub updated_at: i64,
}

const fn mention_by_default() -> bool {
    true
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateScheduledMessageRequest {
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub attachment_ids: Vec<AttachmentId>,
    #[serde(default)]
    pub reply_to: Option<MessageId>,
    #[serde(default = "mention_by_default")]
    pub mention_replied_user: bool,
    #[serde(default)]
    pub silent: bool,
    pub send_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateScheduledMessageRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_ids: Option<Vec<AttachmentId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silent: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send_at: Option<i64>,
}

impl UpdateScheduledMessageRequest {
    pub fn is_empty(&self) -> bool {
        self.content.is_none()
            && self.attachment_ids.is_none()
            && self.silent.is_none()
            && self.send_at.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledMessageDeleteEvent {
    pub id: ScheduledMessageId,
}

pub fn send_window(send_at: i64, now: i64) -> bool {
    send_at >= now.saturating_add(SCHEDULED_MIN_LEAD_SECS)
        && send_at <= now.saturating_add(SCHEDULED_MAX_LEAD_SECS)
}

pub fn overdue(send_at: i64, now: i64) -> bool {
    now.saturating_sub(send_at) > SCHEDULED_LATE_GRACE_SECS
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_window_runs_from_one_minute_to_thirty_days() {
        let now = 1_000_000;
        assert!(!send_window(now + 59, now));
        assert!(send_window(now + 60, now));
        assert!(send_window(now + 30 * 86_400, now));
        assert!(!send_window(now + 30 * 86_400 + 1, now));
        assert!(!send_window(now - 10, now));
    }

    #[test]
    fn a_deadline_is_missed_only_past_fifteen_minutes() {
        assert!(!overdue(1_000, 1_000 + 900));
        assert!(overdue(1_000, 1_000 + 901));
        assert!(!overdue(1_000, 500));
    }

    #[test]
    fn statuses_and_failures_round_trip() {
        for status in [
            ScheduledStatus::Pending,
            ScheduledStatus::Sending,
            ScheduledStatus::Sent,
            ScheduledStatus::Failed,
            ScheduledStatus::Canceled,
        ] {
            assert_eq!(ScheduledStatus::parse(status.as_str()), Some(status));
            assert_eq!(
                serde_json::to_value(status).expect("status"),
                json!(status.as_str())
            );
        }
        for failure in ScheduledFailure::ALL {
            assert_eq!(ScheduledFailure::parse(failure.as_str()), Some(failure));
            assert_eq!(
                serde_json::to_value(failure).expect("failure"),
                json!(failure.as_str())
            );
        }
        assert!(ScheduledStatus::Sending.is_waiting());
        assert!(!ScheduledStatus::Failed.is_waiting());
    }

    #[test]
    fn a_request_mentions_the_replied_author_unless_told_otherwise() {
        let request: CreateScheduledMessageRequest =
            serde_json::from_value(json!({ "channel_id": "5", "content": "x", "send_at": 9 }))
                .expect("request");
        assert!(request.mention_replied_user);
        assert!(request.attachment_ids.is_empty());
        assert!(UpdateScheduledMessageRequest::default().is_empty());
    }
}
