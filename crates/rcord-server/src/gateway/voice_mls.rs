use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use rcord_mls::{Delivery, Event, Outgoing, Reason, Room, Submission};
use rcord_proto::ids::{ChannelId, SessionId, UserId};
use rcord_proto::voice_mls::{
    encode, VoiceMlsCommit, VoiceMlsCommitRequest, VoiceMlsCreate, VoiceMlsExternalSender,
    VoiceMlsFailureRequest, VoiceMlsGroupInfoRequest, VoiceMlsKeyPackageRequest, VoiceMlsProposals,
    VoiceMlsRejected, VoiceMlsReset, VoiceMlsWelcome, MLS_CIPHERSUITE, MLS_SERVER_IDENTITY,
    VOICE_MLS_COMMIT, VOICE_MLS_CREATE, VOICE_MLS_EXTERNAL_SENDER, VOICE_MLS_PROPOSALS,
    VOICE_MLS_REJECTED, VOICE_MLS_RESET, VOICE_MLS_WELCOME,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tracing::warn;

use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_state::Occupation;
use crate::state::AppState;
use rcord_proto::gateway::GatewayFrame;

pub const KEY_PACKAGE_LIMIT: u32 = 10;
pub const KEY_PACKAGE_REFILL: Duration = Duration::from_secs(10);
pub const HANDSHAKE_LIMIT: u32 = 20;
pub const HANDSHAKE_WINDOW: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct VoiceMlsHub {
    delivery: OnceLock<Delivery>,
    hosted: Mutex<Hosted>,
}

pub type Announced = HashMap<UserId, Occupation>;

#[derive(Default)]
struct Hosted {
    rooms: HashMap<ChannelId, Room>,
    announced: Announced,
}

impl VoiceMlsHub {
    fn delivery(&self) -> Option<&Delivery> {
        if let Some(delivery) = self.delivery.get() {
            return Some(delivery);
        }
        match Delivery::new() {
            Ok(fresh) => {
                let _ = self.delivery.set(fresh);
            }
            Err(error) => warn!(%error, "the voice MLS instance key could not be drawn"),
        }
        self.delivery.get()
    }

    fn hosted(&self) -> MutexGuard<'_, Hosted> {
        self.hosted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn between_batches(&self, tell: impl FnOnce(&mut Announced)) {
        tell(&mut self.hosted().announced);
    }

    pub fn room_count(&self) -> usize {
        self.hosted().rooms.len()
    }

    pub fn epoch_of(&self, channel_id: ChannelId) -> Option<u64> {
        self.hosted().rooms.get(&channel_id).and_then(Room::epoch)
    }

    pub fn members_of(&self, channel_id: ChannelId) -> Vec<UserId> {
        self.hosted()
            .rooms
            .get(&channel_id)
            .map(|room| room.members().into_iter().map(UserId::from_u64).collect())
            .unwrap_or_default()
    }

    pub fn demoted_of(&self, channel_id: ChannelId) -> Vec<UserId> {
        self.hosted()
            .rooms
            .get(&channel_id)
            .map(|room| room.demoted().into_iter().map(UserId::from_u64).collect())
            .unwrap_or_default()
    }
}

struct Seat {
    channel_id: ChannelId,
    occupation: Occupation,
    order: Instant,
}

#[derive(Clone, Copy)]
pub struct Sender<'a> {
    pub user_id: UserId,
    pub device: SessionId,
    pub connection: &'a str,
}

fn seat(state: &AppState, user_id: UserId) -> Result<Seat, Reason> {
    let current = state.voice.get(user_id).ok_or(Reason::NotInVoice)?;
    if current.bot {
        return Err(Reason::NotInVoice);
    }
    if current.on_stage() {
        return Err(Reason::Unsupported);
    }
    Ok(Seat {
        channel_id: current.channel_id,
        occupation: current.occupation,
        order: current.joined_at,
    })
}

fn announced_seat(
    state: &AppState,
    announced: &Announced,
    user_id: UserId,
) -> Result<Seat, Reason> {
    seat(state, user_id).and_then(|seat| {
        if announced.get(&user_id) == Some(&seat.occupation) {
            Ok(seat)
        } else {
            Err(Reason::NotInVoice)
        }
    })
}

fn holds(state: &AppState, user_id: UserId, device: SessionId) -> bool {
    state
        .voice
        .get(user_id)
        .is_none_or(|current| current.held_by(device))
}

fn parse<T: DeserializeOwned>(data: Option<serde_json::Value>) -> Option<T> {
    data.and_then(|value| serde_json::from_value(value).ok())
}

