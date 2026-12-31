use super::activity_apps;
use crate::activities::games::{chess, trivia};
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::activities::{
    self, Conclusion, JoinRefusal, Launch, LaunchRefusal, Place, Replace, UpdateRefusal,
};
use crate::gateway::voice_round;
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use rcord_db::repos::{activity_results, dms, friends, message_requests, roles, users};
use rcord_proto::activity::GameError;
use rcord_proto::activity::{
    activity_link, game_result_link, native_catalog, ActiveActivities, ActivityCard,
    ActivityCatalog, ActivityCatalogEntry, ActivityCode, ActivityEnd, ActivityIdentity,
    ActivityLaunch, ActivityRef, ActivityRole, ActivitySession, ActivitySummary, ActivityUser,
    AuthorizeActivityRequest, ExchangeActivityCodeRequest, GameResult, GameResultCard,
    JoinActivityRequest, LaunchActivityRequest, LaunchedActivity, UpdateActivityRequest,
    ACTIVITY_CHANNEL_BUSY, ACTIVITY_CHANNEL_BUSY_CODE, ACTIVITY_CODE_REFUSED,
    ACTIVITY_CODE_REFUSED_CODE, ACTIVITY_FULL, ACTIVITY_FULL_CODE, ACTIVITY_GAME_IN_PROGRESS,
    ACTIVITY_GAME_IN_PROGRESS_CODE, ACTIVITY_LIMIT, ACTIVITY_LIMIT_CODE, ACTIVITY_NOT_IN_VOICE,
    ACTIVITY_NOT_IN_VOICE_CODE, ACTIVITY_PLAYERS_MIN, ACTIVITY_UNAVAILABLE,
    ACTIVITY_UNAVAILABLE_CODE, CHESS_ACTIVITY, GAME_SUMMARY_MAX_BYTES, QUIZ_IMPORT_MAX_BYTES,
    TRIVIA_ACTIVITY, WHITEBOARD_ACTIVITY,
};
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::rest::{ChannelType, CreateMessageRequest};
use rcord_proto::social::CreateDmMessageRequest;
use rcord_proto::{Permissions, ProtoError};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::warn;

const LAUNCH_LIMIT: u32 = 10;
const JOIN_LIMIT: u32 = 40;
const CHANGE_LIMIT: u32 = 60;
const INVITE_LIMIT: u32 = 4;
const CODE_LIMIT: u32 = 12;
const EXCHANGE_FAILURES: u32 = 20;
const RESULT_LIMIT: u32 = 12;
const WINDOW: Duration = Duration::from_secs(60);
const NOT_AN_ACTIVITY_CHANNEL: &str =
    "activities open in text channels, voice channels and conversations";
const SECRET_HAS_NO_ACTIVITY: &str =
    "secret conversations have no activity: its state would cross the server in clear";
const VOICE_ONLY: &str = "this activity only opens in a voice channel";
const OPENS_FROM_ITS_PANEL: &str = "this activity opens from its own panel, not as a session";
const NO_SPECTATORS: &str = "this activity has no spectator seat";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/activities/catalog", get(catalog))
        .route("/activities/active", get(active))
        .route("/activities/results/{result_id}", get(result_card))
        .route("/activities/codes/exchange", post(exchange))
        .route("/channels/{channel_id}/activities", post(launch_channel))
        .route("/dms/{dm_id}/activities", post(launch_dm))
        .route("/activities/{session_id}", get(card).delete(close))
        .route("/activities/{session_id}/join", post(join))
        .route("/activities/{session_id}/leave", post(leave))
        .route("/activities/{session_id}/pgn", get(pgn))
        .route(
            "/activities/{session_id}/quiz",
            put(import_quiz).layer(DefaultBodyLimit::max(QUIZ_IMPORT_MAX_BYTES + 1)),
        )
        .route("/activities/{session_id}/settings", patch(settings))
        .route("/activities/{session_id}/invite", post(invite))
        .route("/activities/{session_id}/authorize", post(authorize))
}

