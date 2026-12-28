use crate::ids::{ApplicationId, GuildId, UserId};
use crate::patch::nullable;
use serde::{Deserialize, Serialize};

pub const DISCOVER_DESCRIPTION_MAX_CHARS: usize = 300;
pub const DISCOVER_QUERY_MAX_CHARS: usize = 100;
pub const DISCOVER_LISTED: i64 = 48;
pub const DISCOVERY_NOT_PUBLIC_CODE: i32 = 40068;
pub const DISCOVERY_NOT_PUBLIC: &str = "this server is not listed in Discover";
pub const APP_TAGS_MAX: usize = 3;
pub const APP_TAG_MIN_CHARS: usize = 2;
pub const APP_TAG_MAX_CHARS: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoverCategory {
    Gaming,
    Music,
    Entertainment,
    ScienceTech,
    Education,
    StudentHubs,
}

impl DiscoverCategory {
    pub const ALL: [Self; 6] = [
        Self::Gaming,
        Self::Music,
        Self::Entertainment,
        Self::ScienceTech,
        Self::Education,
        Self::StudentHubs,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gaming => "gaming",
            Self::Music => "music",
            Self::Entertainment => "entertainment",
            Self::ScienceTech => "science_tech",
            Self::Education => "education",
            Self::StudentHubs => "student_hubs",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.as_str() == raw)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Gaming => "Gaming",
            Self::Music => "Musique",
            Self::Entertainment => "Divertissement",
            Self::ScienceTech => "Science et technologie",
            Self::Education => "Éducation",
            Self::StudentHubs => "Pôles étudiants",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppDiscoverCategory {
    Games,
    Entertainment,
    ModerationTools,
    Social,
    Services,
}

impl AppDiscoverCategory {
    pub const ALL: [Self; 5] = [
        Self::Games,
        Self::Entertainment,
        Self::ModerationTools,
        Self::Social,
        Self::Services,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Games => "games",
            Self::Entertainment => "entertainment",
            Self::ModerationTools => "moderation_tools",
            Self::Social => "social",
            Self::Services => "services",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.as_str() == raw)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Games => "Jeux",
            Self::Entertainment => "Divertissements",
            Self::ModerationTools => "Modération et Outils",
            Self::Social => "Social",
            Self::Services => "Services",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildDiscovery {
    pub is_discoverable: bool,
    #[serde(default)]
    pub category: Option<DiscoverCategory>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub verified: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateGuildDiscoveryRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_discoverable: Option<bool>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub category: Option<Option<DiscoverCategory>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl UpdateGuildDiscoveryRequest {
    pub fn is_empty(&self) -> bool {
        self.is_discoverable.is_none() && self.category.is_none() && self.description.is_none()
    }

    pub fn apply_to(&self, current: &GuildDiscovery) -> Result<GuildDiscovery, &'static str> {
        let description = match &self.description {
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.chars().count() > DISCOVER_DESCRIPTION_MAX_CHARS {
                    return Err("description: at most 300 characters");
                }
                if trimmed.chars().any(|c| c.is_control() && c != '\n') {
                    return Err("description cannot contain control characters");
                }
                trimmed.to_string()
            }
            None => current.description.clone(),
        };
        Ok(GuildDiscovery {
            is_discoverable: self.is_discoverable.unwrap_or(current.is_discoverable),
            category: self.category.unwrap_or(current.category),
            description,
            verified: current.verified,
        })
    }
}

fn search_text(raw: Option<&str>) -> Option<String> {
    let text: String = raw
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(DISCOVER_QUERY_MAX_CHARS)
        .collect();
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_lowercase())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoverQuery {
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
}

impl DiscoverQuery {
    pub fn category(&self) -> Result<Option<DiscoverCategory>, &'static str> {
        match self.category.as_deref().map(str::trim) {
            None | Some("") | Some("home") => Ok(None),
            Some(raw) => DiscoverCategory::parse(raw).map(Some).ok_or(
                "category must be home, gaming, music, entertainment, science_tech, education or student_hubs",
            ),
        }
    }

    pub fn search(&self) -> Option<String> {
        search_text(self.q.as_deref())
    }

