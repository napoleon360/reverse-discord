use crate::ids::UserId;
use crate::patch::nullable;
use crate::rest::{Guild, User};
use serde::{Deserialize, Serialize};

pub const DEFAULT_MAX_FILE_BYTES: i64 = 10 * 1024 * 1024;
pub const MAX_FILE_BYTES_FLOOR: i64 = 1024;
pub const MAX_FILE_BYTES_CEILING: i64 = 500 * 1024 * 1024;
pub const DEFAULT_PENDING_UPLOAD_RETENTION_HOURS: i64 = 24;
pub const PENDING_UPLOAD_RETENTION_MAX_HOURS: i64 = 720;
pub const RETENTION_MAX_DAYS: i64 = 3_650;
pub const PRIVACY_POLICY_MAX_CHARS: usize = 20_000;
pub const GUILDS_PER_USER_CEILING: i64 = 10_000;
pub const DEFAULT_MAX_GUILDS_PER_USER: i64 = 200;
pub const ADMIN_USER_LIST_DEFAULT: u32 = 50;
pub const ADMIN_USER_LIST_MAX: u32 = 200;
pub const AVATAR_MAX_BYTES: usize = 8 * 1024 * 1024;
pub const AVATAR_MAX_EDGE: u32 = 256;
pub const DELETED_USER_NAME: &str = "Utilisateur supprimé";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistrationMode {
    #[default]
    Open,
    InviteOnly,
    Closed,
}

impl RegistrationMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InviteOnly => "invite_only",
            Self::Closed => "closed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "open" => Some(Self::Open),
            "invite_only" => Some(Self::InviteOnly),
            "closed" => Some(Self::Closed),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceSettings {
    pub registration_mode: RegistrationMode,
    pub default_storage_quota_bytes: Option<i64>,
    pub max_file_bytes: i64,
    pub max_guilds_per_user: Option<i64>,
    pub pending_upload_retention_hours: i64,
    #[serde(default)]
    pub message_retention_days: Option<i64>,
    #[serde(default)]
    pub attachment_retention_days: Option<i64>,
    #[serde(default)]
    pub audit_log_retention_days: Option<i64>,
    #[serde(default)]
    pub instance_storage_quota_bytes: Option<i64>,
    #[serde(default = "link_previews_by_default")]
    pub link_previews_enabled: bool,
}

const fn link_previews_by_default() -> bool {
    true
}

