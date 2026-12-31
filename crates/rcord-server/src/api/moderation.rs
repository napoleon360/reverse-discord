use super::audit::{validated_reason, Audit};
use super::guilds::{announce_departure, known_user, require_member, require_permission};
use super::messages::channel_message;
use super::roles::{announce_member_state, channel_access};
use super::voice::standing;
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use crate::storage::local_fs;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use rcord_db::repos::messages::Purged;
use rcord_db::repos::moderation::NewReport;
use rcord_db::repos::profiles::{self, ProfileChanges};
use rcord_db::repos::safety::{self, Standing};
use rcord_db::repos::{admission, channels, guilds, message_apps, messages, moderation};
use rcord_proto::application::GuildMemberDetail;
use rcord_proto::gateway::GuildMemberUpdateEvent;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::moderation::{
    AuditActionType, BanRequest, BulkDeleteRequest, CreateReportRequest, GuildBan, GuildBanEvent,
    MemberTimeout, MessageDeleteBulkEvent, ModerationReason, Report, ReportQuery, TimeoutRequest,
    UpdateMemberNickRequest, UpdateMemberRequest, UpdateReportRequest, BAN_DELETE_SECONDS_MAX,
    BULK_DELETE_MAX, BULK_DELETE_MIN, GUILD_BAN_ADD, GUILD_BAN_REMOVE, MESSAGE_DELETE_BULK,
    REASON_MAX_CHARS, TIMEOUT_MAX_SECS,
};
use rcord_proto::profile::GuildMemberProfile;
use rcord_proto::rest::Guild;
use rcord_proto::Permissions;
use serde::de::DeserializeOwned;
use sqlx::SqlitePool;
use std::time::Duration;

const MODERATION_LIMIT: u32 = 30;
const MODERATION_WINDOW: Duration = Duration::from_secs(60);
const REPORT_LIMIT: u32 = 10;
const REPORT_WINDOW: Duration = Duration::from_secs(600);
const TIMEOUT_SLACK_SECS: i64 = 60;
const EXCERPT_MAX_CHARS: usize = 2_000;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/guilds/{guild_id}/members/{user_id}",
            get(member).delete(kick).patch(update_member),
        )
        .route(
            "/guilds/{guild_id}/members/{user_id}/timeout",
            patch(timeout),
        )
        .route(
            "/guilds/{guild_id}/members/{user_id}/nick",
            patch(update_nick),
        )
        .route(
            "/guilds/{guild_id}/members/{user_id}/voice",
            patch(super::voice::moderate),
        )
        .route("/guilds/{guild_id}/bans", get(bans))
        .route("/guilds/{guild_id}/bans/{user_id}", put(ban).delete(unban))
        .route("/guilds/{guild_id}/timeouts", get(timeouts))
        .route("/guilds/{guild_id}/audit-logs", get(super::audit::list))
        .route("/guilds/{guild_id}/reports", get(reports).post(report))
        .route(
            "/guilds/{guild_id}/reports/{report_id}",
            patch(update_report),
        )
        .route(
            "/channels/{channel_id}/messages/bulk-delete",
            post(bulk_delete),
        )
}

fn optional_body<T: DeserializeOwned + Default>(body: &[u8]) -> AppResult<T> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(body).map_err(|_| AppError::BadRequest("invalid request body".into()))
}

fn now() -> i64 {
    AppState::now_secs() as i64
}

pub(crate) const UNRESTRICTED: Permissions = Permissions::VIEW_CHANNEL;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restriction {
    TimedOut(i64),
    Screening,
    Held(i64),
}

impl Restriction {
    pub(crate) fn error(self) -> AppError {
        match self {
            Restriction::TimedOut(until) => AppError::TimedOut(until),
            Restriction::Screening => super::screening::refusal(),
            Restriction::Held(until) => super::raid::hold_refusal(until),
        }
    }
}

pub(crate) fn restriction_of(found: moderation::Participation, now: i64) -> Option<Restriction> {
    match found.timed_out_until {
        Some(until) if until > now => Some(Restriction::TimedOut(until)),
        _ if found.screening_pending => Some(Restriction::Screening),
        _ => match found.held_until {
            Some(until) if until > now => Some(Restriction::Held(until)),
            _ => None,
        },
    }
}

