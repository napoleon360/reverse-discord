use super::audit::Audit;
use super::guilds::{announce_update, require_member, require_permission};
use super::profile_media::{self, ProfileImage};
use super::users::bounded_text;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{DefaultBodyLimit, Multipart, Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::entrance::{self, Scope};
use rcord_db::repos::guilds::{self, GuildMedia};
use rcord_db::repos::profiles::{self, ProfileChanges};
use rcord_proto::full_profile::{validated_decoration, validated_effect, validated_nameplate};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::preferences::is_accent_color;
use rcord_proto::profile::{
    GuildMemberProfile, UpdateGuildProfileRequest, GUILD_BIO_MAX_CHARS,
    GUILD_MEMBER_PROFILE_UPDATE, GUILD_NICK_MAX_CHARS,
};
use rcord_proto::rest::Guild;
use rcord_proto::Permissions;
use serde_json::json;
use std::time::Duration;

const PROFILE_LIMIT: u32 = 10;
const PROFILE_WINDOW: Duration = Duration::from_secs(60);
const MEDIA_LIMIT: u32 = 10;
const MEDIA_WINDOW: Duration = Duration::from_secs(600);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/guilds/{guild_id}/icon",
            post(upload_icon)
                .delete(remove_icon)
                .layer(DefaultBodyLimit::max(ProfileImage::GuildIcon.body_limit())),
        )
        .route(
            "/guilds/{guild_id}/banner",
            post(upload_banner)
                .delete(remove_banner)
                .layer(DefaultBodyLimit::max(
                    ProfileImage::GuildBanner.body_limit(),
                )),
        )
        .route("/guilds/{guild_id}/member-profiles", get(list))
        .route("/guilds/{guild_id}/members/@me", get(show).patch(update))
        .route(
            "/guilds/{guild_id}/members/@me/avatar",
            post(upload_avatar)
                .delete(remove_avatar)
                .layer(DefaultBodyLimit::max(
                    ProfileImage::MemberAvatar.body_limit(),
                )),
        )
}

fn validated_changes(body: UpdateGuildProfileRequest) -> AppResult<UpdateGuildProfileRequest> {
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "nick, bio, accent_color, theme, avatar_decoration, profile_effect, nameplate or entrance_sound is required"
                .into(),
        ));
    }
    if let Some(Some(theme)) = body.theme {
        if !theme.is_valid() {
            return Err(AppError::BadRequest(
                "theme colors must be between 0 and 16777215".into(),
            ));
        }
    }
    let avatar_decoration = body
        .avatar_decoration
        .map(|raw| validated_decoration(raw.as_deref()))
        .transpose()
        .map_err(|issue| AppError::BadRequest(issue.message()))?;
    let profile_effect = body
        .profile_effect
        .map(|raw| validated_effect(raw.as_deref()))
        .transpose()
        .map_err(|issue| AppError::BadRequest(issue.message()))?;
    let nameplate = body
        .nameplate
        .map(|raw| validated_nameplate(raw.as_deref()))
        .transpose()
        .map_err(|issue| AppError::BadRequest(issue.message()))?;
    if let Some(Some(color)) = body.accent_color {
        if !is_accent_color(color) {
            return Err(AppError::BadRequest(
                "accent_color must be between 0 and 16777215".into(),
            ));
        }
    }
    Ok(UpdateGuildProfileRequest {
        nick: validated_nick(body.nick)?,
        bio: bounded_text("bio", body.bio, GUILD_BIO_MAX_CHARS, true)?,
        accent_color: body.accent_color,
        theme: body.theme,
        avatar_decoration,
        profile_effect,
        nameplate,
        entrance_sound: body.entrance_sound,
    })
}

pub(super) fn validated_nick(raw: Option<Option<String>>) -> AppResult<Option<Option<String>>> {
    let nick = bounded_text("nick", raw, GUILD_NICK_MAX_CHARS, false)?;
    if let Some(Some(name)) = &nick {
        crate::system::refuse_reserved(name)?;
    }
    Ok(nick)
}

