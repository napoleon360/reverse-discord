use super::channels::shown_rooms;
use super::guilds::{announce_membership, require_permission};
use super::safety::refusal;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::automations::Identity;
use rcord_db::repos::templates::{self, Blueprint, GuildSnapshot, StagedChannel};
use rcord_db::repos::{instance, safety};
use rcord_proto::application::bot_username;
use rcord_proto::automation::{Automation, AutomationTrigger, AUTOMATION_AUTHOR_NAME};
use rcord_proto::automod::{validated_actions, AutomodAction, AutomodRule};
use rcord_proto::ids::{GuildId, Snowflake};
use rcord_proto::moderation::TIMEOUT_DURATIONS;
use rcord_proto::rest::{Channel, Guild, Role};
use rcord_proto::safety::{PROTECTED_ACCOUNT, PROTECTED_ACCOUNT_CODE};
use rcord_proto::template::{
    parse_template, Remap, ServerTemplate, TemplateAutomation, TemplateAutomodRule,
    TemplateChannel, TemplateGuild, TemplateOverwrite, TemplateRole, TEMPLATE_EVERYONE,
    TEMPLATE_FORMAT, TEMPLATE_INVALID_CODE, TEMPLATE_MAX_BYTES,
};
use rcord_proto::{ChannelOverwrite, OverwriteTarget, Permissions, ProtoError};
use std::collections::HashMap;
use std::time::Duration;

const EXPORT_LIMIT: u32 = 10;
const EXPORT_WINDOW: Duration = Duration::from_secs(60);
const IMPORT_LIMIT: u32 = 5;
const IMPORT_WINDOW: Duration = Duration::from_secs(600);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/template", get(export))
        .route(
            "/guilds/from-template",
            post(import).layer(DefaultBodyLimit::max(TEMPLATE_MAX_BYTES)),
        )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn invalid(message: String) -> AppError {
    AppError::Proto(ProtoError::new(TEMPLATE_INVALID_CODE, message))
}

struct Refs {
    everyone: GuildId,
    ids: HashMap<Snowflake, Snowflake>,
}

impl Refs {
    fn role(&self, role_id: Snowflake) -> Option<Snowflake> {
        if role_id == self.everyone {
            Some(TEMPLATE_EVERYONE)
        } else {
            self.ids.get(&role_id).copied()
        }
    }

    fn known(&self, id: Snowflake) -> Option<Snowflake> {
        self.ids.get(&id).copied()
    }
}

fn exported_automod(rule: &AutomodRule, refs: &Refs) -> Option<TemplateAutomodRule> {
    let actions: Vec<AutomodAction> = rule
        .actions
        .iter()
        .filter_map(|action| match action {
            AutomodAction::SendAlert { channel_id } => refs
                .known(*channel_id)
                .map(|channel_id| AutomodAction::SendAlert { channel_id }),
            other => Some(other.clone()),
        })
        .collect();
    validated_actions(rule.trigger_type, &actions, &TIMEOUT_DURATIONS).ok()?;
    Some(TemplateAutomodRule {
        name: rule.name.clone(),
        enabled: rule.enabled,
        trigger_type: rule.trigger_type,
        trigger_metadata: rule.trigger_metadata.clone(),
        actions,
        exempt_role_ids: rule
            .exempt_role_ids
            .iter()
            .filter_map(|role_id| refs.role(*role_id))
            .collect(),
        exempt_channel_ids: rule
            .exempt_channel_ids
            .iter()
            .filter_map(|channel_id| refs.known(*channel_id))
            .collect(),
    })
}

fn exported_automation(automation: &Automation, refs: &Refs) -> Option<TemplateAutomation> {
    if matches!(automation.trigger, AutomationTrigger::ReactionAdd { .. }) {
        return None;
    }
    if let AutomationTrigger::KeywordMatch {
        channel_id: Some(channel_id),
        ..
    } = &automation.trigger
    {
        refs.known(*channel_id)?;
    }
    let inverse = Remap {
        everyone: TEMPLATE_EVERYONE,
        ids: refs.ids.clone(),
    };
    let actions = inverse.automation_actions(&automation.actions);
    let complete = automation
        .actions
        .iter()
        .zip(&actions)
        .all(|(before, after)| {
            before
                .role_id()
                .is_none_or(|role_id| refs.known(role_id).is_some())
                && before.target_channel().is_some() == after.target_channel().is_some()
        });
    complete.then(|| TemplateAutomation {
        name: automation.name.clone(),
        enabled: automation.enabled,
        trigger: inverse.automation_trigger(&automation.trigger),
        actions,
        cooldown_secs: Some(automation.cooldown_secs),
    })
}