fn refusal(code: i32, message: &str) -> AppError {
    AppError::Proto(ProtoError::new(code, message))
}

fn unavailable() -> AppError {
    AppError::Refused(ProtoError::new(
        ACTIVITY_UNAVAILABLE_CODE,
        ACTIVITY_UNAVAILABLE,
    ))
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

struct Standing {
    place: Place,
    voice: bool,
    moderator: bool,
}

async fn channel_standing(
    state: &AppState,
    channel_id: u64,
    user_id: UserId,
) -> AppResult<Standing> {
    let access = super::roles::channel_access(state, channel_id, user_id).await?;
    let (required, voice) = match access.channel.kind {
        ChannelType::Text => (Permissions::SEND_MESSAGES, false),
        ChannelType::Voice | ChannelType::Stage => (Permissions::CONNECT, true),
        ChannelType::Category | ChannelType::Forum | ChannelType::Media => {
            return Err(AppError::BadRequest(NOT_AN_ACTIVITY_CHANNEL.into()))
        }
    };
    access.require(Permissions::VIEW_CHANNEL | required)?;
    super::moderation::require_participation(state, access.channel.guild_id, user_id).await?;
    if voice && !state.voice.members_of(access.channel.id).contains(&user_id) {
        return Err(refusal(ACTIVITY_NOT_IN_VOICE_CODE, ACTIVITY_NOT_IN_VOICE));
    }
    Ok(Standing {
        place: Place {
            channel_id: access.channel.id,
            guild_id: Some(access.channel.guild_id),
            audience: Arc::from([]),
        },
        voice,
        moderator: access.granted.contains(Permissions::MANAGE_CHANNELS),
    })
}

async fn dm_standing(state: &AppState, dm_id: u64, user_id: UserId) -> AppResult<Standing> {
    let channel = super::dms::writable_channel(state, dm_id, user_id).await?;
    if channel.is_encrypted {
        return Err(AppError::BadRequest(SECRET_HAS_NO_ACTIVITY.into()));
    }
    super::dms::refuse_blocked(state, &channel, user_id).await?;
    super::message_requests::refuse_held(state, channel.id, user_id).await?;
    let audience = dms::recipient_ids(&state.db.pool, channel.id).await?;
    Ok(Standing {
        place: Place {
            channel_id: channel.id,
            guild_id: None,
            audience: Arc::from(audience),
        },
        voice: false,
        moderator: false,
    })
}

async fn standing_in(
    state: &AppState,
    session: &ActivitySession,
    user_id: UserId,
) -> AppResult<Standing> {
    let channel_id = session.channel_id.as_u64();
    match session.guild_id {
        Some(_) => channel_standing(state, channel_id, user_id).await,
        None => dm_standing(state, channel_id, user_id).await,
    }
}

pub(crate) async fn sees(
    state: &AppState,
    channel_id: ChannelId,
    guild_id: Option<rcord_proto::ids::GuildId>,
    user_id: UserId,
) -> bool {
    let pool = &state.db.pool;
    match guild_id {
        Some(guild_id) => roles::channel_permissions(pool, guild_id, channel_id, user_id)
            .await
            .ok()
            .flatten()
            .is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL)),
        None => {
            dms::is_recipient(pool, channel_id, user_id)
                .await
                .unwrap_or(false)
                && !message_requests::is_held(pool, user_id, channel_id)
                    .await
                    .unwrap_or(true)
        }
    }
}

async fn moderates(state: &AppState, session: &ActivitySession, user_id: UserId) -> bool {
    let Some(guild_id) = session.guild_id else {
        return false;
    };
    roles::channel_permissions(&state.db.pool, guild_id, session.channel_id, user_id)
        .await
        .ok()
        .flatten()
        .is_some_and(|granted| {
            granted.contains(Permissions::VIEW_CHANNEL | Permissions::MANAGE_CHANNELS)
        })
}

