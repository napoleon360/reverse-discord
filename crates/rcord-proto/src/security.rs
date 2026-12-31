use crate::bookmark::BookmarkId;
use crate::gateway::PresenceStatus;
use crate::ids::{AttachmentId, ChannelId, GuildId, MessageId, SessionId, UserId};
use crate::interaction::AppMessage;
use crate::poll::AnswerId;
use crate::preferences::UserSettings;
use crate::reminder::ReminderId;
use crate::rest::User;
use serde::{Deserialize, Serialize};

pub const MFA_REQUIRED: &str = "mfa_required";
pub const MFA_INVALID: &str = "mfa_invalid";
pub const MFA_REQUIRED_CODE: i32 = 40011;
pub const MFA_INVALID_CODE: i32 = 40012;
pub const TOTP_DIGITS: u32 = 6;
pub const TOTP_PERIOD_SECS: u64 = 30;
pub const TOTP_ISSUER: &str = "rcord";
pub const BACKUP_CODE_COUNT: usize = 8;
pub const EXPORT_FORMAT: &str = "rcord-export";
pub const EXPORT_VERSION: u32 = 1;
pub const DESKTOP_AGENT_MARKER: &str = "rcord-desktop";
pub const DESKTOP_DEVICE_NAME: &str = "rcord Desktop";

const BROWSERS: [(&str, &str); 12] = [
    ("Edg/", "Edge"),
    ("EdgA/", "Edge"),
    ("EdgiOS/", "Edge"),
    ("OPR/", "Opera"),
    ("Opera", "Opera"),
    ("Firefox/", "Firefox"),
    ("FxiOS/", "Firefox"),
    ("SamsungBrowser/", "Samsung Internet"),
    ("Chromium/", "Chromium"),
    ("CriOS/", "Chrome"),
    ("Chrome/", "Chrome"),
    ("Safari/", "Safari"),
];

const SYSTEMS: [(&str, &str); 9] = [
    ("Windows", "Windows"),
    ("iPhone", "iOS"),
    ("iPod", "iOS"),
    ("iPad", "iPadOS"),
    ("Android", "Android"),
    ("CrOS", "ChromeOS"),
    ("Macintosh", "macOS"),
    ("Mac OS X", "macOS"),
    ("Linux", "Linux"),
];

