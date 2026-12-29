use crate::ai::{guarded_client, read_capped, resolved, AiError, Target};
use crate::api::instance_ai::validated_endpoint;
use rcord_proto::instance_ai::{cloud_model, AiEngine, AiPlace, AiPlaceReason, InstanceAiSettings};
use reqwest::Url;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

pub const PLACE_MAX_AGE: Duration = Duration::from_secs(600);
const SILENCE_MAX_AGE: Duration = Duration::from_secs(15);
const PROBE_TIMEOUT: Duration = Duration::from_millis(1_500);
const KNOWN_PATHS: [&str; 5] = [
    "/v1/chat/completions",
    "/api/chat",
    "/api/generate",
    "/v1",
    "/",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    Remote,
    Direct { loopback: bool },
    Silent,
}

impl Found {
    fn engine(self) -> AiEngine {
        let (place, place_reason) = match self {
            Self::Remote => (AiPlace::External, AiPlaceReason::Engine),
            Self::Direct { loopback: true } => (AiPlace::Machine, AiPlaceReason::Address),
            Self::Direct { loopback: false } => (AiPlace::Network, AiPlaceReason::Address),
            Self::Silent => (AiPlace::Unverified, AiPlaceReason::Silent),
        };
        AiEngine {
            place,
            place_reason,
        }
    }

    fn stays_for(self, max_age: Duration) -> Duration {
        match self {
            Self::Silent => max_age.min(SILENCE_MAX_AGE),
            Self::Remote | Self::Direct { .. } => max_age,
        }
    }
}

#[derive(Clone, Debug)]
struct Seen {
    endpoint: String,
    model: String,
    found: Found,
    at: Instant,
}

#[derive(Default)]
pub struct EngineWatch {
    seen: Mutex<Option<Seen>>,
}

impl EngineWatch {
    pub async fn look(&self, settings: &InstanceAiSettings, max_age: Duration) -> Option<AiEngine> {
        let (endpoint, model) = settings.endpoint.as_ref().zip(settings.model.as_ref())?;
        let known = |place_reason| {
            Some(AiEngine {
                place: AiPlace::External,
                place_reason,
            })
        };
        if settings.external {
            return known(AiPlaceReason::Declared);
        }
        if cloud_model(model) {
            return known(AiPlaceReason::ModelName);
        }
        let mut seen = self.seen.lock().await;
        let before = seen
            .as_ref()
            .filter(|seen| seen.endpoint == *endpoint && seen.model == *model)
            .cloned();
        if let Some(before) = &before {
            if before.at.elapsed() < before.found.stays_for(max_age) {
                return Some(before.found.engine());
            }
        }
        let asked = tokio::time::timeout(PROBE_TIMEOUT, ask(endpoint, model))
            .await
            .unwrap_or(Found::Silent);
        let found = match (before.map(|before| before.found), asked) {
            (Some(Found::Remote), Found::Silent) => Found::Remote,
            _ => asked,
        };
        *seen = Some(Seen {
            endpoint: endpoint.clone(),
            model: model.clone(),
            found,
            at: Instant::now(),
        });
        Some(found.engine())
    }
}

fn beside(url: &Url, path: &str) -> Url {
    let mut asked = url.clone();
    let current = asked.path().to_string();
    let base = KNOWN_PATHS
        .iter()
        .find_map(|known| current.strip_suffix(known))
        .unwrap_or(&current);
    asked.set_path(&format!("{}{path}", base.trim_end_matches('/')));
    asked
}

async fn answer(target: &Target, path: &str, body: Option<&Value>) -> Result<Reply, AiError> {
    let client = guarded_client(target, PROBE_TIMEOUT)?;
    let url = beside(&target.url, path);
    let request = match body {
        Some(body) => client.post(url).json(body),
        None => client.get(url),
    };
    let response = request.send().await.map_err(|_| AiError::Unreachable)?;
    let status = response.status();
    if !status.is_success() {
        return Ok(Reply {
            answered: !(status.is_server_error() || status.is_redirection()),
            body: None,
        });
    }
    let raw = read_capped(response, SHOW_MAX_BYTES).await?;
    Ok(Reply {
        answered: true,
        body: serde_json::from_slice(&raw).ok(),
    })
}