fn refuse(state: &AppState, sender: Sender<'_>, submission: Submission, reason: Reason) {
    let channel_id = state
        .voice
        .get(sender.user_id)
        .map(|current| current.channel_id);
    let rejected = VoiceMlsRejected {
        channel_id,
        to: None,
        op: op_of(submission),
        reason: reason.as_str().to_owned(),
        expected_epoch: None,
    };
    let _ = super::resume::record(
        sender.connection,
        GatewayFrame::dispatch(0, VOICE_MLS_REJECTED, payload(rejected)),
    );
}

fn admit(state: &AppState, sender: Sender<'_>, submission: Submission) -> Option<Seat> {
    let Sender {
        user_id, device, ..
    } = sender;
    let place = match state.voice.get(user_id) {
        Some(current) if !current.held_by(device) => return None,
        Some(_) => "seated",
        None => "unseated",
    };
    let admitted = match submission {
        Submission::KeyPackage => state
            .rate_limiter
            .take(
                &format!("voice-mls-key-package:{place}:{user_id}"),
                f64::from(KEY_PACKAGE_LIMIT),
                KEY_PACKAGE_REFILL.as_secs_f64().recip(),
            )
            .is_ok(),
        Submission::Commit
        | Submission::GroupInfo
        | Submission::Failure
        | Submission::Withdrawal => state
            .throttle(
                &format!("voice-mls-handshake:{place}:{user_id}"),
                HANDSHAKE_LIMIT,
                HANDSHAKE_WINDOW,
            )
            .is_ok(),
    };
    if !admitted {
        refuse(state, sender, submission, Reason::RateLimited);
        return None;
    }
    match seat(state, user_id) {
        Ok(seat) => Some(seat),
        Err(reason) => {
            refuse(state, sender, submission, reason);
            None
        }
    }
}

pub fn key_package(state: &AppState, sender: Sender<'_>, data: Option<serde_json::Value>) {
    let Sender {
        user_id, device, ..
    } = sender;
    let Some(seat) = admit(state, sender, Submission::KeyPackage) else {
        return;
    };
    let Some(bytes) =
        parse::<VoiceMlsKeyPackageRequest>(data).and_then(|request| request.decoded())
    else {
        refuse(state, sender, Submission::KeyPackage, Reason::Invalid);
        return;
    };
    let Some(delivery) = state.voice_mls.delivery() else {
        refuse(state, sender, Submission::KeyPackage, Reason::Unavailable);
        return;
    };
    let mut hosted = state.voice_mls.hosted();
    let Hosted { rooms, announced } = &mut *hosted;
    if !holds(state, user_id, device) {
        return;
    }
    let seat = match announced_seat(state, announced, user_id) {
        Ok(fresh) if fresh.channel_id == seat.channel_id => fresh,
        Ok(_) => return,
        Err(reason) => {
            refuse(state, sender, Submission::KeyPackage, reason);
            return;
        }
    };
    let now = Instant::now();
    let present = roster(state, announced, seat.channel_id);
    let room = rooms
        .entry(seat.channel_id)
        .or_insert_with(|| Room::new(seat.channel_id.as_u64()));
    let mut outgoing = room.sync(delivery, &present, now);
    outgoing.extend(room.publish(delivery, user_id.as_u64(), seat.order, &bytes, now));
    deliver(state, seat.channel_id, outgoing);
}

pub fn commit(state: &AppState, sender: Sender<'_>, data: Option<serde_json::Value>) {
    let Sender {
        user_id, device, ..
    } = sender;
    let Some(seat) = admit(state, sender, Submission::Commit) else {
        return;
    };
    let request = parse::<VoiceMlsCommitRequest>(data);
    let Some((epoch, decoded)) =
        request.and_then(|request| request.decoded().map(|decoded| (request.epoch, decoded)))
    else {
        refuse(state, sender, Submission::Commit, Reason::Invalid);
        return;
    };
    let Some(delivery) = state.voice_mls.delivery() else {
        refuse(state, sender, Submission::Commit, Reason::Unavailable);
        return;
    };
    let mut hosted = state.voice_mls.hosted();
    let Hosted { rooms, announced } = &mut *hosted;
    if !holds(state, user_id, device) {
        return;
    }
    let seat = match announced_seat(state, announced, user_id) {
        Ok(fresh) if fresh.channel_id == seat.channel_id => fresh,
        Ok(_) => return,
        Err(reason) => {
            refuse(state, sender, Submission::Commit, reason);
            return;
        }
    };
    let now = Instant::now();
    let present = roster(state, announced, seat.channel_id);
    let Some(room) = rooms.get_mut(&seat.channel_id) else {
        refuse(state, sender, Submission::Commit, Reason::NoGroup);
        return;
    };
    let mut outgoing = room.sync(delivery, &present, now);
    outgoing.extend(room.commit(
        delivery,
        user_id.as_u64(),
        epoch,
        &decoded.commit,
        decoded.welcome.as_deref(),
        now,
    ));
    deliver(state, seat.channel_id, outgoing);
}

