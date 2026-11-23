use crate::gateway::PresenceStatus;
use serde::{Deserialize, Serialize};

pub const CUSTOM_STATUS_TEXT_MAX_CHARS: usize = 128;
pub const CUSTOM_STATUS_EMOJI_MAX_CHARS: usize = 32;
pub const CUSTOM_STATUS_HORIZON_SECS: i64 = 7 * 86_400;
pub const ACTIVITIES_PER_SESSION: usize = 2;
pub const ACTIVITIES_SHOWN_MAX: usize = 4;
pub const ACTIVITY_TEXT_MAX_CHARS: usize = 128;
pub const ACTIVITY_ICON_HINT_MAX_CHARS: usize = 32;
pub const ACTIVITY_PAST_SLACK_MS: i64 = 7 * 86_400_000;
pub const ACTIVITY_FUTURE_SLACK_MS: i64 = 60_000;
pub const ACTIVITY_SPAN_MAX_MS: i64 = 24 * 3_600_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    Playing,
    Listening,
    Watching,
    Streaming,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserActivity {
    pub kind: ActivityKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_icon_hint: Option<String>,
}

impl UserActivity {
    pub fn named(kind: ActivityKind, name: impl Into<String>) -> Self {
        Self {
            kind,
            name: name.into(),
            details: None,
            state: None,
            started_at: None,
            ends_at: None,
            app_icon_hint: None,
        }
    }

