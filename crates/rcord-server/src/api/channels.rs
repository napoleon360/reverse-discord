use super::audit::Audit;
use super::guilds::{require_member, require_permission, validated_name};
use super::roles::{managed_or_owned, throttle_changes};
use super::summaries::adult_rooms_summarized;
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use crate::storage::local_fs;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::{channels, public_web, roles, safety};
use rcord_proto::channel_tools::TEMP_OWNER_FIELDS;
use rcord_proto::gateway::{
    ChannelDeleteEvent, ChannelPermissionsSyncEvent, CHANNEL_CREATE, CHANNEL_DELETE,
    CHANNEL_PERMISSIONS_SYNC, CHANNEL_UPDATE,
};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{
    Channel, ChannelPlacement, ChannelType, CreateChannelRequest, UpdateChannelRequest,
    CHANNEL_POSITION_MAX, CHANNEL_REORDER_MAX, CHANNEL_SLOWMODE_MAX_SECS, CHANNEL_TOPIC_MAX_CHARS,
    CHANNEL_USER_LIMIT_MAX,
};
use rcord_proto::safety::{PROTECTED_ACCOUNT, PROTECTED_ACCOUNT_CODE};
use rcord_proto::social::PermissionOverwrite;
use rcord_proto::{Permissions, ProtoError};
use std::collections::{HashMap, HashSet};

const CHANNEL_TURN_STRIPES: usize = 32;

fn validated_position(position: i32) -> AppResult<i32> {
    if (0..=CHANNEL_POSITION_MAX).contains(&position) {
        Ok(position)
    } else {
        Err(AppError::BadRequest(format!(
            "position must be between 0 and {CHANNEL_POSITION_MAX}"
        )))
    }
}

fn validated_parent(
    siblings: &[Channel],
    kind: ChannelType,
    parent_id: Option<ChannelId>,
) -> AppResult<Option<ChannelId>> {
    let Some(parent_id) = parent_id else {
        return Ok(None);
    };
    if kind == ChannelType::Category {
        return Err(AppError::BadRequest(
            "a category cannot be placed inside another category".into(),
        ));
    }
    let is_category = siblings
        .iter()
        .any(|candidate| candidate.id == parent_id && candidate.kind == ChannelType::Category);
    if is_category {
        Ok(Some(parent_id))
    } else {
        Err(AppError::BadRequest(
            "parent_id must reference a category of the same guild".into(),
        ))
    }
}

fn validated_topic(kind: ChannelType, raw: &str) -> AppResult<String> {
    let topic = raw.trim();
    if topic.chars().count() > CHANNEL_TOPIC_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "topic must contain at most {CHANNEL_TOPIC_MAX_CHARS} characters"
        )));
    }
    if !topic.is_empty() && !kind.holds_messages() {
        return Err(AppError::BadRequest(
            "only text channels have a topic".into(),
        ));
    }
    Ok(topic.to_string())
}

fn validated_slowmode(kind: ChannelType, seconds: u32) -> AppResult<u32> {
    if seconds > CHANNEL_SLOWMODE_MAX_SECS {
        return Err(AppError::BadRequest(format!(
            "slowmode_secs must be between 0 and {CHANNEL_SLOWMODE_MAX_SECS}"
        )));
    }
    if seconds != 0 && !kind.holds_messages() {
        return Err(AppError::BadRequest(
            "only text channels have a slowmode".into(),
        ));
    }
    Ok(seconds)
}

fn validated_user_limit(kind: ChannelType, limit: u32) -> AppResult<u32> {
    if limit > CHANNEL_USER_LIMIT_MAX {
        return Err(AppError::BadRequest(format!(
            "user_limit must be between 0 and {CHANNEL_USER_LIMIT_MAX}"
        )));
    }
    if limit != 0 && kind != ChannelType::Voice {
        return Err(AppError::BadRequest(
            "only voice channels have a user limit".into(),
        ));
    }
    Ok(limit)
}

fn validated_generator(current: &Channel, wanted: bool) -> AppResult<bool> {
    if wanted && (current.kind != ChannelType::Voice || current.is_temporary()) {
        return Err(AppError::BadRequest(
            "only a permanent voice channel can create temporary ones".into(),
        ));
    }
    Ok(wanted)
}

