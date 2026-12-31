use super::audit::Audit;
use super::automod::{screen, Screening};
use super::messages::{compose, validated_attachments, ReplyRule};
use super::moderation::require_participation;
use super::roles::{channel_access, ChannelAccess};
use super::threads::{announce, validated_name};
use super::uploads::present;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use crate::storage::signed_url::UrlScope;
use axum::extract::{Path, Query, State};
use axum::routing::{get, patch as patch_route};
use axum::{Json, Router};
use rcord_db::repos::forums::{self, PostChanges, PostFilter, TagOutcome};
use rcord_db::repos::{attachments, messages};
use rcord_proto::forum::{
    is_auto_archive, is_media_type, media_title, tag_emoji, tag_name, CreateForumPostRequest,
    CreateForumTagRequest, ForumInfo, ForumPost, ForumPostUpdateEvent, ForumPostsPage,
    ForumPostsQuery, ForumTag, ForumTagId, UpdateForumPostRequest, UpdateForumRequest,
    UpdateForumTagRequest, AUTO_ARCHIVE_CHOICES, FORUM_POSTS_PER_CHANNEL_MAX, FORUM_POST_TAGS_MAX,
    FORUM_POST_UPDATE, FORUM_TAGS_MAX, FORUM_TAG_NAME_MAX_CHARS, FORUM_TAG_REQUIRED,
    FORUM_TAG_REQUIRED_CODE, FORUM_UPDATE, MEDIA_REQUIRED, MEDIA_REQUIRED_CODE, MEDIA_UNTITLED,
};
use rcord_proto::ids::{AttachmentId, ThreadId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{ChannelType, CreateMessageRequest};
use rcord_proto::thread::{Thread, THREAD_CREATE, THREAD_UPDATE};
use rcord_proto::Permissions;
use rcord_proto::ProtoError;
use std::time::Duration;

const POST_LIMIT: u32 = 5;
const POST_WINDOW: Duration = Duration::from_secs(60);
const CHANGE_LIMIT: u32 = 30;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const ARCHIVE_BATCH: i64 = 200;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/channels/{channel_id}/forum", get(info).patch(configure))
        .route(
            "/channels/{channel_id}/forum/tags",
            axum::routing::post(create_tag),
        )
        .route(
            "/channels/{channel_id}/forum/tags/{tag_id}",
            patch_route(update_tag).delete(delete_tag),
        )
        .route(
            "/channels/{channel_id}/forum/posts",
            get(list_posts).post(create_post),
        )
        .route(
            "/channels/{channel_id}/forum/posts/{thread_id}",
            get(show_post).patch(update_post),
        )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

async fn forum_access(
    state: &AppState,
    channel_id: u64,
    user: &AuthUser,
) -> AppResult<ChannelAccess> {
    let access = channel_access(state, channel_id, user.id).await?;
    if !access.channel.kind.holds_posts() {
        return Err(AppError::BadRequest(
            "channel_id must reference a forum or media channel".into(),
        ));
    }
    Ok(access)
}

fn moderates(access: &ChannelAccess) -> bool {
    access.granted.grants(Permissions::MANAGE_MESSAGES)
}

fn announce_forum(state: &AppState, access: &ChannelAccess, info: &ForumInfo) {
    let _ = state.events.send(GatewayEvent::channel(
        access.channel.guild_id,
        access.channel.id,
        FORUM_UPDATE,
        GatewayEvent::payload(info),
    ));
}

pub(crate) async fn decorate(state: &AppState, posts: &mut [ForumPost]) -> AppResult<()> {
    let starters: Vec<_> = posts
        .iter()
        .filter_map(|post| post.thread.starter_message_id)
        .collect();
    if starters.is_empty() {
        return Ok(());
    }
    let pool = &state.db.pool;
    let spoiled: std::collections::HashSet<_> = messages::by_ids(pool, &starters)
        .await?
        .into_iter()
        .filter(|message| message.spoiler)
        .map(|message| message.id)
        .collect();
    let channel_ids: Vec<_> = posts
        .iter()
        .map(|post| post.thread.parent_channel_id)
        .collect();
    let mut media_channels = std::collections::HashSet::new();
    for channel_id in channel_ids {
        if !media_channels.contains(&channel_id)
            && rcord_db::repos::channels::get(pool, channel_id)
                .await?
                .is_some_and(|channel| channel.kind == ChannelType::Media)
        {
            media_channels.insert(channel_id);
        }
    }
    let media_starters: Vec<_> = posts
        .iter()
        .filter(|post| media_channels.contains(&post.thread.parent_channel_id))
        .filter_map(|post| post.thread.starter_message_id)
        .collect();
    let mut files = attachments::for_messages(pool, &media_starters).await?;
    for post in posts.iter_mut() {
        let Some(starter) = post.thread.starter_message_id else {
            continue;
        };
        if let Some(stored) = files.remove(&starter) {
            let media: Vec<_> = stored
                .iter()
                .filter(|file| is_media_type(file.content_type.as_deref()))
                .collect();
            post.media_count = u32::try_from(media.len()).unwrap_or(u32::MAX);
            post.cover = media
                .first()
                .map(|file| present(state, UrlScope::Guild(post.thread.guild_id), file));
        }
        post.spoiler =
            spoiled.contains(&starter) || post.cover.as_ref().is_some_and(|cover| cover.spoiler);
        if spoiled.contains(&starter) {
            post.preview = crate::push::SPOILER_MASK.to_string();
        }
    }
    Ok(())
}

async fn decorated(state: &AppState, mut post: ForumPost) -> AppResult<ForumPost> {
    decorate(state, std::slice::from_mut(&mut post)).await?;
    Ok(post)
}

pub(crate) fn announce_post(state: &AppState, post: &ForumPost) {
    let _ = state.events.send(GatewayEvent::channel(
        post.thread.guild_id,
        post.thread.parent_channel_id,
        FORUM_POST_UPDATE,
        GatewayEvent::payload(&ForumPostUpdateEvent {
            channel_id: post.thread.parent_channel_id,
            post: post.clone(),
            author_id: None,
        }),
    ));
}

pub(crate) async fn announce_post_change(state: &AppState, thread_id: ThreadId) -> AppResult<()> {
    if let Some(post) = forums::post(&state.db.pool, thread_id).await? {
        let post = decorated(state, post).await?;
        announce(state, THREAD_UPDATE, &post.thread);
        announce_post(state, &post);
    }
    Ok(())
}

async fn current_info(state: &AppState, access: &ChannelAccess) -> AppResult<ForumInfo> {
    forums::info(&state.db.pool, access.channel.id)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn info(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<ForumInfo>> {
    let access = forum_access(&state, channel_id, &user).await?;
    Ok(Json(current_info(&state, &access).await?))
}

pub async fn configure(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<UpdateForumRequest>,
) -> AppResult<Json<ForumInfo>> {
    let access = forum_access(&state, channel_id, &user).await?;
    access.require(Permissions::MANAGE_CHANNELS)?;
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "auto_archive_secs or require_tag is required".into(),
        ));
    }
    if let Some(secs) = body
        .auto_archive_secs
        .filter(|secs| !is_auto_archive(*secs))
    {
        return Err(AppError::BadRequest(format!(
            "auto_archive_secs must be one of {AUTO_ARCHIVE_CHOICES:?}, not {secs}"
        )));
    }
    state.throttle(&format!("forum:{}", user.id), CHANGE_LIMIT, CHANGE_WINDOW)?;
    let before = current_info(&state, &access).await?;
    if let Some(secs) = body.auto_archive_secs {
        forums::set_auto_archive(&state.db.pool, access.channel.id, secs).await?;
    }
    if let Some(required) = body.require_tag {
        forums::set_require_tag(&state.db.pool, access.channel.id, required).await?;
    }
    let updated = current_info(&state, &access).await?;
    if before.auto_archive_secs != updated.auto_archive_secs
        || before.require_tag != updated.require_tag
    {
        Audit::new(
            access.channel.guild_id,
            user.id,
            AuditActionType::ChannelUpdate,
        )
        .target(access.channel.id)
        .changes(serde_json::json!({
            "auto_archive_secs": { "old": before.auto_archive_secs, "new": updated.auto_archive_secs },
            "require_tag": { "old": before.require_tag, "new": updated.require_tag },
        }))
        .record(&state)
        .await;
    }
    announce_forum(&state, &access, &updated);
    Ok(Json(updated))
}

