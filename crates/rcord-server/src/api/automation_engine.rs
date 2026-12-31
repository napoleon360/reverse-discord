use super::audit::Audit;
use super::dms::deliver_from_automation;
use super::messages::post_as_webhook;
use super::roles::{may_delegate_role, set_member_role, ChannelAccess};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use rcord_db::repos::reactions::{self, Board};
use rcord_db::repos::{automations, channels, guilds, users};
use rcord_proto::application::{ApplicationCommand, AvailableCommand};
use rcord_proto::automation::{
    render, Automation, AutomationAction, AutomationTrigger, TriggerKind, Variables,
    AUTOMATION_AUTHOR_NAME, AUTOMATION_COOLDOWN, AUTOMATION_COOLDOWN_CODE,
    AUTOMATION_OUTPUT_MAX_CHARS, AUTOMATION_TITLE_MAX_CHARS,
};
use rcord_proto::automod::keyword_hit;
use rcord_proto::gateway::{MessageCreate, MESSAGE_CREATE};
use rcord_proto::ids::{ChannelId, CommandId, GuildId, InteractionId, MessageId, UserId};
use rcord_proto::interaction::{
    AppMessage, EmbedFooter, InteractionAccepted, MessageInteraction, OptionValue, RichEmbed,
    RICH_DESCRIPTION_MAX_CHARS,
};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{Channel, ChannelType, Guild, Message, User};
use rcord_proto::ProtoError;
use std::hash::{Hash, Hasher};
use std::time::Duration;

const AUDIT_BURST: u32 = 3;
const AUDIT_WINDOW: Duration = Duration::from_secs(10);
const REACTION_TURN_STRIPES: usize = 64;

#[derive(Default)]
struct Report {
    done: Vec<&'static str>,
    skipped: Vec<String>,
}

struct Run<'a> {
    rule: &'a Automation,
    guild: &'a Guild,
    identity: UserId,
    member: &'a User,
    channel: Option<&'a Channel>,
    interaction: Option<MessageInteraction>,
}

fn shown_name(user: &User) -> String {
    user.display_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&user.username)
        .to_string()
}

fn cooled(state: &AppState, rule: &Automation, member: UserId) -> bool {
    if rule.cooldown_secs == 0 {
        return true;
    }
    let key = if rule.trigger.kind().cools_per_member() {
        format!("automation-run:{}:{member}", rule.id)
    } else {
        format!("automation-run:{}", rule.id)
    };
    state
        .rate_limiter
        .allow(&key, 1, Duration::from_secs(u64::from(rule.cooldown_secs)))
}

fn app_part(rule: &Automation, interaction: Option<MessageInteraction>) -> AppMessage {
    AppMessage {
        automation_id: Some(rule.id),
        author_name: Some(AUTOMATION_AUTHOR_NAME.into()),
        interaction,
        ..AppMessage::default()
    }
}

async fn target_channel(
    state: &AppState,
    guild_id: GuildId,
    wanted: Option<ChannelId>,
    fallback: Option<&Channel>,
) -> AppResult<Option<Channel>> {
    let channel = match wanted {
        Some(channel_id) => channels::get(&state.db.pool, channel_id).await?,
        None => fallback.cloned(),
    };
    Ok(channel.filter(|channel| channel.guild_id == guild_id && channel.kind == ChannelType::Text))
}

async fn change_role(
    state: &AppState,
    run: &Run<'_>,
    role_id: rcord_proto::ids::RoleId,
    granted: bool,
) -> Result<bool, String> {
    let guild_id = run.guild.id;
    let role = rcord_db::repos::roles::get(&state.db.pool, guild_id, role_id)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("role {role_id} no longer exists"))?;
    let creator = run
        .rule
        .created_by
        .ok_or_else(|| "the automation has no author any more".to_string())?;
    let allowed = may_delegate_role(state, guild_id, creator, &role)
        .await
        .map_err(|error| error.to_string())?;
    if !allowed {
        return Err(format!(
            "role {} is above the author of the automation",
            role.name
        ));
    }
    set_member_role(state, guild_id, run.member.id, role.id, granted)
        .await
        .map_err(|error| error.to_string())
}

