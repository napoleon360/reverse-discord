use super::account::{self, announce_revocation, UserMedia};
use super::audit::Audit;
use super::guilds::{announce_arrival, announce_departure, announce_membership, require_member};
use super::roles::{
    announce_application_role, announce_member_state, application_role, drop_application_role,
};
use crate::auth::{generate_token, AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_rights::Cut;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use rcord_db::repos::applications::{
    self, ApplicationRecord, CommandReplacement, Creation, InstallRecord, NewApplication, Seating,
};
use rcord_db::repos::{guilds, moderation, sessions, user_apps, users};
use rcord_proto::application::{
    bot_username, command_problem, integration_problem, valid_application_name, Application,
    ApplicationCommand, ApplicationInstall, AvailableCommand, BotTokenReset, CommandScope,
    CommandSpec, CommandType, CommandsUpdateEvent, CreateApplicationRequest, CreatedApplication,
    InstallPreview, InstallRequest, InstallableGuild, IntegrationType, Intents, InteractionContext,
    UpdateApplicationRequest, UpdateIntentsRequest, APPLICATION_COMMANDS_UPDATE,
    APPLICATION_DESCRIPTION_MAX_CHARS, APPLICATION_LIMIT, APPLICATION_LIMIT_CODE, BOT_PEER_REFUSED,
    BOT_PEER_REFUSED_CODE, COMMAND_LIMIT, COMMAND_LIMIT_CODE, CONTEXT_COMMANDS_PER_TYPE,
    CONTEXT_COMMAND_LIMIT, CONTEXT_COMMAND_LIMIT_CODE, MAX_APPLICATIONS_PER_USER,
    MAX_COMMANDS_PER_APPLICATION,
};
use rcord_proto::canonical::canonical_username;
use rcord_proto::ids::{ApplicationId, CommandId, GuildId, RoleId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::oauth::ShownApplication;
use rcord_proto::personal_apps::PersonalInstallPreview;
use rcord_proto::rest::User;
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const CHANGE_LIMIT: u32 = 30;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const INSTALL_LIMIT: u32 = 10;
const INSTALL_WINDOW: Duration = Duration::from_secs(60);
const NAME_RULE: &str = "application names hold 2 to 32 printable characters";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/applications", get(list).post(create))
        .route(
            "/applications/{application_id}",
            get(show).patch(update).delete(remove),
        )
        .route(
            "/applications/{application_id}/avatar",
            post(upload_avatar)
                .delete(remove_avatar)
                .layer(DefaultBodyLimit::max(
                    super::profile_media::ProfileImage::Avatar.body_limit(),
                )),
        )
        .route(
            "/applications/{application_id}/bot/reset-token",
            post(reset_token),
        )
        .route(
            "/applications/{application_id}/intents",
            put(set_intents).patch(set_intents),
        )
        .route(
            "/applications/{application_id}/commands",
            get(list_commands).put(replace_commands),
        )
        .route(
            "/applications/{application_id}/install",
            get(install_preview).post(install),
        )
        .route("/guilds/{guild_id}/commands", get(guild_commands))
        .route("/dms/{dm_id}/commands", get(dm_commands))
        .route("/guilds/{guild_id}/applications", get(guild_applications))
}

pub fn bot_peer_refused() -> AppError {
    AppError::Proto(ProtoError::new(BOT_PEER_REFUSED_CODE, BOT_PEER_REFUSED))
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub(super) fn throttle_changes(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("application-change:{user_id}"),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )
}

fn validated_description(raw: &str) -> AppResult<String> {
    let description = raw.trim();
    if description.chars().count() > APPLICATION_DESCRIPTION_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "descriptions hold at most {APPLICATION_DESCRIPTION_MAX_CHARS} characters"
        )));
    }
    Ok(description.to_string())
}

async fn bot_user(state: &AppState, record: &ApplicationRecord) -> AppResult<User> {
    users::find_by_id(&state.db.pool, record.bot_user_id)
        .await?
        .ok_or(AppError::NotFound)
}

