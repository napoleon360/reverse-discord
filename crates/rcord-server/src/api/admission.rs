use super::arrivals::{self, Watch};
use super::audit::Audit;
use super::guilds::{known_user, require_member, require_permission};
use super::moderation::{check_restriction, restriction};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use crate::system::{inline, notify, Notice};
use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rcord_db::repos::admission::{self, Entry, NewApplication, Submission, Verdict};
use rcord_db::repos::{discovery, friends, guilds, invites, moderation, screening};
use rcord_proto::admission::{
    several_lines, validated_answers, validated_questions, ApplicationForm, ApplicationSource,
    ApplicationStatus, ApplyRequest, ContactApplicantRequest, GuildAdmission,
    GuildApplicationsEvent, MemberApplicationPage, MemberApplicationQuery, OwnApplication,
    RejectApplicationRequest, UpdateAdmissionRequest, APPLICANT_UNAVAILABLE,
    APPLICANT_UNAVAILABLE_CODE, APPLICATIONS_FULL, APPLICATIONS_FULL_CODE, APPLICATIONS_PAGE_MAX,
    APPLICATION_CONTACT_MAX_CHARS, APPLICATION_COOLDOWN, APPLICATION_COOLDOWN_CODE,
    APPLICATION_KEEP_DAYS, APPLICATION_NOTE_MAX_CHARS, APPLICATION_SETTLED,
    APPLICATION_SETTLED_CODE, APPLICATION_WAIT_DAYS, GUILD_APPLICATIONS_UPDATE,
    MEMBER_APPLICATION_UPDATE,
};
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::Guild;
use rcord_proto::social::RelationshipKind;
use rcord_proto::{Permissions, ProtoError};
use std::collections::BTreeSet;
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);
const SETTINGS_LIMIT: u32 = 20;
const READ_LIMIT: u32 = 60;
const APPLY_LIMIT: u32 = 10;
const DECIDE_LIMIT: u32 = 60;
const CONTACT_LIMIT: u32 = 20;
const ALREADY_MEMBER: &str = "you are already a member of this server";
const NOT_REVIEWED: &str = "this server does not review applications: join it";
const BLOCKED_BY_YOU: &str = "you blocked this person: unblock them before writing";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/admission", get(show).put(update))
        .route(
            "/invites/{code}/application",
            get(invite_form).post(apply_by_invite),
        )
        .route(
            "/guilds/{guild_id}/discover-application",
            get(discover_form).post(apply_from_discover),
        )
        .route("/users/@me/guild-applications", get(own))
        .route(
            "/users/@me/guild-applications/{application_id}",
            delete(withdraw),
        )
        .route("/guilds/{guild_id}/member-applications", get(list))
        .route(
            "/guilds/{guild_id}/member-applications/pending",
            get(waiting),
        )
        .route(
            "/guilds/{guild_id}/member-applications/{application_id}/approve",
            post(approve),
        )
        .route(
            "/guilds/{guild_id}/member-applications/{application_id}/reject",
            post(reject),
        )
        .route(
            "/guilds/{guild_id}/member-applications/{application_id}/contact",
            post(contact),
        )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn refused(code: i32, reason: &str) -> AppError {
    AppError::Refused(ProtoError::new(code, reason))
}

