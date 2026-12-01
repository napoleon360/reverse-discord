use super::gifs::{instance_result, readable_gif, MEDIA_CACHE_CONTROL};
use super::profile_media::{media_refusal, stage_field, MEDIA_POLICY};
use super::uploads::{invalid_multipart, io_failure, storage_admission, IMAGE_QUEUE_TIMEOUT};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::maintenance::{emoji_dir, UPLOAD_SUFFIX};
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::media::{self, Detected, ImageKind};
use crate::storage::signed_url;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::gif_library::{self as library, LibraryGif};
use rcord_proto::chat::{
    clean_gif_query, clean_gif_tags, clean_gif_title, gif_search_key, library_favorite_key,
    GifLibrary, GifLibraryMode, GifRecent, GifResult, GifSource, GIF_LIBRARY_CLOSED,
    GIF_LIBRARY_CLOSED_CODE, GIF_LIBRARY_MAX_BYTES, GIF_LIBRARY_PER_USER, GIF_RECENT_MAX,
};
use rcord_proto::ids::{AttachmentId, Snowflake, UserId};
use rcord_proto::voice::{constant_time_eq, hmac_sha256};
use rcord_proto::ProtoError;
use serde::Deserialize;
use std::time::Duration;

pub const MODE_VAR: &str = "RCORD_GIF_LIBRARY";
const STORED_PREFIX: &str = "gl_";
const MEDIA_CONTEXT: &[u8] = b"rcord.gif.library.v1";
const SIGNATURE_BYTES: usize = 16;
const FIELD_MAX_BYTES: usize = 512;
const LIST_LIMIT: u32 = 60;
const LIST_WINDOW: Duration = Duration::from_secs(60);
const IMPORT_LIMIT: u32 = 10;
const IMPORT_WINDOW: Duration = Duration::from_secs(3_600);
const USE_LIMIT: u32 = 60;
const USE_WINDOW: Duration = Duration::from_secs(60);
const MEDIA_LIMIT: u32 = 600;
const MEDIA_WINDOW: Duration = Duration::from_secs(60);
const LIBRARY_SHOWN: i64 = 48;
const SEARCH_SHOWN: i64 = 12;

#[derive(Debug, Default, Deserialize)]
pub struct LibraryQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub tag: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MediaQuery {
    exp: u64,
    sig: String,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/gifs/library",
            get(list)
                .post(import)
                .layer(DefaultBodyLimit::max(GIF_LIBRARY_MAX_BYTES + 64 * 1024)),
        )
        .route("/gifs/library/{gif_id}", axum::routing::delete(remove))
        .route("/gifs/library/{gif_id}/use", post(count_use))
        .route("/gifs/library/{gif_id}/media", get(media))
        .route("/gifs/recent", get(recent))
}

pub fn mode_from_env() -> anyhow::Result<GifLibraryMode> {
    let raw = std::env::var(MODE_VAR).unwrap_or_default();
    GifLibraryMode::parse(&raw)
        .ok_or_else(|| anyhow::anyhow!("{MODE_VAR} accepts members, admins or off"))
}

fn signature(secret: &str, id: Snowflake, exp: u64) -> Vec<u8> {
    hmac_sha256(
        secret.as_bytes(),
        &[
            MEDIA_CONTEXT,
            &id.as_u64().to_be_bytes(),
            &exp.to_be_bytes(),
        ],
    )[..SIGNATURE_BYTES]
        .to_vec()
}

fn media_path(state: &AppState, id: Snowflake) -> String {
    let secret = &state.config.attachment_url_secret;
    let exp = signed_url::expiry(AppState::now_secs(), state.config.attachment_url_ttl_secs);
    format!(
        "/api/v1/gifs/library/{id}/media?exp={exp}&sig={}",
        hex::encode(signature(secret, id, exp))
    )
}

