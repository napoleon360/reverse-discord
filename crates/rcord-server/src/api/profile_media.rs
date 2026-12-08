use super::uploads::{invalid_multipart, io_failure, IMAGE_QUEUE_TIMEOUT};
use crate::error::{AppError, AppResult};
use crate::maintenance::{avatar_dir, AVATAR_ROUTE, UPLOAD_SUFFIX};
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::media::{
    self, Detected, Fit, Framing, ImageKind, MediaError, RenderOptions, RenderTargets, Rendered,
    StillFormat,
};
use axum::extract::multipart::Field;
use axum::extract::{Multipart, Path, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use rand::RngCore;
use rcord_proto::admin::{AVATAR_MAX_BYTES, AVATAR_MAX_EDGE};
use rcord_proto::profile::{
    ImageCrop, AVATAR_STILL_EDGE, BANNER_MAX_BYTES, BANNER_MAX_HEIGHT, BANNER_MAX_WIDTH,
    CROP_FIELDS, CROP_FIELD_MAX_BYTES, GUILD_ICON_MAX_EDGE, ROTATION_FIELD,
};
use rcord_proto::Snowflake;
use std::collections::HashSet;
use std::path::{Path as FilePath, PathBuf};
use tokio::io::AsyncWriteExt;
use tower::ServiceExt;
use tower_http::services::ServeFile;

pub const ANIMATED_PREFIX: &str = "a_";
pub const ANIMATION_SUFFIX: &str = "_gif";
pub const JPEG_SUFFIX: &str = "_jpg";
pub const MEDIA_CACHE: &str = "public, max-age=31536000, immutable";
pub const MEDIA_POLICY: &str = "default-src 'none'; img-src 'self'; sandbox";
const STILL_STAGE: &str = "_s";
const ANIMATION_STAGE: &str = "_g";
const EXTRA_FIELDS_MAX: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileImage {
    Avatar,
    Banner,
    GuildIcon,
    GuildBanner,
    MemberAvatar,
}

impl ProfileImage {
    pub const fn max_bytes(self) -> usize {
        match self {
            Self::Avatar | Self::GuildIcon | Self::MemberAvatar => AVATAR_MAX_BYTES,
            Self::Banner | Self::GuildBanner => BANNER_MAX_BYTES,
        }
    }

    pub const fn body_limit(self) -> usize {
        self.max_bytes() + 64 * 1024
    }

    const fn animation_fit(self) -> Option<Fit> {
        match self {
            Self::Avatar | Self::MemberAvatar => Some(Fit::Square(AVATAR_MAX_EDGE)),
            Self::GuildIcon | Self::Banner | Self::GuildBanner => None,
        }
    }

    const fn options(self) -> RenderOptions {
        let (fit, jpeg_for_opaque) = match self {
            Self::Avatar | Self::MemberAvatar => (Fit::Square(AVATAR_STILL_EDGE), false),
            Self::GuildIcon => (Fit::Square(GUILD_ICON_MAX_EDGE), false),
            Self::Banner | Self::GuildBanner => {
                (Fit::Within(BANNER_MAX_WIDTH, BANNER_MAX_HEIGHT), true)
            }
        };
        RenderOptions {
            fit,
            jpeg_for_opaque,
            keep_animation: true,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Avatar | Self::MemberAvatar => "an avatar",
            Self::Banner | Self::GuildBanner => "a banner",
            Self::GuildIcon => "an icon",
        }
    }
}

fn token() -> String {
    let mut bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn still_name(owner: Snowflake, token: &str, rendered: &Rendered) -> String {
    if rendered.animated {
        format!("{ANIMATED_PREFIX}{owner}_{token}")
    } else if rendered.still == StillFormat::Jpeg {
        format!("{owner}_{token}{JPEG_SUFFIX}")
    } else {
        format!("{owner}_{token}")
    }
}

pub fn content_type_of(name: &str) -> &'static str {
    if name.ends_with(ANIMATION_SUFFIX) {
        "image/gif"
    } else if name.ends_with(JPEG_SUFFIX) {
        StillFormat::Jpeg.content_type()
    } else {
        StillFormat::Png.content_type()
    }
}

pub fn files_of(path: &str) -> Vec<String> {
    let Some(name) = path.strip_prefix(AVATAR_ROUTE) else {
        return Vec::new();
    };
    if !local_fs::is_plain_name(name) {
        return Vec::new();
    }
    if name.starts_with(ANIMATED_PREFIX) {
        vec![name.to_string(), format!("{name}{ANIMATION_SUFFIX}")]
    } else {
        vec![name.to_string()]
    }
}

pub fn kept_files(paths: &HashSet<String>) -> HashSet<String> {
    paths.iter().flat_map(|path| files_of(path)).collect()
}

pub async fn discard(state: &AppState, path: Option<&str>) {
    if let Some(path) = path {
        let names = files_of(path);
        if !names.is_empty() {
            local_fs::remove_all(&avatar_dir(&state.config), &names).await;
        }
    }
}

pub async fn discard_all(state: &AppState, paths: &[String]) {
    let names: Vec<String> = paths.iter().flat_map(|path| files_of(path)).collect();
    if !names.is_empty() {
        local_fs::remove_all(&avatar_dir(&state.config), &names).await;
    }
}

pub(super) async fn stage_field(
    mut field: Field<'_>,
    temp_path: &FilePath,
    max_bytes: usize,
) -> AppResult<Vec<u8>> {
    let mut out = tokio::fs::File::create(temp_path)
        .await
        .map_err(io_failure)?;
    let mut head = Vec::with_capacity(media::SNIFF_BYTES);
    let mut size = 0usize;
    while let Some(chunk) = field.chunk().await.map_err(invalid_multipart)? {
        size += chunk.len();
        if size > max_bytes {
            return Err(AppError::PayloadTooLarge);
        }
        let wanted = media::SNIFF_BYTES
            .saturating_sub(head.len())
            .min(chunk.len());
        head.extend_from_slice(&chunk[..wanted]);
        out.write_all(&chunk).await.map_err(io_failure)?;
    }
    out.flush().await.map_err(io_failure)?;
    if size == 0 {
        return Err(AppError::BadRequest("file must not be empty".into()));
    }
    Ok(head)
}

fn framing_field(name: &str) -> bool {
    name == ROTATION_FIELD || CROP_FIELDS.contains(&name)
}

async fn framing_value(mut field: Field<'_>) -> AppResult<String> {
    let mut value = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(invalid_multipart)? {
        value.extend_from_slice(&chunk);
        if value.len() > CROP_FIELD_MAX_BYTES {
            return Err(AppError::BadRequest(
                "crop and rotation fields must be short numbers".into(),
            ));
        }
    }
    String::from_utf8(value)
        .map_err(|_| AppError::BadRequest("crop and rotation fields must be text".into()))
}

struct Staged {
    head: Vec<u8>,
    crop: Option<ImageCrop>,
}

async fn stage_file(
    multipart: &mut Multipart,
    temp_path: &FilePath,
    max_bytes: usize,
) -> AppResult<Staged> {
    let mut head = None;
    let mut fields = Vec::new();
    let mut extra = 0usize;
    while let Some(field) = multipart.next_field().await.map_err(invalid_multipart)? {
        let name = field.name().unwrap_or_default().to_string();
        if name == "file" && head.is_none() {
            head = Some(stage_field(field, temp_path, max_bytes).await?);
            continue;
        }
        extra += 1;
        if extra > EXTRA_FIELDS_MAX {
            return Err(AppError::BadRequest("too many form fields".into()));
        }
        if framing_field(&name) {
            fields.push((name, framing_value(field).await?));
        }
    }
    let head = head.ok_or_else(|| AppError::BadRequest("file field is required".into()))?;
    let crop =
        ImageCrop::parse(&fields).map_err(|issue| AppError::BadRequest(issue.message().into()))?;
    Ok(Staged { head, crop })
}

pub(super) async fn render_blocking(
    state: &AppState,
    kind: ImageKind,
    source: PathBuf,
    still: PathBuf,
    animation: PathBuf,
    options: RenderOptions,
    framing: Framing,
) -> AppResult<Rendered> {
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
        media::render_framed(
            kind,
            &source,
            RenderTargets {
                still: &still,
                animation: &animation,
            },
            options,
            framing,
        )
    })
    .await
    .map_err(anyhow::Error::from)?;
    outcome.map_err(media_refusal)
}

