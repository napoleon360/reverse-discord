use crate::automation::{
    actions_problem, automation_name, cooldown_for, normalized_trigger, AutomationAction,
    AutomationTrigger, AUTOMATIONS_MAX,
};
use crate::automod::{
    rule_name, validated_actions, validated_metadata, AutomodAction, AutomodTrigger,
    AutomodTriggerMetadata, AUTOMOD_AI_RULES_MAX, AUTOMOD_EXEMPT_MAX, AUTOMOD_RULES_MAX,
};
use crate::discovery::DISCOVER_DESCRIPTION_MAX_CHARS;
use crate::ids::{ChannelId, RoleId, Snowflake};
use crate::moderation::TIMEOUT_DURATIONS;
use crate::rest::{
    ChannelType, CHANNEL_POSITION_MAX, CHANNEL_SLOWMODE_MAX_SECS, CHANNEL_TOPIC_MAX_CHARS,
    CHANNEL_USER_LIMIT_MAX, GUILD_CHANNELS_MAX,
};
use crate::role_style::{painted, RoleStyle, ROLE_STYLE_COLORS};
use crate::stage::validated_stage_topic;
use crate::Permissions;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const TEMPLATE_FORMAT: &str = "rcord_template_v1";
pub const TEMPLATE_MAX_BYTES: usize = 512 * 1024;
pub const TEMPLATE_INVALID_CODE: i32 = 40071;
pub const TEMPLATE_NAME_MAX_CHARS: usize = 64;
pub const TEMPLATE_ROLES_MAX: usize = 249;
pub const TEMPLATE_EVERYONE: RoleId = Snowflake::from_u64(1);

fn yes() -> bool {
    true
}