pub(crate) fn check_restriction(
    restriction: Option<Restriction>,
    required: Permissions,
) -> AppResult<()> {
    match restriction {
        Some(restriction) if !UNRESTRICTED.contains(required) => Err(restriction.error()),
        _ => Ok(()),
    }
}

pub(crate) fn restricted(granted: Permissions, restriction: Option<Restriction>) -> Permissions {
    if restriction.is_some() {
        granted & UNRESTRICTED
    } else {
        granted
    }
}

pub(crate) async fn restriction(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    granted: Permissions,
) -> AppResult<Option<Restriction>> {
    restriction_in(&state.db.pool, guild_id, user_id, granted).await
}

pub(crate) async fn restriction_in(
    pool: &SqlitePool,
    guild_id: GuildId,
    user_id: UserId,
    granted: Permissions,
) -> AppResult<Option<Restriction>> {
    if granted.contains(Permissions::ADMINISTRATOR) {
        return Ok(None);
    }
    let found = moderation::participation(pool, guild_id, user_id).await?;
    Ok(restriction_of(found, now()))
}

pub(crate) fn is_participation_refusal(error: &AppError) -> bool {
    match error {
        AppError::TimedOut(_) => true,
        AppError::Refused(refusal) => {
            refusal.code == rcord_proto::screening::SCREENING_REQUIRED_CODE
                || refusal.code == rcord_proto::automod::NEWCOMER_HOLD_CODE
        }
        _ => false,
    }
}

pub(crate) async fn require_participation(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<()> {
    let found = moderation::participation(&state.db.pool, guild_id, user_id).await?;
    let Some(restriction) = restriction_of(found, now()) else {
        return Ok(());
    };
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user_id).await?;
    if granted.contains(Permissions::ADMINISTRATOR) {
        Ok(())
    } else {
        Err(restriction.error())
    }
}

async fn moderated_guild(
    state: &AppState,
    guild_id: GuildId,
    actor: UserId,
    required: Permissions,
) -> AppResult<Guild> {
    require_permission(state, guild_id, actor, required).await?;
    guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)
}

