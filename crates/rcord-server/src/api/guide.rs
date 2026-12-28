use super::audit::Audit;
use super::guilds::{require_member, require_permission};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::guides::{self, StoredGuide};
use rcord_db::repos::{admission, applications, channels, guilds, onboarding, roles};
use rcord_proto::admission::PublicPerson;
use rcord_proto::guide::{
    next_version, read_before_a_change, unveiled, validated_guide, GuideDoubt, GuideDoubtReason,
    GuideEvent, GuideResource, GuideTask, GuideTaskKind, GuildGuide, HideGuideRequest, MemberGuide,
    MemberGuideResource, MemberGuideTask, UpdateGuideRequest, GUIDE_KEY_CHANNELS_MAX,
    GUIDE_UNFINISHED, GUIDE_UNFINISHED_CODE, GUILD_GUIDE_UPDATE, MEMBER_GUIDE_UPDATE,
    SETTINGS_CHANGED, SETTINGS_CHANGED_CODE,
};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{ChannelType, Role};
use rcord_proto::{Permissions, ProtoError};
use std::collections::HashSet;
use std::time::Duration;

const MINUTE: Duration = Duration::from_secs(60);
const CHANGE_LIMIT: u32 = 20;
const READ_LIMIT: u32 = 120;
const FOREIGN_CHANNEL: &str = "a guide only names channels of this server that you can see";
const UNKNOWN_ENTRY: &str = "a kept task or page is not in the guide you read";
const WRONG_KIND: &str = "a page or a reading task needs a text channel";
const FOREIGN_AUTHOR: &str = "the welcome message is signed by a member of the team";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/guide/config", get(config).put(update))
        .route("/guilds/{guild_id}/guide", get(show))
        .route("/guilds/{guild_id}/guide/hidden", put(hide))
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

async fn signer(
    state: &AppState,
    guild_id: GuildId,
    author_id: Option<UserId>,
) -> AppResult<Option<PublicPerson>> {
    let Some(author_id) = author_id else {
        return Ok(None);
    };
    if !guilds::is_member(&state.db.pool, guild_id, author_id).await? {
        return Ok(None);
    }
    Ok(admission::people(&state.db.pool, &[author_id])
        .await?
        .remove(&author_id))
}

async fn doubts_about(
    state: &AppState,
    guild_id: GuildId,
    tasks: &[GuideTask],
) -> AppResult<Vec<GuideDoubt>> {
    let pool = &state.db.pool;
    let newcomer = roles::role_preview(pool, guild_id, Role::everyone_id(guild_id))
        .await?
        .map(|preview| preview.channels)
        .unwrap_or_default();
    let mut doubts = Vec::new();
    for task in tasks.iter().filter(|task| !task.hidden) {
        let granted = task.channel_id.map(|id| {
            newcomer
                .iter()
                .find(|(channel_id, _)| *channel_id == id)
                .map_or_else(Permissions::empty, |(_, granted)| *granted)
        });
        let reason = match (task.kind, task.channel_id, granted) {
            (GuideTaskKind::ReadChannel | GuideTaskKind::PostMessage, _, Some(granted))
                if !granted.grants(Permissions::VIEW_CHANNEL) =>
            {
                Some(GuideDoubtReason::ClosedChannel)
            }
            (GuideTaskKind::ReadChannel, Some(id), _)
                if !guides::has_messages(pool, id).await? =>
            {
                Some(GuideDoubtReason::EmptyChannel)
            }
            (GuideTaskKind::PostMessage, _, Some(granted))
                if !granted.grants(Permissions::SEND_MESSAGES) =>
            {
                Some(GuideDoubtReason::ReadOnlyChannel)
            }
            (GuideTaskKind::ChooseRole, _, _) if !guides::offers_a_role(pool, guild_id).await? => {
                Some(GuideDoubtReason::NoRoleOffered)
            }
            _ => None,
        };
        doubts.extend(reason.map(|reason| GuideDoubt {
            task_id: task.id.clone(),
            reason,
        }));
    }
    Ok(doubts)
}

