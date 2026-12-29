use crate::ai::{guarded_client, read_capped, resolved, AiError, Target};
use crate::api::instance_ai::{ask_ready, validated_endpoint};
use rcord_proto::instance_ai::{
    cloud_model, AiEngine, AiPause, AiPlace, AiPlaceReason, InstanceAiSettings,
};
use reqwest::Url;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_secs(60);
const KEPT: Duration = Duration::from_secs(600);
const SILENCE: Duration = Duration::from_secs(15);
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const GLANCE: Duration = Duration::from_millis(1_500);
const SAVING: Duration = Duration::from_secs(5);
const KNOWN_PATHS: [&str; 5] = [
    "/v1/chat/completions",
    "/api/chat",
    "/api/generate",
    "/v1",
    "/",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    fresh: Duration,
    patience: Duration,
    kept: Duration,
}

impl Look {
    pub const PAGE: Self = Self {
        fresh: FRESH,
        patience: GLANCE,
        kept: KEPT,
    };
    pub const POSTING: Self = Self {
        fresh: FRESH,
        patience: GLANCE,
        kept: Duration::ZERO,
    };
    pub const WORK: Self = Self {
        fresh: FRESH,
        patience: PROBE_TIMEOUT,
        kept: KEPT,
    };
    pub const AGAIN: Self = Self {
        fresh: Duration::from_secs(120),
        patience: GLANCE,
        kept: KEPT,
    };
    const AHEAD: Self = Self {
        fresh: Duration::from_secs(30),
        patience: PROBE_TIMEOUT,
        kept: KEPT,
    };
    pub const ADMIN: Self = Self {
        fresh: Duration::ZERO,
        patience: GLANCE,
        kept: KEPT,
    };
    pub const SAVING: Self = Self {
        fresh: Duration::ZERO,
        patience: SAVING,
        kept: Duration::ZERO,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Off,
    Paused(AiPause),
    Ready,
}

impl Standing {
    pub fn of(settings: &InstanceAiSettings, engine: Option<&AiEngine>) -> Self {
        if !ask_ready(settings) {
            return Self::Off;
        }
        let Some(engine) = engine else {
            return Self::Paused(AiPause::Unverified);
        };
        match engine.place {
            AiPlace::Machine | AiPlace::Network => Self::Ready,
            AiPlace::External if settings.agreed_to(engine) => Self::Ready,
            AiPlace::External => Self::Paused(AiPause::AwaitingAdmin),
            AiPlace::Unverified => Self::Paused(AiPause::Unverified),
        }
    }

    pub const fn pause(self) -> Option<AiPause> {
        match self {
            Self::Paused(pause) => Some(pause),
            Self::Off | Self::Ready => None,
        }
    }