fn validated_announcement(kind: ChannelType, wanted: bool) -> AppResult<bool> {
    if wanted && kind != ChannelType::Text {
        return Err(AppError::BadRequest(
            "only text channels can be announcement channels".into(),
        ));
    }
    Ok(wanted)
}

fn validated_spoiler_default(kind: ChannelType, wanted: bool) -> AppResult<bool> {
    if wanted && !kind.takes_spoiler_default() {
        return Err(AppError::BadRequest(
            "only text, forum and media channels can mask their messages by default".into(),
        ));
    }
    Ok(wanted)
}

fn validated_summaries_off(kind: ChannelType, wanted: bool) -> AppResult<bool> {
    if wanted && kind != ChannelType::Text {
        return Err(AppError::BadRequest(
            "only text channels can be kept out of conversation summaries".into(),
        ));
    }
    Ok(wanted)
}

fn validated_nsfw(kind: ChannelType, wanted: bool) -> AppResult<bool> {
    if wanted && kind == ChannelType::Category {
        return Err(AppError::BadRequest("a category cannot be 18+".into()));
    }
    Ok(wanted)
}

fn validated_encryption(kind: ChannelType, wanted: bool) -> AppResult<bool> {
    if wanted && kind != ChannelType::Voice {
        return Err(AppError::BadRequest(
            "only voice channels can encrypt their calls, stages cannot".into(),
        ));
    }
    Ok(wanted)
}

fn merged_channel(
    current: &Channel,
    siblings: &[Channel],
    patch: UpdateChannelRequest,
) -> AppResult<Channel> {
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "name, position, parent_id, topic, slowmode_secs, user_limit, is_temp_voice_generator, is_announcement, default_spoiler, summaries_disabled, voice_encrypted or nsfw is required".into(),
        ));
    }
    let name = match patch.name {
        Some(name) => validated_name(&name)?,
        None => current.name.clone(),
    };
    let position = match patch.position {
        Some(position) => validated_position(position)?,
        None => current.position,
    };
    let parent_id = match patch.parent_id {
        Some(parent_id) => validated_parent(siblings, current.kind, parent_id)?,
        None => current.parent_id,
    };
    let topic = match patch.topic {
        Some(topic) => validated_topic(current.kind, &topic)?,
        None => current.topic.clone(),
    };
    let slowmode_secs = match patch.slowmode_secs {
        Some(seconds) => validated_slowmode(current.kind, seconds)?,
        None => current.slowmode_secs,
    };
    let user_limit = match patch.user_limit {
        Some(limit) => validated_user_limit(current.kind, limit)?,
        None => current.user_limit,
    };
    let is_temp_voice_generator = match patch.is_temp_voice_generator {
        Some(wanted) => validated_generator(current, wanted)?,
        None => current.is_temp_voice_generator,
    };
    let is_announcement = match patch.is_announcement {
        Some(wanted) => validated_announcement(current.kind, wanted)?,
        None => current.is_announcement,
    };
    let default_spoiler = match patch.default_spoiler {
        Some(wanted) => validated_spoiler_default(current.kind, wanted)?,
        None => current.default_spoiler,
    };
    let summaries_disabled = match patch.summaries_disabled {
        Some(wanted) => validated_summaries_off(current.kind, wanted)?,
        None => current.summaries_disabled,
    };
    let voice_encrypted = match patch.voice_encrypted {
        Some(wanted) => validated_encryption(current.kind, wanted)?,
        None => current.voice_encrypted,
    };
    let nsfw = match patch.nsfw {
        Some(wanted) => validated_nsfw(current.kind, wanted)?,
        None => current.nsfw,
    };
    Ok(Channel {
        name,
        position,
        parent_id,
        topic,
        slowmode_secs,
        user_limit,
        is_temp_voice_generator,
        is_announcement,
        default_spoiler,
        summaries_disabled,
        voice_encrypted,
        nsfw,
        ..current.clone()
    })
}