async fn config_view(
    state: &AppState,
    guild_id: GuildId,
    reader: UserId,
) -> AppResult<Json<GuildGuide>> {
    let Some(stored) = guides::get(&state.db.pool, guild_id).await? else {
        return Ok(Json(GuildGuide {
            guild_id,
            ..GuildGuide::default()
        }));
    };
    let sight = sight_of(state, guild_id, reader).await?;
    let tasks: Vec<GuideTask> = stored
        .tasks
        .iter()
        .map(|task| match task.channel_id {
            Some(id) if sight.conceals(id) => task.veiled(),
            _ => task.clone(),
        })
        .collect();
    let resources = stored
        .resources
        .into_iter()
        .enumerate()
        .map(|(place, page)| {
            if sight.conceals(page.channel_id) {
                GuideResource::veiled(place)
            } else {
                page
            }
        })
        .collect();
    Ok(Json(GuildGuide {
        guild_id,
        enabled: stored.enabled,
        author: signer(state, guild_id, stored.author_id).await?,
        welcome: stored.welcome,
        doubts: doubts_about(state, guild_id, &tasks).await?,
        tasks,
        resources,
        updated_at: Some(stored.updated_at),
    }))
}

pub async fn config(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildGuide>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    config_view(&state, guild_id, user.id).await
}

pub(super) fn settings_changed() -> AppError {
    AppError::Refused(ProtoError::new(SETTINGS_CHANGED_CODE, SETTINGS_CHANGED))
}

async fn checked_channels(
    state: &AppState,
    sight: &Sight,
    sent: &UpdateGuideRequest,
    request: &UpdateGuideRequest,
) -> AppResult<()> {
    let pool = &state.db.pool;
    let tasks = sent
        .tasks
        .iter()
        .zip(&request.tasks)
        .filter_map(|(asked, task)| {
            let reading = task.kind == GuideTaskKind::ReadChannel;
            task.channel_id.map(|id| (id, reading, asked.hidden))
        });
    let pages = sent
        .resources
        .iter()
        .zip(&request.resources)
        .map(|(asked, page)| (page.channel_id, true, asked.kept.is_some()));
    for (channel_id, reading, kept) in tasks.chain(pages) {
        if !sight.existing.contains(&channel_id) || !(kept || sight.listed.contains(&channel_id)) {
            return Err(AppError::BadRequest(FOREIGN_CHANNEL.into()));
        }
        let kind = channels::get(pool, channel_id)
            .await?
            .ok_or_else(|| AppError::BadRequest(FOREIGN_CHANNEL.into()))?
            .kind;
        let fits = if reading {
            kind == ChannelType::Text
        } else {
            kind.has_text_chat()
        };
        if !fits {
            return Err(AppError::BadRequest(WRONG_KIND.into()));
        }
    }
    Ok(())
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateGuideRequest>,
) -> AppResult<Json<GuildGuide>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    state.throttle(&format!("guide:{}", user.id), CHANGE_LIMIT, MINUTE)?;
    let pool = &state.db.pool;
    let previous = guides::get(pool, guild_id).await?;
    let version = previous.as_ref().map(|found| found.updated_at);
    let known = previous.clone().unwrap_or_default();
    let sight = sight_of(&state, guild_id, user.id).await?;
    if read_before_a_change(body.updated_at, version, sight.conceals_some(&known)) {
        return Err(settings_changed());
    }
    let restored = unveiled(&body, &known.tasks, &known.resources)
        .ok_or_else(|| AppError::BadRequest(UNKNOWN_ENTRY.into()))?;
    let request = validated_guide(&restored).map_err(AppError::BadRequest)?;
    checked_channels(&state, &sight, &body, &request).await?;
    let author_id = request.author_id.unwrap_or(user.id);
    let granted = guilds::member_permissions(pool, guild_id, author_id).await?;
    let in_team = guilds::is_member(pool, guild_id, author_id).await?
        && (granted.grants(Permissions::MANAGE_GUILD) || granted.grants(Permissions::KICK_MEMBERS));
    if !in_team {
        return Err(AppError::BadRequest(FOREIGN_AUTHOR.into()));
    }
    let stored = StoredGuide {
        enabled: request.enabled,
        welcome: request.welcome,
        author_id: Some(author_id),
        tasks: request.tasks,
        resources: request.resources,
        updated_at: next_version(now(), version),
    };
    if !guides::save(pool, guild_id, &stored, version).await? {
        return Err(settings_changed());
    }
    Audit::new(guild_id, user.id, AuditActionType::GuideUpdate)
        .changes(serde_json::json!({
            "enabled": { "old": previous.as_ref().map(|found| found.enabled), "new": stored.enabled },
            "tasks": stored.tasks.len(),
            "resources": stored.resources.len(),
        }))
        .record(&state)
        .await;
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_GUIDE_UPDATE,
        GatewayEvent::payload(&GuideEvent { guild_id }),
    ));
    config_view(&state, guild_id, user.id).await
}

