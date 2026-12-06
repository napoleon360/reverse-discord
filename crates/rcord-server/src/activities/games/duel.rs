use super::{GameEffect, GameEngine, Table};
use rcord_proto::activity::{ActivityPhase, GameError};
use rcord_proto::ids::UserId;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const NEXT_ROUND_DELAY: Duration = Duration::from_secs(5);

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
    #[serde(default)]
    pub rules: O,
}

impl<O: Default> Default for Options<O> {
    fn default() -> Self {
        Self {
            series: Series::Single,
            opening: Opening::Random,
            announce: true,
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
}

impl<R: Rules> Duel<R> {
    pub fn new(settings: &Value) -> Self {
        let options = Self::parse_options(settings).unwrap_or_default();
        Self {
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

    fn parse_options(value: &Value) -> Option<Options<R::Options>> {
        let options: Options<R::Options> = serde_json::from_value(value.clone()).ok()?;
        R::valid(&options.rules).then_some(options)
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
            "ended_at": table.wall_ms,
        })
    }

    fn close_match(&mut self, result: MatchResult, table: &Table) -> Vec<GameEffect> {
        self.phase = Phase::MatchOver;
        self.next_round = None;
        self.rematch = [false, false];
        self.concluded = Some(result);
        let mut effects = vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Finished),
        ];
        if self.options.announce && !result.aborted {
            effects.push(GameEffect::Concluded(self.summary(table)));
        }
        effects
    }

    fn finish_round(&mut self, outcome: Outcome, table: &Table) -> Vec<GameEffect> {
        let now = table.now;
        let played_before = self.results.iter().any(|round| !round.aborted);
        let outcome = match (outcome.aborted, outcome.by) {
            (true, Some(seat)) if played_before => Outcome::win(1 - seat, "abandon"),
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
            .and_then(Self::parse_options)
            .ok_or(GameError::InvalidOptions)?;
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
        if wanted && !seats.iter().all(|seat| table.is_player(*seat)) {
            return Err(GameError::NeedTwoPlayers);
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
}

impl<R: Rules> GameEngine for Duel<R> {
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
            "journal": {
                "round": self.board_no,
                "from": from,
                "entries": self.board.as_ref().map_or_else(Vec::new, |board| board.journal(from)),
            },
        })
    }

    fn tick(&mut self, table: &Table) -> Vec<GameEffect> {
        match self.phase {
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
        }
    }

    fn roster(&mut self, table: &Table) -> Vec<GameEffect> {
        let Some(seats) = self.seats else {
            return Vec::new();
        };
        let gone = seats.iter().position(|seat| !table.is_player(*seat));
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
            (Phase::MatchOver, Some(_)) if self.rematch != [false, false] => {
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
        matches!(self.phase, Phase::Playing | Phase::RoundOver) && self.seat_of(user_id).is_some()
    }
}