fn first_match(agent: &str, table: &[(&str, &'static str)]) -> Option<&'static str> {
    table
        .iter()
        .find(|(marker, _)| agent.contains(marker))
        .map(|(_, name)| *name)
}

pub fn describe_device(user_agent: Option<&str>) -> Option<String> {
    let agent = user_agent
        .map(str::trim)
        .filter(|agent| !agent.is_empty())?;
    let client = if agent.contains(DESKTOP_AGENT_MARKER) {
        Some(DESKTOP_DEVICE_NAME)
    } else if agent.starts_with("rcord-cli") {
        Some("rcord CLI")
    } else {
        first_match(agent, &BROWSERS)
    };
    let parts: Vec<&str> = [client, first_match(agent, &SYSTEMS)]
        .into_iter()
        .flatten()
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: SessionId,
    pub user_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    pub ip_addr: Option<String>,
    pub created_at: i64,
    pub last_seen_at: i64,
    pub expires_at: i64,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpSetupRequest {
    pub password: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpSetup {
    pub secret: String,
    pub uri: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpEnableRequest {
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpEnabled {
    pub backup_codes: Vec<String>,
    pub revoked_sessions: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpDisableRequest {
    #[serde(default)]
    pub password: String,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpStatus {
    pub totp_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpBackupCodesRequest {
    #[serde(default)]
    pub password: String,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotpBackupCodes {
    pub backup_codes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedAccount {
    pub created_at: String,
    pub is_instance_admin: bool,
    pub totp_enabled: bool,
    pub storage_used_bytes: i64,
    pub storage_quota_bytes: Option<i64>,
    #[serde(default)]
    pub presence_status: PresenceStatus,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub email_verified_at: Option<i64>,
    #[serde(default)]
    pub pending_email: Option<String>,
    #[serde(default)]
    pub username_changed_at: Option<i64>,
    #[serde(default)]
    pub passkeys: Vec<ExportedPasskey>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedPasskey {
    pub label: String,
    pub algorithm: i64,
    pub transports: Vec<String>,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedGuild {
    pub id: GuildId,
    pub name: String,
    pub owner: bool,
    pub nick: Option<String>,
    pub joined_at: String,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub accent_color: Option<u32>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_profile: Option<crate::profile::GuildMemberProfile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedRelationship {
    pub user_id: UserId,
    pub username: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedMessage {
    pub id: MessageId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub channel_name: String,
    pub content: String,
    pub reply_to: Option<MessageId>,
    pub edited: bool,
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub spoiler: bool,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<Box<AppMessage>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedDmMessage {
    pub id: MessageId,
    pub dm_id: ChannelId,
    pub content: String,
    pub reply_to: Option<MessageId>,
    pub edited: bool,
    pub pinned: bool,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<Box<AppMessage>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedAttachment {
    pub id: AttachmentId,
    pub message_id: Option<MessageId>,
    pub dm_message_id: Option<MessageId>,
    pub filename: String,
    pub content_type: Option<String>,
    pub size_bytes: i64,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub spoiler: bool,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedBookmark {
    pub id: BookmarkId,
    pub message_id: MessageId,
    pub direct: bool,
    pub attachment_id: Option<AttachmentId>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedPollVote {
    pub message_id: MessageId,
    pub answer_ids: Vec<AnswerId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedNote {
    pub target_id: UserId,
    pub username: String,
    pub note: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedCloseFriend {
    pub user_id: UserId,
    pub username: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedGifFavorite {
    pub key: String,
    #[serde(default)]
    pub attachment_id: Option<crate::ids::AttachmentId>,
    #[serde(default)]
    pub media_url: Option<String>,
    pub title: String,
    pub added_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedReminder {
    pub id: ReminderId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    pub message_id: MessageId,
    #[serde(default)]
    pub note: Option<String>,
    pub remind_at: i64,
    pub fired: bool,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DataExport {
    pub format: String,
    pub version: u32,
    pub generated_at: i64,
    pub profile: User,
    pub account: ExportedAccount,
    pub guilds: Vec<ExportedGuild>,
    pub relationships: Vec<ExportedRelationship>,
    pub messages: Vec<ExportedMessage>,
    pub dm_messages: Vec<ExportedDmMessage>,
    pub attachments: Vec<ExportedAttachment>,
    pub sessions: Vec<SessionInfo>,
    #[serde(default)]
    pub settings: UserSettings,
    #[serde(default)]
    pub bookmarks: Vec<ExportedBookmark>,
    #[serde(default)]
    pub poll_votes: Vec<ExportedPollVote>,
    #[serde(default)]
    pub notes: Vec<ExportedNote>,
    #[serde(default)]
    pub close_friends: Vec<ExportedCloseFriend>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub online_alerts: Vec<ExportedCloseFriend>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored_users: Vec<ExportedCloseFriend>,
    #[serde(default)]
    pub gif_favorites: Vec<ExportedGifFavorite>,
    #[serde(default)]
    pub reminders: Vec<ExportedReminder>,
    #[serde(default)]
    pub keybinds: Vec<crate::voice_pro::Keybind>,
    #[serde(default)]
    pub showcase: crate::full_profile::ProfileDetails,
    #[serde(default)]
    pub connections: Vec<crate::connections::UserConnection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub onboarding_answers: Vec<ExportedOnboardingAnswers>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub library_gifs: Vec<ExportedLibraryGif>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scheduled_messages: Vec<ExportedScheduledMessage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chess_exercises: Vec<ExportedChessExercise>,
    #[serde(default, skip_serializing_if = "ExportedMarketplace::is_empty")]
    pub marketplace: ExportedMarketplace,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety: Option<ExportedSafety>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guild_applications: Vec<crate::admission::ExportedApplication>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guide_progress: Vec<crate::guide::ExportedGuideTask>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guild_boosts: Vec<crate::boosts::ExportedBoost>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_names: Vec<crate::ids::GuildId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invite_waits: Vec<crate::insights::ExportedInviteWait>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authorized_applications: Vec<crate::oauth::ExportedAuthorizedApp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub personal_applications: Vec<crate::personal_apps::ExportedPersonalApplication>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedSafety {
    pub settings: crate::safety::SafetySettings,
    pub family_links: Vec<crate::safety::FamilyLink>,
    pub shared_with_parents: Vec<crate::safety::FamilyOverview>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedMarketplace {
    #[serde(default)]
    pub mods: Vec<ExportedMod>,
    #[serde(default)]
    pub ratings: Vec<ExportedModRating>,
    #[serde(default)]
    pub reports: Vec<ExportedModReport>,
    #[serde(default)]
    pub installs: Vec<ExportedModInstall>,
}

impl ExportedMarketplace {
    pub fn is_empty(&self) -> bool {
        self.mods.is_empty()
            && self.ratings.is_empty()
            && self.reports.is_empty()
            && self.installs.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedMod {
    pub id: crate::ids::Snowflake,
    pub manifest_id: String,
    pub name: String,
    pub class: String,
    pub status: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedModRating {
    pub mod_id: crate::ids::Snowflake,
    pub stars: u8,
    pub review: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedModReport {
    pub mod_id: crate::ids::Snowflake,
    pub reason: String,
    pub status: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedModInstall {
    pub mod_id: crate::ids::Snowflake,
    pub version_id: crate::ids::Snowflake,
    pub installed_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedChessExercise {
    pub result_id: crate::ids::Snowflake,
    pub ply: u32,
    pub fen: String,
    pub played_san: String,
    pub class: crate::chess_review::MoveClass,
    pub attempts: u32,
    pub successes: u32,
    pub streak: u32,
    pub due_at: i64,
    #[serde(default)]
    pub last_attempt_at: Option<i64>,
    pub dismissed: bool,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedScheduledMessage {
    pub id: crate::scheduled::ScheduledMessageId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    pub content: String,
    #[serde(default)]
    pub attachment_names: Vec<String>,
    #[serde(default)]
    pub reply_to: Option<MessageId>,
    pub silent: bool,
    pub send_at: i64,
    pub status: crate::scheduled::ScheduledStatus,
    #[serde(default)]
    pub failure: Option<crate::scheduled::ScheduledFailure>,
    #[serde(default)]
    pub message_id: Option<MessageId>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedOnboardingAnswers {
    pub guild_id: GuildId,
    pub option_ids: Vec<String>,
    pub completed_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedLibraryGif {
    pub id: crate::ids::Snowflake,
    pub title: String,
    pub tags: Vec<String>,
    pub content_type: String,
    pub size_bytes: i64,
    pub created_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn devices_name_the_desktop_app_before_its_embedded_edge_engine() {
        let desktop = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0 rcord-desktop/1.0.0";
        assert_eq!(
            describe_device(Some(desktop)).as_deref(),
            Some("rcord Desktop · Windows")
        );
        let edge = desktop.trim_end_matches(" rcord-desktop/1.0.0");
        assert_eq!(
            describe_device(Some(edge)).as_deref(),
            Some("Edge · Windows")
        );
        assert_eq!(
            describe_device(Some(
                "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0"
            ))
            .as_deref(),
            Some("Firefox · Linux")
        );
        assert_eq!(
            describe_device(Some("Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1")).as_deref(),
            Some("Safari · iOS")
        );
        assert_eq!(
            describe_device(Some("rcord-cli/1.0")).as_deref(),
            Some("rcord CLI")
        );
        assert_eq!(describe_device(Some("   ")), None);
        assert_eq!(describe_device(Some("curl/8.4")), None);
        assert_eq!(describe_device(None), None);
    }

    #[test]
    fn session_and_totp_bodies_have_stable_json_shapes() {
        let session = SessionInfo {
            id: SessionId::from_u64(42),
            user_agent: Some("Mozilla/5.0".into()),
            device: None,
            ip_addr: Some("203.0.113.0/24".into()),
            created_at: 10,
            last_seen_at: 20,
            expires_at: 30,
            current: true,
        };
        assert_eq!(
            serde_json::to_value(&session).expect("session"),
            json!({
                "id": "42",
                "user_agent": "Mozilla/5.0",
                "ip_addr": "203.0.113.0/24",
                "created_at": 10,
                "last_seen_at": 20,
                "expires_at": 30,
                "current": true
            })
        );
        let enabled = TotpEnabled {
            backup_codes: vec!["abcd-efgh-ijkl-mnop".into()],
            revoked_sessions: 2,
            device_token: None,
        };
        assert_eq!(
            serde_json::to_value(&enabled).expect("enabled"),
            json!({ "backup_codes": ["abcd-efgh-ijkl-mnop"], "revoked_sessions": 2 })
        );
        let disable: TotpDisableRequest =
            serde_json::from_value(json!({ "password": "p", "code": "123456" }))
                .expect("disable body");
        assert_eq!(disable.code, "123456");
        assert_eq!(
            serde_json::to_value(TotpStatus {
                totp_enabled: false,
                device_token: None,
            })
            .expect("status"),
            json!({ "totp_enabled": false })
        );
        assert_eq!(
            serde_json::to_value(TotpStatus {
                totp_enabled: false,
                device_token: Some("a".repeat(64)),
            })
            .expect("status with a renewed device")["device_token"],
            "a".repeat(64)
        );
    }

    #[test]
    fn exported_messages_write_identifiers_as_strings() {
        let message = ExportedMessage {
            id: MessageId::from_u64(7),
            guild_id: GuildId::from_u64(1),
            channel_id: ChannelId::from_u64(2),
            channel_name: "general".into(),
            content: "bonjour".into(),
            reply_to: None,
            edited: false,
            pinned: true,
            spoiler: false,
            created_at: "2026-11-12 03:00:00".into(),
            app: None,
        };
        let value = serde_json::to_value(&message).expect("message");
        assert_eq!(value["id"], "7");
        assert_eq!(value["guild_id"], "1");
        assert_eq!(value["reply_to"], serde_json::Value::Null);
        assert!(value.get("spoiler").is_none());
        assert!(value.get("app").is_none());
        assert_eq!(
            serde_json::to_value(ExportedMessage {
                spoiler: true,
                ..message
            })
            .expect("message")["spoiler"],
            true
        );
        let attachment = ExportedAttachment {
            id: AttachmentId::from_u64(9),
            message_id: Some(MessageId::from_u64(7)),
            dm_message_id: None,
            filename: "plan.png".into(),
            content_type: Some("image/png".into()),
            size_bytes: 12,
            spoiler: false,
            created_at: "2026-11-12 03:00:00".into(),
        };
        let value = serde_json::to_value(&attachment).expect("attachment");
        assert_eq!(value["message_id"], "7");
        assert_eq!(value["dm_message_id"], serde_json::Value::Null);
        assert!(value.get("spoiler").is_none());
        assert_eq!(
            serde_json::to_value(ExportedAttachment {
                spoiler: true,
                ..attachment
            })
            .expect("attachment")["spoiler"],
            true
        );
    }
}
