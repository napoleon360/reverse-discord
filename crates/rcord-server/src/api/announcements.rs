use super::guilds::require_permission;
use super::messages::channel_message;
use super::moderation::require_participation;
use super::roles::{channel_access, require_channel_permission};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rcord_db::repos::automations::{self, Identity};
use rcord_db::repos::follows::{self, Bounds, InsertOutcome, StoredFollow};
use rcord_db::repos::messages::NewMessage;
use rcord_db::repos::{channels, chat, guilds, message_apps, messages, roles, safety};
use rcord_proto::application::bot_username;
use rcord_proto::automation::AUTOMATION_AUTHOR_NAME;
use rcord_proto::channel_tools::{
    follow_author, ChannelFollow, CrosspostResult, FollowChannelRequest, FollowId, FollowTarget,
    MessageCrosspostedEvent, ALREADY_PUBLISHED, ALREADY_PUBLISHED_CODE, ANNOUNCEMENT_ONLY,
    ANNOUNCEMENT_ONLY_CODE, FOLLOWS_PER_CHANNEL_MAX, FOLLOWS_PER_GUILD_MAX, FOLLOW_LIMIT,
    FOLLOW_LIMIT_CODE, MESSAGE_CROSSPOSTED,
};
use rcord_proto::chat::ForwardedMessage;
use rcord_proto::gateway::{MessageCreate, MESSAGE_CREATE};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::interaction::AppMessage;
use rcord_proto::rest::{Channel, ChannelType, Message};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;
use tracing::warn;

const FOLLOW_RATE: u32 = 10;
const FOLLOW_WINDOW: Duration = Duration::from_secs(60);
const PUBLISH_RATE: u32 = 10;
const PUBLISH_WINDOW: Duration = Duration::from_secs(60);
const TARGETS_MAX: usize = 100;
const TARGETS_RATE: u32 = 20;
const TARGETS_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/channels/{channel_id}/followers", post(follow))
        .route("/channels/{channel_id}/follow-targets", get(targets))
        .route("/guilds/{guild_id}/follows", get(guild_follows))
        .route("/channel-follows/{follow_id}", delete(unfollow))
        .route(
            "/channels/{channel_id}/messages/{message_id}/crosspost",
            post(crosspost),
        )
}

fn announcement_only() -> AppError {
    AppError::Proto(ProtoError::new(ANNOUNCEMENT_ONLY_CODE, ANNOUNCEMENT_ONLY))
}

fn already_published() -> AppError {
    AppError::Proto(ProtoError::new(ALREADY_PUBLISHED_CODE, ALREADY_PUBLISHED))
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub fn is_announcement_channel(channel: &Channel) -> bool {
    channel.kind == ChannelType::Text && channel.is_announcement
}

async fn announcement_source(
    state: &AppState,
    channel_id: u64,
    user_id: UserId,
) -> AppResult<Channel> {
    let access = channel_access(state, channel_id, user_id).await?;
    if is_announcement_channel(&access.channel) {
        Ok(access.channel)
    } else {
        Err(announcement_only())
    }
}

async fn listed_follow(
    state: &AppState,
    follow: &StoredFollow,
) -> AppResult<Option<ChannelFollow>> {
    Ok(
        follows::listed_for_guild(&state.db.pool, follow.target_guild_id)
            .await?
            .into_iter()
            .find(|listed| listed.id == follow.id),
    )
}

async fn follower_still_sees(
    state: &AppState,
    source: &Channel,
    stored: &follows::StoredFollow,
) -> AppResult<bool> {
    let Some(creator) = stored.created_by else {
        return Ok(false);
    };
    Ok(
        roles::channel_permissions(&state.db.pool, source.guild_id, source.id, creator)
            .await?
            .is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL)),
    )
}

pub async fn follow(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<FollowChannelRequest>,
) -> AppResult<Json<ChannelFollow>> {
    let source = announcement_source(&state, channel_id, user.id).await?;
    let target = channels::get(&state.db.pool, body.target_channel_id)
        .await?
        .filter(|target| target.kind == ChannelType::Text)
        .ok_or(AppError::NotFound)?;
    if target.id == source.id {
        return Err(AppError::BadRequest(
            "an announcement channel cannot follow itself".into(),
        ));
    }
    require_channel_permission(&state, &target, user.id, Permissions::MANAGE_WEBHOOKS).await?;
    if source.nsfw && !target.nsfw {
        return Err(AppError::BadRequest(
            "an 18+ announcement channel can only be followed from an 18+ channel".into(),
        ));
    }
    state.throttle(
        &format!("channel-follow:{}", user.id),
        FOLLOW_RATE,
        FOLLOW_WINDOW,
    )?;
    let stored = StoredFollow {
        id: state.next_id().await,
        source_channel_id: source.id,
        target_channel_id: target.id,
        target_guild_id: target.guild_id,
        created_by: Some(user.id),
        created_at: now_secs(),
    };
    let bounds = Bounds {
        per_source: FOLLOWS_PER_CHANNEL_MAX,
        per_guild: FOLLOWS_PER_GUILD_MAX,
    };
    let kept = match follows::insert(&state.db.pool, &stored, bounds).await? {
        InsertOutcome::Created => stored,
        InsertOutcome::Exists => follows::for_source(&state.db.pool, source.id)
            .await?
            .into_iter()
            .find(|existing| existing.target_channel_id == target.id)
            .ok_or(AppError::NotFound)?,
        InsertOutcome::Full => {
            return Err(AppError::Proto(ProtoError::new(
                FOLLOW_LIMIT_CODE,
                FOLLOW_LIMIT,
            )))
        }
    };
    listed_follow(&state, &kept)
        .await?
        .map(Json)
        .ok_or(AppError::NotFound)
}

