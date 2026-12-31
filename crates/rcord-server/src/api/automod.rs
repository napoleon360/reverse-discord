use super::audit::Audit;
use super::automod_ai::{agreed, held_back, read_before, require_open, tell_team, Later};
use super::guide::settings_changed;
use super::guilds::require_permission;
use super::moderation::apply_timeout;
use super::unseen::Unseen;
use crate::auth::AuthUser;
use crate::automod_ai::{Verdict, Written};
use crate::automod_watch::SpamHistory;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::attachments::FileLabel;
use rcord_db::repos::automod::{self as rules, InsertOutcome};
use rcord_db::repos::messages::NewMessage;
use rcord_db::repos::{channels, guilds, invites, messages, moderation, roles};
use rcord_proto::automod::{
    alert_excerpt, blocked_message, invite_links, keyword_hit, link_hit, mention_spam, rule_name,
    similarity_percent, spam_burst, spam_print, validated_actions, validated_metadata,
    AutomodAction, AutomodAlert, AutomodRule, AutomodRuleId, AutomodTrigger,
    CreateAutomodRuleRequest, UpdateAutomodRuleRequest, AUTOMOD_AI_RULES_MAX, AUTOMOD_BLOCKED_CODE,
    AUTOMOD_DEFAULT_SIMILARITY, AUTOMOD_DEFAULT_SPAM_WINDOW_SECS, AUTOMOD_EXEMPT_MAX,
    AUTOMOD_RULES_MAX,
};
use rcord_proto::gateway::{MessageCreate, MESSAGE_CREATE};
use rcord_proto::guide::next_version;
use rcord_proto::ids::{ChannelId, GuildId, RoleId, UserId, UNSEEN_CHANNEL};
use rcord_proto::moderation::{AuditActionType, TIMEOUT_DURATIONS};
use rcord_proto::rest::{Channel, ChannelType, Message};
use rcord_proto::{Permissions, ProtoError};
use serde_json::json;
use std::borrow::Cow;
use std::time::{Duration, Instant};

const CHANGE_LIMIT: u32 = 30;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/automod/rules", get(list).post(create))
        .route(
            "/guilds/{guild_id}/automod/rules/{rule_id}",
            get(show).patch(update).delete(remove),
        )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn named_exemptions(
    unseen: &Unseen,
    named: &[ChannelId],
    current: &[ChannelId],
) -> AppResult<Vec<ChannelId>> {
    if named.iter().any(|channel_id| unseen.hides(*channel_id)) {
        return Err(unknown_exemption());
    }
    let held = current
        .iter()
        .filter(|channel_id| unseen.hides(**channel_id));
    let kept: Vec<ChannelId> = named
        .iter()
        .filter(|channel_id| **channel_id != UNSEEN_CHANNEL)
        .chain(held)
        .copied()
        .collect();
    let unchanged =
        kept.len() == current.len() && current.iter().all(|channel_id| kept.contains(channel_id));
    Ok(if unchanged { current.to_vec() } else { kept })
}

fn unknown_exemption() -> AppError {
    AppError::BadRequest("exempt_channel_ids must name channels of this guild".into())
}

async fn validated_exemptions(
    state: &AppState,
    guild_id: GuildId,
    role_ids: &[RoleId],
    channel_ids: &[ChannelId],
) -> AppResult<(Vec<RoleId>, Vec<ChannelId>)> {
    if role_ids.len() > AUTOMOD_EXEMPT_MAX || channel_ids.len() > AUTOMOD_EXEMPT_MAX {
        return Err(AppError::BadRequest(format!(
            "a rule exempts at most {AUTOMOD_EXEMPT_MAX} roles and {AUTOMOD_EXEMPT_MAX} channels"
        )));
    }
    let known_roles: Vec<RoleId> = roles::list(&state.db.pool, guild_id)
        .await?
        .into_iter()
        .map(|role| role.id)
        .collect();
    let known_channels: Vec<ChannelId> = channels::list_guild(&state.db.pool, guild_id)
        .await?
        .into_iter()
        .map(|channel| channel.id)
        .collect();
    let mut roles_kept: Vec<RoleId> = Vec::new();
    for role in role_ids {
        if !known_roles.contains(role) {
            return Err(AppError::BadRequest(
                "exempt_role_ids must name roles of this guild".into(),
            ));
        }
        if !roles_kept.contains(role) {
            roles_kept.push(*role);
        }
    }
    let mut channels_kept: Vec<ChannelId> = Vec::new();
    for channel in channel_ids {
        if !known_channels.contains(channel) {
            return Err(unknown_exemption());
        }
        if !channels_kept.contains(channel) {
            channels_kept.push(*channel);
        }
    }
    Ok((roles_kept, channels_kept))
}