async fn require_outranking(
    state: &AppState,
    guild: &Guild,
    actor: UserId,
    target: UserId,
) -> AppResult<()> {
    let actor = standing(state, guild.owner_id, guild.id, actor).await?;
    let target = standing(state, guild.owner_id, guild.id, target).await?;
    if actor.outranks(&target) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

fn refuse_self(actor: UserId, target: UserId, action: &str) -> AppResult<()> {
    if actor == target {
        Err(AppError::BadRequest(format!(
            "you cannot {action} yourself"
        )))
    } else {
        Ok(())
    }
}

fn throttle(state: &AppState, actor: UserId) -> AppResult<()> {
    state.throttle(
        &format!("moderation:{actor}"),
        MODERATION_LIMIT,
        MODERATION_WINDOW,
    )
}

async fn announce_to_holders(
    state: &AppState,
    guild_id: GuildId,
    required: Permissions,
    event: &str,
    payload: &serde_json::Value,
) {
    match guilds::members_with(&state.db.pool, guild_id, required).await {
        Ok(holders) => {
            for event in GatewayEvent::users(&holders, event, payload) {
                let _ = state.events.send(event);
            }
        }
        Err(error) => tracing::warn!(%error, "moderators could not be listed"),
    }
}

pub(super) async fn announce_purge(state: &AppState, guild_id: GuildId, purged: Purged) {
    for (channel_id, ids) in purged.channels {
        crate::summaries::announce_stale(state, channel_id, &ids).await;
        let _ = state.events.send(GatewayEvent::channel(
            guild_id,
            channel_id,
            MESSAGE_DELETE_BULK,
            GatewayEvent::payload(&MessageDeleteBulkEvent {
                ids,
                channel_id,
                guild_id,
            }),
        ));
    }
    local_fs::remove_all(&state.config.attachment_dir, &purged.stored).await;
}

pub async fn member(
    State(state): State<AppState>,
    caller: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
) -> AppResult<Json<GuildMemberDetail>> {
    let guild_id = GuildId::from_u64(guild_id);
    let target = UserId::from_u64(user_id);
    require_member(&state, guild_id, caller.id).await?;
    Ok(Json(member_detail(&state, guild_id, target).await?))
}

pub(super) async fn member_detail(
    state: &AppState,
    guild_id: GuildId,
    target: UserId,
) -> AppResult<GuildMemberDetail> {
    if !guilds::is_member(&state.db.pool, guild_id, target).await? {
        return Err(AppError::NotFound);
    }
    let user = known_user(state, target).await?;
    let role_ids =
        rcord_db::repos::roles::member_role_ids(&state.db.pool, guild_id, target).await?;
    let nick = profiles::get(&state.db.pool, guild_id, target)
        .await?
        .and_then(|profile| profile.nick);
    let timed_out_until = moderation::timeout_of(&state.db.pool, guild_id, target)
        .await?
        .flatten()
        .filter(|until| *until > now());
    Ok(GuildMemberDetail {
        user,
        role_ids,
        nick,
        timed_out_until,
    })
}

pub async fn kick(
    State(state): State<AppState>,
    actor: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
    body: Bytes,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    let target = UserId::from_u64(user_id);
    let request: ModerationReason = optional_body(&body)?;
    let reason = validated_reason(request.reason)?;
    let guild = moderated_guild(&state, guild_id, actor.id, Permissions::KICK_MEMBERS).await?;
    refuse_self(actor.id, target, "kick")?;
    if !guilds::is_member(&state.db.pool, guild_id, target).await? {
        return Err(AppError::NotFound);
    }
    require_outranking(&state, &guild, actor.id, target).await?;
    throttle(&state, actor.id)?;
    let removed = Change::of(&state, Mark::MemberOf(target, guild_id))
        .write(guilds::remove_member(&state.db.pool, guild_id, target))
        .await?;
    if !removed {
        return Err(AppError::NotFound);
    }
    announce_departure(&state, guild_id, target);
    super::applications::after_departure(&state, guild_id, target).await;
    Audit::new(guild_id, actor.id, AuditActionType::MemberKick)
        .target(target)
        .reason(reason)
        .record(&state)
        .await;
    Ok("ok")
}

pub async fn update_nick(
    State(state): State<AppState>,
    actor: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
    Json(body): Json<UpdateMemberNickRequest>,
) -> AppResult<Json<GuildMemberProfile>> {
    let guild_id = GuildId::from_u64(guild_id);
    let target = UserId::from_u64(user_id);
    if body.nick.is_none() {
        return Err(AppError::BadRequest("nick is required".into()));
    }
    let nick = super::profiles::validated_nick(body.nick)?.flatten();
    let reason = validated_reason(body.reason)?;
    let guild = moderated_guild(&state, guild_id, actor.id, Permissions::MANAGE_NICKNAMES).await?;
    refuse_self(actor.id, target, "rename")?;
    let previous = profiles::get(&state.db.pool, guild_id, target)
        .await?
        .ok_or(AppError::NotFound)?
        .nick;
    require_outranking(&state, &guild, actor.id, target).await?;
    throttle(&state, actor.id)?;
    let profile = profiles::update(
        &state.db.pool,
        guild_id,
        target,
        ProfileChanges {
            nick: Some(nick.as_deref()),
            ..ProfileChanges::default()
        },
    )
    .await?
    .ok_or(AppError::NotFound)?;
    super::profiles::announce(&state, &profile);
    if previous != profile.nick {
        Audit::new(guild_id, actor.id, AuditActionType::MemberNickUpdate)
            .target(target)
            .changes(serde_json::json!({ "nick": { "old": previous, "new": profile.nick } }))
            .reason(reason)
            .record(&state)
            .await;
    }
    Ok(Json(profile))
}

pub async fn ban(
    State(state): State<AppState>,
    actor: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
    body: Bytes,
) -> AppResult<Json<GuildBan>> {
    let guild_id = GuildId::from_u64(guild_id);
    let target = UserId::from_u64(user_id);
    let request: BanRequest = optional_body(&body)?;
    if request.delete_message_seconds > BAN_DELETE_SECONDS_MAX {
        return Err(AppError::BadRequest(format!(
            "delete_message_seconds must be between 0 and {BAN_DELETE_SECONDS_MAX}"
        )));
    }
    let reason = validated_reason(request.reason)?;
    let guild = moderated_guild(&state, guild_id, actor.id, Permissions::BAN_MEMBERS).await?;
    refuse_self(actor.id, target, "ban")?;
    if guild.owner_id == target {
        return Err(AppError::Forbidden);
    }
    let user = known_user(&state, target).await?;
    let member = guilds::is_member(&state.db.pool, guild_id, target).await?;
    if member {
        require_outranking(&state, &guild, actor.id, target).await?;
    }
    throttle(&state, actor.id)?;
    let waiting = admission::waiting_of(&state.db.pool, guild_id, target).await?;
    let banned = moderation::ban(
        &state.db.pool,
        guild_id,
        target,
        actor.id,
        reason.as_deref(),
    )
    .await?
    .ok_or(AppError::Forbidden)?;
    let change = Change::of(&state, Mark::MemberOf(target, guild_id));
    if change
        .write(guilds::remove_member(&state.db.pool, guild_id, target))
        .await?
    {
        announce_departure(&state, guild_id, target);
        super::applications::after_departure(&state, guild_id, target).await;
    }
    if waiting.is_some() {
        super::admission::refused_by_ban(&state, &guild, target).await;
    }
    let purged = messages::purge_author(
        &state.db.pool,
        guild_id,
        target,
        request.delete_message_seconds,
    )
    .await?;
    let deleted_messages = purged.count();
    announce_purge(&state, guild_id, purged).await;
    announce_to_holders(
        &state,
        guild_id,
        Permissions::BAN_MEMBERS,
        GUILD_BAN_ADD,
        &GatewayEvent::payload(&GuildBanEvent { guild_id, user }),
    )
    .await;
    Audit::new(guild_id, actor.id, AuditActionType::MemberBanAdd)
        .target(target)
        .changes(serde_json::json!({
            "delete_message_seconds": request.delete_message_seconds,
            "deleted_messages": deleted_messages,
        }))
        .reason(reason)
        .record(&state)
        .await;
    Ok(Json(banned))
}

pub async fn unban(
    State(state): State<AppState>,
    actor: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
    body: Bytes,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    let target = UserId::from_u64(user_id);
    let request: ModerationReason = optional_body(&body)?;
    let reason = validated_reason(request.reason)?;
    moderated_guild(&state, guild_id, actor.id, Permissions::BAN_MEMBERS).await?;
    throttle(&state, actor.id)?;
    if !moderation::unban(&state.db.pool, guild_id, target).await? {
        return Err(AppError::NotFound);
    }
    let user = known_user(&state, target).await?;
    announce_to_holders(
        &state,
        guild_id,
        Permissions::BAN_MEMBERS,
        GUILD_BAN_REMOVE,
        &GatewayEvent::payload(&GuildBanEvent { guild_id, user }),
    )
    .await;
    Audit::new(guild_id, actor.id, AuditActionType::MemberBanRemove)
        .target(target)
        .reason(reason)
        .record(&state)
        .await;
    Ok("ok")
}

pub async fn bans(
    State(state): State<AppState>,
    actor: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<GuildBan>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, actor.id, Permissions::BAN_MEMBERS).await?;
    Ok(Json(moderation::bans(&state.db.pool, guild_id).await?))
}

