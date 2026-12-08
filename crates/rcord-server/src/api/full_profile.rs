use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::friends;
use rcord_db::repos::full_profile::{self, ActivityAudience, DetailsChanges, DetailsView};
use rcord_proto::full_profile::{
    validated_decoration, validated_effect, validated_games, validated_nameplate,
    validated_nickname, validated_pronouns, FriendNickname, FriendNicknameRequest, ProfileDetails,
    ProfileIssue, UpdateProfileDetailsRequest, FRIEND_NICKNAME_UPDATE,
};
use rcord_proto::ids::{GuildId, UserId};
use std::time::Duration;

const DETAILS_LIMIT: u32 = 20;
const DETAILS_WINDOW: Duration = Duration::from_secs(60);
const NICKNAME_LIMIT: u32 = 30;
const NICKNAME_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/profile", get(own).patch(update))
        .route(
            "/users/@me/relationships/{user_id}/nickname",
            put(set_nickname),
        )
}

fn refused(issue: ProfileIssue) -> AppError {
    AppError::BadRequest(issue.message())
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub(crate) async fn details_for(
    state: &AppState,
    viewer: UserId,
    target: UserId,
    friend: bool,
    guild: Option<GuildId>,
) -> AppResult<Option<ProfileDetails>> {
    let pool = &state.db.pool;
    let own = viewer == target;
    let guild = match guild {
        Some(guild_id) if rcord_db::repos::guilds::is_member(pool, guild_id, viewer).await? => {
            Some(guild_id)
        }
        _ => None,
    };
    let audience = if own || friend {
        ActivityAudience::Everything
    } else {
        ActivityAudience::SharedInGuilds
    };
    let moderator = match guild {
        Some(guild_id) if rcord_db::repos::guilds::is_member(pool, guild_id, target).await? => {
            rcord_db::repos::guilds::member_permissions(pool, guild_id, target)
                .await?
                .moderates()
        }
        _ => false,
    };
    let mut details = full_profile::details(
        pool,
        target,
        DetailsView {
            activities: audience,
            guild,
            now: now(),
            own,
            moderator,
        },
    )
    .await?;
    if let Some(found) = details.as_mut() {
        if !own {
            found.friend_nickname = friends::nickname(pool, viewer, target).await?;
        }
    }
    Ok(details)
}

async fn own_details(state: &AppState, user_id: UserId) -> AppResult<ProfileDetails> {
    details_for(state, user_id, user_id, false, None)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn own(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<ProfileDetails>> {
    Ok(Json(own_details(&state, user.id).await?))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpdateProfileDetailsRequest>,
) -> AppResult<Json<ProfileDetails>> {
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "give pronouns, theme, avatar_decoration, profile_effect, nameplate, showcase_games or hide_activity_badges"
                .into(),
        ));
    }
    let cosmetic = body.touches_cosmetics();
    let pronouns = body
        .pronouns
        .map(|raw| validated_pronouns(raw.as_deref()))
        .transpose()
        .map_err(refused)?;
    if let Some(Some(theme)) = body.theme {
        if !theme.is_valid() {
            return Err(refused(ProfileIssue::Theme));
        }
    }
    let decoration = body
        .avatar_decoration
        .map(|raw| validated_decoration(raw.as_deref()))
        .transpose()
        .map_err(refused)?;
    let effect = body
        .profile_effect
        .map(|raw| validated_effect(raw.as_deref()))
        .transpose()
        .map_err(refused)?;
    let nameplate = body
        .nameplate
        .map(|raw| validated_nameplate(raw.as_deref()))
        .transpose()
        .map_err(refused)?;
    let games = body
        .showcase_games
        .as_deref()
        .map(validated_games)
        .transpose()
        .map_err(refused)?;
    state.throttle(
        &format!("profile-details:{}", user.id),
        DETAILS_LIMIT,
        DETAILS_WINDOW,
    )?;
    let stored = full_profile::update(
        &state.db.pool,
        user.id,
        DetailsChanges {
            pronouns: pronouns.as_ref().map(Option::as_deref),
            theme: body.theme,
            avatar_decoration: decoration.as_ref().map(Option::as_deref),
            profile_effect: effect.as_ref().map(Option::as_deref),
            nameplate: nameplate.as_ref().map(Option::as_deref),
            showcase_games: games.as_deref(),
            hide_activity_badges: body.hide_activity_badges,
        },
    )
    .await?;
    if !stored {
        return Err(AppError::NotFound);
    }
    if cosmetic {
        if let Some(profile) = rcord_db::repos::users::find_by_id(&state.db.pool, user.id).await? {
            super::users::announce_profile(&state, &profile).await?;
        }
    }
    Ok(Json(own_details(&state, user.id).await?))
}

pub async fn set_nickname(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<u64>,
    Json(body): Json<FriendNicknameRequest>,
) -> AppResult<Json<FriendNickname>> {
    let target = UserId::from_u64(user_id);
    let nickname = validated_nickname(body.nickname.as_deref()).map_err(refused)?;
    state.throttle(
        &format!("friend-nickname:{}", user.id),
        NICKNAME_LIMIT,
        NICKNAME_WINDOW,
    )?;
    if !friends::set_nickname(&state.db.pool, user.id, target, nickname.as_deref()).await? {
        return Err(AppError::NotFound);
    }
    let saved = FriendNickname {
        user_id: target,
        nickname,
    };
    let _ = state.events.send(GatewayEvent::user(
        user.id,
        FRIEND_NICKNAME_UPDATE,
        GatewayEvent::payload(&saved),
    ));
    Ok(Json(saved))
}