async fn checked_actions(
    state: &AppState,
    guild_id: GuildId,
    trigger: AutomodTrigger,
    actions: &[AutomodAction],
    unseen: &Unseen,
    current: Option<&AutomodRule>,
) -> AppResult<Vec<AutomodAction>> {
    let mut kept =
        validated_actions(trigger, actions, &TIMEOUT_DURATIONS).map_err(AppError::BadRequest)?;
    let held = current
        .and_then(alert_channel)
        .filter(|channel_id| unseen.hides(*channel_id));
    for action in &mut kept {
        if let AutomodAction::SendAlert { channel_id } = action {
            let stays = *channel_id == UNSEEN_CHANNEL;
            if let Some(held) = held.filter(|_| stays) {
                *channel_id = held;
            }
            let channel = channels::get(&state.db.pool, *channel_id)
                .await?
                .filter(|channel| channel.guild_id == guild_id)
                .filter(|channel| stays || !unseen.hides(channel.id));
            if !channel.is_some_and(|channel| channel.kind == ChannelType::Text) {
                return Err(AppError::BadRequest(
                    "an alert goes to a text channel of this guild".into(),
                ));
            }
        }
    }
    Ok(kept)
}

async fn require_timeout_authority(
    state: &AppState,
    guild_id: GuildId,
    editor: UserId,
    actions: &[AutomodAction],
) -> AppResult<()> {
    let times_out = actions
        .iter()
        .any(|action| matches!(action, AutomodAction::Timeout { .. }));
    if times_out {
        require_permission(state, guild_id, editor, Permissions::MODERATE_MEMBERS).await?;
    }
    Ok(())
}

async fn timeout_authorized(
    state: &AppState,
    guild_id: GuildId,
    creator: Option<UserId>,
    target: UserId,
) -> AppResult<bool> {
    let Some(creator) = creator else {
        return Ok(false);
    };
    let pool = &state.db.pool;
    if !guilds::is_member(pool, guild_id, creator).await? {
        return Ok(false);
    }
    if !guilds::member_permissions(pool, guild_id, creator)
        .await?
        .grants(Permissions::MODERATE_MEMBERS)
    {
        return Ok(false);
    }
    let Some(guild) = guilds::get(pool, guild_id).await? else {
        return Ok(false);
    };
    let actor = super::voice::standing(state, guild.owner_id, guild_id, creator).await?;
    let subject = super::voice::standing(state, guild.owner_id, guild_id, target).await?;
    Ok(actor.outranks(&subject))
}

async fn excerpt_shown(
    state: &AppState,
    creator: Option<UserId>,
    source: &Channel,
    log: &Channel,
) -> AppResult<bool> {
    let Some(creator) = creator else {
        return Ok(false);
    };
    let pool = &state.db.pool;
    let sees = |granted: Option<Permissions>| {
        granted.is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL))
    };
    if !sees(roles::channel_permissions(pool, source.guild_id, source.id, creator).await?) {
        return Ok(false);
    }
    let members = guilds::member_ids(pool, source.guild_id).await?;
    let readers = roles::channel_viewers(pool, log.guild_id, log.id, &members).await?;
    let watchers = roles::channel_viewers(pool, source.guild_id, source.id, &readers).await?;
    Ok(watchers.len() == readers.len())
}