async fn send(
    state: &AppState,
    run: &Run<'_>,
    wanted: Option<ChannelId>,
    content: String,
    embeds: Vec<RichEmbed>,
) -> Result<(), String> {
    let channel = target_channel(state, run.guild.id, wanted, run.channel)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "the target channel no longer exists".to_string())?;
    let creator = run
        .rule
        .created_by
        .ok_or_else(|| "the automation has no author any more".to_string())?;
    let granted = rcord_db::repos::roles::channel_permissions(
        &state.db.pool,
        channel.guild_id,
        channel.id,
        creator,
    )
    .await
    .map_err(|error| error.to_string())?
    .unwrap_or(rcord_proto::Permissions::empty());
    let writes = rcord_proto::Permissions::VIEW_CHANNEL | rcord_proto::Permissions::SEND_MESSAGES;
    if !granted.contains(writes) {
        return Err(format!(
            "the author of the automation cannot write in {}",
            channel.name
        ));
    }
    let app = AppMessage {
        embeds,
        ..app_part(run.rule, run.interaction.clone())
    };
    post_as_webhook(state, &channel, run.identity, &content, app)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

async fn whisper(state: &AppState, run: &Run<'_>, content: String) -> Result<(), String> {
    let channel = run
        .channel
        .ok_or_else(|| "an ephemeral reply needs the command channel".to_string())?;
    let message = Message {
        author_bot: true,
        app: Some(Box::new(AppMessage {
            ephemeral: true,
            ..app_part(run.rule, run.interaction.clone())
        })),
        ..Message::plain(state.next_id().await, channel.id, run.identity, content)
    };
    let _ = state.events.send(GatewayEvent::user(
        run.member.id,
        MESSAGE_CREATE,
        GatewayEvent::payload(&MessageCreate::new(run.guild.id, &message)),
    ));
    Ok(())
}

fn embed_of(
    title: &str,
    description: &str,
    color: Option<u32>,
    variables: &Variables,
) -> RichEmbed {
    let description = render(description, variables, RICH_DESCRIPTION_MAX_CHARS);
    RichEmbed {
        title: Some(render(title, variables, AUTOMATION_TITLE_MAX_CHARS)),
        description: (!description.is_empty()).then_some(description),
        color,
        footer: Some(EmbedFooter {
            text: AUTOMATION_AUTHOR_NAME.into(),
            icon_url: None,
        }),
        ..RichEmbed::default()
    }
}

async fn execute(state: &AppState, run: &Run<'_>, reversed: bool) -> Report {
    let mut report = Report::default();
    let member_count = guilds::member_ids(&state.db.pool, run.guild.id)
        .await
        .map(|members| members.len())
        .unwrap_or_default();
    let variables = Variables {
        user_id: run.member.id,
        username: shown_name(run.member),
        server: run.guild.name.clone(),
        member_count,
    };
    for action in &run.rule.actions {
        let outcome = match action {
            AutomationAction::AssignRole { role_id } => {
                change_role(state, run, *role_id, !reversed)
                    .await
                    .map(|_| ())
            }
            AutomationAction::RemoveRole { role_id } => change_role(state, run, *role_id, reversed)
                .await
                .map(|_| ()),
            _ if reversed => continue,
            AutomationAction::SendMessage {
                channel_id,
                content,
            } => {
                let text = render(content, &variables, AUTOMATION_OUTPUT_MAX_CHARS);
                send(state, run, *channel_id, text, Vec::new()).await
            }
            AutomationAction::SendEmbed {
                channel_id,
                title,
                description,
                color,
            } => {
                let embed = embed_of(title, description, *color, &variables);
                send(state, run, *channel_id, String::new(), vec![embed]).await
            }
            AutomationAction::ReplyEphemeral { content } => {
                let text = render(content, &variables, AUTOMATION_OUTPUT_MAX_CHARS);
                whisper(state, run, text).await
            }
            AutomationAction::SendWelcomeDm { content } => {
                let text = render(content, &variables, AUTOMATION_OUTPUT_MAX_CHARS);
                match deliver_from_automation(state, run.identity, run.member.id, text).await {
                    Ok(true) => Ok(()),
                    Ok(false) => Err("the member does not accept this direct message".into()),
                    Err(error) => Err(error.to_string()),
                }
            }
        };
        match outcome {
            Ok(()) => report.done.push(action.kind()),
            Err(reason) => report.skipped.push(format!("{}: {reason}", action.kind())),
        }
    }
    report
}