fn planned_layout(current: &[Channel], placements: &[ChannelPlacement]) -> AppResult<Vec<Channel>> {
    if placements.is_empty() || placements.len() > CHANNEL_REORDER_MAX {
        return Err(AppError::BadRequest(format!(
            "between 1 and {CHANNEL_REORDER_MAX} channels can be placed at once"
        )));
    }
    let mut moved: Vec<Channel> = Vec::with_capacity(placements.len());
    for (index, placement) in placements.iter().enumerate() {
        if placements[..index]
            .iter()
            .any(|earlier| earlier.id == placement.id)
        {
            return Err(AppError::BadRequest(
                "a channel can only be placed once per request".into(),
            ));
        }
        let channel = current
            .iter()
            .find(|candidate| candidate.id == placement.id)
            .ok_or(AppError::NotFound)?;
        let parent_id = match placement.parent_id {
            Some(parent_id) => validated_parent(current, channel.kind, parent_id)?,
            None => channel.parent_id,
        };
        let placed = Channel {
            position: validated_position(placement.position)?,
            parent_id,
            ..channel.clone()
        };
        if placed != *channel {
            moved.push(placed);
        }
    }
    Ok(moved)
}

async fn require_reparent_authority(
    state: &AppState,
    user_id: UserId,
    channel: &Channel,
    next_parent: Option<ChannelId>,
) -> AppResult<()> {
    let granted = roles::listed_permissions(&state.db.pool, channel.guild_id, channel.id, user_id)
        .await?
        .unwrap_or(Permissions::empty());
    if granted.contains(Permissions::ADMINISTRATOR) {
        return Ok(());
    }
    let mut changed = Permissions::empty();
    for parent in [channel.parent_id, next_parent].into_iter().flatten() {
        for overwrite in roles::overwrites(&state.db.pool, parent).await? {
            changed |= overwrite.allow | overwrite.deny;
        }
    }
    if granted.contains(changed) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

fn refuse_hidden_moves(
    current: &[Channel],
    moved: &[Channel],
    visible: &[ChannelId],
) -> AppResult<()> {
    for channel in moved {
        let previous = current.iter().find(|known| known.id == channel.id);
        let reparented = previous.is_none_or(|known| known.parent_id != channel.parent_id);
        if !reparented {
            continue;
        }
        if !visible.contains(&channel.id) {
            return Err(AppError::NotFound);
        }
        if let Some(parent_id) = channel.parent_id {
            if !visible.contains(&parent_id) {
                return Err(AppError::NotFound);
            }
        }
    }
    Ok(())
}

fn public_view(channel: &Channel) -> Channel {
    Channel {
        topic: String::new(),
        voice_status: String::new(),
        ..channel.clone()
    }
}

pub(super) async fn with_overwrites(state: &AppState, mut channel: Channel) -> AppResult<Channel> {
    channel.permission_overwrites = roles::overwrites(&state.db.pool, channel.id)
        .await?
        .iter()
        .map(PermissionOverwrite::from)
        .collect();
    Ok(channel)
}

pub(super) async fn announce_update(state: &AppState, channel: &Channel) {
    let mut shown = match with_overwrites(state, channel.clone()).await {
        Ok(shown) => shown,
        Err(error) => {
            tracing::warn!(%error, "channel overwrites could not be read");
            channel.clone()
        }
    };
    if shown.public_web {
        shown.public_web = public_web::is_open(&state.db.pool, shown.id)
            .await
            .unwrap_or_default();
    }
    let _ = state.events.send(GatewayEvent::channel(
        shown.guild_id,
        shown.id,
        CHANNEL_UPDATE,
        GatewayEvent::payload(&shown),
    ));
}

pub(super) async fn announce_creation(state: &AppState, channel: &Channel) {
    let shown = match with_overwrites(state, channel.clone()).await {
        Ok(shown) => shown,
        Err(error) => {
            tracing::warn!(%error, "channel overwrites could not be read");
            channel.clone()
        }
    };
    let _ = state.events.send(GatewayEvent::channel(
        shown.guild_id,
        shown.id,
        CHANNEL_CREATE,
        GatewayEvent::payload(&shown),
    ));
}

fn permissions_sync(channel: &Channel) -> serde_json::Value {
    GatewayEvent::payload(&ChannelPermissionsSyncEvent {
        guild_id: channel.guild_id,
        channel_id: channel.id,
    })
}

pub(super) async fn witnesses(state: &AppState, channel: &Channel) -> AppResult<Vec<UserId>> {
    Ok(roles::room_audience(&state.db.pool, channel.guild_id, channel.id).await?)
}

pub(super) fn announce_permissions_sync(
    state: &AppState,
    channel: &Channel,
    witnesses: Vec<UserId>,
) {
    let _ = state.events.send(
        GatewayEvent::channel(
            channel.guild_id,
            channel.id,
            CHANNEL_PERMISSIONS_SYNC,
            permissions_sync(channel),
        )
        .witnessed_by(witnesses),
    );
}

pub(super) fn announce_removal(state: &AppState, channel: &Channel, witnesses: Vec<UserId>) {
    let _ = state.events.send(
        GatewayEvent::channel(
            channel.guild_id,
            channel.id,
            CHANNEL_DELETE,
            GatewayEvent::payload(&ChannelDeleteEvent {
                id: channel.id,
                guild_id: channel.guild_id,
            }),
        )
        .witnessed_by(witnesses),
    );
}

pub(super) fn announce_new_reading(state: &AppState, channel: &Channel) {
    let _ = state.events.send(GatewayEvent::channel(
        channel.guild_id,
        channel.id,
        CHANNEL_PERMISSIONS_SYNC,
        permissions_sync(channel),
    ));
}

pub(super) async fn shown_rooms(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<HashSet<ChannelId>> {
    let listed = channels::list_guild(&state.db.pool, guild_id).await?;
    Ok(visible_to(state, guild_id, user_id, listed)
        .await?
        .into_iter()
        .map(|channel| channel.id)
        .collect())
}

pub(crate) async fn visible_to(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    listed: Vec<Channel>,
) -> AppResult<Vec<Channel>> {
    let visible: HashSet<ChannelId> = roles::listed_channel_ids(&state.db.pool, guild_id, user_id)
        .await?
        .unwrap_or_default()
        .into_iter()
        .collect();
    let holding: HashSet<ChannelId> = listed
        .iter()
        .filter(|channel| visible.contains(&channel.id))
        .filter_map(|channel| channel.parent_id)
        .collect();
    let overwrites = roles::guild_overwrites(&state.db.pool, guild_id).await?;
    Ok(listed
        .into_iter()
        .filter_map(|channel| {
            if visible.contains(&channel.id) {
                Some(channel)
            } else if channel.kind == ChannelType::Category && holding.contains(&channel.id) {
                Some(public_view(&channel))
            } else {
                None
            }
        })
        .map(|mut channel| {
            channel.permission_overwrites = overwrites
                .iter()
                .filter(|overwrite| overwrite.channel_id == channel.id)
                .map(PermissionOverwrite::from)
                .collect();
            channel
        })
        .collect())
}

pub async fn list(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<Channel>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let listed = channels::list_guild(&state.db.pool, guild_id).await?;
    Ok(Json(visible_to(&state, guild_id, user.id, listed).await?))
}

pub async fn create(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateChannelRequest>,
) -> AppResult<Json<Channel>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_CHANNELS).await?;
    let name = validated_name(&body.name)?;
    let siblings = channels::list_guild(&state.db.pool, guild_id).await?;
    let parent_id = validated_parent(&siblings, body.kind, body.parent_id)?;
    if siblings.len() >= rcord_proto::rest::GUILD_CHANNELS_MAX {
        return Err(AppError::BadRequest(format!(
            "a server holds at most {} channels",
            rcord_proto::rest::GUILD_CHANNELS_MAX
        )));
    }
    throttle_changes(&state, user.id)?;
    let ch = Channel::new(
        state.next_id().await,
        guild_id,
        name,
        body.kind,
        parent_id,
        channels::next_position(&state.db.pool, guild_id)
            .await?
            .min(CHANNEL_POSITION_MAX),
    );
    channels::insert(&state.db.pool, &ch).await?;
    announce_creation(&state, &ch).await;
    Audit::new(guild_id, user.id, AuditActionType::ChannelCreate)
        .target(ch.id)
        .changes(serde_json::json!({ "old": null, "new": &ch }))
        .record(&state)
        .await;
    Ok(Json(ch))
}

