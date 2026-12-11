use super::audit::Audit;
use super::guilds::{require_member, require_permission};
use super::moderation::require_participation;
use super::uploads::{invalid_multipart, io_failure};
use super::voice::require_call_access;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_state;
use crate::maintenance::{sound_dir, UPLOAD_SUFFIX};
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::media::{self, SoundError, SoundKind};
use axum::extract::{DefaultBodyLimit, Multipart, Path, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rcord_db::repos::entrance::{self, Entrance};
use rcord_db::repos::sounds::{self, NewSound, StoredSound};
use rcord_proto::identity::{ENTRANCE_SOUND_COOLDOWN_SECS, ENTRANCE_SOUND_VOLUME};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::ChannelType;
use rcord_proto::soundboard::{
    builtin_sound, GuildSound, SoundboardPlayRequest, VoiceSoundboardEvent, GUILD_SOUNDS_MAX,
    SOUND_EMOJI_MAX_CHARS, SOUND_MAX_BYTES, SOUND_MAX_DURATION_MS, SOUND_NAME_MAX_CHARS,
    SOUND_VOLUME_DEFAULT, VOICE_SOUNDBOARD,
};
use rcord_proto::Permissions;
use serde_json::json;
use std::time::Duration;
use tower::ServiceExt;
use tower_http::services::ServeFile;

const UPLOAD_LIMIT: u32 = 10;
const UPLOAD_WINDOW: Duration = Duration::from_secs(600);
const PLAY_LIMIT: u32 = 8;
const PLAY_WINDOW: Duration = Duration::from_secs(20);
const TEXT_FIELD_MAX_BYTES: usize = 256;
const SOUND_POLICY: &str = "default-src 'none'; sandbox";
const SOUND_CACHE: &str = "private, max-age=86400";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/guilds/{guild_id}/sounds",
            get(list)
                .post(upload)
                .layer(DefaultBodyLimit::max(SOUND_MAX_BYTES + 64 * 1024)),
        )
        .route("/guilds/{guild_id}/sounds/{sound_id}", delete(remove))
        .route("/guilds/{guild_id}/sounds/{sound_id}/audio", get(audio))
        .route("/voice/soundboard", post(play))
}

fn presented(sound: StoredSound) -> GuildSound {
    let content_type = SoundKind::of_stored_name(&sound.stored_name)
        .map_or(media::OCTET_STREAM, SoundKind::content_type)
        .to_string();
    GuildSound {
        id: sound.id,
        guild_id: sound.guild_id,
        name: sound.name,
        emoji: sound.emoji,
        uploader_id: sound.uploader_id,
        content_type,
        duration_ms: sound.duration_ms,
        volume: sound.volume,
        created_at: sound.created_at,
    }
}

fn validated_name(raw: Option<String>) -> AppResult<String> {
    let name = raw.unwrap_or_default().trim().to_string();
    let length = name.chars().count();
    if length == 0 || length > SOUND_NAME_MAX_CHARS || name.chars().any(char::is_control) {
        return Err(AppError::BadRequest(format!(
            "name must contain between 1 and {SOUND_NAME_MAX_CHARS} printable characters"
        )));
    }
    Ok(name)
}

fn validated_emoji(raw: Option<String>) -> AppResult<Option<String>> {
    let Some(emoji) = raw.map(|value| value.trim().to_string()) else {
        return Ok(None);
    };
    if emoji.is_empty() {
        return Ok(None);
    }
    if emoji.chars().count() > SOUND_EMOJI_MAX_CHARS || emoji.chars().any(char::is_control) {
        return Err(AppError::BadRequest(format!(
            "emoji must contain at most {SOUND_EMOJI_MAX_CHARS} printable characters"
        )));
    }
    Ok(Some(emoji))
}

fn validated_volume(raw: Option<String>) -> AppResult<f64> {
    let Some(raw) = raw.map(|value| value.trim().to_string()) else {
        return Ok(SOUND_VOLUME_DEFAULT);
    };
    if raw.is_empty() {
        return Ok(SOUND_VOLUME_DEFAULT);
    }
    match raw.parse::<f64>() {
        Ok(volume) if volume.is_finite() && (0.0..=1.0).contains(&volume) => Ok(volume),
        _ => Err(AppError::BadRequest(
            "volume must be a number between 0 and 1".into(),
        )),
    }
}

fn sound_failure(error: SoundError) -> AppError {
    AppError::BadRequest(error.to_string())
}

