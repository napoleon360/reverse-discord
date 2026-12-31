use super::audit::Audit;
use super::users::removal_only;
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence::Viewer;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::gateway::{presence, voice_state};
use crate::state::AppState;
use crate::storage::local_fs;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::{channels, emojis, guilds, instance, official_bot, users};
use rcord_proto::discovery::{GuildTemplate, TemplateChannel};
use rcord_proto::gateway::{
    GuildCreateEvent, GuildDeleteEvent, GuildMemberAddEvent, GuildMemberRemoveEvent, GUILD_DELETE,
    GUILD_MEMBER_ADD, GUILD_MEMBER_REMOVE, GUILD_UPDATE,
};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{
    Channel, ChannelType, CreateGuildRequest, Guild, GuildCounts, MemberActivities,
    TransferOwnershipRequest, UpdateGuildRequest, User,
};
use rcord_proto::Permissions;
use std::time::Duration;

const NAME_MAX_CHARS: usize = 64;
const CHANGE_LIMIT: u32 = 30;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const MEMBERSHIP_RETRIES: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(30),
];

pub(super) fn validated_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    if (1..=NAME_MAX_CHARS).contains(&name.chars().count()) {
        Ok(name.to_string())
    } else {
        Err(AppError::BadRequest(format!(
            "name must contain between 1 and {NAME_MAX_CHARS} characters"
        )))
    }
}