fn present(state: &AppState, gif: &LibraryGif, viewer: UserId, admin: bool) -> GifResult {
    let url = media_path(state, gif.id);
    GifResult {
        key: library_favorite_key(gif.id),
        title: gif.title.clone(),
        url: url.clone(),
        preview_url: url,
        width: gif.width,
        height: gif.height,
        source: GifSource::Library,
        attachment_id: None,
        media: None,
        library_id: Some(gif.id),
        tags: gif.tags.clone(),
        removable: admin || gif.uploader_id == Some(viewer),
    }
}

async fn is_admin(state: &AppState, user_id: UserId) -> AppResult<bool> {
    crate::hardening::listed_admin(state, user_id).await
}

pub(super) async fn search_results(
    state: &AppState,
    user_id: UserId,
    query: &str,
) -> AppResult<Vec<GifResult>> {
    if state.gif_library == GifLibraryMode::Off && query.is_empty() {
        return Ok(Vec::new());
    }
    let admin = is_admin(state, user_id).await?;
    Ok(
        library::search(&state.db.pool, &gif_search_key(query), None, SEARCH_SHOWN)
            .await?
            .iter()
            .map(|gif| present(state, gif, user_id, admin))
            .collect(),
    )
}

pub(super) async fn present_one(
    state: &AppState,
    user_id: UserId,
    id: Snowflake,
) -> AppResult<Option<GifResult>> {
    let Some(gif) = library::get(&state.db.pool, id).await? else {
        return Ok(None);
    };
    let admin = is_admin(state, user_id).await?;
    Ok(Some(present(state, &gif, user_id, admin)))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<LibraryQuery>,
) -> AppResult<Json<GifLibrary>> {
    let cleaned = clean_gif_query(&query.q)
        .ok_or_else(|| AppError::BadRequest("q must hold at most 64 characters".into()))?;
    let tag = match query
        .tag
        .as_deref()
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
    {
        Some(tag) => clean_gif_tags(&[tag.to_string()])
            .map_err(AppError::BadRequest)?
            .into_iter()
            .next(),
        None => None,
    };
    state.throttle(&format!("gif-library:{}", user.id), LIST_LIMIT, LIST_WINDOW)?;
    let admin = is_admin(&state, user.id).await?;
    let pool = &state.db.pool;
    let results = library::search(
        pool,
        &gif_search_key(&cleaned),
        tag.as_deref(),
        LIBRARY_SHOWN,
    )
    .await?
    .iter()
    .map(|gif| present(&state, gif, user.id, admin))
    .collect();
    Ok(Json(GifLibrary {
        mode: state.gif_library,
        can_import: state.gif_library.admits(admin),
        results,
        tags: library::tags(pool).await?,
    }))
}

async fn short_field(field: axum::extract::multipart::Field<'_>, name: &str) -> AppResult<String> {
    let text = field.text().await.map_err(invalid_multipart)?;
    if text.len() > FIELD_MAX_BYTES {
        return Err(AppError::BadRequest(format!("{name} is too long")));
    }
    Ok(text)
}

struct Received {
    title: String,
    tags: Vec<String>,
    head: Vec<u8>,
}

async fn receive(multipart: &mut Multipart, temp: &std::path::Path) -> AppResult<Received> {
    let mut title = String::new();
    let mut tags = String::new();
    let mut head: Option<Vec<u8>> = None;
    let mut fallback = String::new();
    while let Some(field) = multipart.next_field().await.map_err(invalid_multipart)? {
        match field.name() {
            Some("title") => title = short_field(field, "title").await?,
            Some("tags") => tags = short_field(field, "tags").await?,
            Some("file") => {
                if head.is_some() {
                    return Err(AppError::BadRequest(
                        "only one file field is allowed".into(),
                    ));
                }
                fallback = field
                    .file_name()
                    .unwrap_or_default()
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or_default()
                    .rsplit_once('.')
                    .map_or_else(String::new, |(stem, _)| stem.to_string());
                head = Some(stage_field(field, temp, GIF_LIBRARY_MAX_BYTES).await?);
            }
            _ => {}
        }
    }
    let head = head.ok_or_else(|| AppError::BadRequest("file field is required".into()))?;
    let title = clean_gif_title(if title.trim().is_empty() {
        &fallback
    } else {
        &title
    });
    let tags = clean_gif_tags(
        &tags
            .split([',', ' '])
            .map(str::to_string)
            .collect::<Vec<_>>(),
    )
    .map_err(AppError::BadRequest)?;
    Ok(Received {
        title: if title.is_empty() {
            "GIF".into()
        } else {
            title
        },
        tags,
        head,
    })
}