async fn present(state: &AppState, record: &ApplicationRecord) -> AppResult<Application> {
    let pool = &state.db.pool;
    let bot = bot_user(state, record).await?;
    let activity = super::activity_apps::view_of(state, record.id).await?;
    Ok(Application {
        id: record.id,
        owner_id: record.owner_id,
        name: record.name.clone(),
        description: record.description.clone(),
        icon_url: bot.avatar_url.clone(),
        bot,
        intents: record.intents,
        created_at: record.created_at,
        command_count: u32::try_from(applications::command_count(pool, record.id).await?)
            .unwrap_or(u32::MAX),
        guild_count: u32::try_from(applications::guild_count(pool, record.bot_user_id).await?)
            .unwrap_or(u32::MAX),
        integration_types: record.integration_types.clone(),
        activity,
    })
}

pub(super) async fn shown(
    state: &AppState,
    application_id: ApplicationId,
) -> AppResult<Application> {
    let record = applications::get(&state.db.pool, application_id)
        .await?
        .ok_or(AppError::NotFound)?;
    present(state, &record).await
}

pub(super) async fn owned(
    state: &AppState,
    application_id: u64,
    owner: UserId,
) -> AppResult<ApplicationRecord> {
    applications::get(&state.db.pool, ApplicationId::from_u64(application_id))
        .await?
        .filter(|record| record.owner_id == owner)
        .ok_or(AppError::NotFound)
}

