use super::*;
use crate::config::{random_secret, Config};
use crate::gateway::dispatcher::Scope;
use crate::gateway::voice_state::Dice;
use crate::gateway::voice_state::{self, CallSeat, Relocated, SeatRights, Settled, VoiceState};
use crate::middleware::rate_limit::RateLimiter;
use rcord_db::Db;
use rcord_mls::{Fault, Session, SERVER_IDENTITY};
use rcord_proto::gateway::VOICE_STATE_UPDATE;
use rcord_proto::ids::GuildId;
use rcord_proto::voice::{VoiceMode, VoiceTarget};
use rcord_proto::voice_mls::decode_bounded;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::broadcast::error::TryRecvError;
use tokio::sync::broadcast::Receiver;

const PEOPLE: usize = 5;
const DEVICES: usize = 2;
const SEEDS: u64 = 30;
const STEPS: usize = 260;
const CALM: usize = 400;
const CROSSINGS: usize = 150;
const BLOB_LIMIT: usize = 1 << 20;
const PLACES: [VoiceTarget; 4] = [
    VoiceTarget::Guild {
        guild_id: GuildId::from_u64(10),
        channel_id: ChannelId::from_u64(100),
    },
    VoiceTarget::Guild {
        guild_id: GuildId::from_u64(10),
        channel_id: ChannelId::from_u64(101),
    },
    VoiceTarget::Guild {
        guild_id: GuildId::from_u64(20),
        channel_id: ChannelId::from_u64(200),
    },
    VoiceTarget::Dm(ChannelId::from_u64(300)),
];

fn person(who: usize) -> UserId {
    UserId::from_u64(u64::try_from(who).expect("few people") + 1)
}

fn device(who: usize, which: usize) -> SessionId {
    SessionId::from_u64(person(who).as_u64() * 1_000 + u64::try_from(which).expect("few devices"))
}

fn everyone() -> Vec<UserId> {
    (0..PEOPLE).map(person).collect()
}

fn blob(value: &Value) -> Vec<u8> {
    decode_bounded(value.as_str().expect("a base64 field"), BLOB_LIMIT).expect("base64 bytes")
}

fn number(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .expect("a number")
}

async fn quiet_state() -> AppState {
    let config = Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: std::env::temp_dir(),
        data_dir: std::env::temp_dir(),
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: String::new(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: crate::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: 1 << 14,
        attachment_url_secret: random_secret(),
        attachment_url_ttl_secs: crate::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    };
    let db = Db::connect(&config.database_url)
        .await
        .expect("a database in memory");
    AppState::new(db, config)
}

enum Due {
    Entered {
        who: usize,
        device: SessionId,
        target: VoiceTarget,
        previous: Option<VoiceState>,
    },
    Moved {
        who: usize,
        before: VoiceState,
        after: VoiceState,
    },
    Left {
        who: usize,
        seat: VoiceState,
    },
}

#[derive(Default)]
struct Client {
    session: Option<Session>,
    view: BTreeMap<u64, u64>,
    inbox: VecDeque<(String, Value)>,
}

#[derive(Default, Debug)]
struct Seen {
    unannounced: usize,
    batches: usize,
}

struct World {
    state: AppState,
    wire: Receiver<GatewayEvent>,
    clients: Vec<Client>,
    due: Vec<Due>,
    story: Vec<String>,
    seen: Seen,
}

fn seat_someone(
    state: &AppState,
    user_id: UserId,
    device: SessionId,
    target: VoiceTarget,
) -> Option<Option<VoiceState>> {
    let rights = SeatRights {
        call: target.guild_id().is_none().then(|| CallSeat {
            recipients: everyone(),
            group: true,
            ring: Vec::new(),
        }),
        ..SeatRights::default()
    };
    let claim = state
        .voice
        .claim(user_id, target, false, Some(device), None, false);
    match state.voice.settle(claim, u64::MAX, &rights, VoiceMode::P2p) {
        Settled::Seated(joined) => Some(joined.previous),
        _ => None,
    }
}

fn tell_entry(
    state: &AppState,
    user_id: UserId,
    device: SessionId,
    target: VoiceTarget,
    previous: Option<VoiceState>,
) {
    if let Some(previous) = previous {
        voice_state::moved(state, user_id, &previous, target, Some(device));
    }
    if let Some(current) = state.voice.get(user_id) {
        voice_state::announce_state(state, user_id, &current);
    }
}