struct Submission {
    name: Option<String>,
    emoji: Option<String>,
    volume: Option<String>,
    file: Option<Vec<u8>>,
}

async fn text_field(field: axum::extract::multipart::Field<'_>) -> AppResult<String> {
    let bytes = field.bytes().await.map_err(invalid_multipart)?;
    if bytes.len() > TEXT_FIELD_MAX_BYTES {
        return Err(AppError::BadRequest("text fields are too long".into()));
    }
    String::from_utf8(bytes.to_vec())
        .map_err(|_| AppError::BadRequest("text fields must be UTF-8".into()))
}

async fn read_submission(multipart: &mut Multipart) -> AppResult<Submission> {
    let mut submission = Submission {
        name: None,
        emoji: None,
        volume: None,
        file: None,
    };
    while let Some(mut field) = multipart.next_field().await.map_err(invalid_multipart)? {
        match field.name() {
            Some("name") => submission.name = Some(text_field(field).await?),
            Some("emoji") => submission.emoji = Some(text_field(field).await?),
            Some("volume") => submission.volume = Some(text_field(field).await?),
            Some("file") => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(invalid_multipart)? {
                    if bytes.len() + chunk.len() > SOUND_MAX_BYTES {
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

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<GuildSound>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let listed = sounds::list(&state.db.pool, guild_id).await?;
    Ok(Json(listed.into_iter().map(presented).collect()))
}

pub async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    mut multipart: Multipart,
) -> AppResult<(StatusCode, Json<GuildSound>)> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    require_participation(&state, guild_id, user.id).await?;
    state.throttle(
        &format!("sound-upload:{}", user.id),
        UPLOAD_LIMIT,
        UPLOAD_WINDOW,
    )?;
    let submission = read_submission(&mut multipart).await?;
    let name = validated_name(submission.name)?;
    let emoji = validated_emoji(submission.emoji)?;
    let volume = validated_volume(submission.volume)?;
    let bytes = submission
        .file
        .filter(|bytes| !bytes.is_empty())
        .ok_or_else(|| AppError::BadRequest("file field is required".into()))?;
    let clip = media::sound_clip(&bytes, SOUND_MAX_DURATION_MS).map_err(sound_failure)?;
    let held = sounds::count(&state.db.pool, guild_id).await?;
    if usize::try_from(held).unwrap_or(usize::MAX) >= GUILD_SOUNDS_MAX {
        return Err(AppError::BadRequest(format!(
            "a server holds at most {GUILD_SOUNDS_MAX} sounds"
        )));
    }
    let id = state.next_id().await;
    let stored_name = clip.kind.stored_name(id);
    let directory = sound_dir(&state.config);
    local_fs::ensure(&directory).await.map_err(io_failure)?;
    let staged = directory.join(format!("{stored_name}{UPLOAD_SUFFIX}"));
    let target = directory.join(&stored_name);
    if let Err(error) = local_fs::write_bytes(&staged, &bytes).await {
        let _ = local_fs::remove(&staged).await;
        return Err(io_failure(error));
    }
    if let Err(error) = tokio::fs::rename(&staged, &target).await {
        let _ = local_fs::remove(&staged).await;
        return Err(io_failure(error));
    }
    let draft = NewSound {
        id,
        guild_id,
        name: &name,
        emoji: emoji.as_deref(),
        uploader_id: user.id,
        stored_name: &stored_name,
        duration_ms: clip.duration_ms,
        volume,
    };
    let stored = match sounds::insert(&state.db.pool, &draft, GUILD_SOUNDS_MAX).await {
        Ok(Some(stored)) => stored,
        Ok(None) => {
            let _ = local_fs::remove(&target).await;
            return Err(AppError::BadRequest(format!(
                "a server holds at most {GUILD_SOUNDS_MAX} sounds"
            )));
        }
        Err(error) => {
            let _ = local_fs::remove(&target).await;
            return Err(error.into());
        }
    };
    Audit::new(guild_id, user.id, AuditActionType::SoundCreate)
        .target(stored.id)
        .changes(json!({ "name": stored.name, "duration_ms": stored.duration_ms }))
        .record(&state)
        .await;
    Ok((StatusCode::CREATED, Json(presented(stored))))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, sound_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    let sound_id = Snowflake::from_u64(sound_id);
    require_member(&state, guild_id, user.id).await?;
    let sound = sounds::find(&state.db.pool, guild_id, sound_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if sound.uploader_id != user.id {
        require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    }
    state.throttle(
        &format!("sound-upload:{}", user.id),
        UPLOAD_LIMIT,
        UPLOAD_WINDOW,
    )?;
    let removed = sounds::delete(&state.db.pool, guild_id, sound_id)
        .await?
        .ok_or(AppError::NotFound)?;
    local_fs::remove_all(
        &sound_dir(&state.config),
        std::slice::from_ref(&removed.stored_name),
    )
    .await;
    Audit::new(guild_id, user.id, AuditActionType::SoundDelete)
        .target(removed.id)
        .changes(json!({ "name": removed.name }))
        .record(&state)
        .await;
    Ok("ok")
}

pub async fn audio(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, sound_id)): Path<(u64, u64)>,
    request: Request,
) -> AppResult<Response> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let sound = sounds::find(&state.db.pool, guild_id, Snowflake::from_u64(sound_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let kind = SoundKind::of_stored_name(&sound.stored_name).ok_or(AppError::NotFound)?;
    if !local_fs::is_plain_name(&sound.stored_name) {
        return Err(AppError::NotFound);
    }
    let path = sound_dir(&state.config).join(&sound.stored_name);
    let served = match ServeFile::new(&path).oneshot(request).await {
        Ok(served) => served,
        Err(never) => match never {},
    };
    if served.status() == StatusCode::NOT_FOUND {
        return Err(AppError::NotFound);
    }
    let mut response = served.map(axum::body::Body::new);
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind.content_type()));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(SOUND_POLICY),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(SOUND_CACHE));
    Ok(response)
}

