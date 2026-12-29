use super::admin::{throttle, InstanceAdmin};
use super::automod_ai::tell_every_team;
use super::guide::settings_changed;
use crate::ai_place::{EngineWatch, Look, Standing};
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::{guilds, instance, summaries};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::instance_ai::{
    validated_model, AiEngine, InstanceAiPatch, InstanceAiSettings, InstanceAiView, InstanceStatus,
    MemberSince, AI_ENDPOINT_MAX_CHARS, AI_EXTERNAL, AI_EXTERNAL_CODE,
};
use rcord_proto::ProtoError;
use reqwest::Url;
use std::net::IpAddr;
use tracing::info;

const PRIVATE_SUFFIXES: [&str; 6] = [
    ".local",
    ".lan",
    ".home.arpa",
    ".internal",
    ".localdomain",
    ".intranet",
];

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/instance/status", get(status))
        .route(
            "/guilds/{guild_id}/members/{user_id}/joined",
            get(member_since),
        )
        .route(
            "/admin/instance-ai",
            get(admin_settings).patch(update_admin_settings),
        )
}

pub fn ask_ready(settings: &InstanceAiSettings) -> bool {
    settings.enabled && settings.endpoint.is_some() && settings.model.is_some()
}

pub fn is_private_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_private_address(IpAddr::V4(mapped));
            }
            let first = v6.segments()[0];
            v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
    }
}

enum Host {
    Address(IpAddr),
    Name(String),
}

fn host_of(url: &Url) -> Option<Host> {
    let raw = url.host_str()?;
    let bare = raw
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(raw);
    Some(match bare.parse::<IpAddr>() {
        Ok(address) => Host::Address(address),
        Err(_) => Host::Name(bare.to_ascii_lowercase()),
    })
}

fn private_host_name(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "localhost"
        || (!host.contains('.') && !host.is_empty())
        || PRIVATE_SUFFIXES.iter().any(|suffix| host.ends_with(suffix))
}

pub fn validated_endpoint(raw: &str) -> Result<String, &'static str> {
    let raw = raw.trim();
    if raw.is_empty() || raw.chars().count() > AI_ENDPOINT_MAX_CHARS {
        return Err("endpoint: an http(s) URL of at most 300 characters");
    }
    let url = Url::parse(raw).map_err(|_| "endpoint: not a valid URL")?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("endpoint: only http:// and https:// are accepted");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("endpoint: credentials cannot be part of the URL");
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("endpoint: no query string or fragment");
    }
    let private = match host_of(&url) {
        Some(Host::Address(address)) => is_private_address(address),
        Some(Host::Name(name)) => private_host_name(&name),
        None => false,
    };
    if !private {
        return Err("endpoint: the AI engine must live on the private network (loopback, RFC 1918, link-local, .local or .lan)");
    }
    Ok(url.as_str().trim_end_matches('/').to_string())
}

pub async fn status(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<InstanceStatus>> {
    let settings = instance::ai_settings(&state.db.pool).await?;
    let ai = state.engine_watch.standing(&settings, Look::PAGE).await;
    Ok(Json(InstanceStatus {
        version: env!("CARGO_PKG_VERSION").to_string(),
        uptime_secs: state.started_at.elapsed().as_secs(),
        ask_enabled: ai.offered(),
        ai_pause: ai.pause(),
    }))
}

pub async fn member_since(
    State(state): State<AppState>,
    caller: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
) -> AppResult<Json<MemberSince>> {
    let guild_id = GuildId::from_u64(guild_id);
    if !guilds::is_member(&state.db.pool, guild_id, caller.id).await? {
        return Err(AppError::NotFound);
    }
    let joined_at = guilds::joined_at(&state.db.pool, guild_id, UserId::from_u64(user_id))
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(MemberSince { joined_at }))
}

