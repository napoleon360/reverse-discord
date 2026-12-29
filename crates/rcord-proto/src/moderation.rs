use crate::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use crate::patch::nullable;
use crate::rest::User;
use serde::{Deserialize, Serialize};

pub const GUILD_BAN_ADD: &str = "GUILD_BAN_ADD";
pub const GUILD_BAN_REMOVE: &str = "GUILD_BAN_REMOVE";
pub const AUDIT_LOG_ENTRY_CREATE: &str = "AUDIT_LOG_ENTRY_CREATE";
pub const MESSAGE_DELETE_BULK: &str = "MESSAGE_DELETE_BULK";
pub const SESSIONS_REVOKED: &str = "SESSIONS_REVOKED";

pub const REASON_MAX_CHARS: usize = 512;
pub const BAN_DELETE_SECONDS_MAX: u32 = 604_800;
pub const TIMEOUT_MAX_SECS: i64 = 28 * 24 * 3600;
pub const AUDIT_LOG_DEFAULT_LIMIT: u32 = 50;
pub const AUDIT_LOG_MAX_LIMIT: u32 = 100;
pub const BULK_DELETE_MIN: usize = 2;
pub const BULK_DELETE_MAX: usize = 100;
pub const REPORT_LIST_MAX: i64 = 200;
pub const TIMEOUT_DURATIONS: [u32; 4] = [60, 600, 3_600, 86_400];
pub const TIMEOUT_MIN_SECS: u32 = 10;
pub const TIMEOUT_PRESETS: [u32; 6] = [60, 300, 600, 3_600, 86_400, 604_800];
pub const TIMED_OUT_CODE: i32 = 40035;
pub const TIMED_OUT: &str = "communication is disabled by a timeout";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModerationReason {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default)]
    pub delete_message_seconds: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildBan {
    pub guild_id: GuildId,
    pub user: User,
    pub moderator_id: Option<UserId>,
    pub reason: Option<String>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildBanEvent {
    pub guild_id: GuildId,
    pub user: User,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateMemberRequest {
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub communication_disabled_until: Option<Option<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateMemberNickRequest {
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub nick: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeoutRequest {
    #[serde(default)]
    pub duration_secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl TimeoutRequest {
    pub fn until(&self, now: i64) -> Result<Option<i64>, String> {
        match self.duration_secs {
            None | Some(0) => Ok(None),
            Some(duration)
                if duration >= TIMEOUT_MIN_SECS && i64::from(duration) <= TIMEOUT_MAX_SECS =>
            {
                Ok(Some(now.saturating_add(i64::from(duration))))
            }
            Some(_) => Err(format!(
                "duration_secs must be between {TIMEOUT_MIN_SECS} and {TIMEOUT_MAX_SECS} seconds, or 0 or null to lift the timeout"
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberTimeout {
    pub user_id: UserId,
    pub communication_disabled_until: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditActionType {
    GuildUpdate,
    ChannelCreate,
    ChannelUpdate,
    ChannelDelete,
    OverwriteCreate,
    OverwriteUpdate,
    OverwriteDelete,
    RoleCreate,
    RoleUpdate,
    RoleDelete,
    MemberKick,
    MemberBanAdd,
    MemberBanRemove,
    MemberTimeout,
    MemberRoleUpdate,
    MemberVoiceModerate,
    MessageDelete,
    MessageBulkDelete,
    SoundCreate,
    SoundDelete,
    EmojiCreate,
    EmojiDelete,
    AutomodRuleCreate,
    AutomodRuleUpdate,
    AutomodRuleDelete,
    AutomodBlockMessage,
    AutomodDeleteMessage,
    AutomodAlertReview,
    MemberMove,
    MemberServerMute,
    MemberServerDeafen,
    MemberDisconnect,
    ForumTagCreate,
    ForumTagUpdate,
    ForumTagDelete,
    ForumPostUpdate,
    BotAdd,
    WebhookCreate,
    WebhookDelete,
    AutomationCreate,
    AutomationUpdate,
    AutomationDelete,
    AutomationRun,
    StickerCreate,
    StickerUpdate,
    StickerDelete,
    MessageReactionsClear,
    MessageSensitiveUpdate,
    AdmissionUpdate,
    ApplicationApprove,
    ApplicationReject,
    VanityUpdate,
    GuideUpdate,
    BoostUpdate,
    PublicWebUpdate,
    InsightsUpdate,
    MemberNickUpdate,
    AutomodRaidLockdown,
    AutomodRaidLift,
    OnboardingUpdate,
    GuildTagUpdate,
    GuildTagDelete,
}

impl AuditActionType {
    pub const ALL: [Self; 62] = [
        Self::GuildUpdate,
        Self::ChannelCreate,
        Self::ChannelUpdate,
        Self::ChannelDelete,
        Self::OverwriteCreate,
        Self::OverwriteUpdate,
        Self::OverwriteDelete,
        Self::RoleCreate,
        Self::RoleUpdate,
        Self::RoleDelete,
        Self::MemberKick,
        Self::MemberBanAdd,
        Self::MemberBanRemove,
        Self::MemberTimeout,
        Self::MemberRoleUpdate,
        Self::MemberVoiceModerate,
        Self::MessageDelete,
        Self::MessageBulkDelete,
        Self::SoundCreate,
        Self::SoundDelete,
        Self::EmojiCreate,
        Self::EmojiDelete,
        Self::AutomodRuleCreate,
        Self::AutomodRuleUpdate,
        Self::AutomodRuleDelete,
        Self::AutomodBlockMessage,
        Self::AutomodDeleteMessage,
        Self::AutomodAlertReview,
        Self::MemberMove,
        Self::MemberServerMute,
        Self::MemberServerDeafen,
        Self::MemberDisconnect,
        Self::ForumTagCreate,
        Self::ForumTagUpdate,
        Self::ForumTagDelete,
        Self::ForumPostUpdate,
        Self::BotAdd,
        Self::WebhookCreate,
        Self::WebhookDelete,
        Self::AutomationCreate,
        Self::AutomationUpdate,
        Self::AutomationDelete,
        Self::AutomationRun,
        Self::StickerCreate,
        Self::StickerUpdate,
        Self::StickerDelete,
        Self::MessageReactionsClear,
        Self::MessageSensitiveUpdate,
        Self::AdmissionUpdate,
        Self::ApplicationApprove,
        Self::ApplicationReject,
        Self::VanityUpdate,
        Self::GuideUpdate,
        Self::BoostUpdate,
        Self::PublicWebUpdate,
        Self::InsightsUpdate,
        Self::MemberNickUpdate,
        Self::AutomodRaidLockdown,
        Self::AutomodRaidLift,
        Self::OnboardingUpdate,
        Self::GuildTagUpdate,
        Self::GuildTagDelete,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GuildUpdate => "guild_update",
            Self::ChannelCreate => "channel_create",
            Self::ChannelUpdate => "channel_update",
            Self::ChannelDelete => "channel_delete",
            Self::OverwriteCreate => "overwrite_create",
            Self::OverwriteUpdate => "overwrite_update",
            Self::OverwriteDelete => "overwrite_delete",
            Self::RoleCreate => "role_create",
            Self::RoleUpdate => "role_update",
            Self::RoleDelete => "role_delete",
            Self::MemberKick => "member_kick",
            Self::MemberBanAdd => "member_ban_add",
            Self::MemberBanRemove => "member_ban_remove",
            Self::MemberTimeout => "member_timeout",
            Self::MemberRoleUpdate => "member_role_update",
            Self::MemberVoiceModerate => "member_voice_moderate",
            Self::MessageDelete => "message_delete",
            Self::MessageBulkDelete => "message_bulk_delete",
            Self::SoundCreate => "sound_create",
            Self::SoundDelete => "sound_delete",
            Self::EmojiCreate => "emoji_create",
            Self::EmojiDelete => "emoji_delete",
            Self::AutomodRuleCreate => "automod_rule_create",
            Self::AutomodRuleUpdate => "automod_rule_update",
            Self::AutomodRuleDelete => "automod_rule_delete",
            Self::AutomodBlockMessage => "automod_block_message",
            Self::AutomodDeleteMessage => "automod_delete_message",
            Self::AutomodAlertReview => "automod_alert_review",
            Self::MemberMove => "member_move",
            Self::MemberServerMute => "member_server_mute",
            Self::MemberServerDeafen => "member_server_deafen",
            Self::MemberDisconnect => "member_disconnect",
            Self::ForumTagCreate => "forum_tag_create",
            Self::ForumTagUpdate => "forum_tag_update",
            Self::ForumTagDelete => "forum_tag_delete",
            Self::ForumPostUpdate => "forum_post_update",
            Self::BotAdd => "bot_add",
            Self::WebhookCreate => "webhook_create",
            Self::WebhookDelete => "webhook_delete",
            Self::AutomationCreate => "automation_create",
            Self::AutomationUpdate => "automation_update",
            Self::AutomationDelete => "automation_delete",
            Self::AutomationRun => "automation_run",
            Self::StickerCreate => "sticker_create",
            Self::StickerUpdate => "sticker_update",
            Self::StickerDelete => "sticker_delete",
            Self::MessageReactionsClear => "message_reactions_clear",
            Self::MessageSensitiveUpdate => "message_sensitive_update",
            Self::AdmissionUpdate => "admission_update",
            Self::ApplicationApprove => "application_approve",
            Self::ApplicationReject => "application_reject",
            Self::VanityUpdate => "vanity_update",
            Self::GuideUpdate => "guide_update",
            Self::BoostUpdate => "boost_update",
            Self::PublicWebUpdate => "public_web_update",
            Self::InsightsUpdate => "insights_update",
            Self::MemberNickUpdate => "member_nick_update",
            Self::AutomodRaidLockdown => "automod_raid_lockdown",
            Self::AutomodRaidLift => "automod_raid_lift",
            Self::OnboardingUpdate => "onboarding_update",
            Self::GuildTagUpdate => "guild_tag_update",
            Self::GuildTagDelete => "guild_tag_delete",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub actor_id: Option<UserId>,
    pub target_id: Option<Snowflake>,
    pub action_type: AuditActionType,
    pub changes: Option<serde_json::Value>,
    pub reason: Option<String>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditLogQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_type: Option<AuditActionType>,
    #[serde(default, alias = "user_id", skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<UserId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

impl AuditLogQuery {
    pub fn bounded_limit(&self) -> i64 {
        i64::from(
            self.limit
                .unwrap_or(AUDIT_LOG_DEFAULT_LIMIT)
                .clamp(1, AUDIT_LOG_MAX_LIMIT),
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AuditLogPage {
    pub entries: Vec<AuditLogEntry>,
    pub users: Vec<User>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    #[default]
    Open,
    Resolved,
    Dismissed,
}

impl ReportStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Resolved => "resolved",
            Self::Dismissed => "dismissed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "open" => Some(Self::Open),
            "resolved" => Some(Self::Resolved),
            "dismissed" => Some(Self::Dismissed),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateReportRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_user_id: Option<UserId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_message_id: Option<MessageId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateReportRequest {
    pub status: ReportStatus,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ReportStatus>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub id: Snowflake,
    pub guild_id: GuildId,
    pub reporter_id: Option<UserId>,
    pub target_user_id: Option<UserId>,
    pub target_message_id: Option<MessageId>,
    pub channel_id: Option<ChannelId>,
    pub message_content: Option<String>,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub message_spoiler: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub adult_room: bool,
    pub reason: String,
    pub status: ReportStatus,
    pub resolved_by: Option<UserId>,
    pub resolved_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkDeleteRequest {
    pub messages: Vec<MessageId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageDeleteBulkEvent {
    pub ids: Vec<MessageId>,
    pub channel_id: ChannelId,
    pub guild_id: GuildId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmMessageDeleteBulkEvent {
    pub ids: Vec<MessageId>,
    pub dm_id: ChannelId,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn audit_action_types_round_trip_through_their_names() {
        for kind in AuditActionType::ALL {
            assert_eq!(AuditActionType::parse(kind.as_str()), Some(kind));
            assert_eq!(
                serde_json::to_value(kind).expect("action json"),
                json!(kind.as_str())
            );
        }
        assert_eq!(AuditActionType::parse("member_explode"), None);
        let aliased: AuditLogQuery =
            serde_json::from_value(json!({ "user_id": "7", "after": "9" })).expect("user_id");
        assert_eq!(aliased.actor_id, Some(UserId::from_u64(7)));
        assert_eq!(aliased.after, Some(Snowflake::from_u64(9)));
        let query: AuditLogQuery =
            serde_json::from_value(json!({ "action_type": "member_ban_add", "actor_id": "7" }))
                .expect("audit query");
        assert_eq!(query.action_type, Some(AuditActionType::MemberBanAdd));
        assert_eq!(query.actor_id, Some(UserId::from_u64(7)));
        assert_eq!(query.bounded_limit(), i64::from(AUDIT_LOG_DEFAULT_LIMIT));
        let capped = AuditLogQuery {
            limit: Some(10_000),
            ..AuditLogQuery::default()
        };
        assert_eq!(capped.bounded_limit(), i64::from(AUDIT_LOG_MAX_LIMIT));
    }

    #[test]
    fn timeouts_distinguish_an_absent_field_from_a_lifted_one() {
        let absent: UpdateMemberRequest =
            serde_json::from_value(json!({ "reason": "calme" })).expect("absent");
        assert_eq!(absent.communication_disabled_until, None);
        let lifted: UpdateMemberRequest =
            serde_json::from_value(json!({ "communication_disabled_until": null }))
                .expect("lifted");
        assert_eq!(lifted.communication_disabled_until, Some(None));
        let set: UpdateMemberRequest =
            serde_json::from_value(json!({ "communication_disabled_until": 1_900_000_000 }))
                .expect("set");
        assert_eq!(set.communication_disabled_until, Some(Some(1_900_000_000)));
    }

    #[test]
    fn timeout_requests_take_a_free_duration_up_to_28_days_or_a_lift() {
        let lift: TimeoutRequest = serde_json::from_value(json!({})).expect("lift");
        assert_eq!(lift.until(1_000), Ok(None));
        let zero: TimeoutRequest =
            serde_json::from_value(json!({ "duration_secs": 0 })).expect("zero");
        assert_eq!(zero.until(1_000), Ok(None));
        let request = |duration: u32| TimeoutRequest {
            duration_secs: Some(duration),
            reason: None,
        };
        for duration in TIMEOUT_PRESETS.into_iter().chain([10, 15, 2_419_200]) {
            assert_eq!(
                request(duration).until(1_000),
                Ok(Some(1_000 + i64::from(duration)))
            );
        }
        assert!(TIMEOUT_DURATIONS
            .iter()
            .all(|duration| request(*duration).until(0).is_ok()));
        assert!(request(9).until(1_000).is_err());
        assert!(request(2_419_201).until(1_000).is_err());
        assert_eq!(i64::from(TIMEOUT_PRESETS[5]), 7 * 24 * 3600);
        let odd = TimeoutRequest {
            duration_secs: Some(300),
            reason: Some("trop long".into()),
        };
        assert_eq!(
            serde_json::to_value(&odd).expect("timeout json"),
            json!({ "duration_secs": 300, "reason": "trop long" })
        );
        assert_eq!(AuditActionType::ALL.len(), 62);
        assert_eq!(
            AuditActionType::parse("overwrite_create"),
            Some(AuditActionType::OverwriteCreate)
        );
        assert_eq!(
            AuditActionType::parse("message_reactions_clear"),
            Some(AuditActionType::MessageReactionsClear)
        );
        assert_eq!(
            AuditActionType::parse("automod_block_message"),
            Some(AuditActionType::AutomodBlockMessage)
        );
        assert_eq!(
            AuditActionType::parse("member_voice_moderate"),
            Some(AuditActionType::MemberVoiceModerate)
        );
    }

    #[test]
    fn moderation_payloads_have_stable_json_shapes() {
        let ban: BanRequest = serde_json::from_value(json!({})).expect("empty ban");
        assert_eq!(ban.delete_message_seconds, 0);
        assert_eq!(ban.reason, None);
        let report = Report {
            id: Snowflake::from_u64(1),
            guild_id: GuildId::from_u64(2),
            reporter_id: Some(UserId::from_u64(3)),
            target_user_id: Some(UserId::from_u64(4)),
            target_message_id: Some(MessageId::from_u64(5)),
            channel_id: Some(ChannelId::from_u64(6)),
            message_content: Some("spam".into()),
            message_spoiler: false,
            adult_room: false,
            reason: "publicité".into(),
            status: ReportStatus::Open,
            resolved_by: None,
            resolved_at: None,
            created_at: 1_700_000_000,
        };
        let wire = serde_json::to_value(&report).expect("report json");
        assert_eq!(wire["id"], "1");
        assert_eq!(wire["target_message_id"], "5");
        assert_eq!(wire["status"], "open");
        assert!(wire.get("message_spoiler").is_none());
        assert_eq!(
            serde_json::from_value::<Report>(wire).expect("report without the flag"),
            report
        );
        let veiled = Report {
            message_spoiler: true,
            ..report.clone()
        };
        let veiled_wire = serde_json::to_value(&veiled).expect("report json");
        assert_eq!(veiled_wire["message_spoiler"], true);
        assert_eq!(
            serde_json::from_value::<Report>(veiled_wire).expect("round trip"),
            veiled
        );
        assert_eq!(
            ReportStatus::parse("dismissed"),
            Some(ReportStatus::Dismissed)
        );
        let bulk = MessageDeleteBulkEvent {
            ids: vec![MessageId::from_u64(8), MessageId::from_u64(9)],
            channel_id: ChannelId::from_u64(6),
            guild_id: GuildId::from_u64(2),
        };
        assert_eq!(
            serde_json::to_value(&bulk).expect("bulk json"),
            json!({ "ids": ["8", "9"], "channel_id": "6", "guild_id": "2" })
        );
        let private = DmMessageDeleteBulkEvent {
            ids: vec![MessageId::from_u64(10)],
            dm_id: ChannelId::from_u64(11),
        };
        assert_eq!(
            serde_json::to_value(&private).expect("private bulk json"),
            json!({ "ids": ["10"], "dm_id": "11" })
        );
    }
}