fn checked_name(raw: &str) -> AppResult<String> {
    tag_name(raw).ok_or_else(|| {
        AppError::BadRequest(format!(
            "a tag name holds between 1 and {FORUM_TAG_NAME_MAX_CHARS} printable characters"
        ))
    })
}

fn tag_refusal(outcome: TagOutcome) -> AppResult<()> {
    match outcome {
        TagOutcome::Applied => Ok(()),
        TagOutcome::Missing => Err(AppError::NotFound),
        TagOutcome::Duplicate => Err(AppError::BadRequest(
            "another tag of this forum has that name".into(),
        )),
        TagOutcome::LimitReached => Err(AppError::BadRequest(format!(
            "a forum holds at most {FORUM_TAGS_MAX} tags"
        ))),
    }
}

pub async fn create_tag(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<CreateForumTagRequest>,
) -> AppResult<Json<ForumTag>> {
    let access = forum_access(&state, channel_id, &user).await?;
    access.require(Permissions::MANAGE_CHANNELS)?;
    let name = checked_name(&body.name)?;
    let emoji = tag_emoji(body.emoji.as_deref()).map_err(AppError::BadRequest)?;
    state.throttle(&format!("forum:{}", user.id), CHANGE_LIMIT, CHANGE_WINDOW)?;
    let tag = ForumTag {
        id: state.next_id().await,
        channel_id: access.channel.id,
        name,
        emoji,
        moderated: body.moderated,
        position: 0,
    };
    tag_refusal(forums::insert_tag(&state.db.pool, &tag).await?)?;
    let info = current_info(&state, &access).await?;
    let stored = info
        .tags
        .iter()
        .find(|stored| stored.id == tag.id)
        .cloned()
        .unwrap_or(tag);
    Audit::new(
        access.channel.guild_id,
        user.id,
        AuditActionType::ForumTagCreate,
    )
    .target(stored.id)
    .changes(serde_json::json!({
        "channel_id": access.channel.id,
        "name": stored.name,
        "emoji": stored.emoji,
        "moderated": stored.moderated,
    }))
    .record(&state)
    .await;
    announce_forum(&state, &access, &info);
    Ok(Json(stored))
}