pub(super) fn announce(state: &AppState, profile: &GuildMemberProfile) {
    let _ = state.events.send(GatewayEvent::guild(
        profile.guild_id,
        GUILD_MEMBER_PROFILE_UPDATE,
        GatewayEvent::payload(profile),
    ));
    super::guide::progressed(state, profile.guild_id, profile.user_id);
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<GuildMemberProfile>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(profiles::list(&state.db.pool, guild_id).await?))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildMemberProfile>> {
    let guild_id = GuildId::from_u64(guild_id);
    let mut profile = profiles::get(&state.db.pool, guild_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    profile.entrance_sound =
        entrance::describe(&state.db.pool, user.id, Scope::Guild(guild_id)).await?;
    Ok(Json(profile))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateGuildProfileRequest>,
) -> AppResult<Json<GuildMemberProfile>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    super::moderation::require_participation(&state, guild_id, user.id).await?;
    let changes = validated_changes(body)?;
    let entrance_sound = super::full_profile::checked_entrance(
        &state,
        user.id,
        changes.entrance_sound.clone(),
        Some(guild_id),
    )
    .await?;
    state.throttle(
        &format!("member-profile:{}", user.id),
        PROFILE_LIMIT,
        PROFILE_WINDOW,
    )?;
    let pool = &state.db.pool;
    let mut profile = if changes.only_entrance_sound() {
        profiles::get(pool, guild_id, user.id).await?
    } else {
        let updated = profiles::update(
            pool,
            guild_id,
            user.id,
            ProfileChanges {
                nick: changes.nick.as_ref().map(Option::as_deref),
                bio: changes.bio.as_ref().map(Option::as_deref),
                accent_color: changes.accent_color,
                theme: changes.theme,
                avatar_decoration: changes.avatar_decoration.as_ref().map(Option::as_deref),
                profile_effect: changes.profile_effect.as_ref().map(Option::as_deref),
                nameplate: changes.nameplate.as_ref().map(Option::as_deref),
            },
        )
        .await?;
        if let Some(found) = updated.as_ref() {
            announce(&state, found);
        }
        updated
    }
    .ok_or(AppError::NotFound)?;
    if let Some(choice) = entrance_sound {
        entrance::set(pool, user.id, Scope::Guild(guild_id), choice.as_ref()).await?;
    }
    profile.entrance_sound = entrance::describe(pool, user.id, Scope::Guild(guild_id)).await?;
    Ok(Json(profile))
}

async fn replace_member_avatar(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    next: Option<String>,
) -> AppResult<GuildMemberProfile> {
    let (previous, profile) =
        profiles::replace_avatar(&state.db.pool, guild_id, user_id, next.as_deref())
            .await?
            .ok_or(AppError::NotFound)?;
    profile_media::discard(state, previous.as_deref()).await;
    announce(state, &profile);
    Ok(profile)
}

fn throttle_media(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("profile-media:{user_id}"),
        MEDIA_LIMIT,
        MEDIA_WINDOW,
    )
}

pub async fn upload_avatar(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    mut multipart: Multipart,
) -> AppResult<Json<GuildMemberProfile>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    throttle_media(&state, user.id)?;
    let path = profile_media::receive(
        &state,
        &mut multipart,
        ProfileImage::MemberAvatar,
        user.id,
        user.id,
    )
    .await?;
    match replace_member_avatar(&state, guild_id, user.id, Some(path.clone())).await {
        Ok(profile) => Ok(Json(profile)),
        Err(error) => {
            profile_media::discard(&state, Some(&path)).await;
            Err(error)
        }
    }
}

pub async fn remove_avatar(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildMemberProfile>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    throttle_media(&state, user.id)?;
    Ok(Json(
        replace_member_avatar(&state, guild_id, user.id, None).await?,
    ))
}

const fn guild_image(media: GuildMedia) -> ProfileImage {
    match media {
        GuildMedia::Icon => ProfileImage::GuildIcon,
        GuildMedia::Banner => ProfileImage::GuildBanner,
    }
}

const fn media_field(media: GuildMedia) -> &'static str {
    match media {
        GuildMedia::Icon => "icon_url",
        GuildMedia::Banner => "banner_url",
    }
}

async fn replace_guild_media(
    state: &AppState,
    guild_id: GuildId,
    actor: UserId,
    media: GuildMedia,
    next: Option<String>,
) -> AppResult<Guild> {
    let (previous, guild) = guilds::replace_media(&state.db.pool, guild_id, media, next.as_deref())
        .await?
        .ok_or(AppError::NotFound)?;
    profile_media::discard(state, previous.as_deref()).await;
    announce_update(state, &guild);
    let field = media_field(media);
    Audit::new(guild_id, actor, AuditActionType::GuildUpdate)
        .target(guild_id)
        .changes(json!({ field: { "old": previous, "new": next } }))
        .record(state)
        .await;
    Ok(guild)
}