async fn record(state: &AppState, run: &Run<'_>, report: &Report, reversed: bool) {
    if report.done.is_empty() && report.skipped.is_empty() {
        return;
    }
    let key = format!("automation-audit:{}:{}", run.rule.id, run.member.id);
    if !state.rate_limiter.allow(&key, AUDIT_BURST, AUDIT_WINDOW) {
        return;
    }
    Audit::system(run.guild.id, AuditActionType::AutomationRun)
        .target(run.member.id)
        .changes(serde_json::json!({
            "automation_id": run.rule.id,
            "name": run.rule.name,
            "trigger": run.rule.trigger.kind(),
            "reversed": reversed,
            "channel_id": run.channel.map(|channel| channel.id),
            "actions": report.done,
            "skipped": report.skipped,
        }))
        .record(state)
        .await;
}

struct Scene {
    guild: Guild,
    identity: UserId,
    member: User,
}

async fn scene(state: &AppState, guild_id: GuildId, member_id: UserId) -> AppResult<Option<Scene>> {
    let pool = &state.db.pool;
    let Some(identity) = automations::identity(pool, guild_id).await? else {
        return Ok(None);
    };
    let Some(guild) = guilds::get(pool, guild_id).await? else {
        return Ok(None);
    };
    let Some(member) = users::find_by_id(pool, member_id).await? else {
        return Ok(None);
    };
    if member.bot || !guilds::is_member(pool, guild_id, member_id).await? {
        return Ok(None);
    }
    Ok(Some(Scene {
        guild,
        identity,
        member,
    }))
}

async fn fire(
    state: &AppState,
    scene: &Scene,
    rule: &Automation,
    channel: Option<&Channel>,
    reversed: bool,
) {
    let run = Run {
        rule,
        guild: &scene.guild,
        identity: scene.identity,
        member: &scene.member,
        channel,
        interaction: None,
    };
    let report = execute(state, &run, reversed).await;
    record(state, &run, &report, reversed).await;
}

async fn welcome(state: AppState, guild_id: GuildId, member_id: UserId) -> AppResult<()> {
    let rules = automations::enabled(&state.db.pool, guild_id, TriggerKind::MemberJoin).await?;
    if rules.is_empty() {
        return Ok(());
    }
    let Some(scene) = scene(&state, guild_id, member_id).await? else {
        return Ok(());
    };
    for rule in &rules {
        if cooled(&state, rule, member_id) {
            fire(&state, &scene, rule, None, false).await;
        }
    }
    Ok(())
}

async fn listen(
    state: AppState,
    channel: Channel,
    author: UserId,
    content: String,
) -> AppResult<()> {
    let rules =
        automations::enabled(&state.db.pool, channel.guild_id, TriggerKind::KeywordMatch).await?;
    let matching: Vec<&Automation> = rules
        .iter()
        .filter(|rule| match &rule.trigger {
            AutomationTrigger::KeywordMatch {
                channel_id,
                keywords,
            } => {
                channel_id.is_none_or(|watched| watched == channel.id)
                    && keyword_hit(keywords, &content).is_some()
            }
            _ => false,
        })
        .collect();
    if matching.is_empty() {
        return Ok(());
    }
    let Some(scene) = scene(&state, channel.guild_id, author).await? else {
        return Ok(());
    };
    for rule in matching {
        if author_sees(&state, rule, &channel).await? && cooled(&state, rule, author) {
            fire(&state, &scene, rule, Some(&channel), false).await;
        }
    }
    Ok(())
}

