use super::{Table, VoiceRegistry, VoiceState, RESTART_GRACE};
use rcord_common::time::unix_now_ms;
use rcord_db::repos::voice_places::KeptPlace;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::voice::VoiceTarget;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub type Change = (UserId, Option<KeptPlace>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Unread,
    Absent,
    Kept(KeptPlace),
}

#[derive(Default)]
pub(super) struct Ledger {
    rows: HashMap<UserId, Row>,
    missed: HashSet<UserId>,
    recalled: bool,
    touched: bool,
}

impl Ledger {
    pub fn touch(&mut self) {
        self.touched = true;
    }

    pub fn recalled(&self) -> bool {
        self.recalled
    }

    fn row(&self, user_id: UserId) -> Row {
        let unread = if self.recalled {
            Row::Absent
        } else {
            Row::Unread
        };
        self.rows.get(&user_id).copied().unwrap_or(unread)
    }

    fn differs(&self, (user_id, wanted): &Change) -> bool {
        self.row(*user_id) != wanted.map_or(Row::Absent, Row::Kept)
    }

    fn note(&mut self, user_id: UserId, row: Row) {
        if row == Row::Absent && self.recalled {
            self.rows.remove(&user_id);
        } else {
            self.rows.insert(user_id, row);
        }
    }
}

impl Table {
    fn kept_place(&self, place: &VoiceState, answered: bool) -> Option<KeptPlace> {
        Some(KeptPlace {
            session_id: place.session?,
            target: place.target(),
            answered,
        })
    }

    fn places_wanted(&self, now: Instant) -> HashMap<UserId, KeptPlace> {
        let answered = |dm_id: ChannelId| self.calls.get(&dm_id).is_some_and(|call| call.answered);
        let tickets = self
            .states
            .tickets()
            .filter(|(_, ticket)| now.saturating_duration_since(ticket.at) < RESTART_GRACE)
            .map(|(user_id, ticket)| (user_id, self.kept_place(&ticket.place, ticket.answered)));
        let people = self.states.people().map(|(user_id, place)| {
            let answered = place.dm_id().is_some_and(answered);
            (user_id, self.kept_place(place, answered))
        });
        tickets
            .chain(people)
            .filter_map(|(user_id, place)| Some((user_id, place?)))
            .collect()
    }

    pub(super) fn place_changes(&self, now: Instant) -> Vec<Change> {
        let ledger = &self.states.ledger;
        let wanted = self.places_wanted(now);
        let known = self.states.known().filter(|_| !ledger.recalled);
        let concerned: HashSet<UserId> = wanted
            .keys()
            .chain(ledger.rows.keys())
            .copied()
            .chain(known)
            .collect();
        concerned
            .into_iter()
            .filter(|user_id| !ledger.missed.contains(user_id))
            .map(|user_id| (user_id, wanted.get(&user_id).copied()))
            .filter(|change| ledger.differs(change))
            .collect()
    }
}

impl VoiceRegistry {
    pub fn places_wait(&self) -> Option<bool> {
        let mut table = self.table();
        if !table.states.ledger.touched {
            return None;
        }
        let changes = table.place_changes(Instant::now());
        let ledger = &mut table.states.ledger;
        ledger.touched = false;
        let closes = |(user_id, _): &Change| ledger.row(*user_id) != Row::Absent;
        (!changes.is_empty()).then(|| changes.iter().any(closes))
    }

    pub fn take_place_changes(&self) -> Vec<Change> {
        let mut table = self.table();
        let changes = table.place_changes(Instant::now());
        for (user_id, wanted) in &changes {
            let row = wanted.map_or(Row::Absent, Row::Kept);
            table.states.ledger.note(*user_id, row);
        }
        changes
    }

    pub fn places_missed(&self, missed: &[Change]) {
        let ledger = &mut self.table().states.ledger;
        for (user_id, _) in missed {
            ledger.rows.insert(*user_id, Row::Unread);
            ledger.missed.insert(*user_id);
        }
    }

    pub fn retry_places(&self) {
        let ledger = &mut self.table().states.ledger;
        ledger.missed.clear();
        ledger.touch();
    }

    pub fn tear_the_late(&self) {
        self.table().states.tear_the_late();
    }

    pub fn recall_places(&self, stored: &[(UserId, KeptPlace)]) {
        let mut guard = self.table();
        let table = &mut *guard;
        let ledger = &mut table.states.ledger;
        ledger.recalled = true;
        ledger.missed.clear();
        ledger.rows = stored
            .iter()
            .map(|(user_id, kept)| (*user_id, Row::Kept(*kept)))
            .collect();
        let tickets = table.states.tickets();
        let linked: HashMap<UserId, VoiceTarget> = tickets
            .map(|(user_id, ticket)| (user_id, ticket.place.target()))
            .chain(
                table
                    .states
                    .people()
                    .map(|(id, place)| (id, place.target())),
            )
            .collect();
        let known: HashSet<UserId> = table.states.known().chain(linked.keys().copied()).collect();
        let mut returning = Vec::new();
        let mut over = Vec::new();
        for (user_id, kept) in stored {
            let place = VoiceState::kept(table.next_occupation(), kept);
            if !known.contains(user_id) {
                returning.push((*user_id, place, kept.answered));
            } else if linked.get(user_id) != Some(&kept.target) {
                over.push(place);
            }
        }
        table.states.recall(returning, &over, &table.rooms);
    }
}

impl VoiceState {
    fn kept(occupation: super::Occupation, kept: &KeptPlace) -> Self {
        Self {
            occupation,
            guild_id: kept.target.guild_id(),
            channel_id: kept.target.channel_id(),
            self_mute: false,
            self_deaf: false,
            self_stream: false,
            self_video: false,
            server_mute: false,
            server_deaf: false,
            joined_at: Instant::now(),
            occupied_since: unix_now_ms(),
            priority_speaking: false,
            allow_voice_replay: false,
            allow_stream_clips: false,
            stage_role: None,
            request_to_speak_at: None,
            bot: false,
            speak_denied: false,
            session: Some(kept.session_id),
            may_stream: false,
            may_prioritize: false,
            may_present: false,
            encrypts: false,
            encrypted: false,
        }
    }
}