pub async fn targets(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<Vec<FollowTarget>>> {
    let source = announcement_source(&state, channel_id, user.id).await?;
    state.throttle(
        &format!("follow-targets:{}", user.id),
        TARGETS_RATE,
        TARGETS_WINDOW,
    )?;
    let pool = &state.db.pool;
    let followed = follows::followed_targets(pool, source.id).await?;
    let mut listed: Vec<FollowTarget> = Vec::new();
    for guild in guilds::list_for_user(pool, user.id).await? {
        if listed.len() >= TARGETS_MAX {
            break;
        }
        if !guilds::member_permissions(pool, guild.id, user.id)
            .await?
            .grants(Permissions::MANAGE_WEBHOOKS)
        {
            continue;
        }
        for channel in channels::list_guild(pool, guild.id).await? {
            if channel.kind != ChannelType::Text
                || channel.id == source.id
                || listed.len() >= TARGETS_MAX
            {
                continue;
            }
            let granted = roles::channel_permissions(pool, guild.id, channel.id, user.id)
                .await?
                .unwrap_or_else(Permissions::empty);
            if !granted.contains(Permissions::VIEW_CHANNEL)
                || !granted.grants(Permissions::MANAGE_WEBHOOKS)
            {
                continue;
            }
            listed.push(FollowTarget {
                guild_id: guild.id,
                guild_name: guild.name.clone(),
                channel_id: channel.id,
                channel_name: channel.name,
                followed: followed.contains(&channel.id),
            });
        }
    }
    Ok(Json(listed))
}

pub async fn guild_follows(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<ChannelFollow>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_WEBHOOKS).await?;
    let mut listed = follows::listed_for_guild(&state.db.pool, guild_id).await?;
    let rooms: Vec<ChannelId> = listed
        .iter()
        .flat_map(|follow| [follow.source_channel_id, follow.target_channel_id])
        .collect();
    let shut = safety::shut_rooms(&state.db.pool, user.id, &rooms).await?;
    listed.retain(|follow| {
        !shut.contains(&follow.source_channel_id) && !shut.contains(&follow.target_channel_id)
    });
    Ok(Json(listed))
}

pub async fn unfollow(
    State(state): State<AppState>,
    user: AuthUser,
    Path(follow_id): Path<u64>,
) -> AppResult<&'static str> {
    let stored = follows::get(&state.db.pool, FollowId::from_u64(follow_id))
        .await?
        .ok_or(AppError::NotFound)?;
    require_permission(
        &state,
        stored.target_guild_id,
        user.id,
        Permissions::MANAGE_WEBHOOKS,
    )
    .await?;
    if !follows::delete(&state.db.pool, stored.id).await? {
        return Err(AppError::NotFound);
    }
    Ok("ok")
}

fn may_publish(granted: Permissions, own: bool) -> bool {
    granted.grants(Permissions::MANAGE_MESSAGES)
        || (own && granted.grants(Permissions::SEND_MESSAGES))
}

