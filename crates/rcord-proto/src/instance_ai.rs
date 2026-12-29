use crate::patch::nullable;
use crate::summaries::{
    bounded, SUMMARY_BURST_DEFAULT, SUMMARY_BURST_MAX, SUMMARY_BURST_MIN,
    SUMMARY_RETENTION_DEFAULT_DAYS, SUMMARY_RETENTION_MAX_DAYS, SUMMARY_RETENTION_MIN_DAYS,
    SUMMARY_WINDOW_DEFAULT_MINUTES, SUMMARY_WINDOW_MAX_MINUTES, SUMMARY_WINDOW_MIN_MINUTES,
};
use serde::{Deserialize, Serialize};

pub const AI_MODEL_MAX_CHARS: usize = 64;
pub const AI_ENDPOINT_MAX_CHARS: usize = 300;
pub const AI_EXTERNAL_CODE: i32 = 40189;
pub const AI_EXTERNAL: &str =
    "this AI engine sends what it reads to an external service: confirm_external is required";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiPlace {
    Machine,
    Network,
    External,
    Unverified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiPlaceReason {
    Address,
    Declared,
    ModelName,
    Engine,
    Silent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiEngine {
    pub place: AiPlace,
    pub place_reason: AiPlaceReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiPause {
    AwaitingAdmin,
    Unverified,
}

impl AiEngine {
    pub fn is_external(&self) -> bool {
        self.place == AiPlace::External
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceStatus {
    pub version: String,
    pub uptime_secs: u64,
    pub ask_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_pause: Option<AiPause>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialAi {
    pub enabled: bool,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<AiPlace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_pause: Option<AiPause>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberSince {
    pub joined_at: i64,
}

const fn default_window() -> u32 {
    SUMMARY_WINDOW_DEFAULT_MINUTES
}

const fn default_burst() -> u32 {
    SUMMARY_BURST_DEFAULT
}

const fn default_retention() -> u32 {
    SUMMARY_RETENTION_DEFAULT_DAYS
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceAiSettings {
    pub enabled: bool,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default = "default_window")]
    pub summary_window_minutes: u32,
    #[serde(default = "default_burst")]
    pub summary_burst_messages: u32,
    #[serde(default = "default_retention")]
    pub summary_retention_days: u32,
    #[serde(default)]
    pub automod: bool,
    #[serde(default)]
    pub external: bool,
    #[serde(default)]
    pub external_confirmed: bool,
    #[serde(default)]
    pub external_epoch: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_service: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceAiView {
    #[serde(flatten)]
    pub settings: InstanceAiSettings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<AiEngine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_pause: Option<AiPause>,
}

impl Default for InstanceAiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: None,
            model: None,
            summary_window_minutes: SUMMARY_WINDOW_DEFAULT_MINUTES,
            summary_burst_messages: SUMMARY_BURST_DEFAULT,
            summary_retention_days: SUMMARY_RETENTION_DEFAULT_DAYS,
            automod: false,
            external: false,
            external_confirmed: false,
            external_epoch: 0,
            external_service: None,
        }
    }
}

impl InstanceAiSettings {
    pub fn same_engine(&self, other: &Self) -> bool {
        self.endpoint == other.endpoint
            && self.model == other.model
            && self.external == other.external
    }

    pub fn agreed_to(&self, engine: &AiEngine) -> bool {
        self.external_confirmed && self.external_service == engine.service
    }

    pub fn tuning_is_valid(&self) -> bool {
        bounded(
            self.summary_window_minutes,
            SUMMARY_WINDOW_MIN_MINUTES,
            SUMMARY_WINDOW_MAX_MINUTES,
        ) && bounded(
            self.summary_burst_messages,
            SUMMARY_BURST_MIN,
            SUMMARY_BURST_MAX,
        ) && bounded(
            self.summary_retention_days,
            SUMMARY_RETENTION_MIN_DAYS,
            SUMMARY_RETENTION_MAX_DAYS,
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceAiPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub endpoint: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub model: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_window_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_burst_messages: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_retention_days: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automod: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<bool>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirm_external: bool,
}

impl InstanceAiPatch {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none()
            && self.endpoint.is_none()
            && self.model.is_none()
            && self.summary_window_minutes.is_none()
            && self.summary_burst_messages.is_none()
            && self.summary_retention_days.is_none()
            && self.automod.is_none()
            && self.external.is_none()
            && !self.confirm_external
    }

    pub fn apply_to(&self, current: &InstanceAiSettings) -> InstanceAiSettings {
        InstanceAiSettings {
            enabled: self.enabled.unwrap_or(current.enabled),
            endpoint: self
                .endpoint
                .clone()
                .unwrap_or_else(|| current.endpoint.clone()),
            model: self.model.clone().unwrap_or_else(|| current.model.clone()),
            summary_window_minutes: self
                .summary_window_minutes
                .unwrap_or(current.summary_window_minutes),
            summary_burst_messages: self
                .summary_burst_messages
                .unwrap_or(current.summary_burst_messages),
            summary_retention_days: self
                .summary_retention_days
                .unwrap_or(current.summary_retention_days),
            automod: self.automod.unwrap_or(current.automod),
            external: self.external.unwrap_or(current.external),
            external_confirmed: current.external_confirmed,
            external_epoch: current.external_epoch,
            external_service: current.external_service.clone(),
        }
    }
}

pub fn cloud_model(model: &str) -> bool {
    model.trim().rsplit_once(':').is_some_and(|(_, tag)| {
        let tag = tag.to_ascii_lowercase();
        tag == "cloud" || (!tag.contains('/') && tag.ends_with("-cloud"))
    })
}

pub fn validated_model(raw: &str) -> Option<String> {
    let model = raw.trim();
    let allowed = model
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/'));
    (!model.is_empty() && model.chars().count() <= AI_MODEL_MAX_CHARS && allowed)
        .then(|| model.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_ai_hook_is_off_by_default_and_patches_merge_field_by_field() {
        let settings = InstanceAiSettings::default();
        assert!(!settings.enabled);
        assert_eq!(settings.endpoint, None);
        let patch: InstanceAiPatch = serde_json::from_value(
            json!({ "enabled": true, "endpoint": "http://192.168.1.20:11434", "model": "llama3.2" }),
        )
        .expect("patch");
        let merged = patch.apply_to(&settings);
        assert!(merged.enabled);
        assert_eq!(
            merged.endpoint.as_deref(),
            Some("http://192.168.1.20:11434")
        );
        let cleared: InstanceAiPatch =
            serde_json::from_value(json!({ "endpoint": null })).expect("clear");
        assert_eq!(cleared.apply_to(&merged).endpoint, None);
        assert!(InstanceAiPatch::default().is_empty());
        assert_eq!(merged.summary_burst_messages, SUMMARY_BURST_DEFAULT);
        assert!(merged.tuning_is_valid());
        let tuned: InstanceAiPatch = serde_json::from_value(
            json!({ "summary_window_minutes": 5, "summary_retention_days": 7 }),
        )
        .expect("tuning");
        assert!(!tuned.is_empty());
        let refused = tuned.apply_to(&merged);
        assert_eq!(refused.summary_retention_days, 7);
        assert!(!refused.tuning_is_valid());
        let legacy: InstanceAiSettings =
            serde_json::from_value(json!({ "enabled": false })).expect("legacy");
        assert_eq!(legacy, InstanceAiSettings::default());
    }

    #[test]
    fn a_cloud_model_is_known_by_its_tag() {
        for cloud in [
            "gpt-oss:120b-cloud",
            "gpt-oss:cloud",
            " Qwen3-Coder:480B-Cloud ",
        ] {
            assert!(cloud_model(cloud), "{cloud}");
        }
        for local in [
            "llama3.2:3b",
            "cloud",
            "team/cloud-guard:8b",
            "host:1/x-cloud",
        ] {
            assert!(!cloud_model(local), "{local}");
        }
    }

    #[test]
    fn automod_and_the_external_mark_stay_off_until_asked() {
        let off = InstanceAiSettings::default();
        assert!(!off.automod && !off.external && !off.external_confirmed);
        let patch: InstanceAiPatch =
            serde_json::from_value(json!({ "automod": true, "external": true })).expect("patch");
        assert!(!patch.is_empty());
        let next = patch.apply_to(&off);
        assert!(next.automod && next.external);
        assert!(!next.external_confirmed, "a mark is no agreement");
        assert!(!next.same_engine(&off));
        let view = serde_json::to_value(InstanceAiView {
            settings: next,
            engine: Some(AiEngine {
                service: None,
                place: AiPlace::External,
                place_reason: AiPlaceReason::Declared,
            }),
            ai_pause: Some(AiPause::AwaitingAdmin),
        })
        .expect("view");
        assert_eq!(view["ai_pause"], "awaiting_admin");
        assert_eq!(view["automod"], true);
        assert_eq!(view["engine"]["place"], "external");
    }

    #[test]
    fn models_are_bounded() {
        assert_eq!(validated_model(" llama3.2:3b "), Some("llama3.2:3b".into()));
        assert_eq!(validated_model("qwen/qwen2.5"), Some("qwen/qwen2.5".into()));
        assert_eq!(validated_model(""), None);
        assert_eq!(validated_model("bad model"), None);
        assert_eq!(validated_model(&"m".repeat(65)), None);
    }
}
