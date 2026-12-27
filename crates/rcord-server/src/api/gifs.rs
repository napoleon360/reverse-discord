use super::profile_media::MEDIA_POLICY;
use super::uploads::{present, url_scope};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gifs::{media_digest, media_path, media_token, media_url};
use crate::middleware::client_ip::ClientIp;
use crate::state::AppState;
use crate::storage::signed_url::UrlScope;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{delete, get};
use axum::{Extension, Json, Router};
use rcord_db::repos::attachments::{self, AttachmentScope, StoredAttachment};
use rcord_db::repos::chat::{self, FavoriteOutcome, StoredFavorite};
use rcord_db::repos::{dms, guilds, roles};
use rcord_proto::chat::{
    clean_gif_query, clean_gif_title, gif_favorite_key, is_gif_favorite_key, library_favorite_key,
    library_id_of, library_media_ref, AddGifFavorite, GifFavorite, GifFavoritesUpdateEvent,
    GifResult, GifSearch, GifSource, GIF_FAVORITES_MAX, GIF_FAVORITES_UPDATE, GIF_RESULTS_MAX,
};
use rcord_proto::ids::{AttachmentId, ChannelId, UserId};
use rcord_proto::Permissions;
use serde::Deserialize;
use std::time::Duration;

const SEARCH_LIMIT: u32 = 30;
const SEARCH_WINDOW: Duration = Duration::from_secs(60);
const FAVORITE_LIMIT: u32 = 30;
const FAVORITE_WINDOW: Duration = Duration::from_secs(60);
const MEDIA_LIMIT: u32 = 240;
const MEDIA_ADDRESS_LIMIT: u32 = 160;
const MEDIA_WINDOW: Duration = Duration::from_secs(60);
const MEDIA_CACHE: &str = "private, max-age=3600";
const GIF_TYPE: &str = "image/gif";
pub(super) const MEDIA_CACHE_CONTROL: &str = MEDIA_CACHE;

#[derive(Debug, Default, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    pub q: String,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/gifs/search", get(search))
        .route("/gifs/media/{token}", get(media))
        .route("/users/@me/gif-favorites", get(favorites).put(add_favorite))
        .route("/users/@me/gif-favorites/{key}", delete(remove_favorite))
}

async fn visible_channels(state: &AppState, user_id: UserId) -> AppResult<Vec<ChannelId>> {
    let pool = &state.db.pool;
    let mut visible = Vec::new();
    for guild in guilds::list_for_user(pool, user_id).await? {
        if let Some(channel_ids) = roles::visible_channel_ids(pool, guild.id, user_id).await? {
            visible.extend(channel_ids);
        }
    }
    Ok(visible)
}

pub(super) async fn readable_gif(
    state: &AppState,
    user_id: UserId,
    attachment_id: AttachmentId,
) -> AppResult<Option<(StoredAttachment, UrlScope)>> {
    let pool = &state.db.pool;
    let Some(stored) = attachments::get(pool, attachment_id).await? else {
        return Ok(None);
    };
    if stored.content_type.as_deref() != Some(GIF_TYPE) || stored.spoiler {
        return Ok(None);
    }
    let scope = match attachments::scope(pool, attachment_id).await? {
        Some(AttachmentScope::Channel {
            guild_id,
            channel_id,
        }) => roles::channel_permissions(pool, guild_id, channel_id, user_id)
            .await?
            .filter(|granted| granted.contains(Permissions::VIEW_CHANNEL))
            .map(|_| UrlScope::Guild(guild_id)),
        Some(AttachmentScope::Dm(dm_id)) => dms::is_recipient(pool, dm_id, user_id)
            .await?
            .then_some(UrlScope::Dm(dm_id)),
        _ => None,
    };
    Ok(scope.map(|scope| (stored, scope)))
}

pub(super) fn instance_result(
    state: &AppState,
    stored: &StoredAttachment,
    scope: UrlScope,
) -> GifResult {
    let presented = present(state, scope, stored);
    let title = clean_gif_title(
        stored
            .filename
            .strip_suffix(".gif")
            .unwrap_or(&stored.filename),
    );
    GifResult {
        key: gif_favorite_key(Some(stored.id), None),
        title,
        url: presented.url.clone(),
        preview_url: presented.url,
        width: stored.width.unwrap_or_default(),
        height: stored.height.unwrap_or_default(),
        source: GifSource::Instance,
        attachment_id: Some(stored.id),
        media: None,
        library_id: None,
        tags: Vec::new(),
        removable: false,
    }
}

