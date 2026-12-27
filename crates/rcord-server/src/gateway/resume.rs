use rcord_proto::gateway::GatewayFrame;
use rcord_proto::ids::UserId;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const REPLAY_CAPACITY: usize = 256;
const REPLAY_BYTES_PER_SESSION: usize = 4 * 1024 * 1024;
const REPLAY_BYTES_FLOOR: usize = 64 * 1024;
const REPLAY_BYTES_TOTAL: usize = 128 * 1024 * 1024;
const OUTBOUND_CAPACITY: usize = 256;
const NODE_BYTES: usize = 32;
const RESUME_WINDOW: Duration = Duration::from_secs(120);
const MAX_SESSIONS_PER_USER: usize = 8;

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

fn allowance(sessions: usize) -> usize {
    (REPLAY_BYTES_TOTAL / sessions.max(1)).clamp(REPLAY_BYTES_FLOOR, REPLAY_BYTES_PER_SESSION)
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
        .filter(|session| session.user_id == user_id)
        .count();
    if owned < MAX_SESSIONS_PER_USER {
        return;
    }
    let mut detached: Vec<(Instant, String)> = table
        .iter()
        .filter(|(_, session)| session.user_id == user_id)
        .filter_map(|(id, session)| session.detached_at.map(|at| (at, id.clone())))
        .collect();
    detached.sort();
    for (_, id) in detached.into_iter().take(owned + 1 - MAX_SESSIONS_PER_USER) {
        table.remove(&id);
    }
}

pub fn open(session_id: &str, user_id: UserId) -> SessionLink {
    let (outbound, inbox) = mpsc::channel(OUTBOUND_CAPACITY);
    let mut table = sessions();
    evict_stale(&mut table, user_id);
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
    let allowed = allowance(table.len());
    let session = table.get_mut(session_id)?;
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
        assert_eq!(allowance(1), REPLAY_BYTES_PER_SESSION);
        assert_eq!(allowance(1_024), REPLAY_BYTES_TOTAL / 1_024);
        assert_eq!(allowance(1_000_000), REPLAY_BYTES_FLOOR);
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
}
