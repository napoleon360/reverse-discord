use super::admin::{self, InstanceAdmin};
use super::profile_media::serve_public;
use super::uploads::{invalid_multipart, io_failure, IMAGE_QUEUE_TIMEOUT};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::maintenance::{emoji_dir, UPLOAD_SUFFIX};
use crate::state::AppState;
use crate::storage::local_fs;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use image::codecs::gif::GifDecoder;
use image::codecs::png::PngEncoder;
use image::{AnimationDecoder, ImageDecoder, ImageFormat, ImageReader, Limits};
use rcord_db::repos::decorations::{self, NewDecoration, StoredDecoration};
use rcord_proto::identity::{
    validated_decoration_name, DecorationAsset, DECORATIONS_MAX, DECORATION_MAX_BYTES,
    DECORATION_MAX_FRAMES, DECORATION_MAX_SIDE,
};
use rcord_proto::ids::Snowflake;
use std::io::Cursor;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const DECODE_ALLOC_MAX: u64 = 64 * 1024 * 1024;
const NAME_FIELD_MAX_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    TooLarge,
    Format,
    Dimensions,
    Frames,
    Unreadable,
}

impl Refusal {
    fn error(self) -> AppError {
        match self {
            Self::TooLarge => AppError::PayloadTooLarge,
            Self::Format => AppError::BadRequest("decorations must be PNG or GIF files".into()),
            Self::Dimensions => AppError::BadRequest(format!(
                "decorations measure at most {DECORATION_MAX_SIDE}x{DECORATION_MAX_SIDE} pixels"
            )),
            Self::Frames => AppError::BadRequest(format!(
                "animated decorations hold at most {DECORATION_MAX_FRAMES} frames"
            )),
            Self::Unreadable => AppError::BadRequest("the image could not be read".into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inspected {
    pub gif: bool,
    pub animated: bool,
    pub width: u32,
    pub height: u32,
    pub image: Vec<u8>,
    pub still: Vec<u8>,
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(DECORATION_MAX_SIDE);
    limits.max_image_height = Some(DECORATION_MAX_SIDE);
    limits.max_alloc = Some(DECODE_ALLOC_MAX);
    limits
}

fn bounded(width: u32, height: u32) -> Result<(), Refusal> {
    if width == 0 || height == 0 || width > DECORATION_MAX_SIDE || height > DECORATION_MAX_SIDE {
        return Err(Refusal::Dimensions);
    }
    Ok(())
}

fn png_bytes(picture: &image::DynamicImage) -> Result<Vec<u8>, Refusal> {
    let mut out = Vec::new();
    picture
        .write_with_encoder(PngEncoder::new(&mut out))
        .map_err(|_| Refusal::Unreadable)?;
    Ok(out)
}

fn inspect_png(bytes: &[u8]) -> Result<Inspected, Refusal> {
    let (width, height) = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png)
        .into_dimensions()
        .map_err(|_| Refusal::Unreadable)?;
    bounded(width, height)?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
    reader.limits(limits());
    let picture = reader.decode().map_err(|_| Refusal::Unreadable)?;
    let encoded = png_bytes(&picture)?;
    Ok(Inspected {
        gif: false,
        animated: false,
        width,
        height,
        image: encoded.clone(),
        still: encoded,
    })
}

fn gif_frame_count(bytes: &[u8]) -> Result<usize, Refusal> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    options.set_memory_limit(gif::MemoryLimit::Bytes(
        std::num::NonZeroU64::new(DECODE_ALLOC_MAX).ok_or(Refusal::Unreadable)?,
    ));
    let mut decoder = options
        .read_info(Cursor::new(bytes))
        .map_err(|_| Refusal::Unreadable)?;
    let mut frames = 0usize;
    while decoder
        .next_frame_info()
        .map_err(|_| Refusal::Unreadable)?
        .is_some()
    {
        frames += 1;
        if frames > DECORATION_MAX_FRAMES {
            return Err(Refusal::Frames);
        }
        decoder
            .read_into_buffer(&mut vec![0; decoder.buffer_size()])
            .map_err(|_| Refusal::Unreadable)?;
    }
    if frames == 0 {
        return Err(Refusal::Unreadable);
    }
    Ok(frames)
}

fn inspect_gif(bytes: &[u8]) -> Result<Inspected, Refusal> {
    let width = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
    let height = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]));
    bounded(width, height)?;
    let frames = gif_frame_count(bytes)?;
    let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(|_| Refusal::Unreadable)?;
    decoder
        .set_limits(limits())
        .map_err(|_| Refusal::Dimensions)?;
    let first = decoder
        .into_frames()
        .next()
        .ok_or(Refusal::Unreadable)?
        .map_err(|_| Refusal::Unreadable)?;
    let still = png_bytes(&image::DynamicImage::ImageRgba8(first.into_buffer()))?;
    Ok(Inspected {
        gif: true,
        animated: frames > 1,
        width,
        height,
        image: bytes.to_vec(),
        still,
    })
}

