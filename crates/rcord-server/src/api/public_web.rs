use super::audit::Audit;
use super::guilds::{require_member, require_permission};
use super::public_page::{self, Entry, Item, Lexicon, Picture, Quoted, Sheet};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, RawQuery, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, RETRY_AFTER,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::public_web::{self, Cursor, Opening, PageMessage, Room, Switch};
use rcord_db::repos::{channels, roles, safety, vanities};
use rcord_proto::guide::next_version;
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::public_web::{
    numeric_slug, PublicName, PublicWebChannel, PublicWebEvent, PublicWebObstacle,
    PublicWebSettings, UpdatePublicChannelRequest, UpdatePublicNameRequest, UpdatePublicWebRequest,
    GUILD_PUBLIC_WEB_UPDATE, PUBLIC_NAME_SHELTERED, PUBLIC_NAME_SHELTERED_CODE, PUBLIC_WEB_OFF,
    PUBLIC_WEB_OFF_CODE, PUBLIC_WEB_PRIVATE, PUBLIC_WEB_PRIVATE_CODE,
};
use rcord_proto::rest::ChannelType;
use rcord_proto::{Permissions, ProtoError};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::time::Duration;
use tokio::time::Instant;
use tower::ServiceExt;
use tower_http::services::ServeFile;

pub const PUBLIC_WEB_VAR: &str = "RCORD_PUBLIC_WEB_CHANNELS";
const CHANGE_LIMIT: u32 = 60;
const MINUTE: Duration = Duration::from_secs(60);
const PAGE_SIZE: usize = 50;
const SITEMAP_MAX: i64 = 5_000;
const REFUSAL_FLOOR: Duration = Duration::from_millis(60);
const PAGE_CACHE: &str = "private, max-age=30";
const PAGE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const PICTURE_POLICY: &str = "default-src 'none'; sandbox";
const ROBOTS_TAG: HeaderName = HeaderName::from_static("x-robots-tag");
const NOWHERE: &str = "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Page introuvable</title></head><body><p>Cette page n’existe pas ou n’est pas publique.</p></body></html>";
const TOO_FAST: &str = "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Trop de demandes</title></head><body><p>Trop de demandes en peu de temps. Attendez quelques secondes, puis rechargez la page.</p></body></html>";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicWeb {
    pub available: bool,
    pub base: Option<String>,
    pub hosts: Vec<String>,
}

impl PublicWeb {
    pub fn new(available: bool, public_url: Option<&str>, public_host: &str) -> Self {
        let host = public_host.trim().to_ascii_lowercase();
        let base = public_url
            .map(|url| url.trim_end_matches('/').to_string())
            .or_else(|| (!host.is_empty()).then(|| format!("https://{host}")));
        let mut hosts: Vec<String> = base
            .as_deref()
            .and_then(|url| reqwest::Url::parse(url).ok())
            .and_then(|url| url.host_str().map(str::to_lowercase))
            .into_iter()
            .chain((!host.is_empty()).then_some(host))
            .collect();
        hosts.dedup();
        Self {
            available,
            base,
            hosts,
        }
    }

    pub fn from_env(public_host: &str) -> anyhow::Result<Self> {
        let available = switch_value(&std::env::var(PUBLIC_WEB_VAR).unwrap_or_default())?;
        let url = std::env::var(crate::connections::PUBLIC_URL_VAR).unwrap_or_default();
        let url = Some(url.trim()).filter(|url| !url.is_empty());
        Ok(Self::new(available, url, public_host))
    }
}

fn switch_value(raw: &str) -> anyhow::Result<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "0" | "false" | "no" | "off" => Ok(false),
        "1" | "true" | "yes" | "on" => Ok(true),
        other => anyhow::bail!("{PUBLIC_WEB_VAR} must be 0 or 1, not {other:?}"),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/public-web", get(show).put(update))
        .route(
            "/guilds/{guild_id}/public-web/channels/{channel_id}",
            put(update_channel),
        )
        .route(
            "/guilds/{guild_id}/public-web/name",
            get(own_name).put(update_name),
        )
}