async fn author_sees(state: &AppState, rule: &Automation, channel: &Channel) -> AppResult<bool> {
    let Some(creator) = rule.created_by else {
        return Ok(false);
    };
    let granted = rcord_db::repos::roles::channel_permissions(
        &state.db.pool,
        channel.guild_id,
        channel.id,
        creator,
    )
    .await?;
    Ok(granted.is_some_and(|granted| granted.contains(rcord_proto::Permissions::VIEW_CHANNEL)))
}

async fn react(
    state: AppState,
    channel: Channel,
    message_id: MessageId,
    member_id: UserId,
    emoji: String,
    added: bool,
) -> AppResult<()> {
    let rules =
        automations::enabled(&state.db.pool, channel.guild_id, TriggerKind::ReactionAdd).await?;
    let matching: Vec<&Automation> = rules
        .iter()
        .filter(|rule| match &rule.trigger {
            AutomationTrigger::ReactionAdd {
                channel_id,
                message_id: watched,
                emoji: wanted,
                remove_on_unreact,
            } => {
                *channel_id == channel.id
                    && *watched == message_id
                    && *wanted == emoji
                    && (added || *remove_on_unreact)
            }
            _ => false,
        })
        .collect();
    if matching.is_empty() {
        return Ok(());
    }
    let _turn = reaction_turn(message_id, member_id, &emoji).lock().await;
    let held = reactions::kinds_held(
        &state.db.pool,
        Board::Channel,
        message_id,
        member_id,
        &emoji,
    )
    .await?;
    if (held > 0) != added {
        return Ok(());
    }
    let Some(scene) = scene(&state, channel.guild_id, member_id).await? else {
        return Ok(());
    };
    for rule in matching {
        if !added || cooled(&state, rule, member_id) {
            fire(&state, &scene, rule, Some(&channel), !added).await;
        }
    }
    Ok(())
}

static REACTION_TURNS: [tokio::sync::Mutex<()>; REACTION_TURN_STRIPES] =
    [const { tokio::sync::Mutex::const_new(()) }; REACTION_TURN_STRIPES];

fn reaction_turn(
    message_id: MessageId,
    member_id: UserId,
    emoji: &str,
) -> &'static tokio::sync::Mutex<()> {
    let mut hasher = std::hash::DefaultHasher::new();
    (message_id, member_id, emoji).hash(&mut hasher);
    let stripe = usize::try_from(hasher.finish() % REACTION_TURN_STRIPES as u64).unwrap_or(0);
    &REACTION_TURNS[stripe]
}

fn spawn_logged<F>(task: F)
where
    F: std::future::Future<Output = AppResult<()>> + Send + 'static,
{
    tokio::spawn(async move {
        if let Err(error) = task.await {
            tracing::warn!(%error, "automation could not run");
        }
    });
}

pub(super) fn member_joined(state: &AppState, guild_id: GuildId, member_id: UserId) {
    spawn_logged(welcome(state.clone(), guild_id, member_id));
}

pub(super) fn message_posted(state: &AppState, channel: &Channel, message: &Message) {
    if message.author_bot || message.app.is_some() || message.thread_id.is_some() {
        return;
    }
    spawn_logged(listen(
        state.clone(),
        channel.clone(),
        message.author_id,
        message.content.clone(),
    ));
}