pub fn inspect(bytes: &[u8]) -> Result<Inspected, Refusal> {
    if bytes.len() > DECORATION_MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    if bytes.starts_with(PNG_SIGNATURE) {
        return inspect_png(bytes);
    }
    if (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) && bytes.len() >= 13 {
        return inspect_gif(bytes);
    }
    Err(Refusal::Format)
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/decorations", get(list))
        .route("/decorations/{decoration_id}/image", get(image_file))
        .route("/decorations/{decoration_id}/still", get(still_file))
        .route(
            "/admin/decorations",
            post(upload).layer(DefaultBodyLimit::max(DECORATION_MAX_BYTES + 64 * 1024)),
        )
        .route("/admin/decorations/{decoration_id}", delete(remove))
}

pub async fn list(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<Vec<DecorationAsset>>> {
    let listed = decorations::list(&state.db.pool).await?;
    Ok(Json(
        listed.iter().map(StoredDecoration::presented).collect(),
    ))
}

async fn served(state: &AppState, raw: u64, request: Request, still: bool) -> AppResult<Response> {
    let found = decorations::find(&state.db.pool, Snowflake::from_u64(raw))
        .await?
        .ok_or(AppError::NotFound)?;
    let (name, content_type) = if still || found.still_name == found.stored_name {
        (found.still_name, "image/png")
    } else {
        (found.stored_name, "image/gif")
    };
    if !local_fs::is_plain_name(&name) {
        return Err(AppError::NotFound);
    }
    serve_public(&emoji_dir(&state.config).join(name), content_type, request).await
}

pub async fn image_file(
    State(state): State<AppState>,
    Path(decoration_id): Path<u64>,
    request: Request,
) -> AppResult<Response> {
    served(&state, decoration_id, request, false).await
}

pub async fn still_file(
    State(state): State<AppState>,
    Path(decoration_id): Path<u64>,
    request: Request,
) -> AppResult<Response> {
    served(&state, decoration_id, request, true).await
}

struct Submission {
    name: Option<String>,
    file: Option<Vec<u8>>,
}

async fn read_submission(multipart: &mut Multipart) -> AppResult<Submission> {
    let mut submission = Submission {
        name: None,
        file: None,
    };
    while let Some(mut field) = multipart.next_field().await.map_err(invalid_multipart)? {
        match field.name() {
            Some("name") => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(invalid_multipart)? {
                    if bytes.len() + chunk.len() > NAME_FIELD_MAX_BYTES {
                        return Err(AppError::BadRequest("name is too long".into()));
                    }
                    bytes.extend_from_slice(&chunk);
                }
                submission.name = Some(
                    String::from_utf8(bytes)
                        .map_err(|_| AppError::BadRequest("name must be UTF-8".into()))?,
                );
            }
            Some("file") => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(invalid_multipart)? {
                    if bytes.len() + chunk.len() > DECORATION_MAX_BYTES {
                        return Err(AppError::PayloadTooLarge);
                    }
                    bytes.extend_from_slice(&chunk);
                }
                submission.file = Some(bytes);
            }
            _ => {}
        }
    }
    Ok(submission)
}

async fn inspected(state: &AppState, bytes: Vec<u8>) -> AppResult<Inspected> {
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
        inspect(&bytes)
    })
    .await
    .map_err(anyhow::Error::from)?;
    outcome.map_err(Refusal::error)
}

async fn stored_file(directory: &std::path::Path, name: &str, bytes: &[u8]) -> AppResult<()> {
    let staged = directory.join(format!("{name}{UPLOAD_SUFFIX}"));
    if let Err(error) = local_fs::write_bytes(&staged, bytes).await {
        let _ = local_fs::remove(&staged).await;
        return Err(io_failure(error));
    }
    if let Err(error) = tokio::fs::rename(&staged, directory.join(name)).await {
        let _ = local_fs::remove(&staged).await;
        return Err(io_failure(error));
    }
    Ok(())
}