pub fn pages(state: &AppState) -> Router<AppState> {
    Router::new()
        .route("/public/g/{slug}/c/{channel_id}", get(page))
        .route("/public/i/{attachment_id}", get(picture))
        .route("/public/sitemap.xml", get(sitemap))
        .route("/robots.txt", get(robots))
        .route("/public", axum::routing::any(nothing))
        .route("/public/", axum::routing::any(nothing))
        .route("/public/{*rest}", axum::routing::any(nothing))
        .method_not_allowed_fallback(nothing)
        .layer(axum::middleware::from_fn_with_state(state.clone(), guard))
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn refused(code: i32, reason: &str) -> AppError {
    AppError::Refused(ProtoError::new(code, reason))
}

fn nowhere() -> Response {
    told(StatusCode::NOT_FOUND, NOWHERE)
}

fn told(status: StatusCode, page: &'static str) -> Response {
    (
        status,
        [
            (
                CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (
                CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(PAGE_POLICY),
            ),
            (CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (ROBOTS_TAG, HeaderValue::from_static("noindex")),
        ],
        page,
    )
        .into_response()
}

async fn nothing() -> StatusCode {
    StatusCode::NOT_FOUND
}

async fn guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let picture = request.uri().path().starts_with("/public/i/");
    if let Err(wait) =
        crate::middleware::rate_limit::public_page_admitted(&state, &request, picture)
    {
        let seconds = HeaderValue::from(wait.as_secs().saturating_add(1));
        let mut answer = told(StatusCode::TOO_MANY_REQUESTS, TOO_FAST);
        answer.headers_mut().insert(RETRY_AFTER, seconds);
        return answer;
    }
    let started = Instant::now();
    let robots = request.uri().path() == "/robots.txt";
    let answer = if state.public_web.available || robots {
        next.run(request).await
    } else {
        nowhere()
    };
    if robots || answer.status().is_success() || answer.status() == StatusCode::NOT_MODIFIED {
        return answer;
    }
    if answer.status() == StatusCode::RANGE_NOT_SATISFIABLE {
        return answer;
    }
    tokio::time::sleep_until(started + REFUSAL_FLOOR).await;
    nowhere()
}

fn unread(error: impl std::fmt::Display) -> StatusCode {
    tracing::warn!(%error, "a public page could not be read");
    StatusCode::NOT_FOUND
}

fn cursor_of(query: Option<&str>) -> Option<Cursor> {
    let mut cursor = Cursor::Latest;
    for (key, value) in reqwest::Url::parse(&format!("http://p/?{}", query.unwrap_or_default()))
        .ok()?
        .query_pairs()
    {
        let wanted: fn(MessageId) -> Cursor = match key.as_ref() {
            "avant" => Cursor::Before,
            "apres" => Cursor::After,
            _ => continue,
        };
        cursor = wanted(Snowflake::parse_decimal(&value).filter(|id| id.as_u64() < 1 << 63)?);
    }
    Some(cursor)
}

fn id_of(raw: &str) -> Option<Snowflake> {
    Snowflake::parse_decimal(raw).filter(|id| id.as_u64() < 1 << 63 && id.to_string() == raw)
}

async fn page(
    State(state): State<AppState>,
    Path((slug, channel_id)): Path<(String, String)>,
    RawQuery(query): RawQuery,
) -> Result<Response, StatusCode> {
    let channel_id = id_of(&channel_id).ok_or(StatusCode::NOT_FOUND)?;
    let cursor = cursor_of(query.as_deref()).ok_or(StatusCode::NOT_FOUND)?;
    let pool = &state.db.pool;
    let room = public_web::room(pool, &slug, channel_id)
        .await
        .map_err(unread)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let html = drawn(&state, &room, cursor).await.map_err(unread)?;
    if !public_web::is_open(pool, channel_id)
        .await
        .map_err(unread)?
    {
        return Err(StatusCode::NOT_FOUND);
    }
    let robots = if cursor == Cursor::Latest {
        "noarchive"
    } else {
        "noindex, follow, noarchive"
    };
    Ok((
        [
            (
                CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (
                CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(PAGE_POLICY),
            ),
            (CACHE_CONTROL, HeaderValue::from_static(PAGE_CACHE)),
            (ROBOTS_TAG, HeaderValue::from_static(robots)),
        ],
        html,
    )
        .into_response())
}

fn slug_of(room: &Room) -> String {
    room.vanity
        .clone()
        .filter(|slug| !numeric_slug(slug))
        .unwrap_or_else(|| room.guild_id.to_string())
}

fn address_of(slug: &str, channel_id: ChannelId) -> String {
    format!("/public/g/{slug}/c/{channel_id}")
}

async fn drawn(state: &AppState, room: &Room, cursor: Cursor) -> sqlx::Result<String> {
    let pool = &state.db.pool;
    let wanted = PAGE_SIZE as i64 + 1;
    let mut listed = public_web::page(pool, room.channel_id, cursor, wanted).await?;
    let more = listed.len() > PAGE_SIZE;
    if more {
        match cursor {
            Cursor::After(_) => listed.truncate(PAGE_SIZE),
            _ => {
                listed.remove(0);
            }
        }
    }
    let first = listed.first().map(|message| message.id);
    let last = listed.last().map(|message| message.id);
    let (older, newer) = match cursor {
        Cursor::Latest => (first.filter(|_| more), None),
        Cursor::Before(_) => (first.filter(|_| more), last),
        Cursor::After(_) => (first, last.filter(|_| more)),
    };
    let ids: Vec<MessageId> = listed.iter().map(|message| message.id).collect();
    let replied: Vec<MessageId> = listed
        .iter()
        .filter_map(|message| message.reply_to)
        .collect();
    let quoted = public_web::shown_among(pool, room.channel_id, &replied).await?;
    let extras = public_web::extras(pool, &ids).await?;
    let mut files: HashMap<MessageId, Vec<Item>> = HashMap::new();
    let mut described = Vec::new();
    for file in public_web::files(pool, &ids).await? {
        let size = file.width.zip(file.height);
        let item = match size.filter(|_| file.picture) {
            Some(_) if file.veiled => Item::VeiledPicture,
            Some((width, height)) => {
                described.extend(file.description.clone());
                Item::Picture(Picture {
                    id: file.id,
                    width,
                    height,
                    description: file.description,
                })
            }
            None => Item::OtherFile,
        };
        files.entry(file.message_id).or_default().push(item);
    }
    let words = lexicon(
        state,
        room,
        listed.iter().chain(quoted.values()),
        &described,
    )
    .await?;
    let entries = listed
        .into_iter()
        .map(|message| {
            let mut items = files.remove(&message.id).unwrap_or_default();
            let (poll, sticker) = extras.get(&message.id).copied().unwrap_or_default();
            items.extend(poll.then_some(Item::Poll));
            items.extend(sticker.then_some(Item::Sticker));
            let reply = message
                .reply_to
                .and_then(|id| quoted.get(&id))
                .map(|found| Quoted {
                    author: found.author_id.as_u64(),
                    content: found.content.clone(),
                    veiled: found.spoiler,
                });
            Entry {
                id: message.id,
                author: message.author_id.as_u64(),
                content: message.content,
                edited: message.edited,
                veiled: message.spoiler,
                reply,
                items,
            }
        })
        .collect();
    let address = address_of(&slug_of(room), room.channel_id);
    let sheet = Sheet {
        canonical: state
            .public_web
            .base
            .as_ref()
            .map(|base| format!("{base}{address}")),
        address,
        guild: room.guild_name.clone(),
        room: room.name.clone(),
        topic: room.topic.clone(),
        since: room.public_since,
        invitation: room.vanity.as_ref().map(|slug| format!("/invite/{slug}")),
        entries,
        older,
        newer,
        inner_page: cursor != Cursor::Latest,
    };
    Ok(public_page::document(&sheet, &words))
}

async fn lexicon<'a>(
    state: &AppState,
    room: &Room,
    messages: impl Iterator<Item = &'a PageMessage>,
    described: &[String],
) -> sqlx::Result<Lexicon> {
    let pool = &state.db.pool;
    let messages: Vec<&PageMessage> = messages.collect();
    let contents = messages.iter().map(|message| message.content.as_str());
    let mut handles = public_page::written_handles(contents.clone());
    handles.extend(public_page::handles(
        described
            .iter()
            .map(String::as_str)
            .chain([room.topic.as_str()]),
    ));
    let accounts = public_web::shown_accounts(pool, room.guild_id, &handles).await?;
    let mut people: HashSet<UserId> = messages.iter().map(|message| message.author_id).collect();
    people.extend(accounts.values().copied());
    for content in contents {
        for reference in super::mention_scan::references(content) {
            if let super::mention_scan::Reference::User(id) = reference {
                people.insert(UserId::from_u64(id));
            }
        }
    }
    let people: Vec<UserId> = people.into_iter().collect();
    Ok(Lexicon {
        names: public_web::names(pool, room.guild_id, &people)
            .await?
            .into_iter()
            .map(|(id, name)| (id.as_u64(), name))
            .collect(),
        rooms: public_web::room_names(pool, room.guild_id)
            .await?
            .into_iter()
            .map(|(id, name)| (id.as_u64(), name))
            .collect(),
        accounts: accounts
            .into_iter()
            .map(|(name, id)| (name, id.as_u64()))
            .collect(),
        hosts: state.public_web.hosts.clone(),
    })
}

fn picture_name(content_type: &str) -> Option<(&'static str, &'static str)> {
    match content_type {
        "image/png" => Some(("image/png", "inline; filename=\"image.png\"")),
        "image/jpeg" => Some(("image/jpeg", "inline; filename=\"image.jpg\"")),
        "image/webp" => Some(("image/webp", "inline; filename=\"image.webp\"")),
        "image/gif" => Some(("image/gif", "inline; filename=\"image.gif\"")),
        _ => None,
    }
}

async fn picture(
    State(state): State<AppState>,
    Path(attachment_id): Path<String>,
    request: Request,
) -> Result<Response, StatusCode> {
    let id: AttachmentId = id_of(&attachment_id).ok_or(StatusCode::NOT_FOUND)?;
    let found = public_web::picture(&state.db.pool, id)
        .await
        .map_err(unread)?
        .filter(|found| crate::storage::local_fs::is_plain_name(&found.stored_name))
        .ok_or(StatusCode::NOT_FOUND)?;
    let (content_type, disposition) =
        picture_name(&found.content_type).ok_or(StatusCode::NOT_FOUND)?;
    let path = state.config.attachment_dir.join(&found.stored_name);
    let served = match ServeFile::new(&path).oneshot(request).await {
        Ok(served) => served,
        Err(never) => match never {},
    };
    let mut response = served.map(axum::body::Body::new);
    let headers: &mut HeaderMap = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(CONTENT_DISPOSITION, HeaderValue::from_static(disposition));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(PICTURE_POLICY),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(PAGE_CACHE));
    headers.insert(ROBOTS_TAG, HeaderValue::from_static("noindex"));
    Ok(response.into_response())
}

async fn sitemap(State(state): State<AppState>) -> Result<Response, StatusCode> {
    let base = state.public_web.base.clone().ok_or(StatusCode::NOT_FOUND)?;
    let rooms = public_web::sitemap(&state.db.pool, SITEMAP_MAX)
        .await
        .map_err(unread)?;
    if rooms.is_empty() {
        return Err(StatusCode::NOT_FOUND);
    }
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for (slug, channel_id) in rooms {
        let address = format!("{base}{}", address_of(&slug, channel_id));
        let _ = writeln!(
            xml,
            "<url><loc>{}</loc></url>",
            crate::app::escape_attribute(&address)
        );
    }
    xml.push_str("</urlset>\n");
    Ok((
        [
            (
                CONTENT_TYPE,
                HeaderValue::from_static("application/xml; charset=utf-8"),
            ),
            (
                CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(PAGE_POLICY),
            ),
            (CACHE_CONTROL, HeaderValue::from_static(PAGE_CACHE)),
        ],
        xml,
    )
        .into_response())
}

async fn robots(State(state): State<AppState>) -> Response {
    let mut text = String::from("User-agent: *\nDisallow: /api/\n");
    let listed = state.public_web.available
        && public_web::sitemap(&state.db.pool, 1)
            .await
            .is_ok_and(|rooms| !rooms.is_empty());
    if let Some(base) = state.public_web.base.as_ref().filter(|_| listed) {
        let _ = writeln!(text, "Sitemap: {base}/public/sitemap.xml");
    }
    (
        [
            (
                CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            ),
            (CACHE_CONTROL, HeaderValue::from_static(PAGE_CACHE)),
        ],
        text,
    )
        .into_response()
}

pub(super) async fn follow(state: &AppState, guild_id: GuildId) {
    let closed = match public_web::take_closed(&state.db.pool, guild_id).await {
        Ok(closed) => closed,
        Err(error) => {
            tracing::warn!(%error, "closed public channels could not be read");
            return;
        }
    };
    if closed.is_empty() {
        return;
    }
    for channel_id in closed {
        announce_room(state, channel_id).await;
    }
    announce_settings(state, guild_id);
}

async fn announce_room(state: &AppState, channel_id: ChannelId) {
    match channels::get(&state.db.pool, channel_id).await {
        Ok(Some(channel)) => super::channels::announce_update(state, &channel).await,
        Ok(None) => {}
        Err(error) => tracing::warn!(%error, "a public channel could not be announced"),
    }
}

fn announce_settings(state: &AppState, guild_id: GuildId) {
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_PUBLIC_WEB_UPDATE,
        GatewayEvent::payload(&PublicWebEvent { guild_id }),
    ));
}

