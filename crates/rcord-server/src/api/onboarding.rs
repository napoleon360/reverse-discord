use super::audit::Audit;
use super::guilds::{require_member, require_permission};
use super::moderation::require_participation;
use super::roles::{may_delegate_role, set_member_role};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::onboarding::{self as store, StoredAnswers, StoredOnboarding};
use rcord_db::repos::{applications, guides, roles};
use rcord_proto::hardening::{MANAGED_ROLE, MANAGED_ROLE_CODE};
use rcord_proto::ids::{ChannelId, GuildId, RoleId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::onboarding::{
    grants_only_access, roles_of, selected_options, validated_onboarding, GuildOnboarding,
    GuildOnboardingEvent, MemberOnboarding, OnboardingAnswersRequest, OnboardingOption,
    OnboardingPrompt, UpdateOnboardingRequest, GUILD_ONBOARDING_UPDATE, ONBOARDING_DISABLED,
    ONBOARDING_ROLE_REFUSED, ONBOARDING_ROLE_REFUSED_CODE,
};
use rcord_proto::rest::Role;
use rcord_proto::{Permissions, ProtoError};
use std::collections::HashSet;
use std::time::Duration;

const CHANGE_LIMIT: u32 = 20;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const ANSWER_LIMIT: u32 = 10;
const ANSWER_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/onboarding", get(show).put(update))
        .route("/guilds/{guild_id}/onboarding/config", get(config))
        .route("/guilds/{guild_id}/onboarding/answers", put(answer))
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn role_refused() -> AppError {
    AppError::Refused(ProtoError::new(
        ONBOARDING_ROLE_REFUSED_CODE,
        ONBOARDING_ROLE_REFUSED,
    ))
}

fn managed_refused() -> AppError {
    AppError::Refused(ProtoError::new(MANAGED_ROLE_CODE, MANAGED_ROLE))
}

enum RoleVerdict {
    Granted(Role),
    Missing,
    Managed,
    Privileged,
    Outranked,
}

async fn judge_role(
    state: &AppState,
    guild_id: GuildId,
    editor: Option<UserId>,
    role_id: RoleId,
) -> AppResult<RoleVerdict> {
    let pool = &state.db.pool;
    let Some(role) = roles::get(pool, guild_id, role_id).await? else {
        return Ok(RoleVerdict::Missing);
    };
    if role.is_everyone() {
        return Ok(RoleVerdict::Missing);
    }
    if applications::is_managed_role(pool, guild_id, role.id).await? {
        return Ok(RoleVerdict::Managed);
    }
    let channel_grants = store::role_channel_grants(pool, guild_id, role.id).await?;
    if !grants_only_access(role.permissions) || !grants_only_access(channel_grants) {
        return Ok(RoleVerdict::Privileged);
    }
    let Some(editor) = editor else {
        return Ok(RoleVerdict::Outranked);
    };
    if may_delegate_role(state, guild_id, editor, &role).await? {
        Ok(RoleVerdict::Granted(role))
    } else {
        Ok(RoleVerdict::Outranked)
    }
}

struct Rooms {
    listed: HashSet<ChannelId>,
    existing: HashSet<ChannelId>,
}

impl Rooms {
    async fn seen_by(state: &AppState, guild_id: GuildId, reader: UserId) -> AppResult<Self> {
        let pool = &state.db.pool;
        Ok(Self {
            listed: roles::listed_channel_ids(pool, guild_id, reader)
                .await?
                .unwrap_or_default()
                .into_iter()
                .collect(),
            existing: guides::existing_channels(pool, guild_id).await?,
        })
    }

    fn concealed(&self, channel_ids: &[ChannelId]) -> Vec<ChannelId> {
        channel_ids
            .iter()
            .copied()
            .filter(|id| self.existing.contains(id) && !self.listed.contains(id))
            .collect()
    }

    fn open(&self, channel_ids: &[ChannelId]) -> Vec<ChannelId> {
        channel_ids
            .iter()
            .copied()
            .filter(|id| self.listed.contains(id))
            .collect()
    }

    fn all_listed(&self, body: &UpdateOnboardingRequest) -> bool {
        body.prompts
            .iter()
            .flat_map(|prompt| prompt.options.iter())
            .flat_map(|option| option.channel_ids.iter())
            .chain(body.default_channel_ids.iter())
            .all(|id| self.listed.contains(id))
    }

    fn whole(&self, option: &OnboardingOption) -> bool {
        !self.concealed(&option.channel_ids).is_empty()
            && option.role_ids.is_empty()
            && self.open(&option.channel_ids).is_empty()
    }

    fn veiled(&self, option: &OnboardingOption) -> OnboardingOption {
        let secret = self.whole(option);
        OnboardingOption {
            id: option.id.clone(),
            label: if secret {
                String::new()
            } else {
                option.label.clone()
            },
            description: if secret {
                String::new()
            } else {
                option.description.clone()
            },
            role_ids: option.role_ids.clone(),
            channel_ids: self.open(&option.channel_ids),
            hidden_channels: self.concealed(&option.channel_ids).len(),
        }
    }
}

fn config_for(stored: &StoredOnboarding, guild_id: GuildId, rooms: &Rooms) -> GuildOnboarding {
    let whole = stored.view(guild_id);
    GuildOnboarding {
        prompts: whole
            .prompts
            .iter()
            .map(|prompt| OnboardingPrompt {
                options: prompt
                    .options
                    .iter()
                    .map(|option| rooms.veiled(option))
                    .collect(),
                ..prompt.clone()
            })
            .collect(),
        default_channel_ids: rooms.open(&whole.default_channel_ids),
        hidden_default_channels: rooms.concealed(&whole.default_channel_ids).len(),
        ..whole
    }
}

fn restored(
    body: UpdateOnboardingRequest,
    previous: Option<&StoredOnboarding>,
    rooms: &Rooms,
) -> UpdateOnboardingRequest {
    let Some(previous) = previous else {
        return body;
    };
    let known = |id: &str| {
        previous
            .prompts
            .iter()
            .flat_map(|prompt| prompt.options.iter())
            .find(|option| option.id == id)
    };
    UpdateOnboardingRequest {
        enabled: body.enabled,
        prompts: body
            .prompts
            .into_iter()
            .map(|prompt| OnboardingPrompt {
                options: prompt
                    .options
                    .into_iter()
                    .map(|mut option| {
                        let Some(stored) = known(&option.id).filter(|_| option.hidden_channels > 0)
                        else {
                            return option;
                        };
                        if rooms.whole(stored) {
                            return stored.clone();
                        }
                        option
                            .channel_ids
                            .extend(rooms.concealed(&stored.channel_ids));
                        option
                    })
                    .collect(),
                ..prompt
            })
            .collect(),
        default_channel_ids: body
            .default_channel_ids
            .into_iter()
            .chain(rooms.concealed(&previous.default_channel_ids))
            .collect(),
    }
}

async fn checked_config(
    state: &AppState,
    guild_id: GuildId,
    editor: UserId,
    prompts: &[OnboardingPrompt],
) -> AppResult<()> {
    let mut checked: Vec<RoleId> = Vec::new();
    for option in prompts.iter().flat_map(|prompt| prompt.options.iter()) {
        for role_id in &option.role_ids {
            if checked.contains(role_id) {
                continue;
            }
            checked.push(*role_id);
            match judge_role(state, guild_id, Some(editor), *role_id).await? {
                RoleVerdict::Granted(_) => {}
                RoleVerdict::Missing => {
                    return Err(AppError::BadRequest(
                        "onboarding roles must be roles of this server other than everyone".into(),
                    ))
                }
                RoleVerdict::Managed => return Err(managed_refused()),
                RoleVerdict::Privileged => return Err(role_refused()),
                RoleVerdict::Outranked => return Err(AppError::Forbidden),
            }
        }
    }
    Ok(())
}

async fn member_view(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<MemberOnboarding> {
    let pool = &state.db.pool;
    let stored = store::get(pool, guild_id).await?.unwrap_or_default();
    let visible = roles::listed_channel_ids(pool, guild_id, user_id)
        .await?
        .unwrap_or_default();
    let known_roles: Vec<RoleId> = roles::list(pool, guild_id)
        .await?
        .into_iter()
        .map(|role| role.id)
        .collect();
    let prompts: Vec<OnboardingPrompt> = stored
        .prompts
        .iter()
        .map(|prompt| OnboardingPrompt {
            options: prompt
                .options
                .iter()
                .map(|option| OnboardingOption {
                    role_ids: option
                        .role_ids
                        .iter()
                        .copied()
                        .filter(|role| known_roles.contains(role))
                        .collect(),
                    channel_ids: option
                        .channel_ids
                        .iter()
                        .copied()
                        .filter(|channel| visible.contains(channel))
                        .collect(),
                    ..option.clone()
                })
                .filter(|option| !option.role_ids.is_empty() || !option.channel_ids.is_empty())
                .collect(),
            ..prompt.clone()
        })
        .filter(|prompt| !prompt.options.is_empty())
        .collect();
    let onboarding = GuildOnboarding {
        guild_id,
        enabled: stored.enabled,
        prompts,
        default_channel_ids: stored
            .default_channel_ids
            .iter()
            .copied()
            .filter(|channel| visible.contains(channel))
            .collect(),
        updated_at: (stored.updated_at > 0).then_some(stored.updated_at),
        ..GuildOnboarding::default()
    };
    let answers = store::answers(pool, guild_id, user_id).await?;
    let pending = onboarding.enabled && answers.is_none();
    Ok(match answers {
        Some(answers) => MemberOnboarding {
            guild_id,
            onboarding,
            option_ids: answers.option_ids,
            granted_role_ids: answers.granted_role_ids,
            completed_at: Some(answers.completed_at),
            pending,
        },
        None => MemberOnboarding {
            guild_id,
            onboarding,
            pending,
            ..MemberOnboarding::default()
        },
    })
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<MemberOnboarding>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(member_view(&state, guild_id, user.id).await?))
}

pub async fn config(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildOnboarding>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let stored = store::get(&state.db.pool, guild_id).await?;
    let rooms = Rooms::seen_by(&state, guild_id, user.id).await?;
    Ok(Json(stored.map_or_else(
        || GuildOnboarding {
            guild_id,
            ..GuildOnboarding::default()
        },
        |stored| config_for(&stored, guild_id, &rooms),
    )))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateOnboardingRequest>,
) -> AppResult<Json<GuildOnboarding>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    if applications::is_bot(&state.db.pool, user.id).await? {
        return Err(AppError::Forbidden);
    }
    let previous = store::get(&state.db.pool, guild_id).await?;
    let rooms = Rooms::seen_by(&state, guild_id, user.id).await?;
    if !rooms.all_listed(&body) {
        return Err(AppError::BadRequest(
            "onboarding channels must be channels of this server that you can see".into(),
        ));
    }
    let body = restored(body, previous.as_ref(), &rooms);
    let (prompts, defaults) = validated_onboarding(&body).map_err(AppError::BadRequest)?;
    checked_config(&state, guild_id, user.id, &prompts).await?;
    state.throttle(
        &format!("onboarding:{}", user.id),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )?;
    let stored = StoredOnboarding {
        enabled: body.enabled,
        prompts,
        default_channel_ids: defaults,
        editor_id: Some(user.id),
        updated_at: now(),
    };
    store::save(&state.db.pool, guild_id, &stored).await?;
    Audit::new(guild_id, user.id, AuditActionType::OnboardingUpdate)
        .changes(serde_json::json!({
            "enabled": { "old": previous.as_ref().map(|found| found.enabled), "new": stored.enabled },
            "questions": stored.prompts.len(),
            "recommended_channels": stored.default_channel_ids.len(),
        }))
        .record(&state)
        .await;
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_ONBOARDING_UPDATE,
        GatewayEvent::payload(&GuildOnboardingEvent {
            guild_id,
            enabled: stored.enabled,
            updated_at: Some(stored.updated_at),
        }),
    ));
    Ok(Json(config_for(&stored, guild_id, &rooms)))
}

