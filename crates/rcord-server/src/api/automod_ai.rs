use super::audit::Audit;
use super::automod::{alert_of, sanction, send_alert, Screening, Triggered};
use super::guilds::{require_member, require_permission};
use super::messages::{channel_message, hydrate, CONTENT_MAX_CHARS};
use super::roles::channel_access;
use super::summaries::state_of;
use crate::ai_line::Seat;
use crate::ai_place::{Look, Standing as AiStanding};
use crate::auth::AuthUser;
use crate::automod_ai::{opening, Asked, GuildText, Opening, Use, Verdict, LINE_PATIENCE};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use futures_util::future::join_all;
use rcord_db::repos::forums::{self, PostChanges};
use rcord_db::repos::{
    applications, automod as rules, channels, guilds, instance, messages, roles, summaries, threads,
};
use rcord_proto::automod::{
    AiGate, AiSilence, AutomodAlert, AutomodReviewRequest, AutomodRule, AutomodRuleId,
    AutomodTestResult, GuildAiNotice, GuildAutomodAi, GuildAutomodEvent, TestAutomodRequest,
    AUTOMOD_AI_HELD, AUTOMOD_AI_HELD_CODE, AUTOMOD_AI_OFF, AUTOMOD_AI_OFF_CODE,
    AUTOMOD_AI_RULES_MAX, GUILD_AUTOMOD_UPDATE,
};
use rcord_proto::gateway::{MessageUpdate, MESSAGE_UPDATE};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, ThreadId, UserId};
use rcord_proto::instance_ai::{AiPause, InstanceAiSettings, AI_EXTERNAL, AI_EXTERNAL_CODE};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{Channel, Message};
use rcord_proto::summaries::SummaryState;
use rcord_proto::{Permissions, ProtoError};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);
const TEST_LIMIT: u32 = 10;
const READ_LIMIT: u32 = 60;
const REVIEW_LIMIT: u32 = 30;
const REMOVED_TITLE: &str = "Message retiré par AutoMod";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/automod/ai", get(team_view))
        .route("/guilds/{guild_id}/automod/notice", get(notice))
        .route(
            "/guilds/{guild_id}/automod/rules/{rule_id}/test",
            post(test),
        )
        .route(
            "/channels/{channel_id}/messages/{message_id}/automod",
            patch(review),
        )
}

fn off() -> AppError {
    AppError::Refused(ProtoError::new(AUTOMOD_AI_OFF_CODE, AUTOMOD_AI_OFF))
}

pub(super) fn held_back() -> AppError {
    AppError::Proto(ProtoError::new(AUTOMOD_AI_HELD_CODE, AUTOMOD_AI_HELD))
}

pub(super) async fn opened(
    state: &AppState,
    look: Look,
) -> AppResult<(InstanceAiSettings, Opening)> {
    let settings = instance::ai_settings(&state.db.pool).await?;
    let engine = state.engine_watch.look(&settings, look).await;
    let opened = opening(&settings, engine);
    Ok((settings, opened))
}

pub(super) async fn require_open(state: &AppState) -> AppResult<Opening> {
    let (_, opened) = opened(state, Look::PAGE).await?;
    if opened.gate == AiGate::Open {
        Ok(opened)
    } else {
        Err(off())
    }
}

pub(super) async fn agreed(
    state: &AppState,
    rule: &AutomodRule,
    confirmed: bool,
) -> AppResult<Option<i64>> {
    let opened = require_open(state).await?;
    match opened.needed_ack() {
        Some(epoch) if confirmed || rule.outside_ack == Some(epoch) => Ok(Some(epoch)),
        Some(_) => Err(AppError::Refused(ProtoError::new(
            AI_EXTERNAL_CODE,
            AI_EXTERNAL,
        ))),
        None => Ok(rule.outside_ack),
    }
}

pub(super) async fn tell_team(state: &AppState, guild_id: GuildId) {
    let team = match guilds::members_with(&state.db.pool, guild_id, Permissions::MANAGE_GUILD).await
    {
        Ok(team) => team,
        Err(error) => {
            tracing::warn!(%error, %guild_id, "an AutoMod change could not be announced");
            return;
        }
    };
    let payload = GatewayEvent::payload(&GuildAutomodEvent { guild_id });
    for event in GatewayEvent::users(&team, GUILD_AUTOMOD_UPDATE, &payload) {
        let _ = state.events.send(event);
    }
}

