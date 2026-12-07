use super::bots::{BotAnswer, BotJob, BotRequest, Engines, LevelInfo};
use super::{GameEffect, GameEngine, Standing, Table};
use rcord_proto::activity::{ActivityPhase, GameError};
use rcord_proto::ids::UserId;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const NEXT_ROUND_DELAY: Duration = Duration::from_secs(5);
pub const BOT_USER: UserId = UserId::from_u64(0);
pub const BOT_SEAT: usize = 1;
pub const THINK_WATCHDOG: Duration = Duration::from_secs(20);
pub const BOT_RETRIES: u32 = 1;
pub const ENGINE_FAILURE: &str = "engine_failure";
const BOT_LEVEL_MAX: usize = 16;
const DRIVE_STEPS: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Series {
    #[default]
    Single,
    Bo3,
    Bo5,
}

impl Series {
    pub const fn rounds(self) -> u32 {
        match self {
            Self::Single => 1,
            Self::Bo3 => 3,
            Self::Bo5 => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Opening {
    Host,
    Guest,
    #[default]
    Random,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    deny_unknown_fields,
    bound = "O: Serialize + DeserializeOwned + Default"
)]
pub struct Options<O> {
    #[serde(default)]
    pub series: Series,
    #[serde(default)]
    pub opening: Opening,
    #[serde(default = "yes")]
    pub announce: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    #[serde(default)]
    pub rules: O,
}

impl<O: Default> Default for Options<O> {
    fn default() -> Self {
        Self {
            series: Series::Single,
            opening: Opening::Random,
            announce: true,
            bot: None,
            rules: O::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub winner: Option<usize>,
    pub reason: &'static str,
    pub aborted: bool,
    pub by: Option<usize>,
}

impl Outcome {
    pub const fn win(seat: usize, reason: &'static str) -> Self {
        Self {
            winner: Some(seat),
            reason,
            aborted: false,
            by: None,
        }
    }

    pub const fn draw(reason: &'static str) -> Self {
        Self {
            winner: None,
            reason,
            aborted: false,
            by: None,
        }
    }

    pub const fn aborted(reason: &'static str, by: usize) -> Self {
        Self {
            winner: None,
            reason,
            aborted: true,
            by: Some(by),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Unchanged,
    Private(usize),
    Public,
    Over(Outcome),
}

pub trait Rules: Sized + Send + 'static {
    type Options: Clone + PartialEq + Default + Serialize + DeserializeOwned + Send;
    const KIND: &'static str;

    fn valid(options: &Self::Options) -> bool;

    fn begin(options: &Self::Options, starter: usize, now: Instant) -> Self;

    fn act(
        &mut self,
        seat: usize,
        kind: &str,
        action: &Value,
        now: Instant,
    ) -> Result<Step, GameError>;

    fn tick(&mut self, now: Instant) -> Step;

    fn conclude(&mut self, outcome: Outcome, now: Instant);

    fn view(&self, viewer: Option<usize>, now: Instant) -> Value;

    fn journal_len(&self) -> usize;

    fn journal(&self, from: usize) -> Vec<Value>;

    fn moves(&self) -> usize;

    fn record(&self) -> Value;

    fn bot_levels(engines: &Engines) -> Vec<LevelInfo>;

    fn bot_job(&self, seat: usize, level: &str, now: Instant) -> Option<BotJob>;

    fn bot_auto(&mut self, seat: usize, now: Instant) -> Option<Step>;

    fn bot_apply(
        &mut self,
        seat: usize,
        answer: &BotAnswer,
        now: Instant,
    ) -> Result<Step, GameError>;
}

fn level_ready<R: Rules>(level: &str, engines: &Engines) -> bool {
    level.len() <= BOT_LEVEL_MAX
        && R::bot_levels(engines)
            .iter()
            .any(|info| info.key == level && info.available)
}

fn level_label<R: Rules>(level: &str, engines: &Engines) -> String {
    R::bot_levels(engines)
        .into_iter()
        .find(|info| info.key == level)
        .map_or_else(|| String::from("Bot rcord"), |info| info.label)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BotSeat {
    seat: usize,
    level: String,
    label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Pending {
    token: u64,
    key: String,
    since: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Lobby,
    Playing,
    RoundOver,
    MatchOver,
}

impl Phase {
    const fn name(self) -> &'static str {
        match self {
            Self::Lobby => "lobby",
            Self::Playing => "playing",
            Self::RoundOver => "round_over",
            Self::MatchOver => "match_over",
        }
    }

    const fn activity(self) -> ActivityPhase {
        match self {
            Self::Lobby => ActivityPhase::Lobby,
            Self::Playing | Self::RoundOver => ActivityPhase::Playing,
            Self::MatchOver => ActivityPhase::Finished,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct RoundResult {
    winner: Option<usize>,
    reason: &'static str,
    aborted: bool,
    starter: usize,
    moves: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct MatchResult {
    winner: Option<usize>,
    reason: &'static str,
    aborted: bool,
}

pub struct Duel<R: Rules> {
    options: Options<R::Options>,
    phase: Phase,
    seats: Option<[UserId; 2]>,
    starter: usize,
    match_no: u32,
    board_no: u32,
    board: Option<R>,
    results: Vec<RoundResult>,
    score: [u32; 2],
    rematch: [bool; 2],
    next_round: Option<Instant>,
    concluded: Option<MatchResult>,
    engines: Engines,
    bot: Option<BotSeat>,
    think: Option<Pending>,
    next_token: u64,
    failures: u32,
    salt: u64,
}

impl<R: Rules> Duel<R> {
    pub fn new(settings: &Value, engines: Engines) -> Self {
        let options = Self::parse_options(settings, &engines).unwrap_or_default();
        Self {
            engines,
            bot: None,
            think: None,
            next_token: 0,
            failures: 0,
            salt: rand::random(),
            options,
            phase: Phase::Lobby,
            seats: None,
            starter: 0,
            match_no: 0,
            board_no: 0,
            board: None,
            results: Vec::new(),
            score: [0, 0],
            rematch: [false, false],
            next_round: None,
            concluded: None,
        }
    }

    fn parse_options(value: &Value, engines: &Engines) -> Option<Options<R::Options>> {
        let options: Options<R::Options> = serde_json::from_value(value.clone()).ok()?;
        let bot_ok = options.bot.as_deref().is_none_or(|level| {
            level.len() <= BOT_LEVEL_MAX
                && R::bot_levels(engines).iter().any(|info| info.key == level)
        });
        (R::valid(&options.rules) && bot_ok).then_some(options)
    }

    fn is_bot(&self, seat: usize) -> bool {
        self.bot.as_ref().is_some_and(|bot| bot.seat == seat)
    }

    fn bot_value(&self) -> Value {
        self.bot.as_ref().map_or(
            Value::Null,
            |bot| json!({ "seat": bot.seat, "level": bot.level, "label": bot.label }),
        )
    }

    fn drive(&mut self, table: &Table) -> Vec<GameEffect> {
        let mut effects = Vec::new();
        for _ in 0..DRIVE_STEPS {
            let Some(bot) = self.bot.clone() else {
                self.think = None;
                return effects;
            };
            if self.phase != Phase::Playing {
                self.think = None;
                return effects;
            }
            let Some(board) = self.board.as_mut() else {
                self.think = None;
                return effects;
            };
            if let Some(step) = board.bot_auto(bot.seat, table.now) {
                self.think = None;
                let produced = self.step_effects(step, table);
                effects.extend(produced);
                continue;
            }
            let Some(job) = board.bot_job(bot.seat, &bot.level, table.now) else {
                self.think = None;
                return effects;
            };
            let key = job.key();
            if self
                .think
                .as_ref()
                .is_some_and(|pending| pending.key == key)
            {
                return effects;
            }
            self.next_token += 1;
            let token = self.next_token;
            self.think = Some(Pending {
                token,
                key,
                since: table.now,
            });
            let seed = self.salt ^ token.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            effects.push(GameEffect::Think(BotRequest { token, seed, job }));
            return effects;
        }
        effects
    }

    fn bot_failed(&mut self, seat: usize, table: &Table) -> Vec<GameEffect> {
        self.failures += 1;
        if self.failures > BOT_RETRIES {
            self.failures = 0;
            self.think = None;
            return self.finish_round(Outcome::aborted(ENGINE_FAILURE, seat), table);
        }
        self.drive(table)
    }

    fn options_value(&self) -> Value {
        serde_json::to_value(&self.options).unwrap_or(Value::Null)
    }

    fn seat_of(&self, user_id: UserId) -> Option<usize> {
        self.seats?.iter().position(|seat| *seat == user_id)
    }

    fn rounds(&self) -> u32 {
        self.options.series.rounds()
    }

    fn begin_round(&mut self, now: Instant) {
        self.board_no += 1;
        self.board = Some(R::begin(&self.options.rules, self.starter, now));
        self.phase = Phase::Playing;
        self.next_round = None;
    }

    fn begin_match(&mut self, seats: [UserId; 2], starter: usize, now: Instant) {
        self.seats = Some(seats);
        self.starter = starter;
        self.match_no += 1;
        self.results.clear();
        self.score = [0, 0];
        self.rematch = [false, false];
        self.concluded = None;
        self.think = None;
        self.failures = 0;
        self.begin_round(now);
    }

    fn summary(&self, table: &Table) -> Value {
        let seats = self.seats.map(|seats| seats.to_vec()).unwrap_or_default();
        let concluded = self.concluded;
        let board = self.results.len() + usize::from(self.phase == Phase::Playing);
        json!({
            "kind": R::KIND,
            "match": self.match_no,
            "board": board,
            "seats": seats,
            "score": self.score,
            "series": self.options.series,
            "options": self.options_value(),
            "winner": concluded.and_then(|result| result.winner).and_then(|seat| seats.get(seat).copied()),
            "reason": concluded.map(|result| result.reason),
            "rounds": self.results,
            "moves": self.board.as_ref().map_or(0, R::moves),
            "record": self.board.as_ref().map_or(Value::Null, R::record),
            "bot": self.bot_value(),
            "ended_at": table.wall_ms,
        })
    }

    fn standings(&self, result: MatchResult) -> Vec<Standing> {
        let Some(seats) = self.seats else {
            return Vec::new();
        };
        if self.bot.is_some() || seats[0] == seats[1] {
            return Vec::new();
        }
        seats
            .iter()
            .enumerate()
            .map(|(seat, user_id)| Standing {
                user_id: *user_id,
                won: result.winner == Some(seat),
                score: None,
            })
            .collect()
    }

    fn close_match(&mut self, result: MatchResult, table: &Table) -> Vec<GameEffect> {
        self.phase = Phase::MatchOver;
        self.next_round = None;
        self.rematch = [false, false];
        if let Some(bot) = &self.bot {
            self.rematch[bot.seat] = true;
        }
        self.think = None;
        self.concluded = Some(result);
        let mut effects = vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Finished),
        ];
        if !result.aborted {
            let standings = self.standings(result);
            effects.extend(GameEffect::concluded(
                self.summary(table),
                self.options.announce,
                standings,
            ));
        }
        effects
    }

    fn finish_round(&mut self, outcome: Outcome, table: &Table) -> Vec<GameEffect> {
        let now = table.now;
        let played_before = self.results.iter().any(|round| !round.aborted);
        let outcome = match (outcome.aborted, outcome.by) {
            (true, Some(seat)) if played_before && outcome.reason != ENGINE_FAILURE => {
                Outcome::win(1 - seat, "abandon")
            }
            _ => outcome,
        };
        let moves = match self.board.as_mut() {
            Some(board) => {
                board.conclude(outcome, now);
                board.moves()
            }
            None => 0,
        };
        self.results.push(RoundResult {
            winner: outcome.winner,
            reason: outcome.reason,
            aborted: outcome.aborted,
            starter: self.starter,
            moves,
        });
        if outcome.aborted {
            return self.close_match(
                MatchResult {
                    winner: None,
                    reason: outcome.reason,
                    aborted: true,
                },
                table,
            );
        }
        match outcome.winner {
            Some(seat) => self.score[seat] += 2,
            None => {
                self.score[0] += 1;
                self.score[1] += 1;
            }
        }
        let needed = self.rounds();
        let played = self.results.iter().filter(|round| !round.aborted).count();
        let clinched = self.score.iter().position(|points| *points > needed);
        if clinched.is_some() || played >= needed as usize {
            let winner = match self.score[0].cmp(&self.score[1]) {
                std::cmp::Ordering::Greater => Some(0),
                std::cmp::Ordering::Less => Some(1),
                std::cmp::Ordering::Equal => None,
            };
            return self.close_match(
                MatchResult {
                    winner,
                    reason: outcome.reason,
                    aborted: false,
                },
                table,
            );
        }
        self.phase = Phase::RoundOver;
        self.next_round = Some(now + NEXT_ROUND_DELAY);
        vec![GameEffect::Public]
    }

    fn step_effects(&mut self, step: Step, table: &Table) -> Vec<GameEffect> {
        match step {
            Step::Unchanged => Vec::new(),
            Step::Private(seat) => self
                .seats
                .map(|seats| vec![GameEffect::Private(seats[seat])])
                .unwrap_or_default(),
            Step::Public => vec![GameEffect::Public],
            Step::Over(outcome) => self.finish_round(outcome, table),
        }
    }

    fn configure(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(GameError::WrongPhase);
        }
        let options = action
            .get("options")
            .and_then(|value| Self::parse_options(value, &self.engines))
            .ok_or(GameError::InvalidOptions)?;
        if let Some(level) = options.bot.as_deref() {
            if !level_ready::<R>(level, &self.engines) {
                return Err(GameError::BotUnavailable);
            }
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

    fn start(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(GameError::WrongPhase);
        }
        if let Some(level) = self.options.bot.clone() {
            return self.start_solo(level, table);
        }
        let mut players: Vec<UserId> = table
            .members
            .iter()
            .filter(|member| member.player && member.connected)
            .map(|member| member.user_id)
            .collect();
        if players.len() != 2 {
            return Err(GameError::NeedTwoPlayers);
        }
        if players[1] == table.host_id {
            players.swap(0, 1);
        }
        let seats = [players[0], players[1]];
        let host_seat = seats.iter().position(|seat| *seat == table.host_id);
        let starter = match self.options.opening {
            Opening::Host => host_seat.unwrap_or(0),
            Opening::Guest => 1 - host_seat.unwrap_or(0),
            Opening::Random => usize::from(table.coin),
        };
        self.begin_match(seats, starter, table.now);
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Playing),
        ])
    }

    fn start_solo(&mut self, level: String, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        if !level_ready::<R>(&level, &self.engines) {
            return Err(GameError::BotUnavailable);
        }
        let host_ready = table
            .members
            .iter()
            .any(|member| member.user_id == table.host_id && member.player && member.connected);
        if !host_ready {
            return Err(GameError::NotAPlayer);
        }
        let host_seat = 1 - BOT_SEAT;
        let starter = match self.options.opening {
            Opening::Host => host_seat,
            Opening::Guest => BOT_SEAT,
            Opening::Random => usize::from(table.coin),
        };
        let mut seats = [table.host_id; 2];
        seats[BOT_SEAT] = BOT_USER;
        self.bot = Some(BotSeat {
            seat: BOT_SEAT,
            label: level_label::<R>(&level, &self.engines),
            level,
        });
        self.begin_match(seats, starter, table.now);
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Playing),
        ])
    }

    fn rematch_vote(
        &mut self,
        user_id: UserId,
        wanted: bool,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if self.phase != Phase::MatchOver {
            return Err(GameError::WrongPhase);
        }
        let seat = self.seat_of(user_id).ok_or(GameError::NotAPlayer)?;
        let Some(seats) = self.seats else {
            return Err(GameError::NotAPlayer);
        };
        let present = seats
            .iter()
            .enumerate()
            .all(|(index, seat)| self.is_bot(index) || table.is_player(*seat));
        if wanted && !present {
            return Err(GameError::NeedTwoPlayers);
        }
        if let Some(level) = self.bot.as_ref().map(|bot| bot.level.clone()) {
            if wanted && !level_ready::<R>(&level, &self.engines) {
                return Err(GameError::BotUnavailable);
            }
        }
        if self.rematch[seat] == wanted {
            return Ok(Vec::new());
        }
        self.rematch[seat] = wanted;
        if self.rematch == [true, true] {
            let last = self
                .results
                .last()
                .map_or(self.starter, |round| round.starter);
            self.begin_match(seats, 1 - last, table.now);
            return Ok(vec![
                GameEffect::Public,
                GameEffect::Phase(ActivityPhase::Playing),
            ]);
        }
        Ok(vec![GameEffect::Public])
    }

    fn back_to_lobby(
        &mut self,
        user_id: UserId,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        if self.phase != Phase::MatchOver {
            return Err(GameError::WrongPhase);
        }
        self.phase = Phase::Lobby;
        self.seats = None;
        self.board = None;
        self.results.clear();
        self.score = [0, 0];
        self.rematch = [false, false];
        self.concluded = None;
        self.bot = None;
        self.think = None;
        self.failures = 0;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Lobby),
        ])
    }

    fn resign(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        let seat = self.seat_of(user_id).ok_or(GameError::NotAPlayer)?;
        Ok(self.finish_round(Outcome::win(1 - seat, "resignation"), table))
    }

    fn dispatch(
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
            "start" => self.start(user_id, table),
            "resign" => self.resign(user_id, table),
            "rematch" => self.rematch_vote(user_id, true, table),
            "rematch_cancel" => self.rematch_vote(user_id, false, table),
            "lobby" => self.back_to_lobby(user_id, table),
            _ => {
                if self.phase != Phase::Playing {
                    return Err(GameError::WrongPhase);
                }
                let seat = self.seat_of(user_id).ok_or(GameError::NotAPlayer)?;
                let board = self.board.as_mut().ok_or(GameError::WrongPhase)?;
                let step = board.act(seat, kind, action, table.now)?;
                Ok(self.step_effects(step, table))
            }
        }
    }
}