async fn require_reviewer(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<()> {
    require_member(state, guild_id, user_id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user_id).await?;
    if !granted.grants(Permissions::KICK_MEMBERS) && !granted.grants(Permissions::MANAGE_GUILD) {
        return Err(AppError::Forbidden);
    }
    let restriction = restriction(state, guild_id, user_id, granted).await?;
    check_restriction(restriction, Permissions::KICK_MEMBERS)
}

async fn tell_reviewers_now(state: &AppState, guild_id: GuildId) -> AppResult<()> {
    let pool = &state.db.pool;
    let mut reviewers: BTreeSet<UserId> =
        guilds::members_with(pool, guild_id, Permissions::KICK_MEMBERS)
            .await?
            .into_iter()
            .collect();
    reviewers.extend(guilds::members_with(pool, guild_id, Permissions::MANAGE_GUILD).await?);
    let reviewers: Vec<UserId> = reviewers.into_iter().collect();
    let payload = GatewayEvent::payload(&GuildApplicationsEvent {
        guild_id,
        pending: admission::pending_count(pool, guild_id, now()).await?,
    });
    for event in GatewayEvent::users(&reviewers, GUILD_APPLICATIONS_UPDATE, &payload) {
        let _ = state.events.send(event);
    }
    Ok(())
}

async fn tell_reviewers(state: &AppState, guild_id: GuildId) {
    if let Err(error) = tell_reviewers_now(state, guild_id).await {
        tracing::warn!(%error, %guild_id, "reviewers could not be told about applications");
    }
}

pub(super) async fn applicant_gone(state: &AppState, guild_ids: &[GuildId]) {
    for guild_id in guild_ids {
        tell_reviewers(state, *guild_id).await;
    }
}

fn tell_applicant(state: &AppState, user_id: UserId, application: &OwnApplication) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        MEMBER_APPLICATION_UPDATE,
        GatewayEvent::payload(&application.clone().without_answers()),
    ));
}

async fn latest_own(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<Option<OwnApplication>> {
    Ok(
        admission::own(&state.db.pool, user_id, Some(guild_id), now())
            .await?
            .into_iter()
            .next(),
    )
}

async fn announce_change(state: &AppState, guild_id: GuildId, user_id: UserId) {
    match latest_own(state, guild_id, user_id).await {
        Ok(Some(own)) => tell_applicant(state, user_id, &own),
        Ok(None) => {}
        Err(error) => tracing::warn!(%error, %guild_id, "an application change was not announced"),
    }
    tell_reviewers(state, guild_id).await;
}

pub(super) async fn settled_by_entry(state: &AppState, guild_id: GuildId, user_id: UserId) {
    match latest_own(state, guild_id, user_id).await {
        Ok(Some(own)) => {
            tell_applicant(state, user_id, &own);
            tell_reviewers(state, guild_id).await;
        }
        Ok(None) => {}
        Err(error) => tracing::warn!(%error, %guild_id, "an application change was not announced"),
    }
}

pub(super) async fn refused_by_ban(state: &AppState, guild: &Guild, user_id: UserId) {
    announce_change(state, guild.id, user_id).await;
    notify(
        state,
        user_id,
        Notice::ApplicationRefused {
            guild: guild.name.clone(),
        },
    );
}

async fn settings_view(state: &AppState, guild_id: GuildId) -> AppResult<Json<GuildAdmission>> {
    let pool = &state.db.pool;
    let stored = admission::settings(pool, guild_id).await?;
    Ok(Json(GuildAdmission {
        guild_id,
        applications: stored.applications,
        rules: screening::get(pool, guild_id).await?.enabled,
        questions: stored.questions,
        pending: admission::pending_count(pool, guild_id, now()).await?,
        updated_at: stored.updated_at,
    }))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildAdmission>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    settings_view(&state, guild_id).await
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateAdmissionRequest>,
) -> AppResult<Json<GuildAdmission>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let request = UpdateAdmissionRequest {
        applications: body.applications,
        questions: validated_questions(&body.questions).map_err(AppError::BadRequest)?,
    };
    state.throttle(&format!("admission:{}", user.id), SETTINGS_LIMIT, MINUTE)?;
    let before = admission::settings(&state.db.pool, guild_id).await?;
    let saved = admission::save(&state.db.pool, guild_id, &request, now()).await?;
    if (before.applications, &before.questions) != (saved.applications, &saved.questions) {
        Audit::new(guild_id, user.id, AuditActionType::AdmissionUpdate)
            .changes(serde_json::json!({
                "applications": saved.applications,
                "questions": saved.questions.len(),
            }))
            .record(&state)
            .await;
        tell_reviewers(&state, guild_id).await;
    }
    settings_view(&state, guild_id).await
}

struct Doorway {
    guild: Guild,
    source: ApplicationSource,
    code: Option<String>,
}