pub(super) async fn tell_every_team(state: &AppState) {
    state.automod_ai.wake();
    match rules::guilds_asking_an_ai(&state.db.pool).await {
        Ok(asking) => {
            for guild_id in asking {
                tell_team(state, guild_id).await;
            }
        }
        Err(error) => tracing::warn!(%error, "an AutoMod change could not be announced"),
    }
}

fn reads_here(rule: &AutomodRule, channel: &Channel) -> bool {
    (channel.kind.has_text_chat() || channel.kind.holds_posts())
        && !rule.exempts(channel.id, channel.parent_id)
        && (!channel.nsfw || rule.trigger_metadata.reads_adult_channels())
}

#[derive(Default)]
pub(super) struct Reading {
    pub triggered: Vec<Triggered>,
    pub held: bool,
    pub waited: bool,
    pub later: Option<Later>,
}

pub(super) struct Later {
    text: GuildText,
    shown: String,
    rules: Vec<AutomodRule>,
}

pub(super) async fn read_before(
    state: &AppState,
    screening: &Screening<'_>,
    asking: Vec<AutomodRule>,
) -> AppResult<Reading> {
    let started = Instant::now();
    let channel = screening.channel;
    let Some(written) = screening.written else {
        return Ok(Reading::default());
    };
    let asking: Vec<AutomodRule> = asking
        .into_iter()
        .filter(|rule| reads_here(rule, channel))
        .collect();
    if asking.is_empty() {
        return Ok(Reading::default());
    }
    let Some(text) = GuildText::of_channel(channel, written) else {
        return Ok(Reading::default());
    };
    if applications::is_bot(&state.db.pool, screening.author).await? {
        return Ok(Reading::default());
    }
    let (first, later): (Vec<AutomodRule>, Vec<AutomodRule>) =
        asking.into_iter().partition(AutomodRule::blocks);
    let mut reading = Reading {
        later: (!later.is_empty()).then(|| Later {
            text: text.clone(),
            shown: screening.content.to_string(),
            rules: later,
        }),
        ..Reading::default()
    };
    if first.is_empty() {
        return Ok(reading);
    }
    let (settings, before) = opened(state, Look::POSTING).await?;
    let first: Vec<AutomodRule> = first
        .into_iter()
        .filter(|rule| before.applies(rule))
        .collect();
    if first.is_empty() {
        return Ok(reading);
    }
    reading.waited = true;
    let verdicts = join_all(first.iter().map(|rule| {
        state.automod_ai.judge(
            &state.engine_watch,
            &settings,
            rule,
            &text,
            Asked {
                purpose: Use::Posting,
                person: screening.author,
                since: started,
            },
        )
    }))
    .await;
    for (rule, verdict) in first.into_iter().zip(verdicts) {
        let Some(rule) = still_wanted(state, &settings, rule).await? else {
            continue;
        };
        match verdict {
            Ok(verdict) if verdict.triggers(&rule) => {
                reading.triggered.push(Triggered::by_ai(rule, verdict));
            }
            Ok(_) | Err(AiSilence::Invalid) => {}
            Err(_) => reading.held |= rule.trigger_metadata.holds_without_answer(),
        }
    }
    Ok(reading)
}

async fn still_wanted(
    state: &AppState,
    settings: &InstanceAiSettings,
    rule: AutomodRule,
) -> AppResult<Option<AutomodRule>> {
    let current = instance::ai_settings(&state.db.pool).await?;
    if !current.same_engine(settings) {
        return Ok(None);
    }
    let engine = state.engine_watch.look(&current, Look::AGAIN).await;
    let after = opening(&current, engine);
    Ok(rules::get(&state.db.pool, rule.guild_id, rule.id)
        .await?
        .filter(|fresh| fresh.updated_at == rule.updated_at && after.applies(fresh)))
}

struct Posted {
    channel_id: ChannelId,
    message_id: MessageId,
    author: UserId,
    content: String,
    shown: String,
    post: Option<ThreadId>,
}

fn speaker_of(message: &Message) -> UserId {
    message
        .app
        .as_ref()
        .and_then(|app| app.launched_by())
        .unwrap_or(message.author_id)
}

