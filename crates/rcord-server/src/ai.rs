use crate::ai_place::Cleared;
use crate::api::instance_ai::{ask_ready, is_private_address, validated_endpoint};
use reqwest::dns::{Name, Resolve, Resolving};
use reqwest::{Client, Url};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tracing::info;

pub const AI_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
pub const AI_REQUEST_TIMEOUT: Duration = Duration::from_secs(25);
pub const AI_RESPONSE_MAX_BYTES: usize = 64 * 1024;
pub const AI_CONCURRENCY: usize = 1;
pub const AI_QUEUE_MAX: usize = 4;
const CHAT_PATH: &str = "/v1/chat/completions";
const USER_AGENT: &str = "rcord-instance-ai/1.0";
const TEMPERATURE: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldRule {
    Text { max_chars: usize },
    Choice(&'static [&'static str]),
    Flag,
    Share,
    Note,
}

fn shaped(rule: FieldRule, value: &Value) -> Option<String> {
    match rule {
        FieldRule::Text { max_chars } => {
            let cleaned = clean_text(value.as_str()?);
            (!cleaned.is_empty() && cleaned.chars().count() <= max_chars).then_some(cleaned)
        }
        FieldRule::Choice(options) => {
            let cleaned = clean_text(value.as_str()?);
            options.contains(&cleaned.as_str()).then_some(cleaned)
        }
        FieldRule::Flag => value.as_bool().map(|flag| flag.to_string()),
        FieldRule::Share => value
            .as_f64()
            .filter(|share| (0.0..=1.0).contains(share))
            .map(|share| format!("{:.0}", (share * 100.0 + 1e-9).floor())),
        FieldRule::Note => value.as_str().map(clean_text),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub rule: FieldRule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schema {
    pub name: &'static str,
    pub fields: &'static [Field],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AiError {
    #[error("the instance AI is not configured")]
    Disabled,
    #[error("the instance AI endpoint is not on the private network")]
    Endpoint,
    #[error("the instance AI waits for the agreement of the administrator")]
    Unconfirmed,
    #[error("the instance AI does not say where it runs")]
    Unverified,
    #[error("the instance AI queue is full")]
    Busy,
    #[error("the instance AI could not be reached")]
    Unreachable,
    #[error("the instance AI did not answer in time")]
    Timeout,
    #[error("the instance AI answered with an error status")]
    Status,
    #[error("the instance AI answer is too large")]
    TooLarge,
    #[error("the instance AI answer does not follow the expected format")]
    Malformed,
}

impl AiError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Endpoint => "endpoint",
            Self::Unconfirmed => "unconfirmed",
            Self::Unverified => "unverified",
            Self::Busy => "busy",
            Self::Unreachable => "unreachable",
            Self::Timeout => "timeout",
            Self::Status => "status",
            Self::TooLarge => "too_large",
            Self::Malformed => "malformed",
        }
    }

    pub const fn is_transient(self) -> bool {
        matches!(
            self,
            Self::Unconfirmed
                | Self::Unverified
                | Self::Busy
                | Self::Unreachable
                | Self::Timeout
                | Self::Status
        )
    }
}

fn clean_text(raw: &str) -> String {
    let mapped: String = raw
        .chars()
        .map(|c| if c.is_control() && c != '\n' { ' ' } else { c })
        .collect();
    mapped.trim().to_string()
}

impl Schema {
    pub fn json_schema(&self) -> Value {
        let mut properties = Map::new();
        for field in self.fields {
            let rule = match field.rule {
                FieldRule::Text { max_chars } => {
                    json!({ "type": "string", "minLength": 1, "maxLength": max_chars })
                }
                FieldRule::Choice(options) => json!({ "type": "string", "enum": options }),
                FieldRule::Flag => json!({ "type": "boolean" }),
                FieldRule::Share => json!({ "type": "number", "minimum": 0, "maximum": 1 }),
                FieldRule::Note => json!({ "type": "string" }),
            };
            properties.insert(field.name.to_string(), rule);
        }
        json!({
            "type": "object",
            "properties": properties,
            "required": self.fields.iter().map(|field| field.name).collect::<Vec<_>>(),
            "additionalProperties": false,
        })
    }

