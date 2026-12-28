use super::audit::Audit;
use super::guilds::require_permission;
use super::moderation::apply_timeout;
use crate::auth::AuthUser;
use crate::automod_watch::SpamHistory;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::automod::{self as rules, InsertOutcome};
use rcord_db::repos::messages::NewMessage;
use rcord_db::repos::{channels, guilds, invites, messages, roles};
use rcord_proto::automod::{
    alert_excerpt, blocked_message, invite_links, keyword_hit, link_hit, mention_spam, rule_name,
    similarity_percent, spam_burst, spam_print, validated_actions, validated_metadata,
    AutomodAction, AutomodAlert, AutomodRule, AutomodRuleId, AutomodTrigger,
    CreateAutomodRuleRequest, UpdateAutomodRuleRequest, AUTOMOD_BLOCKED_CODE,
    AUTOMOD_DEFAULT_SIMILARITY, AUTOMOD_DEFAULT_SPAM_WINDOW_SECS, AUTOMOD_EXEMPT_MAX,
    AUTOMOD_RULES_MAX,
};
use rcord_proto::gateway::{MessageCreate, MESSAGE_CREATE};
use rcord_proto::ids::{ChannelId, GuildId, RoleId, UserId};
use rcord_proto::moderation::{AuditActionType, TIMEOUT_DURATIONS};
use rcord_proto::rest::{Channel, ChannelType, Message};
use rcord_proto::{Permissions, ProtoError};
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
            return Err(AppError::BadRequest(
                "exempt_channel_ids must name channels of this guild".into(),
            ));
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
) -> AppResult<Vec<AutomodAction>> {
    let kept =
        validated_actions(trigger, actions, &TIMEOUT_DURATIONS).map_err(AppError::BadRequest)?;
    for action in &kept {
        if let AutomodAction::SendAlert { channel_id } = action {
            let channel = channels::get(&state.db.pool, *channel_id)
                .await?
                .filter(|channel| channel.guild_id == guild_id);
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
    Ok(Json(rules::list(&state.db.pool, guild_id).await?))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, rule_id)): Path<(u64, u64)>,
) -> AppResult<Json<AutomodRule>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    rules::get(&state.db.pool, guild_id, AutomodRuleId::from_u64(rule_id))
        .await?
        .map(Json)
        .ok_or(AppError::NotFound)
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
    let actions = checked_actions(&state, guild_id, body.trigger_type, &body.actions).await?;
    require_timeout_authority(&state, guild_id, user.id, &actions).await?;
    let (exempt_role_ids, exempt_channel_ids) = validated_exemptions(
        &state,
        guild_id,
        &body.exempt_role_ids,
        &body.exempt_channel_ids,
    )
    .await?;
    throttle(&state, user.id)?;
    let stamp = now();
    let rule = AutomodRule {
        id: state.next_id().await,
        guild_id,
        name,
        enabled: body.enabled,
        trigger_type: body.trigger_type,
        trigger_metadata: metadata,
        actions,
        exempt_role_ids,
        exempt_channel_ids,
        creator_id: Some(user.id),
        created_at: stamp,
        updated_at: stamp,
    };
    if rules::insert(&state.db.pool, &rule).await? == InsertOutcome::LimitReached {
        return Err(AppError::BadRequest(format!(
            "a guild holds at most {AUTOMOD_RULES_MAX} AutoMod rules"
        )));
    }
    Audit::new(guild_id, user.id, AuditActionType::AutomodRuleCreate)
        .target(rule.id)
        .changes(serde_json::json!({
            "name": rule.name,
            "trigger_type": rule.trigger_type,
            "enabled": rule.enabled,
        }))
        .record(&state)
        .await;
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
    let current = rules::get(&state.db.pool, guild_id, AutomodRuleId::from_u64(rule_id))
        .await?
        .ok_or(AppError::NotFound)?;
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
        next.actions = checked_actions(&state, guild_id, next.trigger_type, actions).await?;
    }
    if next.actions != current.actions || next.trigger_metadata != current.trigger_metadata {
        require_timeout_authority(&state, guild_id, user.id, &next.actions).await?;
        if next.timeout_secs().is_some() {
            next.creator_id = Some(user.id);
        }
    }
    let (exempt_role_ids, exempt_channel_ids) = validated_exemptions(
        &state,
        guild_id,
        body.exempt_role_ids
            .as_deref()
            .unwrap_or(&current.exempt_role_ids),
        body.exempt_channel_ids
            .as_deref()
            .unwrap_or(&current.exempt_channel_ids),
    )
    .await?;
    next.exempt_role_ids = exempt_role_ids;
    next.exempt_channel_ids = exempt_channel_ids;
    throttle(&state, user.id)?;
    next.updated_at = now();
    if !rules::update(&state.db.pool, &next).await? {
        return Err(AppError::NotFound);
    }
    Audit::new(guild_id, user.id, AuditActionType::AutomodRuleUpdate)
        .target(next.id)
        .changes(serde_json::json!({
            "name": { "old": current.name, "new": next.name },
            "enabled": { "old": current.enabled, "new": next.enabled },
        }))
        .record(&state)
        .await;
    Ok(Json(next))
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
}