pub async fn search(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<SearchQuery>,
) -> AppResult<Json<GifSearch>> {
    let cleaned = clean_gif_query(&query.q)
        .ok_or_else(|| AppError::BadRequest("q must hold at most 64 characters".into()))?;
    state.throttle(
        &format!("gif-search:{}", user.id),
        SEARCH_LIMIT,
        SEARCH_WINDOW,
    )?;
    let channels = visible_channels(&state, user.id).await?;
    let found = chat::gif_attachments(
        &state.db.pool,
        user.id,
        &channels,
        &cleaned,
        GIF_RESULTS_MAX as i64 * 2,
    )
    .await?;
    let mut results: Vec<GifResult> = Vec::new();
    for (stored, guild_id) in found {
        if results.len() >= GIF_RESULTS_MAX {
            break;
        }
        let duplicate = results.iter().any(|known| {
            known.title
                == clean_gif_title(
                    stored
                        .filename
                        .strip_suffix(".gif")
                        .unwrap_or(&stored.filename),
                )
                && known.width == stored.width.unwrap_or_default()
                && known.height == stored.height.unwrap_or_default()
        });
        if duplicate {
            continue;
        }
        let scope = match guild_id {
            Some(guild_id) => UrlScope::Guild(guild_id),
            None => url_scope(
                attachments::scope(&state.db.pool, stored.id)
                    .await?
                    .as_ref(),
            ),
        };
        results.push(instance_result(&state, &stored, scope));
    }
    let provider = state.gifs.name().map(str::to_string);
    let library = super::gif_library::search_results(&state, user.id, &cleaned).await?;
    for found in library {
        if results.len() >= GIF_RESULTS_MAX {
            break;
        }
        results.push(found);
    }
    if provider.is_some() && !cleaned.is_empty() {
        let room = GIF_RESULTS_MAX
            .saturating_sub(results.len())
            .max(GIF_RESULTS_MAX / 2);
        let secret = &state.config.attachment_url_secret;
        match state.gifs.search(&state.outbound, &cleaned, room).await {
            Ok(found) => {
                for gif in found {
                    results.push(GifResult {
                        key: format!("p{}", gif.id),
                        title: gif.title,
                        url: media_path(secret, &gif.url),
                        preview_url: media_path(secret, &gif.preview),
                        width: gif.width,
                        height: gif.height,
                        source: GifSource::Provider,
                        attachment_id: None,
                        media: Some(media_token(secret, &gif.url)),
                        library_id: None,
                        tags: Vec::new(),
                        removable: false,
                    });
                }
            }
            Err(refusal) => {
                tracing::warn!(%refusal, "gif provider search failed");
            }
        }
    }
    Ok(Json(GifSearch { provider, results }))
}

pub async fn media(
    State(state): State<AppState>,
    client: Option<Extension<ClientIp>>,
    Path(token): Path<String>,
) -> AppResult<Response> {
    let url = media_url(&state.config.attachment_url_secret, &token, |url| {
        state.gifs.accepts(url)
    })
    .ok_or(AppError::NotFound)?;
    if let Some(Extension(ClientIp(Some(address)))) = client {
        state.throttle(
            &format!("gif-media:{address}"),
            MEDIA_ADDRESS_LIMIT,
            MEDIA_WINDOW,
        )?;
    }
    state.throttle("gif-media", MEDIA_LIMIT, MEDIA_WINDOW)?;
    let (bytes, content_type) = state
        .gifs
        .media(&state.outbound, &url)
        .await
        .map_err(|_| AppError::NotFound)?;
    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(MEDIA_POLICY),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(MEDIA_CACHE));
    Ok(response)
}

async fn present_favorite(
    state: &AppState,
    user_id: UserId,
    stored: StoredFavorite,
) -> AppResult<GifFavorite> {
    let secret = &state.config.attachment_url_secret;
    if let Some(library_id) = stored.media_url.as_deref().and_then(library_id_of) {
        let found = super::gif_library::present_one(state, user_id, library_id).await?;
        return Ok(GifFavorite {
            key: stored.key,
            title: stored.title,
            url: found.as_ref().map(|result| result.url.clone()),
            width: stored.width,
            height: stored.height,
            source: GifSource::Library,
            attachment_id: None,
            media: None,
            library_id: Some(library_id),
            added_at: stored.added_at,
            available: found.is_some(),
        });
    }
    let (url, source, media, available) = match (&stored.attachment_id, &stored.media_url) {
        (Some(id), _) => match readable_gif(state, user_id, *id).await? {
            Some((attachment, scope)) => (
                Some(present(state, scope, &attachment).url),
                GifSource::Instance,
                None,
                true,
            ),
            None => (None, GifSource::Instance, None, false),
        },
        (None, Some(url)) => {
            let live = state.gifs.name().is_some();
            (
                live.then(|| media_path(secret, url)),
                GifSource::Provider,
                Some(media_token(secret, url)),
                live,
            )
        }
        (None, None) => (None, GifSource::Instance, None, false),
    };
    Ok(GifFavorite {
        key: stored.key,
        title: stored.title,
        url,
        width: stored.width,
        height: stored.height,
        source,
        attachment_id: stored.attachment_id,
        media,
        library_id: None,
        added_at: stored.added_at,
        available,
    })
}

