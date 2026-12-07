use super::ai::{self, Level};
use super::cards::{Card, Shuffler};
use super::eval::Made;
use super::hand::{Flow, Hand, Logged, Move, Positions, Seating};
use super::pots::Award;
use crate::activities::games::bots::{BotAnswer, BotJob, BotRequest};
use crate::activities::games::{GameEffect, GameEngine, Standing, Table};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rcord_proto::activity::{ActivityPhase, GameError, POKER_SEATS_MAX};
use rcord_proto::ids::UserId;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const KIND: &str = "poker";
pub const STACKS: [u64; 4] = [500, 1_000, 2_000, 5_000];
pub const SMALL_BLINDS: [u64; 3] = [5, 10, 25];
pub const TURN_SECONDS: [u8; 3] = [15, 30, 45];
pub const EVERY_MINUTES: [u16; 3] = [5, 10, 15];
pub const EVERY_HANDS: [u16; 3] = [10, 20, 30];
pub const LEVELS: [u64; 14] = [1, 2, 3, 5, 8, 10, 15, 20, 30, 50, 75, 100, 150, 200];
pub const BOTS_MAX: usize = 7;
pub const AWAY_AFTER: u8 = 2;
pub const HISTORY_MAX: usize = 80;
pub const HISTORY_KEEP: usize = 60;
pub const RUNOUT_STEP: Duration = Duration::from_millis(1_400);
pub const SHOWDOWN_PAUSE: Duration = Duration::from_millis(5_500);
pub const FOLD_PAUSE: Duration = Duration::from_millis(2_800);
pub const AWAY_GRACE: Duration = Duration::from_millis(1_500);
pub const BOT_LIMIT: Duration = Duration::from_secs(8);
pub const DEAL_DELAY: Duration = Duration::from_millis(600);

const fn default_stack() -> u64 {
    1_000
}

const fn default_small_blind() -> u64 {
    10
}

const fn default_turn() -> u8 {
    30
}

const fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Progression {
    #[default]
    Off,
    Minutes,
    Hands,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PokerOptions {
    #[serde(default = "default_stack")]
    pub stack: u64,
    #[serde(default = "default_small_blind")]
    pub small_blind: u64,
    #[serde(default)]
    pub progression: Progression,
    #[serde(default)]
    pub every: u16,
    #[serde(default = "default_turn")]
    pub turn_s: u8,
    #[serde(default)]
    pub bots: Vec<Level>,
    #[serde(default = "yes")]
    pub announce: bool,
}

impl Default for PokerOptions {
    fn default() -> Self {
        Self {
            stack: default_stack(),
            small_blind: default_small_blind(),
            progression: Progression::Off,
            every: 0,
            turn_s: default_turn(),
            bots: Vec::new(),
            announce: true,
        }
    }
}

impl PokerOptions {
    fn valid(&self) -> bool {
        let pace = match self.progression {
            Progression::Off => self.every == 0,
            Progression::Minutes => EVERY_MINUTES.contains(&self.every),
            Progression::Hands => EVERY_HANDS.contains(&self.every),
        };
        pace && STACKS.contains(&self.stack)
            && SMALL_BLINDS.contains(&self.small_blind)
            && TURN_SECONDS.contains(&self.turn_s)
            && self.bots.len() <= BOTS_MAX
    }

    pub fn parse(value: &Value) -> Option<Self> {
        let options: Self = serde_json::from_value(value.clone()).ok()?;
        options.valid().then_some(options)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Lobby,
    Playing,
    Over,
}

impl Phase {
    const fn name(self) -> &'static str {
        match self {
            Self::Lobby => "lobby",
            Self::Playing => "playing",
            Self::Over => "match_over",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Betting,
    Runout,
    Payout,
}

impl Stage {
    const fn name(self) -> &'static str {
        match self {
            Self::Betting => "betting",
            Self::Runout => "runout",
            Self::Payout => "payout",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Human(UserId),
    Bot(Level, u8),
}

#[derive(Clone, Debug)]
struct Seat {
    who: Who,
    stack: u64,
    rank: Option<usize>,
    left: bool,
    away: bool,
    timeouts: u8,
    muck: bool,
}

impl Seat {
    const fn alive(&self) -> bool {
        self.rank.is_none()
    }

    const fn human(&self) -> Option<UserId> {
        match self.who {
            Who::Human(user_id) => Some(user_id),
            Who::Bot(..) => None,
        }
    }

    fn identity(&self) -> (Value, Value) {
        match self.who {
            Who::Human(user_id) => (json!(user_id), Value::Null),
            Who::Bot(level, number) => (
                Value::Null,
                json!({
                    "level": level,
                    "label": format!("Robot {number} · {}", level.name()),
                }),
            ),
        }
    }
}

#[derive(Clone, Debug)]
struct Outcome {
    awards: Vec<Award>,
    shown: Vec<usize>,
    mucked: Vec<usize>,
    made: Vec<Option<Made>>,
    uncontested: bool,
}

#[derive(Clone, Debug)]
struct Played {
    seat: usize,
    start: u64,
    end: u64,
    hole: [Card; 2],
    shown: bool,
    made: Option<Made>,
    won: u64,
}

#[derive(Clone, Debug)]
struct Record {
    number: u32,
    small_blind: u64,
    big_blind: u64,
    button: usize,
    board: Vec<Card>,
    players: Vec<Played>,
    actions: Vec<Logged>,
    pots: Vec<(u64, Vec<(usize, u64)>)>,
    uncontested: bool,
}

pub struct Poker {
    options: PokerOptions,
    phase: Phase,
    seats: Vec<Seat>,
    match_no: u64,
    hand: Option<Hand>,
    hand_no: u32,
    spots: Option<(usize, usize, usize)>,
    stage: Stage,
    until: Option<Instant>,
    outcome: Option<Outcome>,
    level: usize,
    level_since: Instant,
    level_hands: u32,
    history: VecDeque<Record>,
    trims: u64,
    removed: u64,
    total: u64,
    think: Option<(u64, usize)>,
    token: u64,
    shuffler: Shuffler,
    rng: StdRng,
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

fn cards_value(cards: &[Card]) -> Value {
    Value::Array(cards.iter().map(|card| json!(card)).collect())
}

impl Poker {
    pub fn new(settings: &Value) -> Self {
        Self {
            options: PokerOptions::parse(settings).unwrap_or_default(),
            phase: Phase::Lobby,
            seats: Vec::new(),
            match_no: 0,
            hand: None,
            hand_no: 0,
            spots: None,
            stage: Stage::Betting,
            until: None,
            outcome: None,
            level: 0,
            level_since: Instant::now(),
            level_hands: 0,
            history: VecDeque::new(),
            trims: 0,
            removed: 0,
            total: 0,
            think: None,
            token: 0,
            shuffler: Shuffler::System,
            rng: StdRng::from_entropy(),
        }
    }

    #[cfg(test)]
    pub fn seeded(settings: &Value, seed: u64) -> Self {
        let mut poker = Self::new(settings);
        poker.shuffler = Shuffler::seeded(seed);
        poker.rng = StdRng::seed_from_u64(seed ^ 0x5eed);
        poker
    }

    fn options_value(&self) -> Value {
        serde_json::to_value(&self.options).unwrap_or(Value::Null)
    }

    fn blinds_at(&self, level: usize) -> (u64, u64) {
        let step = LEVELS[level.min(LEVELS.len() - 1)];
        (
            self.options.small_blind * step,
            self.options.small_blind * 2 * step,
        )
    }

    fn turn(&self) -> Duration {
        Duration::from_secs(u64::from(self.options.turn_s))
    }

    fn seat_of(&self, user_id: UserId) -> Option<usize> {
        self.seats
            .iter()
            .position(|seat| seat.who == Who::Human(user_id))
    }

    fn alive(&self) -> Vec<usize> {
        (0..self.seats.len())
            .filter(|seat| self.seats[*seat].alive())
            .collect()
    }

    fn humans_alive(&self) -> bool {
        self.seats
            .iter()
            .any(|seat| seat.alive() && seat.human().is_some())
    }

    fn host(user_id: UserId, table: &Table) -> Result<(), GameError> {
        if user_id == table.host_id {
            Ok(())
        } else {
            Err(GameError::NotHost)
        }
    }

    fn configure(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        Self::host(user_id, table)?;
        if self.phase != Phase::Lobby {
            return Err(GameError::WrongPhase);
        }
        let options = action
            .get("options")
            .and_then(PokerOptions::parse)
            .ok_or(GameError::InvalidOptions)?;
        if options.bots.len() + table.players().len() > usize::from(POKER_SEATS_MAX) {
            return Err(GameError::TableFull);
        }
        if options == self.options {
            return Ok(Vec::new());
        }
        self.options = options;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Settings(self.options_value()),
        ])
    }

    fn start(
        &mut self,
        user_id: UserId,
        table: &Table,
        from: Phase,
    ) -> Result<Vec<GameEffect>, GameError> {
        Self::host(user_id, table)?;
        if self.phase != from {
            return Err(GameError::WrongPhase);
        }
        let humans = table.players();
        if humans.is_empty() {
            return Err(GameError::NotAPlayer);
        }
        let count = humans.len() + self.options.bots.len();
        if count > usize::from(POKER_SEATS_MAX) {
            return Err(GameError::TableFull);
        }
        if count < 2 {
            return Err(GameError::NeedTwoPlayers);
        }
        let mut seats: Vec<Seat> =
            humans
                .into_iter()
                .map(Who::Human)
                .chain(
                    self.options.bots.iter().enumerate().map(|(index, level)| {
                        Who::Bot(*level, u8::try_from(index + 1).unwrap_or(0))
                    }),
                )
                .map(|who| Seat {
                    who,
                    stack: self.options.stack,
                    rank: None,
                    left: false,
                    away: false,
                    timeouts: 0,
                    muck: true,
                })
                .collect();
        seats.shuffle(&mut self.rng);
        self.seats = seats;
        self.total = self.options.stack * self.seats.len() as u64;
        self.removed = 0;
        self.match_no += 1;
        self.hand = None;
        self.hand_no = 0;
        self.spots = None;
        self.outcome = None;
        self.level = 0;
        self.level_since = table.now;
        self.level_hands = 0;
        self.history.clear();
        self.trims = 0;
        self.think = None;
        self.phase = Phase::Playing;
        let mut effects = vec![GameEffect::Phase(ActivityPhase::Playing)];
        effects.extend(self.deal_next(table));
        Ok(effects)
    }

    fn back_to_lobby(
        &mut self,
        user_id: UserId,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        Self::host(user_id, table)?;
        if self.phase != Phase::Over {
            return Err(GameError::WrongPhase);
        }
        self.phase = Phase::Lobby;
        self.seats.clear();
        self.hand = None;
        self.outcome = None;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Lobby),
        ])
    }

    fn next_spots(&mut self, alive: &[usize]) -> (usize, usize, usize) {
        let count = self.seats.len();
        let next_alive = |after: usize| {
            (1..=count)
                .map(|step| (after + step) % count)
                .find(|seat| alive.contains(seat))
                .unwrap_or(after)
        };
        match self.spots {
            None => {
                let button = alive[self.rng.gen_range(0..alive.len())];
                if alive.len() == 2 {
                    (button, button, next_alive(button))
                } else {
                    let small = next_alive(button);
                    (button, small, next_alive(small))
                }
            }
            Some((_, small, big)) => {
                let bb = next_alive(big);
                if alive.len() == 2 {
                    let other = alive.iter().copied().find(|seat| *seat != bb).unwrap_or(bb);
                    (other, other, bb)
                } else {
                    (small, big, bb)
                }
            }
        }
    }

    fn deal_next(&mut self, table: &Table) -> Vec<GameEffect> {
        let alive = self.alive();
        if self.hand_no > 0 {
            let every = u32::from(self.options.every);
            let due = match self.options.progression {
                Progression::Off => false,
                Progression::Hands => self.level_hands >= every,
                Progression::Minutes => {
                    table.now.saturating_duration_since(self.level_since)
                        >= Duration::from_secs(u64::from(every) * 60)
                }
            };
            if due && self.level + 1 < LEVELS.len() {
                self.level += 1;
                self.level_since = table.now;
                self.level_hands = 0;
            }
        }
        let (button, small, big) = self.next_spots(&alive);
        self.spots = Some((button, small, big));
        let positions = Positions {
            button,
            sb: alive.contains(&small).then_some(small),
            bb: big,
        };
        let seating: Vec<Seating> = alive
            .iter()
            .map(|seat| Seating {
                seat: *seat,
                stack: self.seats[*seat].stack,
            })
            .collect();
        let (small_blind, big_blind) = self.blinds_at(self.level);
        let deck = self.shuffler.deck();
        let (hand, flow) = Hand::deal(&seating, positions, small_blind, big_blind, deck);
        self.hand = Some(hand);
        self.hand_no += 1;
        self.level_hands += 1;
        self.outcome = None;
        self.follow(flow, table, DEAL_DELAY)
    }

    fn ask(&mut self, index: usize, level: Level, delay: Duration) -> Option<GameEffect> {
        let hand = self.hand.as_ref()?;
        self.token += 1;
        let view = ai::bot_view(hand, index);
        self.think = Some((self.token, index));
        Some(GameEffect::Think(BotRequest {
            token: self.token,
            seed: self.rng.gen(),
            job: BotJob::Poker {
                view: Box::new(view),
                level,
                delay,
            },
        }))
    }

    fn follow(&mut self, flow: Flow, table: &Table, delay: Duration) -> Vec<GameEffect> {
        self.think = None;
        match flow {
            Flow::Act(index) => {
                self.stage = Stage::Betting;
                let Some(seat) = self.hand.as_ref().map(|hand| hand.players[index].seat) else {
                    return vec![GameEffect::Public];
                };
                match self.seats[seat].who {
                    Who::Bot(level, _) => {
                        self.until = Some(table.now + BOT_LIMIT + delay);
                        let mut effects = vec![GameEffect::Public];
                        effects.extend(self.ask(index, level, delay));
                        effects
                    }
                    Who::Human(_) => {
                        let waits = if self.seats[seat].away || self.seats[seat].left {
                            AWAY_GRACE
                        } else {
                            self.turn() + delay
                        };
                        self.until = Some(table.now + waits);
                        vec![GameEffect::Public]
                    }
                }
            }
            Flow::Runout => {
                self.stage = Stage::Runout;
                self.until = Some(table.now + RUNOUT_STEP);
                vec![GameEffect::Public]
            }
            Flow::Showdown => self.showdown(table),
            Flow::Won(index) => self.uncontested(index, table),
        }
    }

    fn showdown(&mut self, table: &Table) -> Vec<GameEffect> {
        let Some(hand) = self.hand.as_mut() else {
            return Vec::new();
        };
        let shows: Vec<bool> = hand
            .players
            .iter()
            .map(|player| !self.seats[player.seat].muck)
            .collect();
        let result = hand.showdown(&|index| shows.get(index).copied().unwrap_or(false));
        self.outcome = Some(Outcome {
            awards: result.awards,
            shown: result.shown,
            mucked: result.mucked,
            made: result.made,
            uncontested: false,
        });
        self.stage = Stage::Payout;
        self.until = Some(table.now + SHOWDOWN_PAUSE);
        vec![GameEffect::Public]
    }

    fn uncontested(&mut self, index: usize, table: &Table) -> Vec<GameEffect> {
        let Some(hand) = self.hand.as_mut() else {
            return Vec::new();
        };
        let awards = hand.award_uncontested(index);
        self.outcome = Some(Outcome {
            awards,
            shown: Vec::new(),
            mucked: Vec::new(),
            made: vec![None; hand.players.len()],
            uncontested: true,
        });
        self.stage = Stage::Payout;
        self.until = Some(table.now + FOLD_PAUSE);
        vec![GameEffect::Public]
    }

    fn play(
        &mut self,
        index: usize,
        intent: Move,
        auto: bool,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        let hand = self.hand.as_mut().ok_or(GameError::WrongPhase)?;
        let before = hand.board.len();
        let flow = hand.act(index, intent, auto)?;
        let delay = if hand.board.len() == before {
            Duration::ZERO
        } else {
            DEAL_DELAY
        };
        Ok(self.follow(flow, table, delay))
    }

    fn fallback(&self, index: usize) -> Move {
        match self.hand.as_ref() {
            Some(hand) if hand.legal(index).check => Move::Check,
            _ => Move::Fold,
        }
    }

    fn act(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        let seat = self.seat_of(user_id).ok_or(GameError::NotAPlayer)?;
        let hand = self.hand.as_ref().ok_or(GameError::WrongPhase)?;
        let index = hand.index_of(seat).ok_or(GameError::NotAPlayer)?;
        if self.stage != Stage::Betting || hand.to_act != Some(index) {
            return Err(GameError::NotYourTurn);
        }
        let intent = Move::parse(action).ok_or(GameError::Malformed)?;
        let effects = self.play(index, intent, false, table)?;
        let seat = &mut self.seats[seat];
        seat.timeouts = 0;
        seat.away = false;
        Ok(effects)
    }

    fn show(&mut self, user_id: UserId) -> Result<Vec<GameEffect>, GameError> {
        if self.phase != Phase::Playing || self.stage != Stage::Payout {
            return Err(GameError::WrongPhase);
        }
        let seat = self.seat_of(user_id).ok_or(GameError::NotAPlayer)?;
        let hand = self.hand.as_mut().ok_or(GameError::WrongPhase)?;
        let index = hand.index_of(seat).ok_or(GameError::NotAPlayer)?;
        let player = &mut hand.players[index];
        if player.folded || player.shown {
            return Err(GameError::IllegalMove);
        }
        player.shown = true;
        if let Some(outcome) = self.outcome.as_mut() {
            outcome.mucked.retain(|mucked| *mucked != index);
            outcome.shown.push(index);
            if outcome.made.get(index).is_some_and(Option::is_none) && hand.board.len() >= 3 {
                let mut cards = player.hole.to_vec();
                cards.extend_from_slice(&hand.board);
                outcome.made[index] = Some(super::eval::evaluate(&cards));
            }
        }
        Ok(vec![GameEffect::Public])
    }

    fn muck(&mut self, user_id: UserId, action: &Value) -> Result<Vec<GameEffect>, GameError> {
        let value = action
            .get("value")
            .and_then(Value::as_bool)
            .ok_or(GameError::Malformed)?;
        let seat = self.seat_of(user_id).ok_or(GameError::NotAPlayer)?;
        self.seats[seat].muck = value;
        Ok(vec![GameEffect::Private(user_id)])
    }

    fn back(&mut self, user_id: UserId) -> Result<Vec<GameEffect>, GameError> {
        let seat = self.seat_of(user_id).ok_or(GameError::NotAPlayer)?;
        let seat = &mut self.seats[seat];
        if !seat.away {
            return Ok(Vec::new());
        }
        seat.away = false;
        seat.timeouts = 0;
        Ok(vec![GameEffect::Public])
    }

    fn timeout(&mut self, table: &Table) -> Vec<GameEffect> {
        let Some(index) = self.hand.as_ref().and_then(|hand| hand.to_act) else {
            return Vec::new();
        };
        let Some(seat) = self.hand.as_ref().map(|hand| hand.players[index].seat) else {
            return Vec::new();
        };
        if self.seats[seat].human().is_some() {
            let entry = &mut self.seats[seat];
            entry.timeouts = entry.timeouts.saturating_add(1);
            if entry.timeouts >= AWAY_AFTER {
                entry.away = true;
            }
        }
        let intent = self.fallback(index);
        self.play(index, intent, true, table).unwrap_or_default()
    }

    fn record(&mut self, hand: &Hand, outcome: Option<&Outcome>) {
        let won = |index: usize| -> u64 {
            outcome.map_or(0, |outcome| {
                outcome
                    .awards
                    .iter()
                    .flat_map(|award| award.winners.iter())
                    .filter(|share| share.index == index)
                    .map(|share| share.amount)
                    .sum()
            })
        };
        let record = Record {
            number: self.hand_no,
            small_blind: hand.small_blind,
            big_blind: hand.big_blind,
            button: hand.positions.button,
            board: hand.board.clone(),
            players: hand
                .players
                .iter()
                .enumerate()
                .map(|(index, player)| Played {
                    seat: player.seat,
                    start: player.start,
                    end: player.stack,
                    hole: player.hole,
                    shown: player.shown && !player.folded,
                    made: outcome.and_then(|outcome| outcome.made.get(index).copied().flatten()),
                    won: won(index),
                })
                .collect(),
            actions: hand.log.clone(),
            pots: outcome.map_or_else(Vec::new, |outcome| {
                outcome
                    .awards
                    .iter()
                    .map(|award| {
                        (
                            award.amount,
                            award
                                .winners
                                .iter()
                                .map(|share| (hand.players[share.index].seat, share.amount))
                                .collect(),
                        )
                    })
                    .collect()
            }),
            uncontested: outcome.is_some_and(|outcome| outcome.uncontested),
        };
        self.history.push_back(record);
        if self.history.len() > HISTORY_MAX {
            let excess = self.history.len() - HISTORY_KEEP;
            self.history.drain(..excess);
            self.trims += 1;
        }
    }

    fn settle_leavers(&mut self) {
        for seat in &mut self.seats {
            if seat.left && seat.stack > 0 {
                self.removed += seat.stack;
                seat.stack = 0;
            }
        }
    }

    fn finish_hand(&mut self, table: &Table) -> Vec<GameEffect> {
        let Some(hand) = self.hand.take() else {
            return Vec::new();
        };
        let outcome = self.outcome.take();
        self.record(&hand, outcome.as_ref());
        for player in &hand.players {
            self.seats[player.seat].stack = player.stack;
        }
        self.settle_leavers();
        let mut busted: Vec<(usize, u64)> = hand
            .players
            .iter()
            .filter(|player| self.seats[player.seat].alive() && self.seats[player.seat].stack == 0)
            .map(|player| (player.seat, player.start))
            .collect();
        busted.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
        let remaining = self.alive().len() - busted.len();
        for (offset, (seat, _)) in busted.into_iter().enumerate() {
            self.seats[seat].rank = Some(remaining + offset + 1);
        }
        if self.alive().len() <= 1 || !self.humans_alive() {
            return self.finish(table);
        }
        let mut effects = vec![GameEffect::Journal];
        effects.extend(self.deal_next(table));
        effects
    }

    fn abandon(&mut self) {
        let Some(hand) = self.hand.take() else {
            return;
        };
        let paid = self.stage == Stage::Payout;
        for player in &hand.players {
            let back = if paid {
                player.stack
            } else {
                player.stack + player.total
            };
            let seat = &mut self.seats[player.seat];
            if seat.left {
                self.removed += back;
                seat.stack = 0;
            } else {
                seat.stack = back;
            }
        }
        self.outcome = None;
        self.settle_leavers();
    }

    fn finish(&mut self, table: &Table) -> Vec<GameEffect> {
        self.abandon();
        let mut standing: Vec<usize> = self.alive();
        standing.sort_by(|left, right| {
            self.seats[*right]
                .stack
                .cmp(&self.seats[*left].stack)
                .then(left.cmp(right))
        });
        for (offset, seat) in standing.into_iter().enumerate() {
            self.seats[seat].rank = Some(offset + 1);
        }
        self.phase = Phase::Over;
        self.until = None;
        self.think = None;
        let mut effects = vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Finished),
        ];
        if self.hand_no > 0 {
            let standings: Vec<Standing> = self
                .seats
                .iter()
                .filter_map(|seat| {
                    seat.human().map(|user_id| Standing {
                        user_id,
                        won: seat.rank == Some(1),
                        score: None,
                    })
                })
                .collect();
            effects.extend(GameEffect::concluded(
                self.summary_value(table),
                self.options.announce,
                standings,
            ));
        }
        effects
    }

    fn forfeit(&mut self, seat: usize, table: &Table) -> Vec<GameEffect> {
        if !self.seats[seat].alive() {
            return Vec::new();
        }
        let standing = self.alive().len();
        self.seats[seat].left = true;
        self.seats[seat].rank = Some(standing);
        let mut effects = vec![GameEffect::Public];
        let index = self.hand.as_ref().and_then(|hand| hand.index_of(seat));
        let Some(index) = index else {
            self.settle_leavers();
            if !self.humans_alive() || (self.hand.is_none() && self.alive().len() <= 1) {
                return self.finish(table);
            }
            return effects;
        };
        if let Some(hand) = self.hand.as_mut() {
            let player = &mut hand.players[index];
            self.removed += player.stack;
            player.stack = 0;
        }
        if !self.humans_alive() {
            return self.finish(table);
        }
        if let Some(flow) = self.hand.as_mut().and_then(|hand| hand.fold_out(index)) {
            effects.extend(self.follow(flow, table, Duration::ZERO));
        }
        effects
    }

    fn ranking(&self) -> Vec<Value> {
        let mut ranked: Vec<usize> = (0..self.seats.len())
            .filter(|seat| self.seats[*seat].rank.is_some())
            .collect();
        ranked.sort_by_key(|seat| self.seats[*seat].rank);
        ranked
            .into_iter()
            .map(|index| {
                let seat = &self.seats[index];
                let (user_id, bot) = seat.identity();
                json!({
                    "seat": index,
                    "user_id": user_id,
                    "bot": bot,
                    "rank": seat.rank,
                    "stack": seat.stack,
                    "left": seat.left,
                })
            })
            .collect()
    }

    fn summary_value(&self, table: &Table) -> Value {
        let humans = self
            .seats
            .iter()
            .filter(|seat| seat.human().is_some())
            .count();
        json!({
            "kind": KIND,
            "match": self.match_no,
            "hands": self.hand_no,
            "solo": humans == 1,
            "bots": self.seats.len() - humans,
            "ranking": self.ranking(),
            "options": self.options_value(),
            "ended_at": table.wall_ms,
        })
    }

    fn visible(&self, index: usize, viewer: Option<usize>) -> bool {
        self.hand.as_ref().is_some_and(|hand| {
            let player = &hand.players[index];
            viewer == Some(player.seat) || (player.shown && !player.folded)
        })
    }

    fn seat_value(&self, index: usize, viewer: Option<usize>, table: &Table) -> Value {
        let seat = &self.seats[index];
        let (user_id, bot) = seat.identity();
        let connected = seat.human().is_none_or(|user| {
            table
                .members
                .iter()
                .any(|member| member.user_id == user && member.connected)
        });
        let playing = self
            .hand
            .as_ref()
            .and_then(|hand| hand.index_of(index).map(|at| (hand, at)));
        let (stack, bet, folded, all_in, last, cards) = match playing {
            Some((hand, at)) => {
                let player = &hand.players[at];
                (
                    player.stack,
                    player.street,
                    player.folded,
                    player.all_in,
                    player.last,
                    self.visible(at, viewer).then(|| cards_value(&player.hole)),
                )
            }
            None => (seat.stack, 0, false, false, None, None),
        };
        json!({
            "seat": index,
            "user_id": user_id,
            "bot": bot,
            "stack": stack,
            "bet": bet,
            "in_hand": playing.is_some(),
            "folded": folded,
            "all_in": all_in,
            "last": last,
            "cards": cards,
            "out": seat.rank.filter(|_| self.phase == Phase::Playing),
            "left": seat.left,
            "away": seat.away,
            "connected": connected,
        })
    }

    fn outcome_value(&self, hand: &Hand) -> Value {
        let Some(outcome) = self.outcome.as_ref() else {
            return Value::Null;
        };
        let seat = |index: usize| hand.players[index].seat;
        let made = |index: usize| -> Value {
            if !outcome.shown.contains(&index) {
                return Value::Null;
            }
            outcome
                .made
                .get(index)
                .copied()
                .flatten()
                .map_or(Value::Null, |made| {
                    json!({ "label": made.label(), "category": made.category, "best": cards_value(&made.best) })
                })
        };
        json!({
            "uncontested": outcome.uncontested,
            "pots": outcome.awards.iter().map(|award| json!({
                "amount": award.amount,
                "eligible": award.eligible.iter().map(|index| seat(*index)).collect::<Vec<_>>(),
                "winners": award.winners.iter().map(|share| json!({
                    "seat": seat(share.index),
                    "amount": share.amount,
                    "hand": made(share.index),
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "shown": outcome.shown.iter().map(|index| json!({ "seat": seat(*index), "hand": made(*index) })).collect::<Vec<_>>(),
            "mucked": outcome.mucked.iter().map(|index| seat(*index)).collect::<Vec<_>>(),
        })
    }

    fn hand_value(&self, viewer: Option<usize>, table: &Table) -> Value {
        let Some(hand) = self.hand.as_ref() else {
            return Value::Null;
        };
        let to_act = hand.to_act.map(|index| hand.players[index].seat);
        let deadline = self
            .until
            .filter(|_| self.stage == Stage::Betting)
            .map(|until| table.wall_ms + millis(until.saturating_duration_since(table.now)));
        let mine = viewer.and_then(|seat| hand.index_of(seat));
        let legal = match (mine, hand.to_act) {
            (Some(index), Some(acting)) if index == acting && self.stage == Stage::Betting => {
                json!(hand.legal(index))
            }
            _ => Value::Null,
        };
        let pots: Vec<Value> = hand
            .collected()
            .iter()
            .map(|pot| {
                json!({
                    "amount": pot.amount,
                    "eligible": pot.eligible.iter().map(|index| hand.players[*index].seat).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({
            "number": self.hand_no,
            "button": hand.positions.button,
            "sb": hand.positions.sb,
            "bb": hand.positions.bb,
            "small_blind": hand.small_blind,
            "big_blind": hand.big_blind,
            "street": hand.street,
            "board": cards_value(&hand.board),
            "stage": self.stage.name(),
            "pots": pots,
            "pot": hand.pot(),
            "current": hand.current,
            "full_raise": hand.full_raise,
            "to_act": to_act,
            "deadline": deadline,
            "legal": legal,
            "tabled": hand.tabled,
            "log": hand.log,
            "result": self.outcome_value(hand),
        })
    }

    fn blinds_value(&self, table: &Table) -> Value {
        let (small, big) = self.blinds_at(self.level);
        let next = (self.options.progression != Progression::Off && self.level + 1 < LEVELS.len())
            .then(|| self.blinds_at(self.level + 1));
        let every = u32::from(self.options.every);
        let in_hands = (self.options.progression == Progression::Hands)
            .then(|| every.saturating_sub(self.level_hands));
        let at = (self.options.progression == Progression::Minutes).then(|| {
            let due = self.level_since + Duration::from_secs(u64::from(every) * 60);
            table.wall_ms + millis(due.saturating_duration_since(table.now))
        });
        json!({
            "level": self.level + 1,
            "small": small,
            "big": big,
            "next": next.map(|(small, big)| json!({ "small": small, "big": big })),
            "in_hands": in_hands.filter(|_| next.is_some()),
            "at": at.filter(|_| next.is_some()),
        })
    }

    fn record_value(&self, record: &Record, viewer: Option<usize>) -> Value {
        json!({
            "number": record.number,
            "small_blind": record.small_blind,
            "big_blind": record.big_blind,
            "button": record.button,
            "board": cards_value(&record.board),
            "players": record.players.iter().map(|played| {
                let visible = played.shown || viewer == Some(played.seat);
                json!({
                    "seat": played.seat,
                    "start": played.start,
                    "end": played.end,
                    "won": played.won,
                    "cards": visible.then(|| cards_value(&played.hole)),
                    "label": played.made.filter(|_| visible).map(|made| made.label()),
                })
            }).collect::<Vec<_>>(),
            "actions": record.actions,
            "pots": record.pots.iter().map(|(amount, winners)| json!({
                "amount": amount,
                "winners": winners.iter().map(|(seat, amount)| json!({ "seat": seat, "amount": amount })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "uncontested": record.uncontested,
        })
    }

    #[cfg(test)]
    pub fn chips(&self) -> u64 {
        let seated: u64 = (0..self.seats.len())
            .filter(|seat| {
                self.hand
                    .as_ref()
                    .is_none_or(|hand| hand.index_of(*seat).is_none())
            })
            .map(|seat| self.seats[seat].stack)
            .sum();
        let in_hand: u64 = self.hand.as_ref().map_or(0, |hand| {
            hand.players
                .iter()
                .map(|player| {
                    if self.stage == Stage::Payout {
                        player.stack
                    } else {
                        player.stack + player.total
                    }
                })
                .sum()
        });
        seated + in_hand + self.removed
    }

    #[cfg(test)]
    pub fn total(&self) -> u64 {
        self.total
    }

    #[cfg(test)]
    pub fn hidden_from(&self, viewer: Option<UserId>) -> Vec<String> {
        let seat = viewer.and_then(|user| self.seat_of(user));
        self.hand.as_ref().map_or_else(Vec::new, |hand| {
            (0..hand.players.len())
                .filter(|index| !self.visible(*index, seat))
                .flat_map(|index| hand.players[index].hole)
                .map(|card| card.code())
                .collect()
        })
    }

    #[cfg(test)]
    pub fn hands_played(&self) -> u32 {
        self.hand_no
    }

    #[cfg(test)]
    pub fn to_act(&self) -> Option<UserId> {
        let hand = self.hand.as_ref()?;
        if self.stage != Stage::Betting {
            return None;
        }
        let index = hand.to_act?;
        self.seats[hand.players[index].seat].human()
    }

    #[cfg(test)]
    pub fn until(&self) -> Option<Instant> {
        self.until
    }

    #[cfg(test)]
    pub fn legal_for(&self, user_id: UserId) -> Option<super::hand::Legal> {
        let hand = self.hand.as_ref()?;
        let index = hand.index_of(self.seat_of(user_id)?)?;
        Some(hand.legal(index))
    }
}

impl GameEngine for Poker {
    fn apply(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        let kind = action
            .get("type")
            .and_then(Value::as_str)
            .ok_or(GameError::Malformed)?;
        match kind {
            "configure" => self.configure(user_id, action, table),
            "start" => self.start(user_id, table, Phase::Lobby),
            "rematch" => self.start(user_id, table, Phase::Over),
            "lobby" => self.back_to_lobby(user_id, table),
            "act" => self.act(user_id, action, table),
            "show" => self.show(user_id),
            "muck" => self.muck(user_id, action),
            "back" => self.back(user_id),
            _ => Err(GameError::Malformed),
        }
    }

    fn state_for(&self, viewer: UserId, journal_from: usize, table: &Table) -> Value {
        let seat = self.seat_of(viewer);
        let len = self.journal_len();
        let from = journal_from.min(len);
        let entries: Vec<Value> = self
            .history
            .iter()
            .skip(from)
            .map(|record| self.record_value(record, seat))
            .collect();
        let humans = table.players().len();
        json!({
            "kind": KIND,
            "phase": self.phase.name(),
            "options": self.options_value(),
            "match": self.match_no,
            "you": seat,
            "board": {
                "server_now": table.wall_ms,
                "muck": seat.map(|seat| self.seats[seat].muck),
                "seats": (0..self.seats.len()).map(|index| self.seat_value(index, seat, table)).collect::<Vec<_>>(),
                "hand": self.hand_value(seat, table),
                "blinds": self.blinds_value(table),
                "lobby": {
                    "humans": humans,
                    "seats": humans + self.options.bots.len(),
                    "max": POKER_SEATS_MAX,
                },
                "ranking": if self.phase == Phase::Over { Value::Array(self.ranking()) } else { Value::Array(Vec::new()) },
                "hands_played": self.hand_no,
                "total": self.total,
            },
            "journal": { "round": self.journal_key(), "from": from, "entries": entries },
        })
    }

    fn tick(&mut self, table: &Table) -> Vec<GameEffect> {
        if self.phase != Phase::Playing || self.until.is_none_or(|until| table.now < until) {
            return Vec::new();
        }
        match self.stage {
            Stage::Betting => self.timeout(table),
            Stage::Runout => {
                let dealt = self.hand.as_mut().is_some_and(Hand::run_next);
                if dealt {
                    self.until = Some(table.now + RUNOUT_STEP);
                    vec![GameEffect::Public]
                } else {
                    self.showdown(table)
                }
            }
            Stage::Payout => self.finish_hand(table),
        }
    }

    fn roster(&mut self, table: &Table) -> Vec<GameEffect> {
        let mut effects = Vec::new();
        for seat in 0..self.seats.len() {
            if self.phase != Phase::Playing {
                break;
            }
            let gone = self.seats[seat]
                .human()
                .is_some_and(|user| !table.is_player(user));
            if gone && self.seats[seat].alive() {
                effects.extend(self.forfeit(seat, table));
            }
        }
        effects
    }

    fn journal_len(&self) -> usize {
        self.history.len()
    }

    fn journal_key(&self) -> u64 {
        (self.match_no << 16) | self.trims
    }

    fn summary(&self, table: &Table) -> Value {
        self.summary_value(table)
    }

    fn options(&self) -> Value {
        self.options_value()
    }

    fn phase(&self) -> ActivityPhase {
        match self.phase {
            Phase::Lobby => ActivityPhase::Lobby,
            Phase::Playing => ActivityPhase::Playing,
            Phase::Over => ActivityPhase::Finished,
        }
    }

    fn holds(&self, user_id: UserId) -> bool {
        self.phase == Phase::Playing
            && self
                .seat_of(user_id)
                .is_some_and(|seat| self.seats[seat].alive())
    }

    fn thinking(&self) -> Option<u64> {
        self.think.map(|(token, _)| token)
    }

    fn bot_answer(&mut self, token: u64, answer: BotAnswer, table: &Table) -> Vec<GameEffect> {
        let Some((expected, index)) = self.think else {
            return Vec::new();
        };
        if expected != token {
            return Vec::new();
        }
        self.think = None;
        let turn = self.hand.as_ref().and_then(|hand| hand.to_act);
        if self.phase != Phase::Playing || self.stage != Stage::Betting || turn != Some(index) {
            return Vec::new();
        }
        let fallback = self.fallback(index);
        let intent = match answer {
            BotAnswer::Poker(intent) => intent,
            _ => fallback,
        };
        self.play(index, intent, false, table)
            .or_else(|_| self.play(index, fallback, true, table))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