pub async fn upload(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<DecorationAsset>)> {
    admin.require_sudo()?;
    admin::throttle(&state, &admin)?;
    let submission = read_submission(&mut multipart).await?;
    let name = validated_decoration_name(submission.name.as_deref().unwrap_or_default())
        .map_err(|issue| AppError::BadRequest(issue.message()))?;
    let bytes = submission
        .file
        .filter(|bytes| !bytes.is_empty())
        .ok_or_else(|| AppError::BadRequest("file field is required".into()))?;
    let checked = inspected(&state, bytes).await?;
    let pool = &state.db.pool;
    if usize::try_from(decorations::count(pool).await?).unwrap_or(usize::MAX) >= DECORATIONS_MAX {
        return Err(AppError::BadRequest(format!(
            "the instance holds at most {DECORATIONS_MAX} decorations"
        )));
    }
    let id = state.next_id().await;
    let directory = emoji_dir(&state.config);
    local_fs::ensure(&directory).await.map_err(io_failure)?;
    let still_name = format!("deco{id}_png");
    let stored_name = if checked.gif {
        format!("deco{id}_gif")
    } else {
        still_name.clone()
    };
    stored_file(&directory, &still_name, &checked.still).await?;
    if checked.gif {
        if let Err(error) = stored_file(&directory, &stored_name, &checked.image).await {
            let _ = local_fs::remove(&directory.join(&still_name)).await;
            return Err(error);
        }
    }
    let saved = decorations::insert(
        pool,
        NewDecoration {
            id,
            name: &name,
            stored_name: &stored_name,
            still_name: &still_name,
            animated: checked.animated,
            width: checked.width,
            height: checked.height,
            uploader_id: admin.id,
        },
    )
    .await;
    match saved {
        Ok(saved) => Ok((StatusCode::CREATED, Json(saved.presented()))),
        Err(error) => {
            local_fs::remove_all(&directory, &[stored_name, still_name]).await;
            Err(error.into())
        }
    }
}

pub async fn remove(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(decoration_id): Path<u64>,
) -> AppResult<&'static str> {
    admin.require_sudo()?;
    admin::throttle(&state, &admin)?;
    let (removed, wearers) =
        decorations::delete(&state.db.pool, Snowflake::from_u64(decoration_id))
            .await?
            .ok_or(AppError::NotFound)?;
    local_fs::remove_all(
        &emoji_dir(&state.config),
        &[removed.stored_name, removed.still_name],
    )
    .await;
    super::tags::announce_wearers(&state, wearers, None);
    Ok("ok")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn png(width: u32, height: u32) -> Vec<u8> {
        let picture = image::DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            width,
            height,
            Rgba([88, 101, 242, 255]),
        ));
        png_bytes(&picture).expect("png")
    }

    fn gif(width: u16, height: u16, frames: usize) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let palette = [0u8, 0, 0, 255, 255, 255];
            let mut encoder = gif::Encoder::new(&mut out, width, height, &palette).expect("gif");
            for index in 0..frames {
                let mut frame = gif::Frame {
                    width,
                    height,
                    delay: 5,
                    ..gif::Frame::default()
                };
                let pixels =
                    vec![u8::from(index % 2 == 0); usize::from(width) * usize::from(height)];
                frame.buffer = std::borrow::Cow::Owned(pixels);
                encoder.write_frame(&frame).expect("frame");
            }
        }
        out
    }

    #[test]
    fn png_and_gif_decorations_are_inspected_by_their_content() {
        let still = inspect(&png(128, 96)).expect("png");
        assert!(!still.gif && !still.animated);
        assert_eq!((still.width, still.height), (128, 96));
        assert!(still.image.starts_with(PNG_SIGNATURE));
        let moving = inspect(&gif(64, 64, 3)).expect("gif");
        assert!(moving.gif && moving.animated);
        assert!(moving.still.starts_with(PNG_SIGNATURE));
        let single = inspect(&gif(32, 32, 1)).expect("single frame");
        assert!(single.gif && !single.animated);
    }

    #[test]
    fn forged_oversized_and_overlong_decorations_are_refused() {
        assert_eq!(
            inspect(b"<svg onload=alert(1)>").err(),
            Some(Refusal::Format)
        );
        assert_eq!(
            inspect(b"\xFF\xD8\xFF\xE0 jpeg header").err(),
            Some(Refusal::Format)
        );
        let mut forged = b"GIF89a".to_vec();
        forged.extend_from_slice(&[16, 0, 16, 0]);
        forged.extend_from_slice(b"<script>alert(1)</script>");
        assert_eq!(inspect(&forged).err(), Some(Refusal::Unreadable));
        let mut fake_png = PNG_SIGNATURE.to_vec();
        fake_png.extend_from_slice(b"not really a png");
        assert_eq!(inspect(&fake_png).err(), Some(Refusal::Unreadable));
        assert_eq!(inspect(&png(513, 10)).err(), Some(Refusal::Dimensions));
        assert_eq!(inspect(&gif(10, 600, 1)).err(), Some(Refusal::Dimensions));
        assert_eq!(
            inspect(&gif(4, 4, DECORATION_MAX_FRAMES + 1)).err(),
            Some(Refusal::Frames)
        );
        assert!(inspect(&gif(4, 4, DECORATION_MAX_FRAMES)).is_ok());
        assert_eq!(
            inspect(&vec![0u8; DECORATION_MAX_BYTES + 1]).err(),
            Some(Refusal::TooLarge)
        );
    }
}