async fn listed(state: &AppState, user_id: UserId) -> AppResult<Vec<GifFavorite>> {
    let mut out = Vec::new();
    for stored in chat::gif_favorites(&state.db.pool, user_id).await? {
        out.push(present_favorite(state, user_id, stored).await?);
    }
    Ok(out)
}

async fn announce(state: &AppState, user_id: UserId) -> AppResult<Vec<GifFavorite>> {
    let favorites = listed(state, user_id).await?;
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        GIF_FAVORITES_UPDATE,
        GatewayEvent::payload(&GifFavoritesUpdateEvent {
            favorites: favorites.clone(),
        }),
    ));
    Ok(favorites)
}

pub async fn favorites(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<GifFavorite>>> {
    Ok(Json(listed(&state, user.id).await?))
}

pub async fn add_favorite(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<AddGifFavorite>,
) -> AppResult<(StatusCode, Json<Vec<GifFavorite>>)> {
    state.throttle(
        &format!("gif-favorite:{}", user.id),
        FAVORITE_LIMIT,
        FAVORITE_WINDOW,
    )?;
    let secret = state.config.attachment_url_secret.clone();
    let stored = match (body.attachment_id, body.media.as_deref(), body.library_id) {
        (None, None, Some(library_id)) => {
            let found = rcord_db::repos::gif_library::get(&state.db.pool, library_id)
                .await?
                .ok_or(AppError::NotFound)?;
            StoredFavorite {
                key: library_favorite_key(library_id),
                attachment_id: None,
                media_url: Some(library_media_ref(library_id)),
                title: clean_gif_title(body.title.as_deref().unwrap_or(&found.title)),
                width: found.width,
                height: found.height,
                added_at: AppState::now_secs() as i64,
            }
        }
        (Some(id), None, None) => {
            let (attachment, _) = readable_gif(&state, user.id, id)
                .await?
                .ok_or(AppError::NotFound)?;
            StoredFavorite {
                key: gif_favorite_key(Some(id), None),
                attachment_id: Some(id),
                media_url: None,
                title: clean_gif_title(
                    body.title.as_deref().unwrap_or(
                        attachment
                            .filename
                            .strip_suffix(".gif")
                            .unwrap_or(&attachment.filename),
                    ),
                ),
                width: attachment.width.unwrap_or_default(),
                height: attachment.height.unwrap_or_default(),
                added_at: AppState::now_secs() as i64,
            }
        }
        (None, Some(token), None) => {
            let url =
                media_url(&secret, token, |url| state.gifs.accepts(url)).ok_or_else(|| {
                    AppError::BadRequest("media must be a GIF token issued by this server".into())
                })?;
            StoredFavorite {
                key: gif_favorite_key(None, Some(&media_digest(&url))),
                attachment_id: None,
                media_url: Some(url),
                title: clean_gif_title(body.title.as_deref().unwrap_or("")),
                width: body.width.unwrap_or_default().min(4096),
                height: body.height.unwrap_or_default().min(4096),
                added_at: AppState::now_secs() as i64,
            }
        }
        _ => {
            return Err(AppError::BadRequest(
                "exactly one of attachment_id, media and library_id is required".into(),
            ))
        }
    };
    let outcome =
        chat::add_gif_favorite(&state.db.pool, user.id, &stored, GIF_FAVORITES_MAX).await?;
    let status = match outcome {
        FavoriteOutcome::Added => StatusCode::CREATED,
        FavoriteOutcome::Present => StatusCode::OK,
        FavoriteOutcome::Full => {
            return Err(AppError::BadRequest(format!(
                "a favorite list holds at most {GIF_FAVORITES_MAX} GIFs"
            )))
        }
    };
    let favorites = if outcome == FavoriteOutcome::Added {
        announce(&state, user.id).await?
    } else {
        listed(&state, user.id).await?
    };
    Ok((status, Json(favorites)))
}

pub async fn remove_favorite(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
) -> AppResult<Json<Vec<GifFavorite>>> {
    if !is_gif_favorite_key(&key) {
        return Err(AppError::NotFound);
    }
    state.throttle(
        &format!("gif-favorite:{}", user.id),
        FAVORITE_LIMIT,
        FAVORITE_WINDOW,
    )?;
    if !chat::remove_gif_favorite(&state.db.pool, user.id, &key).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(announce(&state, user.id).await?))
}