pub fn group_info(state: &AppState, sender: Sender<'_>, data: Option<serde_json::Value>) {
    let Sender {
        user_id, device, ..
    } = sender;
    let Some(seat) = admit(state, sender, Submission::GroupInfo) else {
        return;
    };
    let Some(decoded) =
        parse::<VoiceMlsGroupInfoRequest>(data).and_then(|request| request.decoded())
    else {
        refuse(state, sender, Submission::GroupInfo, Reason::Invalid);
        return;
    };
    let Some(delivery) = state.voice_mls.delivery() else {
        refuse(state, sender, Submission::GroupInfo, Reason::Unavailable);
        return;
    };
    let mut hosted = state.voice_mls.hosted();
    let Hosted { rooms, announced } = &mut *hosted;
    if !holds(state, user_id, device) {
        return;
    }
    let seat = match announced_seat(state, announced, user_id) {
        Ok(fresh) if fresh.channel_id == seat.channel_id => fresh,
        Ok(_) => return,
        Err(reason) => {
            refuse(state, sender, Submission::GroupInfo, reason);
            return;
        }
    };
    let now = Instant::now();
    let present = roster(state, announced, seat.channel_id);
    let Some(room) = rooms.get_mut(&seat.channel_id) else {
        refuse(state, sender, Submission::GroupInfo, Reason::NoGroup);
        return;
    };
    let mut outgoing = room.sync(delivery, &present, now);
    outgoing.extend(room.found(
        delivery,
        user_id.as_u64(),
        &decoded.group_id,
        &decoded.group_info,
        &decoded.ratchet_tree,
        now,
    ));
    deliver(state, seat.channel_id, outgoing);
}

pub fn failure(state: &AppState, sender: Sender<'_>, data: Option<serde_json::Value>) {
    let Sender {
        user_id, device, ..
    } = sender;
    let Some(seat) = admit(state, sender, Submission::Failure) else {
        return;
    };
    let request = parse::<VoiceMlsFailureRequest>(data);
    let Some((epoch, group_id)) =
        request.and_then(|request| request.decoded().map(|group_id| (request.epoch, group_id)))
    else {
        refuse(state, sender, Submission::Failure, Reason::Invalid);
        return;
    };
    let Some(delivery) = state.voice_mls.delivery() else {
        refuse(state, sender, Submission::Failure, Reason::Unavailable);
        return;
    };
    let mut hosted = state.voice_mls.hosted();
    let Hosted { rooms, announced } = &mut *hosted;
    if !holds(state, user_id, device) {
        return;
    }
    let seat = match announced_seat(state, announced, user_id) {
        Ok(fresh) if fresh.channel_id == seat.channel_id => fresh,
        Ok(_) => return,
        Err(reason) => {
            refuse(state, sender, Submission::Failure, reason);
            return;
        }
    };
    let now = Instant::now();
    let present = roster(state, announced, seat.channel_id);
    let Some(room) = rooms.get_mut(&seat.channel_id) else {
        refuse(state, sender, Submission::Failure, Reason::NoGroup);
        return;
    };
    let mut outgoing = room.sync(delivery, &present, now);
    outgoing.extend(room.report(delivery, user_id.as_u64(), &group_id, epoch, now));
    deliver(state, seat.channel_id, outgoing);
}

pub fn withdraw(state: &AppState, sender: Sender<'_>) {
    let Some(seat) = admit(state, sender, Submission::Withdrawal) else {
        return;
    };
    let Some(delivery) = state.voice_mls.delivery() else {
        return;
    };
    let mut hosted = state.voice_mls.hosted();
    let Hosted { rooms, announced } = &mut *hosted;
    if !holds(state, sender.user_id, sender.device) {
        return;
    }
    let now = Instant::now();
    let present = roster(state, announced, seat.channel_id);
    if let Some(room) = rooms.get_mut(&seat.channel_id) {
        let mut outgoing = room.sync(delivery, &present, now);
        outgoing.extend(room.withdraw(delivery, sender.user_id.as_u64(), now));
        deliver(state, seat.channel_id, outgoing);
    }
}