impl Screening<'_> {
    fn veiled(&self) -> bool {
        self.spoiler || self.channel.default_spoiler
    }
}

struct Triggered {
    rule: AutomodRule,
    matched: Option<String>,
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
        AutomodTrigger::Keyword => keyword_hit(&metadata.keywords, screening.content).map(Some),
        AutomodTrigger::Link => {
            let mut allowed = metadata.allow_list.clone();
            allowed.extend(instance_hosts(state));
            link_hit(screening.content, &allowed).map(Some)
        }
        AutomodTrigger::Invite => {
            foreign_invite(state, screening.channel.guild_id, screening.content)
                .await?
                .map(Some)
        }
        AutomodTrigger::MentionSpam => {
            mention_spam(metadata.mention_limit, screening.mentions).then_some(None)
        }
        AutomodTrigger::Spam | AutomodTrigger::Raid => None,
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

pub(super) async fn screen(state: &AppState, screening: Screening<'_>) -> AppResult<()> {
    if screening.granted.grants(Permissions::MANAGE_GUILD) {
        return Ok(());
    }
    let guild_id = screening.channel.guild_id;
    let pool = &state.db.pool;
    let enabled = rules::enabled(pool, guild_id).await?;
    if enabled.is_empty() {
        return Ok(());
    }
    if guilds::get(pool, guild_id)
        .await?
        .is_some_and(|guild| guild.owner_id == screening.author)
    {
        return Ok(());
    }
    let member_roles = roles::member_role_ids(pool, guild_id, screening.author).await?;
    let mut triggered: Vec<Triggered> = Vec::new();
    let mut burst: Option<Option<(String, SpamHistory)>> = None;
    for rule in enabled {
        if !rule.trigger_type.screens_messages()
            || rule.exempts(screening.channel.id, screening.channel.parent_id)
            || rule.exempts_roles(&member_roles)
        {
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
            triggered.push(Triggered { rule, matched });
        }
    }
    if triggered.is_empty() {
        return Ok(());
    }
    let blocking = triggered
        .iter()
        .find(|entry| entry.rule.blocks())
        .map(|entry| (entry.rule.name.clone(), entry.matched.clone()));
    for entry in &triggered {
        enforce(state, &screening, entry, blocking.is_some()).await;
    }
    match blocking {
        Some((name, matched)) => Err(AppError::Proto(ProtoError::new(
            AUTOMOD_BLOCKED_CODE,
            blocked_message(&name, matched.as_deref()),
        ))),
        None => Ok(()),
    }
}

async fn enforce(state: &AppState, screening: &Screening<'_>, entry: &Triggered, blocked: bool) {
    let guild_id = screening.channel.guild_id;
    let rule = &entry.rule;
    let timeout_secs = rule.timeout_secs();
    let alert = AutomodAlert {
        rule_id: rule.id,
        rule_name: rule.name.clone(),
        trigger_type: rule.trigger_type,
        channel_id: screening.channel.id,
        matched: entry.matched.clone(),
        blocked,
        timeout_secs,
    };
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
            }))
            .record(state)
            .await;
    }
    if let Some(secs) = timeout_secs {
        match timeout_authorized(state, guild_id, rule.creator_id, screening.author).await {
            Ok(true) => {
                let until = now().saturating_add(i64::from(secs));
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

async fn send_alert(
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
    let excerpt = if excerpt_shown(state, creator, screening.channel, &channel).await? {
        alert_excerpt(screening.content)
    } else {
        String::new()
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
    rules::record_alert(pool, message.id, alert).await?;
    let _ = state.events.send(GatewayEvent::channel(
        channel.guild_id,
        channel.id,
        MESSAGE_CREATE,
        GatewayEvent::payload(&MessageCreate::new(channel.guild_id, &message)),
    ));
    Ok(())
}