pub(super) fn media_refusal(error: MediaError) -> AppError {
    use rcord_proto::hardening::{
        ANIMATION_TOO_LARGE, ANIMATION_TOO_LARGE_CODE, IMAGE_TOO_LARGE, IMAGE_TOO_LARGE_CODE,
        IMAGE_UNREADABLE, IMAGE_UNREADABLE_CODE,
    };
    use rcord_proto::ProtoError;
    match error {
        MediaError::Io(error) => io_failure(error),
        MediaError::AnimationTooLarge => AppError::Proto(ProtoError::new(
            ANIMATION_TOO_LARGE_CODE,
            ANIMATION_TOO_LARGE,
        )),
        MediaError::TooLarge => {
            AppError::Proto(ProtoError::new(IMAGE_TOO_LARGE_CODE, IMAGE_TOO_LARGE))
        }
        MediaError::Unreadable => {
            AppError::Proto(ProtoError::new(IMAGE_UNREADABLE_CODE, IMAGE_UNREADABLE))
        }
    }
}

async fn convert(
    state: &AppState,
    image: ProfileImage,
    owner: Snowflake,
    staged: &Staged,
    paths: &Staging,
) -> AppResult<String> {
    let Detected::Image(kind) = media::sniff(&staged.head, None) else {
        return Err(AppError::BadRequest(format!(
            "{} must be a PNG, JPEG, GIF or WebP image",
            image.label()
        )));
    };
    let rendered = render_blocking(
        state,
        kind,
        paths.upload.clone(),
        paths.still.clone(),
        paths.animation.clone(),
        image.options(),
        Framing {
            crop: staged.crop,
            animation_fit: image.animation_fit(),
        },
    )
    .await?;
    let name = still_name(owner, &paths.token, &rendered);
    let directory = avatar_dir(&state.config);
    tokio::fs::rename(&paths.still, directory.join(&name))
        .await
        .map_err(io_failure)?;
    if rendered.animated {
        if let Err(error) = tokio::fs::rename(
            &paths.animation,
            directory.join(format!("{name}{ANIMATION_SUFFIX}")),
        )
        .await
        {
            let _ = local_fs::remove(&directory.join(&name)).await;
            return Err(io_failure(error));
        }
    }
    Ok(format!("{AVATAR_ROUTE}{name}"))
}