impl<R: Rules> GameEngine for Duel<R> {
    fn apply(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        let mut effects = self.dispatch(user_id, action, table)?;
        effects.extend(self.drive(table));
        Ok(effects)
    }

    fn state_for(&self, viewer: UserId, journal_from: usize, table: &Table) -> Value {
        let you = self.seat_of(viewer);
        let seats = self.seats.map(|seats| seats.to_vec()).unwrap_or_default();
        let showing_result = matches!(self.phase, Phase::RoundOver | Phase::MatchOver);
        let result = if showing_result {
            self.results.last().copied()
        } else {
            None
        };
        let journal_len = self.journal_len();
        let from = journal_from.min(journal_len);
        json!({
            "kind": R::KIND,
            "phase": self.phase.name(),
            "options": self.options_value(),
            "seats": seats,
            "you": you,
            "starter": self.starter,
            "match": self.match_no,
            "round": self.board_no,
            "series_rounds": self.rounds(),
            "rounds": self.results,
            "score": self.score,
            "rematch": self.rematch,
            "result": result,
            "concluded": self.concluded,
            "next_round_ms": self.next_round.map(|at| super::clock::millis(at.saturating_duration_since(table.now))),
            "server_now": table.wall_ms,
            "board": self.board.as_ref().map_or(Value::Null, |board| board.view(you, table.now)),
            "bot": self.bot_value(),
            "bot_levels": R::bot_levels(&self.engines),
            "thinking": self.think.is_some(),
            "journal": {
                "round": self.board_no,
                "from": from,
                "entries": self.board.as_ref().map_or_else(Vec::new, |board| board.journal(from)),
            },
        })
    }