pub async fn update_tag(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, tag_id)): Path<(u64, u64)>,
    Json(body): Json<UpdateForumTagRequest>,
) -> AppResult<Json<ForumTag>> {
    let access = forum_access(&state, channel_id, &user).await?;
    access.require(Permissions::MANAGE_CHANNELS)?;
    if body.is_empty() {
        return Err(AppError::BadRequest("nothing to change".into()));
    }
    let tag_id = ForumTagId::from_u64(tag_id);
    let before = current_info(&state, &access).await?;
    let current = before
        .tags
        .iter()
        .find(|tag| tag.id == tag_id)
        .cloned()
        .ok_or(AppError::NotFound)?;
    let next = ForumTag {
        name: match &body.name {
            Some(raw) => checked_name(raw)?,
            None => current.name.clone(),
        },
        emoji: match &body.emoji {
            Some(raw) => tag_emoji(raw.as_deref()).map_err(AppError::BadRequest)?,
            None => current.emoji.clone(),
        },
        moderated: body.moderated.unwrap_or(current.moderated),
        position: body.position.unwrap_or(current.position).clamp(0, 1_000),
        ..current.clone()
    };
    state.throttle(&format!("forum:{}", user.id), CHANGE_LIMIT, CHANGE_WINDOW)?;
    tag_refusal(forums::update_tag(&state.db.pool, &next).await?)?;
    Audit::new(
        access.channel.guild_id,
        user.id,
        AuditActionType::ForumTagUpdate,
    )
    .target(tag_id)
    .changes(serde_json::json!({
        "channel_id": access.channel.id,
        "name": { "old": current.name, "new": next.name },
        "emoji": { "old": current.emoji, "new": next.emoji },
        "moderated": { "old": current.moderated, "new": next.moderated },
    }))
    .record(&state)
    .await;
    let info = current_info(&state, &access).await?;
    announce_forum(&state, &access, &info);
    Ok(Json(next))
}