fn found(state: &AppState, session_id: u64) -> AppResult<ActivitySession> {
    state
        .activities
        .get(Snowflake::from_u64(session_id))
        .ok_or(AppError::NotFound)
}

fn seated(session: &ActivitySession, user_id: UserId) -> Option<ActivityRole> {
    session
        .participants
        .iter()
        .find(|seat| seat.user_id == user_id)
        .map(|seat| seat.role)
}

async fn post_card(
    state: &AppState,
    session: &ActivitySession,
    user_id: UserId,
) -> Option<Snowflake> {
    post_link(
        state,
        session.channel_id,
        session.guild_id,
        user_id,
        activity_link(session.session_id),
    )
    .await
}

async fn post_link(
    state: &AppState,
    channel_id: ChannelId,
    guild_id: Option<GuildId>,
    user_id: UserId,
    content: String,
) -> Option<Snowflake> {
    let channel_id = channel_id.as_u64();
    match guild_id {
        Some(_) => {
            let access = super::roles::channel_access(state, channel_id, user_id)
                .await
                .ok()?;
            let body = CreateMessageRequest {
                content,
                ..CreateMessageRequest::default()
            };
            super::messages::post(state, user_id, access, body, None)
                .await
                .ok()
                .map(|message| message.id)
        }
        None => {
            let caller = Caller {
                id: user_id,
                application_id: None,
            };
            let body = CreateDmMessageRequest {
                content,
                ..CreateDmMessageRequest::default()
            };
            super::dms::deliver(state, &caller, channel_id, body, None)
                .await
                .ok()
                .map(|message| message.id)
        }
    }
}

pub(crate) async fn player_names(state: &AppState, summary: &Value) -> [String; 2] {
    seat_names(state, summary).await.0
}

pub(crate) async fn seat_names(
    state: &AppState,
    summary: &Value,
) -> ([String; 2], Vec<(UserId, String)>) {
    let mut read = Vec::new();
    let seats: Vec<UserId> = summary
        .get("seats")
        .and_then(|seats| serde_json::from_value(seats.clone()).ok())
        .unwrap_or_default();
    let mut names = [String::from("?"), String::from("?")];
    let bot = summary.get("bot").and_then(|bot| {
        let seat = bot
            .get("seat")
            .and_then(Value::as_u64)
            .and_then(|seat| usize::try_from(seat).ok())
            .filter(|seat| *seat < 2)?;
        let label = bot.get("label").and_then(Value::as_str)?;
        Some((seat, label.to_string()))
    });
    for (seat, (name, user_id)) in names.iter_mut().zip(seats).enumerate() {
        if let Some((bot_seat, label)) = &bot {
            if *bot_seat == seat {
                name.clone_from(label);
                continue;
            }
        }
        if let Ok(Some(user)) = users::find_by_id(&state.db.pool, user_id).await {
            read.push((user_id, user.username.clone()));
            *name = user.username;
        }
    }
    (names, read)
}

fn encoded_len(value: &Value) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |encoded| encoded.len())
}

pub async fn record_result(state: AppState, conclusion: Conclusion) {
    let records = super::activity_stats::record_stats(&state, &conclusion).await;
    if !conclusion.announce {
        return;
    }
    let channel_id = conclusion.place.channel_id;
    if state
        .throttle(
            &format!("activity-result:{channel_id}"),
            RESULT_LIMIT,
            WINDOW,
        )
        .is_err()
    {
        warn!(%channel_id, "game result skipped: too many results in this channel");
        return;
    }
    let mut summary = conclusion.summary;
    if let (Some(records), Some(object)) = (records, summary.as_object_mut()) {
        object.insert("records".into(), records);
    }
    if conclusion.activity_id == CHESS_ACTIVITY {
        let names = player_names(&state, &summary).await;
        if let (Some(pgn), Some(object)) =
            (chess::export(&summary, &names), summary.as_object_mut())
        {
            object.insert("pgn".into(), Value::String(pgn));
        }
    }
    if encoded_len(&summary) > GAME_SUMMARY_MAX_BYTES {
        if let Some(object) = summary.as_object_mut() {
            object.remove("pgn");
            object.remove("record");
            object.remove("notebook");
            object.remove("records");
        }
    }
    let result = GameResult {
        result_id: state.next_id().await,
        session_id: conclusion.session_id,
        activity_id: conclusion.activity_id,
        channel_id: conclusion.place.channel_id,
        guild_id: conclusion.place.guild_id,
        summary,
        created_at: now_secs(),
    };
    if let Err(error) = activity_results::insert(&state.db.pool, &result).await {
        warn!(%error, session_id = %result.session_id, "game result not recorded");
        return;
    }
    let posted = post_link(
        &state,
        result.channel_id,
        result.guild_id,
        conclusion.host_id,
        game_result_link(result.result_id),
    )
    .await;
    if posted.is_none() {
        warn!(result_id = %result.result_id, "game result card not posted");
    }
}

