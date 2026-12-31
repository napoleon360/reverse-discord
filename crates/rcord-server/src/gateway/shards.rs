use crate::gateway::bots::{lock, BotRegistry};
use crate::gateway::presence;
use rcord_proto::application::Intents;
use rcord_proto::ids::{ApplicationId, GuildId, UserId};
use rcord_proto::sharding::{
    session_starts_total, shard_index, SessionStartLimit, Shard, BOT_MAX_SHARDS,
    BOT_MAX_SHARDS_CEILING, SESSION_STARTS_WINDOW_SECS, SESSION_START_CONCURRENCY,
    SESSION_START_INTERVAL_SECS,
};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const BOT_MAX_SHARDS_ENV: &str = "RCORD_BOT_MAX_SHARDS";
const PLACES_PER_INSTANCE: usize = 4;
const PLACES_PER_OWNER: usize = 2;
const STARTS_WINDOW: Duration = Duration::from_secs(SESSION_STARTS_WINDOW_SECS);
const START_INTERVAL: Duration = Duration::from_secs(SESSION_START_INTERVAL_SECS);
const HELD: u8 = 0;
const SUCCEEDED: u8 = 1;
const MOVED: u8 = 2;

pub fn parse_max_shards(raw: &str) -> anyhow::Result<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(BOT_MAX_SHARDS);
    }
    let most: u32 = trimmed
        .parse()
        .map_err(|_| anyhow::anyhow!("{BOT_MAX_SHARDS_ENV} must be a whole number"))?;
    anyhow::ensure!(
        (1..=BOT_MAX_SHARDS_CEILING).contains(&most),
        "{BOT_MAX_SHARDS_ENV} must be between 1 and {BOT_MAX_SHARDS_CEILING}"
    );
    Ok(most)
}

pub fn max_shards_from_env() -> anyhow::Result<u32> {
    parse_max_shards(&std::env::var(BOT_MAX_SHARDS_ENV).unwrap_or_default())
}

#[derive(Clone, Copy, Debug)]
pub struct Robot {
    pub application_id: ApplicationId,
    pub bot_user_id: UserId,
    pub owner_id: UserId,
}

struct Holder {
    ticket: u64,
    session_id: String,
    fate: Arc<AtomicU8>,
}

struct Fleet {
    robot: Robot,
    count: u32,
    held: BTreeMap<u32, Holder>,
}

struct Starts {
    opened: Instant,
    used: u32,
    lanes: HashMap<u32, Instant>,
}

pub(super) struct Fleets {
    max_shards: u32,
    interval: Duration,
    live: HashMap<ApplicationId, Fleet>,
    robots: HashMap<UserId, ApplicationId>,
    starts: HashMap<ApplicationId, Starts>,
    tickets: u64,
}