pub fn template_of(snapshot: &GuildSnapshot, exported_at: i64) -> ServerTemplate {
    let everyone = Role::everyone_id(snapshot.guild.id);
    let mut roles: Vec<&Role> = snapshot
        .roles
        .iter()
        .filter(|role| role.id != everyone)
        .collect();
    roles.sort_by_key(|role| (role.position, role.id));
    let mut refs = Refs {
        everyone,
        ids: HashMap::new(),
    };
    let mut next = TEMPLATE_EVERYONE.as_u64() + 1;
    for role in &roles {
        refs.ids.insert(role.id, Snowflake::from_u64(next));
        next += 1;
    }
    for staged in &snapshot.channels {
        refs.ids
            .insert(staged.channel.id, Snowflake::from_u64(next));
        next += 1;
    }
    let everyone_permissions = snapshot
        .roles
        .iter()
        .find(|role| role.id == everyone)
        .map_or_else(Permissions::everyone_default, |role| role.permissions);
    let channels = snapshot
        .channels
        .iter()
        .filter_map(|staged| {
            let channel = &staged.channel;
            let id = refs.known(channel.id)?;
            let overwrites = snapshot
                .overwrites
                .iter()
                .filter(|overwrite| {
                    overwrite.channel_id == channel.id
                        && overwrite.target_kind == OverwriteTarget::Role
                })
                .filter_map(|overwrite| {
                    Some(TemplateOverwrite {
                        role_id: refs.role(overwrite.target_id)?,
                        allow: overwrite.allow,
                        deny: overwrite.deny,
                    })
                })
                .collect();
            Some(TemplateChannel {
                id,
                name: channel.name.clone(),
                kind: channel.kind,
                parent_id: channel.parent_id.and_then(|parent| refs.known(parent)),
                position: channel.position,
                topic: channel.topic.clone(),
                slowmode_secs: channel.slowmode_secs,
                user_limit: channel.user_limit,
                voice_encrypted: channel.voice_encrypted,
                nsfw: channel.nsfw,
                stage_topic: staged.stage_topic.clone(),
                overwrites,
            })
        })
        .collect();
    ServerTemplate {
        format: TEMPLATE_FORMAT.to_string(),
        exported_at,
        guild: TemplateGuild {
            name: snapshot.guild.name.clone(),
            description: snapshot.description.clone(),
            everyone_permissions,
        },
        roles: roles
            .iter()
            .filter_map(|role| {
                Some(TemplateRole {
                    id: refs.known(role.id)?,
                    name: role.name.clone(),
                    permissions: role.permissions,
                    color: role.color,
                    color_secondary: role.color_secondary,
                    style: role.style,
                    hoist: role.hoist,
                    mentionable: role.mentionable,
                })
            })
            .collect(),
        channels,
        automod_rules: snapshot
            .automod_rules
            .iter()
            .filter_map(|rule| exported_automod(rule, &refs))
            .collect(),
        automations: snapshot
            .automations
            .iter()
            .filter_map(|automation| exported_automation(automation, &refs))
            .collect(),
    }
}

