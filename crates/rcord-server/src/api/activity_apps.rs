use super::admin::InstanceAdmin;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::storage::unfurl::is_public_address;
use axum::extract::{Path, State};
use axum::routing::{get, patch, put};
use axum::{Json, Router};
use rand::RngCore;
use rcord_db::repos::activity_apps::{self, ActivityAppRecord, ActivityConfig};
use rcord_db::repos::users;
use rcord_proto::activity::{
    ActivityCatalogEntry, ActivityCode, ActivityKind, ActivityLaunch, ActivityRef,
    AdminActivityApp, AdminActivityApps, ApplicationActivity, ReviewActivityRequest,
    UpdateApplicationActivityRequest, ACTIVITY_CODES_PER_USER, ACTIVITY_CODE_BYTES,
    ACTIVITY_CODE_TTL_SECS, ACTIVITY_DESCRIPTION_MAX_CHARS, ACTIVITY_ENTRY_URL_MAX_CHARS,
    ACTIVITY_ENTRY_URL_REFUSED, ACTIVITY_ENTRY_URL_REFUSED_CODE, ACTIVITY_FRAME_ORIGINS_MAX,
    ACTIVITY_PLAYERS_MAX, ACTIVITY_PLAYERS_MIN,
};
use rcord_proto::application::Application;
use rcord_proto::ids::{ApplicationId, Snowflake, UserId};
use rcord_proto::ProtoError;
use reqwest::Url;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};
use tracing::warn;

