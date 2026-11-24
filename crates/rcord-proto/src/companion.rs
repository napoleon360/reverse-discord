use crate::patch::nullable;
use serde::{Deserialize, Serialize};

pub const ECHO_NAME: &str = "Echo";
pub const ASK_QUESTION_MAX_CHARS: usize = 1000;
pub const ASK_ANSWER_MAX_CHARS: usize = 2000;
pub const ASK_PER_MINUTE: u32 = 5;
pub const ASK_TIMEOUT_SECS: u64 = 15;
pub const ASK_RESPONSE_MAX_BYTES: usize = 64 * 1024;
pub const COMPANION_MODEL_MAX_CHARS: usize = 64;
pub const COMPANION_ENDPOINT_MAX_CHARS: usize = 300;
pub const ASK_UPSTREAM_FAILED: &str = "the local AI engine did not answer";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionStatus {
    pub version: String,
    pub uptime_secs: u64,
    pub ask_enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberSince {
    pub joined_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskRequest {
    pub question: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskAnswer {
    pub answer: String,
    pub model: String,
    pub truncated: bool,
    pub local: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionAiSettings {
    pub enabled: bool,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionAiPatch {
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
}

impl CompanionAiPatch {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none() && self.endpoint.is_none() && self.model.is_none()
    }

    pub fn apply_to(&self, current: &CompanionAiSettings) -> CompanionAiSettings {
        CompanionAiSettings {
            enabled: self.enabled.unwrap_or(current.enabled),
            endpoint: self
                .endpoint
                .clone()
                .unwrap_or_else(|| current.endpoint.clone()),
            model: self.model.clone().unwrap_or_else(|| current.model.clone()),
        }
    }
}

pub fn validated_model(raw: &str) -> Option<String> {
    let model = raw.trim();
    let allowed = model
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/'));
    (!model.is_empty() && model.chars().count() <= COMPANION_MODEL_MAX_CHARS && allowed)
        .then(|| model.to_string())
}

pub fn bounded_question(raw: &str) -> Option<String> {
    let question = raw.trim();
    let printable = question
        .chars()
        .all(|c| !c.is_control() || matches!(c, '\n' | '\t'));
    (!question.is_empty() && question.chars().count() <= ASK_QUESTION_MAX_CHARS && printable)
        .then(|| question.to_string())
}

pub fn clipped_answer(raw: &str) -> (String, bool) {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let count = cleaned.chars().count();
    if count <= ASK_ANSWER_MAX_CHARS {
        (cleaned, false)
    } else {
        (cleaned.chars().take(ASK_ANSWER_MAX_CHARS).collect(), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_ai_hook_is_off_by_default_and_patches_merge_field_by_field() {
        let settings = CompanionAiSettings::default();
        assert!(!settings.enabled);
        assert_eq!(settings.endpoint, None);
        let patch: CompanionAiPatch = serde_json::from_value(
            json!({ "enabled": true, "endpoint": "http://192.168.1.20:11434", "model": "llama3.2" }),
        )
        .expect("patch");
        let merged = patch.apply_to(&settings);
        assert!(merged.enabled);
        assert_eq!(
            merged.endpoint.as_deref(),
            Some("http://192.168.1.20:11434")
        );
        let cleared: CompanionAiPatch =
            serde_json::from_value(json!({ "endpoint": null })).expect("clear");
        assert_eq!(cleared.apply_to(&merged).endpoint, None);
        assert!(CompanionAiPatch::default().is_empty());
    }

    #[test]
    fn questions_models_and_answers_are_bounded() {
        assert_eq!(validated_model(" llama3.2:3b "), Some("llama3.2:3b".into()));
        assert_eq!(validated_model("qwen/qwen2.5"), Some("qwen/qwen2.5".into()));
        assert_eq!(validated_model(""), None);
        assert_eq!(validated_model("bad model"), None);
        assert_eq!(validated_model(&"m".repeat(65)), None);
        assert_eq!(bounded_question("  Bonjour ?  "), Some("Bonjour ?".into()));
        assert_eq!(bounded_question(&"q".repeat(1001)), None);
        assert!(bounded_question(&"q".repeat(1000)).is_some());
        assert_eq!(bounded_question("a\u{7}b"), None);
        assert_eq!(bounded_question("   "), None);
        let (short, cut) = clipped_answer("  réponse\u{1b}[31m  ");
        assert_eq!((short.as_str(), cut), ("réponse[31m", false));
        let (long, cut) = clipped_answer(&"é".repeat(2500));
        assert_eq!((long.chars().count(), cut), (2000, true));
    }
}
