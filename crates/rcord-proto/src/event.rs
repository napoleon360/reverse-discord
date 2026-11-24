use crate::ids::{ChannelId, GuildEventId, GuildId, UserId};
use crate::patch::nullable;
use serde::{Deserialize, Serialize};

pub const GUILD_EVENT_CREATE: &str = "GUILD_EVENT_CREATE";
pub const GUILD_EVENT_UPDATE: &str = "GUILD_EVENT_UPDATE";
pub const GUILD_EVENT_DELETE: &str = "GUILD_EVENT_DELETE";
pub const GUILD_EVENT_USER_ADD: &str = "GUILD_EVENT_USER_ADD";
pub const GUILD_EVENT_USER_REMOVE: &str = "GUILD_EVENT_USER_REMOVE";
pub const GUILD_EVENT_REMINDER: &str = "GUILD_EVENT_REMINDER";
pub const GUILD_EVENT_REMINDER_LEAD_SECS: i64 = 15 * 60;
pub const GUILD_EVENT_NAME_MAX_CHARS: usize = 100;
pub const GUILD_EVENT_DESCRIPTION_MAX_CHARS: usize = 1000;
pub const GUILD_EVENTS_MAX: i64 = 100;
pub const GUILD_EVENT_OPEN_ENDED_SECS: i64 = 24 * 3600;
pub const GUILD_EVENT_MAX_HORIZON_SECS: i64 = 5 * 366 * 24 * 3600;
pub const GUILD_EVENT_KEPT_SECS: i64 = 30 * 24 * 3600;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuildEventStatus {
    #[default]
    Scheduled,
    Active,
    Completed,
    Canceled,
}

impl GuildEventStatus {
    pub const ALL: [Self; 4] = [
        Self::Scheduled,
        Self::Active,
        Self::Completed,
        Self::Canceled,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Canceled => "canceled",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == raw)
    }

    pub const fn is_over(self) -> bool {
        matches!(self, Self::Completed | Self::Canceled)
    }

    pub fn at(self, starts_at: i64, ends_at: Option<i64>, now: i64) -> Self {
        if self.is_over() {
            return self;
        }
        let end = ends_at.unwrap_or(starts_at.saturating_add(GUILD_EVENT_OPEN_ENDED_SECS));
        if now >= end {
            Self::Completed
        } else if self == Self::Active || now >= starts_at {
            Self::Active
        } else {
            Self::Scheduled
        }
    }

    pub const fn can_become(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Scheduled, Self::Active)
                | (Self::Scheduled, Self::Canceled)
                | (Self::Active, Self::Completed)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildEvent {
    pub id: GuildEventId,
    pub guild_id: GuildId,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    pub creator_id: UserId,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub starts_at: i64,
    #[serde(default)]
    pub ends_at: Option<i64>,
    #[serde(default)]
    pub status: GuildEventStatus,
    #[serde(default)]
    pub interested_count: u32,
    #[serde(default)]
    pub interested: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder_at: Option<i64>,
}

impl GuildEvent {
    pub fn reminder_moment(&self) -> i64 {
        self.starts_at
            .saturating_sub(GUILD_EVENT_REMINDER_LEAD_SECS)
    }