    pub fn app_category(&self) -> Result<Option<AppDiscoverCategory>, &'static str> {
        match self.category.as_deref().map(str::trim) {
            None | Some("") | Some("now") => Ok(None),
            Some(raw) => AppDiscoverCategory::parse(raw).map(Some).ok_or(
                "category must be now, games, entertainment, moderation_tools, social or services",
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoverableGuild {
    pub id: GuildId,
    pub name: String,
    pub description: String,
    pub category: Option<DiscoverCategory>,
    pub icon_url: Option<String>,
    pub banner_url: Option<String>,
    pub member_count: i64,
    pub online_count: usize,
    pub joined: bool,
    #[serde(default)]
    pub verified: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub applications: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationDiscovery {
    pub is_discoverable: bool,
    #[serde(default)]
    pub category: Option<AppDiscoverCategory>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub verified: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateApplicationDiscoveryRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_discoverable: Option<bool>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub category: Option<Option<AppDiscoverCategory>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

pub fn validated_tags(raw: &[String]) -> Result<Vec<String>, &'static str> {
    let mut tags: Vec<String> = Vec::new();
    for tag in raw {
        let trimmed: String = tag.split_whitespace().collect::<Vec<_>>().join(" ");
        let length = trimmed.chars().count();
        if !(APP_TAG_MIN_CHARS..=APP_TAG_MAX_CHARS).contains(&length) {
            return Err("tags hold 2 to 24 characters");
        }
        if trimmed.chars().any(char::is_control) {
            return Err("tags cannot contain control characters");
        }
        let lowered = trimmed.to_lowercase();
        if tags.iter().any(|kept| kept.to_lowercase() == lowered) {
            continue;
        }
        tags.push(trimmed);
    }
    if tags.len() > APP_TAGS_MAX {
        return Err("at most 3 tags");
    }
    Ok(tags)
}

impl UpdateApplicationDiscoveryRequest {
    pub fn is_empty(&self) -> bool {
        self.is_discoverable.is_none() && self.category.is_none() && self.tags.is_none()
    }

    pub fn apply_to(
        &self,
        current: &ApplicationDiscovery,
    ) -> Result<ApplicationDiscovery, &'static str> {
        let tags = match &self.tags {
            Some(raw) => validated_tags(raw)?,
            None => current.tags.clone(),
        };
        Ok(ApplicationDiscovery {
            is_discoverable: self.is_discoverable.unwrap_or(current.is_discoverable),
            category: self.category.unwrap_or(current.category),
            tags,
            verified: current.verified,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoverableApplication {
    pub id: ApplicationId,
    pub bot_id: UserId,
    pub name: String,
    pub description: String,
    pub category: Option<AppDiscoverCategory>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub icon_url: Option<String>,
    pub banner_url: Option<String>,
    pub guild_count: i64,
    pub command_count: i64,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub can_install: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryVerificationRequest {
    pub verified: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuildTemplate {
    Gaming,
    Friends,
    StudyGroup,
    SchoolClub,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateChannel {
    Text(&'static str),
    Voice(&'static str),
}

pub type TemplateCategory = (&'static str, &'static [TemplateChannel]);

impl GuildTemplate {
    pub const ALL: [Self; 4] = [
        Self::Gaming,
        Self::Friends,
        Self::StudyGroup,
        Self::SchoolClub,
    ];

    pub const fn layout(self) -> &'static [TemplateCategory] {
        use TemplateChannel::{Text, Voice};
        match self {
            Self::Gaming => &[
                ("Informations", &[Text("bienvenue"), Text("annonces")]),
                (
                    "Discussions",
                    &[
                        Text("général"),
                        Text("clips-et-captures"),
                        Text("recherche-de-joueurs"),
                    ],
                ),
                ("Vocal", &[Voice("Salon de jeu"), Voice("Stream")]),
            ],
            Self::Friends => &[
                (
                    "Discussions",
                    &[Text("général"), Text("memes"), Text("photos")],
                ),
                ("Vocal", &[Voice("Salon"), Voice("Soirée jeux")]),
            ],
            Self::StudyGroup => &[
                (
                    "Bienvenue",
                    &[Text("bienvenue-et-règles"), Text("annonces")],
                ),
                (
                    "Étude",
                    &[Text("devoirs"), Text("ressources"), Text("questions")],
                ),
                (
                    "Vocal",
                    &[Voice("Salle d'étude"), Voice("Session concentrée")],
                ),
            ],
            Self::SchoolClub => &[
                (
                    "Informations",
                    &[Text("bienvenue"), Text("annonces"), Text("événements")],
                ),
                ("Club", &[Text("général"), Text("idées"), Text("projets")]),
                ("Vocal", &[Voice("Réunion"), Voice("Détente")]),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn categories_and_templates_round_trip() {
        for category in DiscoverCategory::ALL {
            assert_eq!(DiscoverCategory::parse(category.as_str()), Some(category));
            assert_eq!(
                serde_json::to_value(category).expect("category"),
                json!(category.as_str())
            );
        }
        assert_eq!(DiscoverCategory::parse("adult"), None);
        for template in GuildTemplate::ALL {
            let layout = template.layout();
            assert!(layout.len() >= 2);
            assert!(layout.iter().any(|(_, channels)| channels
                .iter()
                .any(|channel| matches!(channel, TemplateChannel::Voice(_)))));
            assert!(layout.iter().all(|(_, channels)| !channels.is_empty()));
        }
        assert_eq!(
            serde_json::from_value::<GuildTemplate>(json!("study_group")).expect("template"),
            GuildTemplate::StudyGroup
        );
    }

    #[test]
    fn discovery_patches_are_bounded_and_strict() {
        let current = GuildDiscovery::default();
        let patch: UpdateGuildDiscoveryRequest = serde_json::from_value(json!({
            "is_discoverable": true,
            "category": "music",
            "description": "  Des concerts tous les vendredis  "
        }))
        .expect("patch");
        let next = patch.apply_to(&current).expect("applied");
        assert!(next.is_discoverable);
        assert_eq!(next.category, Some(DiscoverCategory::Music));
        assert_eq!(next.description, "Des concerts tous les vendredis");
        let cleared: UpdateGuildDiscoveryRequest =
            serde_json::from_value(json!({ "category": null })).expect("cleared");
        assert_eq!(cleared.apply_to(&next).expect("applied").category, None);
        assert!(UpdateGuildDiscoveryRequest {
            description: Some("é".repeat(301)),
            ..UpdateGuildDiscoveryRequest::default()
        }
        .apply_to(&current)
        .is_err());
        assert!(serde_json::from_value::<UpdateGuildDiscoveryRequest>(
            json!({ "is_discoverable": true, "owner_id": "1" })
        )
        .is_err());
        let query = DiscoverQuery {
            category: Some("home".into()),
            q: Some("  Jeux  ".into()),
        };
        assert_eq!(query.category(), Ok(None));
        assert_eq!(query.search(), Some("jeux".into()));
        assert!(DiscoverQuery {
            category: Some("nope".into()),
            q: None
        }
        .category()
        .is_err());
        let student: UpdateGuildDiscoveryRequest =
            serde_json::from_value(json!({ "category": "student_hubs" })).expect("student hubs");
        let verified = GuildDiscovery {
            verified: true,
            ..GuildDiscovery::default()
        };
        let kept = student.apply_to(&verified).expect("applied");
        assert_eq!(kept.category, Some(DiscoverCategory::StudentHubs));
        assert!(kept.verified);
        assert!(
            serde_json::from_value::<UpdateGuildDiscoveryRequest>(json!({ "verified": true }))
                .is_err()
        );
        assert_eq!(DiscoverCategory::StudentHubs.label(), "Pôles étudiants");
    }

    #[test]
    fn application_discovery_validates_tags_and_keeps_the_verification() {
        for category in AppDiscoverCategory::ALL {
            assert_eq!(
                AppDiscoverCategory::parse(category.as_str()),
                Some(category)
            );
        }
        assert_eq!(
            serde_json::to_value(AppDiscoverCategory::ModerationTools).expect("category"),
            json!("moderation_tools")
        );
        let current = ApplicationDiscovery {
            verified: true,
            ..ApplicationDiscovery::default()
        };
        let patch: UpdateApplicationDiscoveryRequest = serde_json::from_value(json!({
            "is_discoverable": true,
            "category": "games",
            "tags": ["  Quiz   musical ", "quiz MUSICAL", "Classements"]
        }))
        .expect("patch");
        let next = patch.apply_to(&current).expect("applied");
        assert!(next.is_discoverable);
        assert!(next.verified);
        assert_eq!(next.category, Some(AppDiscoverCategory::Games));
        assert_eq!(next.tags, vec!["Quiz musical", "Classements"]);
        assert!(validated_tags(&["a".into()]).is_err());
        assert!(validated_tags(&["x".repeat(25)]).is_err());
        assert!(
            validated_tags(&["un".into(), "deux".into(), "trois".into(), "quatre".into()]).is_err()
        );
        assert!(validated_tags(&["ab\u{0}c".into()]).is_err());
        assert!(serde_json::from_value::<UpdateApplicationDiscoveryRequest>(
            json!({ "verified": true })
        )
        .is_err());
        let query = DiscoverQuery {
            category: Some("now".into()),
            q: Some(" Modération ".into()),
        };
        assert_eq!(query.app_category(), Ok(None));
        assert_eq!(query.search(), Some("modération".into()));
        assert!(DiscoverQuery {
            category: Some("gaming".into()),
            q: None
        }
        .app_category()
        .is_err());
        assert!(serde_json::from_value::<DiscoveryVerificationRequest>(
            json!({ "verified": true, "extra": 1 })
        )
        .is_err());
    }
}