fn validated_until(raw: Option<i64>, now: i64) -> AppResult<Option<i64>> {
    match raw {
        None => Ok(None),
        Some(until) if until > now && until <= now + TIMEOUT_MAX_SECS + TIMEOUT_SLACK_SECS => {
            Ok(Some(until))
        }
        Some(_) => Err(AppError::BadRequest(format!(
            "communication_disabled_until must be a future unix time at most {TIMEOUT_MAX_SECS} seconds away, or null"
        ))),
    }
}

pub async fn update_member(
    State(state): State<AppState>,
    actor: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
    Json(body): Json<UpdateMemberRequest>,
) -> AppResult<Json<GuildMemberUpdateEvent>> {
    let guild_id = GuildId::from_u64(guild_id);
    let target = UserId::from_u64(user_id);
    let requested = body
        .communication_disabled_until
        .ok_or_else(|| AppError::BadRequest("communication_disabled_until is required".into()))?;
    let until = validated_until(requested, now())?;
    let reason = validated_reason(body.reason)?;
    Ok(Json(
        moderate_timeout(&state, guild_id, actor.id, target, until, reason).await?,
    ))
}

pub async fn timeout(
    State(state): State<AppState>,
    actor: Caller,
    Path((guild_id, user_id)): Path<(u64, u64)>,
    Json(body): Json<TimeoutRequest>,
) -> AppResult<Json<GuildMemberUpdateEvent>> {
    let guild_id = GuildId::from_u64(guild_id);
    let target = UserId::from_u64(user_id);
    let until = body.until(now()).map_err(AppError::BadRequest)?;
    let reason = validated_reason(body.reason)?;
    Ok(Json(
        moderate_timeout(&state, guild_id, actor.id, target, until, reason).await?,
    ))
}