fn roster(state: &AppState, announced: &Announced, channel_id: ChannelId) -> Vec<(u64, Instant)> {
    state
        .voice
        .mls_roster(channel_id)
        .into_iter()
        .filter(|(user_id, seat)| announced.get(user_id) == Some(&seat.occupation))
        .map(|(user_id, seat)| (user_id.as_u64(), seat.joined_at))
        .collect()
}

pub fn reconcile(state: &AppState, now: Instant) {
    let Some(delivery) = state.voice_mls.delivery() else {
        return;
    };
    let mut hosted = state.voice_mls.hosted();
    let Hosted { rooms, announced } = &mut *hosted;
    rooms.retain(|channel_id, room| {
        let present = roster(state, announced, *channel_id);
        let mut outgoing = room.sync(delivery, &present, now);
        outgoing.extend(room.tick(delivery, now));
        deliver(state, *channel_id, outgoing);
        !room.is_empty()
    });
}

pub async fn run(state: AppState) {
    let mut timer = tokio::time::interval(TICK);
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        timer.tick().await;
        reconcile(&state, Instant::now());
    }
}

fn op_of(submission: Submission) -> u8 {
    match submission {
        Submission::KeyPackage => rcord_proto::gateway::Opcode::VOICE_MLS_KEY_PACKAGE.0,
        Submission::Commit => rcord_proto::gateway::Opcode::VOICE_MLS_COMMIT.0,
        Submission::GroupInfo => rcord_proto::gateway::Opcode::VOICE_MLS_GROUP_INFO.0,
        Submission::Failure => rcord_proto::gateway::Opcode::VOICE_MLS_FAILURE.0,
        Submission::Withdrawal => rcord_proto::gateway::Opcode::VOICE_MLS_WITHDRAW.0,
    }
}

fn payload(value: impl Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or_default()
}

fn deliver(state: &AppState, channel_id: ChannelId, outgoing: Vec<Outgoing>) {
    for Outgoing { user, to, event } in outgoing {
        let recipient = UserId::from_u64(user);
        let still_there = state
            .voice
            .get(recipient)
            .is_some_and(|current| current.channel_id == channel_id && !current.bot);
        if !still_there {
            continue;
        }
        let to = to.as_deref().map(encode);
        let target = to.clone().unwrap_or_default();
        let (name, data) = match event {
            Event::ExternalSender { signature_key } => (
                VOICE_MLS_EXTERNAL_SENDER,
                payload(VoiceMlsExternalSender {
                    channel_id,
                    to: target,
                    signature_key: encode(&signature_key),
                    identity: MLS_SERVER_IDENTITY.to_owned(),
                    ciphersuite: MLS_CIPHERSUITE,
                }),
            ),
            Event::Create { group_id } => (
                VOICE_MLS_CREATE,
                payload(VoiceMlsCreate {
                    channel_id,
                    to: target,
                    group_id: encode(&group_id),
                }),
            ),
            Event::Proposals {
                group_id,
                epoch,
                proposals,
                committer,
            } => (
                VOICE_MLS_PROPOSALS,
                payload(VoiceMlsProposals {
                    channel_id,
                    to: target,
                    group_id: encode(&group_id),
                    epoch,
                    proposals: proposals.iter().map(|proposal| encode(proposal)).collect(),
                    committer: UserId::from_u64(committer),
                }),
            ),
            Event::Commit {
                group_id,
                epoch,
                commit,
            } => (
                VOICE_MLS_COMMIT,
                payload(VoiceMlsCommit {
                    channel_id,
                    to: target,
                    group_id: encode(&group_id),
                    epoch,
                    commit: encode(&commit),
                }),
            ),
            Event::Welcome {
                group_id,
                epoch,
                welcome,
                confirmation_tag,
            } => (
                VOICE_MLS_WELCOME,
                payload(VoiceMlsWelcome {
                    channel_id,
                    to: target,
                    group_id: encode(&group_id),
                    epoch,
                    welcome: encode(&welcome),
                    confirmation_tag: encode(&confirmation_tag),
                }),
            ),
            Event::Rejected {
                submission,
                reason,
                expected_epoch,
            } => (
                VOICE_MLS_REJECTED,
                payload(VoiceMlsRejected {
                    channel_id: Some(channel_id),
                    to,
                    op: op_of(submission),
                    reason: reason.as_str().to_owned(),
                    expected_epoch,
                }),
            ),
            Event::Reset => (
                VOICE_MLS_RESET,
                payload(VoiceMlsReset {
                    channel_id,
                    to: target,
                }),
            ),
        };
        let _ = state.events.send(GatewayEvent::user(recipient, name, data));
    }
}

#[cfg(test)]
mod order;