pub async fn result_card(
    State(state): State<AppState>,
    user: AuthUser,
    Path(result_id): Path<u64>,
) -> AppResult<Json<GameResultCard>> {
    let Some(result) =
        activity_results::get(&state.db.pool, Snowflake::from_u64(result_id)).await?
    else {
        return Ok(Json(GameResultCard::default()));
    };
    if !sees(&state, result.channel_id, result.guild_id, user.id).await {
        return Ok(Json(GameResultCard::default()));
    }
    let live = state.activities.get(result.session_id).is_some();
    Ok(Json(GameResultCard {
        result: Some(result),
        live,
    }))
}

pub async fn pgn(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
) -> AppResult<Json<Value>> {
    let session = found(&state, session_id)?;
    if session.activity_id != CHESS_ACTIVITY {
        return Err(AppError::NotFound);
    }
    let allowed = seated(&session, user.id).is_some()
        || sees(&state, session.channel_id, session.guild_id, user.id).await;
    if !allowed {
        return Err(AppError::NotFound);
    }
    let summary = state
        .activities
        .game_summary(session.session_id, Instant::now())
        .ok_or(AppError::NotFound)?;
    let names = player_names(&state, &summary).await;
    let text = chess::export(&summary, &names).ok_or(AppError::NotFound)?;
    Ok(Json(json!({ "pgn": text })))
}

async fn entry_of(state: &AppState, activity_id: &str) -> AppResult<ActivityCatalogEntry> {
    match ActivityRef::parse(activity_id).ok_or_else(unavailable)? {
        ActivityRef::Native(_) => native_catalog()
            .into_iter()
            .find(|entry| entry.activity_id == activity_id)
            .ok_or_else(unavailable),
        ActivityRef::App(application_id) => {
            let (record, entry) = activity_apps::mountable(state, application_id)
                .await?
                .ok_or_else(unavailable)?;
            activity_apps::catalog_entry(state, &record, entry).await
        }
    }
}