pub async fn delete_tag(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, tag_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let access = forum_access(&state, channel_id, &user).await?;
    access.require(Permissions::MANAGE_CHANNELS)?;
    let tag_id = ForumTagId::from_u64(tag_id);
    let before = current_info(&state, &access).await?;
    let removed = before
        .tags
        .iter()
        .find(|tag| tag.id == tag_id)
        .cloned()
        .ok_or(AppError::NotFound)?;
    state.throttle(&format!("forum:{}", user.id), CHANGE_LIMIT, CHANGE_WINDOW)?;
    if !forums::delete_tag(&state.db.pool, access.channel.id, tag_id).await? {
        return Err(AppError::NotFound);
    }
    Audit::new(
        access.channel.guild_id,
        user.id,
        AuditActionType::ForumTagDelete,
    )
    .target(tag_id)
    .changes(serde_json::json!({ "channel_id": access.channel.id, "name": removed.name }))
    .record(&state)
    .await;
    let info = current_info(&state, &access).await?;
    announce_forum(&state, &access, &info);
    Ok("ok")
}

fn validated_tags(
    info: &ForumInfo,
    requested: &[ForumTagId],
    kept_moderated: &[ForumTagId],
    moderator: bool,
) -> AppResult<Vec<ForumTagId>> {
    let mut kept: Vec<ForumTagId> = Vec::new();
    for id in requested {
        if !kept.contains(id) {
            kept.push(*id);
        }
    }
    if kept.len() > FORUM_POST_TAGS_MAX {
        return Err(AppError::BadRequest(format!(
            "a post carries at most {FORUM_POST_TAGS_MAX} tags"
        )));
    }
    for id in &kept {
        let tag =
            info.tags.iter().find(|tag| tag.id == *id).ok_or_else(|| {
                AppError::BadRequest("tag_ids must name tags of this forum".into())
            })?;
        if tag.moderated && !moderator && !kept_moderated.contains(id) {
            return Err(AppError::Forbidden);
        }
    }
    if !moderator {
        let dropped = kept_moderated.iter().any(|id| !kept.contains(id));
        if dropped {
            return Err(AppError::Forbidden);
        }
    }
    Ok(kept)
}

pub async fn list_posts(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Query(query): Query<ForumPostsQuery>,
) -> AppResult<Json<ForumPostsPage>> {
    let access = forum_access(&state, channel_id, &user).await?;
    let limit = query.bounded_limit();
    let offset = i64::from(query.offset.unwrap_or(0).min(100_000));
    let filter = PostFilter {
        tags: query.tags.iter().copied().take(FORUM_TAGS_MAX).collect(),
        search: query.search(),
        sort: query.sort,
        archived: query.archived,
        limit,
        offset,
    };
    let (mut posts, total) = forums::posts(&state.db.pool, access.channel.id, &filter).await?;
    decorate(&state, &mut posts).await?;
    let has_more = offset + (posts.len() as i64) < total;
    Ok(Json(ForumPostsPage {
        posts,
        total: u32::try_from(total.max(0)).unwrap_or(u32::MAX),
        has_more,
    }))
}

