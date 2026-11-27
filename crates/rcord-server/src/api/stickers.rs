use super::audit::Audit;
use super::guilds::{require_member, require_permission};
use super::moderation::require_participation;
use super::profile_media::serve_public;
use super::uploads::{invalid_multipart, io_failure};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::maintenance::emoji_dir;
use crate::state::AppState;
use crate::storage::local_fs;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, patch};
use axum::{Json, Router};
use rcord_db::repos::chat::{self, StickerEdit, StickerOutcome};
use rcord_db::repos::guilds;
use rcord_proto::chat::{
    clean_sticker_name, clean_sticker_tags, detect_sticker_format, parse_sticker_file,
    sticker_file, sticker_url, EditStickerRequest, GuildStickersUpdateEvent, Sticker, StickerId,
    GUILD_STICKERS_MAX, GUILD_STICKERS_UPDATE, STICKERS_PER_MESSAGE_MAX, STICKER_MAX_BYTES,
    STICKER_MAX_EDGE, STICKER_NAME_MAX_CHARS, STICKER_NAME_MIN_CHARS, STICKER_TAGS_MAX_CHARS,
    STICKER_UNUSABLE, STICKER_UNUSABLE_CODE,
};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::{Permissions, ProtoError};
use serde_json::json;
use std::io::Cursor;
use std::time::Duration;

const CHANGE_LIMIT: u32 = 10;
const CHANGE_WINDOW: Duration = Duration::from_secs(600);
const TEXT_FIELD_MAX_BYTES: usize = 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/guilds/{guild_id}/stickers",
            get(list)
                .post(upload)
                .layer(DefaultBodyLimit::max(STICKER_MAX_BYTES + 64 * 1024)),
        )
        .route(
            "/guilds/{guild_id}/stickers/{sticker_id}",
            patch(edit).delete(remove),
        )
        .route("/users/@me/stickers", get(mine))
        .route("/stickers/{file}", get(serve))
}

fn throttle_changes(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("sticker:{user_id}"), CHANGE_LIMIT, CHANGE_WINDOW)
}

fn bad_name() -> AppError {
    AppError::BadRequest(format!(
        "name must contain {STICKER_NAME_MIN_CHARS} to {STICKER_NAME_MAX_CHARS} letters, digits, spaces, dashes or underscores"
    ))
}

fn bad_tags() -> AppError {
    AppError::BadRequest(format!(
        "tags must be a comma separated list of at most {STICKER_TAGS_MAX_CHARS} characters"
    ))
}

async fn announce(state: &AppState, guild_id: GuildId) -> AppResult<()> {
    let stickers = chat::guild_stickers(&state.db.pool, guild_id).await?;
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_STICKERS_UPDATE,
        GatewayEvent::payload(&GuildStickersUpdateEvent { guild_id, stickers }),
    ));
    Ok(())
}

pub(super) async fn usable(
    state: &AppState,
    user_id: UserId,
    requested: &[StickerId],
) -> AppResult<Vec<Sticker>> {
    let mut distinct: Vec<StickerId> = Vec::with_capacity(requested.len());
    for id in requested {
        if !distinct.contains(id) {
            distinct.push(*id);
        }
    }
    if distinct.len() > STICKERS_PER_MESSAGE_MAX {
        return Err(AppError::BadRequest(format!(
            "a message carries at most {STICKERS_PER_MESSAGE_MAX} stickers"
        )));
    }
    let found = chat::usable_stickers(&state.db.pool, user_id, &distinct).await?;
    let ordered: Vec<Sticker> = distinct
        .iter()
        .filter_map(|id| found.iter().find(|sticker| sticker.id == *id).cloned())
        .collect();
    if ordered.len() == distinct.len() {
        Ok(ordered)
    } else {
        Err(AppError::Proto(ProtoError::new(
            STICKER_UNUSABLE_CODE,
            STICKER_UNUSABLE,
        )))
    }
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<Sticker>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(chat::guild_stickers(&state.db.pool, guild_id).await?))
}

