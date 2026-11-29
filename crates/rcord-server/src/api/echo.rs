use super::admin::{throttle, InstanceAdmin};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use rcord_db::repos::{channels, echo as repo, roles, sessions};
use rcord_proto::echo::{
    hour_buckets, snowflake_floor, snowflake_unix_secs, AfkRecap, AfkRequest, AfkStatus, Changelog,
    ChannelEchoStats, GuildEchoStats, HealthReportPatch, HealthReportSent, HealthReportSettings,
    LoginAlertState, StatsAuthor, StatsChannel, SystemCard, SystemCardAction,
    SystemCardUpdateEvent, UserStats, ECHO_STATS_TOP, ECHO_STATS_WEEK_DAYS, ECHO_STATS_WINDOW_DAYS,
    SYSTEM_CARD_UPDATE,
};
use rcord_proto::ids::{ChannelId, GuildId, MessageId};
use serde::Deserialize;
use std::collections::HashSet;
use std::time::Duration;
use tracing::info;

const AFK_LIMIT: u32 = 10;
const STATS_LIMIT: u32 = 20;
const SCOPE_STATS_LIMIT: u32 = 10;
const RECAP_LIMIT: u32 = 30;
const NOTICE_LIMIT: u32 = 20;
const MINUTE: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/users/@me/afk",
            put(set_afk).delete(clear_afk).get(show_afk),
        )
        .route(
            "/users/@me/afk/mentions",
            get(afk_mentions).delete(forget_afk_mentions),
        )
        .route("/users/@me/stats", get(stats))
        .route("/channels/{channel_id}/echo-stats", get(channel_stats))
        .route("/guilds/{guild_id}/echo-stats", get(guild_stats))
        .route(
            "/system/notices/{message_id}/acknowledge",
            post(acknowledge_notice),
        )
        .route(
            "/system/notices/{message_id}/revoke-session",
            post(revoke_notice_session),
        )
        .route("/system/changelog", get(changelog))
        .route(
            "/admin/health-report",
            get(health_settings).patch(update_health_settings),
        )
        .route("/admin/health-report/send", post(send_health_report))
}

async fn set_afk(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<AfkRequest>,
) -> AppResult<Json<AfkStatus>> {
    state.throttle(&format!("afk:{}", user.id), AFK_LIMIT, MINUTE)?;
    Ok(Json(crate::echo::set_afk(&state, user.id, &body).await?))
}