async fn stored_media(
    state: &AppState,
    kind: ImageKind,
    source: std::path::PathBuf,
    target: std::path::PathBuf,
) -> AppResult<media::LibraryMedia> {
    let permit = tokio::time::timeout(
        IMAGE_QUEUE_TIMEOUT,
        state.image_jobs.clone().acquire_owned(),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .ok_or(AppError::Unavailable)?;
    let outcome = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        media::library_media(kind, &source, &target)
    })
    .await
    .map_err(anyhow::Error::from)?;
    outcome.map_err(media_refusal)
}

pub async fn import(
    State(state): State<AppState>,
    user: AuthUser,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<GifResult>)> {
    let admin = is_admin(&state, user.id).await?;
    if !state.gif_library.admits(admin) {
        return Err(AppError::Refused(ProtoError::new(
            GIF_LIBRARY_CLOSED_CODE,
            GIF_LIBRARY_CLOSED,
        )));
    }
    state.throttle(
        &format!("gif-import:{}", user.id),
        IMPORT_LIMIT,
        IMPORT_WINDOW,
    )?;
    let directory = emoji_dir(&state.config);
    local_fs::ensure(&directory).await.map_err(io_failure)?;
    let id = state.next_id().await;
    let temp = directory.join(format!("{STORED_PREFIX}{id}{UPLOAD_SUFFIX}"));
    let outcome = import_staged(&state, user.id, admin, id, &mut multipart, &temp).await;
    let _ = local_fs::remove(&temp).await;
    outcome.map(|result| (StatusCode::CREATED, Json(result)))
}

async fn import_staged(
    state: &AppState,
    user_id: UserId,
    admin: bool,
    id: Snowflake,
    multipart: &mut Multipart,
    temp: &std::path::Path,
) -> AppResult<GifResult> {
    let received = receive(multipart, temp).await?;
    let (kind, extension) = match media::sniff(&received.head, None) {
        Detected::Image(ImageKind::Gif) => (ImageKind::Gif, "gif"),
        Detected::Image(ImageKind::WebP) => (ImageKind::WebP, "webp"),
        _ => {
            return Err(AppError::BadRequest(
                "the GIF library takes GIF or animated WebP images".into(),
            ))
        }
    };
    let pool = &state.db.pool;
    let staged = tokio::fs::metadata(temp).await.map_err(io_failure)?.len();
    let held = u64::try_from(library::uploader_bytes(pool, user_id).await?).unwrap_or(0);
    storage_admission(state, user_id, staged.saturating_add(held)).await?;
    let stored_name = format!("{STORED_PREFIX}{id}_{extension}");
    let target = emoji_dir(&state.config).join(&stored_name);
    let processed = match stored_media(state, kind, temp.to_path_buf(), target.clone()).await {
        Ok(processed) => processed,
        Err(error) => {
            let _ = local_fs::remove(&target).await;
            return Err(error);
        }
    };
    let size = tokio::fs::metadata(&target)
        .await
        .map_err(io_failure)?
        .len();
    let gif = LibraryGif {
        id,
        uploader_id: Some(user_id),
        title: received.title,
        tags: received.tags,
        stored_name,
        content_type: kind.content_type().to_string(),
        width: processed.width,
        height: processed.height,
        size_bytes: i64::try_from(size).unwrap_or(i64::MAX),
        uses: 0,
        created_at: i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX),
    };
    if !library::insert(
        pool,
        &gif,
        &gif_search_key(&gif.title),
        GIF_LIBRARY_PER_USER,
    )
    .await?
    {
        let _ = local_fs::remove(&target).await;
        return Err(AppError::BadRequest(format!(
            "an account imports at most {GIF_LIBRARY_PER_USER} GIFs into the library"
        )));
    }
    state.disk.add(size);
    Ok(present(state, &gif, user_id, admin))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(gif_id): Path<u64>,
) -> AppResult<&'static str> {
    let id = Snowflake::from_u64(gif_id);
    let pool = &state.db.pool;
    let gif = library::get(pool, id).await?.ok_or(AppError::NotFound)?;
    if gif.uploader_id != Some(user.id) && !is_admin(&state, user.id).await? {
        return Err(AppError::Forbidden);
    }
    state.throttle(
        &format!("gif-import:{}", user.id),
        IMPORT_LIMIT * 6,
        IMPORT_WINDOW,
    )?;
    if let Some(stored_name) = library::delete(pool, id).await? {
        if local_fs::is_plain_name(&stored_name) {
            let _ = local_fs::remove(&emoji_dir(&state.config).join(stored_name)).await;
        }
    }
    Ok("ok")
}

