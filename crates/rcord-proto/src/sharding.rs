use crate::application::{EventGate, Intents};
use crate::ids::GuildId;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

pub const BOT_MAX_SHARDS: u32 = 64;
pub const BOT_MAX_SHARDS_CEILING: u32 = 256;
pub const GUILDS_PER_SHARD: u64 = 1_000;
pub const SESSION_STARTS_TOTAL: u32 = 1_000;
pub const SESSION_STARTS_WINDOW_SECS: u64 = 86_400;
pub const SESSION_START_CONCURRENCY: u32 = 2;
pub const SESSION_START_INTERVAL_SECS: u64 = 5;
pub const SHARD_CONFLICT_RETRY_SECS: u64 = 5;
pub const CLOSE_REASON_MAX_BYTES: usize = 123;
pub const GATEWAY_PATH: &str = "/gateway";

pub const SHARD_FOR_BOTS_ONLY: &str = "only a bot may send shard";
pub const SHARD_REPLACED: &str = "another connection took this shard, do not reconnect this one";
pub const SHARDS_IN_USE: &str =
    "this bot already runs with shard: send shard too, or close those connections first";
pub const SHARDS_FULL: &str = "no place is left for a sharded connection, retry later";
pub const WRONG_SHARD_CODE: i32 = 40203;
pub const WRONG_SHARD: &str =
    "this server belongs to another shard: send opcode 4 on the connection of that shard";

const SHARD_BITS: u32 = 22;

pub const fn shard_index(guild_id: GuildId, num_shards: u32) -> u32 {
    if num_shards <= 1 {
        return 0;
    }
    ((guild_id.as_u64() >> SHARD_BITS) % num_shards as u64) as u32
}

pub fn recommended_shards(guilds: u64, max_shards: u32) -> u32 {
    u32::try_from(guilds.div_ceil(GUILDS_PER_SHARD))
        .unwrap_or(u32::MAX)
        .clamp(1, max_shards.max(1))
}