pub async fn play(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SoundboardPlayRequest>,
) -> AppResult<Json<VoiceSoundboardEvent>> {
    let current = state.voice.get(user.id).ok_or_else(|| {
        AppError::BadRequest("join a voice channel before playing a sound".into())
    })?;
    require_call_access(&state, &current, user.id).await?;
    if current.muted() || current.deafened() {
        return Err(AppError::Forbidden);
    }
    if let Some(guild_id) = current.guild_id {
        let granted = rcord_db::repos::roles::channel_permissions(
            &state.db.pool,
            guild_id,
            current.channel_id,
            user.id,
        )
        .await?
        .unwrap_or_else(Permissions::empty);
        if !granted.grants(Permissions::USE_SOUNDBOARD) {
            return Err(AppError::Forbidden);
        }
    }
    let event = match (body.sound_id, body.builtin.as_deref()) {
        (Some(sound_id), None) => {
            let guild_id = current.guild_id.ok_or_else(|| {
                AppError::BadRequest("only the built-in sounds play in a private call".into())
            })?;
            let sound = sounds::find(&state.db.pool, guild_id, sound_id)
                .await?
                .ok_or(AppError::NotFound)?;
            VoiceSoundboardEvent {
                guild_id: current.guild_id,
                channel_id: current.channel_id,
                dm_id: current.dm_id(),
                user_id: user.id,
                sound_id: Some(sound.id),
                builtin: None,
                name: sound.name,
                emoji: sound.emoji,
                duration_ms: sound.duration_ms,
                entrance: false,
                volume: None,
            }
        }
        (None, Some(key)) => {
            let builtin = builtin_sound(key).ok_or(AppError::NotFound)?;
            VoiceSoundboardEvent {
                guild_id: current.guild_id,
                channel_id: current.channel_id,
                dm_id: current.dm_id(),
                user_id: user.id,
                sound_id: None,
                builtin: Some(builtin.key.to_string()),
                name: builtin.name.to_string(),
                emoji: Some(builtin.emoji.to_string()),
                duration_ms: builtin.duration_ms,
                entrance: false,
                volume: None,
            }
        }
        _ => {
            return Err(AppError::BadRequest(
                "name either sound_id or builtin".into(),
            ))
        }
    };
    state.throttle(&format!("soundboard:{}", user.id), PLAY_LIMIT, PLAY_WINDOW)?;
    voice_state::publish_in_channel(
        &state,
        &current,
        VOICE_SOUNDBOARD,
        GatewayEvent::payload(&event),
    );
    Ok(Json(event))
}

pub(crate) async fn play_entrance(state: &AppState, user_id: UserId) {
    if let Err(error) = entrance_for(state, user_id).await {
        tracing::warn!(?error, %user_id, "entrance sound skipped");
    }
}

