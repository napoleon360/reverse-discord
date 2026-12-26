use super::{VoiceRegistry, RESTART_GRACE};
use rcord_common::time::unix_now_ms;
use rcord_proto::ids::UserId;
use std::collections::{BTreeSet, HashMap};
use std::time::Instant;

pub type Change = (UserId, Option<i64>);

#[derive(Clone, Copy)]
struct Departure {
    at: i64,
    until: Instant,
}

#[derive(Default)]
pub(super) struct Departures {
    closed: HashMap<UserId, Departure>,
    unwritten: BTreeSet<UserId>,
    missed: BTreeSet<UserId>,
}

impl Departures {
    pub fn note(&mut self, user_id: UserId) {
        let departure = Departure {
            at: i64::try_from(unix_now_ms() / 1_000).unwrap_or(i64::MAX),
            until: Instant::now() + RESTART_GRACE,
        };
        self.closed.insert(user_id, departure);
        self.unwritten.insert(user_id);
    }

    pub fn forget(&mut self, user_id: UserId) {
        if self.closed.remove(&user_id).is_some() {
            self.unwritten.insert(user_id);
        }
    }

    fn wanted(&self, user_id: UserId) -> Change {
        (
            user_id,
            self.closed.get(&user_id).map(|departure| departure.at),
        )
    }
}

impl VoiceRegistry {
    pub fn departures_to_write(&self) -> Vec<Change> {
        let table = self.table();
        let departures = &table.states.departures;
        let unwritten = departures.unwritten.iter();
        unwritten
            .map(|user_id| departures.wanted(*user_id))
            .collect()
    }

    pub fn departures_written(&self, written: &[Change]) {
        let departures = &mut self.table().states.departures;
        for change in written {
            if departures.wanted(change.0) == *change {
                departures.unwritten.remove(&change.0);
            }
        }
    }

    pub fn departures_missed(&self, missed: &[Change]) {
        let departures = &mut self.table().states.departures;
        for (user_id, _) in missed {
            departures.unwritten.remove(user_id);
            departures.missed.insert(*user_id);
        }
    }

    pub fn retry_departures(&self) {
        let departures = &mut self.table().states.departures;
        departures.unwritten.append(&mut departures.missed);
    }

    pub fn expire_departures(&self, now: Instant) {
        let departures = &mut self.table().states.departures;
        let expired: Vec<UserId> = departures
            .closed
            .iter()
            .filter(|(_, departure)| departure.until <= now)
            .map(|(user_id, _)| *user_id)
            .collect();
        for user_id in expired {
            departures.forget(user_id);
        }
    }

    pub fn recall_departures(&self, stored: &[(UserId, i64)], since: i64) {
        let mut table = self.table();
        let until = table.states.unsure_until;
        for (user_id, at) in stored {
            let states = &mut table.states;
            let departures = &states.departures;
            if departures.closed.contains_key(user_id) {
                continue;
            }
            let recent = until.filter(|_| *at > since && !states.knows(*user_id));
            if let Some(until) = recent {
                states.know(*user_id);
                let departure = Departure { at: *at, until };
                states.departures.closed.insert(*user_id, departure);
                states.departures.unwritten.remove(user_id);
            } else {
                states.departures.unwritten.insert(*user_id);
            }
        }
    }
}