pub async fn admin_settings(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<InstanceAiView>> {
    throttle(&state, &admin)?;
    let settings = instance::ai_settings(&state.db.pool).await?;
    let engine = state.engine_watch.look(&settings, Look::ADMIN).await;
    Ok(Json(shown_instance_ai(settings, engine)))
}

pub fn shown_instance_ai(settings: InstanceAiSettings, engine: Option<AiEngine>) -> InstanceAiView {
    InstanceAiView {
        ai_pause: Standing::of(&settings, engine.as_ref()).pause(),
        settings,
        engine,
    }
}

pub fn merged_instance_ai(
    current: &InstanceAiSettings,
    patch: &InstanceAiPatch,
) -> AppResult<InstanceAiSettings> {
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "enabled, endpoint, model, automod, external or a summary setting is required".into(),
        ));
    }
    let mut next = patch.apply_to(current);
    if !next.tuning_is_valid() {
        return Err(AppError::BadRequest(
            "summaries: window 10 to 1440 minutes, burst 10 to 500 messages, retention 1 to 365 days".into(),
        ));
    }
    next.endpoint = match next.endpoint.as_deref().map(str::trim) {
        Some("") | None => None,
        Some(raw) => {
            Some(validated_endpoint(raw).map_err(|issue| AppError::BadRequest(issue.into()))?)
        }
    };
    next.model = match next.model.as_deref().map(str::trim) {
        Some("") | None => None,
        Some(raw) => Some(validated_model(raw).ok_or_else(|| {
            AppError::BadRequest("model: 1 to 64 letters, digits, '.', '_', '-', ':' or '/'".into())
        })?),
    };
    if next.enabled && (next.endpoint.is_none() || next.model.is_none()) {
        return Err(AppError::BadRequest(
            "an endpoint and a model are required before enabling /ask".into(),
        ));
    }
    if next.automod && !current.automod && !ask_ready(&next) {
        return Err(AppError::BadRequest(
            "the AI of the instance must be on before AutoMod can use it".into(),
        ));
    }
    Ok(next)
}

pub async fn planned_instance_ai(
    watch: &EngineWatch,
    current: &InstanceAiSettings,
    patch: &InstanceAiPatch,
) -> AppResult<InstanceAiView> {
    let mut next = merged_instance_ai(current, patch)?;
    let moved = !next.same_engine(current);
    let opens = (next.enabled && (moved || !current.enabled)) || (next.automod && !current.automod);
    let look = if opens || patch.confirm_external {
        Look::SAVING
    } else {
        Look::ADMIN
    };
    let engine = watch.look(&next, look).await;
    if moved {
        next.external_confirmed = false;
        next.external_service = None;
    }
    let refused = engine
        .as_ref()
        .filter(|engine| engine.is_external() && !next.agreed_to(engine));
    if let Some(engine) = refused {
        if patch.confirm_external {
            next.external_confirmed = true;
            next.external_service.clone_from(&engine.service);
            next.external_epoch = current.external_epoch.saturating_add(1);
        } else if opens {
            return Err(AppError::Refused(ProtoError::new(
                AI_EXTERNAL_CODE,
                AI_EXTERNAL,
            )));
        }
    }
    Ok(shown_instance_ai(next, engine))
}