pub async fn catalog(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<ActivityCatalog>> {
    let mut activities = native_catalog();
    activities.extend(activity_apps::catalog_entries(&state).await?);
    Ok(Json(ActivityCatalog { activities }))
}

pub async fn active(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<ActiveActivities>> {
    let sessions = state.activities.sessions_of(user.id);
    let mut visible: HashMap<ChannelId, bool> = HashMap::new();
    let mut channels: Vec<ActivitySummary> = Vec::new();
    for summary in state.activities.summaries(|_| true) {
        let seen = match visible.get(&summary.channel_id) {
            Some(seen) => *seen,
            None => {
                let seen = sees(&state, summary.channel_id, summary.guild_id, user.id).await;
                visible.insert(summary.channel_id, seen);
                seen
            }
        };
        if seen {
            channels.push(summary);
        }
    }
    let games = state.activities.game_states_of(user.id, Instant::now());
    Ok(Json(ActiveActivities {
        sessions,
        channels,
        games,
    }))
}

async fn launch(
    state: &AppState,
    standing: Standing,
    user_id: UserId,
    body: LaunchActivityRequest,
) -> AppResult<Json<LaunchedActivity>> {
    let entry = entry_of(state, &body.activity_id).await?;
    if entry.launch == ActivityLaunch::Panel {
        return Err(AppError::BadRequest(OPENS_FROM_ITS_PANEL.into()));
    }
    if entry.voice_only && !standing.voice {
        return Err(AppError::BadRequest(VOICE_ONLY.into()));
    }
    state.throttle(&format!("activity-launch:{user_id}"), LAUNCH_LIMIT, WINDOW)?;
    let replace = match (body.replace, standing.moderator) {
        (false, _) => Replace::No,
        (true, true) => Replace::Any,
        (true, false) => Replace::IfHost(user_id),
    };
    let session_id = state.next_id().await;
    let effects = state
        .activities
        .launch(Launch {
            session_id,
            activity_id: entry.activity_id.clone(),
            name: entry.name.clone(),
            place: standing.place,
            host_id: user_id,
            max_players: body.max_players.unwrap_or(entry.max_players),
            ceiling: entry.max_players.max(ACTIVITY_PLAYERS_MIN),
            settings: body
                .settings
                .unwrap_or_else(|| Value::Object(serde_json::Map::new())),
            voice: standing.voice,
            single: entry.single_per_channel,
            spectators: entry.spectators,
            replace,
            now_secs: now_secs(),
        })
        .map_err(|refused| match refused {
            LaunchRefusal::Busy => refusal(ACTIVITY_CHANNEL_BUSY_CODE, ACTIVITY_CHANNEL_BUSY),
            LaunchRefusal::TooMany => refusal(ACTIVITY_LIMIT_CODE, ACTIVITY_LIMIT),
            LaunchRefusal::Invalid => {
                AppError::BadRequest("activity settings are a small json object".into())
            }
        })?;
    voice_round::look(state);
    activities::publish(state, effects);
    let session = state.activities.get(session_id).ok_or(AppError::NotFound)?;
    let message_id = post_card(state, &session, user_id).await;
    Ok(Json(LaunchedActivity {
        session,
        message_id,
    }))
}

pub async fn launch_channel(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<LaunchActivityRequest>,
) -> AppResult<Json<LaunchedActivity>> {
    let standing = channel_standing(&state, channel_id, user.id).await?;
    launch(&state, standing, user.id, body).await
}

pub async fn launch_dm(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
    Json(body): Json<LaunchActivityRequest>,
) -> AppResult<Json<LaunchedActivity>> {
    let standing = dm_standing(&state, dm_id, user.id).await?;
    launch(&state, standing, user.id, body).await
}

pub async fn card(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
) -> AppResult<Json<ActivityCard>> {
    let Some(session) = state.activities.get(Snowflake::from_u64(session_id)) else {
        return Ok(Json(ActivityCard::default()));
    };
    if !sees(&state, session.channel_id, session.guild_id, user.id).await {
        return Ok(Json(ActivityCard::default()));
    }
    Ok(Json(ActivityCard {
        joined: seated(&session, user.id).is_some(),
        session: Some(session.summary()),
    }))
}

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
    Json(body): Json<JoinActivityRequest>,
) -> AppResult<Json<ActivitySession>> {
    let session = found(&state, session_id)?;
    let standing = standing_in(&state, &session, user.id).await?;
    let fresh = seated(&session, user.id).is_none();
    if fresh
        && session.host_id != user.id
        && friends::blocked_between(&state.db.pool, session.host_id, user.id).await?
    {
        return Err(AppError::Forbidden);
    }
    state.throttle(&format!("activity-join:{}", user.id), JOIN_LIMIT, WINDOW)?;
    let effects = state
        .activities
        .join(
            session.session_id,
            user.id,
            body.role,
            body.ready,
            now_secs(),
        )
        .map_err(|refused| match refused {
            JoinRefusal::Unknown => AppError::NotFound,
            JoinRefusal::Full => refusal(ACTIVITY_FULL_CODE, ACTIVITY_FULL),
            JoinRefusal::TooMany => refusal(ACTIVITY_LIMIT_CODE, ACTIVITY_LIMIT),
            JoinRefusal::NoSpectators => AppError::BadRequest(NO_SPECTATORS.into()),
            JoinRefusal::InGame => {
                refusal(ACTIVITY_GAME_IN_PROGRESS_CODE, ACTIVITY_GAME_IN_PROGRESS)
            }
        })?;
    voice_round::look(&state);
    activities::publish(&state, effects);
    if session.activity_id == WHITEBOARD_ACTIVITY {
        super::whiteboard::reseat(
            &state,
            standing.place.channel_id,
            standing.place.guild_id,
            user.id,
        )
        .await;
    }
    found(&state, session_id).map(Json)
}

pub async fn leave(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
) -> AppResult<&'static str> {
    let session = state.activities.get(Snowflake::from_u64(session_id));
    let effects = state
        .activities
        .leave(Snowflake::from_u64(session_id), user.id);
    activities::publish(&state, effects);
    if let Some(session) = session.filter(|session| session.activity_id == WHITEBOARD_ACTIVITY) {
        super::whiteboard::reseat(&state, session.channel_id, session.guild_id, user.id).await;
    }
    Ok("ok")
}