pub async fn answer(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<OnboardingAnswersRequest>,
) -> AppResult<Json<MemberOnboarding>> {
    let guild_id = GuildId::from_u64(guild_id);
    let pool = &state.db.pool;
    require_member(&state, guild_id, user.id).await?;
    if applications::is_bot(pool, user.id).await? {
        return Err(AppError::Forbidden);
    }
    require_participation(&state, guild_id, user.id).await?;
    let stored = store::get(pool, guild_id)
        .await?
        .filter(|stored| stored.enabled)
        .ok_or_else(|| AppError::BadRequest(ONBOARDING_DISABLED.into()))?;
    let chosen =
        selected_options(&stored.prompts, &body.option_ids).map_err(AppError::BadRequest)?;
    state.throttle(
        &format!("onboarding-answer:{}", user.id),
        ANSWER_LIMIT,
        ANSWER_WINDOW,
    )?;
    let option_ids: Vec<String> = chosen.iter().map(|option| option.id.clone()).collect();
    let wanted = roles_of(&chosen);
    let previous = store::answers(pool, guild_id, user.id).await?;
    let previously_granted = previous
        .as_ref()
        .map(|found| found.granted_role_ids.clone())
        .unwrap_or_default();
    let held = roles::member_role_ids(pool, guild_id, user.id).await?;
    let mut granted: Vec<RoleId> = Vec::new();
    for role_id in &wanted {
        let RoleVerdict::Granted(role) =
            judge_role(&state, guild_id, stored.editor_id, *role_id).await?
        else {
            continue;
        };
        if held.contains(&role.id) && !previously_granted.contains(&role.id) {
            continue;
        }
        if !held.contains(&role.id) {
            set_member_role(&state, guild_id, user.id, role.id, true).await?;
        }
        granted.push(role.id);
    }
    for role_id in previously_granted {
        if !granted.contains(&role_id) && held.contains(&role_id) {
            let still = roles::get(pool, guild_id, role_id).await?.is_some();
            if still && !applications::is_managed_role(pool, guild_id, role_id).await? {
                set_member_role(&state, guild_id, user.id, role_id, false).await?;
            }
        }
    }
    let saved = store::save_answers(
        pool,
        guild_id,
        user.id,
        &StoredAnswers {
            option_ids,
            granted_role_ids: granted,
            completed_at: now(),
        },
    )
    .await?;
    if !saved {
        return Err(AppError::NotFound);
    }
    Ok(Json(member_view(&state, guild_id, user.id).await?))
}