    pub fn validate(&self, raw: &str) -> Result<BTreeMap<&'static str, String>, AiError> {
        let trimmed = raw.trim();
        let unfenced = trimmed
            .strip_prefix("```json")
            .or_else(|| trimmed.strip_prefix("```"))
            .and_then(|inner| inner.strip_suffix("```"))
            .unwrap_or(trimmed)
            .trim();
        let parsed: Value = serde_json::from_str(unfenced).map_err(|_| AiError::Malformed)?;
        let object = parsed.as_object().ok_or(AiError::Malformed)?;
        if object.len() != self.fields.len() {
            return Err(AiError::Malformed);
        }
        let mut accepted = BTreeMap::new();
        for field in self.fields {
            let value = object.get(field.name).ok_or(AiError::Malformed)?;
            let kept = shaped(field.rule, value).ok_or(AiError::Malformed)?;
            accepted.insert(field.name, kept);
        }
        Ok(accepted)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiLimits {
    pub request_timeout: Duration,
    pub concurrency: usize,
    pub queue: usize,
}

impl Default for AiLimits {
    fn default() -> Self {
        Self {
            request_timeout: AI_REQUEST_TIMEOUT,
            concurrency: AI_CONCURRENCY,
            queue: AI_QUEUE_MAX,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiAnswer {
    pub fields: BTreeMap<&'static str, String>,
    pub model: String,
}

#[derive(Clone, Debug)]
pub struct AiPrompt<'a> {
    pub purpose: &'static str,
    pub system: &'a str,
    pub user: &'a str,
    pub schema: &'a Schema,
    pub max_tokens: u32,
}

pub struct AiClient {
    limits: AiLimits,
    permits: Arc<Semaphore>,
    inflight: AtomicUsize,
}

impl Default for AiClient {
    fn default() -> Self {
        Self::new(AiLimits::default())
    }
}

struct Inflight<'a>(&'a AtomicUsize);

impl Drop for Inflight<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

struct NoLookup;

impl Resolve for NoLookup {
    fn resolve(&self, _name: Name) -> Resolving {
        Box::pin(async {
            Err(Box::new(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "only addresses checked beforehand are reachable",
            )) as Box<dyn std::error::Error + Send + Sync>)
        })
    }
}

pub(crate) struct Target {
    pub(crate) url: Url,
    host: String,
    pub(crate) addresses: Vec<SocketAddr>,
}

pub(crate) fn guarded_client(target: &Target, timeout: Duration) -> Result<Client, AiError> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .referer(false)
        .connect_timeout(AI_CONNECT_TIMEOUT)
        .timeout(timeout)
        .pool_max_idle_per_host(0)
        .user_agent(USER_AGENT)
        .dns_resolver(Arc::new(NoLookup))
        .resolve_to_addrs(&target.host, &target.addresses)
        .build()
        .map_err(|_| AiError::Unreachable)
}

pub(crate) async fn resolved(endpoint: &str) -> Result<Target, AiError> {
    let mut url = Url::parse(endpoint).map_err(|_| AiError::Endpoint)?;
    if matches!(url.path(), "" | "/") {
        url.set_path(CHAT_PATH);
    }
    let raw_host = url.host_str().ok_or(AiError::Endpoint)?.to_string();
    let port = url.port_or_known_default().ok_or(AiError::Endpoint)?;
    let bare = raw_host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(&raw_host)
        .to_string();
    let addresses: Vec<SocketAddr> = match bare.parse::<IpAddr>() {
        Ok(address) => vec![SocketAddr::new(address, port)],
        Err(_) => tokio::time::timeout(
            AI_CONNECT_TIMEOUT,
            tokio::net::lookup_host((bare.as_str(), port)),
        )
        .await
        .map_err(|_| AiError::Timeout)?
        .map_err(|_| AiError::Unreachable)?
        .collect(),
    };
    if addresses.is_empty()
        || addresses
            .iter()
            .any(|address| !is_private_address(address.ip()))
    {
        return Err(AiError::Endpoint);
    }
    Ok(Target {
        url,
        host: bare,
        addresses,
    })
}

fn answer_text(body: &Value) -> Option<&str> {
    body.get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|first| first.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str)
        .or_else(|| {
            body.get("message")
                .and_then(|message| message.get("content"))
                .and_then(Value::as_str)
        })
        .or_else(|| body.get("response").and_then(Value::as_str))
}