pub async fn import_quiz(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
    body: Bytes,
) -> AppResult<Json<Value>> {
    let session = found(&state, session_id)?;
    let visible = seated(&session, user.id).is_some()
        || sees(&state, session.channel_id, session.guild_id, user.id).await;
    if session.activity_id != TRIVIA_ACTIVITY || !visible {
        return Err(AppError::NotFound);
    }
    if session.host_id != user.id {
        return Err(AppError::Forbidden);
    }
    state.throttle(
        &format!("activity-change:{}", user.id),
        CHANGE_LIMIT,
        WINDOW,
    )?;
    if body.len() > QUIZ_IMPORT_MAX_BYTES {
        return Err(AppError::BadRequest("too_large".into()));
    }
    let text = std::str::from_utf8(&body).map_err(|_| AppError::BadRequest("utf8".into()))?;
    let quiz = trivia::parse_import(text).map_err(|problem| {
        AppError::BadRequest(match problem.question {
            Some(number) => format!("{}@{number}", problem.code),
            None => problem.code.to_string(),
        })
    })?;
    let effects = state
        .activities
        .import(session.session_id, user.id, text, Instant::now())
        .ok_or(AppError::NotFound)?
        .map_err(|error| match error {
            GameError::NotHost | GameError::NotAPlayer => AppError::Forbidden,
            GameError::WrongPhase => {
                refusal(ACTIVITY_GAME_IN_PROGRESS_CODE, ACTIVITY_GAME_IN_PROGRESS)
            }
            _ => AppError::BadRequest("schema".into()),
        })?;
    activities::publish(&state, effects);
    Ok(Json(
        json!({ "title": quiz.title, "count": quiz.questions.len() }),
    ))
}

pub async fn settings(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
    Json(body): Json<UpdateActivityRequest>,
) -> AppResult<Json<ActivitySession>> {
    let session = found(&state, session_id)?;
    let moderator = moderates(&state, &session, user.id).await;
    if session.host_id != user.id && !moderator {
        return Err(
            if seated(&session, user.id).is_some()
                || sees(&state, session.channel_id, session.guild_id, user.id).await
            {
                AppError::Forbidden
            } else {
                AppError::NotFound
            },
        );
    }
    state.throttle(
        &format!("activity-change:{}", user.id),
        CHANGE_LIMIT,
        WINDOW,
    )?;
    let effects = state
        .activities
        .update(session.session_id, user.id, moderator, &body)
        .map_err(|refused| match refused {
            UpdateRefusal::Unknown => AppError::NotFound,
            UpdateRefusal::NotHost => AppError::Forbidden,
            UpdateRefusal::Invalid => AppError::BadRequest(
                "settings, max_players, state or host_id must hold a valid value".into(),
            ),
            UpdateRefusal::InGame => {
                refusal(ACTIVITY_GAME_IN_PROGRESS_CODE, ACTIVITY_GAME_IN_PROGRESS)
            }
        })?;
    activities::publish(&state, effects);
    found(&state, session_id).map(Json)
}