fn throttle(state: &AppState, actor: UserId) -> AppResult<()> {
    state.throttle(&format!("automod:{actor}"), CHANGE_LIMIT, CHANGE_WINDOW)
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<AutomodRule>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let listed = rules::list(&state.db.pool, guild_id).await?;
    let unseen = Unseen::by(&state, guild_id, user.id).await?;
    Ok(Json(
        listed.into_iter().map(|rule| unseen.rule(rule)).collect(),
    ))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, rule_id)): Path<(u64, u64)>,
) -> AppResult<Json<AutomodRule>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let rule = rules::get(&state.db.pool, guild_id, AutomodRuleId::from_u64(rule_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let unseen = Unseen::by(&state, guild_id, user.id).await?;
    Ok(Json(unseen.rule(rule)))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateAutomodRuleRequest>,
) -> AppResult<Json<AutomodRule>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let name = rule_name(&body.name).ok_or_else(|| {
        AppError::BadRequest("name must contain between 1 and 100 printable characters".into())
    })?;
    let metadata = validated_metadata(body.trigger_type, &body.trigger_metadata)
        .map_err(AppError::BadRequest)?;
    let unseen = Unseen::by(&state, guild_id, user.id).await?;
    let actions = checked_actions(
        &state,
        guild_id,
        body.trigger_type,
        &body.actions,
        &unseen,
        None,
    )
    .await?;
    require_timeout_authority(&state, guild_id, user.id, &actions).await?;
    let (exempt_role_ids, exempt_channel_ids) = validated_exemptions(
        &state,
        guild_id,
        &body.exempt_role_ids,
        &named_exemptions(&unseen, &body.exempt_channel_ids, &[])?,
    )
    .await?;
    if body.trigger_type.asks_an_ai() {
        require_open(&state).await?;
    }
    throttle(&state, user.id)?;
    let stamp = now();
    let rule = AutomodRule {
        id: state.next_id().await,
        guild_id,
        name,
        enabled: body.starts_enabled(),
        trigger_type: body.trigger_type,
        trigger_metadata: metadata,
        actions,
        exempt_role_ids,
        exempt_channel_ids,
        creator_id: Some(user.id),
        outside_ack: None,
        created_at: stamp,
        updated_at: stamp,
    };
    match rules::insert(&state.db.pool, &rule).await? {
        InsertOutcome::Created => {}
        InsertOutcome::LimitReached => {
            return Err(AppError::BadRequest(format!(
                "a guild holds at most {AUTOMOD_RULES_MAX} AutoMod rules"
            )))
        }
        InsertOutcome::AiLimitReached => {
            return Err(AppError::BadRequest(format!(
                "a guild holds at most {AUTOMOD_AI_RULES_MAX} AI rules"
            )))
        }
    }
    Audit::new(guild_id, user.id, AuditActionType::AutomodRuleCreate)
        .target(rule.id)
        .changes(serde_json::json!({
            "name": rule.name,
            "trigger_type": rule.trigger_type,
            "enabled": rule.enabled,
            "policy": rule.trigger_metadata.policy,
        }))
        .record(&state)
        .await;
    if rule.trigger_type.asks_an_ai() {
        tell_team(&state, guild_id).await;
    }
    Ok(Json(rule))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, rule_id)): Path<(u64, u64)>,
    Json(body): Json<UpdateAutomodRuleRequest>,
) -> AppResult<Json<AutomodRule>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    if body.is_empty() {
        return Err(AppError::BadRequest("nothing to change".into()));
    }
    let unseen = Unseen::by(&state, guild_id, user.id).await?;
    if body.only_stops() {
        throttle(&state, user.id)?;
        let stopped = stop(&state, user.id, guild_id, AutomodRuleId::from_u64(rule_id)).await?;
        return Ok(Json(unseen.rule(stopped)));
    }
    let current = rules::get(&state.db.pool, guild_id, AutomodRuleId::from_u64(rule_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let asks = current.trigger_type.asks_an_ai();
    if asks && body.updated_at.is_none() {
        return Err(AppError::BadRequest(
            "updated_at: send back the version that was read".into(),
        ));
    }
    if body
        .updated_at
        .is_some_and(|read| read != current.updated_at)
    {
        return Err(settings_changed());
    }
    let mut next = current.clone();
    if let Some(raw) = &body.name {
        next.name = rule_name(raw).ok_or_else(|| {
            AppError::BadRequest("name must contain between 1 and 100 printable characters".into())
        })?;
    }
    if let Some(enabled) = body.enabled {
        next.enabled = enabled;
    }
    if let Some(metadata) = &body.trigger_metadata {
        next.trigger_metadata =
            validated_metadata(next.trigger_type, metadata).map_err(AppError::BadRequest)?;
    }
    if let Some(actions) = &body.actions {
        next.actions = checked_actions(
            &state,
            guild_id,
            next.trigger_type,
            actions,
            &unseen,
            Some(&current),
        )
        .await?;
    }
    if next.actions != current.actions || next.trigger_metadata != current.trigger_metadata {
        require_timeout_authority(&state, guild_id, user.id, &next.actions).await?;
        if next.timeout_secs().is_some() {
            next.creator_id = Some(user.id);
        }
    }
    let exempted = match &body.exempt_channel_ids {
        Some(named) => named_exemptions(&unseen, named, &current.exempt_channel_ids)?,
        None => current.exempt_channel_ids.clone(),
    };
    let (exempt_role_ids, exempt_channel_ids) = validated_exemptions(
        &state,
        guild_id,
        body.exempt_role_ids
            .as_deref()
            .unwrap_or(&current.exempt_role_ids),
        &exempted,
    )
    .await?;
    next.exempt_role_ids = exempt_role_ids;
    next.exempt_channel_ids = exempt_channel_ids;
    if asks && next.enabled && (!current.enabled || body.confirm_external) {
        next.outside_ack = agreed(&state, &current, body.confirm_external).await?;
    }
    throttle(&state, user.id)?;
    next.updated_at = next_version(now(), Some(current.updated_at));
    if !rules::update(&state.db.pool, &next, current.updated_at).await? {
        return Err(settings_changed());
    }
    changed(&state, user.id, &current, &next).await;
    Ok(Json(unseen.rule(next)))
}

async fn stop(
    state: &AppState,
    user_id: UserId,
    guild_id: GuildId,
    rule_id: AutomodRuleId,
) -> AppResult<AutomodRule> {
    loop {
        let current = rules::get(&state.db.pool, guild_id, rule_id)
            .await?
            .ok_or(AppError::NotFound)?;
        let next = AutomodRule {
            enabled: false,
            updated_at: next_version(now(), Some(current.updated_at)),
            ..current.clone()
        };
        if rules::update(&state.db.pool, &next, current.updated_at).await? {
            changed(state, user_id, &current, &next).await;
            return Ok(next);
        }
    }
}

fn action_names(rule: &AutomodRule) -> Vec<&'static str> {
    rule.actions
        .iter()
        .map(|action| match action {
            AutomodAction::BlockMessage => "block_message",
            AutomodAction::SendAlert { .. } => "send_alert",
            AutomodAction::Timeout { .. } => "timeout",
            AutomodAction::PauseInvites => "pause_invites",
            AutomodAction::HoldNewcomers => "hold_newcomers",
            AutomodAction::DeleteMessage => "delete_message",
        })
        .collect()
}