async fn export(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<ServerTemplate>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    state.throttle(
        &format!("template-export:{}", user.id),
        EXPORT_LIMIT,
        EXPORT_WINDOW,
    )?;
    let mut snapshot = templates::snapshot(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let shown = shown_rooms(&state, guild_id, user.id).await?;
    snapshot
        .channels
        .retain(|staged| shown.contains(&staged.channel.id));
    Ok(Json(template_of(&snapshot, now())))
}

struct Planned {
    guild: Guild,
    roles: Vec<Role>,
    channels: Vec<StagedChannel>,
    overwrites: Vec<ChannelOverwrite>,
    automod_rules: Vec<AutomodRule>,
    automations: Vec<Automation>,
}

async fn planned(state: &AppState, template: ServerTemplate, owner: Snowflake) -> Planned {
    let guild_id = state.next_id().await;
    let mut ids = HashMap::new();
    for role in &template.roles {
        ids.insert(role.id, state.next_id().await);
    }
    for channel in &template.channels {
        ids.insert(channel.id, state.next_id().await);
    }
    let remap = Remap {
        everyone: guild_id,
        ids,
    };
    let stamp = now();
    let guild = Guild {
        id: guild_id,
        name: template.guild.name.clone(),
        owner_id: owner,
        icon_url: None,
        banner_url: None,
        summaries_enabled: false,
        summaries_adult_rooms: false,
    };
    let upgraded = soundboard_upgrade(&template);
    let mut roles = vec![Role {
        permissions: upgraded(template.guild.everyone_permissions),
        ..Role::everyone(guild_id)
    }];
    for (index, role) in template.roles.iter().enumerate() {
        roles.push(Role {
            id: remap.role(role.id),
            guild_id,
            name: role.name.clone(),
            permissions: upgraded(role.permissions),
            position: i32::try_from(index + 1).unwrap_or(i32::MAX),
            color: role.color,
            color_secondary: role.color_secondary,
            style: role.style,
            hoist: role.hoist,
            mentionable: role.mentionable,
        });
    }
    let mut channels = Vec::new();
    let mut overwrites = Vec::new();
    for entry in &template.channels {
        let Some(id) = remap.channel(entry.id) else {
            continue;
        };
        channels.push(StagedChannel {
            channel: Channel {
                id,
                guild_id,
                name: entry.name.clone(),
                kind: entry.kind,
                parent_id: entry.parent_id.and_then(|parent| remap.channel(parent)),
                position: entry.position,
                topic: entry.topic.clone(),
                slowmode_secs: entry.slowmode_secs,
                user_limit: entry.user_limit,
                voice_status: String::new(),
                is_temp_voice_generator: false,
                temp_voice_owner_id: None,
                is_announcement: false,
                default_spoiler: false,
                permission_overwrites: Vec::new(),
                summaries_disabled: false,
                voice_encrypted: entry.voice_encrypted,
                nsfw: entry.nsfw,
                public_web: false,
            },
            stage_topic: entry.stage_topic.clone(),
        });
        for overwrite in &entry.overwrites {
            overwrites.push(ChannelOverwrite {
                channel_id: id,
                target_id: remap.role(overwrite.role_id),
                target_kind: OverwriteTarget::Role,
                allow: overwrite.allow,
                deny: overwrite.deny,
            });
        }
    }
    let mut automod_rules = Vec::new();
    for rule in &template.automod_rules {
        automod_rules.push(AutomodRule {
            id: state.next_id().await,
            guild_id,
            name: rule.name.clone(),
            enabled: rule.enabled,
            trigger_type: rule.trigger_type,
            trigger_metadata: rule.trigger_metadata.clone(),
            actions: remap.automod_actions(&rule.actions),
            exempt_role_ids: rule
                .exempt_role_ids
                .iter()
                .map(|role_id| remap.role(*role_id))
                .collect(),
            exempt_channel_ids: rule
                .exempt_channel_ids
                .iter()
                .filter_map(|channel_id| remap.channel(*channel_id))
                .collect(),
            creator_id: Some(owner),
            outside_ack: None,
            created_at: stamp,
            updated_at: stamp,
        });
    }
    let mut automations = Vec::new();
    for automation in &template.automations {
        automations.push(Automation {
            id: state.next_id().await,
            guild_id,
            name: automation.name.clone(),
            enabled: automation.enabled,
            trigger: remap.automation_trigger(&automation.trigger),
            actions: remap.automation_actions(&automation.actions),
            cooldown_secs: automation.cooldown_secs.unwrap_or_default(),
            created_by: Some(owner),
            created_at: stamp,
        });
    }
    Planned {
        guild,
        roles,
        channels,
        overwrites,
        automod_rules,
        automations,
    }
}

async fn import(
    State(state): State<AppState>,
    user: AuthUser,
    body: Bytes,
) -> AppResult<Json<Guild>> {
    let template = parse_template(&body).map_err(invalid)?;
    if template.channels.iter().any(|channel| channel.nsfw)
        && safety::is_protected(&state.db.pool, user.id).await?
    {
        return Err(refusal(PROTECTED_ACCOUNT_CODE, PROTECTED_ACCOUNT));
    }
    let settings = instance::settings(&state.db.pool).await?;
    if let Some(limit) = settings.max_guilds_per_user {
        if instance::owned_guild_count(&state.db.pool, user.id).await? >= limit {
            return Err(AppError::BadRequest(format!(
                "this instance allows at most {limit} servers per user"
            )));
        }
    }
    state.throttle(
        &format!("template-import:{}", user.id),
        IMPORT_LIMIT,
        IMPORT_WINDOW,
    )?;
    let description = template.guild.description.clone();
    let plan = planned(&state, template, user.id).await;
    let identity_id = state.next_id().await;
    let username = bot_username(AUTOMATION_AUTHOR_NAME, identity_id.as_u64());
    templates::create(
        &state.db.pool,
        &Blueprint {
            guild: &plan.guild,
            description: &description,
            roles: &plan.roles,
            channels: &plan.channels,
            overwrites: &plan.overwrites,
            automod_rules: &plan.automod_rules,
            automations: &plan.automations,
            identity: Identity {
                user_id: identity_id,
                username: &username,
                display_name: AUTOMATION_AUTHOR_NAME,
            },
        },
    )
    .await?;
    announce_membership(&state, user.id, &plan.guild).await;
    crate::official_bot::welcome(&state, plan.guild.id).await;
    Ok(Json(plan.guild))
}

fn soundboard_upgrade(template: &ServerTemplate) -> impl Fn(Permissions) -> Permissions {
    let legacy = !template
        .guild
        .everyone_permissions
        .contains(Permissions::USE_SOUNDBOARD)
        && template
            .roles
            .iter()
            .all(|role| !role.permissions.contains(Permissions::USE_SOUNDBOARD));
    move |permissions| {
        if legacy && permissions.contains(Permissions::SPEAK) {
            permissions | Permissions::USE_SOUNDBOARD
        } else {
            permissions
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::automation::AutomationAction;
    use rcord_proto::automod::{AutomodTrigger, AutomodTriggerMetadata};
    use rcord_proto::rest::ChannelType;
    use rcord_proto::template::validated_template;

    fn bare_template(everyone: Permissions, role: Permissions) -> ServerTemplate {
        ServerTemplate {
            format: TEMPLATE_FORMAT.to_string(),
            exported_at: 0,
            guild: rcord_proto::template::TemplateGuild {
                name: "Atelier".into(),
                description: String::new(),
                everyone_permissions: everyone,
            },
            roles: vec![rcord_proto::template::TemplateRole {
                id: Snowflake::from_u64(1),
                name: "Voix".into(),
                permissions: role,
                color: 0,
                color_secondary: None,
                style: rcord_proto::role_style::RoleStyle::Solid,
                hoist: false,
                mentionable: true,
            }],
            channels: Vec::new(),
            automod_rules: Vec::new(),
            automations: Vec::new(),
        }
    }

    #[test]
    fn templates_older_than_the_soundboard_right_grant_it_to_speakers_only() {
        let legacy = bare_template(
            Permissions::VIEW_CHANNEL | Permissions::SPEAK,
            Permissions::MANAGE_MESSAGES,
        );
        let upgraded = soundboard_upgrade(&legacy);
        assert!(upgraded(legacy.guild.everyone_permissions).contains(Permissions::USE_SOUNDBOARD));
        assert_eq!(
            upgraded(Permissions::MANAGE_MESSAGES),
            Permissions::MANAGE_MESSAGES
        );
        let current = bare_template(
            Permissions::VIEW_CHANNEL | Permissions::SPEAK,
            Permissions::SPEAK | Permissions::USE_SOUNDBOARD,
        );
        let kept = soundboard_upgrade(&current);
        assert_eq!(
            kept(current.guild.everyone_permissions),
            Permissions::VIEW_CHANNEL | Permissions::SPEAK
        );
    }

    #[test]
    fn a_snapshot_exports_to_a_template_that_validates_without_identifiers() {
        let guild_id = Snowflake::from_u64(7_770_000_900);
        let category = Channel::new(
            Snowflake::from_u64(7_770_000_910),
            guild_id,
            "Infos",
            ChannelType::Category,
            None,
            0,
        );
        let text = Channel::new(
            Snowflake::from_u64(7_770_000_911),
            guild_id,
            "général",
            ChannelType::Text,
            Some(category.id),
            1,
        );
        let moderator = Role {
            id: Snowflake::from_u64(7_770_000_920),
            guild_id,
            name: "Modo".into(),
            permissions: Permissions::MANAGE_MESSAGES,
            position: 3,
            color: 0x112233,
            color_secondary: None,
            style: rcord_proto::role_style::RoleStyle::Solid,
            hoist: false,
            mentionable: true,
        };
        let snapshot = GuildSnapshot {
            guild: Guild {
                id: guild_id,
                name: "Source".into(),
                owner_id: Snowflake::from_u64(1),
                icon_url: Some("/avatars/secret.png".into()),
                banner_url: None,
                summaries_enabled: false,
                summaries_adult_rooms: false,
            },
            description: "Desc".into(),
            roles: vec![moderator.clone(), Role::everyone(guild_id)],
            channels: vec![
                StagedChannel {
                    channel: category.clone(),
                    stage_topic: String::new(),
                },
                StagedChannel {
                    channel: text.clone(),
                    stage_topic: String::new(),
                },
            ],
            overwrites: vec![
                ChannelOverwrite {
                    channel_id: text.id,
                    target_id: guild_id,
                    target_kind: OverwriteTarget::Role,
                    allow: Permissions::empty(),
                    deny: Permissions::SEND_MESSAGES,
                },
                ChannelOverwrite {
                    channel_id: text.id,
                    target_id: Snowflake::from_u64(7_770_000_077),
                    target_kind: OverwriteTarget::Member,
                    allow: Permissions::SEND_MESSAGES,
                    deny: Permissions::empty(),
                },
            ],
            automod_rules: vec![AutomodRule {
                id: Snowflake::from_u64(7_770_000_930),
                guild_id,
                name: "Mots".into(),
                enabled: true,
                trigger_type: AutomodTrigger::Keyword,
                trigger_metadata: AutomodTriggerMetadata {
                    keywords: vec!["zut".into()],
                    ..AutomodTriggerMetadata::default()
                },
                actions: vec![
                    AutomodAction::BlockMessage,
                    AutomodAction::SendAlert {
                        channel_id: text.id,
                    },
                ],
                exempt_role_ids: vec![moderator.id],
                exempt_channel_ids: vec![],
                creator_id: Some(Snowflake::from_u64(1)),
                outside_ack: Some(4),
                created_at: 1,
                updated_at: 1,
            }],
            automations: vec![
                Automation {
                    id: Snowflake::from_u64(7_770_000_940),
                    guild_id,
                    name: "Accueil".into(),
                    enabled: true,
                    trigger: AutomationTrigger::MemberJoin,
                    actions: vec![AutomationAction::AssignRole {
                        role_id: moderator.id,
                    }],
                    cooldown_secs: 0,
                    created_by: Some(Snowflake::from_u64(1)),
                    created_at: 1,
                },
                Automation {
                    id: Snowflake::from_u64(7_770_000_941),
                    guild_id,
                    name: "Réaction".into(),
                    enabled: true,
                    trigger: AutomationTrigger::ReactionAdd {
                        channel_id: text.id,
                        message_id: Snowflake::from_u64(7_770_000_999),
                        emoji: "👍".into(),
                        remove_on_unreact: true,
                    },
                    actions: vec![AutomationAction::AssignRole {
                        role_id: moderator.id,
                    }],
                    cooldown_secs: 0,
                    created_by: None,
                    created_at: 1,
                },
            ],
        };
        let template = template_of(&snapshot, 42);
        let wire = serde_json::to_string(&template).expect("json");
        for leaked in ["7770000", "secret.png"] {
            assert!(!wire.contains(leaked), "{leaked} leaked into {wire}");
        }
        assert_eq!(template.roles.len(), 1);
        assert_eq!(template.channels.len(), 2);
        assert_eq!(template.channels[1].overwrites.len(), 1);
        assert_eq!(
            template.channels[1].overwrites[0].role_id,
            TEMPLATE_EVERYONE
        );
        assert_eq!(
            template.channels[1].parent_id,
            Some(template.channels[0].id)
        );
        assert_eq!(template.automations.len(), 1);
        assert_eq!(
            template.automod_rules[0].exempt_role_ids,
            vec![template.roles[0].id]
        );
        let checked = validated_template(template.clone()).expect("exported template validates");
        assert_eq!(checked.automod_rules.len(), 1);
    }
}
