use super::guilds::require_member;
use super::unseen::Unseen;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::feeds::{self as feed_engine, normalized_feed_url};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use rcord_db::repos::feeds::{self, InsertOutcome, NewFeed};
use rcord_db::repos::{channels, guilds, roles, safety};
use rcord_proto::feed::{
    ChannelFeed, CreateFeedRequest, FeedCheck, UpdateFeedRequest, FEEDS_PER_GUILD_MAX,
    FEED_LIMIT_CODE, FEED_UNREADABLE_CODE, FEED_URL_REFUSED_CODE,
};
use rcord_proto::ids::{ChannelId, GuildId, UserId, UNSEEN_CHANNEL};
use rcord_proto::rest::ChannelType;
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const CHANGE_LIMIT: u32 = 20;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const CHECK_LIMIT: u32 = 6;
const CHECK_WINDOW: Duration = Duration::from_secs(300);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/feeds", get(list).post(create))
        .route(
            "/guilds/{guild_id}/feeds/{feed_id}",
            patch(update).delete(remove),
        )
        .route("/guilds/{guild_id}/feeds/{feed_id}/check", post(check))
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

async fn require_manager(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<()> {
    require_member(state, guild_id, user_id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user_id).await?;
    let restriction = super::moderation::restriction(state, guild_id, user_id, granted).await?;
    super::moderation::check_restriction(restriction, Permissions::MANAGE_WEBHOOKS)?;
    if granted.grants(Permissions::MANAGE_WEBHOOKS) || granted.grants(Permissions::MANAGE_GUILD) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

async fn target_channel(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    channel_id: ChannelId,
) -> AppResult<ChannelId> {
    let named = channels::get(&state.db.pool, channel_id)
        .await?
        .is_some_and(|channel| channel.guild_id == guild_id && channel.kind == ChannelType::Text);
    let seen = named
        && roles::channel_permissions(&state.db.pool, guild_id, channel_id, user_id)
            .await?
            .is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL));
    if seen {
        Ok(channel_id)
    } else {
        Err(AppError::BadRequest(
            "channel_id must name a text channel of this server".into(),
        ))
    }
}

async fn owned_feed(state: &AppState, guild_id: GuildId, feed_id: u64) -> AppResult<ChannelFeed> {
    feeds::get(
        &state.db.pool,
        rcord_proto::ids::Snowflake::from_u64(feed_id),
    )
    .await?
    .filter(|feed| feed.guild_id == guild_id)
    .ok_or(AppError::NotFound)
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<ChannelFeed>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    let mut listed = feeds::list(&state.db.pool, guild_id).await?;
    let rooms: Vec<ChannelId> = listed.iter().map(|feed| feed.channel_id).collect();
    let shut = safety::shut_rooms(&state.db.pool, user.id, &rooms).await?;
    listed.retain(|feed| !shut.contains(&feed.channel_id));
    let unseen = Unseen::by(&state, guild_id, user.id).await?;
    Ok(Json(
        listed.into_iter().map(|feed| unseen.feed(feed)).collect(),
    ))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateFeedRequest>,
) -> AppResult<Json<ChannelFeed>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    let channel_id = target_channel(&state, guild_id, user.id, body.channel_id).await?;
    let (kind, url) = normalized_feed_url(&body.url, body.github)
        .map_err(|issue| AppError::Proto(ProtoError::new(FEED_URL_REFUSED_CODE, issue.reason())))?;
    state.throttle(&format!("feeds:{}", user.id), CHANGE_LIMIT, CHANGE_WINDOW)?;
    if feeds::list(&state.db.pool, guild_id).await?.len() >= FEEDS_PER_GUILD_MAX {
        return Err(limit_reached());
    }
    state
        .outbound
        .admits_resolved(&url)
        .await
        .map_err(|refusal| {
            AppError::Proto(ProtoError::new(
                FEED_URL_REFUSED_CODE,
                format!("the address is refused: {refusal}"),
            ))
        })?;
    let look = feed_engine::first_look(&state, &url)
        .await
        .map_err(|reason| AppError::Proto(ProtoError::new(FEED_UNREADABLE_CODE, reason)))?;
    let feed = ChannelFeed {
        id: state.next_id().await,
        guild_id,
        channel_id,
        kind,
        source_url: body.url.trim().to_string(),
        normalized_url: url.to_string(),
        title: look.title.chars().take(256).collect(),
        last_checked_at: Some(now()),
        last_error: None,
        error_count: 0,
        disabled: false,
        created_by: Some(user.id),
        created_at: now(),
    };
    let outcome = feeds::insert(
        &state.db.pool,
        &NewFeed {
            feed: &feed,
            last_item_id: look.newest.as_deref(),
            etag: look.etag.as_deref(),
            last_modified: look.last_modified.as_deref(),
        },
    )
    .await?;
    match outcome {
        InsertOutcome::Inserted => Ok(Json(feed)),
        InsertOutcome::LimitReached => Err(limit_reached()),
        InsertOutcome::Duplicate => Err(AppError::BadRequest(
            "this channel already follows that feed".into(),
        )),
    }
}

fn limit_reached() -> AppError {
    AppError::Proto(ProtoError::new(
        FEED_LIMIT_CODE,
        format!("a server follows at most {FEEDS_PER_GUILD_MAX} feeds"),
    ))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, feed_id)): Path<(u64, u64)>,
    Json(body): Json<UpdateFeedRequest>,
) -> AppResult<Json<ChannelFeed>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    let feed = owned_feed(&state, guild_id, feed_id).await?;
    let channel_id = match body.channel_id {
        Some(channel_id) if channel_id != UNSEEN_CHANNEL => {
            Some(target_channel(&state, guild_id, user.id, channel_id).await?)
        }
        _ => None,
    };
    state.throttle(&format!("feeds:{}", user.id), CHANGE_LIMIT, CHANGE_WINDOW)?;
    if body.enabled == Some(false) {
        feeds::disable(&state.db.pool, feed.id, "désactivé par un administrateur").await?;
    }
    feeds::update(
        &state.db.pool,
        feed.id,
        channel_id,
        body.enabled == Some(true),
    )
    .await?;
    let updated = owned_feed(&state, guild_id, feed_id).await?;
    let unseen = Unseen::by(&state, guild_id, user.id).await?;
    Ok(Json(unseen.feed(updated)))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, feed_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    let feed = owned_feed(&state, guild_id, feed_id).await?;
    feeds::delete(&state.db.pool, guild_id, feed.id).await?;
    Ok("ok")
}

async fn check(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, feed_id)): Path<(u64, u64)>,
) -> AppResult<Json<FeedCheck>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    let feed = owned_feed(&state, guild_id, feed_id).await?;
    if feed.disabled {
        return Err(AppError::BadRequest(
            "this feed is disabled: enable it again first".into(),
        ));
    }
    state.throttle(
        &format!("feed-check:{}", user.id),
        CHECK_LIMIT,
        CHECK_WINDOW,
    )?;
    feed_engine::check(&state, feed.id)
        .await
        .map(Json)
        .map_err(|reason| AppError::Proto(ProtoError::new(FEED_UNREADABLE_CODE, reason)))
}