impl Default for InstanceSettings {
    fn default() -> Self {
        Self {
            registration_mode: RegistrationMode::Open,
            default_storage_quota_bytes: None,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            max_guilds_per_user: Some(DEFAULT_MAX_GUILDS_PER_USER),
            pending_upload_retention_hours: DEFAULT_PENDING_UPLOAD_RETENTION_HOURS,
            message_retention_days: None,
            attachment_retention_days: None,
            audit_log_retention_days: None,
            instance_storage_quota_bytes: None,
            link_previews_enabled: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceSettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration_mode: Option<RegistrationMode>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub default_storage_quota_bytes: Option<Option<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_file_bytes: Option<i64>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_guilds_per_user: Option<Option<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_upload_retention_hours: Option<i64>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub message_retention_days: Option<Option<i64>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub attachment_retention_days: Option<Option<i64>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub audit_log_retention_days: Option<Option<i64>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub instance_storage_quota_bytes: Option<Option<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_previews_enabled: Option<bool>,
}

impl InstanceSettingsPatch {
    pub fn is_empty(&self) -> bool {
        self.registration_mode.is_none()
            && self.default_storage_quota_bytes.is_none()
            && self.max_file_bytes.is_none()
            && self.max_guilds_per_user.is_none()
            && self.pending_upload_retention_hours.is_none()
            && self.message_retention_days.is_none()
            && self.attachment_retention_days.is_none()
            && self.audit_log_retention_days.is_none()
            && self.instance_storage_quota_bytes.is_none()
            && self.link_previews_enabled.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceInfo {
    pub registration_mode: RegistrationMode,
    pub max_file_bytes: i64,
    #[serde(default)]
    pub registration_locked: bool,
    #[serde(default)]
    pub password_min_chars: usize,
    #[serde(default)]
    pub email_enabled: bool,
    #[serde(default)]
    pub passkeys_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webauthn_rp_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webauthn_origin: Option<String>,
    #[serde(default)]
    pub username_cooldown_days: u32,
    #[serde(default)]
    pub qr_login_enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyNotice {
    pub policy: String,
    pub updated_at: Option<i64>,
    pub message_retention_days: Option<i64>,
    pub attachment_retention_days: Option<i64>,
    pub audit_log_retention_days: Option<i64>,
    pub pending_upload_retention_hours: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyPolicyUpdate {
    pub policy: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceInvite {
    pub code: String,
    pub created_by: Option<UserId>,
    pub max_uses: Option<i64>,
    pub uses: i64,
    pub expires_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateInstanceInviteRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_uses: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl_secs: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminOverview {
    pub users: i64,
    pub disabled_users: i64,
    pub deleted_users: i64,
    pub admins: i64,
    pub guilds: i64,
    pub channels: i64,
    pub messages: i64,
    pub attachments: i64,
    pub attachment_bytes: i64,
    pub database_bytes: i64,
    pub files_on_disk_bytes: u64,
    pub memory_rss_bytes: Option<u64>,
    pub uptime_secs: u64,
    pub online_users: usize,
    pub voice_sessions: usize,
    pub open_reports: i64,
    pub registration_mode: RegistrationMode,
    pub version: String,
    #[serde(default)]
    pub registration_locked: bool,
    #[serde(default)]
    pub admin_allowlist: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminUser {
    pub user: User,
    pub is_instance_admin: bool,
    pub is_disabled: bool,
    pub deleted: bool,
    pub storage_used_bytes: i64,
    pub storage_quota_bytes: Option<i64>,
    pub guilds_owned: i64,
    pub active_sessions: i64,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminUserQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u32>,
}

impl AdminUserQuery {
    pub fn bounded_limit(&self) -> i64 {
        i64::from(
            self.limit
                .unwrap_or(ADMIN_USER_LIST_DEFAULT)
                .clamp(1, ADMIN_USER_LIST_MAX),
        )
    }

    pub fn bounded_offset(&self) -> i64 {
        i64::from(self.offset.unwrap_or_default())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminUserPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_disabled: Option<bool>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub storage_quota_bytes: Option<Option<i64>>,
}

impl AdminUserPatch {
    pub fn is_empty(&self) -> bool {
        self.is_disabled.is_none() && self.storage_quota_bytes.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminPasswordReset {
    pub new_password: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevokedSessions {
    pub revoked_sessions: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminGuild {
    pub guild: Guild,
    pub owner: Option<User>,
    pub members: i64,
    pub channels: i64,
    pub messages: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupReport {
    pub directory: String,
    pub database_bytes: u64,
    pub files: u64,
    pub archive_bytes: u64,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgeReport {
    pub expired_sessions: u64,
    pub orphan_uploads: u64,
    pub stray_files: u64,
    #[serde(default)]
    pub expired_messages: u64,
    #[serde(default)]
    pub expired_attachments: u64,
    #[serde(default)]
    pub expired_audit_entries: u64,
    #[serde(default)]
    pub expired_link_previews: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub user: User,
    pub is_instance_admin: bool,
    pub storage_used_bytes: i64,
    pub storage_quota_bytes: Option<i64>,
    pub max_file_bytes: i64,
    #[serde(default)]
    pub totp_enabled: bool,
    #[serde(default)]
    pub backup_codes_outdated: bool,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub email_verified: bool,
    #[serde(default)]
    pub pending_email: Option<String>,
    #[serde(default)]
    pub username_changed_at: Option<i64>,
    #[serde(default)]
    pub username_available_at: Option<i64>,
    #[serde(default)]
    pub passkey_count: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangePasswordRequest {
    #[serde(default)]
    pub current_password: String,
    pub new_password: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteAccountRequest {
    #[serde(default)]
    pub password: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn registration_modes_use_snake_case_names() {
        for mode in [
            RegistrationMode::Open,
            RegistrationMode::InviteOnly,
            RegistrationMode::Closed,
        ] {
            assert_eq!(RegistrationMode::parse(mode.as_str()), Some(mode));
            assert_eq!(
                serde_json::to_value(mode).expect("mode json"),
                json!(mode.as_str())
            );
        }
        assert_eq!(RegistrationMode::parse("public"), None);
        assert_eq!(InstanceSettings::default().max_file_bytes, 10_485_760);
        assert_eq!(InstanceSettings::default().max_guilds_per_user, Some(200));
    }

    #[test]
    fn settings_patches_tell_unchanged_from_cleared() {
        let patch: InstanceSettingsPatch = serde_json::from_value(json!({
            "registration_mode": "invite_only",
            "default_storage_quota_bytes": null,
            "max_guilds_per_user": 3
        }))
        .expect("settings patch");
        assert_eq!(patch.registration_mode, Some(RegistrationMode::InviteOnly));
        assert_eq!(patch.default_storage_quota_bytes, Some(None));
        assert_eq!(patch.max_guilds_per_user, Some(Some(3)));
        assert_eq!(patch.max_file_bytes, None);
        assert!(!patch.is_empty());
        assert!(InstanceSettingsPatch::default().is_empty());
        let user_patch: AdminUserPatch =
            serde_json::from_value(json!({ "storage_quota_bytes": 1024 })).expect("user patch");
        assert_eq!(user_patch.storage_quota_bytes, Some(Some(1024)));
        assert!(!user_patch.is_empty());
        let query = AdminUserQuery {
            limit: Some(0),
            ..AdminUserQuery::default()
        };
        assert_eq!(query.bounded_limit(), 1);
    }

    #[test]
    fn retention_settings_default_to_unlimited_and_accept_null() {
        let defaults = InstanceSettings::default();
        assert_eq!(defaults.message_retention_days, None);
        assert_eq!(defaults.attachment_retention_days, None);
        assert_eq!(defaults.audit_log_retention_days, None);
        let legacy: InstanceSettings = serde_json::from_value(json!({
            "registration_mode": "open",
            "default_storage_quota_bytes": null,
            "max_file_bytes": 10_485_760,
            "max_guilds_per_user": 200,
            "pending_upload_retention_hours": 24
        }))
        .expect("settings written before the retention fields");
        assert_eq!(legacy, defaults);
        let patch: InstanceSettingsPatch = serde_json::from_value(json!({
            "message_retention_days": 365,
            "attachment_retention_days": null
        }))
        .expect("retention patch");
        assert_eq!(patch.message_retention_days, Some(Some(365)));
        assert_eq!(patch.attachment_retention_days, Some(None));
        assert_eq!(patch.audit_log_retention_days, None);
        assert!(!patch.is_empty());
        assert_eq!(
            serde_json::to_value(patch).expect("patch json"),
            json!({ "message_retention_days": 365, "attachment_retention_days": null })
        );
        assert_eq!(RETENTION_MAX_DAYS, 3_650);
    }

    #[test]
    fn privacy_notices_and_purge_reports_have_stable_json_shapes() {
        let notice = PrivacyNotice {
            policy: "Texte".into(),
            updated_at: Some(1_700_000_000),
            message_retention_days: Some(365),
            attachment_retention_days: None,
            audit_log_retention_days: Some(30),
            pending_upload_retention_hours: 24,
        };
        assert_eq!(
            serde_json::to_value(&notice).expect("notice json"),
            json!({
                "policy": "Texte",
                "updated_at": 1_700_000_000,
                "message_retention_days": 365,
                "attachment_retention_days": null,
                "audit_log_retention_days": 30,
                "pending_upload_retention_hours": 24
            })
        );
        let update: PrivacyPolicyUpdate =
            serde_json::from_value(json!({ "policy": "Nouveau texte" })).expect("update");
        assert_eq!(update.policy, "Nouveau texte");
        let earlier: PurgeReport = serde_json::from_value(json!({
            "expired_sessions": 2,
            "orphan_uploads": 1,
            "stray_files": 0
        }))
        .expect("report written before the retention counters");
        assert_eq!(earlier.expired_messages, 0);
        assert_eq!(earlier.expired_attachments, 0);
        assert_eq!(earlier.expired_audit_entries, 0);
        assert_eq!(PRIVACY_POLICY_MAX_CHARS, 20_000);
    }
}