#[derive(serde::Serialize)]
pub struct ShownChannel {
    #[serde(flatten)]
    channel: Channel,
    #[serde(skip_serializing_if = "Option::is_none")]
    adult_until: Option<MessageId>,
}

pub async fn show(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<ShownChannel>> {
    let channel = super::roles::listed_channel(&state, channel_id, user.id).await?;
    let adult_until = if user.is_bot() {
        channels::adult_until(&state.db.pool, channel.id).await?
    } else {
        None
    };
    Ok(Json(ShownChannel {
        channel: with_overwrites(&state, channel).await?,
        adult_until,
    }))
}

static CHANNEL_TURNS: [tokio::sync::Mutex<()>; CHANNEL_TURN_STRIPES] =
    [const { tokio::sync::Mutex::const_new(()) }; CHANNEL_TURN_STRIPES];

async fn channel_turn(guild_id: GuildId) -> tokio::sync::MutexGuard<'static, ()> {
    let stripe =
        usize::try_from((guild_id.as_u64() >> 22) % CHANNEL_TURN_STRIPES as u64).unwrap_or(0);
    CHANNEL_TURNS[stripe].lock().await
}

pub async fn update(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
    Json(body): Json<UpdateChannelRequest>,
) -> AppResult<Json<Channel>> {
    let (known, owner_only) = managed_or_owned(&state, channel_id, &user).await?;
    let turn = channel_turn(known.guild_id).await;
    let current = channels::get(&state.db.pool, known.id)
        .await?
        .ok_or(AppError::NotFound)?;
    super::roles::require_sight(&state, &user, &current).await?;
    if owner_only && !body.only_owner_fields() {
        return Err(AppError::Refused(ProtoError::new(
            rcord_proto::error::FORBIDDEN_CODE,
            TEMP_OWNER_FIELDS,
        )));
    }
    let siblings = channels::list_guild(&state.db.pool, current.guild_id).await?;
    let next = merged_channel(&current, &siblings, body)?;
    if next == current {
        return Ok(Json(current));
    }
    if next.parent_id != current.parent_id {
        if let Some(parent) = next
            .parent_id
            .and_then(|parent_id| siblings.iter().find(|channel| channel.id == parent_id))
        {
            super::roles::require_sight(&state, &user, parent).await?;
        }
        require_reparent_authority(&state, user.id, &current, next.parent_id).await?;
    }
    if next.nsfw && !current.nsfw && safety::is_protected(&state.db.pool, user.id).await? {
        return Err(AppError::Refused(ProtoError::new(
            PROTECTED_ACCOUNT_CODE,
            PROTECTED_ACCOUNT,
        )));
    }
    let seen = if next.parent_id == current.parent_id {
        Vec::new()
    } else {
        witnesses(&state, &current).await?
    };
    let change = Change::of(&state, Mark::Guild(next.guild_id));
    if !change
        .write(channels::update(&state.db.pool, &next))
        .await?
    {
        return Err(AppError::NotFound);
    }
    drop(turn);
    if current.is_announcement && !next.is_announcement {
        super::announcements::forget_source(&state, next.id).await?;
    }
    super::summaries::channel_changed(&state, &current, &next).await?;
    if next.nsfw != current.nsfw {
        super::safety::room_changed(&state, &next).await?;
        change.followed().await;
    }
    let next = Channel {
        public_web: next.public_web && public_web::is_open(&state.db.pool, next.id).await?,
        adult_summaries: next.nsfw && adult_rooms_summarized(&state.db.pool, next.guild_id).await?,
        ..next
    };
    announce_update(&state, &next).await;
    if next.parent_id != current.parent_id {
        announce_permissions_sync(&state, &next, seen);
        change.followed().await;
    }
    super::public_web::follow(&state, next.guild_id).await;
    Audit::new(next.guild_id, user.id, AuditActionType::ChannelUpdate)
        .target(next.id)
        .changes(serde_json::json!({ "old": &current, "new": &next }))
        .record(&state)
        .await;
    Ok(Json(next))
}