    fn tick(&mut self, table: &Table) -> Vec<GameEffect> {
        if self.think.as_ref().is_some_and(|pending| {
            table.now.saturating_duration_since(pending.since) >= THINK_WATCHDOG
        }) {
            self.think = None;
        }
        let mut effects = match self.phase {
            Phase::Playing => {
                let step = match self.board.as_mut() {
                    Some(board) => board.tick(table.now),
                    None => Step::Unchanged,
                };
                self.step_effects(step, table)
            }
            Phase::RoundOver => {
                if self.next_round.is_some_and(|at| table.now >= at) {
                    self.starter = 1 - self.starter;
                    self.begin_round(table.now);
                    vec![GameEffect::Public]
                } else {
                    Vec::new()
                }
            }
            Phase::Lobby | Phase::MatchOver => Vec::new(),
        };
        effects.extend(self.drive(table));
        effects
    }

    fn roster(&mut self, table: &Table) -> Vec<GameEffect> {
        let Some(seats) = self.seats else {
            return Vec::new();
        };
        let gone = seats
            .iter()
            .enumerate()
            .position(|(index, seat)| !self.is_bot(index) && !table.is_player(*seat));
        match (self.phase, gone) {
            (Phase::Playing, Some(seat)) => {
                let outcome = Outcome::win(1 - seat, "abandon");
                if let Some(board) = self.board.as_mut() {
                    board.conclude(outcome, table.now);
                }
                let moves = self.board.as_ref().map_or(0, R::moves);
                self.results.push(RoundResult {
                    winner: outcome.winner,
                    reason: outcome.reason,
                    aborted: false,
                    starter: self.starter,
                    moves,
                });
                self.score[1 - seat] += 2;
                self.close_match(
                    MatchResult {
                        winner: Some(1 - seat),
                        reason: "abandon",
                        aborted: false,
                    },
                    table,
                )
            }
            (Phase::RoundOver, Some(seat)) => self.close_match(
                MatchResult {
                    winner: Some(1 - seat),
                    reason: "abandon",
                    aborted: false,
                },
                table,
            ),
            (Phase::MatchOver, Some(seat))
                if self.rematch[seat] || (self.rematch[1 - seat] && !self.is_bot(1 - seat)) =>
            {
                self.rematch = [false, false];
                vec![GameEffect::Public]
            }
            _ => Vec::new(),
        }
    }