pub async fn update_admin_settings(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Json(patch): Json<InstanceAiPatch>,
) -> AppResult<Json<InstanceAiView>> {
    admin.require_sudo()?;
    throttle(&state, &admin)?;
    let current = instance::ai_settings(&state.db.pool).await?;
    let view = planned_instance_ai(&state.engine_watch, &current, &patch).await?;
    let next = &view.settings;
    if !instance::change_ai_settings(&state.db.pool, &current, next).await? {
        return Err(settings_changed());
    }
    if ask_ready(&current) != ask_ready(next)
        || !next.same_engine(&current)
        || next.external_confirmed != current.external_confirmed
        || next.external_epoch != current.external_epoch
    {
        for (guild_id, channel_id) in summaries::summarized_channels(&state.db.pool).await? {
            crate::summaries::announce_channel(&state, guild_id, channel_id);
        }
    }
    info!(
        admin_id = %admin.id,
        enabled = next.enabled,
        summary_window_minutes = next.summary_window_minutes,
        summary_burst_messages = next.summary_burst_messages,
        summary_retention_days = next.summary_retention_days,
        automod = next.automod,
        external = view.engine.as_ref().is_some_and(AiEngine::is_external),
        external_confirmed = next.external_confirmed,
        "instance AI settings changed"
    );
    tell_every_team(&state).await;
    Ok(Json(view))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_private_engines_are_accepted() {
        for accepted in [
            "http://127.0.0.1:11434",
            "http://192.168.1.20:11434/",
            "http://10.0.0.5:8080/v1/chat/completions",
            "https://ollama.lan",
            "http://pi-ia.local:11434",
            "http://ollama:11434",
            "http://[::1]:11434",
            "http://[fd00::12]:8000",
            "http://100.64.1.2",
        ] {
            assert!(validated_endpoint(accepted).is_ok(), "{accepted}");
        }
        for refused in [
            "https://api.openai.com/v1",
            "http://8.8.8.8",
            "ftp://192.168.1.2",
            "http://user:pass@192.168.1.2",
            "http://192.168.1.2/?key=x",
            "javascript:alert(1)",
            "http://[2001:db8::1]",
            "",
        ] {
            assert!(validated_endpoint(refused).is_err(), "{refused}");
        }
        assert_eq!(
            validated_endpoint("http://192.168.1.20:11434/").as_deref(),
            Ok("http://192.168.1.20:11434")
        );
    }

    #[test]
    fn enabling_needs_an_endpoint_and_a_model_on_the_private_network() {
        let off = InstanceAiSettings::default();
        assert!(!ask_ready(&off));
        let enable_only = InstanceAiPatch {
            enabled: Some(true),
            ..InstanceAiPatch::default()
        };
        assert!(merged_instance_ai(&off, &enable_only).is_err());
        let automod_alone = InstanceAiPatch {
            automod: Some(true),
            ..InstanceAiPatch::default()
        };
        assert!(merged_instance_ai(&off, &automod_alone).is_err());
        let full = InstanceAiPatch {
            enabled: Some(true),
            endpoint: Some(Some("http://127.0.0.1:11434".into())),
            model: Some(Some("llama3.2".into())),
            ..InstanceAiPatch::default()
        };
        let on = merged_instance_ai(&off, &full).expect("enabled");
        assert!(ask_ready(&on));
        assert!(!on.automod, "the AI alone never opens AutoMod");
        assert!(
            merged_instance_ai(&on, &automod_alone)
                .expect("open")
                .automod
        );
        let public = InstanceAiPatch {
            endpoint: Some(Some("https://example.com".into())),
            ..InstanceAiPatch::default()
        };
        assert!(merged_instance_ai(&on, &public).is_err());
        let tuned = InstanceAiPatch {
            summary_burst_messages: Some(40),
            summary_window_minutes: Some(30),
            summary_retention_days: Some(90),
            ..InstanceAiPatch::default()
        };
        let retuned = merged_instance_ai(&on, &tuned).expect("tuned");
        assert_eq!(retuned.summary_burst_messages, 40);
        assert_eq!(retuned.summary_retention_days, 90);
        for refused in [
            InstanceAiPatch {
                summary_burst_messages: Some(9),
                ..InstanceAiPatch::default()
            },
            InstanceAiPatch {
                summary_window_minutes: Some(1_441),
                ..InstanceAiPatch::default()
            },
            InstanceAiPatch {
                summary_retention_days: Some(0),
                ..InstanceAiPatch::default()
            },
        ] {
            assert!(merged_instance_ai(&on, &refused).is_err());
        }
    }

    fn outside(model: &str) -> InstanceAiPatch {
        InstanceAiPatch {
            enabled: Some(true),
            endpoint: Some(Some("http://127.0.0.1:9".into())),
            model: Some(Some(model.into())),
            ..InstanceAiPatch::default()
        }
    }

    #[tokio::test]
    async fn an_external_service_is_agreed_to_once_per_engine_and_a_stop_is_never_refused() {
        let watch = EngineWatch::default();
        let off = InstanceAiSettings::default();
        let code = |outcome: AppResult<InstanceAiView>| match outcome {
            Err(AppError::Refused(problem)) => problem.code,
            _ => 0,
        };
        let refused = planned_instance_ai(&watch, &off, &outside("gpt-oss:120b-cloud")).await;
        assert_eq!(code(refused), AI_EXTERNAL_CODE);
        let agreed = InstanceAiPatch {
            confirm_external: true,
            ..outside("gpt-oss:120b-cloud")
        };
        let on = planned_instance_ai(&watch, &off, &agreed)
            .await
            .expect("agreed");
        assert!(on.engine.is_some_and(|engine| engine.is_external()));
        assert!(on.settings.external_confirmed && !on.settings.automod);
        assert_eq!(on.settings.external_epoch, 1);
        let on = on.settings;
        let same = InstanceAiPatch {
            automod: Some(true),
            ..InstanceAiPatch::default()
        };
        let open = planned_instance_ai(&watch, &on, &same)
            .await
            .expect("already agreed");
        assert_eq!(open.settings.external_epoch, 1);
        let other = InstanceAiPatch {
            model: Some(Some("autre:cloud".into())),
            ..InstanceAiPatch::default()
        };
        assert_eq!(
            code(planned_instance_ai(&watch, &open.settings, &other).await),
            AI_EXTERNAL_CODE,
            "another service is another agreement"
        );
        let next = planned_instance_ai(
            &watch,
            &open.settings,
            &InstanceAiPatch {
                confirm_external: true,
                ..other
            },
        )
        .await
        .expect("agreed again");
        assert_eq!(next.settings.external_epoch, 2);
        let never_agreed = InstanceAiSettings {
            external_confirmed: false,
            ..open.settings
        };
        for stop in [
            InstanceAiPatch {
                automod: Some(false),
                ..InstanceAiPatch::default()
            },
            InstanceAiPatch {
                enabled: Some(false),
                ..InstanceAiPatch::default()
            },
        ] {
            assert!(planned_instance_ai(&watch, &never_agreed, &stop)
                .await
                .is_ok());
        }
        let marked = InstanceAiPatch {
            external: Some(true),
            ..outside("llama3.2")
        };
        assert_eq!(
            code(planned_instance_ai(&watch, &off, &marked).await),
            AI_EXTERNAL_CODE
        );
    }
}