pub async fn crosspost(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<CrosspostResult>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    let channel = access.channel.clone();
    if !is_announcement_channel(&channel) {
        return Err(announcement_only());
    }
    let message = channel_message(&state, &channel, message_id).await?;
    if message.thread_id.is_some() || message.expires_at.is_some() {
        return Err(announcement_only());
    }
    let relayed = message_apps::get(&state.db.pool, message.id)
        .await?
        .is_some_and(|app| app.follow_id.is_some());
    if relayed {
        return Err(AppError::BadRequest(
            "a relayed announcement cannot be published again".into(),
        ));
    }
    if !may_publish(access.granted, message.author_id == user.id) {
        return Err(AppError::Forbidden);
    }
    require_participation(&state, channel.guild_id, user.id).await?;
    state.throttle(
        &format!("crosspost:{}", user.id),
        PUBLISH_RATE,
        PUBLISH_WINDOW,
    )?;
    let mut hydrated = vec![message];
    super::messages::hydrate(&state, &mut hydrated, user.id).await?;
    let message = hydrated.remove(0);
    if message.crossposted {
        return Err(already_published());
    }
    let snapshot = super::forwards::channel_snapshot(&state, channel.guild_id, &message).await?;
    let source_guild = guilds::get(&state.db.pool, channel.guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let author_name = follow_author(&source_guild.name, &channel.name);
    let targets = follows::for_source(&state.db.pool, channel.id).await?;
    if !follows::claim_publication(&state.db.pool, message.id, user.id, now_secs()).await? {
        return Err(already_published());
    }
    let mut delivered: u32 = 0;
    for stored in targets {
        if !follower_still_sees(&state, &channel, &stored).await? {
            follows::delete(&state.db.pool, stored.id).await?;
            continue;
        }
        match relay(&state, &channel, &stored, &author_name, &snapshot).await {
            Ok(true) => delivered += 1,
            Ok(false) => {}
            Err(error) => {
                warn!(%error, follow = %stored.id, "an announcement could not be relayed")
            }
        }
    }
    follows::record_delivered(&state.db.pool, message.id, delivered).await?;
    let _ = state.events.send(GatewayEvent::channel(
        channel.guild_id,
        channel.id,
        MESSAGE_CROSSPOSTED,
        GatewayEvent::payload(&MessageCrosspostedEvent {
            guild_id: channel.guild_id,
            channel_id: channel.id,
            message_id: message.id,
        }),
    ));
    Ok(Json(CrosspostResult {
        message_id: message.id,
        delivered,
    }))
}

async fn relay_author(state: &AppState, guild_id: GuildId) -> AppResult<UserId> {
    let candidate = state.next_id().await;
    let username = bot_username(AUTOMATION_AUTHOR_NAME, candidate.as_u64());
    Ok(automations::ensure_identity(
        &state.db.pool,
        guild_id,
        Identity {
            user_id: candidate,
            username: &username,
            display_name: AUTOMATION_AUTHOR_NAME,
        },
    )
    .await?)
}

async fn relay(
    state: &AppState,
    source: &Channel,
    stored: &StoredFollow,
    author_name: &str,
    snapshot: &ForwardedMessage,
) -> AppResult<bool> {
    let Some(target) = channels::get(&state.db.pool, stored.target_channel_id)
        .await?
        .filter(|target| {
            target.kind == ChannelType::Text
                && target.guild_id == stored.target_guild_id
                && (target.nsfw || !source.nsfw)
        })
    else {
        return Ok(false);
    };
    let author = relay_author(state, target.guild_id).await?;
    let screened = super::automod::screen(
        state,
        super::automod::Screening {
            channel: &target,
            author,
            granted: Permissions::empty(),
            content: &snapshot.content,
            mentions: 0,
            posted: false,
            spoiler: snapshot.spoiler,
            written: None,
            files: &[],
        },
    )
    .await;
    if screened.is_err() {
        return Ok(false);
    }
    let app = AppMessage {
        follow_id: Some(stored.id),
        author_name: Some(author_name.to_string()),
        ..AppMessage::default()
    };
    let msg = Message {
        author_bot: true,
        app: Some(Box::new(app.clone())),
        forwarded: Some(Box::new(snapshot.clone())),
        spoiler: target.default_spoiler,
        ..Message::plain(state.next_id().await, target.id, author, "")
    };
    let draft = NewMessage {
        message: &msg,
        attachment_ids: &[],
        notified: &[],
    };
    if !messages::create(&state.db.pool, &draft).await? {
        return Ok(false);
    }
    message_apps::insert(&state.db.pool, msg.id, &app).await?;
    chat::insert_forward(&state.db.pool, msg.id, snapshot).await?;
    let _ = state.events.send(GatewayEvent::channel(
        target.guild_id,
        target.id,
        MESSAGE_CREATE,
        GatewayEvent::payload(&MessageCreate::new(target.guild_id, &msg)),
    ));
    Ok(true)
}

pub async fn forget_source(state: &AppState, channel_id: ChannelId) -> AppResult<u64> {
    Ok(follows::delete_for_source(&state.db.pool, channel_id).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authors_publish_their_own_messages_and_moderators_any() {
        let member = Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES;
        assert!(may_publish(member, true));
        assert!(!may_publish(member, false));
        assert!(may_publish(
            Permissions::VIEW_CHANNEL | Permissions::MANAGE_MESSAGES,
            false
        ));
        assert!(!may_publish(Permissions::VIEW_CHANNEL, true));
        let mut announcement = Channel::new(
            ChannelId::from_u64(2),
            GuildId::from_u64(1),
            "annonces",
            ChannelType::Text,
            None,
            0,
        );
        assert!(!is_announcement_channel(&announcement));
        announcement.is_announcement = true;
        assert!(is_announcement_channel(&announcement));
    }
}
