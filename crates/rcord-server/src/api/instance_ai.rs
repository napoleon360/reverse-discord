use super::admin::{throttle, InstanceAdmin};
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::{guilds, instance, summaries};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::instance_ai::{
    validated_model, InstanceAiPatch, InstanceAiSettings, InstanceStatus, MemberSince,
    AI_ENDPOINT_MAX_CHARS,
};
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
    Ok(Json(InstanceStatus {
        version: env!("CARGO_PKG_VERSION").to_string(),
        uptime_secs: state.started_at.elapsed().as_secs(),
        ask_enabled: ask_ready(&settings),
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
) -> AppResult<Json<InstanceAiSettings>> {
    throttle(&state, &admin)?;
    Ok(Json(instance::ai_settings(&state.db.pool).await?))
}

pub fn merged_instance_ai(
    current: &InstanceAiSettings,
    patch: &InstanceAiPatch,
) -> AppResult<InstanceAiSettings> {
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "enabled, endpoint, model or a summary setting is required".into(),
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
    Ok(next)
}

pub async fn update_admin_settings(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Json(patch): Json<InstanceAiPatch>,
) -> AppResult<Json<InstanceAiSettings>> {
    admin.require_sudo()?;
    throttle(&state, &admin)?;
    let current = instance::ai_settings(&state.db.pool).await?;
    let next = merged_instance_ai(&current, &patch)?;
    instance::save_ai_settings(&state.db.pool, &next).await?;
    if ask_ready(&current) != ask_ready(&next) {
        for (guild_id, channel_id) in summaries::shown_channels(&state.db.pool).await? {
            crate::summaries::announce_channel(&state, guild_id, channel_id);
        }
    }
    info!(
        admin_id = %admin.id,
        enabled = next.enabled,
        summary_window_minutes = next.summary_window_minutes,
        summary_burst_messages = next.summary_burst_messages,
        summary_retention_days = next.summary_retention_days,
        "instance AI settings changed"
    );
    Ok(Json(next))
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
        let full = InstanceAiPatch {
            enabled: Some(true),
            endpoint: Some(Some("http://127.0.0.1:11434".into())),
            model: Some(Some("llama3.2".into())),
            ..InstanceAiPatch::default()
        };
        let on = merged_instance_ai(&off, &full).expect("enabled");
        assert!(ask_ready(&on));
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
}
