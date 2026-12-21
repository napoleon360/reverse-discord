use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use rcord_mls::{Delivery, Event, Outgoing, Reason, Room, Submission};
use rcord_proto::ids::{ChannelId, UserId};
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
use crate::state::AppState;

pub const KEY_PACKAGE_LIMIT: u32 = 6;
pub const KEY_PACKAGE_WINDOW: Duration = Duration::from_secs(60);
pub const HANDSHAKE_LIMIT: u32 = 20;
pub const HANDSHAKE_WINDOW: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct VoiceMlsHub {
    delivery: OnceLock<Delivery>,
    rooms: Mutex<HashMap<ChannelId, Room>>,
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

    fn rooms(&self) -> MutexGuard<'_, HashMap<ChannelId, Room>> {
        self.rooms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn room_count(&self) -> usize {
        self.rooms().len()
    }

    pub fn epoch_of(&self, channel_id: ChannelId) -> Option<u64> {
        self.rooms().get(&channel_id).and_then(Room::epoch)
    }

    pub fn members_of(&self, channel_id: ChannelId) -> Vec<UserId> {
        self.rooms()
            .get(&channel_id)
            .map(|room| room.members().into_iter().map(UserId::from_u64).collect())
            .unwrap_or_default()
    }

    pub fn excluded_of(&self, channel_id: ChannelId) -> Vec<UserId> {
        self.rooms()
            .get(&channel_id)
            .map(|room| room.excluded().into_iter().map(UserId::from_u64).collect())
            .unwrap_or_default()
    }
}

struct Seat {
    channel_id: ChannelId,
    order: Instant,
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
        order: current.joined_at,
    })
}

fn parse<T: DeserializeOwned>(data: Option<serde_json::Value>) -> Option<T> {
    data.and_then(|value| serde_json::from_value(value).ok())
}

fn refuse(state: &AppState, user_id: UserId, submission: Submission, reason: Reason) {
    let channel_id = state.voice.get(user_id).map(|current| current.channel_id);
    let rejected = VoiceMlsRejected {
        channel_id,
        to: None,
        op: op_of(submission),
        reason: reason.as_str().to_owned(),
        expected_epoch: None,
    };
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        VOICE_MLS_REJECTED,
        payload(rejected),
    ));
}

fn admit(
    state: &AppState,
    user_id: UserId,
    submission: Submission,
    limit: u32,
    window: Duration,
) -> Option<Seat> {
    let bucket = match submission {
        Submission::KeyPackage => "voice-mls-key-package",
        Submission::Commit | Submission::GroupInfo | Submission::Failure => "voice-mls-handshake",
    };
    if state
        .throttle(&format!("{bucket}:{user_id}"), limit, window)
        .is_err()
    {
        refuse(state, user_id, submission, Reason::RateLimited);
        return None;
    }
    match seat(state, user_id) {
        Ok(seat) => Some(seat),
        Err(reason) => {
            refuse(state, user_id, submission, reason);
            None
        }
    }
}

pub fn key_package(state: &AppState, user_id: UserId, data: Option<serde_json::Value>) {
    let Some(seat) = admit(
        state,
        user_id,
        Submission::KeyPackage,
        KEY_PACKAGE_LIMIT,
        KEY_PACKAGE_WINDOW,
    ) else {
        return;
    };
    let Some(bytes) =
        parse::<VoiceMlsKeyPackageRequest>(data).and_then(|request| request.decoded())
    else {
        refuse(state, user_id, Submission::KeyPackage, Reason::Invalid);
        return;
    };
    let Some(delivery) = state.voice_mls.delivery() else {
        refuse(state, user_id, Submission::KeyPackage, Reason::Unavailable);
        return;
    };
    let now = Instant::now();
    let present = roster(state, seat.channel_id);
    let outgoing = {
        let mut rooms = state.voice_mls.rooms();
        let room = rooms
            .entry(seat.channel_id)
            .or_insert_with(|| Room::new(seat.channel_id.as_u64()));
        let mut outgoing = room.sync(delivery, &present, now);
        outgoing.extend(room.publish(delivery, user_id.as_u64(), seat.order, &bytes, now));
        outgoing
    };
    deliver(state, seat.channel_id, outgoing);
}