impl Later {
    pub fn start(self, state: &AppState, message: &Message, post: Option<ThreadId>) {
        let Some(guild_id) = self.rules.first().map(|rule| rule.guild_id) else {
            return;
        };
        let author = speaker_of(message);
        let Some(turn) = state.automod_ai.line_up(guild_id, author) else {
            for rule in &self.rules {
                state.automod_ai.unread(rule.id);
            }
            return;
        };
        let posted = Posted {
            channel_id: message.channel_id,
            message_id: message.id,
            author,
            content: message.content.clone(),
            shown: self.shown,
            post,
        };
        let state = state.clone();
        tokio::spawn(async move {
            let mut turn = turn;
            let mut deadline = Instant::now() + LINE_PATIENCE;
            let mut rules = VecDeque::from(self.rules);
            while let Some(rule) = rules.front().cloned() {
                let Some(seat) = turn.before(deadline).await else {
                    for rule in &rules {
                        state.automod_ai.unread(rule.id);
                    }
                    return;
                };
                let rule_id = rule.id;
                let step = read_after(&state, rule, &self.text, &posted, &seat).await;
                if let Err(error) = &step {
                    tracing::warn!(%error, rule = %rule_id, "a message could not be reviewed");
                }
                match step {
                    Ok(Review::Recalled) => {}
                    Ok(Review::Gone) => return,
                    Ok(Review::Done) | Err(_) => {
                        rules.pop_front();
                        deadline = Instant::now() + LINE_PATIENCE;
                    }
                }
                if rules.is_empty() {
                    return;
                }
                turn = seat.again();
            }
        });
    }
}

enum Review {
    Done,
    Gone,
    Recalled,
}

struct Standing {
    channel: Channel,
    message: Message,
}

async fn still_there(
    state: &AppState,
    rule: &AutomodRule,
    posted: &Posted,
) -> AppResult<Option<Standing>> {
    let pool = &state.db.pool;
    let Some(message) = messages::get(pool, posted.message_id)
        .await?
        .filter(|message| message.content == posted.content)
    else {
        return Ok(None);
    };
    let Some(channel) = channels::get(pool, posted.channel_id)
        .await?
        .filter(|channel| channel.guild_id == rule.guild_id)
    else {
        return Ok(None);
    };
    Ok(Some(Standing { channel, message }))
}

async fn spared(
    state: &AppState,
    rule: &AutomodRule,
    channel: &Channel,
    author: UserId,
) -> AppResult<bool> {
    let pool = &state.db.pool;
    if !reads_here(rule, channel) {
        return Ok(true);
    }
    if guilds::member_permissions(pool, rule.guild_id, author)
        .await?
        .grants(Permissions::MANAGE_GUILD)
    {
        return Ok(true);
    }
    Ok(rule.exempts_roles(&roles::member_role_ids(pool, rule.guild_id, author).await?))
}

async fn read_after(
    state: &AppState,
    rule: AutomodRule,
    text: &GuildText,
    posted: &Posted,
    seat: &Seat,
) -> AppResult<Review> {
    let (settings, _) = opened(state, Look::PAGE).await?;
    let Some(rule) = still_wanted(state, &settings, rule).await? else {
        return Ok(Review::Done);
    };
    let Some(before) = still_there(state, &rule, posted).await? else {
        return Ok(Review::Gone);
    };
    if spared(state, &rule, &before.channel, posted.author).await? {
        return Ok(Review::Done);
    }
    let asked = Asked {
        purpose: Use::Review(seat),
        person: posted.author,
        since: Instant::now(),
    };
    let verdict = tokio::select! {
        biased;
        () = seat.recalled() => return Ok(Review::Recalled),
        verdict = state
            .automod_ai
            .judge(&state.engine_watch, &settings, &rule, text, asked) => verdict,
    };
    let Ok(verdict) = verdict else {
        return Ok(Review::Done);
    };
    if !verdict.triggers(&rule) {
        return Ok(Review::Done);
    }
    let Some(rule) = still_wanted(state, &settings, rule).await? else {
        return Ok(Review::Done);
    };
    let Some(now) = still_there(state, &rule, posted).await? else {
        return Ok(Review::Gone);
    };
    if spared(state, &rule, &now.channel, posted.author).await? {
        return Ok(Review::Done);
    }
    act(state, rule, verdict, now, posted).await
}