pub async fn reorder(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(placements): Json<Vec<ChannelPlacement>>,
) -> AppResult<Json<Vec<Channel>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_CHANNELS).await?;
    let turn = channel_turn(guild_id).await;
    let current = channels::list_guild(&state.db.pool, guild_id).await?;
    let moved = planned_layout(&current, &placements)?;
    let visible = roles::listed_channel_ids(&state.db.pool, guild_id, user.id)
        .await?
        .unwrap_or_default();
    refuse_hidden_moves(&current, &moved, &visible)?;
    for channel in &moved {
        if let Some(previous) = current.iter().find(|known| known.id == channel.id) {
            if previous.parent_id != channel.parent_id {
                require_reparent_authority(&state, user.id, previous, channel.parent_id).await?;
            }
        }
    }
    throttle_changes(&state, user.id)?;
    if !moved.is_empty() {
        let mut seen: HashMap<ChannelId, Vec<UserId>> = HashMap::new();
        for channel in &moved {
            let previous = current.iter().find(|known| known.id == channel.id);
            if previous.is_some_and(|known| known.parent_id != channel.parent_id) {
                seen.insert(channel.id, witnesses(&state, channel).await?);
            }
        }
        let change = Change::of(&state, Mark::Guild(guild_id));
        change
            .write(channels::apply_layout(&state.db.pool, &moved))
            .await?;
        drop(turn);
        let reparented = !seen.is_empty();
        for channel in &moved {
            announce_update(&state, channel).await;
            if let Some(seen) = seen.remove(&channel.id) {
                announce_permissions_sync(&state, channel, seen);
            }
        }
        if reparented {
            change.followed().await;
        }
        super::public_web::follow(&state, guild_id).await;
    }
    let listed = channels::list_guild(&state.db.pool, guild_id).await?;
    Ok(Json(visible_to(&state, guild_id, user.id, listed).await?))
}