pub async fn count_use(
    State(state): State<AppState>,
    user: AuthUser,
    Path(gif_id): Path<u64>,
) -> AppResult<&'static str> {
    state.throttle(&format!("gif-use:{}", user.id), USE_LIMIT, USE_WINDOW)?;
    if library::count_use(&state.db.pool, Snowflake::from_u64(gif_id)).await? {
        Ok("ok")
    } else {
        Err(AppError::NotFound)
    }
}

pub async fn media(
    State(state): State<AppState>,
    Path(gif_id): Path<u64>,
    Query(query): Query<MediaQuery>,
) -> AppResult<Response> {
    let id = Snowflake::from_u64(gif_id);
    let secret = &state.config.attachment_url_secret;
    let presented = hex::decode(&query.sig).map_err(|_| AppError::Forbidden)?;
    let now = AppState::now_secs();
    if secret.is_empty()
        || query.exp < now
        || !constant_time_eq(&presented, &signature(secret, id, query.exp))
    {
        return Err(AppError::Forbidden);
    }
    state.throttle("gif-library-media", MEDIA_LIMIT, MEDIA_WINDOW)?;
    let gif = library::get(&state.db.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !local_fs::is_plain_name(&gif.stored_name) {
        return Err(AppError::NotFound);
    }
    let bytes = tokio::fs::read(emoji_dir(&state.config).join(&gif.stored_name))
        .await
        .map_err(|_| AppError::NotFound)?;
    let content_type = match gif.content_type.as_str() {
        "image/webp" => "image/webp",
        _ => "image/gif",
    };
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(MEDIA_POLICY),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(MEDIA_CACHE_CONTROL));
    Ok(response)
}

pub async fn recent(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<GifRecent>> {
    state.throttle(&format!("gif-library:{}", user.id), LIST_LIMIT, LIST_WINDOW)?;
    let ids = library::recent_gif_attachments(&state.db.pool, user.id, (GIF_RECENT_MAX * 2) as i64)
        .await?;
    let mut results: Vec<GifResult> = Vec::new();
    for id in ids {
        if results.len() >= GIF_RECENT_MAX {
            break;
        }
        if let Some((stored, scope)) =
            readable_gif(&state, user.id, AttachmentId::from_u64(id as u64)).await?
        {
            let result = instance_result(&state, &stored, scope);
            let duplicate = results.iter().any(|known| {
                known.title == result.title
                    && known.width == result.width
                    && known.height == result.height
            });
            if !duplicate {
                results.push(result);
            }
        }
    }
    Ok(Json(GifRecent { results }))
}