    pub fn same_slot(&self, other: &UserActivity) -> bool {
        self.kind == other.kind && self.name.to_lowercase() == other.name.to_lowercase()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomStatus {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub emoji: Option<String>,
    #[serde(default)]
    pub expires_at: Option<i64>,
}

impl CustomStatus {
    pub fn is_empty(&self) -> bool {
        self.text.is_none() && self.emoji.is_none()
    }

    pub fn active_at(&self, now_secs: i64) -> bool {
        !self.is_empty() && self.expires_at.is_none_or(|expiry| expiry > now_secs)
    }

    pub fn shown_at(status: Option<&CustomStatus>, now_secs: i64) -> Option<CustomStatus> {
        status.filter(|kept| kept.active_at(now_secs)).cloned()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceView {
    pub status: PresenceStatus,
    #[serde(default)]
    pub custom_status: Option<CustomStatus>,
    #[serde(default)]
    pub activities: Vec<UserActivity>,
}

impl PresenceView {
    pub fn offline() -> Self {
        Self {
            status: PresenceStatus::Offline,
            custom_status: None,
            activities: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusUpdateRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<PresenceStatus>,
    #[serde(
        default,
        deserialize_with = "crate::patch::nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub custom_status: Option<Option<CustomStatus>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activities: Option<Vec<UserActivity>>,
    #[serde(default)]
    pub activities_in_guilds: bool,
}

impl StatusUpdateRequest {
    pub fn is_empty(&self) -> bool {
        self.status.is_none() && self.custom_status.is_none() && self.activities.is_none()
    }

    pub fn only_activities(&self) -> bool {
        self.status.is_none() && self.custom_status.is_none() && self.activities.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresenceIssue {
    StatusText,
    StatusEmoji,
    StatusExpiry,
    TooManyActivities,
    ActivityName,
    ActivityText,
    ActivityIcon,
    ActivityTimes,
}

impl PresenceIssue {
    pub fn message(self) -> String {
        match self {
            Self::StatusText => format!(
                "custom_status.text must contain at most {CUSTOM_STATUS_TEXT_MAX_CHARS} printable characters on one line"
            ),
            Self::StatusEmoji => format!(
                "custom_status.emoji must contain at most {CUSTOM_STATUS_EMOJI_MAX_CHARS} printable characters without spaces"
            ),
            Self::StatusExpiry => format!(
                "custom_status.expires_at must be in the future and at most {CUSTOM_STATUS_HORIZON_SECS} seconds away"
            ),
            Self::TooManyActivities => {
                format!("a session shares at most {ACTIVITIES_PER_SESSION} activities")
            }
            Self::ActivityName => format!(
                "activity name must contain between 1 and {ACTIVITY_TEXT_MAX_CHARS} printable characters"
            ),
            Self::ActivityText => format!(
                "activity details and state must contain at most {ACTIVITY_TEXT_MAX_CHARS} printable characters"
            ),
            Self::ActivityIcon => format!(
                "app_icon_hint must be a slug of at most {ACTIVITY_ICON_HINT_MAX_CHARS} characters (a-z, 0-9, - and _)"
            ),
            Self::ActivityTimes => {
                "activity times must be recent Unix milliseconds, ends_at after started_at, within 24 hours"
                    .to_string()
            }
        }
    }
}

fn single_line(raw: Option<&str>, max_chars: usize) -> Result<Option<String>, ()> {
    let trimmed = raw.map(str::trim).unwrap_or_default();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > max_chars || trimmed.chars().any(char::is_control) {
        return Err(());
    }
    Ok(Some(trimmed.to_string()))
}

fn emoji(raw: Option<&str>) -> Result<Option<String>, PresenceIssue> {
    let kept =
        single_line(raw, CUSTOM_STATUS_EMOJI_MAX_CHARS).map_err(|()| PresenceIssue::StatusEmoji)?;
    if kept
        .as_deref()
        .is_some_and(|value| value.chars().any(char::is_whitespace))
    {
        return Err(PresenceIssue::StatusEmoji);
    }
    Ok(kept)
}

pub fn validated_custom_status(
    raw: Option<&CustomStatus>,
    now_secs: i64,
) -> Result<Option<CustomStatus>, PresenceIssue> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let text = single_line(raw.text.as_deref(), CUSTOM_STATUS_TEXT_MAX_CHARS)
        .map_err(|()| PresenceIssue::StatusText)?;
    let emoji = emoji(raw.emoji.as_deref())?;
    if text.is_none() && emoji.is_none() {
        return Ok(None);
    }
    if let Some(expiry) = raw.expires_at {
        if expiry <= now_secs || expiry > now_secs.saturating_add(CUSTOM_STATUS_HORIZON_SECS) {
            return Err(PresenceIssue::StatusExpiry);
        }
    }
    Ok(Some(CustomStatus {
        text,
        emoji,
        expires_at: raw.expires_at,
    }))
}

fn icon_hint(raw: Option<&str>) -> Result<Option<String>, PresenceIssue> {
    let Some(hint) = raw.map(str::trim).filter(|hint| !hint.is_empty()) else {
        return Ok(None);
    };
    let slug = hint.len() <= ACTIVITY_ICON_HINT_MAX_CHARS
        && hint.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
        });
    if slug {
        Ok(Some(hint.to_string()))
    } else {
        Err(PresenceIssue::ActivityIcon)
    }
}

fn times(
    started_at: Option<i64>,
    ends_at: Option<i64>,
    now_ms: i64,
) -> Result<(Option<i64>, Option<i64>), PresenceIssue> {
    let recent = |at: i64| {
        at >= now_ms.saturating_sub(ACTIVITY_PAST_SLACK_MS)
            && at <= now_ms.saturating_add(ACTIVITY_SPAN_MAX_MS)
    };
    if let Some(start) = started_at {
        if !recent(start) || start > now_ms.saturating_add(ACTIVITY_FUTURE_SLACK_MS) {
            return Err(PresenceIssue::ActivityTimes);
        }
    }
    if let Some(end) = ends_at {
        let Some(start) = started_at else {
            return Err(PresenceIssue::ActivityTimes);
        };
        if end <= start || end - start > ACTIVITY_SPAN_MAX_MS || !recent(end) {
            return Err(PresenceIssue::ActivityTimes);
        }
    }
    Ok((started_at, ends_at))
}

pub fn validated_activity(raw: &UserActivity, now_ms: i64) -> Result<UserActivity, PresenceIssue> {
    let name = single_line(Some(&raw.name), ACTIVITY_TEXT_MAX_CHARS)
        .map_err(|()| PresenceIssue::ActivityName)?
        .ok_or(PresenceIssue::ActivityName)?;
    let details = single_line(raw.details.as_deref(), ACTIVITY_TEXT_MAX_CHARS)
        .map_err(|()| PresenceIssue::ActivityText)?;
    let state = single_line(raw.state.as_deref(), ACTIVITY_TEXT_MAX_CHARS)
        .map_err(|()| PresenceIssue::ActivityText)?;
    let app_icon_hint = icon_hint(raw.app_icon_hint.as_deref())?;
    let (started_at, ends_at) = times(raw.started_at, raw.ends_at, now_ms)?;
    Ok(UserActivity {
        kind: raw.kind,
        name,
        details,
        state,
        started_at,
        ends_at,
        app_icon_hint,
    })
}

pub fn validated_activities(
    raw: &[UserActivity],
    now_ms: i64,
) -> Result<Vec<UserActivity>, PresenceIssue> {
    if raw.len() > ACTIVITIES_PER_SESSION {
        return Err(PresenceIssue::TooManyActivities);
    }
    let mut kept: Vec<UserActivity> = Vec::with_capacity(raw.len());
    for activity in raw {
        let clean = validated_activity(activity, now_ms)?;
        if !kept.iter().any(|known| known.same_slot(&clean)) {
            kept.push(clean);
        }
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW_MS: i64 = 1_800_000_000_000;
    const NOW: i64 = 1_800_000_000;

    fn track() -> UserActivity {
        UserActivity {
            kind: ActivityKind::Listening,
            name: " Spotify ".into(),
            details: Some("Song 2".into()),
            state: Some("Blur".into()),
            started_at: Some(NOW_MS - 30_000),
            ends_at: Some(NOW_MS + 92_000),
            app_icon_hint: Some("spotify".into()),
        }
    }

    #[test]
    fn activities_keep_their_wire_names() {
        let encoded = serde_json::to_value(track()).expect("activity");
        assert_eq!(encoded["kind"], "listening");
        assert_eq!(encoded["app_icon_hint"], "spotify");
        let game: UserActivity =
            serde_json::from_value(json!({ "kind": "playing", "name": "Elden Ring" }))
                .expect("game");
        assert_eq!(
            game,
            UserActivity::named(ActivityKind::Playing, "Elden Ring")
        );
        let bare = serde_json::to_value(&game).expect("bare");
        assert!(bare.get("details").is_none());
        assert!(bare.get("ends_at").is_none());
        for kind in ["playing", "listening", "watching", "streaming", "custom"] {
            let parsed: ActivityKind = serde_json::from_value(json!(kind)).expect(kind);
            assert_eq!(serde_json::to_value(parsed).expect("kind"), json!(kind));
        }
        assert!(serde_json::from_value::<ActivityKind>(json!("competing")).is_err());
    }

    #[test]
    fn activities_are_trimmed_capped_and_deduplicated() {
        let kept = validated_activities(&[track()], NOW_MS).expect("valid");
        assert_eq!(kept[0].name, "Spotify");
        let doubled = validated_activities(&[track(), track()], NOW_MS).expect("deduplicated");
        assert_eq!(doubled.len(), 1);
        assert_eq!(
            validated_activities(&[track(), track(), track()], NOW_MS),
            Err(PresenceIssue::TooManyActivities)
        );
        assert!(validated_activities(&[], NOW_MS).expect("empty").is_empty());
    }

    #[test]
    fn oversized_or_hostile_activity_fields_are_refused() {
        let mut long = track();
        long.name = "a".repeat(ACTIVITY_TEXT_MAX_CHARS + 1);
        assert_eq!(
            validated_activity(&long, NOW_MS),
            Err(PresenceIssue::ActivityName)
        );
        let mut empty = track();
        empty.name = "   ".into();
        assert_eq!(
            validated_activity(&empty, NOW_MS),
            Err(PresenceIssue::ActivityName)
        );
        let mut control = track();
        control.details = Some("line\nbreak".into());
        assert_eq!(
            validated_activity(&control, NOW_MS),
            Err(PresenceIssue::ActivityText)
        );
        let mut wide = track();
        wide.state = Some("é".repeat(ACTIVITY_TEXT_MAX_CHARS));
        assert!(validated_activity(&wide, NOW_MS).is_ok());
        for hint in [
            "https://evil.example/x.png",
            "Spotify",
            "a b",
            &"x".repeat(33),
        ] {
            let mut icon = track();
            icon.app_icon_hint = Some(hint.into());
            assert_eq!(
                validated_activity(&icon, NOW_MS),
                Err(PresenceIssue::ActivityIcon),
                "{hint}"
            );
        }
        let mut blank_icon = track();
        blank_icon.app_icon_hint = Some(" ".into());
        assert_eq!(
            validated_activity(&blank_icon, NOW_MS)
                .expect("blank")
                .app_icon_hint,
            None
        );
    }

    #[test]
    fn activity_times_must_be_recent_and_ordered() {
        let mut ancient = track();
        ancient.started_at = Some(NOW_MS - ACTIVITY_PAST_SLACK_MS - 1);
        assert_eq!(
            validated_activity(&ancient, NOW_MS),
            Err(PresenceIssue::ActivityTimes)
        );
        let mut future = track();
        future.started_at = Some(NOW_MS + ACTIVITY_FUTURE_SLACK_MS + 1);
        future.ends_at = None;
        assert_eq!(
            validated_activity(&future, NOW_MS),
            Err(PresenceIssue::ActivityTimes)
        );
        let mut reversed = track();
        reversed.ends_at = reversed.started_at;
        assert_eq!(
            validated_activity(&reversed, NOW_MS),
            Err(PresenceIssue::ActivityTimes)
        );
        let mut endless = track();
        endless.ends_at = Some(NOW_MS + ACTIVITY_SPAN_MAX_MS + 1);
        assert_eq!(
            validated_activity(&endless, NOW_MS),
            Err(PresenceIssue::ActivityTimes)
        );
        let mut orphan = track();
        orphan.started_at = None;
        assert_eq!(
            validated_activity(&orphan, NOW_MS),
            Err(PresenceIssue::ActivityTimes)
        );
        let mut game = UserActivity::named(ActivityKind::Playing, "Elden Ring");
        game.started_at = Some(NOW_MS - 3_600_000);
        assert!(validated_activity(&game, NOW_MS).is_ok());
    }

    #[test]
    fn custom_statuses_are_cleaned_and_bounded() {
        let raw = CustomStatus {
            text: Some("  En raid  ".into()),
            emoji: Some(" 🎮 ".into()),
            expires_at: Some(NOW + 1_800),
        };
        let kept = validated_custom_status(Some(&raw), NOW)
            .expect("valid")
            .expect("kept");
        assert_eq!(kept.text.as_deref(), Some("En raid"));
        assert_eq!(kept.emoji.as_deref(), Some("🎮"));
        assert!(kept.active_at(NOW));
        assert!(!kept.active_at(NOW + 1_800));
        let blank = CustomStatus {
            text: Some(" ".into()),
            emoji: None,
            expires_at: Some(NOW + 60),
        };
        assert_eq!(validated_custom_status(Some(&blank), NOW), Ok(None));
        assert_eq!(validated_custom_status(None, NOW), Ok(None));
        let long = CustomStatus {
            text: Some("a".repeat(CUSTOM_STATUS_TEXT_MAX_CHARS + 1)),
            ..CustomStatus::default()
        };
        assert_eq!(
            validated_custom_status(Some(&long), NOW),
            Err(PresenceIssue::StatusText)
        );
        let spaced = CustomStatus {
            emoji: Some("🎮 🎧".into()),
            ..CustomStatus::default()
        };
        assert_eq!(
            validated_custom_status(Some(&spaced), NOW),
            Err(PresenceIssue::StatusEmoji)
        );
        let wide = CustomStatus {
            emoji: Some("x".repeat(CUSTOM_STATUS_EMOJI_MAX_CHARS + 1)),
            ..CustomStatus::default()
        };
        assert_eq!(
            validated_custom_status(Some(&wide), NOW),
            Err(PresenceIssue::StatusEmoji)
        );
        for expiry in [NOW, NOW - 5, NOW + CUSTOM_STATUS_HORIZON_SECS + 1] {
            let dated = CustomStatus {
                text: Some("Pause".into()),
                emoji: None,
                expires_at: Some(expiry),
            };
            assert_eq!(
                validated_custom_status(Some(&dated), NOW),
                Err(PresenceIssue::StatusExpiry),
                "{expiry}"
            );
        }
        let lasting = CustomStatus {
            text: Some("Pause".into()),
            emoji: None,
            expires_at: None,
        };
        assert!(validated_custom_status(Some(&lasting), NOW)
            .expect("lasting")
            .expect("kept")
            .active_at(i64::MAX));
    }

    #[test]
    fn status_updates_tell_a_cleared_status_from_an_absent_one() {
        let cleared: StatusUpdateRequest =
            serde_json::from_value(json!({ "custom_status": null })).expect("cleared");
        assert_eq!(cleared.custom_status, Some(None));
        assert!(!cleared.is_empty());
        let absent: StatusUpdateRequest =
            serde_json::from_value(json!({ "status": "dnd" })).expect("absent");
        assert_eq!(absent.custom_status, None);
        assert_eq!(absent.status, Some(PresenceStatus::Dnd));
        let empty: StatusUpdateRequest = serde_json::from_value(json!({})).expect("empty");
        assert!(empty.is_empty());
        let activities: StatusUpdateRequest = serde_json::from_value(json!({
            "activities": [{ "kind": "playing", "name": "Elden Ring" }],
            "activities_in_guilds": true
        }))
        .expect("activities");
        assert!(activities.only_activities());
        assert!(activities.activities_in_guilds);
        assert!(!absent.only_activities());
        assert!(
            serde_json::from_value::<StatusUpdateRequest>(json!({ "status": "invisible" }))
                .is_err()
        );
    }

    #[test]
    fn an_offline_view_hides_everything() {
        let view = PresenceView::offline();
        assert_eq!(view.status, PresenceStatus::Offline);
        assert!(view.custom_status.is_none());
        assert!(view.activities.is_empty());
        let shown = CustomStatus {
            text: Some("Pause".into()),
            emoji: None,
            expires_at: Some(NOW + 10),
        };
        assert_eq!(
            CustomStatus::shown_at(Some(&shown), NOW),
            Some(shown.clone())
        );
        assert_eq!(CustomStatus::shown_at(Some(&shown), NOW + 10), None);
        assert_eq!(CustomStatus::shown_at(None, NOW), None);
    }
}