pub(super) fn reaction_changed(
    state: &AppState,
    channel: &Channel,
    message_id: MessageId,
    member_id: UserId,
    emoji: &str,
    added: bool,
) {
    spawn_logged(react(
        state.clone(),
        channel.clone(),
        message_id,
        member_id,
        emoji.to_string(),
        added,
    ));
}

pub(super) async fn slash_rule(
    state: &AppState,
    guild_id: GuildId,
    command_id: CommandId,
) -> AppResult<Option<Automation>> {
    Ok(automations::get(&state.db.pool, guild_id, command_id)
        .await?
        .filter(|rule| rule.enabled && rule.trigger.kind() == TriggerKind::SlashCommand))
}

pub(super) async fn run_slash(
    state: &AppState,
    access: &ChannelAccess,
    invoker: UserId,
    rule: Automation,
    options: &[OptionValue],
) -> AppResult<InteractionAccepted> {
    if let Some(option) = options.first() {
        return Err(AppError::BadRequest(format!(
            "unknown option {} for this command",
            option.name
        )));
    }
    let guild_id = access.channel.guild_id;
    let scene = scene(state, guild_id, invoker)
        .await?
        .ok_or(AppError::NotFound)?;
    if !cooled(state, &rule, invoker) {
        return Err(AppError::Proto(ProtoError::new(
            AUTOMATION_COOLDOWN_CODE,
            AUTOMATION_COOLDOWN,
        )));
    }
    let id: InteractionId = state.next_id().await;
    let name = rule.trigger.command_name().unwrap_or_default().to_string();
    let run = Run {
        rule: &rule,
        guild: &scene.guild,
        identity: scene.identity,
        member: &scene.member,
        channel: Some(&access.channel),
        interaction: Some(MessageInteraction {
            id,
            name,
            user_id: invoker,
            deferred: false,
            context_menu: false,
            personal: false,
            control: None,
        }),
    };
    let report = execute(state, &run, false).await;
    record(state, &run, &report, false).await;
    Ok(InteractionAccepted {
        id,
        application_id: rule.id,
        deadline_ms: 0,
        automation_id: Some(rule.id),
        completed: true,
        personal: false,
    })
}

pub(super) async fn slash_commands(
    state: &AppState,
    guild_id: GuildId,
) -> AppResult<Vec<AvailableCommand>> {
    let rules = automations::enabled(&state.db.pool, guild_id, TriggerKind::SlashCommand).await?;
    Ok(rules
        .into_iter()
        .filter_map(|rule| match rule.trigger {
            AutomationTrigger::SlashCommand { name, description } => Some(AvailableCommand {
                command: ApplicationCommand {
                    id: rule.id,
                    application_id: rule.id,
                    guild_id: Some(guild_id),
                    name,
                    description,
                    options: Vec::new(),
                    kind: rcord_proto::application::CommandType::ChatInput,
                    default_member_permissions: None,
                    contexts: rcord_proto::application::guild_contexts(),
                    integration_types: None,
                },
                application_name: AUTOMATION_AUTHOR_NAME.into(),
                application_icon_url: None,
                automation_id: Some(rule.id),
                personal: false,
            }),
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_render_variables_and_drop_an_empty_description() {
        let variables = Variables {
            user_id: UserId::from_u64(5),
            username: "Bob".into(),
            server: "Atelier".into(),
            member_count: 3,
        };
        let embed = embed_of("Bienvenue {username}", "", Some(0x57F287), &variables);
        assert_eq!(embed.title.as_deref(), Some("Bienvenue Bob"));
        assert_eq!(embed.description, None);
        assert_eq!(embed.color, Some(0x57F287));
        let filled = embed_of("{server}", "Vous êtes {member_count}.", None, &variables);
        assert_eq!(filled.description.as_deref(), Some("Vous êtes 3."));
        let mut named = User::named(UserId::from_u64(5), "bob");
        assert_eq!(shown_name(&named), "bob");
        named.display_name = Some("  Bobby ".into());
        assert_eq!(shown_name(&named), "Bobby");
    }
}
