use super::profile_media::serve_public;
use crate::error::{AppError, AppResult};
use crate::maintenance::embed_thumb_dir;
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::unfurl::{
    is_thumb_name, render_thumbnail, thumb_content_type, youtube_video_id, ImageSource, Network,
    Unfurled, Unfurler, THUMB_STEM_CHARS,
};
use axum::extract::{Path, Query, Request, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::HeaderValue;
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use rcord_db::repos::instance;
use rcord_db::repos::link_previews::{self, StoredPreview, StoredThumb};
use rcord_proto::embed::{
    youtube_watch_url, Embed, EmbedThumbnail, EMBED_THUMB_ROUTE, EMBED_URL_MAX_CHARS,
    MAX_EMBEDS_PER_MESSAGE,
};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::layout::is_laid_out;
use rcord_proto::rest::Message;
use rcord_proto::social::DmMessage;
use rcord_proto::voice::{constant_time_eq, hmac_sha256};
use reqwest::Url;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::Semaphore;

pub const PREVIEW_TTL_SECS: i64 = 86_400;
pub const FAILURE_TTL_SECS: i64 = 600;
pub const RESOLVE_SLOTS: usize = 4;
pub const QUEUE_MAX: usize = 64;
pub const THUMB_CACHE: &str = "private, max-age=86400";
const USER_LIMIT: u32 = 30;
const USER_WINDOW: Duration = Duration::from_secs(60);
const HOST_LIMIT: u32 = 20;
const HOST_WINDOW: Duration = Duration::from_secs(60);
const THUMB_CONTEXT: &[u8] = b"rcord.embed.thumb.v2";
pub const THUMB_WEEK_SECS: u64 = 7 * 86_400;
const SIGNATURE_BYTES: usize = 16;
const SCHEME: &str = "https://";
const URL_STOPS: [char; 6] = ['<', '>', '"', '\'', '`', '|'];
const TRAILING_PUNCTUATION: [char; 10] = ['.', ',', ';', ':', '!', '?', '\'', '"', ')', ']'];
const CODE_FENCE: &str = "```";
const SPOILER: &str = "||";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRef {
    pub url: String,
    pub key: String,
    pub hash: String,
    pub target: Url,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmbedTarget {
    Channel {
        guild_id: GuildId,
        channel_id: ChannelId,
        message_id: MessageId,
    },
    Dm {
        dm_id: ChannelId,
        message_id: MessageId,
    },
}

pub(super) trait Embeddable {
    fn text(&self) -> &str;
    fn hides_embeds(&self) -> bool;
    fn show(&mut self, embeds: Vec<Embed>);
}

impl Embeddable for Message {
    fn text(&self) -> &str {
        &self.content
    }

    fn hides_embeds(&self) -> bool {
        self.embeds_suppressed || is_laid_out(self.flags)
    }

    fn show(&mut self, embeds: Vec<Embed>) {
        self.embeds = embeds;
    }
}

impl Embeddable for DmMessage {
    fn text(&self) -> &str {
        &self.content
    }

    fn hides_embeds(&self) -> bool {
        self.embeds_suppressed || is_laid_out(self.flags)
    }

    fn show(&mut self, embeds: Vec<Embed>) {
        self.embeds = embeds;
    }
}

pub struct EmbedService {
    unfurler: Unfurler,
    slots: Semaphore,
    queued: AtomicUsize,
    gates: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl EmbedService {
    pub fn new(network: Network) -> Self {
        Self::with_unfurler(Unfurler::new(network))
    }

    pub fn with_unfurler(unfurler: Unfurler) -> Self {
        Self {
            unfurler,
            slots: Semaphore::new(RESOLVE_SLOTS),
            queued: AtomicUsize::new(0),
            gates: Mutex::new(HashMap::new()),
        }
    }

    pub fn unfurler(&self) -> &Unfurler {
        &self.unfurler
    }

    pub fn queued(&self) -> usize {
        self.queued.load(Ordering::SeqCst)
    }

    fn gate(&self, hash: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut gates = self.gates.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(gates.entry(hash.to_string()).or_default())
    }

    fn release(&self, hash: &str, gate: Arc<tokio::sync::Mutex<()>>) {
        let mut gates = self.gates.lock().unwrap_or_else(PoisonError::into_inner);
        if Arc::strong_count(&gate) <= 2 {
            gates.remove(hash);
        }
    }
}

fn hidden_span(text: &str) -> Option<usize> {
    if let Some(body) = text.strip_prefix(CODE_FENCE) {
        if let Some(end) = body.find(CODE_FENCE) {
            return Some(CODE_FENCE.len() + end + CODE_FENCE.len());
        }
    }
    if let Some(body) = text.strip_prefix('`') {
        return body
            .find(['`', '\n'])
            .filter(|end| *end > 0 && body[*end..].starts_with('`'))
            .map(|end| 1 + end + 1);
    }
    let body = text.strip_prefix(SPOILER)?;
    let first = body.chars().next()?.len_utf8();
    body[first..]
        .find(SPOILER)
        .map(|end| SPOILER.len() + first + end + SPOILER.len())
}

fn visible_text(content: &str) -> String {
    let mut visible = String::with_capacity(content.len());
    let mut at = 0;
    while let Some(character) = content[at..].chars().next() {
        match hidden_span(&content[at..]) {
            Some(length) => {
                visible.push(' ');
                at += length;
            }
            None => {
                visible.push(character);
                at += character.len_utf8();
            }
        }
    }
    visible
}

fn trim_url(candidate: &str) -> &str {
    let kept = candidate.trim_end_matches(TRAILING_PUNCTUATION);
    let mut unbalanced = kept.matches('(').count() as i64 - kept.matches(')').count() as i64;
    let mut end = kept.len();
    for character in candidate[kept.len()..].chars() {
        if character != ')' || unbalanced <= 0 {
            break;
        }
        end += 1;
        unbalanced -= 1;
    }
    &candidate[..end]
}

fn link_of(text: &str, own_host: &str) -> Option<LinkRef> {
    if text.chars().count() > EMBED_URL_MAX_CHARS {
        return None;
    }
    let parsed = Url::parse(text).ok()?;
    let host = parsed.host_str().filter(|host| !host.is_empty())?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || host.eq_ignore_ascii_case(own_host)
    {
        return None;
    }
    let mut target = parsed.clone();
    target.set_fragment(None);
    let key = match youtube_video_id(&target) {
        Some(video_id) => youtube_watch_url(&video_id),
        None => target.to_string(),
    };
    Some(LinkRef {
        url: parsed.to_string(),
        hash: link_previews::url_hash(&key),
        key,
        target,
    })
}

pub fn links_in(content: &str, own_host: &str) -> Vec<LinkRef> {
    let mut links: Vec<LinkRef> = Vec::new();
    if !content.contains(SCHEME) {
        return links;
    }
    let visible = visible_text(content);
    let mut at = 0;
    while let Some(found) = visible[at..].find(SCHEME) {
        let start = at + found;
        let before = visible[..start].chars().next_back();
        let run = &visible[start..];
        let length = run
            .find(|character: char| character.is_whitespace() || URL_STOPS.contains(&character))
            .unwrap_or(run.len());
        at = start + length.max(SCHEME.len());
        let glued = before.is_some_and(|character| character.is_alphanumeric() || character == '_');
        let bracketed = before == Some('<') && run[length..].starts_with('>');
        if glued || bracketed {
            continue;
        }
        let Some(link) = link_of(trim_url(&run[..length]), own_host) else {
            continue;
        };
        if links.iter().any(|known| known.url == link.url) {
            continue;
        }
        links.push(link);
        if links.len() == MAX_EMBEDS_PER_MESSAGE {
            break;
        }
    }
    links
}

pub fn thumb_signature(secret: &str, name: &str, week: u64) -> String {
    let mac = hmac_sha256(
        secret.as_bytes(),
        &[THUMB_CONTEXT, &[0], &week.to_be_bytes(), name.as_bytes()],
    );
    hex::encode(&mac[..SIGNATURE_BYTES])
}

pub fn thumb_path(secret: &str, name: &str, now_secs: u64) -> String {
    format!(
        "{EMBED_THUMB_ROUTE}{name}?sig={}",
        thumb_signature(secret, name, now_secs / THUMB_WEEK_SECS)
    )
}

fn thumb_signed(secret: &str, name: &str, signature: &str, now_secs: u64) -> bool {
    let week = now_secs / THUMB_WEEK_SECS;
    [week, week.saturating_sub(1)].into_iter().any(|week| {
        let expected = thumb_signature(secret, name, week);
        constant_time_eq(expected.as_bytes(), signature.as_bytes())
    })
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn embed_of(state: &AppState, link: &LinkRef, preview: &StoredPreview) -> Embed {
    Embed {
        url: link.url.clone(),
        kind: preview.kind,
        provider: preview.provider,
        site_name: preview.site_name.clone(),
        author_name: preview.author_name.clone(),
        title: preview.title.clone(),
        description: preview.description.clone(),
        theme_color: preview.theme_color.clone(),
        video_id: preview.video_id.clone(),
        thumbnail: preview.thumb.as_ref().map(|thumb| EmbedThumbnail {
            url: thumb_path(
                &state.config.attachment_url_secret,
                &thumb.name,
                AppState::now_secs(),
            ),
            width: thumb.width,
            height: thumb.height,
        }),
    }
}

pub(super) async fn attach<M: Embeddable>(
    state: &AppState,
    listed: &mut [M],
) -> AppResult<Vec<LinkRef>> {
    let own_host = state.config.public_host.as_str();
    let found: Vec<Vec<LinkRef>> = listed
        .iter()
        .map(|message| {
            if message.hides_embeds() {
                Vec::new()
            } else {
                links_in(message.text(), own_host)
            }
        })
        .collect();
    let pool = &state.db.pool;
    let wanted = found.iter().any(|links| !links.is_empty())
        && instance::settings(pool).await?.link_previews_enabled;
    if !wanted {
        for message in listed {
            message.show(Vec::new());
        }
        return Ok(Vec::new());
    }
    let mut hashes: Vec<String> = found
        .iter()
        .flatten()
        .map(|link| link.hash.clone())
        .collect();
    hashes.sort_unstable();
    hashes.dedup();
    let known = link_previews::by_hashes(pool, &hashes).await?;
    let now = now_secs();
    let mut missing: Vec<LinkRef> = Vec::new();
    for (message, links) in listed.iter_mut().zip(found) {
        let mut embeds = Vec::with_capacity(links.len());
        for link in links {
            let preview = known.get(&link.hash);
            if let Some(preview) = preview.filter(|preview| !preview.is_blank()) {
                embeds.push(embed_of(state, &link, preview));
            }
            let fresh = preview.is_some_and(|preview| preview.is_fresh(now));
            if !fresh && !missing.iter().any(|queued| queued.hash == link.hash) {
                missing.push(link);
            }
        }
        message.show(embeds);
    }
    Ok(missing)
}

async fn thumbnail(state: &AppState, link: &LinkRef, source: ImageSource) -> Option<StoredThumb> {
    let bytes = match state.embeds.unfurler.image(source).await {
        Ok(bytes) => bytes,
        Err(refusal) => {
            tracing::debug!(%refusal, "link preview thumbnail unavailable");
            return None;
        }
    };
    let stem = link.hash.get(..THUMB_STEM_CHARS)?;
    let rendered = render_thumbnail(
        &embed_thumb_dir(&state.config),
        stem,
        bytes,
        Arc::clone(&state.image_jobs),
    )
    .await;
    match rendered {
        Ok(rendered) => Some(StoredThumb {
            name: rendered.name,
            width: rendered.width,
            height: rendered.height,
        }),
        Err(refusal) => {
            tracing::debug!(%refusal, "link preview thumbnail refused");
            None
        }
    }
}

async fn stored(state: &AppState, link: &LinkRef, unfurled: Unfurled, now: i64) -> StoredPreview {
    let Unfurled {
        site_name,
        author_name,
        title,
        description,
        theme_color,
        kind,
        provider,
        video_id,
        image,
    } = unfurled;
    let thumb = match image {
        Some(source) => thumbnail(state, link, source).await,
        None => None,
    };
    StoredPreview {
        url_hash: link.hash.clone(),
        url: link.key.clone(),
        site_name,
        author_name,
        title,
        description,
        theme_color,
        kind,
        provider,
        video_id,
        thumb,
        fetched_at: now,
        expires_at: now + PREVIEW_TTL_SECS,
    }
}

async fn refresh(state: &AppState, link: &LinkRef) -> AppResult<bool> {
    let pool = &state.db.pool;
    let now = now_secs();
    let known = link_previews::get(pool, &link.hash).await?;
    if let Some(fresh) = known.as_ref().filter(|preview| preview.is_fresh(now)) {
        return Ok(!fresh.is_blank());
    }
    let host = link.target.host_str().unwrap_or_default();
    let shown_before = known.as_ref().is_some_and(|preview| !preview.is_blank());
    if !state
        .rate_limiter
        .allow(&format!("unfurl:host:{host}"), HOST_LIMIT, HOST_WINDOW)
    {
        return Ok(shown_before);
    }
    let Ok(_slot) = state.embeds.slots.acquire().await else {
        return Ok(shown_before);
    };
    let preview = match state.embeds.unfurler.unfurl(&link.target).await {
        Ok(unfurled) => stored(state, link, unfurled, now).await,
        Err(refusal) => {
            tracing::debug!(%refusal, "link preview unavailable");
            match known {
                Some(previous) if !previous.is_blank() => StoredPreview {
                    expires_at: now + FAILURE_TTL_SECS,
                    ..previous
                },
                _ => StoredPreview::blank(&link.key, now, now + FAILURE_TTL_SECS),
            }
        }
    };
    let replaced = link_previews::upsert(pool, &preview).await?;
    if let Some(stale) = replaced.stale_thumb {
        local_fs::remove_all(&embed_thumb_dir(&state.config), &[stale]).await;
    }
    Ok(!preview.is_blank())
}

async fn resolve(state: &AppState, link: &LinkRef) -> bool {
    let gate = state.embeds.gate(&link.hash);
    let outcome = {
        let _held = gate.lock().await;
        refresh(state, link).await
    };
    state.embeds.release(&link.hash, gate);
    match outcome {
        Ok(shown) => shown,
        Err(error) => {
            tracing::warn!(%error, "link preview could not be stored");
            false
        }
    }
}

pub(super) fn schedule(
    state: &AppState,
    target: EmbedTarget,
    author: UserId,
    missing: Vec<LinkRef>,
) {
    let admitted: Vec<LinkRef> = missing
        .into_iter()
        .filter(|_| {
            state
                .rate_limiter
                .allow(&format!("unfurl:user:{author}"), USER_LIMIT, USER_WINDOW)
        })
        .collect();
    if admitted.is_empty() {
        return;
    }
    if state.embeds.queued.fetch_add(1, Ordering::SeqCst) >= QUEUE_MAX {
        state.embeds.queued.fetch_sub(1, Ordering::SeqCst);
        tracing::debug!("link preview queue is full: previews skipped for one message");
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let mut shown = false;
        for link in &admitted {
            shown |= resolve(&state, link).await;
        }
        state.embeds.queued.fetch_sub(1, Ordering::SeqCst);
        if !shown {
            return;
        }
        let announced = match target {
            EmbedTarget::Channel {
                guild_id,
                channel_id,
                message_id,
            } => super::messages::announce_embeds(&state, guild_id, channel_id, message_id).await,
            EmbedTarget::Dm { dm_id, message_id } => {
                super::dms::announce_embeds(&state, dm_id, message_id).await
            }
        };
        if let Err(error) = announced {
            tracing::warn!(%error, "link preview could not be announced");
        }
    });
}

#[derive(Debug, Deserialize)]
pub struct ThumbQuery {
    #[serde(default)]
    sig: String,
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/embeds/thumb/{name}", get(serve_thumb))
}

pub async fn serve_thumb(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Query(query): Query<ThumbQuery>,
    request: Request,
) -> AppResult<Response> {
    if !is_thumb_name(&name) {
        return Err(AppError::NotFound);
    }
    let secret = &state.config.attachment_url_secret;
    if !thumb_signed(secret, &name, &query.sig, AppState::now_secs()) {
        return Err(AppError::NotFound);
    }
    let path = embed_thumb_dir(&state.config).join(&name);
    let mut response = serve_public(&path, thumb_content_type(&name), request).await?;
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static(THUMB_CACHE));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "chat.example.net";

    fn urls(content: &str) -> Vec<String> {
        links_in(content, OWN)
            .into_iter()
            .map(|link| link.url)
            .collect()
    }

    #[test]
    fn links_are_found_like_the_interface_finds_them() {
        assert_eq!(
            urls("regarde https://example.org/a?b=1#c, puis (https://example.org/wiki/Rust_(langage))."),
            [
                "https://example.org/a?b=1#c",
                "https://example.org/wiki/Rust_(langage)"
            ]
        );
        assert_eq!(urls("https://example.org"), ["https://example.org/"]);
        assert_eq!(
            urls("fin de phrase https://example.org/page. Suite"),
            ["https://example.org/page"]
        );
        assert_eq!(
            urls("« https://example.org/page »"),
            ["https://example.org/page"]
        );
        assert_eq!(
            urls("https://example.org/a|https://example.org/b"),
            ["https://example.org/a", "https://example.org/b"]
        );
        assert!(urls("aucun lien ici").is_empty());
        assert!(urls("http://example.org/ en clair").is_empty());
        assert!(urls("ftp://example.org/ et rcord://invite/abc").is_empty());
        assert!(urls("collehttps://example.org/").is_empty());
        assert!(urls("mot_https://example.org/").is_empty());
        assert!(urls("https://").is_empty());
        assert!(urls("https://user:secret@example.org/").is_empty());
        assert!(urls(&format!("https://{OWN}/invite/abcdef")).is_empty());
        assert!(urls(&format!("https://{}/x", OWN.to_uppercase())).is_empty());
        assert!(urls(&format!("https://example.org/{}", "a".repeat(2_000))).is_empty());
    }

    #[test]
    fn code_spoilers_and_bracketed_links_stay_without_preview() {
        assert!(urls("`https://example.org/a`").is_empty());
        assert!(urls("```\nhttps://example.org/a\n```").is_empty());
        assert!(urls("||https://example.org/a||").is_empty());
        assert!(urls("<https://example.org/a>").is_empty());
        assert_eq!(
            urls("`code` https://example.org/a ||secret https://example.org/b|| <https://example.org/c> https://example.org/d"),
            ["https://example.org/a", "https://example.org/d"]
        );
        assert_eq!(
            urls("``` jamais fermé https://example.org/a"),
            ["https://example.org/a"]
        );
        assert_eq!(
            urls("`pas fermé https://example.org/a"),
            ["https://example.org/a"]
        );
        assert_eq!(
            urls("|| pas fermé https://example.org/a"),
            ["https://example.org/a"]
        );
        assert_eq!(
            urls("<https://example.org/a et https://example.org/b>"),
            ["https://example.org/a", "https://example.org/b"]
        );
    }

    #[test]
    fn at_most_three_distinct_links_are_previewed_per_message() {
        assert_eq!(
            urls("https://a.example/ https://a.example/ https://b.example/ https://c.example/ https://d.example/"),
            [
                "https://a.example/",
                "https://b.example/",
                "https://c.example/"
            ]
        );
        assert_eq!(MAX_EMBEDS_PER_MESSAGE, 3);
    }

    #[test]
    fn every_form_of_a_video_address_shares_one_cache_entry() {
        let forms = links_in(
            "https://youtu.be/dQw4w9WgXcQ?si=x https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s https://www.youtube.com/shorts/dQw4w9WgXcQ#top",
            OWN,
        );
        assert_eq!(forms.len(), 3);
        assert!(forms
            .iter()
            .all(|link| link.key == "https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(forms.iter().all(|link| link.hash == forms[0].hash));
        assert_eq!(
            forms[1].url,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s"
        );
        assert_eq!(
            forms[2].url,
            "https://www.youtube.com/shorts/dQw4w9WgXcQ#top"
        );
        let page = links_in("https://example.org/a?b=1#section", OWN).remove(0);
        assert_eq!(page.url, "https://example.org/a?b=1#section");
        assert_eq!(page.key, "https://example.org/a?b=1");
        assert_eq!(page.target.as_str(), "https://example.org/a?b=1");
        assert_eq!(
            page.hash,
            link_previews::url_hash("https://example.org/a?b=1")
        );
        assert_ne!(
            page.hash,
            links_in("https://example.org/a?b=2", OWN)[0].hash
        );
    }

    #[test]
    fn thumbnail_links_are_signed_with_the_instance_secret() {
        let name = "0123456789abcdef0123456789abcdef_jpg";
        let now = 10 * THUMB_WEEK_SECS + 5;
        let signature = thumb_signature("first secret of the instance", name, 10);
        assert_eq!(signature.len(), 32);
        assert_eq!(
            signature,
            thumb_signature("first secret of the instance", name, 10)
        );
        assert_ne!(
            signature,
            thumb_signature("another secret of the instance", name, 10)
        );
        assert_ne!(
            signature,
            thumb_signature("first secret of the instance", name, 11)
        );
        assert_ne!(
            signature,
            thumb_signature(
                "first secret of the instance",
                "0123456789abcdef0123456789abcdef",
                10
            )
        );
        for instant in [now, now + 86_400] {
            assert_eq!(
                thumb_path("first secret of the instance", name, instant),
                format!("/api/v1/embeds/thumb/{name}?sig={signature}"),
                "a browser keeps the picture for days"
            );
        }
        for (later, open) in [
            (0, true),
            (THUMB_WEEK_SECS, true),
            (2 * THUMB_WEEK_SECS, false),
        ] {
            assert_eq!(
                thumb_signed(
                    "first secret of the instance",
                    name,
                    &signature,
                    now + later
                ),
                open,
                "{later}"
            );
        }
    }

    #[test]
    fn concurrent_resolutions_of_one_address_share_a_gate() {
        let service = EmbedService::new(Network::Public);
        let first = service.gate("aa");
        let second = service.gate("aa");
        let other = service.gate("bb");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(!Arc::ptr_eq(&first, &other));
        service.release("aa", first);
        assert!(service.gates.lock().expect("gates").contains_key("aa"));
        service.release("aa", second);
        assert!(!service.gates.lock().expect("gates").contains_key("aa"));
        service.release("bb", other);
        assert!(service.gates.lock().expect("gates").is_empty());
        assert_eq!(service.queued(), 0);
        assert_eq!(RESOLVE_SLOTS, 4);
    }
}