pub async fn close(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
) -> AppResult<&'static str> {
    let session = found(&state, session_id)?;
    if session.host_id != user.id && !moderates(&state, &session, user.id).await {
        return Err(
            if seated(&session, user.id).is_some()
                || sees(&state, session.channel_id, session.guild_id, user.id).await
            {
                AppError::Forbidden
            } else {
                AppError::NotFound
            },
        );
    }
    let effects = state
        .activities
        .close(session.session_id, ActivityEnd::Closed);
    activities::publish(&state, effects);
    Ok("ok")
}

pub async fn invite(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
) -> AppResult<Json<LaunchedActivity>> {
    let session = found(&state, session_id)?;
    if seated(&session, user.id).is_none() {
        return Err(AppError::Forbidden);
    }
    standing_in(&state, &session, user.id).await?;
    state.throttle(
        &format!("activity-invite:{}", user.id),
        INVITE_LIMIT,
        WINDOW,
    )?;
    let message_id = post_card(&state, &session, user.id).await;
    if message_id.is_none() {
        return Err(AppError::Forbidden);
    }
    Ok(Json(LaunchedActivity {
        session,
        message_id,
    }))
}

pub async fn authorize(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
    body: Option<Json<AuthorizeActivityRequest>>,
) -> AppResult<Json<ActivityCode>> {
    let session = found(&state, session_id)?;
    if seated(&session, user.id).is_none() {
        return Err(AppError::Forbidden);
    }
    let Some(ActivityRef::App(application_id)) = ActivityRef::parse(&session.activity_id) else {
        return Err(unavailable());
    };
    let (record, entry) = activity_apps::mountable(&state, application_id)
        .await?
        .ok_or_else(unavailable)?;
    if let Some(shown) = body.and_then(|Json(body)| body.shown) {
        if shown.name != record.name || shown.entry_url != entry.url {
            return Err(super::guide::settings_changed());
        }
    }
    state.throttle(&format!("activity-code:{}", user.id), CODE_LIMIT, WINDOW)?;
    Ok(Json(state.activity_apps.issue(
        user.id,
        application_id,
        session.session_id,
        Instant::now(),
    )))
}

pub async fn exchange(
    State(state): State<AppState>,
    caller: Caller,
    Json(body): Json<ExchangeActivityCodeRequest>,
) -> AppResult<Json<ActivityIdentity>> {
    let application_id = caller.application_id.ok_or(AppError::Forbidden)?;
    let failures = format!("activity-exchange-failed:{application_id}");
    let refused = || refusal(ACTIVITY_CODE_REFUSED_CODE, ACTIVITY_CODE_REFUSED);
    let Some(issued) = state
        .activity_apps
        .redeem(body.code.trim(), application_id, Instant::now())
    else {
        state.throttle(&failures, EXCHANGE_FAILURES, WINDOW)?;
        return Err(refused());
    };
    let session = state
        .activities
        .get(issued.session_id)
        .filter(|session| session.activity_id == ActivityRef::app(application_id))
        .ok_or_else(refused)?;
    let role = seated(&session, issued.user_id).ok_or_else(refused)?;
    let user = users::find_by_id(&state.db.pool, issued.user_id)
        .await?
        .ok_or_else(refused)?;
    Ok(Json(ActivityIdentity {
        user: ActivityUser::from(&user),
        session_id: session.session_id,
        activity_id: session.activity_id.clone(),
        channel_id: session.channel_id,
        guild_id: session.guild_id,
        role,
        host: session.host_id == issued.user_id,
        issued_at: now_secs(),
    }))
}
