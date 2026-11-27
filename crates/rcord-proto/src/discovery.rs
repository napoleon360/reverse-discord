use crate::ids::GuildId;
use crate::patch::nullable;
use serde::{Deserialize, Serialize};

pub const DISCOVER_DESCRIPTION_MAX_CHARS: usize = 300;
pub const DISCOVER_QUERY_MAX_CHARS: usize = 100;
pub const DISCOVER_LISTED: i64 = 48;
pub const DISCOVERY_NOT_PUBLIC_CODE: i32 = 40068;
pub const DISCOVERY_NOT_PUBLIC: &str = "this server is not listed in Discover";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoverCategory {
    Gaming,
    Music,
    Entertainment,
    ScienceTech,
    Education,
}

impl DiscoverCategory {
    pub const ALL: [Self; 5] = [
        Self::Gaming,
        Self::Music,
        Self::Entertainment,
        Self::ScienceTech,
        Self::Education,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gaming => "gaming",
            Self::Music => "music",
            Self::Entertainment => "entertainment",
            Self::ScienceTech => "science_tech",
            Self::Education => "education",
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
        })
    }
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
                "category must be home, gaming, music, entertainment, science_tech or education",
            ),
        }
    }

    pub fn search(&self) -> Option<String> {
        let text: String = self
            .q
            .as_deref()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .take(DISCOVER_QUERY_MAX_CHARS)
            .collect();
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_lowercase())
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
    }
}