const SHOW_MAX_BYTES: usize = 8 * 1024 * 1024;

struct Reply {
    answered: bool,
    body: Option<Value>,
}

fn runs_elsewhere(shown: &Value) -> bool {
    ["remote_host", "remote_model"]
        .iter()
        .any(|field| shown[*field].as_str().is_some_and(|text| !text.is_empty()))
}

async fn ask(endpoint: &str, model: &str) -> Found {
    let Ok(endpoint) = validated_endpoint(endpoint) else {
        return Found::Silent;
    };
    let Ok(target) = resolved(&endpoint).await else {
        return Found::Silent;
    };
    let direct = Found::Direct {
        loopback: target
            .addresses
            .iter()
            .all(|address| address.ip().to_canonical().is_loopback()),
    };
    let body = json!({ "model": model });
    match answer(&target, "/api/show", Some(&body)).await {
        Ok(Reply {
            body: Some(shown), ..
        }) => {
            if runs_elsewhere(&shown) {
                Found::Remote
            } else {
                direct
            }
        }
        Ok(Reply { answered: true, .. }) => match answer(&target, "/api/version", None).await {
            Ok(Reply {
                body: Some(version),
                ..
            }) if version["version"].is_string() => Found::Silent,
            Ok(Reply { answered: true, .. }) => direct,
            _ => Found::Silent,
        },
        _ => Found::Silent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(endpoint: &str, model: &str) -> InstanceAiSettings {
        InstanceAiSettings {
            enabled: true,
            endpoint: Some(endpoint.into()),
            model: Some(model.into()),
            ..InstanceAiSettings::default()
        }
    }

    #[test]
    fn the_engine_is_asked_beside_its_chat_address() {
        for (endpoint, asked) in [
            ("http://10.0.0.2:11434/", "http://10.0.0.2:11434/api/show"),
            (
                "http://10.0.0.2:11434/v1/chat/completions",
                "http://10.0.0.2:11434/api/show",
            ),
            (
                "http://10.0.0.2/ollama/api/chat",
                "http://10.0.0.2/ollama/api/show",
            ),
            ("http://10.0.0.2/v1", "http://10.0.0.2/api/show"),
        ] {
            let url = Url::parse(endpoint).expect("url");
            assert_eq!(beside(&url, "/api/show").as_str(), asked);
        }
    }

    #[test]
    fn a_model_run_elsewhere_is_read_from_what_ollama_says() {
        assert!(runs_elsewhere(
            &json!({ "remote_host": "https://ollama.com:443" })
        ));
        assert!(runs_elsewhere(&json!({ "remote_model": "gpt-oss:120b" })));
        assert!(!runs_elsewhere(
            &json!({ "remote_host": "", "details": { "family": "llama" } })
        ));
    }

    #[tokio::test]
    async fn an_external_engine_is_known_without_being_called_and_silence_is_never_reassuring() {
        let watch = EngineWatch::default();
        let look = |settings: InstanceAiSettings| {
            let watch = &watch;
            async move { watch.look(&settings, PLACE_MAX_AGE).await }
        };
        assert_eq!(look(InstanceAiSettings::default()).await, None);
        let named = look(engine("http://127.0.0.1:9", "gpt-oss:120b-cloud"))
            .await
            .expect("named");
        assert_eq!(
            (named.place, named.place_reason),
            (AiPlace::External, AiPlaceReason::ModelName)
        );
        let declared = look(InstanceAiSettings {
            external: true,
            ..engine("http://127.0.0.1:9", "llama3.2")
        })
        .await
        .expect("declared");
        assert_eq!(declared.place_reason, AiPlaceReason::Declared);
        let silent = look(engine("http://127.0.0.1:9", "llama3.2"))
            .await
            .expect("silent");
        assert_eq!(silent.place, AiPlace::Unverified);
        let public = look(engine("http://8.8.8.8", "llama3.2"))
            .await
            .expect("public");
        assert_eq!(public.place, AiPlace::Unverified);
    }
}