fn told_changes(before: &AutomodRule, after: &AutomodRule) -> serde_json::Value {
    let mut changes = json!({ "rule_name": after.name });
    let (was, is) = (&before.trigger_metadata, &after.trigger_metadata);
    for (key, old, new) in [
        ("name", json!(before.name), json!(after.name)),
        ("enabled", json!(before.enabled), json!(after.enabled)),
        ("policy", json!(was.policy), json!(is.policy)),
        (
            "min_confidence",
            json!(was.min_confidence),
            json!(is.min_confidence),
        ),
        (
            "actions",
            json!(action_names(before)),
            json!(action_names(after)),
        ),
        (
            "timeout_secs",
            json!(before.timeout_secs()),
            json!(after.timeout_secs()),
        ),
        ("fallback", json!(was.fallback), json!(is.fallback)),
        (
            "adult_channels",
            json!(was.adult_channels),
            json!(is.adult_channels),
        ),
        (
            "mention_limit",
            json!(was.mention_limit),
            json!(is.mention_limit),
        ),
        ("spam_count", json!(was.spam_count), json!(is.spam_count)),
        (
            "spam_window_secs",
            json!(was.spam_window_secs),
            json!(is.spam_window_secs),
        ),
        ("similarity", json!(was.similarity), json!(is.similarity)),
        (
            "join_threshold",
            json!(was.join_threshold),
            json!(is.join_threshold),
        ),
        (
            "join_window_secs",
            json!(was.join_window_secs),
            json!(is.join_window_secs),
        ),
        (
            "lockdown_secs",
            json!(was.lockdown_secs),
            json!(is.lockdown_secs),
        ),
    ] {
        if old != new {
            changes[key] = json!({ "old": old, "new": new });
        }
    }
    for (key, differs) in [
        ("keywords", was.keywords != is.keywords),
        ("allow_list", was.allow_list != is.allow_list),
        (
            "exemptions",
            before.exempt_role_ids != after.exempt_role_ids
                || before.exempt_channel_ids != after.exempt_channel_ids,
        ),
        (
            "alert_channel",
            alert_channel(before) != alert_channel(after),
        ),
    ] {
        if differs {
            changes[key] = json!(true);
        }
    }
    changes
}

