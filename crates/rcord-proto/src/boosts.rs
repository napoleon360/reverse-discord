use crate::ids::GuildId;
use serde::{Deserialize, Serialize};

pub const BOOSTS_PER_USER: u32 = 2;
pub const BOOSTS_PER_USER_MAX: u32 = 20;
pub const BOOST_REST_SECS: i64 = 7 * 86_400;
pub const BOOST_ACCOUNT_AGE_HOURS: u32 = 24;
pub const BOOST_ACCOUNT_AGE_HOURS_MAX: u32 = 8_760;
pub const BOOST_THRESHOLDS: [u32; BOOST_TIERS] = [2, 5, 10];
pub const BOOST_THRESHOLD_MAX: u32 = 1_000;
pub const BOOST_TIERS: usize = 3;

pub const BOOST_ACCOUNT_AGE_CODE: i32 = 40184;
pub const BOOST_ACCOUNT_AGE: &str = "this account is too recent to boost a server";
pub const BOOST_NONE_LEFT_CODE: i32 = 40185;
pub const BOOST_NONE_LEFT: &str = "no boost is available for this server";

pub const GUILD_BOOSTS_UPDATE: &str = "GUILD_BOOSTS_UPDATE";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoostLimits {
    pub emojis: u32,
    pub stickers: u32,
    pub sounds: u32,
}

pub const BOOST_LIMITS: [BoostLimits; BOOST_TIERS + 1] = [
    BoostLimits {
        emojis: crate::emoji::GUILD_EMOJIS_MAX as u32,
        stickers: crate::chat::GUILD_STICKERS_MAX as u32,
        sounds: crate::soundboard::GUILD_SOUNDS_MAX as u32,
    },
    BoostLimits {
        emojis: 250,
        stickers: 75,
        sounds: 60,
    },
    BoostLimits {
        emojis: 350,
        stickers: 90,
        sounds: 72,
    },
    BoostLimits {
        emojis: 500,
        stickers: 120,
        sounds: 96,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoostPolicy {
    pub per_user: u32,
    pub thresholds: [u32; BOOST_TIERS],
    pub account_age_hours: u32,
    pub everything_open: bool,
}

impl Default for BoostPolicy {
    fn default() -> Self {
        Self {
            per_user: BOOSTS_PER_USER,
            thresholds: BOOST_THRESHOLDS,
            account_age_hours: BOOST_ACCOUNT_AGE_HOURS,
            everything_open: false,
        }
    }
}

impl BoostPolicy {
    pub fn tier(&self, count: u32) -> usize {
        if self.everything_open {
            return BOOST_TIERS;
        }
        self.thresholds
            .iter()
            .take_while(|threshold| count >= **threshold)
            .count()
    }

    pub fn limits(&self, count: u32) -> BoostLimits {
        BOOST_LIMITS[self.tier(count)]
    }

    pub fn account_age_secs(&self) -> i64 {
        i64::from(self.account_age_hours) * 3_600
    }
}

pub fn parsed_thresholds(raw: &str) -> Option<[u32; BOOST_TIERS]> {
    let listed: Vec<u32> = raw
        .split(',')
        .map(|part| part.trim().parse().ok())
        .collect::<Option<_>>()?;
    let thresholds: [u32; BOOST_TIERS] = listed.try_into().ok()?;
    let rising = thresholds.windows(2).all(|pair| pair[0] < pair[1]);
    (rising && thresholds[0] >= 1 && thresholds[BOOST_TIERS - 1] <= BOOST_THRESHOLD_MAX)
        .then_some(thresholds)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnBoosts {
    pub placed: u32,
    pub available: u32,
    pub per_user: u32,
    #[serde(default)]
    pub movable_at: Option<i64>,
    #[serde(default)]
    pub next_at: Option<i64>,
    #[serde(default)]
    pub account_ready_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildBoosts {
    pub guild_id: GuildId,
    pub count: u32,
    pub tier: u32,
    pub everything_open: bool,
    pub thresholds: Vec<u32>,
    pub tiers: Vec<BoostLimits>,
    pub limits: BoostLimits,
    pub used: BoostLimits,
    pub own: OwnBoosts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceBoostsRequest {
    pub slots: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildBoostsEvent {
    pub guild_id: GuildId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedBoost {
    pub guild_id: GuildId,
    pub slots: u32,
    pub updated_at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_follow_the_thresholds_and_never_go_under_the_limits_everyone_had() {
        let policy = BoostPolicy::default();
        for (count, tier) in [
            (0, 0),
            (1, 0),
            (2, 1),
            (4, 1),
            (5, 2),
            (9, 2),
            (10, 3),
            (90, 3),
        ] {
            assert_eq!(policy.tier(count), tier, "{count}");
        }
        assert_eq!(
            policy.limits(0),
            BoostLimits {
                emojis: 200,
                stickers: 60,
                sounds: 48
            }
        );
        for pair in BOOST_LIMITS.windows(2) {
            assert!(pair[0].emojis < pair[1].emojis);
            assert!(pair[0].stickers < pair[1].stickers);
            assert!(pair[0].sounds < pair[1].sounds);
        }
        let open = BoostPolicy {
            everything_open: true,
            ..policy
        };
        assert_eq!(open.limits(0), BOOST_LIMITS[BOOST_TIERS]);
    }

    #[test]
    fn thresholds_are_three_rising_numbers() {
        assert_eq!(parsed_thresholds("1, 3 ,9"), Some([1, 3, 9]));
        for bad in [
            "",
            "2,5",
            "2,5,10,20",
            "0,5,10",
            "5,5,10",
            "5,2,10",
            "a,b,c",
            "2,5,1001",
        ] {
            assert_eq!(parsed_thresholds(bad), None, "{bad}");
        }
    }
}