pub(crate) async fn read_capped(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, AiError> {
    if response
        .content_length()
        .is_some_and(|length| length > max_bytes as u64)
    {
        return Err(AiError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if body.len() + chunk.len() > max_bytes {
            return Err(AiError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn transport(error: reqwest::Error) -> AiError {
    if error.is_timeout() {
        AiError::Timeout
    } else {
        AiError::Unreachable
    }
}

impl AiClient {
    pub fn new(limits: AiLimits) -> Self {
        Self {
            permits: Arc::new(Semaphore::new(limits.concurrency.max(1))),
            limits,
            inflight: AtomicUsize::new(0),
        }
    }

    pub fn limits(&self) -> AiLimits {
        self.limits
    }

    fn admit(&self) -> Option<Inflight<'_>> {
        let ceiling = self.limits.concurrency.max(1) + self.limits.queue;
        if self.inflight.fetch_add(1, Ordering::AcqRel) >= ceiling {
            self.inflight.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Inflight(&self.inflight))
    }

    pub async fn complete(
        &self,
        cleared: &Cleared,
        prompt: &AiPrompt<'_>,
    ) -> Result<AiAnswer, AiError> {
        self.complete_if(cleared, prompt, async { Ok(()) }).await
    }

    pub async fn complete_if(
        &self,
        cleared: &Cleared,
        prompt: &AiPrompt<'_>,
        still_allowed: impl Future<Output = Result<(), AiError>>,
    ) -> Result<AiAnswer, AiError> {
        let started = Instant::now();
        let outcome = self.attempt(cleared, prompt, still_allowed).await;
        info!(
            purpose = prompt.purpose,
            outcome = outcome
                .as_ref()
                .map_or_else(|error| error.as_str(), |_| "ok"),
            duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            prompt_bytes = prompt.user.len(),
            "instance AI call"
        );
        outcome
    }

    async fn attempt(
        &self,
        cleared: &Cleared,
        prompt: &AiPrompt<'_>,
        still_allowed: impl Future<Output = Result<(), AiError>>,
    ) -> Result<AiAnswer, AiError> {
        let settings = cleared.settings();
        if !ask_ready(settings) {
            return Err(AiError::Disabled);
        }
        let endpoint = settings
            .endpoint
            .as_deref()
            .and_then(|raw| validated_endpoint(raw).ok())
            .ok_or(AiError::Endpoint)?;
        let model = settings.model.clone().ok_or(AiError::Disabled)?;
        let _inflight = self.admit().ok_or(AiError::Busy)?;
        let _permit = self
            .permits
            .acquire()
            .await
            .map_err(|_| AiError::Unreachable)?;
        let target = resolved(&endpoint).await?;
        let client = guarded_client(&target, self.limits.request_timeout)?;
        let body = json!({
            "model": model,
            "stream": false,
            "temperature": TEMPERATURE,
            "max_tokens": prompt.max_tokens,
            "messages": [
                { "role": "system", "content": prompt.system },
                { "role": "user", "content": prompt.user },
            ],
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": prompt.schema.name,
                    "strict": true,
                    "schema": prompt.schema.json_schema(),
                },
            },
        });
        still_allowed.await?;
        let response = client
            .post(target.url)
            .json(&body)
            .send()
            .await
            .map_err(transport)?;
        if !response.status().is_success() {
            return Err(AiError::Status);
        }
        let raw = read_capped(response, AI_RESPONSE_MAX_BYTES).await?;
        let parsed: Value = serde_json::from_slice(&raw).map_err(|_| AiError::Malformed)?;
        let text = answer_text(&parsed).ok_or(AiError::Malformed)?;
        let fields = prompt.schema.validate(text)?;
        Ok(AiAnswer { fields, model })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::instance_ai::InstanceAiSettings;

    const VERDICT: Schema = Schema {
        name: "verdict",
        fields: &[
            Field {
                name: "label",
                rule: FieldRule::Choice(&["ok", "flag"]),
            },
            Field {
                name: "reason",
                rule: FieldRule::Text { max_chars: 20 },
            },
        ],
    };

    #[test]
    fn answers_must_match_the_schema_exactly() {
        let accepted = VERDICT
            .validate("```json\n{\"label\": \"flag\", \"reason\": \"  insulte\\u0007 \"}\n```")
            .expect("valid");
        assert_eq!(accepted["label"], "flag");
        assert_eq!(accepted["reason"], "insulte");
        for refused in [
            "flag",
            "[]",
            "{\"label\": \"flag\"}",
            "{\"label\": \"flag\", \"reason\": \"x\", \"admin\": true}",
            "{\"label\": \"maybe\", \"reason\": \"x\"}",
            "{\"label\": \"ok\", \"reason\": \"\"}",
            "{\"label\": \"ok\", \"reason\": 3}",
            "{\"label\": \"ok\", \"reason\": \"bien trop long pour la limite\"}",
            "Voici: {\"label\": \"ok\", \"reason\": \"x\"}",
        ] {
            assert_eq!(
                VERDICT.validate(refused),
                Err(AiError::Malformed),
                "{refused}"
            );
        }
        let schema = VERDICT.json_schema();
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(schema["required"], json!(["label", "reason"]));
        assert_eq!(schema["properties"]["reason"]["maxLength"], 20);
    }

    #[test]
    fn a_verdict_takes_a_flag_a_share_and_a_free_note() {
        const JUDGED: Schema = Schema {
            name: "judged",
            fields: &[
                Field {
                    name: "matched",
                    rule: FieldRule::Flag,
                },
                Field {
                    name: "confidence",
                    rule: FieldRule::Share,
                },
                Field {
                    name: "reason",
                    rule: FieldRule::Note,
                },
            ],
        };
        let read = |matched: Value, confidence: Value, reason: Value| {
            JUDGED.validate(
                &json!({ "matched": matched, "confidence": confidence, "reason": reason })
                    .to_string(),
            )
        };
        let accepted = read(json!(true), json!(0.859), json!("")).expect("valid");
        assert_eq!(accepted["matched"], "true");
        assert_eq!(accepted["confidence"], "85", "a share is never rounded up");
        assert_eq!(accepted["reason"], "");
        assert_eq!(
            read(json!(false), json!(1), json!("x")).expect("whole")["confidence"],
            "100"
        );
        assert!(read(json!("true"), json!(0.9), json!("")).is_err());
        assert!(read(json!(true), json!("0.9"), json!("")).is_err());
        assert!(read(json!(true), json!(1.01), json!("")).is_err());
        assert!(read(json!(true), json!(-0.1), json!("")).is_err());
        assert!(read(json!(true), json!(0.9), json!(null)).is_err());
    }

    #[test]
    fn engine_answers_are_read_from_every_known_shape() {
        assert_eq!(
            answer_text(&json!({ "choices": [{ "message": { "content": "a" } }] })),
            Some("a")
        );
        assert_eq!(
            answer_text(&json!({ "message": { "content": "b" } })),
            Some("b")
        );
        assert_eq!(answer_text(&json!({ "response": "c" })), Some("c"));
        assert_eq!(answer_text(&json!({ "choices": [] })), None);
        assert!(AiError::Timeout.is_transient());
        assert!(!AiError::Malformed.is_transient());
    }

    #[tokio::test]
    async fn public_or_unconfigured_engines_are_never_called() {
        let client = AiClient::default();
        let prompt = AiPrompt {
            purpose: "test",
            system: "s",
            user: "u",
            schema: &VERDICT,
            max_tokens: 10,
        };
        let off = Cleared::unchecked(InstanceAiSettings::default());
        assert_eq!(client.complete(&off, &prompt).await, Err(AiError::Disabled));
        let public = Cleared::unchecked(InstanceAiSettings {
            enabled: true,
            endpoint: Some("http://8.8.8.8:11434".into()),
            model: Some("llama3.2".into()),
            ..InstanceAiSettings::default()
        });
        assert_eq!(
            client.complete(&public, &prompt).await,
            Err(AiError::Endpoint)
        );
        assert!(resolved("http://127.0.0.1:11434")
            .await
            .is_ok_and(|target| target.url.path() == CHAT_PATH));
        assert!(resolved("http://10.0.0.2:8080/api/chat")
            .await
            .is_ok_and(|target| target.url.path() == "/api/chat"));
    }

    #[test]
    fn calls_beyond_the_running_slots_and_the_queue_are_refused() {
        let client = AiClient::new(AiLimits {
            request_timeout: Duration::from_millis(200),
            concurrency: 1,
            queue: 1,
        });
        let first = client.admit().expect("running");
        let second = client.admit().expect("queued");
        assert!(client.admit().is_none());
        drop(first);
        let third = client.admit().expect("room again");
        drop((second, third));
        assert_eq!(client.inflight.load(Ordering::Acquire), 0);
        assert_eq!(client.limits().queue, 1);
    }
}