fn alert_channel(rule: &AutomodRule) -> Option<ChannelId> {
    rule.actions.iter().find_map(|action| match action {
        AutomodAction::SendAlert { channel_id } => Some(*channel_id),
        _ => None,
    })
}

async fn changed(state: &AppState, user_id: UserId, before: &AutomodRule, after: &AutomodRule) {
    let mut changes = told_changes(before, after);
    if before.outside_ack != after.outside_ack {
        changes["external_service"] = json!({ "old": false, "new": true });
    }
    Audit::new(after.guild_id, user_id, AuditActionType::AutomodRuleUpdate)
        .target(after.id)
        .changes(changes)
        .record(state)
        .await;
    if after.trigger_type.asks_an_ai() {
        tell_team(state, after.guild_id).await;
    }
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, rule_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    throttle(&state, user.id)?;
    let removed = rules::delete(&state.db.pool, guild_id, AutomodRuleId::from_u64(rule_id))
        .await?
        .ok_or(AppError::NotFound)?;
    Audit::new(guild_id, user.id, AuditActionType::AutomodRuleDelete)
        .target(removed.id)
        .changes(serde_json::json!({ "name": removed.name }))
        .record(&state)
        .await;
    if removed.trigger_type.asks_an_ai() {
        state.automod_ai.forget(removed.id);
        tell_team(&state, guild_id).await;
    }
    Ok("ok")
}

pub(super) struct Screening<'a> {
    pub channel: &'a Channel,
    pub author: UserId,
    pub granted: Permissions,
    pub content: &'a str,
    pub mentions: usize,
    pub posted: bool,
    pub spoiler: bool,
    pub written: Option<Written<'a>>,
    pub files: &'a [FileLabel],
}

#[derive(Default)]
pub(super) struct Screened {
    pub waited: bool,
    pub later: Option<Later>,
}

impl Screening<'_> {
    fn veiled(&self) -> bool {
        self.spoiler || self.channel.default_spoiler
    }

    fn with_files(&self, names: bool) -> Cow<'_, str> {
        let mut text = Cow::Borrowed(self.content);
        for file in self.files {
            let name = names.then_some(file.name.as_str());
            for part in name.into_iter().chain(file.description.as_deref()) {
                text.to_mut().push('\n');
                text.to_mut().push_str(part);
            }
        }
        text
    }
}

pub(super) struct Triggered {
    pub rule: AutomodRule,
    matched: Option<String>,
    verdict: Option<Verdict>,
}

impl Triggered {
    pub fn by_ai(rule: AutomodRule, verdict: Verdict) -> Self {
        Self {
            rule,
            matched: None,
            verdict: Some(verdict),
        }
    }
}

