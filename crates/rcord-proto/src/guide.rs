use crate::admission::{several_lines, single_line, valid_id, PublicPerson};
use crate::ids::{ChannelId, GuildId, UserId};
use serde::{Deserialize, Serialize};

pub const GUIDE_TASKS_MIN: usize = 3;
pub const GUIDE_TASKS_MAX: usize = 5;
pub const GUIDE_RESOURCES_MAX: usize = 7;
pub const GUIDE_WELCOME_MAX_CHARS: usize = 1_000;
pub const GUIDE_TITLE_MAX_CHARS: usize = 60;
pub const GUIDE_DESCRIPTION_MAX_CHARS: usize = 200;
pub const GUIDE_KEY_CHANNELS_MAX: usize = 8;

pub const GUIDE_UNFINISHED_CODE: i32 = 40181;
pub const GUIDE_UNFINISHED: &str = "finish every task before hiding the guide";

pub const SETTINGS_CHANGED_CODE: i32 = 40183;
pub const SETTINGS_CHANGED: &str =
    "these settings changed since you read them: read them again before saving";

pub const GUILD_GUIDE_UPDATE: &str = "GUILD_GUIDE_UPDATE";
pub const MEMBER_GUIDE_UPDATE: &str = "MEMBER_GUIDE_UPDATE";

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuideTaskKind {
    AcceptRules,
    #[default]
    ReadChannel,
    PostMessage,
    ChooseRole,
    CompleteProfile,
}