async fn by_invite(state: &AppState, code: &str, user_id: UserId) -> AppResult<Doorway> {
    if !super::invites::well_formed_code(code) {
        return Err(AppError::NotFound);
    }
    let door = invites::resolve(&state.db.pool, code)
        .await?
        .ok_or(AppError::NotFound)?;
    if moderation::is_banned(&state.db.pool, door.guild_id, user_id).await? {
        return Err(AppError::Forbidden);
    }
    let waiting = admission::waiting_of(&state.db.pool, door.guild_id, user_id).await?;
    if !door.usable && waiting.is_none() {
        return Err(AppError::NotFound);
    }
    Ok(Doorway {
        guild: guilds::get(&state.db.pool, door.guild_id)
            .await?
            .ok_or(AppError::NotFound)?,
        source: if door.is_vanity() {
            ApplicationSource::Vanity
        } else {
            ApplicationSource::Invite
        },
        code: Some(door.code),
    })
}

async fn by_discover(state: &AppState, guild_id: u64, user_id: UserId) -> AppResult<Doorway> {
    let guild_id = GuildId::from_u64(guild_id);
    if !discovery::is_listed(&state.db.pool, guild_id).await? {
        return Err(super::discovery::not_public());
    }
    if moderation::is_banned(&state.db.pool, guild_id, user_id).await? {
        return Err(AppError::Forbidden);
    }
    Ok(Doorway {
        guild: guilds::get(&state.db.pool, guild_id)
            .await?
            .ok_or(AppError::NotFound)?,
        source: ApplicationSource::Discovery,
        code: None,
    })
}

async fn form(
    state: &AppState,
    doorway: Doorway,
    user_id: UserId,
) -> AppResult<Json<ApplicationForm>> {
    let stored = admission::settings(&state.db.pool, doorway.guild.id).await?;
    Ok(Json(ApplicationForm {
        guild_id: doorway.guild.id,
        guild_name: doorway.guild.name,
        guild_icon_url: doorway.guild.icon_url,
        applications: stored.applications,
        questions: if stored.applications {
            stored.questions
        } else {
            Vec::new()
        },
        paused: super::raid::invites_paused(state, doorway.guild.id).await?,
        wait_days: APPLICATION_WAIT_DAYS,
        keep_days: APPLICATION_KEEP_DAYS,
        own: latest_own(state, doorway.guild.id, user_id).await?,
    }))
}

fn throttle_reading(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("application-read:{user_id}"), READ_LIMIT, MINUTE)
}

async fn apply(
    state: &AppState,
    doorway: Doorway,
    user_id: UserId,
    body: &ApplyRequest,
) -> AppResult<Json<OwnApplication>> {
    let guild_id = doorway.guild.id;
    super::raid::require_open(state, guild_id).await?;
    let stored = admission::settings(&state.db.pool, guild_id).await?;
    let answers = if stored.applications {
        validated_answers(&stored.questions, &body.answers).map_err(AppError::BadRequest)?
    } else {
        Vec::new()
    };
    let outcome = admission::submit(
        &state.db.pool,
        &NewApplication {
            id: state.next_id().await,
            guild_id,
            user_id,
            source: doorway.source,
            code: doorway.code.as_deref(),
            answers: &answers,
            now: now(),
        },
    )
    .await?;
    match outcome {
        Submission::Sent => announce_change(state, guild_id, user_id).await,
        Submission::Waiting => {}
        Submission::Member => return Err(AppError::BadRequest(ALREADY_MEMBER.into())),
        Submission::NotRequired => return Err(AppError::BadRequest(NOT_REVIEWED.into())),
        Submission::Cooldown(at) => {
            return Err(refused(
                APPLICATION_COOLDOWN_CODE,
                &format!("{APPLICATION_COOLDOWN} {at}"),
            ))
        }
        Submission::Full | Submission::TooMany => {
            return Err(refused(APPLICATIONS_FULL_CODE, APPLICATIONS_FULL))
        }
        Submission::DoorClosed => return Err(AppError::NotFound),
    }
    latest_own(state, guild_id, user_id)
        .await?
        .map(Json)
        .ok_or(AppError::NotFound)
}

