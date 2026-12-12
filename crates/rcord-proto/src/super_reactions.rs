use crate::ids::GuildId;
use serde::{Deserialize, Serialize};

pub const GUILD_SUPER_REACTIONS_UPDATE: &str = "GUILD_SUPER_REACTIONS_UPDATE";

pub const SUPER_REACTIONS_DEFAULT_PER_HOUR: u32 = 20;
pub const SUPER_REACTIONS_CEILING: u32 = 500;
pub const SUPER_REACTION_WINDOW_SECS: i64 = 3_600;

pub const SUPER_REACTION_LIMIT_CODE: i32 = 40140;
pub const SUPER_REACTION_LIMIT: &str = "the hourly super reaction limit is reached";
pub const SUPER_REACTIONS_UNAVAILABLE_CODE: i32 = 40141;
pub const SUPER_REACTIONS_UNAVAILABLE: &str = "super reactions are not available here";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionQuery {
    #[serde(default)]
    pub burst: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuperReactionQuotaQuery {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuperReactionScope {
    Instance,
    Guild,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuperReactionQuota {
    pub limit: u32,
    pub used: u32,
    pub remaining: u32,
    pub scope: SuperReactionScope,
    #[serde(default)]
    pub reset_at: Option<i64>,
    pub instance_limit: u32,
    #[serde(default)]
    pub guild_limit: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildSuperReactions {
    pub guild_id: GuildId,
    #[serde(default)]
    pub per_hour: Option<u32>,
    pub instance_limit: u32,
    pub effective: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateGuildSuperReactions {
    #[serde(default)]
    pub per_hour: Option<u32>,
}

pub fn effective_limit(instance: u32, guild: Option<u32>) -> u32 {
    guild.map_or(instance, |lowered| lowered.min(instance))
}

pub fn valid_guild_limit(per_hour: Option<u32>, instance: u32) -> bool {
    per_hour.is_none_or(|value| value <= instance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_guild_can_only_lower_the_instance_limit() {
        assert_eq!(effective_limit(20, None), 20);
        assert_eq!(effective_limit(20, Some(5)), 5);
        assert_eq!(effective_limit(20, Some(0)), 0);
        assert_eq!(effective_limit(20, Some(50)), 20);
        assert_eq!(effective_limit(0, Some(5)), 0);
        assert!(valid_guild_limit(None, 20));
        assert!(valid_guild_limit(Some(0), 20));
        assert!(valid_guild_limit(Some(20), 20));
        assert!(!valid_guild_limit(Some(21), 20));
        assert_ne!(SUPER_REACTION_LIMIT_CODE, SUPER_REACTIONS_UNAVAILABLE_CODE);
    }

    #[test]
    fn quota_and_settings_keep_their_wire_shape() {
        let quota = SuperReactionQuota {
            limit: 5,
            used: 2,
            remaining: 3,
            scope: SuperReactionScope::Guild,
            reset_at: Some(1_700_000_000),
            instance_limit: 20,
            guild_limit: Some(5),
        };
        assert_eq!(
            serde_json::to_value(quota).expect("quota json"),
            json!({
                "limit": 5,
                "used": 2,
                "remaining": 3,
                "scope": "guild",
                "reset_at": 1_700_000_000,
                "instance_limit": 20,
                "guild_limit": 5
            })
        );
        let settings: UpdateGuildSuperReactions =
            serde_json::from_value(json!({ "per_hour": null })).expect("reset");
        assert_eq!(settings.per_hour, None);
        let query: ReactionQuery = serde_json::from_value(json!({})).expect("default query");
        assert!(!query.burst);
    }
}