struct Sight {
    listed: HashSet<ChannelId>,
    read: HashSet<ChannelId>,
    existing: HashSet<ChannelId>,
}

impl Sight {
    fn conceals(&self, channel_id: ChannelId) -> bool {
        self.existing.contains(&channel_id) && !self.listed.contains(&channel_id)
    }

    fn conceals_some(&self, guide: &StoredGuide) -> bool {
        guide
            .tasks
            .iter()
            .filter_map(|task| task.channel_id)
            .chain(guide.resources.iter().map(|page| page.channel_id))
            .any(|id| self.conceals(id))
    }
}

async fn sight_of(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<Sight> {
    let pool = &state.db.pool;
    Ok(Sight {
        listed: roles::listed_channel_ids(pool, guild_id, user_id)
            .await?
            .ok_or(AppError::NotFound)?
            .into_iter()
            .collect(),
        read: roles::visible_channel_ids(pool, guild_id, user_id)
            .await?
            .ok_or(AppError::NotFound)?
            .into_iter()
            .collect(),
        existing: guides::existing_channels(pool, guild_id).await?,
    })
}

fn shown(task: &GuideTask, sight: &Sight, done: bool) -> Option<MemberGuideTask> {
    let channel_id = match task.channel_id {
        None => None,
        Some(id) if sight.listed.contains(&id) => Some(id),
        Some(id) if done && !sight.existing.contains(&id) => None,
        Some(_) => return None,
    };
    Some(MemberGuideTask {
        id: task.id.clone(),
        title: task.title.clone(),
        kind: task.kind,
        channel_id,
        done,
    })
}

async fn within_reach(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    task: &GuideTask,
    sight: &Sight,
) -> AppResult<bool> {
    let pool = &state.db.pool;
    Ok(match (task.kind, task.channel_id) {
        (GuideTaskKind::ReadChannel, Some(id)) if sight.read.contains(&id) => {
            guides::has_messages(pool, id).await?
        }
        (GuideTaskKind::PostMessage, Some(id)) if sight.listed.contains(&id) => {
            roles::member_channel_rights(pool, guild_id, id, user_id)
                .await?
                .is_some_and(|rights| rights.listed.grants(Permissions::SEND_MESSAGES))
        }
        (GuideTaskKind::ChooseRole, _) => guides::offers_a_role(pool, guild_id).await?,
        _ => true,
    })
}

async fn newly_done(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    tasks: &[GuideTask],
    done: &HashSet<String>,
) -> AppResult<Vec<String>> {
    let mut fresh = Vec::new();
    for task in tasks.iter().filter(|task| !done.contains(&task.id)) {
        if guides::fact(&state.db.pool, guild_id, user_id, task).await? {
            fresh.push(task.id.clone());
        }
    }
    Ok(fresh)
}

async fn view_of(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    stored: StoredGuide,
) -> AppResult<MemberGuide> {
    let pool = &state.db.pool;
    let sight = sight_of(state, guild_id, user_id).await?;
    let mut done = guides::done(pool, guild_id, user_id).await?;
    let fresh = newly_done(state, guild_id, user_id, &stored.tasks, &done).await?;
    guides::record(pool, guild_id, user_id, &fresh, now()).await?;
    done.extend(fresh);
    let mut tasks: Vec<MemberGuideTask> = Vec::with_capacity(stored.tasks.len());
    for task in &stored.tasks {
        let settled = done.contains(&task.id);
        if settled || within_reach(state, guild_id, user_id, task, &sight).await? {
            tasks.extend(shown(task, &sight, settled));
        }
    }
    let resources = stored
        .resources
        .into_iter()
        .filter(|page| sight.listed.contains(&page.channel_id))
        .map(|page| {
            let closed = !sight.read.contains(&page.channel_id);
            MemberGuideResource {
                channel_id: page.channel_id,
                title: page.title,
                description: if closed {
                    String::new()
                } else {
                    page.description
                },
                closed,
            }
        })
        .collect();
    let recommended = onboarding::get(pool, guild_id)
        .await?
        .filter(|found| found.enabled)
        .map(|found| found.default_channel_ids)
        .unwrap_or_default();
    let mut key_channel_ids: Vec<ChannelId> = Vec::new();
    let named = tasks.iter().filter_map(|task| task.channel_id);
    for id in named.chain(recommended) {
        if sight.listed.contains(&id)
            && !key_channel_ids.contains(&id)
            && key_channel_ids.len() < GUIDE_KEY_CHANNELS_MAX
        {
            key_channel_ids.push(id);
        }
    }
    let finished = tasks.iter().all(|task| task.done);
    Ok(MemberGuide {
        guild_id,
        enabled: true,
        welcome: stored.welcome,
        author: signer(state, guild_id, stored.author_id).await?,
        tasks,
        resources,
        key_channel_ids,
        finished,
        hidden: finished && guides::is_hidden(pool, guild_id, user_id).await?,
    })
}

async fn member_view(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<MemberGuide> {
    match guides::get(&state.db.pool, guild_id).await? {
        Some(stored) if stored.enabled => view_of(state, guild_id, user_id, stored).await,
        _ => Ok(MemberGuide {
            guild_id,
            ..MemberGuide::default()
        }),
    }
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<MemberGuide>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    state.throttle(&format!("guide-read:{}", user.id), READ_LIMIT, MINUTE)?;
    Ok(Json(member_view(&state, guild_id, user.id).await?))
}

fn tell_member(state: &AppState, guild_id: GuildId, user_id: UserId) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        MEMBER_GUIDE_UPDATE,
        GatewayEvent::payload(&GuideEvent { guild_id }),
    ));
}