async fn moderate_timeout(
    state: &AppState,
    guild_id: GuildId,
    actor: UserId,
    target: UserId,
    until: Option<i64>,
    reason: Option<String>,
) -> AppResult<GuildMemberUpdateEvent> {
    let guild = moderated_guild(state, guild_id, actor, Permissions::MODERATE_MEMBERS).await?;
    refuse_self(actor, target, "time out")?;
    if !guilds::is_member(&state.db.pool, guild_id, target).await? {
        return Err(AppError::NotFound);
    }
    require_outranking(state, &guild, actor, target).await?;
    throttle(state, actor)?;
    apply_timeout(state, guild_id, Some(actor), target, until, reason).await
}

pub(super) async fn apply_timeout(
    state: &AppState,
    guild_id: GuildId,
    actor: Option<UserId>,
    target: UserId,
    until: Option<i64>,
    reason: Option<String>,
) -> AppResult<GuildMemberUpdateEvent> {
    let now = now();
    let previous = moderation::timeout_of(&state.db.pool, guild_id, target)
        .await?
        .ok_or(AppError::NotFound)?
        .filter(|previous| *previous > now);
    if until.is_some()
        && guilds::member_permissions(&state.db.pool, guild_id, target)
            .await?
            .contains(Permissions::ADMINISTRATOR)
    {
        return Err(AppError::Forbidden);
    }
    let sanctioned = Change::of(state, Mark::MemberOf(target, guild_id))
        .write(moderation::set_timeout(
            &state.db.pool,
            guild_id,
            target,
            until,
        ))
        .await?;
    if !sanctioned {
        return Err(AppError::NotFound);
    }
    if until.is_some() {
        voice_state::leave_guild_member(state, guild_id, target);
        crate::gateway::whiteboard::evict_guild_member(state, guild_id, target);
        crate::gateway::activities::evict_guild_member(state, guild_id, target);
    }
    let current = announce_member_state(state, guild_id, target).await?;
    let audit = match actor {
        Some(actor) => Audit::new(guild_id, actor, AuditActionType::MemberTimeout),
        None => Audit::system(guild_id, AuditActionType::MemberTimeout),
    };
    audit
        .target(target)
        .changes(serde_json::json!({
            "communication_disabled_until": { "old": previous, "new": until },
        }))
        .reason(reason)
        .record(state)
        .await;
    Ok(current)
}

pub(super) async fn announce_kept_sanctions(state: &AppState, guild_id: GuildId, user_id: UserId) {
    let active = match moderation::timeout_of(&state.db.pool, guild_id, user_id).await {
        Ok(until) => until.flatten().is_some_and(|until| until > now()),
        Err(error) => {
            tracing::warn!(%error, "kept sanctions could not be read");
            false
        }
    };
    if active {
        if let Err(error) = announce_member_state(state, guild_id, user_id).await {
            tracing::warn!(%error, "kept sanctions could not be announced");
        }
    }
}

pub async fn timeouts(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<MemberTimeout>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(
        moderation::active_timeouts(&state.db.pool, guild_id, now()).await?,
    ))
}

fn validated_report_reason(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    let printable = trimmed.chars().all(|c| !c.is_control() || c == '\n');
    if trimmed.is_empty() || trimmed.chars().count() > REASON_MAX_CHARS || !printable {
        return Err(AppError::BadRequest(format!(
            "reason must contain between 1 and {REASON_MAX_CHARS} printable characters"
        )));
    }
    Ok(trimmed.to_string())
}

struct ReportedMessage {
    channel_id: ChannelId,
    message_id: MessageId,
    author_id: UserId,
    answerable: UserId,
    excerpt: String,
    spoiler: bool,
}