async fn upload_guild_media(
    state: &AppState,
    user_id: UserId,
    guild_id: GuildId,
    media: GuildMedia,
    multipart: &mut Multipart,
) -> AppResult<Guild> {
    require_permission(state, guild_id, user_id, Permissions::MANAGE_GUILD).await?;
    throttle_media(state, user_id)?;
    let owner = rcord_db::repos::guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?
        .owner_id;
    let path =
        profile_media::receive(state, multipart, guild_image(media), guild_id, owner).await?;
    match replace_guild_media(state, guild_id, user_id, media, Some(path.clone())).await {
        Ok(guild) => Ok(guild),
        Err(error) => {
            profile_media::discard(state, Some(&path)).await;
            Err(error)
        }
    }
}

async fn remove_guild_media(
    state: &AppState,
    user_id: UserId,
    guild_id: GuildId,
    media: GuildMedia,
) -> AppResult<Guild> {
    require_permission(state, guild_id, user_id, Permissions::MANAGE_GUILD).await?;
    throttle_media(state, user_id)?;
    replace_guild_media(state, guild_id, user_id, media, None).await
}

pub async fn upload_icon(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    mut multipart: Multipart,
) -> AppResult<Json<Guild>> {
    let guild_id = GuildId::from_u64(guild_id);
    Ok(Json(
        upload_guild_media(&state, user.id, guild_id, GuildMedia::Icon, &mut multipart).await?,
    ))
}

pub async fn remove_icon(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Guild>> {
    let guild_id = GuildId::from_u64(guild_id);
    Ok(Json(
        remove_guild_media(&state, user.id, guild_id, GuildMedia::Icon).await?,
    ))
}

pub async fn upload_banner(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    mut multipart: Multipart,
) -> AppResult<Json<Guild>> {
    let guild_id = GuildId::from_u64(guild_id);
    Ok(Json(
        upload_guild_media(
            &state,
            user.id,
            guild_id,
            GuildMedia::Banner,
            &mut multipart,
        )
        .await?,
    ))
}

pub async fn remove_banner(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Guild>> {
    let guild_id = GuildId::from_u64(guild_id);
    Ok(Json(
        remove_guild_media(&state, user.id, guild_id, GuildMedia::Banner).await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_profile_changes_are_bounded_and_trimmed() {
        let accepted = validated_changes(UpdateGuildProfileRequest {
            nick: Some(Some("  Robert  ".into())),
            bio: Some(Some("ligne 1\nligne 2".into())),
            accent_color: Some(Some(0x00FF00)),
            ..UpdateGuildProfileRequest::default()
        })
        .expect("valid");
        assert_eq!(accepted.nick, Some(Some("Robert".into())));
        assert_eq!(accepted.bio, Some(Some("ligne 1\nligne 2".into())));
        let cleared = validated_changes(UpdateGuildProfileRequest {
            nick: Some(Some("   ".into())),
            ..UpdateGuildProfileRequest::default()
        })
        .expect("cleared");
        assert_eq!(cleared.nick, Some(None));
        for refused in [
            UpdateGuildProfileRequest::default(),
            UpdateGuildProfileRequest {
                nick: Some(Some("n".repeat(GUILD_NICK_MAX_CHARS + 1))),
                ..UpdateGuildProfileRequest::default()
            },
            UpdateGuildProfileRequest {
                nick: Some(Some("deux\nlignes".into())),
                ..UpdateGuildProfileRequest::default()
            },
            UpdateGuildProfileRequest {
                accent_color: Some(Some(0x0100_0000)),
                ..UpdateGuildProfileRequest::default()
            },
            UpdateGuildProfileRequest {
                avatar_decoration: Some(Some("https://example.org/cadre.png".into())),
                ..UpdateGuildProfileRequest::default()
            },
            UpdateGuildProfileRequest {
                profile_effect: Some(Some("confettis".into())),
                ..UpdateGuildProfileRequest::default()
            },
            UpdateGuildProfileRequest {
                nameplate: Some(Some("data:image/svg+xml,<svg/>".into())),
                ..UpdateGuildProfileRequest::default()
            },
            UpdateGuildProfileRequest {
                theme: Some(Some(rcord_proto::full_profile::ProfileTheme {
                    primary: 0x0100_0000,
                    accent: 0,
                })),
                ..UpdateGuildProfileRequest::default()
            },
        ] {
            assert!(matches!(
                validated_changes(refused),
                Err(AppError::BadRequest(_))
            ));
        }
        let dressed = validated_changes(UpdateGuildProfileRequest {
            avatar_decoration: Some(Some(" nebula ".into())),
            profile_effect: Some(None),
            ..UpdateGuildProfileRequest::default()
        })
        .expect("dressed");
        assert_eq!(dressed.avatar_decoration, Some(Some("nebula".into())));
        assert_eq!(dressed.profile_effect, Some(None));
    }
}