pub async fn mine(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<Sticker>>> {
    Ok(Json(
        chat::stickers_for_user(&state.db.pool, user.id).await?,
    ))
}

struct Submission {
    name: Option<String>,
    tags: Option<String>,
    file: Option<Vec<u8>>,
}

async fn read_submission(multipart: &mut Multipart) -> AppResult<Submission> {
    let mut submission = Submission {
        name: None,
        tags: None,
        file: None,
    };
    while let Some(mut field) = multipart.next_field().await.map_err(invalid_multipart)? {
        match field.name() {
            Some(label @ ("name" | "tags")) => {
                let label = label.to_string();
                let text = field.text().await.map_err(invalid_multipart)?;
                if text.len() > TEXT_FIELD_MAX_BYTES {
                    return Err(AppError::BadRequest(format!("{label} is too long")));
                }
                if label == "name" {
                    submission.name = Some(text);
                } else {
                    submission.tags = Some(text);
                }
            }
            Some("file") => {
                if submission.file.is_some() {
                    return Err(AppError::BadRequest(
                        "only one file field is allowed".into(),
                    ));
                }
                let mut bytes: Vec<u8> = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(invalid_multipart)? {
                    if bytes.len() + chunk.len() > STICKER_MAX_BYTES {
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

async fn dimensions(bytes: Vec<u8>) -> AppResult<(u32, u32, Vec<u8>)> {
    tokio::task::spawn_blocking(move || {
        let size = image::ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok());
        size.map(|(width, height)| (width, height, bytes))
    })
    .await
    .map_err(|_| AppError::Unavailable)?
    .filter(|(width, height, _)| {
        (1..=STICKER_MAX_EDGE).contains(width) && (1..=STICKER_MAX_EDGE).contains(height)
    })
    .ok_or_else(|| {
        AppError::BadRequest(format!(
            "a sticker must be a readable image of at most {STICKER_MAX_EDGE} × {STICKER_MAX_EDGE} pixels"
        ))
    })
}

pub async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<Sticker>)> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    require_participation(&state, guild_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    let submission = read_submission(&mut multipart).await?;
    let name = clean_sticker_name(submission.name.as_deref().unwrap_or("")).ok_or_else(bad_name)?;
    let tags = clean_sticker_tags(submission.tags.as_deref().unwrap_or("")).ok_or_else(bad_tags)?;
    let bytes = submission
        .file
        .filter(|bytes| !bytes.is_empty())
        .ok_or_else(|| AppError::BadRequest("file field is required".into()))?;
    let format = detect_sticker_format(&bytes).ok_or_else(|| {
        AppError::BadRequest("a sticker must be a PNG, APNG, WebP or GIF image".into())
    })?;
    let (width, height, bytes) = dimensions(bytes).await?;
    let id = state.next_id().await;
    let sticker = Sticker {
        id,
        guild_id,
        name,
        tags,
        format,
        width,
        height,
        size_bytes: bytes.len() as u64,
        creator_id: Some(user.id),
        created_at: AppState::now_secs() as i64,
        url: sticker_url(id, format),
    };
    let directory = emoji_dir(&state.config);
    local_fs::ensure(&directory).await.map_err(io_failure)?;
    let file = directory.join(sticker_file(id, format));
    tokio::fs::write(&file, &bytes).await.map_err(io_failure)?;
    let refusal = match chat::insert_sticker(&state.db.pool, &sticker, GUILD_STICKERS_MAX).await {
        Ok(StickerOutcome::Created) => None,
        Ok(StickerOutcome::NameTaken) => Some(AppError::BadRequest(
            "this server already has a sticker with that name".into(),
        )),
        Ok(StickerOutcome::GuildFull) => Some(AppError::BadRequest(format!(
            "a server holds at most {GUILD_STICKERS_MAX} stickers"
        ))),
        Err(error) => Some(error.into()),
    };
    if let Some(refusal) = refusal {
        let _ = local_fs::remove(&file).await;
        return Err(refusal);
    }
    announce(&state, guild_id).await?;
    Audit::new(guild_id, user.id, AuditActionType::StickerCreate)
        .target(sticker.id)
        .changes(json!({ "name": sticker.name, "format": sticker.format.as_str() }))
        .record(&state)
        .await;
    Ok((StatusCode::CREATED, Json(sticker)))
}

pub async fn edit(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, sticker_id)): Path<(u64, u64)>,
    Json(body): Json<EditStickerRequest>,
) -> AppResult<Json<Sticker>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    require_participation(&state, guild_id, user.id).await?;
    let name = body
        .name
        .as_deref()
        .map(|raw| clean_sticker_name(raw).ok_or_else(bad_name))
        .transpose()?;
    let tags = body
        .tags
        .as_deref()
        .map(|raw| clean_sticker_tags(raw).ok_or_else(bad_tags))
        .transpose()?;
    if name.is_none() && tags.is_none() {
        return Err(AppError::BadRequest("name or tags is required".into()));
    }
    throttle_changes(&state, user.id)?;
    let sticker_id = Snowflake::from_u64(sticker_id);
    let previous = chat::get_sticker(&state.db.pool, sticker_id).await?;
    let updated = match chat::edit_sticker(
        &state.db.pool,
        guild_id,
        sticker_id,
        name.as_deref(),
        tags.as_deref(),
    )
    .await?
    {
        StickerEdit::Updated(sticker) => sticker,
        StickerEdit::NameTaken => {
            return Err(AppError::BadRequest(
                "this server already has a sticker with that name".into(),
            ))
        }
        StickerEdit::Missing => return Err(AppError::NotFound),
    };
    announce(&state, guild_id).await?;
    Audit::new(guild_id, user.id, AuditActionType::StickerUpdate)
        .target(updated.id)
        .changes(json!({
            "name": { "old": previous.as_ref().map(|sticker| sticker.name.clone()), "new": updated.name },
            "tags": { "old": previous.map(|sticker| sticker.tags), "new": updated.tags },
        }))
        .record(&state)
        .await;
    Ok(Json(updated))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, sticker_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let sticker = chat::get_sticker(&state.db.pool, Snowflake::from_u64(sticker_id))
        .await?
        .filter(|sticker| sticker.guild_id == guild_id)
        .ok_or(AppError::NotFound)?;
    if sticker.creator_id != Some(user.id) {
        let granted = guilds::member_permissions(&state.db.pool, guild_id, user.id).await?;
        if !granted.grants(Permissions::MANAGE_GUILD) {
            return Err(AppError::Forbidden);
        }
    }
    throttle_changes(&state, user.id)?;
    let removed = chat::delete_sticker(&state.db.pool, guild_id, sticker.id)
        .await?
        .ok_or(AppError::NotFound)?;
    local_fs::remove_all(
        &emoji_dir(&state.config),
        &[sticker_file(removed.id, removed.format)],
    )
    .await;
    announce(&state, guild_id).await?;
    Audit::new(guild_id, user.id, AuditActionType::StickerDelete)
        .target(removed.id)
        .changes(json!({ "name": removed.name }))
        .record(&state)
        .await;
    Ok("ok")
}

pub async fn serve(
    State(state): State<AppState>,
    Path(file): Path<String>,
    request: Request,
) -> AppResult<Response> {
    let (id, extension) = parse_sticker_file(&file).ok_or(AppError::NotFound)?;
    let sticker = chat::get_sticker(&state.db.pool, id)
        .await?
        .filter(|sticker| sticker.format.extension() == extension)
        .ok_or(AppError::NotFound)?;
    serve_public(
        &emoji_dir(&state.config).join(sticker_file(sticker.id, sticker.format)),
        sticker.format.content_type(),
        request,
    )
    .await
}