    pub const fn offered(self) -> bool {
        matches!(self, Self::Ready | Self::Paused(AiPause::Unverified))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleared(InstanceAiSettings);

impl Cleared {
    pub fn of(settings: &InstanceAiSettings, engine: Option<&AiEngine>) -> Result<Self, AiError> {
        match Standing::of(settings, engine) {
            Standing::Ready => Ok(Self(settings.clone())),
            Standing::Off => Err(AiError::Disabled),
            Standing::Paused(AiPause::AwaitingAdmin) => Err(AiError::Unconfirmed),
            Standing::Paused(AiPause::Unverified) => Err(AiError::Unverified),
        }
    }

    pub fn settings(&self) -> &InstanceAiSettings {
        &self.0
    }

    #[cfg(test)]
    pub(crate) fn unchecked(settings: InstanceAiSettings) -> Self {
        Self(settings)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Found {
    Remote(Option<String>),
    Direct { loopback: bool },
    Silent,
}

impl Found {
    fn engine(self) -> AiEngine {
        let (place, place_reason, service) = match self {
            Self::Remote(service) => (AiPlace::External, AiPlaceReason::Engine, service),
            Self::Direct { loopback: true } => (AiPlace::Machine, AiPlaceReason::Address, None),
            Self::Direct { loopback: false } => (AiPlace::Network, AiPlaceReason::Address, None),
            Self::Silent => (AiPlace::Unverified, AiPlaceReason::Silent, None),
        };
        AiEngine {
            place,
            place_reason,
            service,
        }
    }
}

#[derive(Clone, Debug)]
struct Seen {
    endpoint: String,
    model: String,
    said: Option<(Found, Instant)>,
    silent: Option<(Instant, Duration)>,
}

impl Seen {
    fn is_of(&self, endpoint: &str, model: &str) -> bool {
        self.endpoint == endpoint && self.model == model
    }

    fn fresh(&self, look: Look) -> Option<Found> {
        self.said
            .as_ref()
            .filter(|(_, at)| at.elapsed() < look.fresh)
            .map(|(found, _)| found.clone())
    }

    fn without_answer(&self, look: Look) -> Found {
        match &self.said {
            Some((Found::Remote(service), _)) => Found::Remote(service.clone()),
            Some((found, at)) if at.elapsed() < look.kept => found.clone(),
            _ => Found::Silent,
        }
    }

    fn just_silent(&self, look: Look) -> bool {
        self.silent.is_some_and(|(at, patience)| {
            at.elapsed() < SILENCE.min(look.fresh) && patience >= look.patience
        })
    }
}

#[derive(Clone, Default)]
pub struct EngineWatch {
    seen: Arc<Mutex<Option<Seen>>>,
    asking: Arc<tokio::sync::Mutex<()>>,
}

impl EngineWatch {
    fn seen(&self) -> MutexGuard<'_, Option<Seen>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn known(&self, endpoint: &str, model: &str, look: Look) -> Option<Found> {
        let seen = self.seen();
        let seen = seen.as_ref().filter(|seen| seen.is_of(endpoint, model))?;
        seen.fresh(look)
            .or_else(|| seen.just_silent(look).then(|| seen.without_answer(look)))
    }

    fn note(&self, endpoint: &str, model: &str, answer: Found, look: Look) -> Found {
        let mut held = self.seen();
        let now = Instant::now();
        let before = held.take().filter(|seen| seen.is_of(endpoint, model));
        let mut next = before.unwrap_or_else(|| Seen {
            endpoint: endpoint.to_string(),
            model: model.to_string(),
            said: None,
            silent: None,
        });
        if answer == Found::Silent {
            next.silent = Some((now, look.patience));
        } else {
            next.said = Some((answer.clone(), now));
            next.silent = None;
        }
        let told = if answer == Found::Silent {
            next.without_answer(look)
        } else {
            answer
        };
        *held = Some(next);
        told
    }

    async fn asked(self, endpoint: String, model: String, look: Look) -> Found {
        let _asking = if look.fresh.is_zero() {
            None
        } else {
            Some(self.asking.lock().await)
        };
        if let Some(found) = self.known(&endpoint, &model, look) {
            return found;
        }
        let answer = tokio::time::timeout(PROBE_TIMEOUT, ask(&endpoint, &model))
            .await
            .unwrap_or(Found::Silent);
        let patient = Look {
            patience: PROBE_TIMEOUT,
            ..look
        };
        self.note(&endpoint, &model, answer, patient)
    }

    fn ask_ahead(&self, endpoint: &str, model: &str) {
        let ages = self
            .seen()
            .as_ref()
            .filter(|seen| seen.is_of(endpoint, model))
            .is_some_and(|seen| seen.said.is_some() && seen.fresh(Look::AHEAD).is_none());
        if ages && self.asking.try_lock().is_ok() {
            tokio::spawn(
                self.clone()
                    .asked(endpoint.to_string(), model.to_string(), Look::AHEAD),
            );
        }
    }

    pub async fn look(&self, settings: &InstanceAiSettings, look: Look) -> Option<AiEngine> {
        let (endpoint, model) = settings.endpoint.as_ref().zip(settings.model.as_ref())?;
        let known = |place_reason| {
            Some(AiEngine {
                place: AiPlace::External,
                place_reason,
                service: None,
            })
        };
        if settings.external {
            return known(AiPlaceReason::Declared);
        }
        if cloud_model(model) {
            return known(AiPlaceReason::ModelName);
        }
        if let Some(found) = self.known(endpoint, model, look) {
            self.ask_ahead(endpoint, model);
            return Some(found.engine());
        }
        let asking = tokio::spawn(self.clone().asked(endpoint.clone(), model.clone(), look));
        let found = match tokio::time::timeout(look.patience, asking).await {
            Ok(Ok(found)) => found,
            _ => self.note(endpoint, model, Found::Silent, look),
        };
        Some(found.engine())
    }

    pub async fn standing(&self, settings: &InstanceAiSettings, look: Look) -> Standing {
        if !ask_ready(settings) {
            return Standing::Off;
        }
        Standing::of(settings, self.look(settings, look).await.as_ref())
    }

    pub async fn clear(
        &self,
        settings: &InstanceAiSettings,
        look: Look,
    ) -> Result<Cleared, AiError> {
        if !ask_ready(settings) {
            return Err(AiError::Disabled);
        }
        Cleared::of(settings, self.look(settings, look).await.as_ref())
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
const SERVICE_MAX_CHARS: usize = 200;

struct Reply {
    answered: bool,
    body: Option<Value>,
}

fn without_credentials(host: &str) -> String {
    let (scheme, rest) = host.split_once("://").unwrap_or(("", host));
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let bare = authority.rsplit('@').next().unwrap_or_default();
    let separator = if scheme.is_empty() { "" } else { "://" };
    format!("{scheme}{separator}{bare}{tail}")
}

fn elsewhere(shown: &Value) -> Option<Found> {
    let said = |field: &str| {
        shown[field]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let service = said("remote_host");
    (service.is_some() || said("remote_model").is_some()).then(|| {
        Found::Remote(service.map(|host| {
            without_credentials(host)
                .chars()
                .filter(|letter| !letter.is_control())
                .take(SERVICE_MAX_CHARS)
                .collect::<String>()
                .to_lowercase()
        }))
    })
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
        }) => elsewhere(&shown).unwrap_or(direct),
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
        assert_eq!(
            elsewhere(&json!({ "remote_host": " https://Ollama.com:443 " })),
            Some(Found::Remote(Some("https://ollama.com:443".into())))
        );
        for (said, kept) in [
            (
                "https://moi:secret@ia.example:443/v1",
                "https://ia.example:443/v1",
            ),
            ("moi:se@cret@ia.example", "ia.example"),
            ("https://ia.example/a@b", "https://ia.example/a@b"),
        ] {
            assert_eq!(
                elsewhere(&json!({ "remote_host": said })),
                Some(Found::Remote(Some(kept.into()))),
                "no password is kept nor shown"
            );
        }
        assert_eq!(
            elsewhere(&json!({ "remote_model": "gpt-oss:120b" })),
            Some(Found::Remote(None))
        );
        assert_eq!(
            elsewhere(&json!({ "remote_host": "", "details": { "family": "llama" } })),
            None
        );
    }

    #[tokio::test]
    async fn an_external_engine_is_known_without_being_called_and_silence_is_never_reassuring() {
        let watch = EngineWatch::default();
        let look = |settings: InstanceAiSettings| {
            let watch = &watch;
            async move { watch.look(&settings, Look::PAGE).await }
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

    #[test]
    fn only_a_checked_and_accepted_engine_is_cleared() {
        let at = |place| {
            Some(AiEngine {
                place,
                place_reason: AiPlaceReason::Address,
                service: None,
            })
        };
        let mut settings = engine("http://127.0.0.1:9", "llama3.2");
        for place in [AiPlace::Machine, AiPlace::Network] {
            assert_eq!(Standing::of(&settings, at(place).as_ref()), Standing::Ready);
            assert!(Cleared::of(&settings, at(place).as_ref()).is_ok());
        }
        assert_eq!(
            Cleared::of(&settings, at(AiPlace::External).as_ref()),
            Err(AiError::Unconfirmed)
        );
        let named = |service: &str| {
            Some(AiEngine {
                place: AiPlace::External,
                place_reason: AiPlaceReason::Engine,
                service: Some(service.into()),
            })
        };
        let accepted = InstanceAiSettings {
            external_confirmed: true,
            external_service: Some("https://ollama.com:443".into()),
            ..settings.clone()
        };
        assert!(Cleared::of(&accepted, named("https://ollama.com:443").as_ref()).is_ok());
        for other in [named("https://autre.example"), at(AiPlace::External)] {
            assert_eq!(
                Cleared::of(&accepted, other.as_ref()),
                Err(AiError::Unconfirmed),
                "the agreement is for one service"
            );
        }
        for unknown in [None, at(AiPlace::Unverified)] {
            assert_eq!(
                Cleared::of(&settings, unknown.as_ref()),
                Err(AiError::Unverified),
                "an unknown engine is never taken for a local one"
            );
        }
        settings.external_confirmed = true;
        assert!(Cleared::of(&settings, at(AiPlace::External).as_ref()).is_ok());
        assert_eq!(
            Cleared::of(&settings, at(AiPlace::Unverified).as_ref()),
            Err(AiError::Unverified)
        );
        settings.enabled = false;
        assert_eq!(
            Standing::of(&settings, at(AiPlace::Machine).as_ref()),
            Standing::Off
        );
        assert_eq!(
            Cleared::of(&settings, at(AiPlace::Machine).as_ref()),
            Err(AiError::Disabled)
        );
    }

    #[test]
    fn a_silent_engine_keeps_its_last_checked_place_for_a_while_and_only_its_own() {
        let watch = EngineWatch::default();
        let (endpoint, model) = ("http://127.0.0.1:9", "llama3.2");
        let direct = Found::Direct { loopback: true };
        assert_eq!(
            watch.note(endpoint, model, Found::Silent, Look::WORK),
            Found::Silent
        );
        assert_eq!(
            watch.known(endpoint, model, Look::POSTING),
            Some(Found::Silent)
        );
        watch.note(endpoint, model, direct.clone(), Look::PAGE);
        assert_eq!(
            watch.known(endpoint, model, Look::POSTING),
            Some(direct.clone())
        );
        assert_eq!(watch.known(endpoint, model, Look::SAVING), None);
        assert_eq!(watch.known(endpoint, "autre", Look::PAGE), None);
        assert_eq!(
            watch.note(endpoint, model, Found::Silent, Look::WORK),
            direct.clone(),
            "a busy engine keeps its place"
        );
        let aged = |by: Duration| {
            let mut seen = watch.seen();
            let seen = seen.as_mut().expect("seen");
            let at = Instant::now().checked_sub(by).expect("a past moment");
            seen.said = seen.said.take().map(|(found, _)| (found, at));
        };
        aged(FRESH);
        assert_eq!(watch.known(endpoint, model, Look::WORK), Some(direct));
        assert_eq!(
            watch.known(endpoint, model, Look::POSTING),
            Some(Found::Silent),
            "a message never waits for an engine that does not answer"
        );
        aged(KEPT);
        assert_eq!(
            watch.known(endpoint, model, Look::WORK),
            Some(Found::Silent)
        );
        let remote = Found::Remote(Some("https://ollama.com:443".into()));
        watch.note(endpoint, model, remote.clone(), Look::PAGE);
        assert_eq!(
            watch.note(endpoint, model, Found::Silent, Look::PAGE),
            remote
        );
        aged(KEPT);
        assert_eq!(
            watch.known(endpoint, model, Look::POSTING),
            Some(remote),
            "an external engine never becomes unknown"
        );
        assert_eq!(
            watch.note(endpoint, "autre", Found::Silent, Look::WORK),
            Found::Silent
        );
    }
}