impl Default for Fleets {
    fn default() -> Self {
        Self {
            max_shards: BOT_MAX_SHARDS,
            interval: START_INTERVAL,
            live: HashMap::new(),
            robots: HashMap::new(),
            starts: HashMap::new(),
            tickets: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShardRefusal {
    WithoutShard,
    OtherCount { held: usize, count: u32 },
    TooSoon(Duration),
    Spent(Duration),
    Full,
    Superseded,
    Expired,
}

pub struct ShardSeat {
    registry: Arc<BotRegistry>,
    robot: Robot,
    shard: Shard,
    ticket: u64,
    fate: Arc<AtomicU8>,
}

impl ShardSeat {
    pub fn shard(&self) -> Shard {
        self.shard
    }

    pub fn is_replaced(&self) -> bool {
        self.fate.load(Ordering::Acquire) != HELD
    }

    pub fn has_moved(&self) -> bool {
        self.fate.load(Ordering::Acquire) == MOVED
    }
}

impl Drop for ShardSeat {
    fn drop(&mut self) {
        let mut fleets = lock(&self.registry.fleets);
        let application_id = self.robot.application_id;
        let Some(fleet) = fleets.live.get_mut(&application_id) else {
            return;
        };
        let own = fleet
            .held
            .get(&self.shard.id)
            .is_some_and(|holder| holder.ticket == self.ticket);
        if !own {
            return;
        }
        fleet.held.remove(&self.shard.id);
        if fleet.held.is_empty() {
            fleets.live.remove(&application_id);
            fleets.robots.remove(&self.robot.bot_user_id);
        }
    }
}

impl Fleets {
    pub(super) fn is_live(&self, application_id: ApplicationId) -> bool {
        self.live.contains_key(&application_id)
    }

    fn crowded(&self, robot: Robot, shard: Shard) -> bool {
        let known = self
            .live
            .get(&robot.application_id)
            .is_some_and(|fleet| fleet.held.contains_key(&shard.id));
        if known {
            return false;
        }
        let places = self.max_shards as usize;
        let everyone: usize = self.live.values().map(|fleet| fleet.held.len()).sum();
        let owner: usize = self
            .live
            .values()
            .filter(|fleet| fleet.robot.owner_id == robot.owner_id)
            .map(|fleet| fleet.held.len())
            .sum();
        everyone >= places * PLACES_PER_INSTANCE || owner >= places * PLACES_PER_OWNER
    }

    fn conflict(&self, robot: Robot, shard: Shard) -> Option<ShardRefusal> {
        let fleet = self.live.get(&robot.application_id)?;
        (fleet.count != shard.count).then_some(ShardRefusal::OtherCount {
            held: fleet.held.len(),
            count: fleet.count,
        })
    }

    fn pace(&self, robot: Robot, shard: Shard, now: Instant) -> Result<(), ShardRefusal> {
        let Some(starts) = self.starts.get(&robot.application_id) else {
            return Ok(());
        };
        let elapsed = now.saturating_duration_since(starts.opened);
        if elapsed >= STARTS_WINDOW {
            return Ok(());
        }
        if starts.used >= session_starts_total(self.max_shards) {
            return Err(ShardRefusal::Spent(STARTS_WINDOW - elapsed));
        }
        let lane = shard.id % SESSION_START_CONCURRENCY;
        let elapsed = starts
            .lanes
            .get(&lane)
            .map(|last| now.saturating_duration_since(*last));
        match elapsed {
            Some(elapsed) if elapsed < self.interval => {
                Err(ShardRefusal::TooSoon(self.interval - elapsed))
            }
            _ => Ok(()),
        }
    }

    fn start(&mut self, robot: Robot, shard: Shard, now: Instant) {
        self.starts
            .retain(|_, starts| now.saturating_duration_since(starts.opened) < STARTS_WINDOW);
        let starts = self
            .starts
            .entry(robot.application_id)
            .or_insert_with(|| Starts {
                opened: now,
                used: 0,
                lanes: HashMap::new(),
            });
        starts
            .lanes
            .insert(shard.id % SESSION_START_CONCURRENCY, now);
        starts.used += 1;
    }

    fn seat(
        &mut self,
        robot: Robot,
        shard: Shard,
        session_id: &str,
        fate: u8,
    ) -> (u64, Arc<AtomicU8>) {
        self.tickets += 1;
        let ticket = self.tickets;
        let held = Arc::new(AtomicU8::new(HELD));
        let fleet = self
            .live
            .entry(robot.application_id)
            .or_insert_with(|| Fleet {
                robot,
                count: shard.count,
                held: BTreeMap::new(),
            });
        let holder = Holder {
            ticket,
            session_id: session_id.to_string(),
            fate: Arc::clone(&held),
        };
        if let Some(previous) = fleet.held.insert(shard.id, holder) {
            previous.fate.store(fate, Ordering::Release);
        }
        self.robots.insert(robot.bot_user_id, robot.application_id);
        (ticket, held)
    }
}

impl BotRegistry {
    pub fn set_max_shards(&self, most: u32) {
        lock(&self.fleets).max_shards = most.clamp(1, BOT_MAX_SHARDS_CEILING);
    }

    pub fn set_start_interval(&self, interval: Duration) {
        lock(&self.fleets).interval = interval;
    }

    pub fn max_shards(&self) -> u32 {
        lock(&self.fleets).max_shards
    }

    pub fn may_claim(&self, robot: Robot, shard: Shard, now: Instant) -> Result<(), ShardRefusal> {
        let fleets = lock(&self.fleets);
        self.vet(&fleets, robot, shard)?;
        fleets.pace(robot, shard, now)
    }

    fn vet(&self, fleets: &Fleets, robot: Robot, shard: Shard) -> Result<(), ShardRefusal> {
        if self.open_sessions(robot.application_id) > 0 {
            return Err(ShardRefusal::WithoutShard);
        }
        if let Some(conflict) = fleets.conflict(robot, shard) {
            return Err(conflict);
        }
        if fleets.crowded(robot, shard) {
            return Err(ShardRefusal::Full);
        }
        Ok(())
    }

    pub fn claim_shard<T>(
        self: &Arc<Self>,
        robot: Robot,
        shard: Shard,
        session_id: &str,
        (intents, now): (Intents, Instant),
        open: impl FnOnce(usize) -> T,
    ) -> Result<(ShardSeat, T), ShardRefusal> {
        let mut fleets = lock(&self.fleets);
        self.vet(&fleets, robot, shard)?;
        fleets.pace(robot, shard, now)?;
        fleets.start(robot, shard, now);
        let (ticket, fate) = fleets.seat(robot, shard, session_id, SUCCEEDED);
        lock(&self.intents).insert(robot.application_id, intents);
        let opened = open(fleets.max_shards as usize * PLACES_PER_OWNER);
        let seat = ShardSeat {
            registry: Arc::clone(self),
            robot,
            shard,
            ticket,
            fate,
        };
        Ok((seat, opened))
    }

    pub fn return_to_shard<T>(
        self: &Arc<Self>,
        robot: Robot,
        shard: Shard,
        session_id: &str,
        attach: impl FnOnce() -> Option<T>,
    ) -> Result<(ShardSeat, T), ShardRefusal> {
        let mut fleets = lock(&self.fleets);
        if self.open_sessions(robot.application_id) > 0 || fleets.conflict(robot, shard).is_some() {
            return Err(ShardRefusal::Expired);
        }
        if fleets.is_superseded(robot.application_id, shard, session_id) {
            return Err(ShardRefusal::Superseded);
        }
        if fleets.crowded(robot, shard) {
            return Err(ShardRefusal::Full);
        }
        let attached = attach().ok_or(ShardRefusal::Expired)?;
        let (ticket, fate) = fleets.seat(robot, shard, session_id, MOVED);
        let seat = ShardSeat {
            registry: Arc::clone(self),
            robot,
            shard,
            ticket,
            fate,
        };
        Ok((seat, attached))
    }

    pub fn is_superseded(
        &self,
        application_id: ApplicationId,
        shard: Shard,
        session_id: &str,
    ) -> bool {
        lock(&self.fleets).is_superseded(application_id, shard, session_id)
    }

    pub fn holds_shard(&self, bot_user_id: UserId, shard: Shard) -> bool {
        let fleets = lock(&self.fleets);
        fleets
            .fleet_of(bot_user_id)
            .is_some_and(|fleet| fleet.count == shard.count && fleet.held.contains_key(&shard.id))
    }

    pub fn open_shards(&self, application_id: ApplicationId) -> usize {
        lock(&self.fleets)
            .live
            .get(&application_id)
            .map_or(0, |fleet| fleet.held.len())
    }

    pub fn reaches(&self, bot_user_id: UserId, guild_id: Option<GuildId>) -> bool {
        if let Some(fleet) = lock(&self.fleets).fleet_of(bot_user_id) {
            let id = guild_id.map_or(0, |guild_id| shard_index(guild_id, fleet.count));
            return fleet.held.contains_key(&id);
        }
        presence::is_connected(bot_user_id)
    }

    pub fn start_limit(&self, application_id: ApplicationId, now: Instant) -> SessionStartLimit {
        let fleets = lock(&self.fleets);
        let total = session_starts_total(fleets.max_shards);
        let running = fleets.starts.get(&application_id).and_then(|starts| {
            let elapsed = now.saturating_duration_since(starts.opened);
            (elapsed < STARTS_WINDOW).then(|| (starts.used, STARTS_WINDOW - elapsed))
        });
        let (used, left) = running.unwrap_or((0, Duration::ZERO));
        SessionStartLimit {
            total,
            remaining: total.saturating_sub(used),
            reset_after: u64::try_from(left.as_millis()).unwrap_or(u64::MAX),
            max_concurrency: SESSION_START_CONCURRENCY,
        }
    }
}

impl Fleets {
    fn fleet_of(&self, bot_user_id: UserId) -> Option<&Fleet> {
        self.live.get(self.robots.get(&bot_user_id)?)
    }

    fn is_superseded(&self, application_id: ApplicationId, shard: Shard, session_id: &str) -> bool {
        self.live
            .get(&application_id)
            .and_then(|fleet| fleet.held.get(&shard.id))
            .is_some_and(|holder| holder.session_id != session_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> Arc<BotRegistry> {
        let registry = Arc::new(BotRegistry::default());
        registry.set_start_interval(Duration::ZERO);
        registry
    }

    fn robot(application: u64, owner: u64) -> Robot {
        Robot {
            application_id: ApplicationId::from_u64(application),
            bot_user_id: UserId::from_u64(application + 1_000_000),
            owner_id: UserId::from_u64(owner),
        }
    }

    fn claim(
        registry: &Arc<BotRegistry>,
        robot: Robot,
        (id, count): (u32, u32),
        session_id: &str,
        now: Instant,
    ) -> Result<ShardSeat, ShardRefusal> {
        let shard = Shard { id, count };
        registry
            .claim_shard(robot, shard, session_id, (Intents::all(), now), |_| ())
            .map(|(seat, ())| seat)
    }

    #[test]
    fn the_cap_is_read_and_bounded() {
        assert_eq!(parse_max_shards("").expect("default"), BOT_MAX_SHARDS);
        assert_eq!(parse_max_shards(" 128 ").expect("cap"), 128);
        for refused in ["0", "257", "-1", "beaucoup", "1.5"] {
            assert!(parse_max_shards(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_shard_has_one_holder_and_the_last_one_wins() {
        let (registry, now) = (registry(), Instant::now());
        let bot = robot(1, 1);
        let shard = Shard { id: 1, count: 2 };
        let old = claim(&registry, bot, (1, 2), "old", now).expect("old");
        assert!(!old.is_replaced());
        let new = claim(&registry, bot, (1, 2), "new", now).expect("new");
        assert!(old.is_replaced() && !old.has_moved());
        assert!(!new.is_replaced());
        assert_eq!(registry.open_shards(bot.application_id), 1);
        assert!(registry.is_superseded(bot.application_id, shard, "old"));
        assert!(!registry.is_superseded(bot.application_id, shard, "new"));
        drop(old);
        assert!(registry.holds_shard(bot.bot_user_id, shard));
        let stale = registry.return_to_shard(bot, shard, "old", || Some(()));
        assert_eq!(stale.err(), Some(ShardRefusal::Superseded));
        let lost = registry.return_to_shard(bot, shard, "new", || None::<()>);
        assert_eq!(lost.err(), Some(ShardRefusal::Expired));
        assert!(!new.is_replaced(), "a failed return disturbs nobody");
        let (back, ()) = registry
            .return_to_shard(bot, shard, "new", || Some(()))
            .expect("back");
        assert!(new.has_moved());
        drop(new);
        assert!(registry.holds_shard(bot.bot_user_id, shard));
        drop(back);
        assert!(!registry.holds_shard(bot.bot_user_id, shard));
        assert_eq!(registry.open_shards(bot.application_id), 0);
    }

    #[test]
    fn a_robot_keeps_one_number_of_shards_at_a_time() {
        let (registry, now) = (registry(), Instant::now());
        let bot = robot(2, 2);
        let whole = registry.occupy(bot.application_id).expect("a single");
        let refused = claim(&registry, bot, (0, 2), "a", now).err();
        assert_eq!(refused, Some(ShardRefusal::WithoutShard));
        let shard = Shard { id: 0, count: 2 };
        assert_eq!(
            registry.may_claim(bot, shard, now),
            Err(ShardRefusal::WithoutShard)
        );
        drop(whole);
        assert_eq!(registry.may_claim(bot, shard, now), Ok(()));
        let limit = registry.start_limit(bot.application_id, now);
        assert_eq!(limit.remaining, limit.total, "a question costs nothing");
        let first = claim(&registry, bot, (0, 2), "a", now).expect("first");
        let refused = claim(&registry, bot, (0, 3), "b", now).err();
        assert_eq!(
            refused,
            Some(ShardRefusal::OtherCount { held: 1, count: 2 })
        );
        assert!(registry.occupy(bot.application_id).is_none());
        let limit = registry.start_limit(bot.application_id, now);
        assert_eq!(limit.remaining, limit.total - 1, "refusals cost nothing");
        drop(first);
        assert!(registry.occupy(bot.application_id).is_some());
        assert!(claim(&registry, bot, (0, 3), "b", now).is_ok());
    }

    #[test]
    fn each_shard_answers_for_its_own_servers() {
        let (registry, now) = (registry(), Instant::now());
        let bot = robot(3, 3);
        let even = GuildId::from_u64(2 << 22);
        let odd = GuildId::from_u64(3 << 22);
        assert!(!registry.reaches(bot.bot_user_id, Some(odd)));
        let second = claim(&registry, bot, (1, 2), "b", now).expect("second");
        assert!(registry.reaches(bot.bot_user_id, Some(odd)));
        assert!(!registry.reaches(bot.bot_user_id, Some(even)));
        assert!(!registry.reaches(bot.bot_user_id, None));
        let first = claim(&registry, bot, (0, 2), "a", now).expect("first");
        assert!(registry.reaches(bot.bot_user_id, Some(even)));
        assert!(registry.reaches(bot.bot_user_id, None));
        drop((first, second));
        assert!(!registry.reaches(bot.bot_user_id, Some(odd)));
    }

    #[test]
    fn starts_are_paced_for_each_half_of_the_shards() {
        let (registry, now) = (Arc::new(BotRegistry::default()), Instant::now());
        let bot = robot(4, 4);
        let _first = claim(&registry, bot, (0, 4), "a", now).expect("0");
        let _second = claim(&registry, bot, (1, 4), "b", now).expect("1");
        let soon = now + Duration::from_secs(2);
        let refused = claim(&registry, bot, (2, 4), "c", soon).err();
        assert_eq!(refused, Some(ShardRefusal::TooSoon(Duration::from_secs(3))));
        assert_eq!(
            registry
                .may_claim(bot, Shard { id: 2, count: 4 }, soon)
                .err(),
            refused
        );
        let other = robot(5, 5);
        assert!(claim(&registry, other, (2, 4), "d", soon).is_ok());
        let later = now + START_INTERVAL;
        let _third = claim(&registry, bot, (2, 4), "c", later).expect("2");
        let _fourth = claim(&registry, bot, (3, 4), "e", later).expect("3");
        let limit = registry.start_limit(bot.application_id, later);
        assert_eq!((limit.total, limit.remaining), (1_000, 996));
    }

    #[test]
    fn a_day_of_starts_is_counted_and_says_when_it_ends() {
        let (registry, now) = (registry(), Instant::now());
        let bot = robot(6, 6);
        for restart in 0..10 {
            for id in 0..BOT_MAX_SHARDS {
                let session = format!("{restart}-{id}");
                let started = claim(&registry, bot, (id, BOT_MAX_SHARDS), &session, now);
                assert!(started.is_ok(), "ten restarts of every shard are allowed");
            }
        }
        for _ in 0..360 {
            claim(&registry, bot, (0, 1), "loop", now).expect("still allowed");
        }
        let later = now + Duration::from_secs(3_600);
        let refused = claim(&registry, bot, (0, 1), "loop", later).err();
        let left = STARTS_WINDOW - Duration::from_secs(3_600);
        assert_eq!(refused, Some(ShardRefusal::Spent(left)));
        registry.forget(bot.application_id);
        let limit = registry.start_limit(bot.application_id, later);
        assert_eq!(limit.remaining, 0, "another token does not reset the count");
        assert_eq!(u128::from(limit.reset_after), left.as_millis());
        let other = robot(7, 6);
        assert!(claim(&registry, other, (0, 1), "x", later).is_ok());
        let tomorrow = now + STARTS_WINDOW;
        assert!(claim(&registry, bot, (0, 1), "loop", tomorrow).is_ok());
    }

    #[test]
    fn an_owner_fills_its_own_places_and_not_those_of_the_others() {
        let (registry, now) = (registry(), Instant::now());
        registry.set_max_shards(2);
        let mut held = Vec::new();
        for application in 10..12 {
            for id in 0..2 {
                let bot = robot(application, 1);
                held.push(claim(&registry, bot, (id, 2), "s", now).expect("a place"));
            }
        }
        let full = claim(&registry, robot(12, 1), (0, 2), "s", now).err();
        assert_eq!(full, Some(ShardRefusal::Full));
        held.push(claim(&registry, robot(10, 1), (0, 2), "t", now).expect("the same place"));
        for application in 20..22 {
            for id in 0..2 {
                let bot = robot(application, 2);
                held.push(claim(&registry, bot, (id, 2), "s", now).expect("a place"));
            }
        }
        let full = claim(&registry, robot(30, 3), (0, 2), "s", now).err();
        assert_eq!(full, Some(ShardRefusal::Full));
    }
}