async fn entrance_for(state: &AppState, user_id: UserId) -> AppResult<()> {
    let Some(current) = state.voice.get(user_id) else {
        return Ok(());
    };
    let Some(guild_id) = current.guild_id else {
        return Ok(());
    };
    if current.server_mute || current.speak_denied || current.stage_role.is_some() {
        return Ok(());
    }
    let pool = &state.db.pool;
    let voice_channel = rcord_db::repos::channels::get(pool, current.channel_id)
        .await?
        .is_some_and(|channel| channel.kind == ChannelType::Voice);
    if !voice_channel {
        return Ok(());
    }
    let granted =
        rcord_db::repos::roles::channel_permissions(pool, guild_id, current.channel_id, user_id)
            .await?
            .unwrap_or_else(Permissions::empty);
    if !granted.grants(Permissions::USE_SOUNDBOARD) || !granted.grants(Permissions::SPEAK) {
        return Ok(());
    }
    let Some(chosen) = entrance::effective(pool, guild_id, user_id).await? else {
        return Ok(());
    };
    if !state.rate_limiter.allow(
        &format!("entrance-sound:{user_id}"),
        1,
        Duration::from_secs(ENTRANCE_SOUND_COOLDOWN_SECS),
    ) {
        return Ok(());
    }
    let event = match chosen {
        Entrance::Sound(sound) => VoiceSoundboardEvent {
            guild_id: Some(guild_id),
            channel_id: current.channel_id,
            dm_id: None,
            user_id,
            sound_id: Some(sound.id),
            builtin: None,
            name: sound.name,
            emoji: sound.emoji,
            duration_ms: sound.duration_ms,
            entrance: true,
            volume: Some(ENTRANCE_SOUND_VOLUME * sound.volume),
        },
        Entrance::Builtin(key) => {
            let Some(builtin) = builtin_sound(key) else {
                return Ok(());
            };
            VoiceSoundboardEvent {
                guild_id: Some(guild_id),
                channel_id: current.channel_id,
                dm_id: None,
                user_id,
                sound_id: None,
                builtin: Some(builtin.key.to_string()),
                name: builtin.name.to_string(),
                emoji: Some(builtin.emoji.to_string()),
                duration_ms: builtin.duration_ms,
                entrance: true,
                volume: Some(ENTRANCE_SOUND_VOLUME),
            }
        }
    };
    let listeners = state.voice.members_of(current.channel_id);
    let payload = GatewayEvent::payload(&event);
    for delivery in GatewayEvent::users(&listeners, VOICE_SOUNDBOARD, &payload) {
        let _ = state.events.send(delivery);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_emojis_and_volumes_are_validated() {
        assert_eq!(
            validated_name(Some("  Klaxon ".into())).ok(),
            Some("Klaxon".into())
        );
        assert!(validated_name(None).is_err());
        assert!(validated_name(Some("   ".into())).is_err());
        assert!(validated_name(Some("é".repeat(SOUND_NAME_MAX_CHARS))).is_ok());
        assert!(validated_name(Some("é".repeat(SOUND_NAME_MAX_CHARS + 1))).is_err());
        assert!(validated_name(Some("bip\u{7}".into())).is_err());
        assert_eq!(validated_emoji(None).ok(), Some(None));
        assert_eq!(validated_emoji(Some(" ".into())).ok(), Some(None));
        assert_eq!(
            validated_emoji(Some("🎺".into())).ok(),
            Some(Some("🎺".into()))
        );
        assert!(validated_emoji(Some("x".repeat(SOUND_EMOJI_MAX_CHARS + 1))).is_err());
        assert_eq!(validated_volume(None).ok(), Some(SOUND_VOLUME_DEFAULT));
        assert_eq!(validated_volume(Some("0.25".into())).ok(), Some(0.25));
        assert_eq!(
            validated_volume(Some("".into())).ok(),
            Some(SOUND_VOLUME_DEFAULT)
        );
        for refused in ["1.5", "-0.1", "NaN", "inf", "fort"] {
            assert!(validated_volume(Some(refused.into())).is_err(), "{refused}");
        }
        let presented = presented(StoredSound {
            id: Snowflake::from_u64(3),
            guild_id: GuildId::from_u64(1),
            name: "Bip".into(),
            emoji: None,
            uploader_id: Snowflake::from_u64(2),
            stored_name: "3_mp3".into(),
            duration_ms: 400,
            volume: 1.0,
            created_at: 10,
        });
        assert_eq!(presented.content_type, "audio/mpeg");
    }
}
