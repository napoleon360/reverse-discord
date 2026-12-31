use super::profile_media::serve_public;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::storage::unfurl::{
    is_thumb_name, render_thumbnail, thumb_content_type, ImageSource, JPEG_SUFFIX, THUMB_STEM_CHARS,
};
use axum::extract::{Path, Query, Request, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::HeaderValue;
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use rcord_db::repos::link_previews::url_hash;
use rcord_proto::interaction::{
    attachment_name, attachment_refs_problem, is_https_link, MessageFile, RichEmbed,
    EMBED_FILE_TYPE_CODE, MEDIA_URL_REFUSED, MEDIA_URL_REFUSED_CODE,
};
use rcord_proto::rest::Message;
use rcord_proto::voice::{constant_time_eq, hmac_sha256};
use rcord_proto::ProtoError;
use reqwest::Url;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::Arc;

pub const APP_MEDIA_ROUTE: &str = "/api/v1/app-media/";
pub const APP_MEDIA_DIR: &str = "app-media";
const MEDIA_CONTEXT: &[u8] = b"rcord.app.media.v1";
const SIGNATURE_BYTES: usize = 16;
const LOCAL_PATH_MAX_CHARS: usize = 512;
const LOCAL_PREFIXES: [&str; 4] = [
    "/api/v1/avatars/",
    "/api/v1/emojis/",
    rcord_proto::embed::EMBED_THUMB_ROUTE,
    APP_MEDIA_ROUTE,
];
const MEDIA_CACHE: &str = "private, max-age=86400";

pub fn app_media_dir(state: &AppState) -> PathBuf {
    state.config.data_dir.join(APP_MEDIA_DIR)
}

pub fn media_signature(secret: &str, name: &str) -> String {
    let mac = hmac_sha256(secret.as_bytes(), &[MEDIA_CONTEXT, &[0], name.as_bytes()]);
    hex::encode(&mac[..SIGNATURE_BYTES])
}

pub fn media_path(secret: &str, name: &str) -> String {
    format!(
        "{APP_MEDIA_ROUTE}{name}?sig={}",
        media_signature(secret, name)
    )
}

pub fn is_local_media(raw: &str) -> bool {
    raw.len() <= LOCAL_PATH_MAX_CHARS
        && LOCAL_PREFIXES.iter().any(|prefix| raw.starts_with(prefix))
        && !raw.contains("..")
        && !raw.contains("//")
        && !raw.contains(['\\', '%'])
        && raw.bytes().all(|byte| byte.is_ascii_graphic())
}

fn refused() -> AppError {
    AppError::Proto(ProtoError::new(MEDIA_URL_REFUSED_CODE, MEDIA_URL_REFUSED))
}

fn cached(state: &AppState, stem: &str) -> Option<String> {
    let directory = app_media_dir(state);
    [stem.to_string(), format!("{stem}{JPEG_SUFFIX}")]
        .into_iter()
        .find(|name| directory.join(name).is_file())
}

pub async fn resolve(state: &AppState, raw: &str) -> AppResult<String> {
    let raw = raw.trim();
    if is_local_media(raw) {
        return Ok(raw.to_string());
    }
    if !is_https_link(raw) {
        return Err(refused());
    }
    let url = Url::parse(raw).map_err(|_| refused())?;
    let hash = url_hash(url.as_str());
    let stem = hash.get(..THUMB_STEM_CHARS).ok_or_else(refused)?;
    if let Some(name) = cached(state, stem) {
        return Ok(media_path(&state.config.attachment_url_secret, &name));
    }
    super::uploads::instance_room(state).await?;
    let bytes = state
        .embeds
        .unfurler()
        .image(ImageSource::Remote(url))
        .await
        .map_err(|refusal| {
            tracing::debug!(%refusal, "application image refused");
            refused()
        })?;
    let rendered = render_thumbnail(
        &app_media_dir(state),
        stem,
        bytes,
        Arc::clone(&state.image_jobs),
    )
    .await
    .map_err(|refusal| {
        tracing::debug!(%refusal, "application image could not be rendered");
        refused()
    })?;
    if let Ok(metadata) = tokio::fs::metadata(app_media_dir(state).join(&rendered.name)).await {
        state.disk.add(metadata.len());
    }
    Ok(media_path(
        &state.config.attachment_url_secret,
        &rendered.name,
    ))
}

pub async fn resolve_embeds(
    state: &AppState,
    embeds: &mut [RichEmbed],
    files: &[MessageFile],
) -> AppResult<()> {
    if let Some(problem) = attachment_refs_problem(embeds, files) {
        return Err(AppError::Proto(ProtoError::new(
            EMBED_FILE_TYPE_CODE,
            problem,
        )));
    }
    for embed in embeds.iter_mut() {
        for url in embed.media_urls_mut() {
            if attachment_name(url).is_none() {
                *url = resolve(state, url).await?;
            }
        }
    }
    Ok(())
}

pub fn link_attachments(message: &mut Message) {
    let attachments = &message.attachments;
    let Some(app) = message.app.as_mut() else {
        return;
    };
    for embed in app.embeds.iter_mut() {
        for url in embed.media_urls_mut() {
            let linked = attachment_name(url).and_then(|name| {
                attachments
                    .iter()
                    .find(|attachment| attachment.filename == name)
                    .map(|attachment| attachment.url.clone())
            });
            if let Some(linked) = linked {
                *url = linked;
            }
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct MediaQuery {
    #[serde(default)]
    sig: String,
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/app-media/{name}", get(serve))
}

pub async fn serve(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Query(query): Query<MediaQuery>,
    request: Request,
) -> AppResult<Response> {
    if !is_thumb_name(&name) {
        return Err(AppError::NotFound);
    }
    let expected = media_signature(&state.config.attachment_url_secret, &name);
    if !constant_time_eq(expected.as_bytes(), query.sig.as_bytes()) {
        return Err(AppError::NotFound);
    }
    let path = app_media_dir(&state).join(&name);
    let mut response = serve_public(&path, thumb_content_type(&name), request).await?;
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static(MEDIA_CACHE));
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_server_media_paths_are_taken_as_local() {
        assert!(is_local_media("/api/v1/avatars/12_ab.png"));
        assert!(is_local_media("/api/v1/app-media/0123?sig=ff"));
        assert!(!is_local_media("/api/v1/avatars/../secret"));
        assert!(!is_local_media("/api/v1/avatars/%2e%2e/attachments/12"));
        assert!(!is_local_media("/api/v1/attachments/12"));
        assert!(!is_local_media("//evil.example/api/v1/avatars/x"));
        assert!(!is_local_media("/api/v1/avatars/a b"));
        assert!(!is_local_media("https://example.org/a.png"));
        let signed = media_path("secret", "0123456789abcdef0123456789abcdef");
        assert!(signed.starts_with(APP_MEDIA_ROUTE));
        assert_ne!(
            media_signature("secret", "a"),
            crate::api::embeds::thumb_signature("secret", "a", 0)
        );
    }
}
