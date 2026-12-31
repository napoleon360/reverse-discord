use rcord_proto::application::Intents;
use rcord_proto::gateway::GatewayFrame;
use rcord_proto::ids::UserId;
use rcord_proto::sharding::Shard;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const REPLAY_CAPACITY: usize = 256;
const REPLAY_BYTES_PER_SESSION: usize = 4 * 1024 * 1024;
const REPLAY_BYTES_FLOOR: usize = 64 * 1024;
const REPLAY_BYTES_TOTAL: usize = 128 * 1024 * 1024;
const REPLAY_BYTES_LANES: usize = 32 * 1024 * 1024;
const OUTBOUND_CAPACITY: usize = 256;
const NODE_BYTES: usize = 32;
const RESUME_WINDOW: Duration = Duration::from_secs(120);
const MAX_SESSIONS_PER_USER: usize = 8;
const ENDED_SESSIONS_KEPT: usize = 16;

static LANES: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    pub shard: Shard,
    pub requested: Intents,
    pub owner_id: UserId,
}

struct LaneShare;

impl LaneShare {
    fn take() -> Self {
        LANES.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for LaneShare {
    fn drop(&mut self) {
        LANES.fetch_sub(1, Ordering::Relaxed);
    }
}

pub struct SessionReplay {
    pub user_id: UserId,
    pub seq: u64,
    pub events: VecDeque<(u64, GatewayFrame)>,
    weights: VecDeque<usize>,
    bytes: usize,
    epoch: u64,
    outbound: Option<mpsc::Sender<GatewayFrame>>,
    detached_at: Option<Instant>,
    gapped: bool,
    lane: Option<Lane>,
    ended: Vec<String>,
    _share: Option<LaneShare>,
}

pub struct SessionLink {
    pub epoch: u64,
    pub inbox: mpsc::Receiver<GatewayFrame>,
    pub missed: Vec<GatewayFrame>,
    pub fresh: bool,
}

impl SessionReplay {
    fn keep(&mut self, seq: u64, frame: GatewayFrame, allowed: usize) {
        let weight = frame.d.as_ref().map_or(NODE_BYTES, weight_of);
        self.events.push_back((seq, frame));
        self.weights.push_back(weight);
        self.bytes += weight;
        while self.events.len() > REPLAY_CAPACITY || (self.bytes > allowed && self.events.len() > 1)
        {
            self.events.pop_front();
            self.bytes -= self.weights.pop_front().unwrap_or_default();
        }
    }

    fn forget(&mut self) {
        self.events.clear();
        self.weights.clear();
        self.bytes = 0;
    }
}

fn weight_of(value: &Value) -> usize {
    let inside = match value {
        Value::Null | Value::Bool(_) | Value::Number(_) => 0,
        Value::String(text) => text.len(),
        Value::Array(items) => items.iter().map(weight_of).sum(),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| NODE_BYTES + name.len() + weight_of(value))
            .sum(),
    };
    NODE_BYTES + inside
}

fn share(total: usize, sessions: usize) -> usize {
    (total / sessions.max(1)).clamp(REPLAY_BYTES_FLOOR, REPLAY_BYTES_PER_SESSION)
}

fn allowance(sessions: usize, lanes: usize, in_lane: bool) -> usize {
    if in_lane {
        share(REPLAY_BYTES_LANES, lanes)
    } else {
        share(REPLAY_BYTES_TOTAL, sessions.saturating_sub(lanes))
    }
}

static SESSIONS: OnceLock<Mutex<HashMap<String, SessionReplay>>> = OnceLock::new();

fn sessions() -> MutexGuard<'static, HashMap<String, SessionReplay>> {
    SESSIONS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn evict_stale(table: &mut HashMap<String, SessionReplay>, user_id: UserId) {
    let owned = table
        .values()
        .filter(|session| session.user_id == user_id && session.lane.is_none())
        .count();
    if owned < MAX_SESSIONS_PER_USER {
        return;
    }
    let mut detached: Vec<(Instant, String)> = table
        .iter()
        .filter(|(_, session)| session.user_id == user_id && session.lane.is_none())
        .filter_map(|(id, session)| session.detached_at.map(|at| (at, id.clone())))
        .collect();
    detached.sort();
    for (_, id) in detached.into_iter().take(owned + 1 - MAX_SESSIONS_PER_USER) {
        table.remove(&id);
    }
}

fn evict_lanes(table: &mut HashMap<String, SessionReplay>, owner_id: UserId, most: usize) {
    let owned =
        |session: &SessionReplay| session.lane.is_some_and(|lane| lane.owner_id == owner_id);
    let held = table.values().filter(|session| owned(session)).count();
    if held < most {
        return;
    }
    let mut detached: Vec<(Instant, String)> = table
        .iter()
        .filter(|(_, session)| owned(session))
        .filter_map(|(id, session)| session.detached_at.map(|at| (at, id.clone())))
        .collect();
    detached.sort();
    for (_, id) in detached.into_iter().take(held + 1 - most) {
        table.remove(&id);
    }
}

fn ended_by(table: &HashMap<String, SessionReplay>, user_id: UserId, shard: Shard) -> Vec<String> {
    let before = || {
        table.iter().filter(|(_, session)| {
            session.user_id == user_id && session.lane.is_some_and(|lane| lane.shard == shard)
        })
    };
    before()
        .map(|(id, _)| id)
        .chain(before().flat_map(|(_, session)| &session.ended))
        .take(ENDED_SESSIONS_KEPT)
        .cloned()
        .collect()
}

pub fn open(session_id: &str, user_id: UserId) -> SessionLink {
    opened(session_id, user_id, None, Vec::new())
}

pub fn open_shard(
    session_id: &str,
    user_id: UserId,
    lane: Lane,
    most_per_owner: usize,
) -> SessionLink {
    let shard = lane.shard;
    let ended = ended_by(&sessions(), user_id, shard);
    drop_detached(user_id, |other| {
        other.is_none_or(|other| other.count != shard.count || other.id == shard.id)
    });
    evict_lanes(&mut sessions(), lane.owner_id, most_per_owner);
    opened(session_id, user_id, Some(lane), ended)
}

fn opened(
    session_id: &str,
    user_id: UserId,
    lane: Option<Lane>,
    ended: Vec<String>,
) -> SessionLink {
    let (outbound, inbox) = mpsc::channel(OUTBOUND_CAPACITY);
    let mut table = sessions();
    if lane.is_none() {
        evict_stale(&mut table, user_id);
    }
    table.insert(
        session_id.to_string(),
        SessionReplay {
            user_id,
            seq: 0,
            events: VecDeque::with_capacity(REPLAY_CAPACITY),
            weights: VecDeque::with_capacity(REPLAY_CAPACITY),
            bytes: 0,
            epoch: 1,
            outbound: Some(outbound),
            detached_at: None,
            gapped: false,
            lane,
            ended,
            _share: lane.map(|_| LaneShare::take()),
        },
    );
    SessionLink {
        epoch: 1,
        inbox,
        missed: Vec::new(),
        fresh: false,
    }
}

pub fn record(session_id: &str, mut frame: GatewayFrame) -> Option<u64> {
    let mut table = sessions();
    let held = table.len();
    let session = table.get_mut(session_id)?;
    let allowed = allowance(held, LANES.load(Ordering::Relaxed), session.lane.is_some());
    session.seq += 1;
    let seq = session.seq;
    frame.s = Some(seq);
    session.keep(seq, frame.clone(), allowed);
    let delivered = match &session.outbound {
        Some(outbound) => outbound.try_send(frame).is_ok(),
        None => true,
    };
    if !delivered {
        session.outbound = None;
        session.detached_at = Some(Instant::now());
    }
    Some(seq)
}

pub fn attach(session_id: &str, user_id: UserId, after_seq: u64) -> Option<SessionLink> {
    let mut table = sessions();
    let session = table.get_mut(session_id)?;
    if session.user_id != user_id || after_seq > session.seq {
        return None;
    }
    let expired = session
        .detached_at
        .is_some_and(|at| at.elapsed() >= RESUME_WINDOW);
    if session.gapped && !expired {
        session.forget();
        session.gapped = false;
        let (outbound, inbox) = mpsc::channel(OUTBOUND_CAPACITY);
        session.epoch += 1;
        session.outbound = Some(outbound);
        session.detached_at = None;
        return Some(SessionLink {
            epoch: session.epoch,
            inbox,
            missed: Vec::new(),
            fresh: true,
        });
    }
    let behind = session.seq - after_seq;
    let buffered = session.events.len() as u64;
    if expired || behind > buffered {
        table.remove(session_id);
        return None;
    }
    let missed = session
        .events
        .iter()
        .filter(|(seq, _)| *seq > after_seq)
        .map(|(_, frame)| frame.clone())
        .collect();
    let (outbound, inbox) = mpsc::channel(OUTBOUND_CAPACITY);
    session.epoch += 1;
    session.outbound = Some(outbound);
    session.detached_at = None;
    Some(SessionLink {
        epoch: session.epoch,
        inbox,
        missed,
        fresh: false,
    })
}

pub fn lane_of(session_id: &str, user_id: UserId) -> Option<Lane> {
    sessions()
        .get(session_id)
        .filter(|session| session.user_id == user_id)
        .and_then(|session| session.lane)
}

pub fn has_live_heir(session_id: &str, user_id: UserId) -> bool {
    sessions().values().any(|session| {
        session.user_id == user_id
            && session.detached_at.is_none()
            && session.ended.iter().any(|ended| ended == session_id)
    })
}

pub fn drop_detached(user_id: UserId, stale: impl Fn(Option<Shard>) -> bool) {
    sessions().retain(|_, session| {
        session.user_id != user_id
            || session.detached_at.is_none()
            || !stale(session.lane.map(|lane| lane.shard))
    });
}

pub fn interrupt(session_id: &str) {
    let mut table = sessions();
    if let Some(session) = table.get_mut(session_id) {
        session.gapped = true;
        session.outbound = None;
        if session.detached_at.is_none() {
            session.detached_at = Some(Instant::now());
        }
    }
}

pub fn detach(session_id: &str, epoch: u64) {
    let mut table = sessions();
    if let Some(session) = table.get_mut(session_id) {
        if session.epoch == epoch && session.detached_at.is_none() {
            session.outbound = None;
            session.detached_at = Some(Instant::now());
        }
    }
}

pub fn sweep(session_id: &str) -> bool {
    let mut table = sessions();
    let expired = match table.get(session_id) {
        Some(session) => session
            .detached_at
            .is_some_and(|at| at.elapsed() >= RESUME_WINDOW),
        None => return false,
    };
    if expired {
        table.remove(session_id);
    }
    !expired
}

pub fn close(session_id: &str) {
    sessions().remove(session_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(name: &str) -> GatewayFrame {
        GatewayFrame::dispatch(0, name, serde_json::json!({}))
    }

    #[test]
    fn numbers_frames_and_replays_missed_ones() {
        let user = UserId::from_u64(41_001);
        let mut link = open("resume-test-replay", user);
        assert_eq!(record("resume-test-replay", event("A")), Some(1));
        assert_eq!(record("resume-test-replay", event("B")), Some(2));
        assert_eq!(record("resume-test-replay", event("C")), Some(3));
        assert_eq!(
            link.inbox.try_recv().ok().and_then(|frame| frame.s),
            Some(1)
        );
        detach("resume-test-replay", link.epoch);

        let resumed = attach("resume-test-replay", user, 1).expect("resumable");
        let replayed: Vec<Option<u64>> = resumed.missed.iter().map(|frame| frame.s).collect();
        assert_eq!(replayed, [Some(2), Some(3)]);
        assert_eq!(resumed.epoch, link.epoch + 1);
        close("resume-test-replay");
        assert!(!sweep("resume-test-replay"));
    }

    #[test]
    fn a_lagging_session_resumes_from_a_fresh_snapshot_instead_of_a_silent_gap() {
        let user = UserId::from_u64(41_009);
        let mut link = open("resume-test-gap", user);
        record("resume-test-gap", event("A"));
        assert!(link.inbox.try_recv().is_ok());
        interrupt("resume-test-gap");
        assert!(
            link.inbox.try_recv().is_err(),
            "the live socket loses its feed and must reconnect"
        );
        record("resume-test-gap", event("B"));
        let resumed = attach("resume-test-gap", user, 1).expect("still resumable");
        assert!(resumed.fresh, "a gapped session asks for a fresh snapshot");
        assert!(
            resumed.missed.is_empty(),
            "nothing is replayed over the gap"
        );
        assert_eq!(resumed.epoch, link.epoch + 1);
        assert_eq!(record("resume-test-gap", event("C")), Some(3));
        detach("resume-test-gap", resumed.epoch);
        let again = attach("resume-test-gap", user, 3).expect("plain resume");
        assert!(!again.fresh);
        close("resume-test-gap");
    }

    #[test]
    fn rejects_foreign_user_future_seq_and_gaps() {
        let user = UserId::from_u64(41_002);
        let link = open("resume-test-reject", user);
        for _ in 0..(REPLAY_CAPACITY + 10) {
            record("resume-test-reject", event("E"));
        }
        detach("resume-test-reject", link.epoch);
        assert!(attach("resume-test-reject", UserId::from_u64(1), 260).is_none());
        assert!(attach("resume-test-reject", user, 10_000).is_none());
        assert!(sweep("resume-test-reject"));
        assert!(attach("resume-test-reject", user, 2).is_none());
        assert!(!sweep("resume-test-reject"));
    }

    #[test]
    fn a_full_outbound_queue_detaches_the_link_without_losing_recorded_events() {
        let user = UserId::from_u64(41_004);
        let mut link = open("resume-test-overflow", user);
        for _ in 0..OUTBOUND_CAPACITY {
            assert!(record("resume-test-overflow", event("E")).is_some());
        }
        assert_eq!(
            record("resume-test-overflow", event("OVERFLOW")),
            Some(OUTBOUND_CAPACITY as u64 + 1)
        );
        let mut delivered = 0;
        while let Ok(frame) = link.inbox.try_recv() {
            delivered += 1;
            assert_eq!(frame.s, Some(delivered));
        }
        assert_eq!(delivered, OUTBOUND_CAPACITY as u64);
        assert!(matches!(
            link.inbox.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));

        let resumed = attach("resume-test-overflow", user, delivered).expect("still resumable");
        assert_eq!(resumed.missed.len(), 1);
        assert_eq!(resumed.missed[0].t.as_deref(), Some("OVERFLOW"));
        assert_eq!(resumed.missed[0].s, Some(delivered + 1));
        close("resume-test-overflow");
    }

    #[test]
    fn heavy_events_leave_the_buffer_before_it_outgrows_its_share_of_the_memory() {
        let user = UserId::from_u64(41_010);
        let link = open("resume-test-heavy", user);
        let heavy = "x".repeat(REPLAY_BYTES_PER_SESSION / 8);
        for _ in 0..20 {
            let frame = GatewayFrame::dispatch(0, "HEAVY", serde_json::json!({ "text": heavy }));
            record("resume-test-heavy", frame);
        }
        let (kept, bytes) = {
            let table = sessions();
            let session = table.get("resume-test-heavy").expect("a session");
            assert_eq!(session.weights.len(), session.events.len());
            assert_eq!(session.weights.iter().sum::<usize>(), session.bytes);
            (session.events.len() as u64, session.bytes)
        };
        assert!(bytes <= REPLAY_BYTES_PER_SESSION, "{bytes}");
        assert!((1..8).contains(&kept), "{kept}");
        detach("resume-test-heavy", link.epoch);
        let resumed = attach("resume-test-heavy", user, 20 - kept).expect("still there");
        assert_eq!(resumed.missed.len() as u64, kept);
        detach("resume-test-heavy", resumed.epoch);
        assert!(
            attach("resume-test-heavy", user, 19 - kept).is_none(),
            "a client that missed more starts again from a full snapshot"
        );
        let apart = |sessions: usize| allowance(sessions, 0, false);
        assert_eq!(apart(1), REPLAY_BYTES_PER_SESSION);
        assert_eq!(apart(1_024), REPLAY_BYTES_TOTAL / 1_024);
        assert_eq!(apart(1_000_000), REPLAY_BYTES_FLOOR);
    }

    #[test]
    fn the_shards_of_robots_take_no_memory_from_the_other_sessions() {
        for people in [1, 30, 200, 5_000] {
            let alone = allowance(people, 0, false);
            for lanes in [1, 64, 256] {
                assert_eq!(allowance(people + lanes, lanes, false), alone);
            }
        }
        assert_eq!(allowance(300, 64, true), REPLAY_BYTES_LANES / 64);
        assert_eq!(allowance(300, 1, true), REPLAY_BYTES_PER_SESSION);
        assert_eq!(allowance(300, 256, true), REPLAY_BYTES_LANES / 256);
    }

    #[test]
    fn a_closed_session_ends_its_link_and_refuses_any_resume() {
        let user = UserId::from_u64(41_005);
        let mut link = open("resume-test-closed", user);
        assert_eq!(record("resume-test-closed", event("A")), Some(1));
        close("resume-test-closed");
        assert_eq!(
            link.inbox.try_recv().ok().and_then(|frame| frame.s),
            Some(1)
        );
        assert!(matches!(
            link.inbox.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        assert!(record("resume-test-closed", event("B")).is_none());
        assert!(attach("resume-test-closed", user, 1).is_none());
    }

    #[test]
    fn stale_detach_does_not_drop_a_resumed_link() {
        let user = UserId::from_u64(41_003);
        let first = open("resume-test-epoch", user);
        let mut second = attach("resume-test-epoch", user, 0).expect("resumable");
        detach("resume-test-epoch", first.epoch);
        assert_eq!(record("resume-test-epoch", event("A")), Some(1));
        assert_eq!(
            second.inbox.try_recv().ok().and_then(|frame| frame.s),
            Some(1)
        );
        close("resume-test-epoch");
    }

    fn lane(id: u32, count: u32, owner: u64) -> Lane {
        Lane {
            shard: Shard { id, count },
            requested: Intents::all(),
            owner_id: UserId::from_u64(owner),
        }
    }

    #[test]
    fn a_new_shard_ends_the_sleeping_sessions_it_replaces_and_no_other() {
        let bot = UserId::from_u64(41_101);
        let sleep = |id: &str, link: SessionLink| detach(id, link.epoch);
        sleep("lane-0", open_shard("lane-0", bot, lane(0, 2, 41_100), 8));
        sleep("lane-1", open_shard("lane-1", bot, lane(1, 2, 41_100), 8));
        assert!(sweep("lane-0") && sweep("lane-1"));
        let awake = open_shard("lane-0-bis", bot, lane(0, 2, 41_100), 8);
        assert!(!sweep("lane-0"));
        assert!(sweep("lane-1"));
        assert_eq!(lane_of("lane-1", bot), Some(lane(1, 2, 41_100)));
        assert_eq!(lane_of("lane-1", UserId::from_u64(1)), None);
        open_shard("lane-3", bot, lane(2, 3, 41_100), 8);
        assert!(!sweep("lane-1"), "another number of shards ends the rest");
        assert!(sweep("lane-0-bis"), "a session in use is left alone");
        assert!(has_live_heir("lane-0", bot));
        assert!(!has_live_heir("lane-0", UserId::from_u64(1)));
        assert!(!has_live_heir("lane-1", bot), "nobody took that shard");
        detach("lane-0-bis", awake.epoch);
        assert!(!has_live_heir("lane-0", bot), "the heir sleeps too");
        drop(awake);
        for id in ["lane-0-bis", "lane-3"] {
            close(id);
        }
    }

    #[test]
    fn an_owner_keeps_a_bounded_number_of_sleeping_shards() {
        let owner = 41_200;
        for application in 0..6_u64 {
            let bot = UserId::from_u64(41_201 + application);
            let id = format!("owned-{application}");
            let link = open_shard(&id, bot, lane(0, 1, owner), 4);
            detach(&id, link.epoch);
        }
        let kept: Vec<bool> = (0..6).map(|n| sweep(&format!("owned-{n}"))).collect();
        assert_eq!(kept, [false, false, true, true, true, true]);
        for application in 2..6 {
            close(&format!("owned-{application}"));
        }
    }
}