struct Staging {
    token: String,
    upload: PathBuf,
    still: PathBuf,
    animation: PathBuf,
}

pub async fn receive(
    state: &AppState,
    multipart: &mut Multipart,
    image: ProfileImage,
    owner: Snowflake,
    payer: rcord_proto::ids::UserId,
) -> AppResult<String> {
    let directory = avatar_dir(&state.config);
    local_fs::ensure(&directory).await.map_err(io_failure)?;
    let token = token();
    let base = format!("{owner}_{token}");
    let paths = Staging {
        upload: directory.join(format!("{base}{UPLOAD_SUFFIX}")),
        still: directory.join(format!("{base}{STILL_STAGE}{UPLOAD_SUFFIX}")),
        animation: directory.join(format!("{base}{ANIMATION_STAGE}{UPLOAD_SUFFIX}")),
        token,
    };
    let outcome = match stage_file(multipart, &paths.upload, image.max_bytes()).await {
        Ok(staged) => {
            let size = tokio::fs::metadata(&paths.upload)
                .await
                .map_or(staged.head.len() as u64, |metadata| metadata.len());
            match super::uploads::storage_admission(state, payer, size).await {
                Ok(()) => {
                    let converted = convert(state, image, owner, &staged, &paths).await;
                    if converted.is_ok() {
                        state.disk.add(size);
                    }
                    converted
                }
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    };
    for leftover in [&paths.upload, &paths.still, &paths.animation] {
        let _ = local_fs::remove(leftover).await;
    }
    outcome
}

pub async fn serve(
    State(state): State<AppState>,
    Path(name): Path<String>,
    request: Request,
) -> AppResult<Response> {
    if !local_fs::is_plain_name(&name) || name.ends_with(UPLOAD_SUFFIX) {
        return Err(AppError::NotFound);
    }
    let path = avatar_dir(&state.config).join(&name);
    serve_public(&path, content_type_of(&name), request).await
}

pub(super) async fn serve_public(
    path: &FilePath,
    content_type: &'static str,
    request: Request,
) -> AppResult<Response> {
    let served = match ServeFile::new(path).oneshot(request).await {
        Ok(served) => served,
        Err(never) => match never {},
    };
    if served.status() == StatusCode::NOT_FOUND {
        return Err(AppError::NotFound);
    }
    let mut response = served.map(axum::body::Body::new);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(still: StillFormat, animated: bool) -> Rendered {
        Rendered {
            width: 10,
            height: 10,
            still,
            animated,
        }
    }

    #[test]
    fn stored_names_encode_their_type_and_their_animation() {
        let owner = Snowflake::from_u64(42);
        let still = still_name(owner, "ab12", &rendered(StillFormat::Png, false));
        let photo = still_name(owner, "ab12", &rendered(StillFormat::Jpeg, false));
        let moving = still_name(owner, "ab12", &rendered(StillFormat::Png, true));
        assert_eq!(still, "42_ab12");
        assert_eq!(photo, "42_ab12_jpg");
        assert_eq!(moving, "a_42_ab12");
        for name in [&still, &photo, &moving] {
            assert!(local_fs::is_plain_name(name));
        }
        assert_eq!(content_type_of(&still), "image/png");
        assert_eq!(content_type_of(&photo), "image/jpeg");
        assert_eq!(content_type_of(&moving), "image/png");
        assert_eq!(content_type_of("a_42_ab12_gif"), "image/gif");
    }

    #[test]
    fn animated_paths_keep_their_still_and_their_animation() {
        assert_eq!(
            files_of("/api/v1/avatars/a_42_ab12"),
            ["a_42_ab12", "a_42_ab12_gif"]
        );
        assert_eq!(files_of("/api/v1/avatars/42_ab12_jpg"), ["42_ab12_jpg"]);
        assert!(files_of("https://example.com/a.png").is_empty());
        assert!(files_of("/api/v1/avatars/../secret").is_empty());
        let kept = kept_files(&HashSet::from([
            "/api/v1/avatars/a_1_x".to_string(),
            "/api/v1/avatars/2_y".to_string(),
            "https://cdn.example/3.png".to_string(),
        ]));
        assert_eq!(
            kept,
            HashSet::from(["a_1_x".into(), "a_1_x_gif".into(), "2_y".into()])
        );
        assert_eq!(ProfileImage::Banner.max_bytes(), 10 * 1024 * 1024);
        assert_eq!(
            ProfileImage::GuildIcon.options().fit,
            Fit::Square(GUILD_ICON_MAX_EDGE)
        );
        assert!(ProfileImage::GuildBanner.options().jpeg_for_opaque);
    }
}
