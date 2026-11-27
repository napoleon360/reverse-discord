use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::friends;
use rcord_db::repos::full_profile::{self, ActivityAudience, DetailsChanges, DetailsView};
use rcord_proto::full_profile::{
    validated_connection_name, validated_connection_url, validated_decoration, validated_games,
    validated_nickname, validated_pronouns, ConnectionProvider, FriendNickname,
    FriendNicknameRequest, LinkedAccount, LinkedAccountRequest, ProfileDetails, ProfileIssue,
    UpdateProfileDetailsRequest, FRIEND_NICKNAME_UPDATE,
};
use rcord_proto::ids::{GuildId, UserId};
use std::time::Duration;

const DETAILS_LIMIT: u32 = 20;
const DETAILS_WINDOW: Duration = Duration::from_secs(60);
const CONNECTION_LIMIT: u32 = 20;
const CONNECTION_WINDOW: Duration = Duration::from_secs(60);
const NICKNAME_LIMIT: u32 = 30;
const NICKNAME_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/profile", get(own).patch(update))
        .route("/users/@me/connections", get(own_connections))
        .route(
            "/users/@me/connections/{provider}",
            put(link).delete(unlink),
        )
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
    let mut details = full_profile::details(
        pool,
        target,
        DetailsView {
            hidden_connections: own,
            activities: audience,
            guild,
            now: now(),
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
            "give pronouns, theme, avatar_decoration or showcase_games".into(),
        ));
    }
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
            showcase_games: games.as_deref(),
        },
    )
    .await?;
    if !stored {
        return Err(AppError::NotFound);
    }
    Ok(Json(own_details(&state, user.id).await?))
}

pub async fn own_connections(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<LinkedAccount>>> {
    Ok(Json(
        full_profile::connections(&state.db.pool, user.id, true).await?,
    ))
}

fn provider_of(raw: &str) -> AppResult<ConnectionProvider> {
    ConnectionProvider::parse(raw).ok_or(AppError::NotFound)
}

pub async fn link(
    State(state): State<AppState>,
    user: AuthUser,
    Path(provider): Path<String>,
    Json(body): Json<LinkedAccountRequest>,
) -> AppResult<Json<LinkedAccount>> {
    let provider = provider_of(&provider)?;
    let account = LinkedAccount {
        provider,
        display_name: validated_connection_name(&body.display_name).map_err(refused)?,
        url: validated_connection_url(body.url.as_deref()).map_err(refused)?,
        visible: body.visible,
    };
    state.throttle(
        &format!("connections:{}", user.id),
        CONNECTION_LIMIT,
        CONNECTION_WINDOW,
    )?;
    full_profile::upsert_connection(&state.db.pool, user.id, &account, now()).await?;
    Ok(Json(account))
}

pub async fn unlink(
    State(state): State<AppState>,
    user: AuthUser,
    Path(provider): Path<String>,
) -> AppResult<StatusCode> {
    let provider = provider_of(&provider)?;
    state.throttle(
        &format!("connections:{}", user.id),
        CONNECTION_LIMIT,
        CONNECTION_WINDOW,
    )?;
    if full_profile::remove_connection(&state.db.pool, user.id, provider).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::NotFound)
    }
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