async fn reported_message(
    state: &AppState,
    guild_id: GuildId,
    reporter: UserId,
    message_id: MessageId,
    channel_id: Option<ChannelId>,
) -> AppResult<ReportedMessage> {
    let message = messages::get(&state.db.pool, message_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if channel_id.is_some_and(|channel_id| channel_id != message.channel_id) {
        return Err(AppError::NotFound);
    }
    let channel = channels::get(&state.db.pool, message.channel_id)
        .await?
        .filter(|channel| channel.guild_id == guild_id)
        .ok_or(AppError::NotFound)?;
    let access = channel_access(state, channel.id.as_u64(), reporter)
        .await
        .map_err(|error| match error {
            AppError::Forbidden => AppError::NotFound,
            other => other,
        })?;
    let found = channel_message(state, &access.channel, message.id.as_u64()).await?;
    let (text, veiled) = match message_apps::get(&state.db.pool, found.id).await? {
        Some(app) => super::messages::reported_text(&found.content, &app),
        None => (found.content.clone(), false),
    };
    Ok(ReportedMessage {
        channel_id: channel.id,
        message_id: found.id,
        author_id: found.author_id,
        answerable: super::messages::answerable_for(state, &found).await?,
        excerpt: text.chars().take(EXCERPT_MAX_CHARS).collect(),
        spoiler: found.spoiler || veiled,
    })
}

pub async fn report(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateReportRequest>,
) -> AppResult<Json<Report>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let reason = validated_report_reason(&body.reason)?;
    if body.target_user_id.is_none() && body.target_message_id.is_none() {
        return Err(AppError::BadRequest(
            "target_user_id or target_message_id is required".into(),
        ));
    }
    let message = match body.target_message_id {
        Some(message_id) => {
            Some(reported_message(&state, guild_id, user.id, message_id, body.channel_id).await?)
        }
        None => None,
    };
    let target_user_id = match (body.target_user_id, &message) {
        (Some(target), Some(message))
            if ![message.author_id, message.answerable].contains(&target) =>
        {
            return Err(AppError::BadRequest(
                "target_user_id must be the author of the reported message".into(),
            ))
        }
        (_, Some(message)) => Some(message.answerable),
        (Some(target), None) => Some(known_user(&state, target).await?.id),
        (None, None) => None,
    };
    if target_user_id == Some(user.id) {
        return Err(AppError::BadRequest("you cannot report yourself".into()));
    }
    state.throttle(&format!("report:{}", user.id), REPORT_LIMIT, REPORT_WINDOW)?;
    let filed = moderation::file_report(
        &state.db.pool,
        &NewReport {
            id: state.next_id().await,
            guild_id,
            reporter_id: user.id,
            target_user_id,
            target_message_id: message.as_ref().map(|found| found.message_id),
            channel_id: message.as_ref().map(|found| found.channel_id),
            message_content: message.as_ref().map(|found| found.excerpt.as_str()),
            message_spoiler: message.as_ref().is_some_and(|found| found.spoiler),
            reason: &reason,
        },
    )
    .await?;
    Ok(Json(filed))
}

async fn require_moderator(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<()> {
    require_member(state, guild_id, user_id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user_id).await?;
    if !granted.moderates() {
        return Err(AppError::Forbidden);
    }
    let restriction = restriction(state, guild_id, user_id, granted).await?;
    check_restriction(restriction, Permissions::KICK_MEMBERS)
}

pub async fn reports(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<Vec<Report>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_moderator(&state, guild_id, user.id).await?;
    let mut listed = moderation::reports(&state.db.pool, Some(guild_id), query.status).await?;
    withhold_unread(&state, guild_id, user.id, &mut listed).await?;
    Ok(Json(listed))
}

pub(super) fn withhold(reports: &mut [Report], cleared: bool, hidden: impl Fn(ChannelId) -> bool) {
    for report in reports {
        let withheld = match report.channel_id {
            Some(channel_id) => hidden(channel_id),
            None => report.adult_room && !cleared,
        };
        if withheld {
            report.message_content = None;
        }
    }
}

async fn withhold_unread(
    state: &AppState,
    guild_id: GuildId,
    reader: UserId,
    reports: &mut [Report],
) -> AppResult<()> {
    let visible = rcord_db::repos::roles::visible_channel_ids(&state.db.pool, guild_id, reader)
        .await?
        .unwrap_or_default();
    let cleared = safety::standing(&state.db.pool, reader).await? == Standing::Cleared;
    withhold(reports, cleared, |channel_id| {
        !visible.contains(&channel_id)
    });
    Ok(())
}

pub async fn update_report(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, report_id)): Path<(u64, u64)>,
    Json(body): Json<UpdateReportRequest>,
) -> AppResult<Json<Report>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_moderator(&state, guild_id, user.id).await?;
    throttle(&state, user.id)?;
    let mut updated = moderation::set_report_status(
        &state.db.pool,
        guild_id,
        Snowflake::from_u64(report_id),
        body.status,
        user.id,
    )
    .await?
    .ok_or(AppError::NotFound)?;
    withhold_unread(
        &state,
        guild_id,
        user.id,
        std::slice::from_mut(&mut updated),
    )
    .await?;
    Ok(Json(updated))
}