pub async fn show_post(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, thread_id)): Path<(u64, u64)>,
) -> AppResult<Json<ForumPost>> {
    let access = forum_access(&state, channel_id, &user).await?;
    let post = forums::post(&state.db.pool, ThreadId::from_u64(thread_id))
        .await?
        .filter(|post| post.thread.parent_channel_id == access.channel.id)
        .ok_or(AppError::NotFound)?;
    Ok(Json(decorated(&state, post).await?))
}

fn tag_required() -> AppError {
    AppError::Proto(ProtoError::new(FORUM_TAG_REQUIRED_CODE, FORUM_TAG_REQUIRED))
}

struct FirstMedia {
    name: String,
    spoiler: bool,
}

async fn first_media(
    state: &AppState,
    user_id: UserId,
    ids: &[AttachmentId],
) -> AppResult<Option<FirstMedia>> {
    let mut first = None;
    for id in ids {
        let Some(stored) = attachments::get(&state.db.pool, *id).await? else {
            continue;
        };
        if stored.uploader_id != Some(user_id) || stored.owner_message().is_some() {
            continue;
        }
        if is_media_type(stored.content_type.as_deref()) {
            first.get_or_insert(FirstMedia {
                name: stored.filename,
                spoiler: stored.spoiler,
            });
        }
    }
    Ok(first)
}

fn untitled_media(spoiler: bool, content: &str, first: Option<&FirstMedia>) -> String {
    if spoiler {
        MEDIA_UNTITLED.to_string()
    } else {
        media_title(
            content,
            first
                .filter(|file| !file.spoiler)
                .map(|file| file.name.as_str()),
        )
    }
}

pub async fn create_post(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<CreateForumPostRequest>,
) -> AppResult<Json<ForumPost>> {
    let access = forum_access(&state, channel_id, &user).await?;
    access.require(Permissions::SEND_MESSAGES)?;
    require_participation(&state, access.channel.guild_id, user.id).await?;
    let media = access.channel.kind == ChannelType::Media;
    let attachment_ids = validated_attachments(&body.attachment_ids)?;
    let first_media = if media {
        let found = first_media(&state, user.id, &attachment_ids).await?;
        if found.is_none() {
            return Err(AppError::Proto(ProtoError::new(
                MEDIA_REQUIRED_CODE,
                MEDIA_REQUIRED,
            )));
        }
        found
    } else {
        None
    };
    let title = if media && body.title.trim().is_empty() {
        validated_name(&untitled_media(
            access.channel.default_spoiler,
            &body.content,
            first_media.as_ref(),
        ))?
    } else {
        validated_name(&body.title)?
    };
    let info = current_info(&state, &access).await?;
    let tags = validated_tags(&info, &body.tag_ids, &[], moderates(&access))?;
    if info.require_tag && tags.is_empty() {
        return Err(tag_required());
    }
    if forums::post_count(&state.db.pool, access.channel.id).await? >= FORUM_POSTS_PER_CHANNEL_MAX {
        return Err(AppError::BadRequest(format!(
            "a forum holds at most {FORUM_POSTS_PER_CHANNEL_MAX} posts"
        )));
    }
    state.throttle(&format!("forum-post:{}", user.id), POST_LIMIT, POST_WINDOW)?;
    let channel = access.channel.clone();
    let request = CreateMessageRequest {
        content: body.content,
        attachment_ids,
        ..CreateMessageRequest::default()
    };
    let (starter, later) = compose(
        &state,
        user.id,
        access,
        request,
        None,
        Some(&title),
        ReplyRule::Live,
    )
    .await?;
    let stamp = now();
    let thread = Thread {
        id: state.next_id().await,
        guild_id: channel.guild_id,
        parent_channel_id: channel.id,
        starter_message_id: Some(starter.id),
        creator_id: user.id,
        name: title,
        archived: false,
        message_count: 0,
        last_message_id: None,
        created_at: stamp,
    };
    if !forums::create_post(&state.db.pool, &thread, &tags, stamp).await? {
        return Err(AppError::NotFound);
    }
    let created = forums::post(&state.db.pool, thread.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let created = decorated(&state, created).await?;
    announce(&state, THREAD_CREATE, &created.thread);
    announce_post(&state, &created);
    if let Some(later) = later {
        later.start(&state, &starter, Some(created.thread.id));
    }
    Ok(Json(created))
}

pub async fn update_post(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, thread_id)): Path<(u64, u64)>,
    Json(body): Json<UpdateForumPostRequest>,
) -> AppResult<Json<ForumPost>> {
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "title, tag_ids, pinned, locked or archived is required".into(),
        ));
    }
    let access = forum_access(&state, channel_id, &user).await?;
    let current = forums::post(&state.db.pool, ThreadId::from_u64(thread_id))
        .await?
        .filter(|post| post.thread.parent_channel_id == access.channel.id)
        .ok_or(AppError::NotFound)?;
    Ok(Json(
        apply_post_update(&state, user.id, &access, current, body).await?,
    ))
}