fn instance_hosts(state: &AppState) -> Vec<String> {
    let mut hosts = state.http.allowed_origins.hosts();
    hosts.push(state.config.public_host.to_ascii_lowercase());
    hosts
}

async fn foreign_invite(
    state: &AppState,
    guild_id: GuildId,
    content: &str,
) -> AppResult<Option<String>> {
    let instance = instance_hosts(state);
    for link in invite_links(content) {
        let local = link
            .host
            .as_deref()
            .is_none_or(|host| instance.iter().any(|known| known == host));
        if !local {
            return Ok(Some(link.code));
        }
        let found = invites::resolve(&state.db.pool, &link.code).await?;
        if found.is_some_and(|door| door.usable && door.guild_id != guild_id) {
            return Ok(Some(link.code));
        }
    }
    Ok(None)
}

async fn hit(
    state: &AppState,
    rule: &AutomodRule,
    screening: &Screening<'_>,
) -> AppResult<Option<Option<String>>> {
    let metadata = &rule.trigger_metadata;
    Ok(match rule.trigger_type {
        AutomodTrigger::Keyword => {
            keyword_hit(&metadata.keywords, &screening.with_files(true)).map(Some)
        }
        AutomodTrigger::Link => {
            let mut allowed = metadata.allow_list.clone();
            allowed.extend(instance_hosts(state));
            link_hit(&screening.with_files(false), &allowed).map(Some)
        }
        AutomodTrigger::Invite => foreign_invite(
            state,
            screening.channel.guild_id,
            &screening.with_files(false),
        )
        .await?
        .map(Some),
        AutomodTrigger::MentionSpam => {
            mention_spam(metadata.mention_limit, screening.mentions).then_some(None)
        }
        AutomodTrigger::Spam | AutomodTrigger::Raid | AutomodTrigger::AiPolicy => None,
    })
}

pub(super) fn rewritten(before: &str, after: &str) -> bool {
    match (spam_print(before), spam_print(after)) {
        (Some(before), Some(after)) => {
            similarity_percent(&before, &after) < AUTOMOD_DEFAULT_SIMILARITY
        }
        (None, Some(_)) => true,
        (_, None) => false,
    }
}

async fn observed_burst(
    state: &AppState,
    screening: &Screening<'_>,
) -> AppResult<Option<(String, SpamHistory)>> {
    if !screening.posted {
        return Ok(None);
    }
    let Some(print) = spam_print(screening.content) else {
        return Ok(None);
    };
    if rcord_db::repos::applications::is_bot(&state.db.pool, screening.author).await? {
        return Ok(None);
    }
    let history = state.spam.observe(
        screening.channel.guild_id,
        screening.author,
        &print,
        Instant::now(),
    );
    Ok(Some((print, history)))
}

fn spam_hit(rule: &AutomodRule, print: &str, history: &SpamHistory) -> Option<Option<String>> {
    let metadata = &rule.trigger_metadata;
    let window = metadata
        .spam_window_secs
        .unwrap_or(AUTOMOD_DEFAULT_SPAM_WINDOW_SECS);
    let similar = history.similar(
        print,
        Duration::from_secs(u64::from(window)),
        metadata.similarity.unwrap_or(AUTOMOD_DEFAULT_SIMILARITY),
    );
    spam_burst(similar, metadata.spam_count).then(|| Some(format!("{}x/{window}s", similar + 1)))
}