async fn settings_view(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<PublicWebSettings> {
    let pool = &state.db.pool;
    let stored = public_web::state_of(pool, guild_id).await?;
    let listed: HashSet<ChannelId> = roles::listed_channel_ids(pool, guild_id, user_id)
        .await?
        .ok_or(AppError::NotFound)?
        .into_iter()
        .collect();
    let mut open: HashMap<ChannelId, i64> = public_web::open_rooms(pool, guild_id)
        .await?
        .into_iter()
        .map(|room| (room.channel_id, room.public_since))
        .collect();
    let eligible: HashSet<ChannelId> = public_web::eligible_ids(pool, guild_id)
        .await?
        .into_iter()
        .collect();
    let mut shown = Vec::new();
    for channel in channels::list_guild(pool, guild_id).await? {
        if channel.kind != ChannelType::Text || !listed.contains(&channel.id) {
            continue;
        }
        let public_since = open.remove(&channel.id);
        shown.push(PublicWebChannel {
            channel_id: channel.id,
            open: public_since.is_some(),
            public_since,
            obstacle: if channel.nsfw {
                Some(PublicWebObstacle::AgeLimited)
            } else if eligible.contains(&channel.id) {
                None
            } else {
                Some(PublicWebObstacle::Private)
            },
        });
    }
    let vanity = vanities::of_guild(pool, guild_id, now()).await?.slug;
    Ok(PublicWebSettings {
        guild_id,
        available: state.public_web.available,
        enabled: stored.enabled,
        slug: vanity
            .clone()
            .filter(|slug| !numeric_slug(slug))
            .unwrap_or_else(|| guild_id.to_string()),
        invited: vanity.is_some(),
        channels: shown,
        concealed: u32::try_from(open.len()).unwrap_or(u32::MAX),
        updated_at: stored.updated_at,
    })
}

async fn require_manager(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<()> {
    require_permission(state, guild_id, user_id, Permissions::MANAGE_GUILD).await
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<PublicWebSettings>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    Ok(Json(settings_view(&state, guild_id, user.id).await?))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdatePublicWebRequest>,
) -> AppResult<Json<PublicWebSettings>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    state.throttle(&format!("public-web:{}", user.id), CHANGE_LIMIT, MINUTE)?;
    if body.enabled && !state.public_web.available {
        return Err(refused(PUBLIC_WEB_OFF_CODE, PUBLIC_WEB_OFF));
    }
    let pool = &state.db.pool;
    let before = public_web::state_of(pool, guild_id).await?;
    let version = next_version(now(), before.updated_at);
    if !public_web::set_enabled(pool, guild_id, body.enabled, body.updated_at, version).await? {
        return Err(super::guide::settings_changed());
    }
    follow(&state, guild_id).await;
    if before.enabled != body.enabled {
        Audit::new(guild_id, user.id, AuditActionType::PublicWebUpdate)
            .changes(serde_json::json!({
                "enabled": { "old": before.enabled, "new": body.enabled },
            }))
            .record(&state)
            .await;
        announce_settings(&state, guild_id);
    }
    Ok(Json(settings_view(&state, guild_id, user.id).await?))
}

pub async fn update_channel(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, channel_id)): Path<(u64, u64)>,
    Json(body): Json<UpdatePublicChannelRequest>,
) -> AppResult<Json<PublicWebSettings>> {
    let guild_id = GuildId::from_u64(guild_id);
    let channel_id = ChannelId::from_u64(channel_id);
    require_manager(&state, guild_id, user.id).await?;
    state.throttle(&format!("public-web:{}", user.id), CHANGE_LIMIT, MINUTE)?;
    let pool = &state.db.pool;
    let visible = roles::listed_channel_ids(pool, guild_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?
        .contains(&channel_id);
    if !visible {
        return Err(AppError::NotFound);
    }
    if body.open && !state.public_web.available {
        return Err(refused(PUBLIC_WEB_OFF_CODE, PUBLIC_WEB_OFF));
    }
    let before = public_web::is_open(pool, channel_id).await?;
    let stored = public_web::state_of(pool, guild_id).await?;
    let outcome = public_web::switch(
        pool,
        Switch {
            guild_id,
            channel_id,
            open: body.open,
            opened_id: state.next_id().await,
            read: body.updated_at,
            version: next_version(now(), stored.updated_at),
            now: now(),
        },
    )
    .await?;
    match outcome {
        Opening::Done => {}
        Opening::Stale => return Err(super::guide::settings_changed()),
        Opening::Off => return Err(refused(PUBLIC_WEB_OFF_CODE, PUBLIC_WEB_OFF)),
        Opening::Private => return Err(refused(PUBLIC_WEB_PRIVATE_CODE, PUBLIC_WEB_PRIVATE)),
    }
    follow(&state, guild_id).await;
    if before != body.open {
        if body.open {
            announce_room(&state, channel_id).await;
        }
        Audit::new(guild_id, user.id, AuditActionType::PublicWebUpdate)
            .target(channel_id)
            .changes(serde_json::json!({
                "channel_id": channel_id,
                "open": { "old": before, "new": body.open },
            }))
            .record(&state)
            .await;
        announce_settings(&state, guild_id);
    }
    Ok(Json(settings_view(&state, guild_id, user.id).await?))
}

async fn name_view(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<PublicName> {
    let pool = &state.db.pool;
    let (shown, name) = public_web::shows_name(pool, guild_id, user_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(PublicName {
        guild_id,
        shown,
        name,
        sheltered: safety::is_protected(pool, user_id).await?,
    })
}

pub async fn own_name(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<PublicName>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(name_view(&state, guild_id, user.id).await?))
}

pub async fn update_name(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdatePublicNameRequest>,
) -> AppResult<Json<PublicName>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    state.throttle(&format!("public-name:{}", user.id), CHANGE_LIMIT, MINUTE)?;
    if !public_web::set_name_shown(&state.db.pool, guild_id, user.id, body.shown, now()).await? {
        return Err(refused(PUBLIC_NAME_SHELTERED_CODE, PUBLIC_NAME_SHELTERED));
    }
    Ok(Json(name_view(&state, guild_id, user.id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_pages_need_an_explicit_yes() {
        for no in ["", "0", "false", " off ", "NO"] {
            assert!(!switch_value(no).expect("a no"), "{no}");
        }
        for yes in ["1", "true", " On ", "yes"] {
            assert!(switch_value(yes).expect("a yes"), "{yes}");
        }
        assert!(switch_value("peut-être").is_err());
        assert!(!PublicWeb::default().available);
    }

    #[test]
    fn addresses_come_from_the_settings_and_never_from_a_request() {
        let named = PublicWeb::new(true, Some("https://Chat.example.org:8443/"), "10.0.0.2");
        assert_eq!(named.base.as_deref(), Some("https://Chat.example.org:8443"));
        assert_eq!(named.hosts, ["chat.example.org", "10.0.0.2"]);
        let plain = PublicWeb::new(true, None, "Chat.Example.org");
        assert_eq!(plain.base.as_deref(), Some("https://chat.example.org"));
        assert_eq!(plain.hosts, ["chat.example.org"]);
        assert_eq!(PublicWeb::new(true, None, "").base, None);
    }

    #[test]
    fn cursors_and_identifiers_are_plain_numbers() {
        assert_eq!(cursor_of(None), Some(Cursor::Latest));
        assert_eq!(cursor_of(Some("utm=1")), Some(Cursor::Latest));
        assert_eq!(
            cursor_of(Some("avant=12")),
            Some(Cursor::Before(MessageId::from_u64(12)))
        );
        assert_eq!(
            cursor_of(Some("apres=7")),
            Some(Cursor::After(MessageId::from_u64(7)))
        );
        for bad in ["avant=", "avant=-1", "apres=a", "avant=9223372036854775808"] {
            assert_eq!(cursor_of(Some(bad)), None, "{bad}");
        }
        assert_eq!(id_of("007"), None);
        assert_eq!(id_of("9223372036854775808"), None);
        assert_eq!(id_of("7"), Some(Snowflake::from_u64(7)));
    }

    #[test]
    fn a_missing_page_is_short_and_kept_out_of_search_engines() {
        let answer = nowhere();
        assert_eq!(answer.status(), StatusCode::NOT_FOUND);
        assert_eq!(answer.headers()[ROBOTS_TAG], "noindex");
        assert_eq!(answer.headers()[CACHE_CONTROL], "no-store");
        assert!(NOWHERE.len() < 400);
        assert!(!NOWHERE.contains("<script"));
        for format in ["image/svg+xml", "text/html", "application/pdf"] {
            assert_eq!(picture_name(format), None);
        }
    }
}