pub(super) async fn apply_post_update(
    state: &AppState,
    user_id: UserId,
    access: &ChannelAccess,
    current: ForumPost,
    body: UpdateForumPostRequest,
) -> AppResult<ForumPost> {
    access.participate()?;
    let moderator = moderates(access);
    let owner = current.thread.creator_id == user_id;
    if body.needs_moderator() && !moderator {
        return Err(AppError::Forbidden);
    }
    if !moderator && (!owner || current.locked) {
        return Err(AppError::Forbidden);
    }
    let title = body.title.as_deref().map(validated_name).transpose()?;
    if let Some(title) = title
        .as_deref()
        .filter(|title| *title != current.thread.name)
    {
        screen(
            state,
            Screening {
                channel: &access.channel,
                author: user_id,
                granted: access.granted,
                content: title,
                mentions: 0,
                posted: false,
                spoiler: false,
                written: None,
                files: &[],
            },
        )
        .await?;
    }
    let info = current_info(state, access).await?;
    let kept_moderated: Vec<ForumTagId> = current
        .tag_ids
        .iter()
        .copied()
        .filter(|id| info.tags.iter().any(|tag| tag.id == *id && tag.moderated))
        .collect();
    let tags = body
        .tag_ids
        .as_deref()
        .map(|requested| validated_tags(&info, requested, &kept_moderated, moderator))
        .transpose()?;
    if info.require_tag && !moderator && tags.as_ref().is_some_and(Vec::is_empty) {
        return Err(tag_required());
    }
    state.throttle(&format!("forum:{user_id}"), CHANGE_LIMIT, CHANGE_WINDOW)?;
    let changes = PostChanges {
        name: title.as_deref(),
        tag_ids: tags.as_deref(),
        pinned: body.pinned,
        locked: body.locked,
        archived: body.archived,
    };
    if !forums::update_post(&state.db.pool, current.thread.id, &changes, now()).await? {
        return Err(AppError::NotFound);
    }
    let updated = forums::post(&state.db.pool, current.thread.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let updated = decorated(state, updated).await?;
    if moderator && !owner {
        Audit::new(
            access.channel.guild_id,
            user_id,
            AuditActionType::ForumPostUpdate,
        )
        .target(current.thread.id)
        .changes(serde_json::json!({
            "channel_id": access.channel.id,
            "pinned": { "old": current.pinned, "new": updated.pinned },
            "locked": { "old": current.locked, "new": updated.locked },
            "archived": { "old": current.thread.archived, "new": updated.thread.archived },
            "name": { "old": current.thread.name, "new": updated.thread.name },
        }))
        .record(state)
        .await;
    }
    announce(state, THREAD_UPDATE, &updated.thread);
    announce_post(state, &updated);
    Ok(updated)
}

pub async fn archive_idle_posts(state: &AppState, now: i64) -> anyhow::Result<usize> {
    let mut total = 0;
    loop {
        let archived = forums::archive_idle(&state.db.pool, now, ARCHIVE_BATCH).await?;
        for entry in &archived {
            if let Err(error) = announce_post_change(state, entry.thread_id).await {
                tracing::warn!(%error, thread = %entry.thread_id, "archived post could not be announced");
            }
        }
        total += archived.len();
        if (archived.len() as i64) < ARCHIVE_BATCH {
            return Ok(total);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::ids::ChannelId;

    fn tag(id: u64, moderated: bool) -> ForumTag {
        ForumTag {
            id: ForumTagId::from_u64(id),
            channel_id: ChannelId::from_u64(1),
            name: format!("t{id}"),
            emoji: None,
            moderated,
            position: 0,
        }
    }

    fn info() -> ForumInfo {
        ForumInfo {
            channel_id: ChannelId::from_u64(1),
            auto_archive_secs: 86_400,
            tags: vec![tag(1, false), tag(2, true), tag(3, false)],
            require_tag: false,
        }
    }

    fn ids(raw: &[u64]) -> Vec<ForumTagId> {
        raw.iter().map(|id| ForumTagId::from_u64(*id)).collect()
    }

    #[test]
    fn moderated_tags_stay_in_moderator_hands() {
        assert_eq!(
            validated_tags(&info(), &ids(&[1, 1, 3]), &[], false).unwrap(),
            ids(&[1, 3])
        );
        assert!(matches!(
            validated_tags(&info(), &ids(&[2]), &[], false),
            Err(AppError::Forbidden)
        ));
        assert_eq!(
            validated_tags(&info(), &ids(&[2]), &[], true).unwrap(),
            ids(&[2])
        );
        assert_eq!(
            validated_tags(&info(), &ids(&[2, 3]), &ids(&[2]), false).unwrap(),
            ids(&[2, 3])
        );
        assert!(matches!(
            validated_tags(&info(), &ids(&[3]), &ids(&[2]), false),
            Err(AppError::Forbidden)
        ));
        assert!(matches!(
            validated_tags(&info(), &ids(&[9]), &[], true),
            Err(AppError::BadRequest(_))
        ));
        assert!(matches!(
            validated_tags(&info(), &ids(&[1, 2, 3, 4, 5, 6]), &[], true),
            Err(AppError::BadRequest(_))
        ));
    }

    #[test]
    fn an_untitled_post_of_a_spoiler_media_channel_never_borrows_its_caption_or_file_name() {
        let open = FirstMedia {
            name: "fin.png".into(),
            spoiler: false,
        };
        let veiled = FirstMedia {
            name: "fin-du-film.png".into(),
            spoiler: true,
        };
        assert_eq!(
            untitled_media(false, "Le héros meurt\nà la fin", Some(&open)),
            "Le héros meurt"
        );
        assert_eq!(untitled_media(false, "", Some(&open)), "fin.png");
        assert_eq!(
            untitled_media(true, "Le héros meurt", Some(&open)),
            MEDIA_UNTITLED
        );
        assert_eq!(untitled_media(true, "", Some(&open)), MEDIA_UNTITLED);
        assert_eq!(untitled_media(false, "", Some(&veiled)), MEDIA_UNTITLED);
        assert_eq!(
            untitled_media(false, "Coucher de soleil", Some(&veiled)),
            "Coucher de soleil"
        );
        assert_eq!(
            untitled_media(false, "Regardez ||le héros meurt||", Some(&open)),
            MEDIA_UNTITLED
        );
        assert_eq!(
            untitled_media(false, "||Le héros\nmeurt||", Some(&open)),
            MEDIA_UNTITLED
        );
    }
}