pub async fn invite_form(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
) -> AppResult<Json<ApplicationForm>> {
    throttle_reading(&state, user.id)?;
    let doorway = by_invite(&state, &code, user.id).await?;
    form(&state, doorway, user.id).await
}

pub async fn apply_by_invite(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
    Json(body): Json<ApplyRequest>,
) -> AppResult<Json<OwnApplication>> {
    state.throttle(&format!("application:{}", user.id), APPLY_LIMIT, HOUR)?;
    let doorway = by_invite(&state, &code, user.id).await?;
    apply(&state, doorway, user.id, &body).await
}

pub async fn discover_form(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<ApplicationForm>> {
    throttle_reading(&state, user.id)?;
    let doorway = by_discover(&state, guild_id, user.id).await?;
    form(&state, doorway, user.id).await
}

pub async fn apply_from_discover(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<ApplyRequest>,
) -> AppResult<Json<OwnApplication>> {
    state.throttle(&format!("application:{}", user.id), APPLY_LIMIT, HOUR)?;
    let doorway = by_discover(&state, guild_id, user.id).await?;
    apply(&state, doorway, user.id, &body).await
}

pub async fn own(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<OwnApplication>>> {
    throttle_reading(&state, user.id)?;
    Ok(Json(
        admission::own(&state.db.pool, user.id, None, now()).await?,
    ))
}

pub async fn withdraw(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<&'static str> {
    state.throttle(
        &format!("application-withdraw:{}", user.id),
        READ_LIMIT,
        MINUTE,
    )?;
    let id = Snowflake::from_u64(application_id);
    let Some(guild_id) = admission::withdraw(&state.db.pool, user.id, id, now()).await? else {
        return Err(refused(APPLICATION_SETTLED_CODE, APPLICATION_SETTLED));
    };
    announce_change(&state, guild_id, user.id).await;
    Ok("ok")
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Query(query): Query<MemberApplicationQuery>,
) -> AppResult<Json<MemberApplicationPage>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_reviewer(&state, guild_id, user.id).await?;
    state.throttle(&format!("applications:{}", user.id), READ_LIMIT, MINUTE)?;
    let status = query
        .status
        .as_deref()
        .map(|raw| {
            ApplicationStatus::parse(raw)
                .ok_or_else(|| AppError::BadRequest("unknown application status".into()))
        })
        .transpose()?;
    let pool = &state.db.pool;
    let applications = admission::list(pool, guild_id, status, query.before, now()).await?;
    let next_before = (i64::try_from(applications.len()).unwrap_or(i64::MAX)
        >= APPLICATIONS_PAGE_MAX)
        .then(|| applications.last().map(|last| last.id))
        .flatten();
    Ok(Json(MemberApplicationPage {
        applications,
        pending: admission::pending_count(pool, guild_id, now()).await?,
        next_before,
    }))
}

pub async fn waiting(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildApplicationsEvent>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_reviewer(&state, guild_id, user.id).await?;
    state.throttle(
        &format!("applications-pending:{}", user.id),
        READ_LIMIT,
        MINUTE,
    )?;
    Ok(Json(GuildApplicationsEvent {
        guild_id,
        pending: admission::pending_count(&state.db.pool, guild_id, now()).await?,
    }))
}

fn decided(verdict: Verdict) -> AppResult<UserId> {
    match verdict {
        Verdict::Approved(user_id)
        | Verdict::Rejected(user_id)
        | Verdict::AlreadyMember(user_id) => Ok(user_id),
        Verdict::Settled => Err(refused(APPLICATION_SETTLED_CODE, APPLICATION_SETTLED)),
        Verdict::Unknown => Err(AppError::NotFound),
        Verdict::Unavailable => Err(refused(APPLICANT_UNAVAILABLE_CODE, APPLICANT_UNAVAILABLE)),
    }
}

fn throttle_decision(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("application-decide:{user_id}"),
        DECIDE_LIMIT,
        MINUTE,
    )
}