async fn act(
    state: &AppState,
    rule: AutomodRule,
    verdict: Verdict,
    standing: Standing,
    posted: &Posted,
) -> AppResult<Review> {
    let Standing { channel, message } = standing;
    let deletes = rule.deletes();
    let screening = Screening {
        channel: &channel,
        author: posted.author,
        granted: Permissions::empty(),
        content: &posted.shown,
        mentions: 0,
        posted: false,
        spoiler: message.spoiler,
        written: None,
        files: &[],
    };
    if deletes {
        super::messages::erase(state, &channel, &message).await?;
        if let Some(thread_id) = posted.post {
            close_post(state, thread_id).await?;
        }
        Audit::system(channel.guild_id, AuditActionType::AutomodDeleteMessage)
            .target(posted.author)
            .changes(serde_json::json!({
                "rule_id": rule.id,
                "rule_name": rule.name,
                "channel_id": channel.id,
                "message_id": message.id,
                "confidence": verdict.confidence,
            }))
            .record(state)
            .await;
    }
    let entry = Triggered::by_ai(rule, verdict);
    let alert = AutomodAlert {
        deleted: deletes,
        message_id: (!deletes).then_some(message.id),
        ..alert_of(&screening, &entry, false)
    };
    if let Some(log_channel) = entry.rule.alert_channel() {
        if let Err(error) = send_alert(
            state,
            log_channel,
            &screening,
            &alert,
            entry.rule.creator_id,
        )
        .await
        {
            tracing::warn!(%error, rule = %entry.rule.id, "automod alert could not be posted");
        }
    }
    sanction(state, &screening, &entry.rule).await;
    Ok(if deletes { Review::Gone } else { Review::Done })
}

async fn close_post(state: &AppState, thread_id: ThreadId) -> AppResult<()> {
    let answered = threads::get(&state.db.pool, thread_id)
        .await?
        .is_some_and(|thread| thread.message_count > 0);
    let changes = PostChanges {
        name: Some(REMOVED_TITLE),
        tag_ids: None,
        pinned: (!answered).then_some(false),
        locked: (!answered).then_some(true),
        archived: (!answered).then_some(true),
    };
    let now = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    if forums::update_post(&state.db.pool, thread_id, &changes, now).await? {
        super::forums::announce_post_change(state, thread_id).await?;
    }
    Ok(())
}

pub async fn team_view(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildAutomodAi>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    state.throttle(&format!("automod-ai:{}", user.id), READ_LIMIT, MINUTE)?;
    let (_, opened) = opened(&state, Look::PAGE).await?;
    let mut asking = rules::list(&state.db.pool, guild_id).await?;
    asking.retain(|rule| rule.trigger_type.asks_an_ai());
    let ids: Vec<AutomodRuleId> = asking.iter().map(|rule| rule.id).collect();
    let reviewed = rules::false_positives(&state.db.pool, &ids).await?;
    Ok(Json(GuildAutomodAi {
        gate: opened.gate,
        place: opened.place(),
        rules_max: AUTOMOD_AI_RULES_MAX,
        since: state.automod_ai.since(),
        rules: asking
            .iter()
            .map(|rule| {
                let wrong = reviewed.get(&rule.id).copied().unwrap_or_default();
                state.automod_ai.state_of(rule, &opened, wrong)
            })
            .collect(),
    }))
}