async fn clear_afk(State(state): State<AppState>, user: AuthUser) -> AppResult<StatusCode> {
    state.throttle(&format!("afk:{}", user.id), AFK_LIMIT, MINUTE)?;
    crate::echo::end_absence(&state, user.id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn show_afk(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Option<AfkStatus>>> {
    let _turn = state.afk.turn().await;
    Ok(Json(state.afk.get(user.id)))
}

async fn afk_mentions(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<AfkRecap>> {
    state.throttle(&format!("afk-recap:{}", user.id), RECAP_LIMIT, MINUTE)?;
    Ok(Json(crate::echo::afk_recap(&state, user.id).await?))
}

async fn forget_afk_mentions(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<StatusCode> {
    state.throttle(&format!("afk-recap:{}", user.id), RECAP_LIMIT, MINUTE)?;
    crate::echo::forget_afk_recap(&state, user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn stats(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<UserStats>> {
    state.throttle(&format!("stats:{}", user.id), STATS_LIMIT, MINUTE)?;
    Ok(Json(crate::echo::user_stats(&state, user.id).await?))
}

fn windows(now: i64) -> (MessageId, MessageId) {
    (
        snowflake_floor(now - ECHO_STATS_WINDOW_DAYS * 86_400),
        snowflake_floor(now - ECHO_STATS_WEEK_DAYS * 86_400),
    )
}

fn authors(tally: Vec<repo::AuthorTally>) -> Vec<StatsAuthor> {
    tally
        .into_iter()
        .map(|author| StatsAuthor {
            user_id: author.user_id,
            name: author.name,
            messages: author.messages,
        })
        .collect()
}

async fn channel_stats(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<ChannelEchoStats>> {
    state.throttle(
        &format!("echo-stats:{}", user.id),
        SCOPE_STATS_LIMIT,
        MINUTE,
    )?;
    let access = super::roles::channel_access(&state, channel_id, user.id).await?;
    if !access.channel.kind.has_text_chat() {
        return Err(AppError::BadRequest(
            "statistics are only kept for channels that hold messages".into(),
        ));
    }
    let pool = &state.db.pool;
    let now = AppState::now_secs() as i64;
    let (floor, week) = windows(now);
    let tally = repo::scope_tally(
        pool,
        &[access.channel.id],
        user.id,
        floor,
        week,
        ECHO_STATS_TOP,
    )
    .await?;
    let (first, pinned) = repo::channel_extremes(pool, access.channel.id).await?;
    Ok(Json(ChannelEchoStats {
        channel_id: access.channel.id,
        guild_id: access.channel.guild_id,
        window_days: ECHO_STATS_WINDOW_DAYS,
        messages: tally.messages,
        messages_week: tally.messages_week,
        authors: tally.authors,
        mine: tally.mine,
        pinned,
        first_message_at: first.map(snowflake_unix_secs),
        top_authors: authors(tally.top_authors),
        hours_utc: hour_buckets(&tally.hours_utc),
        generated_at: now,
    }))
}

async fn guild_stats(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildEchoStats>> {
    state.throttle(
        &format!("echo-stats:{}", user.id),
        SCOPE_STATS_LIMIT,
        MINUTE,
    )?;
    let guild_id = GuildId::from_u64(guild_id);
    super::guilds::require_member(&state, guild_id, user.id).await?;
    let pool = &state.db.pool;
    let visible: HashSet<ChannelId> = roles::visible_channel_ids(pool, guild_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?
        .into_iter()
        .collect();
    let readable: Vec<ChannelId> = channels::list_guild(pool, guild_id)
        .await?
        .into_iter()
        .filter(|channel| channel.kind.has_text_chat() && visible.contains(&channel.id))
        .map(|channel| channel.id)
        .collect();
    let now = AppState::now_secs() as i64;
    let (floor, week) = windows(now);
    let tally = repo::scope_tally(pool, &readable, user.id, floor, week, ECHO_STATS_TOP).await?;
    let guild_name = rcord_db::repos::guilds::get(pool, guild_id)
        .await?
        .map(|guild| guild.name)
        .unwrap_or_default();
    let top_channels = repo::channel_ranking(pool, &readable, floor, ECHO_STATS_TOP)
        .await?
        .into_iter()
        .map(|(channel_id, channel_name, messages)| StatsChannel {
            channel_id,
            guild_id,
            channel_name,
            guild_name: guild_name.clone(),
            messages,
        })
        .collect();
    let (members, new_members_week, joined_at) =
        repo::membership_tally(pool, guild_id, user.id, now - ECHO_STATS_WEEK_DAYS * 86_400)
            .await?;
    Ok(Json(GuildEchoStats {
        guild_id,
        window_days: ECHO_STATS_WINDOW_DAYS,
        members,
        new_members_week,
        joined_at,
        visible_channels: readable.len() as i64,
        messages: tally.messages,
        messages_week: tally.messages_week,
        authors: tally.authors,
        mine: tally.mine,
        top_channels,
        top_authors: authors(tally.top_authors),
        hours_utc: hour_buckets(&tally.hours_utc),
        generated_at: now,
    }))
}

async fn owned_login_card(
    state: &AppState,
    user: &AuthUser,
    message_id: u64,
) -> AppResult<repo::LoginCard> {
    state.throttle(&format!("system-notice:{}", user.id), NOTICE_LIMIT, MINUTE)?;
    let card = repo::login_card(&state.db.pool, MessageId::from_u64(message_id))
        .await?
        .ok_or(AppError::NotFound)?;
    if card.owner != user.id {
        return Err(AppError::Forbidden);
    }
    Ok(card)
}

fn announce_card(state: &AppState, user: &AuthUser, action: &SystemCardAction) {
    let _ = state.events.send(GatewayEvent::user(
        user.id,
        SYSTEM_CARD_UPDATE,
        GatewayEvent::payload(&SystemCardUpdateEvent {
            dm_id: action.dm_id,
            message_id: action.message_id,
            card: action.card.clone(),
        }),
    ));
}

async fn settled(
    state: &AppState,
    user: &AuthUser,
    message_id: u64,
    signed_out: bool,
) -> AppResult<SystemCardAction> {
    let card = repo::login_card(&state.db.pool, MessageId::from_u64(message_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let action = SystemCardAction {
        dm_id: card.dm_id,
        message_id: MessageId::from_u64(message_id),
        card: SystemCard::LoginAlert {
            session_id: card.session_id,
            state: card.state,
        },
        signed_out,
    };
    announce_card(state, user, &action);
    Ok(action)
}

async fn acknowledge_notice(
    State(state): State<AppState>,
    user: AuthUser,
    Path(message_id): Path<u64>,
) -> AppResult<Json<SystemCardAction>> {
    owned_login_card(&state, &user, message_id).await?;
    repo::set_login_state(
        &state.db.pool,
        MessageId::from_u64(message_id),
        &[LoginAlertState::Pending],
        LoginAlertState::Acknowledged,
        AppState::now_secs() as i64,
    )
    .await?;
    Ok(Json(settled(&state, &user, message_id, false).await?))
}

async fn revoke_notice_session(
    State(state): State<AppState>,
    user: AuthUser,
    Path(message_id): Path<u64>,
) -> AppResult<Json<SystemCardAction>> {
    let card = owned_login_card(&state, &user, message_id).await?;
    let revoked = sessions::revoke_by_id(&state.db.pool, user.id, card.session_id).await?;
    repo::set_login_state(
        &state.db.pool,
        MessageId::from_u64(message_id),
        &[LoginAlertState::Pending, LoginAlertState::Acknowledged],
        LoginAlertState::Revoked,
        AppState::now_secs() as i64,
    )
    .await?;
    if revoked {
        super::account::announce_revocation(&state, user.id);
        info!(user_id = %user.id, session_id = %card.session_id, "session revoked from a login alert");
    }
    let signed_out = card.session_id == user.session_id;
    Ok(Json(settled(&state, &user, message_id, signed_out).await?))
}

#[derive(Debug, Default, Deserialize)]
struct ChangelogQuery {
    since: Option<String>,
}

async fn changelog(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(query): Query<ChangelogQuery>,
) -> Json<Changelog> {
    Json(crate::echo::changelog_for(
        &state.server_version,
        query.since.as_deref(),
    ))
}

async fn health_settings(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<HealthReportSettings>> {
    throttle(&state, &admin)?;
    Ok(Json(repo::health_report_settings(&state.db.pool).await?))
}

async fn update_health_settings(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Json(patch): Json<HealthReportPatch>,
) -> AppResult<Json<HealthReportSettings>> {
    throttle(&state, &admin)?;
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "enabled or interval_days is required".into(),
        ));
    }
    let current = repo::health_report_settings(&state.db.pool).await?;
    let next = patch
        .apply_to(&current, AppState::now_secs() as i64)
        .map_err(|issue| AppError::BadRequest(issue.into()))?;
    repo::save_health_report_settings(&state.db.pool, &next).await?;
    info!(admin_id = %admin.id, enabled = next.enabled, interval_days = next.interval_days, "health report settings changed");
    Ok(Json(next))
}

async fn send_health_report(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<HealthReportSent>> {
    throttle(&state, &admin)?;
    state.throttle(&format!("health-report:{}", admin.id), 3, MINUTE)?;
    Ok(Json(crate::health::send_and_announce(&state).await?))
}