    pub fn armed_reminder(&self, armed: bool) -> Option<i64> {
        (armed && self.status == GuildEventStatus::Scheduled).then(|| self.reminder_moment())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildEventReminderEvent {
    pub guild_id: GuildId,
    pub event: GuildEvent,
    pub starts_in_secs: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateGuildEventRequest {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub starts_at: i64,
    #[serde(default)]
    pub ends_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateGuildEventRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub channel_id: Option<Option<ChannelId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<i64>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub ends_at: Option<Option<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<GuildEventStatus>,
}

impl UpdateGuildEventRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.description.is_none()
            && self.channel_id.is_none()
            && self.starts_at.is_none()
            && self.ends_at.is_none()
            && self.status.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildEventDeleteEvent {
    pub guild_id: GuildId,
    pub id: GuildEventId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildEventUserEvent {
    pub guild_id: GuildId,
    pub event_id: GuildEventId,
    pub user_id: UserId,
    pub interested_count: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn statuses_round_trip_and_follow_the_clock() {
        for status in GuildEventStatus::ALL {
            assert_eq!(GuildEventStatus::parse(status.as_str()), Some(status));
            assert_eq!(
                serde_json::to_value(status).expect("status"),
                json!(status.as_str())
            );
        }
        assert_eq!(GuildEventStatus::parse("postponed"), None);
        let scheduled = GuildEventStatus::Scheduled;
        assert_eq!(
            scheduled.at(100, Some(200), 99),
            GuildEventStatus::Scheduled
        );
        assert_eq!(scheduled.at(100, Some(200), 100), GuildEventStatus::Active);
        assert_eq!(
            scheduled.at(100, Some(200), 200),
            GuildEventStatus::Completed
        );
        assert_eq!(
            scheduled.at(100, None, 100 + GUILD_EVENT_OPEN_ENDED_SECS - 1),
            GuildEventStatus::Active
        );
        assert_eq!(
            scheduled.at(100, None, 100 + GUILD_EVENT_OPEN_ENDED_SECS),
            GuildEventStatus::Completed
        );
        assert_eq!(
            GuildEventStatus::Active.at(100, Some(200), 50),
            GuildEventStatus::Active
        );
        assert_eq!(
            GuildEventStatus::Canceled.at(100, Some(200), 150),
            GuildEventStatus::Canceled
        );
        assert_eq!(
            GuildEventStatus::Completed.at(100, Some(200), 150),
            GuildEventStatus::Completed
        );
    }

    #[test]
    fn only_forward_status_changes_are_allowed() {
        use GuildEventStatus::{Active, Canceled, Completed, Scheduled};
        assert!(Scheduled.can_become(Active));
        assert!(Scheduled.can_become(Canceled));
        assert!(Active.can_become(Completed));
        assert!(!Active.can_become(Scheduled));
        assert!(!Active.can_become(Canceled));
        assert!(!Completed.can_become(Active));
        assert!(!Canceled.can_become(Scheduled));
        assert!(!Scheduled.can_become(Completed));
    }

    #[test]
    fn event_bodies_have_stable_json_shapes() {
        let event = GuildEvent {
            id: GuildEventId::from_u64(70),
            guild_id: GuildId::from_u64(1),
            channel_id: Some(ChannelId::from_u64(30)),
            creator_id: UserId::from_u64(7),
            name: "Soirée jeux".into(),
            description: String::new(),
            starts_at: 1_800_000_000,
            ends_at: None,
            status: GuildEventStatus::Scheduled,
            interested_count: 2,
            interested: true,
            reminder_at: None,
        };
        assert_eq!(
            event.reminder_moment(),
            1_800_000_000 - GUILD_EVENT_REMINDER_LEAD_SECS
        );
        assert_eq!(event.armed_reminder(true), Some(1_799_999_100));
        assert_eq!(event.armed_reminder(false), None);
        let canceled = GuildEvent {
            status: GuildEventStatus::Canceled,
            ..event.clone()
        };
        assert_eq!(canceled.armed_reminder(true), None);
        let armed = GuildEvent {
            reminder_at: event.armed_reminder(true),
            ..event.clone()
        };
        assert_eq!(
            serde_json::to_value(&armed).expect("armed json")["reminder_at"],
            1_799_999_100
        );
        assert_eq!(
            serde_json::to_value(&event).expect("event json"),
            json!({
                "id": "70",
                "guild_id": "1",
                "channel_id": "30",
                "creator_id": "7",
                "name": "Soirée jeux",
                "description": "",
                "starts_at": 1_800_000_000,
                "ends_at": null,
                "status": "scheduled",
                "interested_count": 2,
                "interested": true
            })
        );
        let patch: UpdateGuildEventRequest =
            serde_json::from_value(json!({ "ends_at": null, "channel_id": "30" })).expect("patch");
        assert_eq!(patch.ends_at, Some(None));
        assert_eq!(patch.channel_id, Some(Some(ChannelId::from_u64(30))));
        assert_eq!(patch.status, None);
        assert!(!patch.is_empty());
        assert!(UpdateGuildEventRequest::default().is_empty());
        assert_eq!(
            serde_json::to_value(GuildEventUserEvent {
                guild_id: GuildId::from_u64(1),
                event_id: GuildEventId::from_u64(70),
                user_id: UserId::from_u64(9),
                interested_count: 3,
            })
            .expect("rsvp json"),
            json!({ "guild_id": "1", "event_id": "70", "user_id": "9", "interested_count": 3 })
        );
    }
}