pub async fn hide(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<HideGuideRequest>,
) -> AppResult<Json<MemberGuide>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    state.throttle(&format!("guide-hide:{}", user.id), CHANGE_LIMIT, MINUTE)?;
    let before = member_view(&state, guild_id, user.id).await?;
    if !before.enabled {
        return Err(AppError::NotFound);
    }
    if body.hidden && !before.finished {
        return Err(AppError::Refused(ProtoError::new(
            GUIDE_UNFINISHED_CODE,
            GUIDE_UNFINISHED,
        )));
    }
    if body.hidden != before.hidden {
        guides::set_hidden(&state.db.pool, guild_id, user.id, body.hidden, now()).await?;
        tell_member(&state, guild_id, user.id);
    }
    Ok(Json(MemberGuide {
        hidden: body.hidden,
        ..before
    }))
}

async fn follow(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<()> {
    let pool = &state.db.pool;
    let Some(stored) = guides::get(pool, guild_id).await?.filter(|it| it.enabled) else {
        return Ok(());
    };
    let done = guides::done(pool, guild_id, user_id).await?;
    if stored.tasks.iter().all(|task| done.contains(&task.id))
        || applications::is_bot(pool, user_id).await?
    {
        return Ok(());
    }
    let fresh = newly_done(state, guild_id, user_id, &stored.tasks, &done).await?;
    if guides::record(pool, guild_id, user_id, &fresh, now()).await? {
        tell_member(state, guild_id, user_id);
    }
    Ok(())
}

pub(super) fn progressed(state: &AppState, guild_id: GuildId, user_id: UserId) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = follow(&state, guild_id, user_id).await {
            tracing::warn!(%error, %guild_id, "the progress of a guide could not be followed");
        }
    });
}