pub async fn remove(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
) -> AppResult<&'static str> {
    let (channel, _) = managed_or_owned(&state, channel_id, &user).await?;
    super::roles::require_sight(&state, &user, &channel).await?;
    let seen = witnesses(&state, &channel).await?;
    let change = Change::of(&state, Mark::Guild(channel.guild_id));
    let delete = change.write(channels::delete(&state.db.pool, channel.id));
    let stored = super::deletions::paced(&state, channel.guild_id, user.id, delete).await?;
    voice_state::close_channel(&state, channel.id);
    crate::gateway::activities::close_channel(&state, channel.id);
    announce_removal(&state, &channel, seen);
    if channel.kind == ChannelType::Category {
        change.followed().await;
        super::public_web::follow(&state, channel.guild_id).await;
    }
    local_fs::remove_all(&state.config.attachment_dir, &stored).await;
    tokio::spawn(crate::maintenance::erase_set_aside(state.clone()));
    Audit::new(channel.guild_id, user.id, AuditActionType::ChannelDelete)
        .target(channel.id)
        .changes(serde_json::json!({ "old": &channel, "new": null }))
        .record(&state)
        .await;
    Ok("ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUILD: GuildId = GuildId::from_u64(1);
    const CATEGORY: ChannelId = ChannelId::from_u64(10);
    const ARCHIVE: ChannelId = ChannelId::from_u64(11);
    const GENERAL: ChannelId = ChannelId::from_u64(20);
    const LOBBY: ChannelId = ChannelId::from_u64(21);

    fn channel(
        id: ChannelId,
        kind: ChannelType,
        parent_id: Option<ChannelId>,
        position: i32,
    ) -> Channel {
        Channel {
            id,
            guild_id: GUILD,
            name: format!("salon-{id}"),
            kind,
            parent_id,
            position,
            topic: String::new(),
            slowmode_secs: 0,
            user_limit: 0,
            voice_status: String::new(),
            is_temp_voice_generator: false,
            temp_voice_owner_id: None,
            is_announcement: false,
            default_spoiler: false,
            permission_overwrites: Vec::new(),
            summaries_disabled: false,
            voice_encrypted: false,
            nsfw: false,
            public_web: false,
            adult_summaries: false,
        }
    }

    fn layout() -> Vec<Channel> {
        vec![
            channel(CATEGORY, ChannelType::Category, None, 0),
            channel(ARCHIVE, ChannelType::Category, None, 1),
            channel(GENERAL, ChannelType::Text, None, 2),
            channel(LOBBY, ChannelType::Voice, Some(CATEGORY), 3),
        ]
    }

    fn placement(
        id: ChannelId,
        position: i32,
        parent_id: Option<Option<ChannelId>>,
    ) -> ChannelPlacement {
        ChannelPlacement {
            id,
            position,
            parent_id,
        }
    }

    fn bad_request<T>(result: AppResult<T>) -> bool {
        matches!(result, Err(AppError::BadRequest(_)))
    }

    #[test]
    fn parents_must_be_categories_of_the_guild_and_categories_stay_at_the_root() {
        let listed = layout();
        assert_eq!(
            validated_parent(&listed, ChannelType::Text, None).unwrap(),
            None
        );
        assert_eq!(
            validated_parent(&listed, ChannelType::Voice, Some(CATEGORY)).unwrap(),
            Some(CATEGORY)
        );
        assert!(bad_request(validated_parent(
            &listed,
            ChannelType::Text,
            Some(GENERAL)
        )));
        assert!(bad_request(validated_parent(
            &listed,
            ChannelType::Text,
            Some(ChannelId::from_u64(99))
        )));
        assert!(bad_request(validated_parent(
            &listed,
            ChannelType::Category,
            Some(ARCHIVE)
        )));
        assert_eq!(
            validated_parent(&listed, ChannelType::Category, None).unwrap(),
            None
        );
    }

    #[test]
    fn channel_patches_are_merged_over_the_current_channel() {
        let listed = layout();
        let general = &listed[2];
        let renamed = merged_channel(
            general,
            &listed,
            UpdateChannelRequest {
                name: Some("  annonces ".into()),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("rename");
        assert_eq!(renamed.name, "annonces");
        assert_eq!(renamed.position, general.position);
        assert_eq!(renamed.parent_id, None);

        let moved = merged_channel(
            general,
            &listed,
            UpdateChannelRequest {
                position: Some(7),
                parent_id: Some(Some(ARCHIVE)),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("move");
        assert_eq!(moved.name, general.name);
        assert_eq!(moved.position, 7);
        assert_eq!(moved.parent_id, Some(ARCHIVE));

        let lobby = &listed[3];
        let detached = merged_channel(
            lobby,
            &listed,
            UpdateChannelRequest {
                parent_id: Some(None),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("detach");
        assert_eq!(detached.parent_id, None);
        assert_eq!(detached.kind, ChannelType::Voice);

        for invalid in [
            UpdateChannelRequest::default(),
            UpdateChannelRequest {
                name: Some("   ".into()),
                ..UpdateChannelRequest::default()
            },
            UpdateChannelRequest {
                position: Some(-1),
                ..UpdateChannelRequest::default()
            },
            UpdateChannelRequest {
                position: Some(CHANNEL_POSITION_MAX + 1),
                ..UpdateChannelRequest::default()
            },
            UpdateChannelRequest {
                parent_id: Some(Some(LOBBY)),
                ..UpdateChannelRequest::default()
            },
        ] {
            assert!(bad_request(merged_channel(general, &listed, invalid)));
        }
        assert!(bad_request(merged_channel(
            &listed[0],
            &listed,
            UpdateChannelRequest {
                parent_id: Some(Some(ARCHIVE)),
                ..UpdateChannelRequest::default()
            }
        )));
    }

    #[test]
    fn topics_slowmode_and_user_limits_are_bounded_and_tied_to_the_channel_kind() {
        let listed = layout();
        let general = &listed[2];
        let lobby = &listed[3];
        let described = merged_channel(
            general,
            &listed,
            UpdateChannelRequest {
                topic: Some("  Annonces de la semaine  ".into()),
                slowmode_secs: Some(30),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("topic and slowmode");
        assert_eq!(described.topic, "Annonces de la semaine");
        assert_eq!(described.slowmode_secs, 30);
        assert_eq!(described.user_limit, 0);
        assert_eq!(described.name, general.name);

        let cleared = merged_channel(
            &described,
            &listed,
            UpdateChannelRequest {
                topic: Some(String::new()),
                slowmode_secs: Some(0),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("cleared settings");
        assert_eq!(cleared.topic, "");
        assert_eq!(cleared.slowmode_secs, 0);

        let limited = merged_channel(
            lobby,
            &listed,
            UpdateChannelRequest {
                user_limit: Some(CHANNEL_USER_LIMIT_MAX),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("user limit");
        assert_eq!(limited.user_limit, 99);
        assert!(merged_channel(
            general,
            &listed,
            UpdateChannelRequest {
                topic: Some("é".repeat(CHANNEL_TOPIC_MAX_CHARS)),
                slowmode_secs: Some(CHANNEL_SLOWMODE_MAX_SECS),
                user_limit: Some(0),
                ..UpdateChannelRequest::default()
            },
        )
        .is_ok());

        for (target, invalid) in [
            (
                general,
                UpdateChannelRequest {
                    topic: Some("a".repeat(CHANNEL_TOPIC_MAX_CHARS + 1)),
                    ..UpdateChannelRequest::default()
                },
            ),
            (
                general,
                UpdateChannelRequest {
                    slowmode_secs: Some(CHANNEL_SLOWMODE_MAX_SECS + 1),
                    ..UpdateChannelRequest::default()
                },
            ),
            (
                general,
                UpdateChannelRequest {
                    user_limit: Some(5),
                    ..UpdateChannelRequest::default()
                },
            ),
            (
                lobby,
                UpdateChannelRequest {
                    user_limit: Some(CHANNEL_USER_LIMIT_MAX + 1),
                    ..UpdateChannelRequest::default()
                },
            ),
            (
                lobby,
                UpdateChannelRequest {
                    topic: Some("vocal".into()),
                    ..UpdateChannelRequest::default()
                },
            ),
            (
                lobby,
                UpdateChannelRequest {
                    slowmode_secs: Some(5),
                    ..UpdateChannelRequest::default()
                },
            ),
            (
                &listed[0],
                UpdateChannelRequest {
                    topic: Some("catégorie".into()),
                    ..UpdateChannelRequest::default()
                },
            ),
            (
                general,
                UpdateChannelRequest {
                    is_temp_voice_generator: Some(true),
                    ..UpdateChannelRequest::default()
                },
            ),
            (
                lobby,
                UpdateChannelRequest {
                    is_announcement: Some(true),
                    ..UpdateChannelRequest::default()
                },
            ),
        ] {
            assert!(bad_request(merged_channel(target, &listed, invalid)));
        }
        let generator = merged_channel(
            lobby,
            &listed,
            UpdateChannelRequest {
                is_temp_voice_generator: Some(true),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("generator");
        assert!(generator.is_temp_voice_generator);
        let temporary = Channel {
            temp_voice_owner_id: Some(UserId::from_u64(9)),
            ..lobby.clone()
        };
        assert!(bad_request(merged_channel(
            &temporary,
            &listed,
            UpdateChannelRequest {
                is_temp_voice_generator: Some(true),
                ..UpdateChannelRequest::default()
            },
        )));
        let announcement = merged_channel(
            general,
            &listed,
            UpdateChannelRequest {
                is_announcement: Some(true),
                ..UpdateChannelRequest::default()
            },
        )
        .expect("announcement");
        assert!(announcement.is_announcement);
        let statused = Channel {
            voice_status: "En ranked".into(),
            ..described.clone()
        };
        assert_eq!(public_view(&statused).voice_status, "");
        assert_eq!(public_view(&described).topic, "");
        assert_eq!(public_view(&described).slowmode_secs, 30);
    }

    #[test]
    fn layouts_list_only_the_channels_that_really_move() {
        let listed = layout();
        let moved = planned_layout(
            &listed,
            &[
                placement(CATEGORY, 0, None),
                placement(GENERAL, 0, Some(Some(CATEGORY))),
                placement(LOBBY, 1, None),
                placement(ARCHIVE, 1, Some(None)),
            ],
        )
        .expect("valid layout");
        let summary: Vec<(ChannelId, i32, Option<ChannelId>)> = moved
            .iter()
            .map(|channel| (channel.id, channel.position, channel.parent_id))
            .collect();
        assert_eq!(
            summary,
            [(GENERAL, 0, Some(CATEGORY)), (LOBBY, 1, Some(CATEGORY))]
        );
        assert!(planned_layout(&listed, &[placement(GENERAL, 2, None)])
            .expect("unchanged layout")
            .is_empty());
    }

    #[test]
    fn layouts_reject_unknown_duplicated_or_misplaced_channels() {
        let listed = layout();
        assert!(bad_request(planned_layout(&listed, &[])));
        let oversized: Vec<ChannelPlacement> = (0..=CHANNEL_REORDER_MAX)
            .map(|_| placement(GENERAL, 0, None))
            .collect();
        assert!(bad_request(planned_layout(&listed, &oversized)));
        assert!(bad_request(planned_layout(
            &listed,
            &[placement(GENERAL, 0, None), placement(GENERAL, 1, None)]
        )));
        assert!(matches!(
            planned_layout(&listed, &[placement(ChannelId::from_u64(99), 0, None)]),
            Err(AppError::NotFound)
        ));
        assert!(bad_request(planned_layout(
            &listed,
            &[placement(GENERAL, -1, None)]
        )));
        assert!(bad_request(planned_layout(
            &listed,
            &[placement(GENERAL, 0, Some(Some(LOBBY)))]
        )));
        assert!(bad_request(planned_layout(
            &listed,
            &[placement(ARCHIVE, 0, Some(Some(CATEGORY)))]
        )));
    }
}