pub(super) async fn screen(state: &AppState, screening: Screening<'_>) -> AppResult<Screened> {
    if screening.granted.grants(Permissions::MANAGE_GUILD) {
        return Ok(Screened::default());
    }
    let guild_id = screening.channel.guild_id;
    let pool = &state.db.pool;
    let enabled = rules::enabled(pool, guild_id).await?;
    if enabled.is_empty() {
        return Ok(Screened::default());
    }
    if guilds::get(pool, guild_id)
        .await?
        .is_some_and(|guild| guild.owner_id == screening.author)
    {
        return Ok(Screened::default());
    }
    let member_roles = roles::member_role_ids(pool, guild_id, screening.author).await?;
    let mut triggered: Vec<Triggered> = Vec::new();
    let mut burst: Option<Option<(String, SpamHistory)>> = None;
    let mut asking: Vec<AutomodRule> = Vec::new();
    for rule in enabled {
        if !rule.trigger_type.screens_messages()
            || rule.exempts(screening.channel.id, screening.channel.parent_id)
            || rule.exempts_roles(&member_roles)
        {
            continue;
        }
        if rule.trigger_type.asks_an_ai() {
            asking.push(rule);
            continue;
        }
        let matched = if rule.trigger_type == AutomodTrigger::Spam {
            if burst.is_none() {
                burst = Some(observed_burst(state, &screening).await?);
            }
            burst
                .as_ref()
                .and_then(Option::as_ref)
                .and_then(|(print, history)| spam_hit(&rule, print, history))
        } else {
            hit(state, &rule, &screening).await?
        };
        if let Some(matched) = matched {
            triggered.push(Triggered {
                rule,
                matched,
                verdict: None,
            });
        }
    }
    let mut held = false;
    let mut screened = Screened::default();
    if !asking.is_empty() && !triggered.iter().any(|entry| entry.rule.blocks()) {
        let reading = read_before(state, &screening, asking).await?;
        triggered.extend(reading.triggered);
        held = reading.held;
        screened = Screened {
            waited: reading.waited,
            later: reading.later,
        };
    }
    let blocking = triggered
        .iter()
        .find(|entry| entry.rule.blocks())
        .map(|entry| (entry.rule.name.clone(), entry.matched.clone()));
    for entry in &triggered {
        enforce(state, &screening, entry, held || blocking.is_some()).await;
    }
    match blocking {
        Some((name, matched)) => Err(AppError::Proto(ProtoError::new(
            AUTOMOD_BLOCKED_CODE,
            blocked_message(&name, matched.as_deref()),
        ))),
        None if held => Err(held_back()),
        None => Ok(screened),
    }
}

pub(super) fn alert_of(
    screening: &Screening<'_>,
    entry: &Triggered,
    blocked: bool,
) -> AutomodAlert {
    let rule = &entry.rule;
    AutomodAlert {
        rule_id: rule.id,
        rule_name: rule.name.clone(),
        trigger_type: rule.trigger_type,
        channel_id: screening.channel.id,
        matched: entry.matched.clone(),
        blocked,
        timeout_secs: rule.timeout_secs(),
        deleted: false,
        confidence: entry.verdict.as_ref().map(|verdict| verdict.confidence),
        reason: entry
            .verdict
            .as_ref()
            .map(|verdict| verdict.reason.clone())
            .filter(|reason| !reason.is_empty()),
        message_id: None,
        false_positive: false,
    }
}

async fn enforce(state: &AppState, screening: &Screening<'_>, entry: &Triggered, blocked: bool) {
    let guild_id = screening.channel.guild_id;
    let rule = &entry.rule;
    let alert = alert_of(screening, entry, blocked);
    if let Some(log_channel) = rule.alert_channel() {
        if let Err(error) = send_alert(state, log_channel, screening, &alert, rule.creator_id).await
        {
            tracing::warn!(%error, rule = %rule.id, "automod alert could not be posted");
        }
    }
    if blocked && rule.blocks() {
        Audit::system(guild_id, AuditActionType::AutomodBlockMessage)
            .target(screening.author)
            .changes(serde_json::json!({
                "rule_id": rule.id,
                "rule_name": rule.name,
                "trigger_type": rule.trigger_type,
                "channel_id": screening.channel.id,
                "matched": entry.matched.as_ref().filter(|_| !screening.veiled()),
                "confidence": alert.confidence,
            }))
            .record(state)
            .await;
    }
    sanction(state, screening, rule).await;
}

