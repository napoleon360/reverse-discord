use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::entrance::{self, Scope};
use rcord_db::repos::full_profile::{self, ActivityAudience, DetailsChanges, DetailsView};
use rcord_db::repos::{decorations, friends, tags};
use rcord_proto::full_profile::{
    validated_decoration, validated_effect, validated_games, validated_nameplate,
    validated_nickname, validated_pronouns, FriendNickname, FriendNicknameRequest, ProfileDetails,
    ProfileIssue, UpdateProfileDetailsRequest, FRIEND_NICKNAME_UPDATE,
};
use rcord_proto::identity::{
    validated_badge_layout, validated_entrance_shape, validated_frame, validated_name_style,
    EntranceSoundChoice, IdentityIssue,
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

fn rejected(issue: IdentityIssue) -> AppError {
    AppError::BadRequest(issue.message())
}

pub(crate) async fn checked_entrance(
    state: &AppState,
    user_id: UserId,
    raw: Option<Option<EntranceSoundChoice>>,
    guild: Option<GuildId>,
) -> AppResult<Option<Option<EntranceSoundChoice>>> {
    let Some(Some(choice)) = raw else {
        return Ok(raw);
    };
    let choice = validated_entrance_shape(&choice).map_err(rejected)?;
    if let Some(sound_id) = choice.sound_id {
        let owner = entrance::sound_guild_for_member(&state.db.pool, sound_id, user_id).await?;
        let allowed = match (owner, guild) {
            (Some(owner), Some(guild)) => owner == guild,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if !allowed {
            return Err(rejected(IdentityIssue::EntranceSound));
        }
    }
    Ok(Some(Some(choice)))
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
    let supporter = match guild {
        Some(guild_id) => rcord_db::repos::boosts::supports(pool, guild_id, target).await?,
        None => false,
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
            supporter,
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
            "give pronouns, theme, avatar_decoration, profile_effect, nameplate, profile_frame, display_name_style, custom_decoration_id, active_tag_guild_id, badge_layout, entrance_sound, showcase_games or hide_activity_badges"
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
    let frame = body
        .profile_frame
        .map(|raw| validated_frame(raw.as_deref()))
        .transpose()
        .map_err(rejected)?;
    let name_style = match body.display_name_style {
        Some(Some(request)) => Some(validated_name_style(&request).map_err(rejected)?),
        Some(None) => Some(None),
        None => None,
    };
    let layout = body
        .badge_layout
        .as_ref()
        .map(validated_badge_layout)
        .transpose()
        .map_err(rejected)?;
    let pool = &state.db.pool;
    let custom_decoration = body.custom_decoration_id;
    if let Some(Some(id)) = custom_decoration {
        if matches!(decoration, Some(Some(_))) {
            return Err(AppError::BadRequest(
                "choose either avatar_decoration or custom_decoration_id".into(),
            ));
        }
        if !decorations::exists(pool, id).await? {
            return Err(AppError::BadRequest("unknown custom_decoration_id".into()));
        }
    }
    let (decoration, custom_decoration) = match (decoration, custom_decoration) {
        (Some(Some(id)), _) => (Some(Some(id)), Some(None)),
        (_, Some(Some(id))) => (Some(None), Some(Some(id))),
        other => other,
    };
    if let Some(Some(guild_id)) = body.active_tag_guild_id {
        if !tags::can_wear(pool, user.id, guild_id).await? {
            return Err(AppError::BadRequest(
                "active_tag_guild_id must name a server you belong to that has a tag".into(),
            ));
        }
    }
    let entrance_sound = checked_entrance(&state, user.id, body.entrance_sound, None).await?;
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
            profile_frame: frame.as_ref().map(Option::as_deref),
            name_style,
            custom_decoration,
            badge_layout: layout.as_ref(),
        },
    )
    .await?;
    if !stored {
        return Err(AppError::NotFound);
    }
    if let Some(worn) = body.active_tag_guild_id {
        if !tags::set_worn(pool, user.id, worn).await? {
            return Err(AppError::BadRequest(
                "active_tag_guild_id must name a server you belong to that has a tag".into(),
            ));
        }
    }
    if let Some(choice) = entrance_sound {
        entrance::set(pool, user.id, Scope::Global, choice.as_ref()).await?;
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
