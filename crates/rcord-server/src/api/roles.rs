use super::audit::Audit;
use super::guilds::{require_member, require_permission, validated_name};
use super::moderation::{check_restriction, restricted, restriction, Restriction};
use crate::auth::Caller;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use rcord_db::repos::{channels, guilds, moderation, roles};
use rcord_proto::gateway::{
    ChannelOverwriteDeleteEvent, ChannelOverwriteUpdateEvent, GuildMemberUpdateEvent,
    GuildRoleDeleteEvent, CHANNEL_OVERWRITE_DELETE, CHANNEL_OVERWRITE_UPDATE, GUILD_MEMBER_UPDATE,
    GUILD_ROLE_CREATE, GUILD_ROLE_DELETE, GUILD_ROLE_UPDATE,
};
use rcord_proto::ids::{ChannelId, GuildId, RoleId, Snowflake, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{Channel, Role};
use rcord_proto::role_style::{painted, RoleStyle, ROLE_STYLE_COLORS};
use rcord_proto::safety::{AGE_CONFIRMATION, AGE_CONFIRMATION_CODE};
use rcord_proto::social::{
    ChannelOverwrite, ChannelPermissions, MemberRoles, OverwriteSpec, OverwriteTarget,
    PermissionOverwrite, PermissionOverwriteRequest, RoleSpec, OVERWRITE_MANAGE_ROLES,
    OVERWRITE_MANAGE_ROLES_CODE, OVERWRITE_NOT_HELD, OVERWRITE_NOT_HELD_CODE, OVERWRITE_ROLE_ABOVE,
    OVERWRITE_ROLE_ABOVE_CODE, ROLE_COLOR_MAX,
};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const ROLE_POSITION_MAX: i32 = 1000;
const CHANGE_LIMIT: u32 = 60;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);

pub(super) struct ChannelAccess {
    pub channel: Channel,
    pub granted: Permissions,
    pub restriction: Option<Restriction>,
}

impl ChannelAccess {
    pub fn participate(&self) -> AppResult<()> {
        match self.restriction {
            Some(restriction) => Err(restriction.error()),
            None => Ok(()),
        }
    }