impl GuideTaskKind {
    pub const fn needs_channel(self) -> bool {
        matches!(self, Self::ReadChannel | Self::PostMessage)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideTask {
    pub id: String,
    pub title: String,
    pub kind: GuideTaskKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideResource {
    pub channel_id: ChannelId,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuideDoubtReason {
    EmptyChannel,
    ClosedChannel,
    ReadOnlyChannel,
    NoRoleOffered,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideDoubt {
    pub task_id: String,
    pub reason: GuideDoubtReason,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildGuide {
    pub guild_id: GuildId,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub welcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<PublicPerson>,
    #[serde(default)]
    pub tasks: Vec<GuideTask>,
    #[serde(default)]
    pub resources: Vec<GuideResource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doubts: Vec<GuideDoubt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateGuideRequest {
    pub enabled: bool,
    #[serde(default)]
    pub welcome: String,
    #[serde(default)]
    pub author_id: Option<UserId>,
    #[serde(default)]
    pub tasks: Vec<GuideTask>,
    #[serde(default)]
    pub resources: Vec<GuideResource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberGuideTask {
    pub id: String,
    pub title: String,
    pub kind: GuideTaskKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberGuideResource {
    pub channel_id: ChannelId,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberGuide {
    pub guild_id: GuildId,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub welcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<PublicPerson>,
    #[serde(default)]
    pub tasks: Vec<MemberGuideTask>,
    #[serde(default)]
    pub resources: Vec<MemberGuideResource>,
    #[serde(default)]
    pub key_channel_ids: Vec<ChannelId>,
    #[serde(default)]
    pub finished: bool,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HideGuideRequest {
    pub hidden: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideEvent {
    pub guild_id: GuildId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedGuideTask {
    pub guild_id: GuildId,
    pub task_id: String,
    pub done_at: i64,
}

pub fn read_before_a_change(read: Option<i64>, stored: Option<i64>, veiled: bool) -> bool {
    match read {
        Some(read) => read != stored.unwrap_or(0),
        None => veiled,
    }
}

pub fn next_version(now: i64, stored: Option<i64>) -> i64 {
    stored.map_or(now, |before| now.max(before.saturating_add(1)))
}

impl GuideTask {
    pub fn veiled(&self) -> Self {
        Self {
            id: self.id.clone(),
            kind: self.kind,
            hidden: true,
            ..Self::default()
        }
    }
}

impl GuideResource {
    pub fn veiled(place: usize) -> Self {
        Self {
            kept: Some(place),
            ..Self::default()
        }
    }
}

pub fn unveiled(
    request: &UpdateGuideRequest,
    tasks: &[GuideTask],
    resources: &[GuideResource],
) -> Option<UpdateGuideRequest> {
    Some(UpdateGuideRequest {
        tasks: request
            .tasks
            .iter()
            .map(|task| {
                if task.hidden {
                    tasks.iter().find(|known| known.id == task.id).cloned()
                } else {
                    Some(task.clone())
                }
            })
            .collect::<Option<_>>()?,
        resources: request
            .resources
            .iter()
            .map(|page| match page.kept {
                Some(place) => resources.get(place).cloned(),
                None => Some(page.clone()),
            })
            .collect::<Option<_>>()?,
        ..request.clone()
    })
}

pub fn validated_guide(request: &UpdateGuideRequest) -> Result<UpdateGuideRequest, String> {
    let welcome = several_lines(&request.welcome, "welcome", GUIDE_WELCOME_MAX_CHARS)?;
    let mut tasks: Vec<GuideTask> = Vec::with_capacity(request.tasks.len());
    for task in &request.tasks {
        if !valid_id(&task.id) || tasks.iter().any(|known| known.id == task.id) {
            return Err(
                "each task needs its own id of 1 to 16 lowercase letters, digits or dashes".into(),
            );
        }
        if task.kind.needs_channel() != task.channel_id.is_some() {
            return Err("only a task about a channel names one, and it always does".into());
        }
        tasks.push(GuideTask {
            title: single_line(&task.title, "a task title", 1, GUIDE_TITLE_MAX_CHARS)?,
            hidden: false,
            ..task.clone()
        });
    }
    if tasks.len() > GUIDE_TASKS_MAX || (request.enabled && tasks.len() < GUIDE_TASKS_MIN) {
        return Err(format!(
            "a guide holds between {GUIDE_TASKS_MIN} and {GUIDE_TASKS_MAX} tasks"
        ));
    }
    if request.enabled && welcome.is_empty() {
        return Err("a guide needs a welcome message".into());
    }
    if request.resources.len() > GUIDE_RESOURCES_MAX {
        return Err(format!(
            "resources holds at most {GUIDE_RESOURCES_MAX} channels"
        ));
    }
    let mut resources: Vec<GuideResource> = Vec::with_capacity(request.resources.len());
    for resource in &request.resources {
        if resources
            .iter()
            .any(|known| known.channel_id == resource.channel_id)
        {
            return Err("a channel is listed once among the resources".into());
        }
        resources.push(GuideResource {
            channel_id: resource.channel_id,
            title: single_line(
                &resource.title,
                "a resource title",
                1,
                GUIDE_TITLE_MAX_CHARS,
            )?,
            description: single_line(
                &resource.description,
                "a resource description",
                0,
                GUIDE_DESCRIPTION_MAX_CHARS,
            )?,
            kept: None,
        });
    }
    Ok(UpdateGuideRequest {
        enabled: request.enabled,
        welcome,
        author_id: request.author_id,
        tasks,
        resources,
        updated_at: request.updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::Snowflake;

    fn task(id: &str, kind: GuideTaskKind, channel: Option<u64>) -> GuideTask {
        GuideTask {
            id: id.into(),
            title: format!(" {id} "),
            kind,
            channel_id: channel.map(Snowflake::from_u64),
            hidden: false,
        }
    }

    fn request() -> UpdateGuideRequest {
        UpdateGuideRequest {
            enabled: true,
            welcome: " Bienvenue\r\nà vous ".into(),
            author_id: None,
            tasks: vec![
                task("regles", GuideTaskKind::AcceptRules, None),
                task("dire", GuideTaskKind::PostMessage, Some(5)),
                task("role", GuideTaskKind::ChooseRole, None),
            ],
            resources: vec![GuideResource {
                channel_id: Snowflake::from_u64(6),
                title: " FAQ ".into(),
                ..GuideResource::default()
            }],
            updated_at: None,
        }
    }

    #[test]
    fn a_save_is_refused_when_the_settings_moved_or_hide_something_unsaid() {
        assert!(!read_before_a_change(Some(7), Some(7), true));
        assert!(read_before_a_change(Some(6), Some(7), false));
        assert!(!read_before_a_change(Some(0), None, false));
        assert!(read_before_a_change(Some(0), Some(7), false));
        assert!(!read_before_a_change(None, Some(7), false));
        assert!(read_before_a_change(None, Some(7), true));
        assert_eq!(next_version(9, None), 9);
        assert_eq!(next_version(9, Some(4)), 9);
        assert_eq!(next_version(9, Some(9)), 10);
    }

    #[test]
    fn a_guide_is_trimmed_and_bounded() {
        let kept = validated_guide(&request()).expect("a valid guide");
        assert_eq!(kept.welcome, "Bienvenue\nà vous");
        assert_eq!(kept.tasks[1].title, "dire");
        assert_eq!(kept.resources[0].title, "FAQ");
        let with = |change: fn(&mut UpdateGuideRequest)| {
            let mut changed = request();
            change(&mut changed);
            validated_guide(&changed)
        };
        assert!(with(|guide| guide.tasks.truncate(2)).is_err());
        assert!(with(|guide| {
            guide.tasks.truncate(2);
            guide.enabled = false;
        })
        .is_ok());
        assert!(with(|guide| guide.tasks[1].channel_id = None).is_err());
        assert!(with(|guide| guide.tasks[0].channel_id = Some(Snowflake::from_u64(9))).is_err());
        assert!(with(|guide| guide.tasks[1].id = "regles".into()).is_err());
        assert!(with(|guide| guide.welcome = "  ".into()).is_err());
        assert!(with(|guide| guide.welcome = "x".repeat(1_001)).is_err());
        assert!(with(|guide| {
            let twin = guide.resources[0].clone();
            guide.resources.push(twin);
        })
        .is_err());
        assert!(validated_guide(&UpdateGuideRequest::default()).is_ok());
    }

    #[test]
    fn a_veiled_entry_says_nothing_and_comes_back_whole() {
        let stored = request();
        let veiled = UpdateGuideRequest {
            tasks: vec![
                stored.tasks[0].clone(),
                stored.tasks[1].veiled(),
                stored.tasks[2].clone(),
            ],
            resources: vec![GuideResource::veiled(0)],
            ..stored.clone()
        };
        let sent = serde_json::json!({ "tasks": veiled.tasks[1], "pages": veiled.resources });
        assert!(!sent.to_string().contains('5') && !sent.to_string().contains("FAQ"));
        assert_eq!(
            sent["tasks"],
            serde_json::json!({ "id": "dire", "title": "", "kind": "post_message", "hidden": true })
        );
        let back = unveiled(&veiled, &stored.tasks, &stored.resources).expect("kept entries");
        assert_eq!(back, stored);
        assert!(unveiled(&veiled, &stored.tasks[..1], &stored.resources).is_none());
        assert!(unveiled(&veiled, &stored.tasks, &[]).is_none());
        assert!(validated_guide(&veiled).is_err());
    }
}