impl World {
    fn new(shared: &AppState, seed: u64) -> Self {
        let state = AppState {
            voice: Arc::default(),
            voice_mls: Arc::default(),
            rate_limiter: Arc::new(RateLimiter::default()),
            ..shared.clone()
        };
        Self {
            wire: state.events.subscribe(),
            state,
            clients: (0..PEOPLE).map(|_| Client::default()).collect(),
            due: Vec::new(),
            story: vec![format!("seed {seed}")],
            seen: Seen::default(),
        }
    }

    fn hears(&mut self) {
        loop {
            let event = match self.wire.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => return,
                Err(missed) => panic!("the wire was cut: {missed}"),
            };
            let name = event.frame.t.unwrap_or_default();
            let data = event.frame.d.unwrap_or_default();
            if name != VOICE_STATE_UPDATE && !name.starts_with("VOICE_MLS_") {
                continue;
            }
            for (who, client) in self.clients.iter_mut().enumerate() {
                let concerned = match event.scope {
                    Scope::User(user_id) => user_id == person(who),
                    Scope::Guild(_) => true,
                    _ => false,
                };
                if concerned {
                    client.inbox.push_back((name.clone(), data.clone()));
                }
            }
        }
    }

    fn sends(&mut self, who: usize, op: Submission, body: Value) {
        let user_id = person(who);
        let Some(device) = self.state.voice.get(user_id).and_then(|seat| seat.session) else {
            return;
        };
        self.state.rate_limiter = Arc::new(RateLimiter::default());
        let sender = Sender {
            user_id,
            device,
            connection: "nobody listens",
        };
        let handle = match op {
            Submission::KeyPackage => key_package,
            Submission::Commit => commit,
            Submission::GroupInfo => group_info,
            Submission::Failure => failure,
            Submission::Withdrawal => {
                withdraw(&self.state, sender);
                return;
            }
        };
        handle(&self.state, sender, Some(body));
    }

    fn publishes(&mut self, who: usize) {
        let session = Session::new(person(who).as_u64()).expect("a session");
        let package = encode(session.key_package());
        self.clients[who].session = Some(session);
        self.sends(
            who,
            Submission::KeyPackage,
            json!({ "key_package": package }),
        );
    }

    fn reads(&mut self, who: usize) -> bool {
        let Some((name, data)) = self.clients[who].inbox.pop_front() else {
            return false;
        };
        if name == VOICE_STATE_UPDATE {
            let user_id = number(&data["user_id"]);
            let view = &mut self.clients[who].view;
            match data["channel_id"].as_str() {
                Some(_) => view.insert(user_id, number(&data["channel_id"])),
                None => view.remove(&user_id),
            };
            return true;
        }
        let client = &mut self.clients[who];
        let Some(session) = client.session.as_mut() else {
            return true;
        };
        if data["to"].is_string() && blob(&data["to"]) != session.signature_key() {
            return true;
        }
        let mut reply = None;
        let group = || blob(&data["group_id"]);
        let epoch = || number(&data["epoch"]);
        let outcome = match name.as_str() {
            VOICE_MLS_EXTERNAL_SENDER => {
                session.accept_external_sender(&blob(&data["signature_key"]), SERVER_IDENTITY)
            }
            VOICE_MLS_CREATE => session.create(&group()).map(|founded| {
                reply = Some((
                    Submission::GroupInfo,
                    json!({
                        "group_id": data["group_id"],
                        "group_info": encode(&founded.group_info),
                        "ratchet_tree": encode(&founded.ratchet_tree),
                    }),
                ));
            }),
            VOICE_MLS_PROPOSALS => {
                self.seen.batches += 1;
                let room = number(&data["channel_id"]);
                let present: Vec<u64> = client
                    .view
                    .iter()
                    .filter(|(_, channel)| **channel == room)
                    .map(|(user_id, _)| *user_id)
                    .collect();
                let batch: Vec<Vec<u8>> = data["proposals"]
                    .as_array()
                    .expect("proposals")
                    .iter()
                    .map(blob)
                    .collect();
                let committer = number(&data["committer"]);
                let mut taken = session.proposals(&group(), epoch(), &batch, committer, &present);
                if taken == Err(Fault::Resync) {
                    let all: Vec<u64> = everyone().iter().map(|user_id| user_id.as_u64()).collect();
                    if session
                        .proposals(&group(), epoch(), &batch, committer, &all)
                        .is_ok()
                    {
                        self.seen.unannounced += 1;
                        self.story
                            .push(format!("{who} was sent someone absent from {present:?}"));
                    }
                    taken = Err(Fault::Resync);
                }
                taken.map(|submitted| {
                    reply = submitted.map(|submitted| {
                        let mut body = json!({
                            "epoch": submitted.epoch,
                            "commit": encode(&submitted.commit),
                        });
                        if let Some(welcome) = &submitted.welcome {
                            body["welcome"] = json!(encode(welcome));
                        }
                        (Submission::Commit, body)
                    });
                })
            }
            VOICE_MLS_COMMIT => session
                .commit(&group(), epoch(), &blob(&data["commit"]))
                .map(|_| ()),
            VOICE_MLS_WELCOME => session.welcome(
                &group(),
                epoch(),
                &blob(&data["welcome"]),
                &blob(&data["confirmation_tag"]),
            ),
            VOICE_MLS_REJECTED => session.rejected(),
            VOICE_MLS_RESET => Err(Fault::Resync),
            other => panic!("unexpected event {other}"),
        };
        match outcome {
            Ok(()) | Err(Fault::Ignored) => {
                if let Some((op, body)) = reply {
                    self.sends(who, op, body);
                }
            }
            Err(fault) => {
                if fault == Fault::Corrupt {
                    let report = json!({ "group_id": data["group_id"], "epoch": data["epoch"] });
                    self.sends(who, Submission::Failure, report);
                }
                self.publishes(who);
            }
        }
        true
    }

    fn tells(&mut self, due: Due) {
        match due {
            Due::Entered {
                who,
                device,
                target,
                previous,
            } => tell_entry(&self.state, person(who), device, target, previous),
            Due::Moved { who, before, after } => {
                voice_state::end_occupation(&self.state, person(who), &before);
                voice_state::announce_state(&self.state, person(who), &after);
            }
            Due::Left { who, seat } => {
                voice_state::depart(&self.state, person(who), &seat, true);
            }
        }
    }

    fn enters(&mut self, who: usize, which: usize, target: VoiceTarget) {
        let device = device(who, which);
        if let Some(previous) = seat_someone(&self.state, person(who), device, target) {
            self.due.push(Due::Entered {
                who,
                device,
                target,
                previous,
            });
        }
    }

    fn is_moved(&mut self, who: usize) {
        let voice = &self.state.voice;
        let Some(seat) = voice.get(person(who)) else {
            return;
        };
        let elsewhere = PLACES.into_iter().find(|place| {
            place.guild_id() == seat.guild_id && place.channel_id() != seat.channel_id
        });
        let Some(target) = elsewhere else {
            return;
        };
        let claim = voice.claim(
            person(who),
            target,
            false,
            seat.session,
            Some(seat.occupation),
            seat.encrypts,
        );
        if let Relocated::Moved(moved) = voice.settle_move(claim, u64::MAX, &SeatRights::default())
        {
            let (before, after) = *moved;
            self.due.push(Due::Moved { who, before, after });
        }
    }

    fn plays(&mut self, dice: &mut Dice) {
        let what = dice.below(100);
        let who = dice.below(PEOPLE);
        let any = dice.below(1_000);
        self.story.push(format!("{what} {who} {any}"));
        match what {
            0..=11 if any.is_multiple_of(4) || self.state.voice.get(person(who)).is_none() => {
                let target = PLACES[[0, 0, 0, 0, 1, 2, 3, 3][any % 8]];
                self.enters(who, any % DEVICES, target);
            }
            12..=13 => self.is_moved(who),
            14..=16 => {
                let left = self.state.voice.leave_all(person(who));
                let left = left.into_iter().map(|seat| Due::Left { who, seat });
                self.due.extend(left);
            }
            17 => {
                let held = self.state.voice.suspend_person(person(who));
                let held = held.into_iter().map(|(_, seat)| Due::Left { who, seat });
                self.due.extend(held);
            }
            18..=41 if !self.due.is_empty() => {
                let due = self.due.swap_remove(any % self.due.len());
                self.tells(due);
            }
            42..=49 if any.is_multiple_of(5) || self.clients[who].session.is_none() => {
                self.publishes(who);
            }
            50..=55 => reconcile(&self.state, Instant::now()),
            _ => {
                for _ in 0..=any % 12 {
                    self.reads(who);
                }
            }
        }
        self.hears();
    }

    fn seats(&self) -> BTreeMap<u64, u64> {
        self.state
            .voice
            .seats()
            .into_iter()
            .map(|(user_id, seat)| (user_id.as_u64(), seat.channel_id.as_u64()))
            .collect()
    }

    fn agrees(&self) -> bool {
        let seats = self.seats();
        seats.iter().all(|(user_id, channel)| {
            let room: Vec<u64> = seats
                .iter()
                .filter(|(_, other)| *other == channel)
                .map(|(member, _)| *member)
                .collect();
            let who = usize::try_from(user_id - 1).expect("a person");
            let epoch = self.state.voice_mls.epoch_of(ChannelId::from_u64(*channel));
            epoch.is_some()
                && self.clients[who]
                    .session
                    .as_ref()
                    .is_some_and(|session| session.epoch() == epoch && session.members() == room)
        })
    }

    fn calms_down(&mut self, dice: &mut Dice) {
        while !self.due.is_empty() {
            let due = self.due.swap_remove(dice.below(self.due.len()));
            self.tells(due);
        }
        self.hears();
        for who in 0..PEOPLE {
            while self.reads(who) {
                self.hears();
            }
        }
        for (who, client) in self.clients.iter().enumerate() {
            assert_eq!(
                client.view,
                self.seats(),
                "{who} sees others than the seated ones: {:?}",
                self.story
            );
        }
        for who in 0..PEOPLE {
            self.publishes(who);
        }
        let mut now = Instant::now();
        for _ in 0..CALM {
            self.hears();
            for who in 0..PEOPLE {
                while self.reads(who) {
                    self.hears();
                }
            }
            if self.agrees() {
                return;
            }
            now += Duration::from_secs(1);
            reconcile(&self.state, now);
        }
        panic!("no agreement among {:?}: {:?}", self.seats(), self.story);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn whatever_crosses_an_entry_or_a_departure_nobody_is_sent_someone_unannounced() {
    let shared = quiet_state().await;
    let mut batches = 0;
    for seed in 0..SEEDS {
        let mut dice = Dice(seed);
        let mut world = World::new(&shared, seed);
        for _ in 0..STEPS {
            world.plays(&mut dice);
            assert_eq!(world.seen.unannounced, 0, "{:?}", world.story);
        }
        world.calms_down(&mut dice);
        assert_eq!(world.seen.unannounced, 0, "{:?}", world.story);
        batches += world.seen.batches;
    }
    assert!(batches > 60, "only {batches} batches were read");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn someone_who_leaves_while_a_batch_is_written_is_not_in_it_after_their_departure() {
    let shared = quiet_state().await;
    let mut world = World::new(&shared, 0);
    for who in 0..PEOPLE - 1 {
        world.enters(who, 0, PLACES[0]);
    }
    let mut dice = Dice(1);
    world.calms_down(&mut dice);
    let passer = PEOPLE - 1;
    let over = Arc::new(AtomicBool::new(false));
    let crossing = {
        let state = world.state.clone();
        let over = Arc::clone(&over);
        std::thread::spawn(move || {
            let mut dice = Dice(2);
            let user_id = person(passer);
            while !over.load(Ordering::Relaxed) {
                if let Some(previous) = seat_someone(&state, user_id, device(passer, 0), PLACES[0])
                {
                    tell_entry(&state, user_id, device(passer, 0), PLACES[0], previous);
                }
                std::thread::sleep(Duration::from_micros(
                    u64::try_from(dice.below(6_000)).expect("a short time"),
                ));
                for seat in state.voice.leave_all(user_id) {
                    voice_state::announce_departure(&state, user_id, &seat);
                }
            }
        })
    };
    for _ in 0..CROSSINGS {
        world.publishes(passer);
        world.hears();
        for who in 0..PEOPLE - 1 {
            while world.reads(who) {
                world.hears();
            }
        }
        reconcile(&world.state, Instant::now());
    }
    over.store(true, Ordering::Relaxed);
    crossing.join().expect("the passer");
    world.calms_down(&mut dice);
    assert_eq!(world.seen.unannounced, 0, "{} batches", world.seen.batches);
}