    pub fn require(&self, required: Permissions) -> AppResult<()> {
        check_restriction(self.restriction, required)?;
        if self.granted.contains(required) {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

struct Authority {
    permissions: Permissions,
    top_position: i32,
    owner: bool,
}

impl Authority {
    fn outranks(&self, position: i32) -> bool {
        self.owner || position < self.top_position
    }

    fn can_grant(&self, permissions: Permissions) -> bool {
        self.permissions.contains(Permissions::ADMINISTRATOR)
            || self.permissions.contains(permissions)
    }

    fn authorize(&self, current: Option<&Role>, next: &Role) -> AppResult<()> {
        let added = match current {
            Some(current) => next.permissions - current.permissions,
            None => next.permissions,
        };
        let manageable = current.is_none_or(|current| self.outranks(current.position))
            && self.outranks(next.position);
        if manageable && self.can_grant(added) {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

pub(super) async fn require_channel_permission(
    state: &AppState,
    channel: &Channel,
    user_id: UserId,
    required: Permissions,
) -> AppResult<Permissions> {
    let (granted, restriction) = channel_grant(state, channel, user_id, Reach::Content).await?;
    check_restriction(restriction, required)?;
    if granted.contains(required) {
        Ok(granted)
    } else {
        Err(AppError::Forbidden)
    }
}

fn age_required() -> AppError {
    AppError::Refused(ProtoError::new(AGE_CONFIRMATION_CODE, AGE_CONFIRMATION))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    Content,
    Listing,
}

async fn channel_grant(
    state: &AppState,
    channel: &Channel,
    user_id: UserId,
    reach: Reach,
) -> AppResult<(Permissions, Option<Restriction>)> {
    let rights =
        roles::member_channel_rights(&state.db.pool, channel.guild_id, channel.id, user_id)
            .await?
            .ok_or(AppError::NotFound)?;
    let granted = match reach {
        Reach::Content => rights.granted,
        Reach::Listing => rights.listed,
    };
    if !granted.contains(Permissions::VIEW_CHANNEL) {
        return Err(if rights.listed.contains(Permissions::VIEW_CHANNEL) {
            age_required()
        } else {
            AppError::Forbidden
        });
    }
    let restriction = restriction(state, channel.guild_id, user_id, granted).await?;
    Ok((restricted(granted, restriction), restriction))
}

pub(super) async fn require_listed_permission(
    state: &AppState,
    channel: &Channel,
    user_id: UserId,
    required: Permissions,
) -> AppResult<Permissions> {
    let (granted, restriction) = channel_grant(state, channel, user_id, Reach::Listing).await?;
    check_restriction(restriction, required)?;
    if granted.contains(required) {
        Ok(granted)
    } else {
        Err(AppError::Forbidden)
    }
}

pub(super) async fn listed_channel(
    state: &AppState,
    channel_id: u64,
    user_id: UserId,
) -> AppResult<Channel> {
    let channel = channels::get(&state.db.pool, ChannelId::from_u64(channel_id))
        .await?
        .ok_or(AppError::NotFound)?;
    channel_grant(state, &channel, user_id, Reach::Listing).await?;
    Ok(channel)
}

pub(super) async fn channel_access(
    state: &AppState,
    channel_id: u64,
    user_id: UserId,
) -> AppResult<ChannelAccess> {
    let channel = channels::get(&state.db.pool, ChannelId::from_u64(channel_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let (granted, restriction) = channel_grant(state, &channel, user_id, Reach::Content).await?;
    Ok(ChannelAccess {
        channel,
        granted,
        restriction,
    })
}

async fn authority(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<Authority> {
    require_permission(state, guild_id, user_id, Permissions::MANAGE_GUILD).await?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let owner = guild.owner_id == user_id;
    let permissions = guilds::member_permissions(&state.db.pool, guild_id, user_id).await?;
    let top_position = if owner {
        i32::MAX
    } else {
        roles::top_position(&state.db.pool, guild_id, user_id)
            .await?
            .unwrap_or(i32::MIN)
    };
    Ok(Authority {
        permissions,
        top_position,
        owner,
    })
}

pub(super) async fn may_delegate_role(
    state: &AppState,
    guild_id: GuildId,
    actor: UserId,
    role: &Role,
) -> AppResult<bool> {
    if role.is_everyone() || role.guild_id != guild_id {
        return Ok(false);
    }
    match authority(state, guild_id, actor).await {
        Ok(authority) => {
            Ok(authority.outranks(role.position) && authority.can_grant(role.permissions))
        }
        Err(AppError::Forbidden | AppError::NotFound) => Ok(false),
        Err(error) if super::moderation::is_participation_refusal(&error) => Ok(false),
        Err(error) => Err(error),
    }
}

async fn follow_member_roles(
    state: &AppState,
    guild_id: GuildId,
    member_id: UserId,
    change: &Change<'_>,
) -> AppResult<()> {
    let announced = announce_member_state(state, guild_id, member_id).await;
    change.followed().await;
    announced.map(drop)
}

pub(super) async fn set_member_role(
    state: &AppState,
    guild_id: GuildId,
    member_id: UserId,
    role_id: RoleId,
    granted: bool,
) -> AppResult<bool> {
    let pool = &state.db.pool;
    let change = Change::of(state, Mark::MemberOf(member_id, guild_id));
    let changed = if granted {
        change
            .write(roles::assign(pool, guild_id, member_id, role_id))
            .await?
    } else {
        change
            .write(roles::unassign(pool, guild_id, member_id, role_id))
            .await?
    };
    if changed {
        follow_member_roles(state, guild_id, member_id, &change).await?;
    }
    Ok(changed)
}

fn merged_role(
    id: RoleId,
    guild_id: GuildId,
    current: Option<&Role>,
    spec: RoleSpec,
) -> AppResult<Role> {
    let name = match (spec.name, current) {
        (Some(name), _) => validated_name(&name)?,
        (None, Some(current)) => current.name.clone(),
        (None, None) => return Err(AppError::BadRequest("name is required".into())),
    };
    let color = spec
        .color
        .or(current.map(|role| role.color))
        .unwrap_or_default();
    let position = spec
        .position
        .or(current.map(|role| role.position))
        .unwrap_or_default();
    if color > ROLE_COLOR_MAX || !(0..=ROLE_POSITION_MAX).contains(&position) {
        return Err(AppError::BadRequest(format!(
            "color must be an RGB value up to {ROLE_COLOR_MAX} and position between 0 and {ROLE_POSITION_MAX}"
        )));
    }
    let secondary = spec
        .color_secondary
        .unwrap_or(current.and_then(|role| role.color_secondary));
    let implied = spec.color_secondary.map(|asked| match asked {
        Some(_) => RoleStyle::Gradient,
        None => RoleStyle::Solid,
    });
    let style = spec
        .style
        .or(implied)
        .or(current.map(|role| role.style))
        .unwrap_or_default();
    let uncoloured = spec.style.or(implied).is_none();
    if secondary.is_some_and(|secondary| secondary > ROLE_COLOR_MAX) {
        return Err(AppError::BadRequest(format!(
            "color_secondary must be an RGB value up to {ROLE_COLOR_MAX}"
        )));
    }
    let (color_secondary, style) = painted(color, secondary, style)
        .or(uncoloured.then_some((None, RoleStyle::Solid)))
        .ok_or_else(|| AppError::BadRequest(ROLE_STYLE_COLORS.into()))?;
    Ok(Role {
        id,
        guild_id,
        name,
        permissions: spec
            .permissions
            .or(current.map(|role| role.permissions))
            .unwrap_or(Permissions::empty()),
        position,
        color,
        color_secondary,
        style,
        hoist: spec
            .hoist
            .or(current.map(|role| role.hoist))
            .unwrap_or_default(),
        mentionable: spec
            .mentionable
            .or(current.map(|role| role.mentionable))
            .unwrap_or(true),
    })
}

pub(super) fn throttle_changes(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("role-change:{user_id}"),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )
}

fn everyone_spec_allowed(current: &Role, spec: &RoleSpec) -> bool {
    let same_name = spec
        .name
        .as_deref()
        .is_none_or(|name| name.trim() == current.name);
    same_name
        && spec.color.is_none_or(|color| color == current.color)
        && spec.style.is_none_or(|style| style == current.style)
        && spec
            .color_secondary
            .is_none_or(|secondary| secondary == current.color_secondary)
        && spec.hoist.is_none_or(|hoist| hoist == current.hoist)
        && spec
            .mentionable
            .is_none_or(|mentionable| mentionable == current.mentionable)
        && spec
            .position
            .is_none_or(|position| position == current.position)
}

fn refuse_everyone(role: &Role, action: &str) -> AppResult<()> {
    if role.is_everyone() {
        Err(AppError::BadRequest(format!(
            "the everyone role cannot be {action}"
        )))
    } else {
        Ok(())
    }
}

pub(super) async fn application_role(
    state: &AppState,
    guild_id: GuildId,
    installer: UserId,
    name: &str,
    requested: Permissions,
) -> AppResult<Role> {
    let authority = authority(state, guild_id, installer).await?;
    let granted = if authority.owner || authority.permissions.contains(Permissions::ADMINISTRATOR) {
        requested
    } else {
        requested & authority.permissions
    };
    if roles::count(&state.db.pool, guild_id).await? >= roles::MAX_ROLES_PER_GUILD {
        return Err(AppError::BadRequest(format!(
            "a guild cannot have more than {} roles",
            roles::MAX_ROLES_PER_GUILD
        )));
    }
    let role = Role {
        id: state.next_id().await,
        guild_id,
        name: validated_name(name)?,
        permissions: granted,
        position: 1,
        color: 0,
        color_secondary: None,
        style: RoleStyle::Solid,
        hoist: false,
        mentionable: false,
    };
    authority.authorize(None, &role)?;
    Ok(role)
}

pub(super) fn announce_application_role(state: &AppState, role: &Role) {
    announce_role(state, GUILD_ROLE_CREATE, role);
}

pub(super) async fn drop_application_role(state: &AppState, guild_id: GuildId, role_id: RoleId) {
    let change = Change::of(state, Mark::Guild(guild_id));
    let deleted = change.write(roles::delete(&state.db.pool, guild_id, role_id));
    match deleted.await {
        Ok(true) => {
            let _ = state.events.send(GatewayEvent::guild(
                guild_id,
                GUILD_ROLE_DELETE,
                GatewayEvent::payload(&GuildRoleDeleteEvent { guild_id, role_id }),
            ));
        }
        Ok(false) => {}
        Err(error) => tracing::warn!(%error, "application role could not be removed"),
    }
}

fn announce_role(state: &AppState, event: &str, role: &Role) {
    let _ = state.events.send(GatewayEvent::guild(
        role.guild_id,
        event,
        GatewayEvent::payload(role),
    ));
}

pub(super) async fn member_state(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<GuildMemberUpdateEvent> {
    let role_ids = roles::member_role_ids(&state.db.pool, guild_id, user_id).await?;
    let now = AppState::now_secs() as i64;
    let communication_disabled_until = moderation::timeout_of(&state.db.pool, guild_id, user_id)
        .await?
        .flatten()
        .filter(|until| *until > now);
    Ok(GuildMemberUpdateEvent {
        guild_id,
        user_id,
        role_ids,
        communication_disabled_until,
    })
}

pub(super) async fn announce_member_state(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<GuildMemberUpdateEvent> {
    let current = member_state(state, guild_id, user_id).await?;
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_MEMBER_UPDATE,
        GatewayEvent::payload(&current),
    ));
    super::guide::progressed(state, guild_id, user_id);
    Ok(current)
}

fn role_changes(previous: Option<&Role>, next: Option<&Role>) -> serde_json::Value {
    serde_json::json!({ "old": previous, "new": next })
}

async fn outranks_member(
    state: &AppState,
    authority: &Authority,
    guild_id: GuildId,
    member_id: UserId,
) -> AppResult<bool> {
    if authority.owner {
        return Ok(true);
    }
    let pool = &state.db.pool;
    let guild = guilds::get(pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if guild.owner_id == member_id {
        return Ok(false);
    }
    let top = roles::top_position(pool, guild_id, member_id)
        .await?
        .unwrap_or(i32::MIN);
    Ok(authority.outranks(top))
}

async fn managed_role(
    state: &AppState,
    authority: &Authority,
    guild_id: GuildId,
    role_id: u64,
) -> AppResult<Role> {
    let role = roles::get(&state.db.pool, guild_id, RoleId::from_u64(role_id))
        .await?
        .ok_or(AppError::NotFound)?;
    if authority.outranks(role.position) {
        Ok(role)
    } else {
        Err(AppError::Forbidden)
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/roles", get(list).post(create))
        .route(
            "/guilds/{guild_id}/roles/{role_id}",
            patch(update).delete(delete),
        )
        .route("/guilds/{guild_id}/member-roles", get(member_roles))
        .route("/guilds/{guild_id}/overwrites", get(guild_overwrites))
        .route(
            "/guilds/{guild_id}/members/{user_id}/roles/{role_id}",
            put(assign).delete(unassign),
        )
        .route("/channels/{channel_id}/permissions", get(permissions))
        .route("/channels/{channel_id}/overwrites", get(overwrites))
        .route(
            "/channels/{channel_id}/sync-permissions",
            post(sync_permissions),
        )
        .route(
            "/channels/{channel_id}/overwrites/{target_id}",
            put(put_overwrite).delete(delete_overwrite),
        )
        .route(
            "/channels/{channel_id}/permissions/{target_id}",
            put(put_permission).delete(delete_permission),
        )
}

pub async fn list(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<Role>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(roles::list(&state.db.pool, guild_id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
    Json(spec): Json<RoleSpec>,
) -> AppResult<Json<Role>> {
    let guild_id = GuildId::from_u64(guild_id);
    let authority = authority(&state, guild_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    let draft = merged_role(RoleId::default(), guild_id, None, spec)?;
    authority.authorize(None, &draft)?;
    if roles::count(&state.db.pool, guild_id).await? >= roles::MAX_ROLES_PER_GUILD {
        return Err(AppError::BadRequest(format!(
            "a guild cannot have more than {} roles",
            roles::MAX_ROLES_PER_GUILD
        )));
    }
    let role = Role {
        id: state.next_id().await,
        ..draft
    };
    roles::insert(&state.db.pool, &role).await?;
    announce_role(&state, GUILD_ROLE_CREATE, &role);
    Audit::new(guild_id, user.id, AuditActionType::RoleCreate)
        .target(role.id)
        .changes(role_changes(None, Some(&role)))
        .record(&state)
        .await;
    Ok(Json(role))
}

pub async fn update(
    State(state): State<AppState>,
    user: Caller,
    Path((guild_id, role_id)): Path<(u64, u64)>,
    Json(spec): Json<RoleSpec>,
) -> AppResult<Json<Role>> {
    let guild_id = GuildId::from_u64(guild_id);
    let authority = authority(&state, guild_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    let current = managed_role(&state, &authority, guild_id, role_id).await?;
    if current.is_everyone() && !everyone_spec_allowed(&current, &spec) {
        return Err(AppError::BadRequest(
            "only the permissions of the everyone role can be changed".into(),
        ));
    }
    let next = merged_role(current.id, guild_id, Some(&current), spec)?;
    authority.authorize(Some(&current), &next)?;
    if next == current {
        return Ok(Json(current));
    }
    let change = Change::of(&state, Mark::Guild(guild_id));
    if !change.write(roles::update(&state.db.pool, &next)).await? {
        return Err(AppError::NotFound);
    }
    announce_role(&state, GUILD_ROLE_UPDATE, &next);
    change.followed().await;
    if next.is_everyone() {
        super::public_web::follow(&state, guild_id).await;
    }
    Audit::new(guild_id, user.id, AuditActionType::RoleUpdate)
        .target(next.id)
        .changes(role_changes(Some(&current), Some(&next)))
        .record(&state)
        .await;
    Ok(Json(next))
}

pub async fn delete(
    State(state): State<AppState>,
    user: Caller,
    Path((guild_id, role_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    let authority = authority(&state, guild_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    let role = managed_role(&state, &authority, guild_id, role_id).await?;
    refuse_everyone(&role, "deleted")?;
    let change = Change::of(&state, Mark::Guild(guild_id));
    let delete = async {
        let deleted = change
            .write(roles::delete(&state.db.pool, guild_id, role.id))
            .await?;
        Ok(deleted.then_some(()))
    };
    super::deletions::paced(&state, guild_id, user.id, delete).await?;
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_ROLE_DELETE,
        GatewayEvent::payload(&GuildRoleDeleteEvent {
            guild_id,
            role_id: role.id,
        }),
    ));
    change.followed().await;
    Audit::new(guild_id, user.id, AuditActionType::RoleDelete)
        .target(role.id)
        .changes(role_changes(Some(&role), None))
        .record(&state)
        .await;
    Ok("ok")
}

pub async fn member_roles(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<MemberRoles>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(roles::member_roles(&state.db.pool, guild_id).await?))
}

async fn assignable(
    state: &AppState,
    actor: &Caller,
    guild_id: GuildId,
    member_id: u64,
    role_id: u64,
    granting: bool,
) -> AppResult<(UserId, Role)> {
    let authority = authority(state, guild_id, actor.id).await?;
    throttle_changes(state, actor.id)?;
    let member_id = UserId::from_u64(member_id);
    if !guilds::is_member(&state.db.pool, guild_id, member_id).await? {
        return Err(AppError::NotFound);
    }
    let role = managed_role(state, &authority, guild_id, role_id).await?;
    refuse_everyone(&role, "assigned or withdrawn, every member holds it")?;
    if !actor.is_bot()
        && member_id != actor.id
        && !outranks_member(state, &authority, guild_id, member_id).await?
    {
        return Err(AppError::Forbidden);
    }
    if rcord_db::repos::applications::is_managed_role(&state.db.pool, guild_id, role.id).await? {
        return Err(AppError::Refused(rcord_proto::ProtoError::new(
            rcord_proto::hardening::MANAGED_ROLE_CODE,
            rcord_proto::hardening::MANAGED_ROLE,
        )));
    }
    if (granting || actor.is_bot()) && !authority.can_grant(role.permissions) {
        return Err(AppError::Forbidden);
    }
    Ok((member_id, role))
}

pub async fn assign(
    State(state): State<AppState>,
    user: Caller,
    Path((guild_id, member_id, role_id)): Path<(u64, u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    let (member_id, role) = assignable(&state, &user, guild_id, member_id, role_id, true).await?;
    let change = Change::of(&state, Mark::MemberOf(member_id, guild_id));
    let assigned = change.write(roles::assign(&state.db.pool, guild_id, member_id, role.id));
    if assigned.await? {
        follow_member_roles(&state, guild_id, member_id, &change).await?;
        Audit::new(guild_id, user.id, AuditActionType::MemberRoleUpdate)
            .target(member_id)
            .changes(serde_json::json!({ "added": [role.id], "role_name": role.name }))
            .record(&state)
            .await;
    }
    Ok("ok")
}

pub async fn unassign(
    State(state): State<AppState>,
    user: Caller,
    Path((guild_id, member_id, role_id)): Path<(u64, u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    let (member_id, role) = assignable(&state, &user, guild_id, member_id, role_id, false).await?;
    let change = Change::of(&state, Mark::MemberOf(member_id, guild_id));
    let unassigned = change.write(roles::unassign(
        &state.db.pool,
        guild_id,
        member_id,
        role.id,
    ));
    if unassigned.await? {
        follow_member_roles(&state, guild_id, member_id, &change).await?;
        Audit::new(guild_id, user.id, AuditActionType::MemberRoleUpdate)
            .target(member_id)
            .changes(serde_json::json!({ "removed": [role.id], "role_name": role.name }))
            .record(&state)
            .await;
    }
    Ok("ok")
}

pub async fn permissions(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<ChannelPermissions>> {
    let channel = channels::get(&state.db.pool, ChannelId::from_u64(channel_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let granted = roles::listed_permissions(&state.db.pool, channel.guild_id, channel.id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(ChannelPermissions {
        channel_id: channel.id,
        permissions: granted,
    }))
}

pub async fn overwrites(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<Vec<ChannelOverwrite>>> {
    let channel = channels::get(&state.db.pool, ChannelId::from_u64(channel_id))
        .await?
        .ok_or(AppError::NotFound)?;
    require_member(&state, channel.guild_id, user.id).await?;
    if !super::channels::shown_rooms(&state, channel.guild_id, user.id)
        .await?
        .contains(&channel.id)
    {
        return Err(AppError::NotFound);
    }
    Ok(Json(roles::overwrites(&state.db.pool, channel.id).await?))
}

pub async fn guild_overwrites(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<ChannelOverwrite>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let mut listed = roles::guild_overwrites(&state.db.pool, guild_id).await?;
    let shown = super::channels::shown_rooms(&state, guild_id, user.id).await?;
    listed.retain(|overwrite| shown.contains(&overwrite.channel_id));
    listed.sort_unstable_by_key(|overwrite| (overwrite.channel_id, overwrite.target_id));
    Ok(Json(listed))
}

fn changed_bits(
    previous: Option<&ChannelOverwrite>,
    allow: Permissions,
    deny: Permissions,
) -> Permissions {
    let (before_allow, before_deny) = previous
        .map(|overwrite| (overwrite.allow, overwrite.deny))
        .unwrap_or((Permissions::empty(), Permissions::empty()));
    (before_allow ^ allow) | (before_deny ^ deny)
}

fn may_change(granted: Permissions, changed: Permissions) -> AppResult<()> {
    if granted.contains(Permissions::ADMINISTRATOR) || granted.contains(changed) {
        Ok(())
    } else {
        Err(AppError::Refused(ProtoError::new(
            OVERWRITE_NOT_HELD_CODE,
            OVERWRITE_NOT_HELD,
        )))
    }
}

async fn require_admin_for_manage_roles(
    state: &AppState,
    channel: &Channel,
    user_id: UserId,
    changed: Permissions,
) -> AppResult<()> {
    if !changed.contains(Permissions::MANAGE_ROLES) {
        return Ok(());
    }
    let guild = guilds::member_permissions(&state.db.pool, channel.guild_id, user_id).await?;
    if guild.contains(Permissions::ADMINISTRATOR) {
        Ok(())
    } else {
        Err(AppError::Refused(ProtoError::new(
            OVERWRITE_MANAGE_ROLES_CODE,
            OVERWRITE_MANAGE_ROLES,
        )))
    }
}

async fn require_role_reach(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    role_id: RoleId,
) -> AppResult<()> {
    if role_id == guild_id {
        return Ok(());
    }
    let role = roles::get(&state.db.pool, guild_id, role_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if guild.owner_id == user_id {
        return Ok(());
    }
    let top = roles::top_position(&state.db.pool, guild_id, user_id)
        .await?
        .unwrap_or(i32::MIN);
    if role.position <= top {
        Ok(())
    } else {
        Err(AppError::Refused(ProtoError::new(
            OVERWRITE_ROLE_ABOVE_CODE,
            OVERWRITE_ROLE_ABOVE,
        )))
    }
}

async fn permissions_editor(
    state: &AppState,
    caller: &Caller,
    channel_id: u64,
) -> AppResult<(Channel, bool)> {
    let channel = channels::get(&state.db.pool, ChannelId::from_u64(channel_id))
        .await?
        .ok_or(AppError::NotFound)?;
    require_sight(state, caller, &channel).await?;
    let owned = channel.temp_voice_owner_id == Some(caller.id);
    match require_listed_permission(state, &channel, caller.id, Permissions::MANAGE_ROLES).await {
        Ok(_) => {
            throttle_changes(state, caller.id)?;
            Ok((channel, false))
        }
        Err(AppError::Forbidden) if owned => {
            throttle_changes(state, caller.id)?;
            Ok((channel, true))
        }
        Err(error) => Err(error),
    }
}

async fn announce_overwrite_effects(state: &AppState, channel: &Channel, change: &Change<'_>) {
    super::channels::announce_update(state, channel).await;
    change.followed().await;
    super::public_web::follow(state, channel.guild_id).await;
}

fn validated_overwrite(
    spec: &OverwriteSpec,
    previous: Option<&ChannelOverwrite>,
    granted: Permissions,
) -> AppResult<()> {
    let scoped = Permissions::channel_scoped();
    if !scoped.contains(spec.allow | spec.deny) || spec.allow.intersects(spec.deny) {
        return Err(AppError::BadRequest(
            "allow and deny must be disjoint sets of channel permissions".into(),
        ));
    }
    may_change(granted, changed_bits(previous, spec.allow, spec.deny))
}

async fn channel_authority(
    state: &AppState,
    channel: &Channel,
    user_id: UserId,
) -> AppResult<Permissions> {
    roles::listed_permissions(&state.db.pool, channel.guild_id, channel.id, user_id)
        .await?
        .filter(|granted| granted.contains(Permissions::VIEW_CHANNEL))
        .ok_or(AppError::NotFound)
}

async fn parent_authority(
    state: &AppState,
    channel: &Channel,
    user_id: UserId,
) -> AppResult<Permissions> {
    let granted = match channel.parent_id {
        Some(parent_id) => {
            roles::listed_permissions(&state.db.pool, channel.guild_id, parent_id, user_id)
                .await?
                .unwrap_or_else(Permissions::empty)
        }
        None => guilds::member_permissions(&state.db.pool, channel.guild_id, user_id).await?,
    };
    Ok(granted)
}

async fn overwrite_authority(
    state: &AppState,
    channel: &Channel,
    user_id: UserId,
    owned: bool,
) -> AppResult<Permissions> {
    let granted = channel_authority(state, channel, user_id).await?
        | parent_authority(state, channel, user_id).await?;
    if !owned {
        return Ok(granted);
    }
    let guild = guilds::member_permissions(&state.db.pool, channel.guild_id, user_id).await?;
    Ok(granted & guild)
}

async fn own_overwrite(
    state: &AppState,
    channel: &Channel,
    target_id: Snowflake,
) -> AppResult<Option<ChannelOverwrite>> {
    Ok(roles::overwrites(&state.db.pool, channel.id)
        .await?
        .into_iter()
        .find(|overwrite| overwrite.target_id == target_id))
}

pub(super) async fn require_sight(
    state: &AppState,
    caller: &Caller,
    channel: &Channel,
) -> AppResult<()> {
    let visible =
        roles::listed_permissions(&state.db.pool, channel.guild_id, channel.id, caller.id)
            .await?
            .is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL));
    if visible {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

pub(super) async fn managed_or_owned(
    state: &AppState,
    channel_id: u64,
    caller: &Caller,
) -> AppResult<(Channel, bool)> {
    let user_id = caller.id;
    let channel = channels::get(&state.db.pool, ChannelId::from_u64(channel_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let owned = channel.temp_voice_owner_id == Some(user_id);
    match require_permission(
        state,
        channel.guild_id,
        user_id,
        Permissions::MANAGE_CHANNELS,
    )
    .await
    {
        Ok(()) => {
            require_sight(state, caller, &channel).await?;
            throttle_changes(state, user_id)?;
            Ok((channel, false))
        }
        Err(AppError::Forbidden) if owned => {
            throttle_changes(state, user_id)?;
            Ok((channel, true))
        }
        Err(error) => Err(error),
    }
}

pub async fn put_overwrite(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, target_id)): Path<(u64, u64)>,
    Json(spec): Json<OverwriteSpec>,
) -> AppResult<Json<ChannelOverwrite>> {
    Ok(Json(
        write_overwrite(
            &state,
            &user,
            channel_id,
            Snowflake::from_u64(target_id),
            spec,
        )
        .await?,
    ))
}

pub async fn put_permission(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, target_id)): Path<(u64, u64)>,
    Json(body): Json<PermissionOverwriteRequest>,
) -> AppResult<Json<PermissionOverwrite>> {
    let spec = body.spec().ok_or_else(|| {
        AppError::BadRequest("type must be 0 for a role or 1 for a member".into())
    })?;
    let written = write_overwrite(
        &state,
        &user,
        channel_id,
        Snowflake::from_u64(target_id),
        spec,
    )
    .await?;
    Ok(Json(PermissionOverwrite::from(&written)))
}

async fn write_overwrite(
    state: &AppState,
    user: &Caller,
    channel_id: u64,
    target_id: Snowflake,
    spec: OverwriteSpec,
) -> AppResult<ChannelOverwrite> {
    let (channel, owned) = permissions_editor(state, user, channel_id).await?;
    let granted = overwrite_authority(state, &channel, user.id, owned).await?;
    let previous = own_overwrite(state, &channel, target_id).await?;
    if previous
        .as_ref()
        .is_some_and(|previous| previous.target_kind != spec.target_kind)
    {
        return Err(AppError::BadRequest(
            "this target already has an overwrite of the other type".into(),
        ));
    }
    validated_overwrite(&spec, previous.as_ref(), granted)?;
    require_admin_for_manage_roles(
        state,
        &channel,
        user.id,
        changed_bits(previous.as_ref(), spec.allow, spec.deny),
    )
    .await?;
    let known = match spec.target_kind {
        OverwriteTarget::Role => {
            require_role_reach(state, channel.guild_id, user.id, target_id).await?;
            true
        }
        OverwriteTarget::Member => {
            guilds::is_member(&state.db.pool, channel.guild_id, target_id).await?
        }
    };
    if !known {
        return Err(AppError::NotFound);
    }
    let overwrite = ChannelOverwrite {
        channel_id: channel.id,
        target_id,
        target_kind: spec.target_kind,
        allow: spec.allow,
        deny: spec.deny,
    };
    let cleared = spec.allow.is_empty() && spec.deny.is_empty();
    let action = match (&previous, cleared) {
        (_, true) => AuditActionType::OverwriteDelete,
        (None, false) => AuditActionType::OverwriteCreate,
        (Some(_), false) => AuditActionType::OverwriteUpdate,
    };
    let audit = Audit::new(channel.guild_id, user.id, action)
        .target(channel.id)
        .changes(serde_json::json!({
            "channel_id": channel.id,
            "target_id": target_id,
            "target_kind": spec.target_kind,
            "allow": { "old": previous.as_ref().map(|old| old.allow), "new": spec.allow },
            "deny": { "old": previous.as_ref().map(|old| old.deny), "new": spec.deny },
        }));
    let seen = super::channels::witnesses(state, &channel).await?;
    let change = Change::of(state, Mark::Guild(channel.guild_id));
    if cleared {
        if change
            .write(roles::delete_overwrite(
                &state.db.pool,
                channel.id,
                target_id,
            ))
            .await?
        {
            announce_overwrite_removal(state, &channel, target_id, seen);
            announce_overwrite_effects(state, &channel, &change).await;
            audit.record(state).await;
        }
    } else {
        change
            .write(roles::upsert_overwrite(&state.db.pool, &overwrite))
            .await?;
        let _ = state.events.send(
            GatewayEvent::channel(
                channel.guild_id,
                channel.id,
                CHANNEL_OVERWRITE_UPDATE,
                GatewayEvent::payload(&ChannelOverwriteUpdateEvent::new(
                    channel.guild_id,
                    &overwrite,
                )),
            )
            .witnessed_by(seen),
        );
        announce_overwrite_effects(state, &channel, &change).await;
        audit.record(state).await;
    }
    Ok(overwrite)
}

fn announce_overwrite_removal(
    state: &AppState,
    channel: &Channel,
    target_id: Snowflake,
    seen: Vec<UserId>,
) {
    let _ = state.events.send(
        GatewayEvent::channel(
            channel.guild_id,
            channel.id,
            CHANNEL_OVERWRITE_DELETE,
            GatewayEvent::payload(&ChannelOverwriteDeleteEvent {
                guild_id: channel.guild_id,
                channel_id: channel.id,
                target_id,
            }),
        )
        .witnessed_by(seen),
    );
}

pub async fn delete_overwrite(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, target_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    remove_overwrite(&state, &user, channel_id, Snowflake::from_u64(target_id)).await?;
    Ok("ok")
}

pub async fn delete_permission(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, target_id)): Path<(u64, u64)>,
) -> AppResult<axum::http::StatusCode> {
    remove_overwrite(&state, &user, channel_id, Snowflake::from_u64(target_id)).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

async fn remove_overwrite(
    state: &AppState,
    user: &Caller,
    channel_id: u64,
    target_id: Snowflake,
) -> AppResult<()> {
    let (channel, owned) = permissions_editor(state, user, channel_id).await?;
    let granted = overwrite_authority(state, &channel, user.id, owned).await?;
    let previous = own_overwrite(state, &channel, target_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let changed = changed_bits(Some(&previous), Permissions::empty(), Permissions::empty());
    may_change(granted, changed)?;
    require_admin_for_manage_roles(state, &channel, user.id, changed).await?;
    if previous.target_kind == OverwriteTarget::Role {
        require_role_reach(state, channel.guild_id, user.id, target_id).await?;
    }
    let seen = super::channels::witnesses(state, &channel).await?;
    let change = Change::of(state, Mark::Guild(channel.guild_id));
    if !change
        .write(roles::delete_overwrite(
            &state.db.pool,
            channel.id,
            target_id,
        ))
        .await?
    {
        return Err(AppError::NotFound);
    }
    announce_overwrite_removal(state, &channel, target_id, seen);
    announce_overwrite_effects(state, &channel, &change).await;
    Audit::new(channel.guild_id, user.id, AuditActionType::OverwriteDelete)
        .target(channel.id)
        .changes(serde_json::json!({
            "channel_id": channel.id,
            "target_id": target_id,
            "target_kind": previous.target_kind,
            "allow": { "old": previous.allow, "new": null },
            "deny": { "old": previous.deny, "new": null },
        }))
        .record(state)
        .await;
    Ok(())
}

pub async fn sync_permissions(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<Vec<ChannelOverwrite>>> {
    let (channel, _) = permissions_editor(&state, &user, channel_id).await?;
    let parent_id = channel.parent_id.ok_or_else(|| {
        AppError::BadRequest("only a channel placed in a category can be synced".into())
    })?;
    let granted = channel_authority(&state, &channel, user.id).await?
        | parent_authority(&state, &channel, user.id).await?;
    let replaced = roles::overwrites(&state.db.pool, channel.id)
        .await?
        .iter()
        .fold(Permissions::empty(), |bits, overwrite| {
            bits | overwrite.allow | overwrite.deny
        });
    may_change(granted, replaced)?;
    require_admin_for_manage_roles(&state, &channel, user.id, replaced).await?;
    let seen = super::channels::witnesses(&state, &channel).await?;
    let change = Change::of(&state, Mark::Guild(channel.guild_id));
    let removed = change
        .write(roles::clear_overwrites(&state.db.pool, channel.id))
        .await?;
    if !removed.is_empty() {
        super::channels::announce_permissions_sync(&state, &channel, seen);
        announce_overwrite_effects(&state, &channel, &change).await;
        Audit::new(channel.guild_id, user.id, AuditActionType::OverwriteDelete)
            .target(channel.id)
            .changes(serde_json::json!({
                "channel_id": channel.id,
                "synced_with": parent_id,
                "removed": removed,
            }))
            .record(&state)
            .await;
    }
    Ok(Json(roles::overwrites(&state.db.pool, parent_id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUILD: GuildId = GuildId::from_u64(1);

    fn role(position: i32, permissions: Permissions) -> Role {
        Role {
            id: RoleId::from_u64(5),
            guild_id: GUILD,
            name: "Modération".into(),
            permissions,
            position,
            color: 0,
            color_secondary: None,
            style: RoleStyle::Solid,
            hoist: false,
            mentionable: true,
        }
    }

    fn manager(top_position: i32) -> Authority {
        Authority {
            permissions: Permissions::everyone_default()
                | Permissions::MANAGE_GUILD
                | Permissions::MANAGE_MESSAGES,
            top_position,
            owner: false,
        }
    }

    fn forbidden(result: AppResult<()>) -> bool {
        matches!(result, Err(AppError::Forbidden | AppError::Refused(_)))
    }

    #[test]
    fn specs_are_merged_over_the_current_role_and_validated() {
        let created = merged_role(
            RoleId::from_u64(9),
            GUILD,
            None,
            RoleSpec {
                name: Some("  Admins ".into()),
                color: Some(0x00FF_0000),
                color_secondary: None,
                style: None,
                hoist: Some(true),
                position: Some(3),
                permissions: Some(Permissions::MANAGE_GUILD),
                mentionable: None,
            },
        )
        .expect("valid role");
        assert!(created.mentionable);
        let closed = merged_role(
            created.id,
            GUILD,
            Some(&created),
            RoleSpec {
                mentionable: Some(false),
                ..RoleSpec::default()
            },
        )
        .expect("closed role");
        assert!(!closed.mentionable);
        assert_eq!(closed.name, "Admins");
        let kept = merged_role(closed.id, GUILD, Some(&closed), RoleSpec::default())
            .expect("untouched role");
        assert!(!kept.mentionable);
        assert_eq!(created.name, "Admins");
        assert_eq!(created.color, 0x00FF_0000);
        assert!(created.hoist);
        assert_eq!(created.position, 3);

        let renamed = merged_role(
            created.id,
            GUILD,
            Some(&created),
            RoleSpec {
                name: Some("Staff".into()),
                ..RoleSpec::default()
            },
        )
        .expect("partial update");
        assert_eq!(renamed.name, "Staff");
        assert_eq!(renamed.color, created.color);
        assert_eq!(renamed.permissions, created.permissions);
        assert!(renamed.hoist);

        let invalid = |spec: RoleSpec| {
            matches!(
                merged_role(created.id, GUILD, Some(&created), spec),
                Err(AppError::BadRequest(_))
            )
        };
        assert!(invalid(RoleSpec {
            color: Some(ROLE_COLOR_MAX + 1),
            ..RoleSpec::default()
        }));
        assert!(invalid(RoleSpec {
            position: Some(-1),
            ..RoleSpec::default()
        }));
        assert!(invalid(RoleSpec {
            position: Some(ROLE_POSITION_MAX + 1),
            ..RoleSpec::default()
        }));
        assert!(invalid(RoleSpec {
            name: Some("   ".into()),
            ..RoleSpec::default()
        }));
        assert!(matches!(
            merged_role(created.id, GUILD, None, RoleSpec::default()),
            Err(AppError::BadRequest(_))
        ));
    }

    #[test]
    fn a_colour_change_is_kept_cleared_and_announced_with_the_role() {
        let created = merged_role(
            RoleId::from_u64(7),
            GUILD,
            None,
            RoleSpec {
                name: Some("Vert".into()),
                color: Some(0x0022_CC55),
                ..RoleSpec::default()
            },
        )
        .expect("coloured role");
        assert_eq!(created.color, 0x0022_CC55);
        let darkest = RoleSpec {
            color: Some(1),
            ..RoleSpec::default()
        };
        let recoloured =
            merged_role(created.id, GUILD, Some(&created), darkest).expect("near black");
        assert_eq!(recoloured.color, 1);
        assert_eq!(recoloured.name, "Vert");
        let cleared = merged_role(
            created.id,
            GUILD,
            Some(&recoloured),
            RoleSpec {
                color: Some(0),
                ..RoleSpec::default()
            },
        )
        .expect("default colour");
        assert_eq!(cleared.color, 0);
        let announced = GatewayEvent::payload(&recoloured);
        assert_eq!(announced["color"], 1);
        assert_eq!(announced["name"], "Vert");
    }

    #[test]
    fn managers_only_touch_roles_below_their_own_and_grant_what_they_hold() {
        let authority = manager(5);
        assert!(authority
            .authorize(None, &role(4, Permissions::MANAGE_MESSAGES))
            .is_ok());
        assert!(forbidden(
            authority.authorize(None, &role(5, Permissions::empty()))
        ));
        assert!(forbidden(
            authority.authorize(None, &role(2, Permissions::BAN_MEMBERS))
        ));
        let above = role(7, Permissions::empty());
        assert!(forbidden(
            authority.authorize(Some(&above), &role(1, Permissions::empty()))
        ));

        let inherited = role(2, Permissions::BAN_MEMBERS);
        let recolored = Role {
            color: 0x0000_FF00,
            ..inherited.clone()
        };
        assert!(authority.authorize(Some(&inherited), &recolored).is_ok());
        let escalated = Role {
            permissions: Permissions::BAN_MEMBERS | Permissions::KICK_MEMBERS,
            ..inherited.clone()
        };
        assert!(forbidden(authority.authorize(Some(&inherited), &escalated)));
    }

    #[test]
    fn owners_and_administrators_are_not_limited_by_their_own_permissions() {
        let owner = Authority {
            permissions: Permissions::ADMINISTRATOR,
            top_position: i32::MAX,
            owner: true,
        };
        assert!(owner
            .authorize(None, &role(ROLE_POSITION_MAX, Permissions::ADMINISTRATOR))
            .is_ok());
        let roleless = Authority {
            permissions: Permissions::everyone_default() | Permissions::MANAGE_GUILD,
            top_position: i32::MIN,
            owner: false,
        };
        assert!(forbidden(
            roleless.authorize(None, &role(0, Permissions::empty()))
        ));
    }

    #[test]
    fn the_everyone_role_only_accepts_permission_changes() {
        let everyone = Role::everyone(GUILD);
        assert!(everyone_spec_allowed(
            &everyone,
            &RoleSpec {
                permissions: Some(Permissions::VIEW_CHANNEL),
                ..RoleSpec::default()
            }
        ));
        assert!(everyone_spec_allowed(
            &everyone,
            &RoleSpec {
                name: Some(format!(" {} ", everyone.name)),
                color: Some(0),
                color_secondary: None,
                style: None,
                hoist: Some(false),
                position: Some(0),
                permissions: Some(Permissions::empty()),
                mentionable: Some(true),
            }
        ));
        assert!(!everyone_spec_allowed(
            &everyone,
            &RoleSpec {
                mentionable: Some(false),
                ..RoleSpec::default()
            }
        ));
        for refused in [
            RoleSpec {
                name: Some("Tous".into()),
                ..RoleSpec::default()
            },
            RoleSpec {
                color: Some(1),
                ..RoleSpec::default()
            },
            RoleSpec {
                hoist: Some(true),
                ..RoleSpec::default()
            },
            RoleSpec {
                position: Some(1),
                ..RoleSpec::default()
            },
        ] {
            assert!(!everyone_spec_allowed(&everyone, &refused));
        }

        assert!(matches!(
            refuse_everyone(&everyone, "deleted"),
            Err(AppError::BadRequest(_))
        ));
        assert!(refuse_everyone(&role(3, Permissions::empty()), "deleted").is_ok());

        let restricted = merged_role(
            everyone.id,
            GUILD,
            Some(&everyone),
            RoleSpec {
                permissions: Some(Permissions::VIEW_CHANNEL),
                ..RoleSpec::default()
            },
        )
        .expect("everyone permissions");
        assert!(restricted.is_everyone());
        assert_eq!(restricted.permissions, Permissions::VIEW_CHANNEL);
        assert!(manager(1).authorize(Some(&everyone), &restricted).is_ok());
        assert!(forbidden(
            manager(0).authorize(Some(&everyone), &restricted)
        ));
        let widened = Role {
            permissions: everyone.permissions | Permissions::BAN_MEMBERS,
            ..everyone.clone()
        };
        assert!(forbidden(manager(5).authorize(Some(&everyone), &widened)));
    }

    #[test]
    fn overwrites_must_be_disjoint_channel_permissions_the_actor_holds() {
        let granted = Permissions::everyone_default() | Permissions::MANAGE_CHANNELS;
        let spec = |allow: Permissions, deny: Permissions| OverwriteSpec {
            target_kind: OverwriteTarget::Role,
            allow,
            deny,
        };
        assert!(validated_overwrite(
            &spec(Permissions::SEND_MESSAGES, Permissions::ADD_REACTIONS),
            None,
            granted
        )
        .is_ok());
        assert!(matches!(
            validated_overwrite(
                &spec(Permissions::SEND_MESSAGES, Permissions::SEND_MESSAGES),
                None,
                granted
            ),
            Err(AppError::BadRequest(_))
        ));
        assert!(matches!(
            validated_overwrite(
                &spec(Permissions::ADMINISTRATOR, Permissions::empty()),
                None,
                granted
            ),
            Err(AppError::BadRequest(_))
        ));
        assert!(forbidden(validated_overwrite(
            &spec(Permissions::MANAGE_MESSAGES, Permissions::empty()),
            None,
            granted
        )));
        assert!(validated_overwrite(
            &spec(Permissions::MANAGE_MESSAGES, Permissions::empty()),
            None,
            Permissions::all()
        )
        .is_ok());
    }

    #[test]
    fn overwrite_changes_are_checked_bit_by_bit_against_the_channel_grant() {
        let granted = Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES;
        let spec = |allow: Permissions, deny: Permissions| OverwriteSpec {
            target_kind: OverwriteTarget::Member,
            allow,
            deny,
        };
        let staff = ChannelOverwrite {
            channel_id: ChannelId::from_u64(2),
            target_id: Snowflake::from_u64(7),
            target_kind: OverwriteTarget::Role,
            allow: Permissions::MANAGE_MESSAGES,
            deny: Permissions::VIEW_CHANNEL,
        };
        assert!(validated_overwrite(
            &spec(
                Permissions::MANAGE_MESSAGES | Permissions::SEND_MESSAGES,
                Permissions::VIEW_CHANNEL
            ),
            Some(&staff),
            granted
        )
        .is_ok());
        assert!(forbidden(validated_overwrite(
            &spec(Permissions::MANAGE_MESSAGES, Permissions::empty()),
            Some(&staff),
            Permissions::SEND_MESSAGES
        )));
        assert!(forbidden(validated_overwrite(
            &spec(Permissions::VIEW_CHANNEL, Permissions::empty()),
            None,
            Permissions::SEND_MESSAGES
        )));
        assert!(forbidden(validated_overwrite(
            &spec(Permissions::empty(), Permissions::CONNECT),
            None,
            granted
        )));
        assert_eq!(
            changed_bits(Some(&staff), Permissions::empty(), Permissions::empty()),
            Permissions::MANAGE_MESSAGES | Permissions::VIEW_CHANNEL
        );
    }

    #[test]
    fn channel_access_requires_every_requested_permission() {
        let access = ChannelAccess {
            channel: Channel {
                id: ChannelId::from_u64(2),
                guild_id: GUILD,
                name: "general".into(),
                kind: rcord_proto::rest::ChannelType::Text,
                parent_id: None,
                position: 0,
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
            },
            granted: Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES,
            restriction: None,
        };
        assert!(access.require(Permissions::SEND_MESSAGES).is_ok());
        assert!(forbidden(access.require(Permissions::MANAGE_MESSAGES)));
        assert!(forbidden(access.require(
            Permissions::SEND_MESSAGES | Permissions::ADD_REACTIONS
        )));
    }
}