pub async fn approve(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, application_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_reviewer(&state, guild_id, user.id).await?;
    super::raid::require_open(&state, guild_id).await?;
    throttle_decision(&state, user.id)?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let id = Snowflake::from_u64(application_id);
    let verdict = admission::approve(&state.db.pool, guild_id, id, user.id, now()).await?;
    let applicant = decided(verdict)?;
    Audit::new(guild_id, user.id, AuditActionType::ApplicationApprove)
        .target(applicant)
        .record(&state)
        .await;
    let entry = if verdict == Verdict::Approved(applicant) {
        Entry::Joined
    } else {
        Entry::Already
    };
    let member = known_user(&state, applicant).await?;
    if !arrivals::enter(&state, &guild, member, entry, Watch::Vetted).await? {
        announce_change(&state, guild_id, applicant).await;
    }
    notify(
        &state,
        applicant,
        Notice::ApplicationAccepted { guild: guild.name },
    );
    Ok("ok")
}

pub async fn reject(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, application_id)): Path<(u64, u64)>,
    Json(body): Json<RejectApplicationRequest>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_reviewer(&state, guild_id, user.id).await?;
    let note = several_lines(&body.reason, "reason", APPLICATION_NOTE_MAX_CHARS)
        .map_err(AppError::BadRequest)?;
    throttle_decision(&state, user.id)?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let id = Snowflake::from_u64(application_id);
    let applicant =
        decided(admission::reject(&state.db.pool, guild_id, id, user.id, &note, now()).await?)?;
    Audit::new(guild_id, user.id, AuditActionType::ApplicationReject)
        .target(applicant)
        .record(&state)
        .await;
    announce_change(&state, guild_id, applicant).await;
    notify(
        &state,
        applicant,
        Notice::ApplicationRefused { guild: guild.name },
    );
    Ok("ok")
}

async fn deliver(
    state: &AppState,
    guild_id: GuildId,
    id: Snowflake,
    author: UserId,
    content: String,
) -> AppResult<()> {
    match admission::waiting(&state.db.pool, guild_id, id, now()).await? {
        Some(applicant) => {
            super::dms::deliver_to_applicant(state, author, applicant, content).await
        }
        None => Ok(()),
    }
}

pub async fn contact(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, application_id)): Path<(u64, u64)>,
    Json(body): Json<ContactApplicantRequest>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_reviewer(&state, guild_id, user.id).await?;
    let content = several_lines(&body.content, "content", APPLICATION_CONTACT_MAX_CHARS)
        .map_err(AppError::BadRequest)?;
    if content.is_empty() {
        return Err(AppError::BadRequest("content must not be empty".into()));
    }
    state.throttle(
        &format!("application-contact:{}", user.id),
        CONTACT_LIMIT,
        HOUR,
    )?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let id = Snowflake::from_u64(application_id);
    let applicant = admission::waiting(&state.db.pool, guild_id, id, now())
        .await?
        .ok_or_else(|| refused(APPLICATION_SETTLED_CODE, APPLICATION_SETTLED))?;
    if friends::kind(&state.db.pool, user.id, applicant).await? == Some(RelationshipKind::Blocked) {
        return Err(AppError::BadRequest(BLOCKED_BY_YOU.into()));
    }
    if !admission::note_contact(&state.db.pool, guild_id, id, user.id, now()).await? {
        return Err(refused(APPLICATION_SETTLED_CODE, APPLICATION_SETTLED));
    }
    let headed = format!(
        "**À propos de votre candidature à « {} »**\n\n{content}",
        inline(Some(&guild.name))
    );
    tell_reviewers(&state, guild_id).await;
    let author = user.id;
    tokio::spawn(async move {
        if let Err(error) = deliver(&state, guild_id, id, author, headed).await {
            tracing::warn!(%error, %guild_id, "a message about an application was not delivered");
        }
    });
    Ok("ok")
}

pub(super) async fn reviews(state: &AppState, guild_id: GuildId) -> AppResult<bool> {
    Ok(admission::settings(&state.db.pool, guild_id)
        .await?
        .applications)
}