pub fn session_starts_total(max_shards: u32) -> u32 {
    SESSION_STARTS_TOTAL.max(max_shards.saturating_mul(15))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shard {
    pub id: u32,
    pub count: u32,
}

impl Shard {
    pub const fn covers(self, guild_id: GuildId) -> bool {
        shard_index(guild_id, self.count) == self.id
    }

    pub const fn is_first(self) -> bool {
        self.id == 0
    }

    pub fn read(raw: &Value, max_shards: u32) -> Result<Self, String> {
        let pair = raw
            .as_array()
            .filter(|pair| pair.len() == 2)
            .and_then(|pair| Some((pair[0].as_u64()?, pair[1].as_u64()?)));
        let Some((id, count)) = pair else {
            return Err(
                "shard must be two whole numbers, [shard_id, num_shards], such as [0, 2]".into(),
            );
        };
        if !(1..=u64::from(max_shards)).contains(&count) {
            return Err(format!(
                "num_shards must be between 1 and {max_shards} on this instance"
            ));
        }
        if id >= count {
            return Err("shard_id starts at 0 and must be lower than num_shards".into());
        }
        Ok(Self {
            id: u32::try_from(id).unwrap_or_default(),
            count: u32::try_from(count).unwrap_or(1),
        })
    }
}

impl Serialize for Shard {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        [self.id, self.count].serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Shard {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        Self::read(&raw, u32::MAX).map_err(D::Error::custom)
    }
}

pub fn unsupported_with_shard(identify: &Value) -> Option<String> {
    let unsupported = |name: &str| {
        format!("rcord does not follow {name} in identify: remove it when shard is sent")
    };
    if identify.get("compress").and_then(Value::as_bool) == Some(true) {
        return Some(unsupported("compress"));
    }
    ["presence", "large_threshold"]
        .into_iter()
        .find(|name| identify.get(*name).is_some_and(|value| !value.is_null()))
        .map(unsupported)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStartLimit {
    pub total: u32,
    pub remaining: u32,
    pub reset_after: u64,
    pub max_concurrency: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayBot {
    pub url: String,
    pub shards: u32,
    pub session_start_limit: SessionStartLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventRoute {
    Connection,
    Every,
    Guild,
    First,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BotEvent {
    pub name: &'static str,
    pub gate: EventGate,
    pub route: EventRoute,
}

const fn told(name: &'static str, route: EventRoute) -> BotEvent {
    BotEvent {
        name,
        gate: EventGate::Always,
        route,
    }
}

const fn of_guild(name: &'static str, intent: Intents) -> BotEvent {
    BotEvent {
        name,
        gate: EventGate::Intent(intent),
        route: EventRoute::Guild,
    }
}

const fn direct(name: &'static str) -> BotEvent {
    BotEvent {
        name,
        gate: EventGate::Intent(Intents::DIRECT_MESSAGES),
        route: EventRoute::First,
    }
}

pub const BOT_EVENTS: &[BotEvent] = &[
    of_guild("MESSAGE_CREATE", Intents::GUILD_MESSAGES),
    of_guild("MESSAGE_UPDATE", Intents::GUILD_MESSAGES),
    of_guild("MESSAGE_DELETE", Intents::GUILD_MESSAGES),
    of_guild("MESSAGE_DELETE_BULK", Intents::GUILD_MESSAGES),
    of_guild("TYPING_START", Intents::GUILD_MESSAGES),
    of_guild("POLL_VOTE_UPDATE", Intents::GUILD_MESSAGES),
    of_guild(
        crate::channel_tools::MESSAGE_CROSSPOSTED,
        Intents::GUILD_MESSAGES,
    ),
    of_guild("REACTION_ADD", Intents::GUILD_REACTIONS),
    of_guild("REACTION_REMOVE", Intents::GUILD_REACTIONS),
    of_guild(
        crate::chat::MESSAGE_REACTION_REMOVE_ALL,
        Intents::GUILD_REACTIONS,
    ),
    told("READY", EventRoute::Connection),
    told("RESUMED", EventRoute::Connection),
    told("INTERACTION_CREATE", EventRoute::Guild),
    told("SESSIONS_REVOKED", EventRoute::Every),
    told(crate::bot_voice::VOICE_SERVER_UPDATE, EventRoute::Guild),
    told(
        crate::bot_voice::VOICE_STATE_REFUSED,
        EventRoute::Connection,
    ),
    of_guild("GUILD_CREATE", Intents::GUILDS),
    of_guild("GUILD_UPDATE", Intents::GUILDS),
    of_guild("GUILD_DELETE", Intents::GUILDS),
    of_guild("GUILD_ROLE_CREATE", Intents::GUILDS),
    of_guild("GUILD_ROLE_UPDATE", Intents::GUILDS),
    of_guild("GUILD_ROLE_DELETE", Intents::GUILDS),
    of_guild("GUILD_EMOJIS_UPDATE", Intents::GUILDS),
    of_guild(crate::chat::GUILD_STICKERS_UPDATE, Intents::GUILDS),
    of_guild("CHANNEL_CREATE", Intents::GUILDS),
    of_guild("CHANNEL_UPDATE", Intents::GUILDS),
    of_guild("CHANNEL_DELETE", Intents::GUILDS),
    of_guild("CHANNEL_OVERWRITE_UPDATE", Intents::GUILDS),
    of_guild("CHANNEL_OVERWRITE_DELETE", Intents::GUILDS),
    of_guild("CHANNEL_PERMISSIONS_SYNC", Intents::GUILDS),
    of_guild("CHANNEL_PINS_UPDATE", Intents::GUILDS),
    of_guild("THREAD_CREATE", Intents::GUILDS),
    of_guild("THREAD_UPDATE", Intents::GUILDS),
    of_guild("FORUM_UPDATE", Intents::GUILDS),
    of_guild("FORUM_POST_UPDATE", Intents::GUILDS),
    of_guild(crate::screening::GUILD_SCREENING_UPDATE, Intents::GUILDS),
    of_guild(crate::onboarding::GUILD_ONBOARDING_UPDATE, Intents::GUILDS),
    of_guild(
        crate::super_reactions::GUILD_SUPER_REACTIONS_UPDATE,
        Intents::GUILDS,
    ),
    of_guild("GUILD_MEMBER_ADD", Intents::GUILD_MEMBERS),
    of_guild("GUILD_MEMBER_UPDATE", Intents::GUILD_MEMBERS),
    of_guild("GUILD_MEMBER_REMOVE", Intents::GUILD_MEMBERS),
    of_guild("GUILD_MEMBER_PROFILE_UPDATE", Intents::GUILD_MEMBERS),
    of_guild("GUILD_BAN_ADD", Intents::GUILD_MEMBERS),
    of_guild("GUILD_BAN_REMOVE", Intents::GUILD_MEMBERS),
    of_guild("VOICE_STATE_UPDATE", Intents::GUILD_VOICE_STATES),
    of_guild(
        crate::stage::STAGE_STATE_UPDATE,
        Intents::GUILD_VOICE_STATES,
    ),
    of_guild(
        crate::channel_tools::VOICE_CHANNEL_STATUS_UPDATE,
        Intents::GUILD_VOICE_STATES,
    ),
    direct("DM_MESSAGE_CREATE"),
    direct("DM_MESSAGE_UPDATE"),
    direct("DM_MESSAGE_DELETE"),
    direct("DM_PINS_UPDATE"),
    direct("DM_REACTION_ADD"),
    direct("DM_REACTION_REMOVE"),
    direct("DM_UPDATE"),
    direct("DM_DELETE"),
];

pub fn bot_event(name: &str) -> Option<&'static BotEvent> {
    BOT_EVENTS.iter().find(|event| event.name == name)
}

pub fn shard_of_event(
    name: &str,
    data: Option<&Value>,
    guild_id: Option<GuildId>,
    num_shards: u32,
) -> Option<u32> {
    let route = bot_event(name).map_or(EventRoute::Guild, |event| event.route);
    let personal = name == crate::interaction::INTERACTION_CREATE
        && data
            .and_then(|data| data.get("integration_type"))
            .and_then(Value::as_str)
            == Some("user_install");
    match route {
        EventRoute::Every => None,
        EventRoute::First => Some(0),
        EventRoute::Guild | EventRoute::Connection if personal => Some(0),
        EventRoute::Guild | EventRoute::Connection => {
            Some(guild_id.map_or(0, |guild_id| shard_index(guild_id, num_shards)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::{BTreeMap, BTreeSet};

    const GATEWAY_DOC: &str = include_str!("../../../docs/protocol/gateway.md");
    const VECTORS: &str = include_str!("../../../docs/protocol/sharding-vectors.json");
    const TABLE_START: &str = "<!-- bot-events:start -->";
    const TABLE_END: &str = "<!-- bot-events:end -->";

    fn intent_name(gate: EventGate) -> String {
        match gate {
            EventGate::Always => "toujours".into(),
            EventGate::Intent(intent) => intent
                .iter_names()
                .map(|(name, _)| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(" + "),
            other => panic!("{other:?} is never told to a bot"),
        }
    }

    fn route_name(route: EventRoute) -> &'static str {
        match route {
            EventRoute::Connection => "la connexion concernée",
            EventRoute::Every => "toutes les parts",
            EventRoute::Guild => "la part du serveur",
            EventRoute::First => "la part 0",
        }
    }

    fn documented() -> BTreeMap<String, (String, String)> {
        let table = GATEWAY_DOC
            .split_once(TABLE_START)
            .and_then(|(_, rest)| rest.split_once(TABLE_END))
            .map(|(table, _)| table)
            .expect("the table of bot events in gateway.md");
        let mut listed = BTreeMap::new();
        for row in table.lines().filter(|line| line.starts_with("| `")) {
            let cells: Vec<&str> = row.trim_matches('|').split('|').map(str::trim).collect();
            let name = cells[0].trim_matches('`').to_string();
            let known = listed.insert(name.clone(), (cells[1].into(), cells[2].into()));
            assert!(known.is_none(), "{name} is listed twice in gateway.md");
        }
        listed
    }

    #[test]
    fn every_bot_event_and_its_shard_are_documented_and_nothing_else_is() {
        let documented = documented();
        let mut seen = BTreeSet::new();
        for event in BOT_EVENTS {
            assert!(
                seen.insert(event.name),
                "{} is classified twice",
                event.name
            );
            let (intent, route) = documented
                .get(event.name)
                .unwrap_or_else(|| panic!("{} is missing from gateway.md", event.name));
            assert_eq!(*intent, intent_name(event.gate), "{}", event.name);
            assert_eq!(route, route_name(event.route), "{}", event.name);
            assert_eq!(
                crate::application::event_gate(event.name),
                event.gate,
                "{}",
                event.name
            );
        }
        let unknown: Vec<&String> = documented
            .keys()
            .filter(|name| !seen.contains(name.as_str()))
            .collect();
        assert!(unknown.is_empty(), "{unknown:?}");
    }

    #[test]
    fn every_bot_event_reaches_exactly_one_shard_whatever_their_number() {
        for num_shards in 1..=BOT_MAX_SHARDS {
            for raw in [1_u64, 4_194_304, 197_351_055_245_312_000, u64::MAX] {
                let guild_id = GuildId::from_u64(raw);
                for event in BOT_EVENTS {
                    let owner = shard_of_event(event.name, None, Some(guild_id), num_shards);
                    let homeless = shard_of_event(event.name, None, None, num_shards);
                    match event.route {
                        EventRoute::Every => assert_eq!((owner, homeless), (None, None)),
                        EventRoute::First => assert_eq!((owner, homeless), (Some(0), Some(0))),
                        EventRoute::Guild | EventRoute::Connection => {
                            assert_eq!(owner, Some(shard_index(guild_id, num_shards)));
                            assert_eq!(homeless, Some(0));
                            let holders = (0..num_shards)
                                .map(|id| Shard {
                                    id,
                                    count: num_shards,
                                })
                                .filter(|shard| Some(shard.id) == owner)
                                .count();
                            assert_eq!(holders, 1, "{}", event.name);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_personal_command_goes_to_the_first_shard_even_with_a_server() {
        let guild_id = GuildId::from_u64(4_194_304);
        let place = |kind: &str| {
            let data = json!({ "guild_id": guild_id, "integration_type": kind });
            shard_of_event("INTERACTION_CREATE", Some(&data), Some(guild_id), 2)
        };
        assert_eq!(place("guild_install"), Some(1));
        assert_eq!(place("user_install"), Some(0));
        assert_eq!(
            serde_json::to_value(crate::application::IntegrationType::UserInstall).expect("json"),
            json!("user_install")
        );
    }

    #[test]
    fn the_formula_gives_the_shared_examples() {
        let vectors: Value = serde_json::from_str(VECTORS).expect("vectors");
        let cases = vectors["cases"].as_array().expect("cases");
        assert!(cases.len() >= 10);
        for case in cases {
            let guild_id: GuildId =
                serde_json::from_value(case["guild_id"].clone()).expect("a server");
            let number = |name: &str| u32::try_from(case[name].as_u64().expect(name)).expect(name);
            assert_eq!(
                shard_index(guild_id, number("num_shards")),
                number("shard_id"),
                "{case}"
            );
        }
    }

    #[test]
    fn a_shard_that_breaks_a_rule_is_refused_with_a_sentence_that_fits_a_close_frame() {
        let read = |raw: Value| Shard::read(&raw, BOT_MAX_SHARDS);
        assert_eq!(read(json!([0, 1])), Ok(Shard { id: 0, count: 1 }));
        assert_eq!(read(json!([63, 64])), Ok(Shard { id: 63, count: 64 }));
        for refused in [
            json!([2, 2]),
            json!([0, 0]),
            json!([0, 65]),
            json!([-1, 2]),
            json!([0.5, 2]),
            json!(["0", "2"]),
            json!([0]),
            json!([0, 1, 2]),
            json!([]),
            json!({ "id": 0, "count": 2 }),
            json!("0,2"),
            json!(1),
            json!(true),
            json!([null, 2]),
            json!([0, u64::MAX]),
        ] {
            let reason = read(refused.clone()).expect_err("refused");
            assert!(reason.len() <= CLOSE_REASON_MAX_BYTES, "{refused}");
        }
        for reason in [
            SHARD_FOR_BOTS_ONLY,
            SHARD_REPLACED,
            SHARDS_IN_USE,
            SHARDS_FULL,
        ] {
            assert!(reason.len() <= CLOSE_REASON_MAX_BYTES, "{reason}");
        }
    }

    #[test]
    fn discord_settings_that_rcord_does_not_follow_are_named() {
        assert_eq!(
            unsupported_with_shard(&json!({ "token": "x", "compress": false, "presence": null })),
            None
        );
        for (name, identify) in [
            ("compress", json!({ "compress": true })),
            ("presence", json!({ "presence": { "status": "idle" } })),
            ("large_threshold", json!({ "large_threshold": 50 })),
        ] {
            let reason = unsupported_with_shard(&identify).expect(name);
            assert!(reason.contains(name));
            assert!(reason.len() <= CLOSE_REASON_MAX_BYTES);
        }
    }

    #[test]
    fn one_shard_is_advised_per_thousand_servers() {
        let advised = |guilds| recommended_shards(guilds, BOT_MAX_SHARDS);
        assert_eq!(
            [0, 1, 1_000, 1_001, 2_000, 2_001].map(advised),
            [1, 1, 1, 2, 2, 3]
        );
        assert_eq!(advised(u64::MAX), BOT_MAX_SHARDS);
        assert_eq!(recommended_shards(5_000, 2), 2);
        assert_eq!(session_starts_total(BOT_MAX_SHARDS), SESSION_STARTS_TOTAL);
        assert_eq!(session_starts_total(256), 3_840);
    }

    #[test]
    fn a_shard_is_written_as_discord_writes_it() {
        let shard = Shard { id: 1, count: 4 };
        assert_eq!(serde_json::to_value(shard).expect("json"), json!([1, 4]));
        assert_eq!(
            serde_json::from_value::<Shard>(json!([1, 4])).expect("shard"),
            shard
        );
        assert!(serde_json::from_value::<Shard>(json!([4, 4])).is_err());
    }
}