async fn commanding(
    state: &AppState,
    application_id: u64,
    caller: Caller,
) -> AppResult<ApplicationRecord> {
    let record = applications::get(&state.db.pool, ApplicationId::from_u64(application_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let allowed = match caller.application_id {
        Some(own) => own == record.id,
        None => record.owner_id == caller.id,
    };
    if allowed {
        Ok(record)
    } else {
        Err(AppError::NotFound)
    }
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<Application>>> {
    let records = applications::list_for_owner(&state.db.pool, user.id).await?;
    let mut listed = Vec::with_capacity(records.len());
    for record in &records {
        listed.push(present(&state, record).await?);
    }
    Ok(Json(listed))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateApplicationRequest>,
) -> AppResult<Json<CreatedApplication>> {
    throttle_changes(&state, user.id)?;
    let name =
        valid_application_name(&body.name).ok_or_else(|| AppError::BadRequest(NAME_RULE.into()))?;
    super::auth::fresh_name(&name)?;
    let description = validated_description(&body.description)?;
    let id: ApplicationId = state.next_id().await;
    let bot_user_id: UserId = state.next_id().await;
    let token = generate_token();
    let token_hash = sessions::token_hash(&token);
    let mut username = bot_username(&name, bot_user_id.as_u64());
    if users::find_by_username(&state.db.pool, &username)
        .await?
        .is_some()
    {
        username = format!("bot~{bot_user_id}");
    }
    let creation = applications::create_unlike_others(
        &state.db.pool,
        &NewApplication {
            id,
            owner_id: user.id,
            name: &name,
            description: &description,
            bot_user_id,
            bot_username: &username,
            token_hash: &token_hash,
            intents: Intents::default(),
            created_at: now(),
        },
        i64::try_from(MAX_APPLICATIONS_PER_USER).unwrap_or(i64::MAX),
    )
    .await?;
    match creation {
        Creation::Created => {}
        Creation::NameTaken => return Err(super::auth::lookalike_username()),
        Creation::LimitReached => {
            return Err(AppError::Proto(ProtoError::new(
                APPLICATION_LIMIT_CODE,
                APPLICATION_LIMIT,
            )))
        }
    }
    let record = applications::get(&state.db.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(CreatedApplication {
        application: present(&state, &record).await?,
        token,
    }))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<Json<Application>> {
    let record = owned(&state, application_id, user.id).await?;
    Ok(Json(present(&state, &record).await?))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
    Json(body): Json<UpdateApplicationRequest>,
) -> AppResult<Json<Application>> {
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "name, description or integration_types is required".into(),
        ));
    }
    let record = owned(&state, application_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    if let Some(problem) = body
        .integration_types
        .as_deref()
        .and_then(integration_problem)
    {
        return Err(AppError::BadRequest(problem.into()));
    }
    let name = match body.name.as_deref() {
        Some(raw) => Some(
            valid_application_name(raw).ok_or_else(|| AppError::BadRequest(NAME_RULE.into()))?,
        ),
        None => None,
    };
    let renamed = name
        .as_deref()
        .filter(|name| canonical_username(name) != canonical_username(&record.name));
    if let Some(name) = renamed {
        super::auth::fresh_name(name)?;
    }
    let description = body
        .description
        .as_deref()
        .map(validated_description)
        .transpose()?;
    let pool = &state.db.pool;
    let kept = match renamed {
        Some(name) => {
            applications::rename_unlike_others(
                pool,
                record.id,
                user.id,
                name,
                description.as_deref(),
            )
            .await?
        }
        None => {
            applications::update_profile(pool, record.id, name.as_deref(), description.as_deref())
                .await?;
            true
        }
    };
    if !kept {
        return Err(super::auth::lookalike_username());
    }
    if let Some(kinds) = &body.integration_types {
        offer(&state, &record, kinds).await?;
    }
    let refreshed = applications::get(&state.db.pool, record.id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(present(&state, &refreshed).await?))
}

async fn offer(
    state: &AppState,
    record: &ApplicationRecord,
    kinds: &[IntegrationType],
) -> AppResult<()> {
    let pool = &state.db.pool;
    if IntegrationType::bits_of(kinds) == IntegrationType::bits_of(&record.integration_types) {
        return Ok(());
    }
    let people = user_apps::installers(pool, record.id).await?;
    applications::set_integration_types(pool, record.id, kinds).await?;
    if kinds.contains(&IntegrationType::UserInstall) {
        super::personal_apps::tell(state, &people);
    } else {
        super::personal_apps::withdrawn(state, record.id, &people);
    }
    let touched = applications::member_guilds(pool, record.bot_user_id).await?;
    announce_commands(state, &touched, record.id);
    Ok(())
}

async fn retire(state: &AppState, record: &ApplicationRecord) -> AppResult<()> {
    let people = user_apps::installers(&state.db.pool, record.id).await?;
    let deleted = Change::of(state, Mark::Person(record.bot_user_id))
        .write(applications::delete(&state.db.pool, record.id, now()))
        .await?;
    let Some(removal) = deleted else {
        return Ok(());
    };
    for (guild_id, role_id) in &removal.roles {
        let _ = state.events.send(GatewayEvent::guild(
            *guild_id,
            rcord_proto::gateway::GUILD_ROLE_DELETE,
            GatewayEvent::payload(&rcord_proto::gateway::GuildRoleDeleteEvent {
                guild_id: *guild_id,
                role_id: *role_id,
            }),
        ));
    }
    for guild_id in &removal.guilds {
        announce_departure(state, *guild_id, removal.bot_user_id);
    }
    state.bots.forget(record.id);
    state.interactions.forget_application(record.id);
    super::personal_apps::withdrawn(state, record.id, &people);
    super::activity_apps::retire(state, record.id).await;
    crate::gateway::voice_state::leave(state, removal.bot_user_id);
    announce_revocation(state, removal.bot_user_id, Cut::Everything);
    Ok(())
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<&'static str> {
    let record = owned(&state, application_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    retire(&state, &record).await?;
    Ok("ok")
}

pub async fn remove_owned(state: &AppState, records: &[ApplicationRecord]) {
    for record in records {
        if let Err(error) = retire(state, record).await {
            crate::gateway::voice_state::leave(state, record.bot_user_id);
            announce_revocation(state, record.bot_user_id, Cut::Everything);
            tracing::warn!(%error, application = %record.id, "application of a deleted account could not be removed");
        }
    }
}

pub async fn upload_avatar(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
    mut multipart: Multipart,
) -> AppResult<Json<Application>> {
    let record = owned(&state, application_id, user.id).await?;
    let bot = account::upload_media(
        &state,
        record.bot_user_id,
        user.id,
        UserMedia::Avatar,
        &mut multipart,
    )
    .await?;
    applications::set_icon(&state.db.pool, record.id, bot.avatar_url.as_deref()).await?;
    Ok(Json(present(&state, &record).await?))
}

pub async fn remove_avatar(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<Json<Application>> {
    let record = owned(&state, application_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    account::replace_media(&state, record.bot_user_id, UserMedia::Avatar, None).await?;
    applications::set_icon(&state.db.pool, record.id, None).await?;
    Ok(Json(present(&state, &record).await?))
}

pub async fn reset_token(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<Json<BotTokenReset>> {
    let record = owned(&state, application_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    let token = generate_token();
    let hash = sessions::token_hash(&token);
    Change::of(&state, Mark::Person(record.bot_user_id))
        .write(applications::replace_token(
            &state.db.pool,
            record.id,
            &hash,
        ))
        .await?;
    state.interactions.forget_application(record.id);
    state.bot_voice.revoke(record.bot_user_id);
    crate::gateway::voice_state::leave(&state, record.bot_user_id);
    announce_revocation(&state, record.bot_user_id, Cut::Everything);
    Ok(Json(BotTokenReset {
        application_id: record.id,
        token,
    }))
}

pub async fn set_intents(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
    Json(body): Json<UpdateIntentsRequest>,
) -> AppResult<Json<Application>> {
    let record = owned(&state, application_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    applications::set_intents(&state.db.pool, record.id, body.intents).await?;
    state.bots.set_intents(record.id, body.intents);
    let refreshed = applications::get(&state.db.pool, record.id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(present(&state, &refreshed).await?))
}

pub async fn list_commands(
    State(state): State<AppState>,
    caller: Caller,
    Path(application_id): Path<u64>,
    Query(scope): Query<CommandScope>,
) -> AppResult<Json<Vec<ApplicationCommand>>> {
    let record = commanding(&state, application_id, caller).await?;
    Ok(Json(
        applications::commands(&state.db.pool, record.id, scope.guild_id).await?,
    ))
}

fn checked_specs(specs: &[CommandSpec]) -> AppResult<()> {
    let counted = |kind: CommandType| specs.iter().filter(|spec| spec.kind == kind).count();
    if counted(CommandType::ChatInput) > MAX_COMMANDS_PER_APPLICATION {
        return Err(AppError::Proto(ProtoError::new(
            COMMAND_LIMIT_CODE,
            COMMAND_LIMIT,
        )));
    }
    if counted(CommandType::User) > CONTEXT_COMMANDS_PER_TYPE
        || counted(CommandType::Message) > CONTEXT_COMMANDS_PER_TYPE
    {
        return Err(AppError::Proto(ProtoError::new(
            CONTEXT_COMMAND_LIMIT_CODE,
            CONTEXT_COMMAND_LIMIT,
        )));
    }
    for (index, spec) in specs.iter().enumerate() {
        if let Some(problem) = command_problem(spec) {
            return Err(AppError::BadRequest(problem));
        }
        if specs[..index]
            .iter()
            .any(|earlier| earlier.kind == spec.kind && earlier.name == spec.name)
        {
            return Err(AppError::BadRequest(format!(
                "command {} appears twice",
                spec.name
            )));
        }
    }
    Ok(())
}

fn announce_commands(state: &AppState, guild_ids: &[GuildId], application_id: ApplicationId) {
    for guild_id in guild_ids {
        let _ = state.events.send(GatewayEvent::guild(
            *guild_id,
            APPLICATION_COMMANDS_UPDATE,
            GatewayEvent::payload(&CommandsUpdateEvent {
                guild_id: *guild_id,
                application_id,
            }),
        ));
    }
}

pub async fn replace_commands(
    State(state): State<AppState>,
    caller: Caller,
    Path(application_id): Path<u64>,
    Query(scope): Query<CommandScope>,
    Json(specs): Json<Vec<CommandSpec>>,
) -> AppResult<Json<Vec<ApplicationCommand>>> {
    let record = commanding(&state, application_id, caller).await?;
    if !caller.is_bot() {
        throttle_changes(&state, caller.id)?;
    }
    checked_specs(&specs)?;
    let pool = &state.db.pool;
    let kinds = record.integration_types.as_slice();
    for spec in &specs {
        if let Some(problem) =
            rcord_proto::application::contexts_problem(spec, scope.guild_id.is_some(), kinds)
        {
            return Err(AppError::BadRequest(problem));
        }
    }
    let direct = specs.iter().any(|spec| {
        spec.contexts
            .contains(&rcord_proto::application::InteractionContext::BotDm)
    });
    if direct
        && rcord_db::repos::official_bot::designated(pool)
            .await?
            .is_none_or(|official| official.application_id != record.id)
    {
        return Err(bot_peer_refused());
    }
    if let Some(guild_id) = scope.guild_id {
        if !guilds::is_member(pool, guild_id, record.bot_user_id).await? {
            return Err(AppError::NotFound);
        }
    }
    let current = applications::commands(pool, record.id, scope.guild_id).await?;
    let mut numbered: Vec<(CommandId, CommandSpec)> = Vec::with_capacity(specs.len());
    for spec in specs {
        let kept = current
            .iter()
            .find(|known| {
                known.name == spec.name
                    && known.kind == spec.kind
                    && known.guild_id == scope.guild_id
            })
            .map(|known| known.id);
        let id = match kept {
            Some(id) => id,
            None => state.next_id().await,
        };
        let spec = CommandSpec {
            description: spec.description.trim().to_string(),
            ..spec
        };
        numbered.push((id, spec));
    }
    let replaced = applications::replace_commands(
        pool,
        record.id,
        scope.guild_id,
        &numbered,
        MAX_COMMANDS_PER_APPLICATION,
    )
    .await?;
    if replaced == CommandReplacement::TooMany {
        return Err(AppError::Proto(ProtoError::new(
            COMMAND_LIMIT_CODE,
            COMMAND_LIMIT,
        )));
    }
    let touched = match scope.guild_id {
        Some(guild_id) => vec![guild_id],
        None => applications::member_guilds(pool, record.bot_user_id).await?,
    };
    announce_commands(&state, &touched, record.id);
    if scope.guild_id.is_none() && kinds.contains(&IntegrationType::UserInstall) {
        super::personal_apps::tell(&state, &user_apps::installers(pool, record.id).await?);
    }
    let listed = applications::commands(pool, record.id, None).await?;
    Ok(Json(
        listed
            .into_iter()
            .filter(|command| command.guild_id == scope.guild_id)
            .collect(),
    ))
}

pub async fn guild_commands(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<AvailableCommand>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user.id).await?;
    let mut listed = super::automation_engine::slash_commands(&state, guild_id).await?;
    listed.extend(
        applications::guild_commands(&state.db.pool, guild_id)
            .await?
            .into_iter()
            .filter(|available| available.command.runs_in(InteractionContext::Guild))
            .filter(|available| available.command.usable_with(granted)),
    );
    listed.extend(super::personal_apps::guild_commands(&state, guild_id, user.id, granted).await?);
    Ok(Json(listed))
}

pub async fn dm_commands(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<Vec<AvailableCommand>>> {
    let channel = super::dms::interactive_channel(&state, dm_id, user.id).await?;
    let pool = &state.db.pool;
    if !super::personal_apps::in_official_conversation(&state, channel.id).await? {
        return super::personal_apps::conversation_commands(&state, &channel, user.id)
            .await
            .map(Json);
    }
    let Some(official) = rcord_db::repos::official_bot::designated(pool).await? else {
        return Ok(Json(Vec::new()));
    };
    let reachable = !channel.is_group
        && !channel.is_encrypted
        && !channel.saved_notes
        && channel
            .recipients
            .iter()
            .any(|recipient| recipient.id == official.bot_user_id);
    if !reachable {
        return Ok(Json(Vec::new()));
    }
    let Some(record) = applications::get(pool, official.application_id).await? else {
        return Ok(Json(Vec::new()));
    };
    let icon = rcord_db::repos::users::find_by_id(pool, official.bot_user_id)
        .await?
        .and_then(|bot| bot.avatar_url);
    let listed = applications::commands(pool, record.id, None)
        .await?
        .into_iter()
        .filter(|command| command.guild_id.is_none() && command.kind == CommandType::ChatInput)
        .filter(|command| command.runs_in(InteractionContext::BotDm))
        .map(|command| AvailableCommand {
            command,
            application_name: record.name.clone(),
            application_icon_url: icon.clone(),
            automation_id: None,
            personal: false,
        })
        .collect();
    Ok(Json(listed))
}

async fn describe_install(
    state: &AppState,
    record: &ApplicationRecord,
    guild_id: GuildId,
    role_id: Option<rcord_proto::ids::RoleId>,
) -> AppResult<ApplicationInstall> {
    let permissions = match role_id {
        Some(role_id) => rcord_db::repos::roles::get(&state.db.pool, guild_id, role_id)
            .await?
            .map(|role| role.permissions)
            .unwrap_or_else(Permissions::empty),
        None => Permissions::empty(),
    };
    let bot = bot_user(state, record).await?;
    Ok(ApplicationInstall {
        guild_id,
        application_id: record.id,
        role_id,
        permissions,
        installed: true,
        name: record.name.clone(),
        icon_url: bot.avatar_url.clone(),
        bot,
    })
}

pub async fn guild_applications(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<ApplicationInstall>>> {
    let guild_id = GuildId::from_u64(guild_id);
    super::guilds::require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let installed = applications::guild_applications(&state.db.pool, guild_id).await?;
    let mut listed = Vec::with_capacity(installed.len());
    for (record, role_id) in &installed {
        listed.push(describe_install(&state, record, guild_id, *role_id).await?);
    }
    Ok(Json(listed))
}

async fn installable(state: &AppState, application_id: u64) -> AppResult<ApplicationRecord> {
    applications::get(&state.db.pool, ApplicationId::from_u64(application_id))
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn install_preview(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<Json<InstallPreview>> {
    let record = installable(&state, application_id).await?;
    let pool = &state.db.pool;
    let bot = bot_user(&state, &record).await?;
    let mut choices = Vec::new();
    for guild in guilds::list_for_user(pool, user.id).await? {
        let granted = guilds::member_permissions(pool, guild.id, user.id).await?;
        if !granted.grants(Permissions::MANAGE_GUILD) {
            continue;
        }
        choices.push(InstallableGuild {
            installed: guilds::is_member(pool, guild.id, record.bot_user_id).await?,
            id: guild.id,
            name: guild.name,
            icon_url: guild.icon_url,
        });
    }
    Ok(Json(InstallPreview {
        id: record.id,
        name: record.name.clone(),
        description: record.description.clone(),
        icon_url: bot.avatar_url.clone(),
        bot,
        guilds: choices,
        reads_messages: Some(record.intents.contains(Intents::MESSAGE_CONTENT)),
        integration_types: record.integration_types.clone(),
        personal: personal_preview(&state, user.id, record.id).await?,
        verified: applications::identity(pool, record.id)
            .await?
            .is_some_and(|known| known.verified),
    }))
}

pub(super) async fn personal_preview(
    state: &AppState,
    user_id: UserId,
    application_id: ApplicationId,
) -> AppResult<Option<PersonalInstallPreview>> {
    let pool = &state.db.pool;
    if !user_apps::offers_personal_install(pool, application_id).await? {
        return Ok(None);
    }
    let Some(client) = rcord_db::repos::oauth::client(pool, application_id).await? else {
        return Ok(None);
    };
    Ok(Some(PersonalInstallPreview {
        account_id: user_id,
        verified: client.verified,
        installed: user_apps::is_installed(pool, user_id, application_id).await?,
    }))
}

pub async fn install(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
    Json(body): Json<InstallRequest>,
) -> AppResult<Json<ApplicationInstall>> {
    install_for(
        &state,
        user.id,
        application_id,
        body.guild_id,
        Accord {
            permissions: Some(body.permissions),
            shown: body.shown.as_ref(),
        },
    )
    .await
    .map(Json)
}

pub(super) struct Accord<'a> {
    pub permissions: Option<Permissions>,
    pub shown: Option<&'a ShownApplication>,
}

pub(super) async fn install_for(
    state: &AppState,
    user_id: UserId,
    application_id: u64,
    guild_id: GuildId,
    accord: Accord<'_>,
) -> AppResult<ApplicationInstall> {
    state.throttle(
        &format!("application-install:{user_id}"),
        INSTALL_LIMIT,
        INSTALL_WINDOW,
    )?;
    let record = installable(state, application_id).await?;
    let pool = &state.db.pool;
    super::guilds::require_permission(state, guild_id, user_id, Permissions::MANAGE_GUILD).await?;
    if !record
        .integration_types
        .contains(&IntegrationType::GuildInstall)
    {
        return Err(AppError::BadRequest(
            "this application is installed by a person, not in a server".into(),
        ));
    }
    if moderation::is_banned(pool, guild_id, record.bot_user_id).await? {
        return Err(AppError::Forbidden);
    }
    if rcord_db::repos::official_bot::is_official(pool, record.bot_user_id).await? {
        rcord_db::repos::official_bot::opt_in(pool, guild_id).await?;
    }
    if guilds::is_member(pool, guild_id, record.bot_user_id).await? {
        let role_id = applications::install(pool, guild_id, record.id)
            .await?
            .and_then(|install| install.role_id);
        return describe_install(state, &record, guild_id, role_id).await;
    }
    let seat = Seat {
        guild_id,
        authority: user_id,
        actor: user_id,
        permissions: accord
            .permissions
            .ok_or_else(super::guide::settings_changed)?,
        shown: accord.shown,
    };
    let role_id = seat_bot(state, &record, seat).await?;
    describe_install(state, &record, guild_id, role_id).await
}

struct Seat<'a> {
    guild_id: GuildId,
    authority: UserId,
    actor: UserId,
    permissions: Permissions,
    shown: Option<&'a ShownApplication>,
}

async fn seat_bot(
    state: &AppState,
    record: &ApplicationRecord,
    seat: Seat<'_>,
) -> AppResult<Option<RoleId>> {
    let pool = &state.db.pool;
    let guild_id = seat.guild_id;
    let guild = guilds::get(pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let role = application_role(
        state,
        guild_id,
        seat.authority,
        &record.name,
        seat.permissions,
    )
    .await?;
    let seating = applications::seat(
        pool,
        applications::Seat {
            bot_user_id: record.bot_user_id,
            role: &role,
            install: &InstallRecord {
                guild_id,
                application_id: record.id,
                role_id: Some(role.id),
                installed_at: now(),
            },
            installed_by: seat.actor,
            shown: seat.shown,
        },
    )
    .await?;
    match seating {
        Seating::Seated => {}
        Seating::Already => {
            let known = applications::install(pool, guild_id, record.id).await?;
            return Ok(known.and_then(|install| install.role_id));
        }
        Seating::ReadAgain => return Err(super::guide::settings_changed()),
        Seating::Banned => return Err(AppError::Forbidden),
        Seating::ApplicationRequired => return Err(super::arrivals::application_required()),
    }
    announce_application_role(state, &role);
    announce_membership(state, record.bot_user_id, &guild).await;
    let bot = bot_user(state, record).await?;
    announce_arrival(state, guild_id, bot).await;
    announce_member_state(state, guild_id, record.bot_user_id).await?;
    Audit::new(guild_id, seat.actor, AuditActionType::BotAdd)
        .target(record.bot_user_id)
        .changes(serde_json::json!({
            "application_id": record.id,
            "role_id": role.id,
            "permissions": role.permissions,
        }))
        .record(state)
        .await;
    Ok(Some(role.id))
}

pub(crate) async fn seat_official(
    state: &AppState,
    official: rcord_db::repos::official_bot::OfficialBot,
    guild_id: GuildId,
    actor: UserId,
) -> AppResult<bool> {
    let pool = &state.db.pool;
    if guilds::is_member(pool, guild_id, official.bot_user_id).await?
        || rcord_db::repos::official_bot::opted_out(pool, guild_id).await?
        || moderation::is_banned(pool, guild_id, official.bot_user_id).await?
    {
        return Ok(false);
    }
    let record = applications::get(pool, official.application_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let guild = guilds::get(pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let seat = Seat {
        guild_id,
        authority: guild.owner_id,
        actor,
        permissions: crate::official_bot::ROLE_PERMISSIONS,
        shown: None,
    };
    seat_bot(state, &record, seat).await?;
    Ok(true)
}

pub async fn after_departure(state: &AppState, guild_id: GuildId, user_id: UserId) {
    let record = match applications::by_bot_user(&state.db.pool, user_id).await {
        Ok(Some(record)) => record,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(%error, "departed application could not be looked up");
            return;
        }
    };
    state
        .interactions
        .forget_bot_in_guild(record.bot_user_id, guild_id);
    state.bot_voice.revoke_seat(record.bot_user_id, guild_id);
    match rcord_db::repos::official_bot::is_official(&state.db.pool, record.bot_user_id).await {
        Ok(true) => {
            if let Err(error) =
                rcord_db::repos::official_bot::opt_out(&state.db.pool, guild_id, None, now()).await
            {
                tracing::warn!(%error, "official bot opt-out could not be recorded");
            }
        }
        Ok(false) => {}
        Err(error) => tracing::warn!(%error, "official bot could not be looked up"),
    }
    match applications::forget_install(&state.db.pool, guild_id, record.id).await {
        Ok(Some(role_id)) => drop_application_role(state, guild_id, role_id).await,
        Ok(None) => {}
        Err(error) => tracing::warn!(%error, "application install could not be forgotten"),
    }
    announce_commands(state, &[guild_id], record.id);
}