const CHANGE_LIMIT: u32 = 40;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(5);
const CODES_MAX: usize = 4_096;
const LISTED: i64 = 200;
const PRIVATE_SUFFIXES: [&str; 10] = [
    "localhost",
    "local",
    "internal",
    "lan",
    "home",
    "corp",
    "intranet",
    "home.arpa",
    "onion",
    "invalid",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryUrl {
    pub url: String,
    pub origin: String,
    pub host: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryIssue {
    Malformed,
    Scheme,
    Credentials,
    Fragment,
    Port,
    Host,
    Private,
    Unresolved,
}

fn private_name(host: &str) -> bool {
    PRIVATE_SUFFIXES
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

fn public_name(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && host.len() <= 253
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
        && labels
            .last()
            .is_some_and(|top| top.chars().any(|c| c.is_ascii_lowercase()))
}

pub fn entry_url(raw: &str) -> Result<EntryUrl, EntryIssue> {
    let raw = raw.trim();
    let printable = raw.chars().all(|c| c.is_ascii_graphic());
    if raw.is_empty() || raw.len() > ACTIVITY_ENTRY_URL_MAX_CHARS || !printable {
        return Err(EntryIssue::Malformed);
    }
    if raw.contains('#') {
        return Err(EntryIssue::Fragment);
    }
    if !raw
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
    {
        return Err(EntryIssue::Scheme);
    }
    if raw.contains('\\') {
        return Err(EntryIssue::Malformed);
    }
    let url = Url::parse(raw).map_err(|_| EntryIssue::Malformed)?;
    if url.scheme() != "https" {
        return Err(EntryIssue::Scheme);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(EntryIssue::Credentials);
    }
    if url.fragment().is_some() {
        return Err(EntryIssue::Fragment);
    }
    if url.port().is_some() {
        return Err(EntryIssue::Port);
    }
    let host = match (url.domain(), url.host_str()) {
        (Some(domain), _) => domain.trim_end_matches('.').to_ascii_lowercase(),
        (None, Some(_)) => return Err(EntryIssue::Private),
        (None, None) => return Err(EntryIssue::Host),
    };
    if private_name(&host) {
        return Err(EntryIssue::Private);
    }
    if !public_name(&host) {
        return Err(EntryIssue::Host);
    }
    let mut url = url;
    if url.set_host(Some(&host)).is_err() {
        return Err(EntryIssue::Host);
    }
    let normalized = url.to_string();
    if normalized.len() > ACTIVITY_ENTRY_URL_MAX_CHARS || normalized.contains('#') {
        return Err(EntryIssue::Malformed);
    }
    Ok(EntryUrl {
        url: normalized,
        origin: format!("https://{host}"),
        host,
    })
}

#[derive(Clone, Debug, Default)]
pub enum EntryResolver {
    #[default]
    System,
    Fixed(Arc<HashMap<String, Vec<IpAddr>>>),
}

impl EntryResolver {
    pub fn fixed<I, S>(hosts: I) -> Self
    where
        I: IntoIterator<Item = (S, Vec<IpAddr>)>,
        S: Into<String>,
    {
        Self::Fixed(Arc::new(
            hosts
                .into_iter()
                .map(|(host, addresses)| (host.into().to_ascii_lowercase(), addresses))
                .collect(),
        ))
    }

    async fn addresses(&self, host: &str) -> Vec<IpAddr> {
        match self {
            Self::Fixed(hosts) => hosts.get(host).cloned().unwrap_or_default(),
            Self::System => {
                let lookup = tokio::net::lookup_host((host.to_string(), 443));
                match tokio::time::timeout(RESOLVE_TIMEOUT, lookup).await {
                    Ok(Ok(found)) => found.map(|address| address.ip()).collect(),
                    _ => Vec::new(),
                }
            }
        }
    }

    pub async fn check(&self, host: &str) -> Result<(), EntryIssue> {
        let addresses = self.addresses(host).await;
        if addresses.is_empty() {
            return Err(EntryIssue::Unresolved);
        }
        if addresses.iter().any(|address| !is_public_address(*address)) {
            return Err(EntryIssue::Private);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IssuedCode {
    pub user_id: UserId,
    pub application_id: ApplicationId,
    pub session_id: Snowflake,
    expires: Instant,
    issued: Instant,
}

#[derive(Default)]
pub struct ActivityApps {
    origins: RwLock<Arc<[String]>>,
    resolver: EntryResolver,
    codes: Mutex<HashMap<[u8; 32], IssuedCode>>,
}

fn digest(code: &str) -> [u8; 32] {
    Sha256::digest(code.as_bytes()).into()
}

impl ActivityApps {
    pub fn with_resolver(resolver: EntryResolver) -> Self {
        Self {
            resolver,
            ..Self::default()
        }
    }

    pub fn origins(&self) -> Arc<[String]> {
        Arc::clone(&self.origins.read().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn set_origins(&self, origins: Vec<String>) {
        *self.origins.write().unwrap_or_else(PoisonError::into_inner) = Arc::from(origins);
    }

    pub fn resolver(&self) -> &EntryResolver {
        &self.resolver
    }

    pub fn issue(
        &self,
        user_id: UserId,
        application_id: ApplicationId,
        session_id: Snowflake,
        now: Instant,
    ) -> ActivityCode {
        let mut bytes = [0u8; ACTIVITY_CODE_BYTES];
        rand::thread_rng().fill_bytes(&mut bytes);
        let code = hex::encode(bytes);
        let mut codes = self.codes.lock().unwrap_or_else(PoisonError::into_inner);
        codes.retain(|_, issued| issued.expires > now);
        let mut own: Vec<([u8; 32], Instant)> = codes
            .iter()
            .filter(|(_, issued)| issued.user_id == user_id)
            .map(|(key, issued)| (*key, issued.issued))
            .collect();
        own.sort_by_key(|(_, issued)| *issued);
        while own.len() >= ACTIVITY_CODES_PER_USER {
            let (oldest, _) = own.remove(0);
            codes.remove(&oldest);
        }
        if codes.len() >= CODES_MAX {
            let oldest = codes
                .iter()
                .min_by_key(|(_, issued)| issued.issued)
                .map(|(key, _)| *key);
            if let Some(oldest) = oldest {
                codes.remove(&oldest);
            }
        }
        codes.insert(
            digest(&code),
            IssuedCode {
                user_id,
                application_id,
                session_id,
                expires: now + Duration::from_secs(ACTIVITY_CODE_TTL_SECS),
                issued: now,
            },
        );
        ActivityCode {
            code,
            expires_in: ACTIVITY_CODE_TTL_SECS,
        }
    }

    pub fn redeem(
        &self,
        code: &str,
        application_id: ApplicationId,
        now: Instant,
    ) -> Option<IssuedCode> {
        if code.len() != ACTIVITY_CODE_BYTES * 2 {
            return None;
        }
        let key = digest(code);
        let mut codes = self.codes.lock().unwrap_or_else(PoisonError::into_inner);
        let issued = *codes.get(&key)?;
        if issued.application_id != application_id {
            return None;
        }
        codes.remove(&key);
        (issued.expires > now).then_some(issued)
    }

    pub fn forget_user(&self, user_id: UserId) {
        self.codes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|_, issued| issued.user_id != user_id);
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/applications/{application_id}/activity", patch(configure))
        .route("/admin/activity-apps", get(reviewable))
        .route("/admin/activity-apps/{application_id}", put(review))
}

fn refused() -> AppError {
    AppError::Proto(ProtoError::new(
        ACTIVITY_ENTRY_URL_REFUSED_CODE,
        ACTIVITY_ENTRY_URL_REFUSED,
    ))
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub fn view(record: &ActivityAppRecord) -> ApplicationActivity {
    let origin = record
        .entry_url
        .as_deref()
        .and_then(|url| entry_url(url).ok())
        .map(|entry| entry.origin);
    ApplicationActivity {
        entry_url: record.entry_url.clone(),
        origin,
        description: record.description.clone(),
        max_players: record.max_players,
        enabled: record.enabled,
        approval: record.approval,
        reviewed_at: record.reviewed_at,
    }
}

pub async fn view_of(
    state: &AppState,
    application_id: ApplicationId,
) -> AppResult<Option<ApplicationActivity>> {
    Ok(activity_apps::get(&state.db.pool, application_id)
        .await?
        .map(|record| view(&record)))
}

pub async fn refresh(state: &AppState) -> AppResult<()> {
    let limit = i64::try_from(ACTIVITY_FRAME_ORIGINS_MAX).unwrap_or(32);
    let mut origins: Vec<String> = Vec::new();
    for record in activity_apps::mountable(&state.db.pool, limit).await? {
        let Some(entry) = record
            .entry_url
            .as_deref()
            .and_then(|url| entry_url(url).ok())
        else {
            continue;
        };
        if !origins.contains(&entry.origin) {
            origins.push(entry.origin);
        }
    }
    state.activity_apps.set_origins(origins);
    Ok(())
}

pub async fn refresh_quietly(state: &AppState) {
    if let Err(error) = refresh(state).await {
        warn!(%error, "approved activity origins could not be refreshed");
    }
}

pub async fn mountable(
    state: &AppState,
    application_id: ApplicationId,
) -> AppResult<Option<(ActivityAppRecord, EntryUrl)>> {
    let Some(record) = activity_apps::get(&state.db.pool, application_id).await? else {
        return Ok(None);
    };
    if !record.mountable() {
        return Ok(None);
    }
    let entry = record
        .entry_url
        .as_deref()
        .and_then(|url| entry_url(url).ok());
    Ok(entry
        .filter(|entry| state.activity_apps.origins().contains(&entry.origin))
        .map(|entry| (record, entry)))
}

pub async fn catalog_entry(
    state: &AppState,
    record: &ActivityAppRecord,
    entry: EntryUrl,
) -> AppResult<ActivityCatalogEntry> {
    let icon_url = users::find_by_id(&state.db.pool, record.bot_user_id)
        .await?
        .and_then(|bot| bot.avatar_url);
    Ok(ActivityCatalogEntry {
        activity_id: ActivityRef::app(record.application_id),
        name: record.name.clone(),
        description: record.description.clone(),
        kind: ActivityKind::Application,
        launch: ActivityLaunch::Session,
        min_players: ACTIVITY_PLAYERS_MIN,
        max_players: record.max_players,
        duration_minutes: None,
        voice_only: false,
        spectators: true,
        single_per_channel: false,
        application_id: Some(record.application_id),
        entry_url: Some(entry.url),
        origin: Some(entry.origin),
        icon_url,
    })
}

pub async fn catalog_entries(state: &AppState) -> AppResult<Vec<ActivityCatalogEntry>> {
    let limit = i64::try_from(ACTIVITY_FRAME_ORIGINS_MAX).unwrap_or(32);
    let allowed = state.activity_apps.origins();
    let mut entries = Vec::new();
    for record in activity_apps::mountable(&state.db.pool, limit).await? {
        let Some(entry) = record
            .entry_url
            .as_deref()
            .and_then(|url| entry_url(url).ok())
        else {
            continue;
        };
        if !allowed.contains(&entry.origin) {
            continue;
        }
        entries.push(catalog_entry(state, &record, entry).await?);
    }
    Ok(entries)
}

async fn settle(state: &AppState, before: &ActivityAppRecord, after: &ActivityAppRecord) {
    refresh_quietly(state).await;
    let moved = before.entry_url != after.entry_url;
    if before.mountable() && (!after.mountable() || moved) {
        crate::gateway::activities::close_activity(state, &ActivityRef::app(after.application_id));
    }
}

pub async fn retire(state: &AppState, application_id: ApplicationId) {
    refresh_quietly(state).await;
    let kept = mountable(state, application_id)
        .await
        .is_ok_and(|found| found.is_some());
    if !kept {
        crate::gateway::activities::close_activity(state, &ActivityRef::app(application_id));
    }
}

pub async fn configure(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
    Json(body): Json<UpdateApplicationActivityRequest>,
) -> AppResult<Json<Application>> {
    let id = ApplicationId::from_u64(application_id);
    let current = activity_apps::get(&state.db.pool, id)
        .await?
        .filter(|record| record.owner_id == user.id)
        .ok_or(AppError::NotFound)?;
    state.throttle(
        &format!("application-activity:{}", user.id),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )?;
    let entry = match &body.entry_url {
        Some(Some(raw)) => {
            let entry = entry_url(raw).map_err(|_| refused())?;
            state
                .activity_apps
                .resolver()
                .check(&entry.host)
                .await
                .map_err(|_| refused())?;
            Some(entry.url)
        }
        Some(None) => None,
        None => current.entry_url.clone(),
    };
    let description = match body.description.as_deref() {
        Some(raw) => {
            let description = raw.trim();
            let printable = description.chars().all(|c| !c.is_control());
            if description.chars().count() > ACTIVITY_DESCRIPTION_MAX_CHARS || !printable {
                return Err(AppError::BadRequest(format!(
                    "activity descriptions hold at most {ACTIVITY_DESCRIPTION_MAX_CHARS} characters"
                )));
            }
            description.to_string()
        }
        None => current.description.clone(),
    };
    let max_players = body.max_players.unwrap_or(current.max_players);
    if !(ACTIVITY_PLAYERS_MIN..=ACTIVITY_PLAYERS_MAX).contains(&max_players) {
        return Err(AppError::BadRequest(format!(
            "an activity seats {ACTIVITY_PLAYERS_MIN} to {ACTIVITY_PLAYERS_MAX} players"
        )));
    }
    let enabled = body.enabled.unwrap_or(current.enabled);
    if enabled && entry.is_none() {
        return Err(AppError::BadRequest(
            "an activity needs an entry url before it can be enabled".into(),
        ));
    }
    let (before, after) = activity_apps::configure(
        &state.db.pool,
        id,
        &ActivityConfig {
            entry_url: entry.as_deref(),
            description: &description,
            max_players,
            enabled,
        },
    )
    .await?
    .ok_or(AppError::NotFound)?;
    settle(&state, &before, &after).await;
    super::applications::shown(&state, id).await.map(Json)
}

async fn listed(state: &AppState) -> AppResult<AdminActivityApps> {
    let mut applications = Vec::new();
    for record in activity_apps::reviewable(&state.db.pool, LISTED).await? {
        let Some(owner) = users::find_by_id(&state.db.pool, record.owner_id).await? else {
            continue;
        };
        let icon_url = users::find_by_id(&state.db.pool, record.bot_user_id)
            .await?
            .and_then(|bot| bot.avatar_url);
        applications.push(AdminActivityApp {
            application_id: record.application_id,
            name: record.name.clone(),
            owner,
            icon_url,
            activity: view(&record),
        });
    }
    Ok(AdminActivityApps {
        applications,
        frame_origins: state.activity_apps.origins().to_vec(),
    })
}

pub async fn reviewable(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<AdminActivityApps>> {
    super::admin::throttle(&state, &admin)?;
    refresh(&state).await?;
    listed(&state).await.map(Json)
}

pub async fn review(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(application_id): Path<u64>,
    Json(body): Json<ReviewActivityRequest>,
) -> AppResult<Json<AdminActivityApps>> {
    super::admin::throttle(&state, &admin)?;
    let id = ApplicationId::from_u64(application_id);
    let current = activity_apps::get(&state.db.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if body.approved {
        let entry = current
            .entry_url
            .as_deref()
            .and_then(|url| entry_url(url).ok())
            .ok_or_else(refused)?;
        state
            .activity_apps
            .resolver()
            .check(&entry.host)
            .await
            .map_err(|_| refused())?;
        let approved = state.activity_apps.origins();
        if !approved.contains(&entry.origin) && approved.len() >= ACTIVITY_FRAME_ORIGINS_MAX {
            return Err(AppError::BadRequest(format!(
                "at most {ACTIVITY_FRAME_ORIGINS_MAX} activity origins can be approved"
            )));
        }
    }
    let after = activity_apps::review(&state.db.pool, id, body.approved, admin.id, now_secs())
        .await?
        .ok_or_else(|| {
            AppError::BadRequest("this application has no enabled activity to review".into())
        })?;
    settle(&state, &current, &after).await;
    listed(&state).await.map(Json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    const USER: UserId = UserId::from_u64(1);
    const APP: ApplicationId = ApplicationId::from_u64(500);
    const SESSION: Snowflake = Snowflake::from_u64(900);

    #[test]
    fn an_entry_url_is_a_public_https_name_without_credentials_port_or_fragment() {
        let entry = entry_url(" https://Games.Example.org/play/index.html?mode=duo ").expect("url");
        assert_eq!(
            entry.url,
            "https://games.example.org/play/index.html?mode=duo"
        );
        assert_eq!(entry.origin, "https://games.example.org");
        assert_eq!(entry.host, "games.example.org");
        assert_eq!(
            entry_url("https://games.example.org").expect("root").url,
            "https://games.example.org/"
        );
        for (raw, issue) in [
            ("", EntryIssue::Malformed),
            ("https://games.example.org/a b", EntryIssue::Malformed),
            (
                "https://games.example.org\\@evil.example/",
                EntryIssue::Malformed,
            ),
            ("http://games.example.org/", EntryIssue::Scheme),
            ("ftp://games.example.org/", EntryIssue::Scheme),
            ("javascript:alert(1)", EntryIssue::Scheme),
            ("data:text/html,<p>", EntryIssue::Scheme),
            ("//games.example.org/", EntryIssue::Scheme),
            (
                "https://user:pass@games.example.org/",
                EntryIssue::Credentials,
            ),
            ("https://user@games.example.org/", EntryIssue::Credentials),
            ("https://games.example.org/#token", EntryIssue::Fragment),
            ("https://games.example.org/play#", EntryIssue::Fragment),
            ("https://games.example.org:8443/", EntryIssue::Port),
            ("https://127.0.0.1/", EntryIssue::Private),
            ("https://10.0.0.5/", EntryIssue::Private),
            ("https://192.168.1.10/", EntryIssue::Private),
            (
                "https://169.254.169.254/latest/meta-data/",
                EntryIssue::Private,
            ),
            ("https://[::1]/", EntryIssue::Private),
            ("https://[fd00::1]/", EntryIssue::Private),
            ("https://8.8.8.8/", EntryIssue::Private),
            ("https://2130706433/", EntryIssue::Private),
            ("https://0x7f.0.0.1/", EntryIssue::Private),
            ("https://017700000001/", EntryIssue::Private),
            ("https://localhost/", EntryIssue::Private),
            ("https://app.localhost/", EntryIssue::Private),
            ("https://printer.local/", EntryIssue::Private),
            ("https://metadata.google.internal/", EntryIssue::Private),
            ("https://nas.lan/", EntryIssue::Private),
            ("https://router.home.arpa/", EntryIssue::Private),
            ("https://serveur/", EntryIssue::Host),
            ("https://games..example.org/", EntryIssue::Host),
            ("https://-games.example.org/", EntryIssue::Host),
        ] {
            assert_eq!(entry_url(raw), Err(issue), "{raw}");
        }
        let long = format!("https://games.example.org/{}", "a".repeat(600));
        assert_eq!(entry_url(&long), Err(EntryIssue::Malformed));
    }

    #[tokio::test]
    async fn a_name_that_resolves_to_a_private_address_or_to_nothing_is_refused() {
        let resolver = EntryResolver::fixed([
            (
                "games.example.org",
                vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))],
            ),
            (
                "rebind.example.org",
                vec![
                    IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34)),
                    IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)),
                ],
            ),
            ("loop.example.org", vec![IpAddr::V6(Ipv6Addr::LOCALHOST)]),
            (
                "cloud.example.org",
                vec![IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254))],
            ),
        ]);
        assert_eq!(resolver.check("games.example.org").await, Ok(()));
        for private in [
            "rebind.example.org",
            "loop.example.org",
            "cloud.example.org",
        ] {
            assert_eq!(
                resolver.check(private).await,
                Err(EntryIssue::Private),
                "{private}"
            );
        }
        assert_eq!(
            resolver.check("absent.example.org").await,
            Err(EntryIssue::Unresolved)
        );
    }

    #[test]
    fn a_code_is_256_bits_single_use_short_lived_and_bound_to_its_application() {
        let apps = ActivityApps::default();
        let now = Instant::now();
        let issued = apps.issue(USER, APP, SESSION, now);
        assert_eq!(issued.code.len(), 64);
        assert_eq!(issued.expires_in, 60);
        assert!(apps
            .redeem(&issued.code, ApplicationId::from_u64(501), now)
            .is_none());
        let redeemed = apps.redeem(&issued.code, APP, now).expect("first use");
        assert_eq!((redeemed.user_id, redeemed.session_id), (USER, SESSION));
        assert!(apps.redeem(&issued.code, APP, now).is_none(), "single use");
        let late = apps.issue(USER, APP, SESSION, now);
        assert!(apps
            .redeem(&late.code, APP, now + Duration::from_secs(60))
            .is_none());
        assert!(apps.redeem("short", APP, now).is_none());
        let codes: Vec<String> = (0..ACTIVITY_CODES_PER_USER + 1)
            .map(|step| {
                apps.issue(USER, APP, SESSION, now + Duration::from_millis(step as u64))
                    .code
            })
            .collect();
        assert!(apps.redeem(&codes[0], APP, now).is_none(), "oldest dropped");
        assert!(apps.redeem(&codes[1], APP, now).is_some());
        let other = apps.issue(UserId::from_u64(2), APP, SESSION, now);
        apps.forget_user(USER);
        assert!(apps.redeem(&codes[2], APP, now).is_none());
        assert!(apps.redeem(&other.code, APP, now).is_some());
    }
}