pub(super) async fn require_member(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<()> {
    if guilds::is_member(&state.db.pool, guild_id, user_id).await? {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

pub(super) async fn require_permission(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    required: Permissions,
) -> AppResult<()> {
    require_member(state, guild_id, user_id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user_id).await?;
    if !super::moderation::UNRESTRICTED.contains(required) {
        let restriction = super::moderation::restriction(state, guild_id, user_id, granted).await?;
        super::moderation::check_restriction(restriction, required)?;
    }
    if granted.grants(required) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

async fn owned_guild(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<Guild> {
    require_member(state, guild_id, user_id).await?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if guild.owner_id == user_id {
        Ok(guild)
    } else {
        Err(AppError::Forbidden)
    }
}

fn throttle_changes(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("guild-change:{user_id}"),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )
}

fn validated_update(body: UpdateGuildRequest) -> AppResult<UpdateGuildRequest> {
    if body.is_empty() {
        return Err(AppError::BadRequest("name or icon_url is required".into()));
    }
    let name = match body.name {
        Some(name) => Some(validated_name(&name)?),
        None => None,
    };
    Ok(UpdateGuildRequest {
        name,
        icon_url: removal_only("icon_url", body.icon_url)?,
    })
}

pub(super) fn announce_update(state: &AppState, guild: &Guild) {
    let _ = state.events.send(GatewayEvent::guild(
        guild.id,
        GUILD_UPDATE,
        GatewayEvent::payload(guild),
    ));
}

pub async fn list(State(state): State<AppState>, user: Caller) -> AppResult<Json<Vec<Guild>>> {
    Ok(Json(guilds::list_for_user(&state.db.pool, user.id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateGuildRequest>,
) -> AppResult<Json<Guild>> {
    let name = validated_name(&body.name)?;
    let settings = instance::settings(&state.db.pool).await?;
    if let Some(limit) = settings.max_guilds_per_user {
        if instance::owned_guild_count(&state.db.pool, user.id).await? >= limit {
            return Err(AppError::BadRequest(format!(
                "this instance allows at most {limit} servers per user"
            )));
        }
    }
    let guild = Guild {
        id: state.next_id().await,
        name,
        owner_id: user.id,
        icon_url: None,
        banner_url: None,
        summaries_enabled: false,
        summaries_adult_rooms: false,
    };
    let defaults = match body.template {
        Some(template) => templated_channels(&state, guild.id, template).await,
        None => vec![
            channel_of(
                state.next_id().await,
                guild.id,
                "general",
                ChannelType::Text,
                None,
                0,
            ),
            channel_of(
                state.next_id().await,
                guild.id,
                "General",
                ChannelType::Voice,
                None,
                1,
            ),
        ],
    };
    guilds::create(&state.db.pool, &guild, &defaults).await?;
    announce_membership(&state, user.id, &guild).await;
    crate::official_bot::welcome(&state, guild.id).await;
    Ok(Json(guild))
}

fn channel_of(
    id: rcord_proto::ids::ChannelId,
    guild_id: GuildId,
    name: &str,
    kind: ChannelType,
    parent_id: Option<rcord_proto::ids::ChannelId>,
    position: i32,
) -> Channel {
    Channel {
        id,
        guild_id,
        name: name.into(),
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
    }
}

async fn templated_channels(
    state: &AppState,
    guild_id: GuildId,
    template: GuildTemplate,
) -> Vec<Channel> {
    let mut channels = Vec::new();
    let mut position = 0;
    for (category, entries) in template.layout() {
        let category_id = state.next_id().await;
        channels.push(channel_of(
            category_id,
            guild_id,
            category,
            ChannelType::Category,
            None,
            position,
        ));
        position += 1;
        for entry in *entries {
            let (name, kind) = match entry {
                TemplateChannel::Text(name) => (*name, ChannelType::Text),
                TemplateChannel::Voice(name) => (*name, ChannelType::Voice),
            };
            channels.push(channel_of(
                state.next_id().await,
                guild_id,
                name,
                kind,
                Some(category_id),
                position,
            ));
            position += 1;
        }
    }
    channels
}

async fn tell_membership(state: &AppState, user_id: UserId, guild: &Guild) -> AppResult<()> {
    let channels = channels::list_guild(&state.db.pool, guild.id).await?;
    let members: Vec<(GuildId, UserId)> = guilds::list_members(&state.db.pool, guild.id)
        .await?
        .into_iter()
        .map(|member| (guild.id, member.id))
        .collect();
    let friend_set: std::collections::HashSet<UserId> =
        rcord_db::repos::friends::friend_ids(&state.db.pool, user_id)
            .await?
            .into_iter()
            .collect();
    let mut presences = presence::snapshot(user_id, &members, &friend_set, presence::now_secs());
    crate::discretion::Discretion::load(&state.db.pool, user_id)
        .await?
        .quiet_presences(&mut presences);
    let channels = super::channels::visible_to(state, guild.id, user_id, channels).await?;
    let mut voice_states = state.voice.snapshot(&[guild.id]);
    voice_states.retain(|seat| {
        channels
            .iter()
            .any(|channel| Some(channel.id) == seat.channel_id)
    });
    let payload = GuildCreateEvent {
        guild: guild.clone(),
        channels,
        presences,
        voice_states,
        emojis: emojis::list_for_guild(&state.db.pool, guild.id).await?,
        screening_pending: rcord_db::repos::screening::is_pending(
            &state.db.pool,
            guild.id,
            user_id,
        )
        .await?,
    };
    if !guilds::is_member(&state.db.pool, guild.id, user_id).await? {
        return Ok(());
    }
    let _ = state.events.send(GatewayEvent::joined(
        user_id,
        guild.id,
        "GUILD_CREATE",
        GatewayEvent::payload(&payload),
    ));
    if let Ok(false) = guilds::is_member(&state.db.pool, guild.id, user_id).await {
        tell_departure(state, guild.id, user_id);
    }
    Ok(())
}

fn tell_departure(state: &AppState, guild_id: GuildId, user_id: UserId) {
    let _ = state.events.send(GatewayEvent::left(
        user_id,
        guild_id,
        GUILD_DELETE,
        GatewayEvent::payload(&GuildDeleteEvent { id: guild_id }),
    ));
}

async fn tell_membership_again(
    state: &AppState,
    user_id: UserId,
    guild_id: GuildId,
) -> AppResult<()> {
    if !guilds::is_member(&state.db.pool, guild_id, user_id).await? {
        return Ok(());
    }
    match guilds::get(&state.db.pool, guild_id).await? {
        Some(guild) => tell_membership(state, user_id, &guild).await,
        None => Ok(()),
    }
}

pub(super) async fn announce_membership(state: &AppState, user_id: UserId, guild: &Guild) {
    let Err(error) = tell_membership(state, user_id, guild).await else {
        return;
    };
    tracing::warn!(%error, guild_id = %guild.id, "a new membership could not be announced, trying again");
    let (state, guild_id) = (state.clone(), guild.id);
    tokio::spawn(async move {
        for wait in MEMBERSHIP_RETRIES {
            tokio::time::sleep(wait).await;
            match tell_membership_again(&state, user_id, guild_id).await {
                Ok(()) => return,
                Err(error) => {
                    tracing::warn!(%error, %guild_id, "a new membership is still not announced");
                }
            }
        }
    });
}

pub(super) async fn announce_arrival(state: &AppState, guild_id: GuildId, user: User) {
    let user_id = user.id;
    let user = match users::cosmetics_of(&state.db.pool, user_id).await {
        Ok(cosmetics) => User {
            cosmetics: Some(cosmetics),
            ..user
        },
        Err(_) => user,
    };
    let payload = GuildMemberAddEvent {
        guild_id,
        status: presence::visible(user_id),
        user,
    };
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_MEMBER_ADD,
        GatewayEvent::payload(&payload),
    ));
    let view = presence::view(user_id, presence::Viewer::Member, presence::now_secs());
    if view.custom_status.is_some() || !view.activities.is_empty() {
        let _ = state.events.send(GatewayEvent::new(
            crate::gateway::dispatcher::Scope::Guild(guild_id),
            presence::update_frame(user_id, Some(guild_id), view),
        ));
    }
}

pub async fn get(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Guild>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(guild))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateGuildRequest>,
) -> AppResult<Json<Guild>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let update = validated_update(body)?;
    throttle_changes(&state, user.id)?;
    let icon_url = update.icon_url.as_ref().map(|icon| icon.as_deref());
    let previous = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let guild = guilds::update(&state.db.pool, guild_id, update.name.as_deref(), icon_url)
        .await?
        .ok_or(AppError::NotFound)?;
    announce_update(&state, &guild);
    Audit::new(guild_id, user.id, AuditActionType::GuildUpdate)
        .target(guild_id)
        .changes(serde_json::json!({
            "name": { "old": previous.name, "new": guild.name },
            "icon_url": { "old": previous.icon_url, "new": guild.icon_url },
        }))
        .record(&state)
        .await;
    Ok(Json(guild))
}

pub(super) async fn dissolve(state: &AppState, guild_id: GuildId) -> AppResult<()> {
    let clips = rcord_db::repos::sounds::stored_names_in_guild(&state.db.pool, guild_id).await?;
    let mut emoji_files = emojis::guild_files(&state.db.pool, guild_id).await?;
    emoji_files.extend(rcord_db::repos::chat::guild_sticker_files(&state.db.pool, guild_id).await?);
    let artwork = guilds::get(&state.db.pool, guild_id).await?;
    let wearers = rcord_db::repos::tags::wearers(&state.db.pool, guild_id).await?;
    let stored = Change::of(state, Mark::Guild(guild_id))
        .write(guilds::delete(&state.db.pool, guild_id))
        .await?
        .ok_or(AppError::NotFound)?;
    voice_state::close_guild(state, guild_id);
    crate::gateway::activities::close_guild(state, guild_id);
    super::tags::announce_wearers(state, wearers, None);
    local_fs::remove_all(&crate::maintenance::sound_dir(&state.config), &clips).await;
    local_fs::remove_all(&crate::maintenance::emoji_dir(&state.config), &emoji_files).await;
    if let Some(guild) = artwork {
        let paths: Vec<String> = [guild.icon_url, guild.banner_url]
            .into_iter()
            .flatten()
            .collect();
        super::profile_media::discard_all(state, &paths).await;
    }
    let _ = state.events.send(GatewayEvent::closed(
        guild_id,
        GUILD_DELETE,
        GatewayEvent::payload(&GuildDeleteEvent { id: guild_id }),
    ));
    local_fs::remove_all(&state.config.attachment_dir, &stored).await;
    tokio::spawn(crate::maintenance::erase_set_aside(state.clone()));
    Ok(())
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<&'static str> {
    let guild = owned_guild(&state, GuildId::from_u64(guild_id), user.id).await?;
    throttle_changes(&state, user.id)?;
    dissolve(&state, guild.id).await?;
    Ok("ok")
}

pub(super) fn announce_departure(state: &AppState, guild_id: GuildId, user_id: UserId) {
    tell_departure(state, guild_id, user_id);
    voice_state::leave_guild_member(state, guild_id, user_id);
    crate::gateway::whiteboard::evict_guild_member(state, guild_id, user_id);
    crate::gateway::activities::evict_guild_member(state, guild_id, user_id);
    super::tags::release_departed(state, guild_id, user_id);
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_MEMBER_REMOVE,
        GatewayEvent::payload(&GuildMemberRemoveEvent { guild_id, user_id }),
    ));
}

pub async fn transfer(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<TransferOwnershipRequest>,
) -> AppResult<Json<Guild>> {
    let guild = owned_guild(&state, GuildId::from_u64(guild_id), user.id).await?;
    if body.user_id == user.id {
        return Err(AppError::BadRequest(
            "user_id must name another member of the guild".into(),
        ));
    }
    if rcord_db::repos::applications::is_bot(&state.db.pool, body.user_id).await? {
        return Err(super::applications::bot_peer_refused());
    }
    throttle_changes(&state, user.id)?;
    let change = Change::of(&state, Mark::Guild(guild.id));
    let transferred = change
        .write(guilds::transfer_ownership(
            &state.db.pool,
            guild.id,
            user.id,
            body.user_id,
        ))
        .await?
        .ok_or(AppError::NotFound)?;
    announce_update(&state, &transferred.guild);
    if transferred.released {
        super::screening::tell_member(&state, guild.id, body.user_id, false);
    }
    change.followed().await;
    Ok(Json(transferred.guild))
}

pub async fn leave(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if guild.owner_id == user.id {
        return Err(AppError::BadRequest(
            "the owner must transfer ownership or delete the guild before leaving".into(),
        ));
    }
    throttle_changes(&state, user.id)?;
    let removed = Change::of(&state, Mark::MemberOf(user.id, guild_id))
        .write(guilds::remove_member(&state.db.pool, guild_id, user.id))
        .await?;
    if !removed {
        return Err(AppError::NotFound);
    }
    announce_departure(&state, guild_id, user.id);
    super::applications::after_departure(&state, guild_id, user.id).await;
    Ok("ok")
}

pub async fn members(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<User>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let pool = &state.db.pool;
    let members = guilds::list_members(pool, guild_id).await?;
    Ok(Json(
        users::members_with_cosmetics(pool, guild_id, members).await?,
    ))
}

pub async fn counts(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildCounts>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let members = guilds::member_ids(&state.db.pool, guild_id).await?;
    Ok(Json(GuildCounts {
        member_count: i64::try_from(members.len()).unwrap_or(i64::MAX),
        online_count: i64::try_from(presence::online_count(&members)).unwrap_or(i64::MAX),
    }))
}

pub async fn member_activities(
    State(state): State<AppState>,
    caller: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
) -> AppResult<Json<MemberActivities>> {
    let guild_id = GuildId::from_u64(guild_id);
    let target = UserId::from_u64(user_id);
    require_member(&state, guild_id, caller.id).await?;
    if caller.is_bot() && !official_bot::is_official(&state.db.pool, caller.id).await? {
        return Err(AppError::Forbidden);
    }
    require_member(&state, guild_id, target).await?;
    let shown = crate::discretion::Discretion::load(&state.db.pool, caller.id)
        .await?
        .quiet_view(
            target,
            presence::view(target, Viewer::Member, presence::now_secs()),
        );
    Ok(Json(MemberActivities {
        activities: shown.activities,
    }))
}

pub(super) async fn known_user(state: &AppState, user_id: UserId) -> AppResult<User> {
    users::find_by_id(&state.db.pool, user_id)
        .await?
        .ok_or(AppError::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::bench;
    use tokio::sync::broadcast::error::TryRecvError;

    #[tokio::test]
    async fn a_membership_that_ended_meanwhile_is_never_announced() {
        let state = bench::workshop().await;
        let guild = guilds::get(&state.db.pool, bench::GUILD)
            .await
            .expect("a read")
            .expect("a guild");
        let mut wire = state.events.subscribe();

        assert!(tell_membership(&state, bench::BOB, &guild).await.is_ok());
        let told = wire.try_recv().expect("one event");
        assert_eq!(told.frame.t.as_deref(), Some("GUILD_CREATE"));
        assert!(matches!(wire.try_recv(), Err(TryRecvError::Empty)));

        sqlx::query("DELETE FROM guild_members WHERE user_id = ?")
            .bind(bench::BOB.as_u64() as i64)
            .execute(&state.db.pool)
            .await
            .expect("a departure");
        assert!(tell_membership(&state, bench::BOB, &guild).await.is_ok());
        assert!(matches!(wire.try_recv(), Err(TryRecvError::Empty)));
    }

    fn is_rejected(raw: &str) -> bool {
        matches!(validated_name(raw), Err(AppError::BadRequest(_)))
    }

    #[test]
    fn names_are_trimmed_and_limited_to_64_characters() {
        assert_eq!(validated_name("  général \n").unwrap(), "général");
        assert_eq!(validated_name(&"é".repeat(64)).unwrap(), "é".repeat(64));
        assert!(is_rejected(""));
        assert!(is_rejected(" \t "));
        assert!(is_rejected(&"é".repeat(65)));
    }

    #[test]
    fn guild_updates_need_a_field_and_validate_each_one() {
        let renamed = validated_update(UpdateGuildRequest {
            name: Some("  Annexe ".into()),
            icon_url: None,
        })
        .expect("rename");
        assert_eq!(renamed.name.as_deref(), Some("Annexe"));
        assert_eq!(renamed.icon_url, None);

        let cleared = validated_update(UpdateGuildRequest {
            name: None,
            icon_url: Some(None),
        })
        .expect("icon removal");
        assert_eq!(cleared.icon_url, Some(None));

        for invalid in [
            UpdateGuildRequest::default(),
            UpdateGuildRequest {
                name: Some("   ".into()),
                icon_url: None,
            },
            UpdateGuildRequest {
                name: None,
                icon_url: Some(Some("javascript:alert(1)".into())),
            },
            UpdateGuildRequest {
                name: None,
                icon_url: Some(Some(" https://cdn.example.org/icon.png ".into())),
            },
        ] {
            assert!(matches!(
                validated_update(invalid),
                Err(AppError::BadRequest(_))
            ));
        }
    }
}
