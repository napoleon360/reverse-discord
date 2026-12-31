use crate::chat::clipped_line;
use crate::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use serde::{Deserialize, Serialize};

pub type ReminderId = Snowflake;

pub const REMINDER_CREATE: &str = "REMINDER_CREATE";
pub const REMINDER_DELETE: &str = "REMINDER_DELETE";
pub const REMINDER_TRIGGERED: &str = "REMINDER_TRIGGERED";
pub const REMINDERS_ACTIVE_MAX: usize = 100;
pub const REMINDER_NOTE_MAX_CHARS: usize = 256;
pub const REMINDER_HORIZON_SECS: i64 = 366 * 86_400;
pub const REMINDER_EXCERPT_MAX_CHARS: usize = 200;
pub const FIRED_REMINDER_KEEP_SECS: i64 = 30 * 86_400;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderPreview {
    pub author_id: UserId,
    pub excerpt: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: ReminderId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub message_id: MessageId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub remind_at: i64,
    #[serde(default)]
    pub fired: bool,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<ReminderPreview>,
}

impl Reminder {
    pub fn without_preview(&self) -> Self {
        Self {
            preview: None,
            ..self.clone()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateReminderRequest {
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    pub message_id: MessageId,
    pub remind_at: i64,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderDeleteEvent {
    pub id: ReminderId,
    pub message_id: MessageId,
}

pub fn reminder_excerpt(content: &str) -> String {
    clipped_line(content, REMINDER_EXCERPT_MAX_CHARS)
}

pub fn reminder_note(raw: Option<&str>) -> Result<Option<String>, &'static str> {
    let Some(note) = raw.map(str::trim).filter(|note| !note.is_empty()) else {
        return Ok(None);
    };
    if note.chars().count() > REMINDER_NOTE_MAX_CHARS {
        return Err("note must hold at most 256 characters");
    }
    Ok(Some(note.to_string()))
}

pub fn reminder_time_issue(now_secs: i64, remind_at: i64) -> Option<&'static str> {
    if remind_at <= now_secs {
        Some("remind_at must be in the future")
    } else if remind_at > now_secs.saturating_add(REMINDER_HORIZON_SECS) {
        Some("remind_at must be within 366 days")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reminders_have_a_stable_wire_shape() {
        let reminder = Reminder {
            id: ReminderId::from_u64(40),
            guild_id: Some(GuildId::from_u64(1)),
            channel_id: Some(ChannelId::from_u64(2)),
            dm_id: None,
            message_id: MessageId::from_u64(9),
            note: Some("relire".into()),
            remind_at: 1_700_000_900,
            fired: false,
            created_at: 1_700_000_000,
            preview: Some(ReminderPreview {
                author_id: UserId::from_u64(7),
                excerpt: "salut".into(),
            }),
        };
        let wire = serde_json::to_value(&reminder).expect("reminder");
        assert_eq!(
            wire,
            json!({
                "id": "40",
                "guild_id": "1",
                "channel_id": "2",
                "message_id": "9",
                "note": "relire",
                "remind_at": 1_700_000_900,
                "fired": false,
                "created_at": 1_700_000_000,
                "preview": { "author_id": "7", "excerpt": "salut" }
            })
        );
        let back: Reminder = serde_json::from_value(wire).expect("round trip");
        assert_eq!(back, reminder);
        let bare = serde_json::to_value(reminder.without_preview()).expect("bare");
        assert!(bare.get("preview").is_none());
        let request: CreateReminderRequest =
            serde_json::from_value(json!({ "dm_id": "4", "message_id": 9, "remind_at": 5 }))
                .expect("request");
        assert_eq!(request.dm_id, Some(ChannelId::from_u64(4)));
        assert_eq!(request.channel_id, None);
        assert_eq!(request.note, None);
    }

    #[test]
    fn notes_excerpts_and_times_are_bounded() {
        assert_eq!(reminder_note(None), Ok(None));
        assert_eq!(reminder_note(Some("   ")), Ok(None));
        assert_eq!(
            reminder_note(Some("  à relire ")),
            Ok(Some("à relire".into()))
        );
        assert_eq!(
            reminder_note(Some(&"é".repeat(REMINDER_NOTE_MAX_CHARS))),
            Ok(Some("é".repeat(REMINDER_NOTE_MAX_CHARS)))
        );
        assert!(reminder_note(Some(&"é".repeat(REMINDER_NOTE_MAX_CHARS + 1))).is_err());
        assert_eq!(reminder_excerpt("  deux\n\nlignes  "), "deux lignes");
        let long = reminder_excerpt(&"a".repeat(500));
        assert_eq!(long.chars().count(), REMINDER_EXCERPT_MAX_CHARS);
        assert!(long.ends_with('…'));
        for start in 150..215 {
            let text = format!("{} ||{}|| fin", "a".repeat(start), "secret ".repeat(9));
            let cut = reminder_excerpt(&text);
            assert!(cut.chars().count() <= REMINDER_EXCERPT_MAX_CHARS, "{cut}");
            assert!(
                cut.split("||").step_by(2).all(|part| !part.contains('s')),
                "{cut}"
            );
        }
        assert_eq!(reminder_time_issue(100, 101), None);
        assert!(reminder_time_issue(100, 100).is_some());
        assert!(reminder_time_issue(100, 50).is_some());
        assert_eq!(reminder_time_issue(100, 100 + REMINDER_HORIZON_SECS), None);
        assert!(reminder_time_issue(100, 101 + REMINDER_HORIZON_SECS).is_some());
    }
}