pub async fn notice(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildAiNotice>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    state.throttle(&format!("automod-notice:{}", user.id), READ_LIMIT, MINUTE)?;
    let pool = &state.db.pool;
    let mut asking = rules::enabled(pool, guild_id).await?;
    asking.retain(|rule| rule.trigger_type.asks_an_ai());
    let summarized = summaries::settings(pool, guild_id).await?;
    if asking.is_empty() && !summarized.enabled {
        return Ok(Json(GuildAiNotice::default()));
    }
    let (settings, opened) = opened(&state, Look::PAGE).await?;
    let ai = AiStanding::of(&settings, opened.engine.as_ref());
    let waits = ai.pause() == Some(AiPause::AwaitingAdmin);
    asking.retain(|rule| opened.applies(rule) || (waits && settings.automod));
    let mut visible = Vec::new();
    for channel in channels::list_guild(pool, guild_id).await? {
        let granted = roles::channel_permissions(pool, guild_id, channel.id, user.id).await?;
        if granted.is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL)) {
            visible.push(channel);
        }
    }
    let automod_channel_ids: Vec<ChannelId> = visible
        .iter()
        .filter(|channel| asking.iter().any(|rule| reads_here(rule, channel)))
        .map(|channel| channel.id)
        .collect();
    let summaries = visible
        .iter()
        .any(|channel| state_of(ai, &summarized, channel) == SummaryState::Active);
    let concerned = summaries || !automod_channel_ids.is_empty();
    Ok(Json(GuildAiNotice {
        place: opened.place().filter(|_| concerned),
        ai_pause: ai.pause().filter(|_| concerned),
        automod_channel_ids: if waits {
            Vec::new()
        } else {
            automod_channel_ids
        },
        summaries: summaries && !waits,
    }))
}

pub async fn test(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, rule_id)): Path<(u64, u64)>,
    Json(body): Json<TestAutomodRequest>,
) -> AppResult<Json<AutomodTestResult>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let rule = rules::get(&state.db.pool, guild_id, AutomodRuleId::from_u64(rule_id))
        .await?
        .filter(|rule| rule.trigger_type.asks_an_ai())
        .ok_or(AppError::NotFound)?;
    if body.content.chars().count() > CONTENT_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "content: at most {CONTENT_MAX_CHARS} characters"
        )));
    }
    let text = GuildText::typed_by_the_team(&body.content)
        .ok_or_else(|| AppError::BadRequest("content: a text to test is required".into()))?;
    state.throttle(&format!("automod-test:{}", user.id), TEST_LIMIT, MINUTE)?;
    let (settings, opened) = opened(&state, Look::PAGE).await?;
    if opened.gate != AiGate::Open {
        return Err(off());
    }
    let started = Instant::now();
    let outcome = state
        .automod_ai
        .judge(
            &state.engine_watch,
            &settings,
            &rule,
            &text,
            Asked {
                purpose: Use::Trial,
                person: user.id,
                since: started,
            },
        )
        .await;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let min_confidence = rule.trigger_metadata.confidence_floor();
    Ok(Json(match outcome {
        Ok(verdict) => AutomodTestResult {
            silence: None,
            matched: verdict.matched,
            triggers: verdict.triggers(&rule),
            confidence: verdict.confidence,
            min_confidence,
            reason: verdict.reason,
            duration_ms,
        },
        Err(silence) => AutomodTestResult {
            silence: Some(silence),
            matched: false,
            triggers: false,
            confidence: 0,
            min_confidence,
            reason: String::new(),
            duration_ms,
        },
    }))
}

pub async fn review(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<AutomodReviewRequest>,
) -> AppResult<Json<AutomodAlert>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::MANAGE_MESSAGES)?;
    let channel = access.channel;
    let message = channel_message(&state, &channel, message_id).await?;
    let mut shown = vec![message];
    hydrate(&state, &mut shown, user.id).await?;
    let mut message = shown.remove(0);
    let author = speaker_of(&message);
    let mut alert = message
        .automod
        .take()
        .filter(|alert| alert.trigger_type.asks_an_ai())
        .ok_or(AppError::NotFound)?;
    state.throttle(&format!("automod-review:{}", user.id), REVIEW_LIMIT, MINUTE)?;
    let changed = rules::review_alert(&state.db.pool, message.id, body.false_positive).await?;
    alert.false_positive = body.false_positive;
    if changed {
        message.automod = Some(alert.clone());
        let _ = state.events.send(GatewayEvent::channel(
            channel.guild_id,
            channel.id,
            MESSAGE_UPDATE,
            GatewayEvent::payload(&MessageUpdate::new(channel.guild_id, &message)),
        ));
        Audit::new(
            channel.guild_id,
            user.id,
            AuditActionType::AutomodAlertReview,
        )
        .target(author)
        .changes(serde_json::json!({
            "rule_id": alert.rule_id,
            "rule_name": alert.rule_name,
            "message_id": message.id,
            "false_positive": body.false_positive,
        }))
        .record(&state)
        .await;
        tell_team(&state, channel.guild_id).await;
    }
    Ok(Json(*alert))
}