fn is_empty_text(text: &str) -> bool {
    text.is_empty()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerTemplate {
    pub format: String,
    #[serde(default)]
    pub exported_at: i64,
    pub guild: TemplateGuild,
    #[serde(default)]
    pub roles: Vec<TemplateRole>,
    #[serde(default)]
    pub channels: Vec<TemplateChannel>,
    #[serde(default)]
    pub automod_rules: Vec<TemplateAutomodRule>,
    #[serde(default)]
    pub automations: Vec<TemplateAutomation>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateGuild {
    pub name: String,
    #[serde(default, skip_serializing_if = "is_empty_text")]
    pub description: String,
    #[serde(default = "Permissions::empty")]
    pub everyone_permissions: Permissions,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateRole {
    pub id: RoleId,
    pub name: String,
    #[serde(default = "Permissions::empty")]
    pub permissions: Permissions,
    #[serde(default)]
    pub color: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_secondary: Option<u32>,
    #[serde(default, skip_serializing_if = "RoleStyle::is_solid")]
    pub style: RoleStyle,
    #[serde(default)]
    pub hoist: bool,
    #[serde(default = "yes")]
    pub mentionable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateOverwrite {
    pub role_id: RoleId,
    #[serde(default = "Permissions::empty")]
    pub allow: Permissions,
    #[serde(default = "Permissions::empty")]
    pub deny: Permissions,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateChannel {
    pub id: ChannelId,
    pub name: String,
    pub kind: ChannelType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<ChannelId>,
    #[serde(default)]
    pub position: i32,
    #[serde(default, skip_serializing_if = "is_empty_text")]
    pub topic: String,
    #[serde(default)]
    pub slowmode_secs: u32,
    #[serde(default)]
    pub user_limit: u32,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub voice_encrypted: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub nsfw: bool,
    #[serde(default, skip_serializing_if = "is_empty_text")]
    pub stage_topic: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overwrites: Vec<TemplateOverwrite>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateAutomodRule {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub trigger_type: AutomodTrigger,
    #[serde(default)]
    pub trigger_metadata: AutomodTriggerMetadata,
    pub actions: Vec<AutomodAction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exempt_role_ids: Vec<RoleId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exempt_channel_ids: Vec<ChannelId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateAutomation {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub trigger: AutomationTrigger,
    pub actions: Vec<AutomationAction>,
    #[serde(default)]
    pub cooldown_secs: Option<u32>,
}

fn printable_name(label: &str, raw: &str, max: usize) -> Result<String, String> {
    let name = raw.trim();
    let length = name.chars().count();
    if !(1..=max).contains(&length) || name.chars().any(char::is_control) {
        return Err(format!(
            "{label} must contain between 1 and {max} printable characters"
        ));
    }
    Ok(name.to_string())
}

fn bounded_text(label: &str, raw: &str, max: usize) -> Result<String, String> {
    let text = raw.trim();
    if text.chars().count() > max {
        return Err(format!("{label} must contain at most {max} characters"));
    }
    Ok(text.to_string())
}

struct References {
    roles: HashSet<RoleId>,
    channels: HashMap<ChannelId, ChannelType>,
}

impl References {
    fn role(&self, role_id: RoleId, context: &str) -> Result<(), String> {
        if role_id == TEMPLATE_EVERYONE || self.roles.contains(&role_id) {
            Ok(())
        } else {
            Err(format!("{context} names an unknown role"))
        }
    }

    fn assignable_role(&self, role_id: RoleId, context: &str) -> Result<(), String> {
        if self.roles.contains(&role_id) {
            Ok(())
        } else {
            Err(format!("{context} must name a role of the template"))
        }
    }

    fn channel(&self, channel_id: ChannelId, context: &str) -> Result<ChannelType, String> {
        self.channels
            .get(&channel_id)
            .copied()
            .ok_or_else(|| format!("{context} names an unknown channel"))
    }

    fn text_channel(&self, channel_id: ChannelId, context: &str) -> Result<(), String> {
        if self.channel(channel_id, context)? == ChannelType::Text {
            Ok(())
        } else {
            Err(format!("{context} must name a text channel"))
        }
    }
}

fn validated_roles(roles: Vec<TemplateRole>) -> Result<Vec<TemplateRole>, String> {
    if roles.len() > TEMPLATE_ROLES_MAX {
        return Err(format!(
            "a template holds at most {TEMPLATE_ROLES_MAX} roles"
        ));
    }
    roles
        .into_iter()
        .map(|role| {
            if role.color.max(role.color_secondary.unwrap_or_default()) > 0x00ff_ffff {
                return Err("role colors are 24-bit RGB values".to_string());
            }
            let (color_secondary, style) = painted(role.color, role.color_secondary, role.style)
                .ok_or_else(|| ROLE_STYLE_COLORS.to_string())?;
            Ok(TemplateRole {
                color_secondary,
                style,
                name: printable_name("role name", &role.name, TEMPLATE_NAME_MAX_CHARS)?,
                ..role
            })
        })
        .collect()
}

fn validated_channel(
    channel: TemplateChannel,
    kinds: &HashMap<ChannelId, ChannelType>,
    references: &HashSet<RoleId>,
) -> Result<TemplateChannel, String> {
    let name = printable_name("channel name", &channel.name, TEMPLATE_NAME_MAX_CHARS)?;
    if let Some(parent_id) = channel.parent_id {
        if channel.kind == ChannelType::Category {
            return Err("a category cannot be placed inside another category".into());
        }
        if kinds.get(&parent_id) != Some(&ChannelType::Category) {
            return Err("parent_id must name a category of the template".into());
        }
    }
    if !(0..=CHANNEL_POSITION_MAX).contains(&channel.position) {
        return Err(format!(
            "position must be between 0 and {CHANNEL_POSITION_MAX}"
        ));
    }
    let topic = bounded_text("topic", &channel.topic, CHANNEL_TOPIC_MAX_CHARS)?;
    if !topic.is_empty() && !channel.kind.holds_messages() {
        return Err("only text and forum channels carry a topic".into());
    }
    if channel.slowmode_secs > CHANNEL_SLOWMODE_MAX_SECS
        || (channel.slowmode_secs > 0 && !channel.kind.holds_messages())
    {
        return Err(format!(
            "slowmode applies to text channels, up to {CHANNEL_SLOWMODE_MAX_SECS} seconds"
        ));
    }
    if channel.nsfw && channel.kind == ChannelType::Category {
        return Err("a category cannot be 18+".into());
    }
    if channel.voice_encrypted && channel.kind != ChannelType::Voice {
        return Err("voice_encrypted applies to voice channels".into());
    }
    if channel.user_limit > CHANNEL_USER_LIMIT_MAX
        || (channel.user_limit > 0 && channel.kind != ChannelType::Voice)
    {
        return Err(format!(
            "user_limit applies to voice channels, up to {CHANNEL_USER_LIMIT_MAX}"
        ));
    }
    let stage_topic = validated_stage_topic(&channel.stage_topic)
        .ok_or_else(|| "stage_topic is too long".to_string())?;
    if !stage_topic.is_empty() && channel.kind != ChannelType::Stage {
        return Err("only stage channels carry a stage_topic".into());
    }
    let mut seen = HashSet::new();
    for overwrite in &channel.overwrites {
        if overwrite.role_id != TEMPLATE_EVERYONE && !references.contains(&overwrite.role_id) {
            return Err("an overwrite names an unknown role".into());
        }
        if !seen.insert(overwrite.role_id) {
            return Err("a channel lists one overwrite per role".into());
        }
        if overwrite.allow.intersects(overwrite.deny) {
            return Err("an overwrite cannot allow and deny the same permission".into());
        }
        if !(overwrite.allow | overwrite.deny)
            .difference(Permissions::channel_scoped())
            .is_empty()
        {
            return Err("an overwrite only names channel permissions".into());
        }
    }
    Ok(TemplateChannel {
        name,
        topic,
        stage_topic,
        ..channel
    })
}

fn validated_automod(
    rule: TemplateAutomodRule,
    references: &References,
) -> Result<TemplateAutomodRule, String> {
    let name = rule_name(&rule.name).ok_or_else(|| "an AutoMod rule needs a name".to_string())?;
    if rule.exempt_role_ids.len() > AUTOMOD_EXEMPT_MAX
        || rule.exempt_channel_ids.len() > AUTOMOD_EXEMPT_MAX
    {
        return Err(format!(
            "a rule exempts at most {AUTOMOD_EXEMPT_MAX} roles and {AUTOMOD_EXEMPT_MAX} channels"
        ));
    }
    let trigger_metadata = validated_metadata(rule.trigger_type, &rule.trigger_metadata)?;
    let actions = validated_actions(rule.trigger_type, &rule.actions, &TIMEOUT_DURATIONS)?;
    for action in &actions {
        if let AutomodAction::SendAlert { channel_id } = action {
            references.text_channel(*channel_id, "an AutoMod alert")?;
        }
    }
    for role_id in &rule.exempt_role_ids {
        references.role(*role_id, "an AutoMod exemption")?;
    }
    for channel_id in &rule.exempt_channel_ids {
        references.channel(*channel_id, "an AutoMod exemption")?;
    }
    Ok(TemplateAutomodRule {
        name,
        enabled: rule.enabled && !rule.trigger_type.asks_an_ai(),
        trigger_metadata,
        actions,
        ..rule
    })
}

fn validated_automation(
    automation: TemplateAutomation,
    references: &References,
) -> Result<TemplateAutomation, String> {
    let name = automation_name(&automation.name)
        .ok_or_else(|| "an automation needs a name".to_string())?;
    if matches!(automation.trigger, AutomationTrigger::ReactionAdd { .. }) {
        return Err("reaction automations point at a message and cannot be templated".into());
    }
    let trigger = normalized_trigger(automation.trigger)?;
    if let AutomationTrigger::KeywordMatch {
        channel_id: Some(channel_id),
        ..
    } = &trigger
    {
        references.text_channel(*channel_id, "a keyword automation")?;
    }
    if let Some(problem) = actions_problem(trigger.kind(), &automation.actions) {
        return Err(problem);
    }
    for action in &automation.actions {
        if let Some(role_id) = action.role_id() {
            references.assignable_role(role_id, "an automation")?;
        }
        if let Some(channel_id) = action.target_channel() {
            references.text_channel(channel_id, "an automation")?;
        }
    }
    let cooldown_secs = Some(cooldown_for(trigger.kind(), automation.cooldown_secs)?);
    Ok(TemplateAutomation {
        name,
        trigger,
        cooldown_secs,
        ..automation
    })
}

pub fn validated_template(raw: ServerTemplate) -> Result<ServerTemplate, String> {
    if raw.format != TEMPLATE_FORMAT {
        return Err(format!("format must be {TEMPLATE_FORMAT}"));
    }
    if raw.channels.len() > GUILD_CHANNELS_MAX {
        return Err(format!(
            "a template holds at most {GUILD_CHANNELS_MAX} channels"
        ));
    }
    if raw.automod_rules.len() > AUTOMOD_RULES_MAX as usize {
        return Err(format!(
            "a template holds at most {AUTOMOD_RULES_MAX} AutoMod rules"
        ));
    }
    let asks_an_ai = raw
        .automod_rules
        .iter()
        .filter(|rule| rule.trigger_type.asks_an_ai());
    if asks_an_ai.count() > AUTOMOD_AI_RULES_MAX as usize {
        return Err(format!(
            "a template holds at most {AUTOMOD_AI_RULES_MAX} AI rules"
        ));
    }
    if raw.automations.len() > AUTOMATIONS_MAX {
        return Err(format!(
            "a template holds at most {AUTOMATIONS_MAX} automations"
        ));
    }
    let guild = TemplateGuild {
        name: printable_name("server name", &raw.guild.name, TEMPLATE_NAME_MAX_CHARS)?,
        description: bounded_text(
            "description",
            &raw.guild.description,
            DISCOVER_DESCRIPTION_MAX_CHARS,
        )?,
        everyone_permissions: raw.guild.everyone_permissions,
    };
    let roles = validated_roles(raw.roles)?;
    let mut identifiers: HashSet<Snowflake> = HashSet::from([TEMPLATE_EVERYONE]);
    for role in &roles {
        if role.id.as_u64() == 0 || !identifiers.insert(role.id) {
            return Err("role ids must be unique, non-zero and distinct from 1".into());
        }
    }
    let role_ids: HashSet<RoleId> = roles.iter().map(|role| role.id).collect();
    let mut kinds: HashMap<ChannelId, ChannelType> = HashMap::new();
    for channel in &raw.channels {
        if channel.id.as_u64() == 0 || !identifiers.insert(channel.id) {
            return Err("channel ids must be unique, non-zero and distinct from role ids".into());
        }
        kinds.insert(channel.id, channel.kind);
    }
    let channels = raw
        .channels
        .into_iter()
        .map(|channel| validated_channel(channel, &kinds, &role_ids))
        .collect::<Result<Vec<_>, _>>()?;
    let references = References {
        roles: role_ids,
        channels: kinds,
    };
    let automod_rules = raw
        .automod_rules
        .into_iter()
        .map(|rule| validated_automod(rule, &references))
        .collect::<Result<Vec<_>, _>>()?;
    let automations = raw
        .automations
        .into_iter()
        .map(|automation| validated_automation(automation, &references))
        .collect::<Result<Vec<_>, _>>()?;
    let mut commands = HashSet::new();
    for automation in &automations {
        if let Some(name) = automation.trigger.command_name() {
            if !commands.insert(name.to_string()) {
                return Err(format!("the slash command /{name} is declared twice"));
            }
        }
    }
    Ok(ServerTemplate {
        format: raw.format,
        exported_at: raw.exported_at,
        guild,
        roles,
        channels,
        automod_rules,
        automations,
    })
}

pub fn parse_template(bytes: &[u8]) -> Result<ServerTemplate, String> {
    if bytes.len() > TEMPLATE_MAX_BYTES {
        return Err(format!(
            "a template weighs at most {} KiB",
            TEMPLATE_MAX_BYTES / 1024
        ));
    }
    let raw: ServerTemplate =
        serde_json::from_slice(bytes).map_err(|error| format!("invalid template: {error}"))?;
    validated_template(raw)
}

pub struct Remap {
    pub everyone: RoleId,
    pub ids: HashMap<Snowflake, Snowflake>,
}

impl Remap {
    pub fn role(&self, role_id: RoleId) -> RoleId {
        if role_id == TEMPLATE_EVERYONE {
            self.everyone
        } else {
            self.ids.get(&role_id).copied().unwrap_or(self.everyone)
        }
    }

    pub fn channel(&self, channel_id: ChannelId) -> Option<ChannelId> {
        self.ids.get(&channel_id).copied()
    }

    pub fn automod_actions(&self, actions: &[AutomodAction]) -> Vec<AutomodAction> {
        actions
            .iter()
            .filter_map(|action| match action {
                AutomodAction::SendAlert { channel_id } => self
                    .channel(*channel_id)
                    .map(|channel_id| AutomodAction::SendAlert { channel_id }),
                other => Some(other.clone()),
            })
            .collect()
    }

    pub fn automation_trigger(&self, trigger: &AutomationTrigger) -> AutomationTrigger {
        match trigger {
            AutomationTrigger::KeywordMatch {
                channel_id,
                keywords,
            } => AutomationTrigger::KeywordMatch {
                channel_id: channel_id.and_then(|channel_id| self.channel(channel_id)),
                keywords: keywords.clone(),
            },
            other => other.clone(),
        }
    }

    pub fn automation_actions(&self, actions: &[AutomationAction]) -> Vec<AutomationAction> {
        actions
            .iter()
            .map(|action| match action {
                AutomationAction::AssignRole { role_id } => AutomationAction::AssignRole {
                    role_id: self.role(*role_id),
                },
                AutomationAction::RemoveRole { role_id } => AutomationAction::RemoveRole {
                    role_id: self.role(*role_id),
                },
                AutomationAction::SendMessage {
                    channel_id,
                    content,
                } => AutomationAction::SendMessage {
                    channel_id: channel_id.and_then(|channel_id| self.channel(channel_id)),
                    content: content.clone(),
                },
                AutomationAction::SendEmbed {
                    channel_id,
                    title,
                    description,
                    color,
                } => AutomationAction::SendEmbed {
                    channel_id: channel_id.and_then(|channel_id| self.channel(channel_id)),
                    title: title.clone(),
                    description: description.clone(),
                    color: *color,
                },
                other => other.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> serde_json::Value {
        json!({
            "format": TEMPLATE_FORMAT,
            "exported_at": 10,
            "guild": { "name": " Club ", "description": "Un club", "everyone_permissions": 1024 },
            "roles": [{ "id": "2", "name": "Modo", "permissions": 8192, "color": 3447003 }],
            "channels": [
                { "id": "10", "name": "Infos", "kind": "category" },
                { "id": "11", "name": "général", "kind": "text", "parent_id": "10", "topic": "Bienvenue",
                  "overwrites": [{ "role_id": "1", "deny": 2 }, { "role_id": "2", "allow": 2 }] },
                { "id": "12", "name": "Scène", "kind": "stage", "parent_id": "10", "stage_topic": "AMA" },
                { "id": "13", "name": "Vocal", "kind": "voice", "user_limit": 5 }
            ],
            "automod_rules": [{
                "name": "Gros mots", "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["zut"] },
                "actions": [{ "type": "block_message" }, { "type": "send_alert", "channel_id": "11" }],
                "exempt_role_ids": ["2"]
            }],
            "automations": [{
                "name": "Accueil", "trigger": { "type": "member_join" },
                "actions": [{ "type": "assign_role", "role_id": "2" }]
            }]
        })
    }

    #[test]
    fn a_complete_template_is_validated_and_summarised() {
        let bytes = serde_json::to_vec(&sample()).expect("json");
        let template = parse_template(&bytes).expect("valid template");
        assert_eq!(template.guild.name, "Club");
        assert_eq!(template.channels[2].stage_topic, "AMA");
        assert!(template.automations[0].cooldown_secs.is_some());
        let kinds: Vec<ChannelType> = template
            .channels
            .iter()
            .map(|channel| channel.kind)
            .collect();
        assert_eq!(
            kinds,
            [
                ChannelType::Category,
                ChannelType::Text,
                ChannelType::Stage,
                ChannelType::Voice
            ]
        );
        assert_eq!(
            (
                template.roles.len(),
                template.automod_rules.len(),
                template.automations.len()
            ),
            (1, 1, 1)
        );
        let mut exempt = sample();
        exempt["automod_rules"][0]["exempt_channel_ids"] =
            json!((0..=AUTOMOD_EXEMPT_MAX).map(|_| "11").collect::<Vec<_>>());
        assert!(parse_template(&serde_json::to_vec(&exempt).expect("json")).is_err());
    }

    #[test]
    fn a_role_style_is_checked_like_the_one_of_a_role() {
        for (color, secondary, style, kept) in [
            (255, json!(65_280), "gradient", true),
            (255, json!(null), "gradient", false),
            (0, json!(65_280), "gradient", false),
            (255, json!(16_777_216), "gradient", false),
            (0, json!(null), "holographic", false),
            (255, json!(null), "rainbow", false),
        ] {
            let mut painted = sample();
            painted["roles"][0]["color"] = json!(color);
            painted["roles"][0]["color_secondary"] = secondary;
            painted["roles"][0]["style"] = json!(style);
            let read = parse_template(&serde_json::to_vec(&painted).expect("json"));
            assert_eq!(read.is_ok(), kept, "{painted}");
        }
    }

    #[test]
    fn broken_references_and_foreign_fields_are_refused() {
        let mut unknown = sample();
        unknown["channels"][1]["parent_id"] = json!("13");
        assert!(parse_template(&serde_json::to_vec(&unknown).expect("json")).is_err());
        let mut alert = sample();
        alert["automod_rules"][0]["actions"][1]["channel_id"] = json!("12");
        assert!(parse_template(&serde_json::to_vec(&alert).expect("json")).is_err());
        let mut role = sample();
        role["automations"][0]["actions"][0]["role_id"] = json!("1");
        assert!(parse_template(&serde_json::to_vec(&role).expect("json")).is_err());
        let mut extra = sample();
        extra["messages"] = json!([{ "content": "secret" }]);
        assert!(parse_template(&serde_json::to_vec(&extra).expect("json")).is_err());
        let mut webhook = sample();
        webhook["guild"]["webhook_token"] = json!("abc");
        assert!(parse_template(&serde_json::to_vec(&webhook).expect("json")).is_err());
        let mut clash = sample();
        clash["channels"][0]["id"] = json!("2");
        assert!(parse_template(&serde_json::to_vec(&clash).expect("json")).is_err());
        let mut admin = sample();
        admin["channels"][1]["overwrites"][1]["allow"] = json!(2048);
        assert!(parse_template(&serde_json::to_vec(&admin).expect("json")).is_err());
        let mut format = sample();
        format["format"] = json!("rcord_template_v2");
        assert!(parse_template(&serde_json::to_vec(&format).expect("json")).is_err());
        let mut reaction = sample();
        reaction["automations"][0]["trigger"] = json!({
            "type": "reaction_add", "channel_id": "11", "message_id": "99", "emoji": "👍"
        });
        assert!(parse_template(&serde_json::to_vec(&reaction).expect("json")).is_err());
        let huge = vec![b' '; TEMPLATE_MAX_BYTES + 1];
        assert!(parse_template(&huge)
            .expect_err("too large")
            .contains("KiB"));
    }

    #[test]
    fn caps_mirror_the_server_limits() {
        let mut many = sample();
        let channels: Vec<serde_json::Value> = (0..=GUILD_CHANNELS_MAX)
            .map(|index| json!({ "id": (100 + index).to_string(), "name": "c", "kind": "text" }))
            .collect();
        many["channels"] = json!(channels);
        many["automod_rules"] = json!([]);
        many["automations"] = json!([]);
        assert!(parse_template(&serde_json::to_vec(&many).expect("json"))
            .expect_err("too many channels")
            .contains("channels"));
    }

    #[test]
    fn references_are_remapped_to_new_identifiers() {
        let remap = Remap {
            everyone: Snowflake::from_u64(500),
            ids: HashMap::from([
                (Snowflake::from_u64(2), Snowflake::from_u64(502)),
                (Snowflake::from_u64(11), Snowflake::from_u64(511)),
            ]),
        };
        assert_eq!(remap.role(TEMPLATE_EVERYONE), Snowflake::from_u64(500));
        assert_eq!(remap.role(Snowflake::from_u64(2)), Snowflake::from_u64(502));
        let actions = remap.automod_actions(&[
            AutomodAction::BlockMessage,
            AutomodAction::SendAlert {
                channel_id: Snowflake::from_u64(11),
            },
        ]);
        assert_eq!(
            actions[1],
            AutomodAction::SendAlert {
                channel_id: Snowflake::from_u64(511)
            }
        );
        let moved = remap.automation_actions(&[AutomationAction::SendMessage {
            channel_id: Some(Snowflake::from_u64(11)),
            content: "Salut".into(),
        }]);
        assert_eq!(moved[0].target_channel(), Some(Snowflake::from_u64(511)));
    }
}