pub(super) async fn sanction(state: &AppState, screening: &Screening<'_>, rule: &AutomodRule) {
    let guild_id = screening.channel.guild_id;
    if let Some(secs) = rule.timeout_secs() {
        match timeout_authorized(state, guild_id, rule.creator_id, screening.author).await {
            Ok(true) => {
                let until = now().saturating_add(i64::from(secs));
                match moderation::timeout_of(&state.db.pool, guild_id, screening.author).await {
                    Ok(Some(Some(standing))) if standing >= until => return,
                    Ok(_) => {}
                    Err(error) => {
                        tracing::warn!(%error, rule = %rule.id, "automod timeout skipped: the standing one is unknown");
                        return;
                    }
                }
                let reason = Some(format!("AutoMod: {}", rule.name));
                if let Err(error) =
                    apply_timeout(state, guild_id, None, screening.author, Some(until), reason)
                        .await
                {
                    tracing::warn!(%error, rule = %rule.id, "automod timeout could not be applied");
                }
            }
            Ok(false) => tracing::warn!(
                rule = %rule.id,
                "automod timeout skipped: the rule author cannot moderate this member"
            ),
            Err(error) => {
                tracing::warn!(%error, rule = %rule.id, "automod timeout authority unknown")
            }
        }
    }
}

pub(super) async fn post_raid_alert(
    state: &AppState,
    rule: &AutomodRule,
    author: UserId,
    matched: String,
) -> AppResult<()> {
    let Some(log_channel) = rule.alert_channel() else {
        return Ok(());
    };
    let pool = &state.db.pool;
    let Some(channel) = channels::get(pool, log_channel)
        .await?
        .filter(|channel| channel.guild_id == rule.guild_id)
        .filter(|channel| channel.kind == ChannelType::Text)
    else {
        return Ok(());
    };
    let alert = AutomodAlert {
        rule_id: rule.id,
        rule_name: rule.name.clone(),
        trigger_type: AutomodTrigger::Raid,
        channel_id: channel.id,
        matched: Some(matched),
        blocked: false,
        timeout_secs: None,
        deleted: false,
        confidence: None,
        reason: None,
        message_id: None,
        false_positive: false,
    };
    let message = Message {
        automod: Some(Box::new(alert.clone())),
        spoiler: channel.default_spoiler,
        ..Message::plain(state.next_id().await, channel.id, author, String::new())
    };
    let draft = NewMessage {
        message: &message,
        attachment_ids: &[],
        notified: &[],
    };
    if !messages::create(pool, &draft).await? {
        return Ok(());
    }
    rules::record_alert(pool, message.id, &alert).await?;
    let _ = state.events.send(GatewayEvent::channel(
        channel.guild_id,
        channel.id,
        MESSAGE_CREATE,
        GatewayEvent::payload(&MessageCreate::new(channel.guild_id, &message)),
    ));
    Ok(())
}

pub(super) async fn send_alert(
    state: &AppState,
    log_channel: ChannelId,
    screening: &Screening<'_>,
    alert: &AutomodAlert,
    creator: Option<UserId>,
) -> AppResult<()> {
    let pool = &state.db.pool;
    let Some(channel) = channels::get(pool, log_channel)
        .await?
        .filter(|channel| channel.guild_id == screening.channel.guild_id)
        .filter(|channel| channel.kind == ChannelType::Text)
    else {
        return Ok(());
    };
    let shown = excerpt_shown(state, creator, screening.channel, &channel).await?;
    let excerpt = if shown {
        alert_excerpt(&screening.with_files(true))
    } else {
        String::new()
    };
    let alert = AutomodAlert {
        reason: alert.reason.clone().filter(|_| shown),
        message_id: alert.message_id.filter(|_| shown),
        ..alert.clone()
    };
    let message = Message {
        automod: Some(Box::new(alert.clone())),
        spoiler: channel.default_spoiler || screening.veiled(),
        ..Message::plain(state.next_id().await, channel.id, screening.author, excerpt)
    };
    let draft = NewMessage {
        message: &message,
        attachment_ids: &[],
        notified: &[],
    };
    if !messages::create(pool, &draft).await? {
        return Ok(());
    }
    rules::record_alert(pool, message.id, &alert).await?;
    let _ = state.events.send(GatewayEvent::channel(
        channel.guild_id,
        channel.id,
        MESSAGE_CREATE,
        GatewayEvent::payload(&MessageCreate::new(channel.guild_id, &message)),
    ));
    Ok(())
}