pub fn commit(state: &AppState, user_id: UserId, data: Option<serde_json::Value>) {
    let Some(seat) = admit(
        state,
        user_id,
        Submission::Commit,
        HANDSHAKE_LIMIT,
        HANDSHAKE_WINDOW,
    ) else {
        return;
    };
    let request = parse::<VoiceMlsCommitRequest>(data);
    let Some((epoch, decoded)) =
        request.and_then(|request| request.decoded().map(|decoded| (request.epoch, decoded)))
    else {
        refuse(state, user_id, Submission::Commit, Reason::Invalid);
        return;
    };
    let Some(delivery) = state.voice_mls.delivery() else {
        refuse(state, user_id, Submission::Commit, Reason::Unavailable);
        return;
    };
    let now = Instant::now();
    let present = roster(state, seat.channel_id);
    let outgoing = {
        let mut rooms = state.voice_mls.rooms();
        rooms.get_mut(&seat.channel_id).map(|room| {
            let mut outgoing = room.sync(delivery, &present, now);
            outgoing.extend(room.commit(
                delivery,
                user_id.as_u64(),
                epoch,
                &decoded.commit,
                decoded.welcome.as_deref(),
                now,
            ));
            outgoing
        })
    };
    match outgoing {
        Some(outgoing) => deliver(state, seat.channel_id, outgoing),
        None => refuse(state, user_id, Submission::Commit, Reason::NoGroup),
    }
}

pub fn group_info(state: &AppState, user_id: UserId, data: Option<serde_json::Value>) {
    let Some(seat) = admit(
        state,
        user_id,
        Submission::GroupInfo,
        HANDSHAKE_LIMIT,
        HANDSHAKE_WINDOW,
    ) else {
        return;
    };
    let Some(decoded) =
        parse::<VoiceMlsGroupInfoRequest>(data).and_then(|request| request.decoded())
    else {
        refuse(state, user_id, Submission::GroupInfo, Reason::Invalid);
        return;
    };
    let Some(delivery) = state.voice_mls.delivery() else {
        refuse(state, user_id, Submission::GroupInfo, Reason::Unavailable);
        return;
    };
    let now = Instant::now();
    let present = roster(state, seat.channel_id);
    let outgoing = {
        let mut rooms = state.voice_mls.rooms();
        rooms.get_mut(&seat.channel_id).map(|room| {
            let mut outgoing = room.sync(delivery, &present, now);
            outgoing.extend(room.found(
                delivery,
                user_id.as_u64(),
                &decoded.group_id,
                &decoded.group_info,
                &decoded.ratchet_tree,
                now,
            ));
            outgoing
        })
    };
    match outgoing {
        Some(outgoing) => deliver(state, seat.channel_id, outgoing),
        None => refuse(state, user_id, Submission::GroupInfo, Reason::NoGroup),
    }
}

pub fn failure(state: &AppState, user_id: UserId, data: Option<serde_json::Value>) {
    let Some(seat) = admit(
        state,
        user_id,
        Submission::Failure,
        HANDSHAKE_LIMIT,
        HANDSHAKE_WINDOW,
    ) else {
        return;
    };
    let request = parse::<VoiceMlsFailureRequest>(data);
    let Some((epoch, group_id)) =
        request.and_then(|request| request.decoded().map(|group_id| (request.epoch, group_id)))
    else {
        refuse(state, user_id, Submission::Failure, Reason::Invalid);
        return;
    };
    let Some(delivery) = state.voice_mls.delivery() else {
        refuse(state, user_id, Submission::Failure, Reason::Unavailable);
        return;
    };
    let now = Instant::now();
    let present = roster(state, seat.channel_id);
    let outgoing = {
        let mut rooms = state.voice_mls.rooms();
        rooms.get_mut(&seat.channel_id).map(|room| {
            let mut outgoing = room.sync(delivery, &present, now);
            outgoing.extend(room.report(delivery, user_id.as_u64(), &group_id, epoch, now));
            outgoing
        })
    };
    match outgoing {
        Some(outgoing) => deliver(state, seat.channel_id, outgoing),
        None => refuse(state, user_id, Submission::Failure, Reason::NoGroup),
    }
}

fn roster(state: &AppState, channel_id: ChannelId) -> Vec<(u64, Instant)> {
    state
        .voice
        .mls_roster(channel_id)
        .into_iter()
        .map(|(user_id, order)| (user_id.as_u64(), order))
        .collect()
}

pub fn reconcile(state: &AppState, now: Instant) {
    let Some(delivery) = state.voice_mls.delivery() else {
        return;
    };
    let mut pending = Vec::new();
    {
        let mut rooms = state.voice_mls.rooms();
        rooms.retain(|channel_id, room| {
            let present = roster(state, *channel_id);
            let mut outgoing = room.sync(delivery, &present, now);
            outgoing.extend(room.tick(delivery, now));
            pending.push((*channel_id, outgoing));
            !room.is_empty()
        });
    }
    for (channel_id, outgoing) in pending {
        deliver(state, channel_id, outgoing);
    }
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