    fn journal_len(&self) -> usize {
        self.board.as_ref().map_or(0, R::journal_len)
    }

    fn journal_key(&self) -> u64 {
        u64::from(self.board_no)
    }

    fn summary(&self, table: &Table) -> Value {
        Duel::summary(self, table)
    }

    fn options(&self) -> Value {
        self.options_value()
    }

    fn phase(&self) -> ActivityPhase {
        self.phase.activity()
    }

    fn holds(&self, user_id: UserId) -> bool {
        user_id != BOT_USER
            && matches!(self.phase, Phase::Playing | Phase::RoundOver)
            && self.seat_of(user_id).is_some()
    }

    fn thinking(&self) -> Option<u64> {
        self.think.as_ref().map(|pending| pending.token)
    }

    fn bot_answer(&mut self, token: u64, answer: BotAnswer, table: &Table) -> Vec<GameEffect> {
        if self.think.as_ref().map(|pending| pending.token) != Some(token) {
            return Vec::new();
        }
        self.think = None;
        let Some(seat) = self.bot.as_ref().map(|bot| bot.seat) else {
            return Vec::new();
        };
        if self.phase != Phase::Playing {
            return Vec::new();
        }
        if answer == BotAnswer::Failed {
            return self.bot_failed(seat, table);
        }
        let applied = match self.board.as_mut() {
            Some(board) => board.bot_apply(seat, &answer, table.now),
            None => return Vec::new(),
        };
        match applied {
            Ok(step) => {
                self.failures = 0;
                let mut effects = self.step_effects(step, table);
                effects.extend(self.drive(table));
                effects
            }
            Err(_) => self.bot_failed(seat, table),
        }
    }
}