fn validated_bulk(requested: &[MessageId]) -> AppResult<Vec<MessageId>> {
    let mut distinct: Vec<MessageId> = Vec::with_capacity(requested.len());
    for id in requested {
        if !distinct.contains(id) {
            distinct.push(*id);
        }
    }
    if (BULK_DELETE_MIN..=BULK_DELETE_MAX).contains(&distinct.len()) {
        Ok(distinct)
    } else {
        Err(AppError::BadRequest(format!(
            "messages must list between {BULK_DELETE_MIN} and {BULK_DELETE_MAX} distinct identifiers"
        )))
    }
}

pub async fn bulk_delete(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
    Json(body): Json<BulkDeleteRequest>,
) -> AppResult<Json<MessageDeleteBulkEvent>> {
    let ids = validated_bulk(&body.messages)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::MANAGE_MESSAGES)?;
    throttle(&state, user.id)?;
    let channel = access.channel;
    let purged = messages::soft_delete_many(&state.db.pool, channel.id, &ids).await?;
    let deleted: Vec<MessageId> = purged
        .channels
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    announce_purge(&state, channel.guild_id, purged).await;
    if !deleted.is_empty() {
        Audit::new(
            channel.guild_id,
            user.id,
            AuditActionType::MessageBulkDelete,
        )
        .target(channel.id)
        .changes(serde_json::json!({ "channel_id": channel.id, "count": deleted.len() }))
        .record(&state)
        .await;
    }
    Ok(Json(MessageDeleteBulkEvent {
        ids: deleted,
        channel_id: channel.id,
        guild_id: channel.guild_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_bodies_default_when_empty() {
        let empty: BanRequest = optional_body(b"").expect("empty");
        assert_eq!(empty, BanRequest::default());
        let blank: ModerationReason = optional_body(b" \n").expect("blank");
        assert_eq!(blank.reason, None);
        let given: BanRequest =
            optional_body(br#"{"reason":"spam","delete_message_seconds":3600}"#).expect("ban");
        assert_eq!(given.delete_message_seconds, 3_600);
        assert!(matches!(
            optional_body::<BanRequest>(b"{oops"),
            Err(AppError::BadRequest(_))
        ));
    }

    #[test]
    fn timeouts_must_end_in_the_future_within_28_days() {
        let now = 1_000_000;
        assert_eq!(validated_until(None, now).unwrap(), None);
        assert_eq!(
            validated_until(Some(now + 60), now).unwrap(),
            Some(now + 60)
        );
        assert!(validated_until(Some(now + TIMEOUT_MAX_SECS), now).is_ok());
        assert!(validated_until(Some(now), now).is_err());
        assert!(validated_until(Some(now - 5), now).is_err());
        assert!(
            validated_until(Some(now + TIMEOUT_MAX_SECS + TIMEOUT_SLACK_SECS + 1), now).is_err()
        );
    }

    #[test]
    fn bulk_deletions_are_deduplicated_and_bounded() {
        let id = MessageId::from_u64;
        assert_eq!(
            validated_bulk(&[id(1), id(2), id(1)]).unwrap(),
            [id(1), id(2)]
        );
        assert!(validated_bulk(&[id(1), id(1)]).is_err());
        let too_many: Vec<MessageId> = (0..=BULK_DELETE_MAX as u64).map(id).collect();
        assert!(validated_bulk(&too_many).is_err());
    }

    #[test]
    fn report_reasons_are_required_and_bounded() {
        assert_eq!(validated_report_reason("  spam ").unwrap(), "spam");
        assert!(validated_report_reason("   ").is_err());
        assert!(validated_report_reason(&"x".repeat(REASON_MAX_CHARS + 1)).is_err());
    }
}
