pub mod board;
pub mod notation;
pub mod review;

use super::bots::{BotAnswer, BotJob, ChessBot, Engines, LevelInfo};
use super::clock::{millis, Clock, Countdown};
use super::duel::{Outcome, Rules, Step};
use board::{square_name, Color, Move, Position, Uci};
use rcord_proto::activity::GameError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const BASE_MIN_S: u32 = 30;
pub const BASE_MAX_S: u32 = 10_800;
pub const INCREMENT_MAX_S: u32 = 60;
pub const PREMOVES_MAX: usize = 5;
pub const PREMOVE_COST: Duration = Duration::from_millis(100);
pub const BOT_THINK_MIN: Duration = Duration::from_millis(50);
pub const BOT_THINK_MAX: Duration = Duration::from_millis(500);
pub const BOT_CLOCK_SHARE: u32 = 30;

const fn default_base() -> u32 {
    600
}

const fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChessOptions {
    #[serde(default = "default_base")]
    pub base_s: u32,
    #[serde(default)]
    pub increment_s: u32,
    #[serde(default)]
    pub takeback: bool,
    #[serde(default = "yes")]
    pub auto_draw: bool,
}

impl Default for ChessOptions {
    fn default() -> Self {
        Self {
            base_s: default_base(),
            increment_s: 0,
            takeback: false,
            auto_draw: true,
        }
    }
}

impl ChessOptions {
    pub const fn timed(&self) -> bool {
        self.base_s > 0
    }

    pub fn first_move_window(&self) -> Option<Duration> {
        if !self.timed() {
            return None;
        }
        let estimate = self.base_s + 40 * self.increment_s;
        let seconds = if estimate < 180 {
            15
        } else if estimate < 600 {
            20
        } else {
            60
        };
        Some(Duration::from_secs(seconds))
    }

    pub fn time_control(&self) -> String {
        if self.timed() {
            format!("{}+{}", self.base_s, self.increment_s)
        } else {
            "-".into()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Ply {
    mv: Move,
    uci: String,
    san: String,
    fen: String,
    color: Color,
    clock_ms: Option<u64>,
    premove: bool,
}

pub struct Chess {
    options: ChessOptions,
    white: usize,
    start: Position,
    position: Position,
    plies: Vec<Ply>,
    keys: Vec<String>,
    clock: Option<Clock>,
    first_move: Countdown,
    premoves: [Vec<Uci>; 2],
    draw_offer: Option<Color>,
    offer_marks: [Option<usize>; 2],
    takeback: Option<Color>,
    takeback_marks: [Option<usize>; 2],
    over: bool,
    termination: Option<Outcome>,
}

impl Chess {
    fn with_position(options: &ChessOptions, white: usize, start: Position, now: Instant) -> Self {
        let clock = options.timed().then(|| {
            Clock::new(
                Duration::from_secs(u64::from(options.base_s)),
                Duration::from_secs(u64::from(options.increment_s)),
            )
        });
        Self {
            options: *options,
            white,
            keys: vec![start.repetition_key()],
            position: start.clone(),
            start,
            plies: Vec::new(),
            clock,
            first_move: Countdown::arm(options.first_move_window(), now),
            premoves: [Vec::new(), Vec::new()],
            draw_offer: None,
            offer_marks: [None, None],
            takeback: None,
            takeback_marks: [None, None],
            over: false,
            termination: None,
        }
    }

    fn color_of(&self, seat: usize) -> Color {
        if seat == self.white {
            Color::White
        } else {
            Color::Black
        }
    }

    fn seat_of(&self, color: Color) -> usize {
        match color {
            Color::White => self.white,
            Color::Black => 1 - self.white,
        }
    }

    fn moves_by(&self, color: Color) -> usize {
        self.plies.iter().filter(|ply| ply.color == color).count()
    }

    fn repetitions(&self) -> usize {
        let Some(current) = self.keys.last() else {
            return 0;
        };
        self.keys.iter().filter(|key| *key == current).count()
    }

    fn claimable(&self) -> Option<&'static str> {
        if self.over || self.options.auto_draw {
            return None;
        }
        if self.repetitions() >= 3 {
            return Some("repetition");
        }
        (self.position.halfmove() >= 100).then_some("fifty_moves")
    }

    fn status(&self) -> Option<Outcome> {
        let mover = self.position.turn();
        if self.position.legal_moves().is_empty() {
            return Some(if self.position.in_check() {
                Outcome::win(self.seat_of(mover.other()), "checkmate")
            } else {
                Outcome::draw("stalemate")
            });
        }
        if self.position.insufficient_material() {
            return Some(Outcome::draw("insufficient_material"));
        }
        let repeated = self.repetitions();
        let halfmove = self.position.halfmove();
        if self.options.auto_draw {
            if repeated >= 3 {
                return Some(Outcome::draw("repetition"));
            }
            if halfmove >= 100 {
                return Some(Outcome::draw("fifty_moves"));
            }
        } else {
            if repeated >= 5 {
                return Some(Outcome::draw("fivefold_repetition"));
            }
            if halfmove >= 150 {
                return Some(Outcome::draw("seventy_five_moves"));
            }
        }
        None
    }

    fn flag_outcome(&self, flagged: Color) -> Outcome {
        let winner = flagged.other();
        if self.position.mates_on_time(winner) {
            Outcome::win(self.seat_of(winner), "timeout")
        } else {
            Outcome::draw("timeout_vs_insufficient")
        }
    }

    fn expired(&self, now: Instant) -> Option<Outcome> {
        if self.over {
            return None;
        }
        if let Some(side) = self.clock.as_ref().and_then(|clock| clock.flagged(now)) {
            let flagged = if side == 0 {
                Color::White
            } else {
                Color::Black
            };
            return Some(self.flag_outcome(flagged));
        }
        self.first_move
            .expired(now)
            .then(|| Outcome::aborted("first_move_timeout", self.seat_of(self.position.turn())))
    }

    fn play(&mut self, mv: Move, premove: bool, now: Instant) -> Step {
        let color = self.position.turn();
        let index = self.plies.len();
        let mut clock_ms = None;
        if let Some(clock) = self.clock.as_mut() {
            let cost = if premove {
                PREMOVE_COST
            } else {
                Duration::ZERO
            };
            if !clock.press(color.index(), now, cost) {
                return Step::Over(self.flag_outcome(color));
            }
            if index == 0 {
                clock.set_running(None, now);
            }
            clock_ms = Some(millis(clock.left(color.index(), now)));
        }
        self.first_move = if index == 0 {
            Countdown::arm(self.options.first_move_window(), now)
        } else {
            Countdown::idle()
        };
        let san = notation::san(&self.position, mv);
        self.position.apply(mv);
        self.keys.push(self.position.repetition_key());
        self.plies.push(Ply {
            mv,
            uci: mv.uci(),
            san,
            fen: self.position.fen(),
            color,
            clock_ms,
            premove,
        });
        if self.draw_offer == Some(color.other()) {
            self.draw_offer = None;
        }
        self.takeback = None;
        if let Some(outcome) = self.status() {
            return Step::Over(outcome);
        }
        let next = self.position.turn();
        let queue = &mut self.premoves[next.index()];
        if !queue.is_empty() {
            let queued = queue.remove(0);
            match self.position.find(queued) {
                Some(found) => return self.play(found, true, now),
                None => self.premoves[next.index()].clear(),
            }
        }
        Step::Public
    }

    fn rebuild(&mut self) {
        let mut position = self.start.clone();
        let mut keys = vec![position.repetition_key()];
        for ply in &self.plies {
            position.apply(ply.mv);
            keys.push(position.repetition_key());
        }
        self.position = position;
        self.keys = keys;
    }

    fn undo(&mut self, requester: Color, now: Instant) {
        let count = match self.plies.last() {
            Some(last) if last.color == requester => 1,
            _ => 2,
        };
        let keep = self.plies.len().saturating_sub(count);
        self.plies.truncate(keep);
        self.rebuild();
        self.premoves = [Vec::new(), Vec::new()];
        self.draw_offer = None;
        self.takeback = None;
        self.offer_marks = [None, None];
        self.takeback_marks = [None, None];
        let turn = self.position.turn();
        if let Some(clock) = self.clock.as_mut() {
            let running = (self.plies.len() >= 2).then_some(turn.index());
            clock.set_running(running, now);
        }
        self.first_move = if self.plies.len() < 2 {
            Countdown::arm(self.options.first_move_window(), now)
        } else {
            Countdown::idle()
        };
    }

    fn can_offer(&self, color: Color) -> bool {
        !self.over
            && self.draw_offer != Some(color)
            && self.offer_marks[color.index()] != Some(self.moves_by(color.other()))
    }

    fn can_take_back(&self, color: Color) -> bool {
        !self.over
            && self.options.takeback
            && self.takeback.is_none()
            && self.moves_by(color) > 0
            && self.takeback_marks[color.index()] != Some(self.plies.len())
    }

    fn abortable(&self, color: Color) -> bool {
        !self.over && self.plies.len() < 2 && self.moves_by(color) == 0
    }

    fn move_or_queue(
        &mut self,
        seat: usize,
        action: &Value,
        queue: bool,
        now: Instant,
    ) -> Result<Step, GameError> {
        let color = self.color_of(seat);
        let uci = action
            .get("uci")
            .and_then(Value::as_str)
            .and_then(Uci::parse)
            .ok_or(GameError::Malformed)?;
        if self.position.turn() == color {
            let mv = self.position.find(uci).ok_or(GameError::IllegalMove)?;
            return Ok(self.play(mv, false, now));
        }
        if !queue {
            return Err(GameError::NotYourTurn);
        }
        let premoves = &mut self.premoves[color.index()];
        if premoves.len() >= PREMOVES_MAX {
            return Err(GameError::TooManyPremoves);
        }
        premoves.push(uci);
        Ok(Step::Private(seat))
    }

    fn color_name(color: Option<Color>) -> Value {
        color.map_or(Value::Null, |color| Value::from(color.name()))
    }

    fn ply_json(ply: &Ply) -> Value {
        json!({
            "uci": ply.uci,
            "san": ply.san,
            "fen": ply.fen,
            "color": ply.color.name(),
            "clock_ms": ply.clock_ms,
            "premove": ply.premove,
        })
    }

    pub fn pgn_moves(&self) -> Vec<notation::PgnMove> {
        self.plies
            .iter()
            .map(|ply| notation::PgnMove {
                san: ply.san.clone(),
                clock_ms: ply.clock_ms,
            })
            .collect()
    }
}

fn winner_text(reason: &str) -> &'static str {
    match reason {
        "checkmate" => "by checkmate",
        "resignation" => "by resignation",
        "timeout" => "on time",
        _ => "by abandonment",
    }
}

fn draw_text(reason: &str) -> &'static str {
    match reason {
        "stalemate" => "Game drawn by stalemate",
        "agreement" => "Game drawn by agreement",
        "repetition" => "Game drawn by repetition",
        "fivefold_repetition" => "Game drawn by fivefold repetition",
        "fifty_moves" => "Game drawn by 50-move rule",
        "seventy_five_moves" => "Game drawn by 75-move rule",
        "insufficient_material" => "Game drawn by insufficient material",
        _ => "Game drawn by timeout vs insufficient material",
    }
}

pub fn pgn_date(wall_ms: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp(wall_ms.div_euclid(1000)).map_or_else(
        |_| "????.??.??".into(),
        |moment| {
            format!(
                "{:04}.{:02}.{:02}",
                moment.year(),
                u8::from(moment.month()),
                moment.day()
            )
        },
    )
}

fn seat_index(value: &Value) -> Option<usize> {
    value
        .as_u64()
        .and_then(|seat| usize::try_from(seat).ok())
        .filter(|seat| *seat < 2)
}

pub struct PgnParts {
    pub headers: notation::PgnHeaders,
    pub moves: Vec<notation::PgnMove>,
    pub first_fullmove: u32,
    pub black_first: bool,
    pub white_seat: usize,
    pub winner_seat: Option<usize>,
    pub termination: Option<String>,
}

pub fn export(summary: &Value, names: &[String; 2]) -> Option<String> {
    let parts = pgn_parts(summary, names)?;
    Some(notation::pgn(
        &parts.headers,
        &parts.moves,
        parts.first_fullmove,
        parts.black_first,
    ))
}

pub fn pgn_parts(summary: &Value, names: &[String; 2]) -> Option<PgnParts> {
    let record = summary.get("record")?;
    let white_seat = seat_index(record.get("white")?)?;
    let termination = record.get("termination").and_then(Value::as_str);
    let winner = record.get("winner").and_then(seat_index);
    let aborted = matches!(termination, Some("aborted" | "first_move_timeout"));
    let result = match (termination, winner) {
        (None, _) => "*",
        _ if aborted => "*",
        (Some(_), Some(seat)) if seat == white_seat => "1-0",
        (Some(_), Some(_)) => "0-1",
        (Some(_), None) => "1/2-1/2",
    };
    let ending = match (termination, winner) {
        (None, _) => "unterminated".to_string(),
        _ if aborted => "Game aborted".to_string(),
        (Some(reason), Some(seat)) => format!("{} won {}", names[seat], winner_text(reason)),
        (Some(reason), None) => draw_text(reason).to_string(),
    };
    let sans: Vec<String> = serde_json::from_value(record.get("sans")?.clone()).ok()?;
    let clocks: Vec<Option<u64>> = record
        .get("clocks")
        .and_then(|clocks| serde_json::from_value(clocks.clone()).ok())
        .unwrap_or_default();
    let moves: Vec<notation::PgnMove> = sans
        .into_iter()
        .enumerate()
        .map(|(index, san)| notation::PgnMove {
            san,
            clock_ms: clocks.get(index).copied().flatten(),
        })
        .collect();
    let headers = notation::PgnHeaders {
        event: "Partie amicale rcord".into(),
        site: "rcord".into(),
        date: pgn_date(summary.get("ended_at").and_then(Value::as_i64).unwrap_or(0)),
        round: summary
            .get("board")
            .and_then(Value::as_u64)
            .filter(|board| *board > 0)
            .map_or_else(|| "1".into(), |board| board.to_string()),
        white: names[white_seat].clone(),
        black: names[1 - white_seat].clone(),
        result: result.into(),
        time_control: record
            .get("time_control")
            .and_then(Value::as_str)
            .unwrap_or("-")
            .into(),
        termination: ending,
        start_fen: record
            .get("start_fen")
            .and_then(Value::as_str)
            .map(str::to_string),
    };
    let first_fullmove = record
        .get("first_fullmove")
        .and_then(Value::as_u64)
        .and_then(|fullmove| u32::try_from(fullmove).ok())
        .unwrap_or(1);
    let black_first = record
        .get("black_first")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Some(PgnParts {
        headers,
        moves,
        first_fullmove,
        black_first,
        white_seat,
        winner_seat: winner,
        termination: termination.map(str::to_string),
    })
}

impl Rules for Chess {
    type Options = ChessOptions;
    const KIND: &'static str = "chess";

    fn valid(options: &Self::Options) -> bool {
        if options.base_s == 0 {
            return options.increment_s == 0;
        }
        (BASE_MIN_S..=BASE_MAX_S).contains(&options.base_s)
            && options.increment_s <= INCREMENT_MAX_S
    }

    fn begin(options: &Self::Options, starter: usize, now: Instant) -> Self {
        Self::with_position(options, starter, Position::start(), now)
    }

    fn act(
        &mut self,
        seat: usize,
        kind: &str,
        action: &Value,
        now: Instant,
    ) -> Result<Step, GameError> {
        if self.over {
            return Err(GameError::WrongPhase);
        }
        if let Some(outcome) = self.expired(now) {
            return Ok(Step::Over(outcome));
        }
        let color = self.color_of(seat);
        let other = color.other();
        match kind {
            "move" => self.move_or_queue(seat, action, false, now),
            "premove" => self.move_or_queue(seat, action, true, now),
            "premove_cancel" => {
                self.premoves[color.index()].clear();
                Ok(Step::Private(seat))
            }
            "draw_offer" => {
                if self.draw_offer == Some(other) {
                    return Ok(Step::Over(Outcome::draw("agreement")));
                }
                if !self.can_offer(color) {
                    return Err(GameError::AlreadyAsked);
                }
                self.draw_offer = Some(color);
                self.offer_marks[color.index()] = Some(self.moves_by(other));
                Ok(Step::Public)
            }
            "draw_accept" => {
                if self.draw_offer != Some(other) {
                    return Err(GameError::NothingPending);
                }
                Ok(Step::Over(Outcome::draw("agreement")))
            }
            "draw_decline" => {
                if self.draw_offer != Some(other) {
                    return Err(GameError::NothingPending);
                }
                self.draw_offer = None;
                Ok(Step::Public)
            }
            "draw_claim" => {
                if self.position.turn() != color {
                    return Err(GameError::NotYourTurn);
                }
                let reason = self.claimable().ok_or(GameError::NoClaim)?;
                Ok(Step::Over(Outcome::draw(reason)))
            }
            "takeback" => {
                if !self.options.takeback {
                    return Err(GameError::Disabled);
                }
                if self.moves_by(color) == 0 {
                    return Err(GameError::NothingPending);
                }
                if !self.can_take_back(color) {
                    return Err(GameError::AlreadyAsked);
                }
                self.takeback = Some(color);
                self.takeback_marks[color.index()] = Some(self.plies.len());
                Ok(Step::Public)
            }
            "takeback_accept" => {
                if self.takeback != Some(other) {
                    return Err(GameError::NothingPending);
                }
                self.undo(other, now);
                Ok(Step::Public)
            }
            "takeback_decline" => {
                if self.takeback != Some(other) {
                    return Err(GameError::NothingPending);
                }
                self.takeback = None;
                Ok(Step::Public)
            }
            "abort" => {
                if !self.abortable(color) {
                    return Err(GameError::WrongPhase);
                }
                Ok(Step::Over(Outcome::aborted("aborted", seat)))
            }
            _ => Err(GameError::Malformed),
        }
    }

    fn tick(&mut self, now: Instant) -> Step {
        self.expired(now).map_or(Step::Unchanged, Step::Over)
    }

    fn conclude(&mut self, outcome: Outcome, now: Instant) {
        self.over = true;
        if let Some(clock) = self.clock.as_mut() {
            clock.stop(now);
        }
        self.first_move.disarm();
        self.premoves = [Vec::new(), Vec::new()];
        self.draw_offer = None;
        self.takeback = None;
        self.termination = Some(outcome);
    }

    fn view(&self, viewer: Option<usize>, now: Instant) -> Value {
        let turn = self.position.turn();
        let viewer_color = viewer.map(|seat| self.color_of(seat));
        let playing = !self.over;
        let legal: Vec<String> = if playing && viewer_color == Some(turn) {
            self.position.legal_moves().iter().map(Move::uci).collect()
        } else {
            Vec::new()
        };
        let premoves: Vec<String> = viewer_color
            .map(|color| {
                self.premoves[color.index()]
                    .iter()
                    .map(|uci| {
                        let mut text = square_name(uci.from);
                        text.push_str(&square_name(uci.to));
                        if let Some(kind) = uci.promotion {
                            text.push(kind.letter().to_ascii_lowercase());
                        }
                        text
                    })
                    .collect()
            })
            .unwrap_or_default();
        let clock = self.clock.as_ref().map(|clock| {
            let view = clock.view(now);
            json!({
                "white_ms": view.remaining_ms[0],
                "black_ms": view.remaining_ms[1],
                "increment_ms": view.increment_ms,
                "running": view.running.map(|side| if side == 0 { "white" } else { "black" }),
            })
        });
        let check = self
            .position
            .in_check()
            .then(|| square_name(self.position.king(turn)));
        let last = self
            .plies
            .last()
            .map(|ply| json!({ "from": square_name(ply.mv.from), "to": square_name(ply.mv.to) }));
        json!({
            "fen": self.position.fen(),
            "start_fen": self.start.fen(),
            "turn": turn.name(),
            "white": self.white,
            "check": check,
            "last": last,
            "legal": legal,
            "clock": clock,
            "first_move_ms": if playing { self.first_move.left_ms(now) } else { None },
            "draw_offer": Self::color_name(self.draw_offer),
            "takeback": Self::color_name(self.takeback),
            "takeback_enabled": self.options.takeback,
            "claim": self.claimable(),
            "premoves": premoves,
            "can_offer_draw": viewer_color.is_some_and(|color| self.can_offer(color) && self.draw_offer != Some(color.other())),
            "can_take_back": viewer_color.is_some_and(|color| self.can_take_back(color)),
            "abortable": viewer_color.is_some_and(|color| self.abortable(color)),
            "over": self.over,
            "termination": self.termination.map(|outcome| outcome.reason),
            "plies": self.plies.len(),
        })
    }

    fn journal_len(&self) -> usize {
        self.plies.len()
    }

    fn journal(&self, from: usize) -> Vec<Value> {
        self.plies.iter().skip(from).map(Self::ply_json).collect()
    }

    fn moves(&self) -> usize {
        self.plies.len().div_ceil(2)
    }

    fn record(&self) -> Value {
        let standard = self.start == Position::start();
        json!({
            "time_control": self.options.time_control(),
            "start_fen": if standard { None } else { Some(self.start.fen()) },
            "first_fullmove": self.start.fullmove(),
            "black_first": self.start.turn() == Color::Black,
            "white": self.white,
            "sans": self.plies.iter().map(|ply| ply.san.clone()).collect::<Vec<_>>(),
            "clocks": self.plies.iter().map(|ply| ply.clock_ms).collect::<Vec<_>>(),
            "termination": self.termination.map(|outcome| outcome.reason),
            "winner": self.termination.and_then(|outcome| outcome.winner),
            "fen": self.position.fen(),
        })
    }

    fn bot_levels(engines: &Engines) -> Vec<LevelInfo> {
        ChessBot::levels(engines)
    }

    fn bot_job(&self, seat: usize, level: &str, now: Instant) -> Option<BotJob> {
        if self.over {
            return None;
        }
        let bot = ChessBot::parse(level)?;
        let color = self.color_of(seat);
        if self.draw_offer == Some(color.other()) {
            return Some(BotJob::ChessDraw {
                fen: self.position.fen(),
                bot,
                color,
            });
        }
        if self.position.turn() != color {
            return None;
        }
        let budget = self.clock.as_ref().map_or(BOT_THINK_MAX, |clock| {
            (clock.left(color.index(), now) / BOT_CLOCK_SHARE).clamp(BOT_THINK_MIN, BOT_THINK_MAX)
        });
        Some(BotJob::ChessMove {
            fen: self.position.fen(),
            bot,
            budget,
        })
    }

    fn bot_auto(&mut self, seat: usize, now: Instant) -> Option<Step> {
        let human = self.color_of(seat).other();
        if self.over || self.takeback != Some(human) {
            return None;
        }
        self.undo(human, now);
        Some(Step::Public)
    }

    fn bot_apply(
        &mut self,
        seat: usize,
        answer: &BotAnswer,
        now: Instant,
    ) -> Result<Step, GameError> {
        match answer {
            BotAnswer::Move(uci) => self.act(seat, "move", &json!({ "uci": uci }), now),
            BotAnswer::Draw(true) => self.act(seat, "draw_accept", &Value::Null, now),
            BotAnswer::Draw(false) => self.act(seat, "draw_decline", &Value::Null, now),
            BotAnswer::Column(_) | BotAnswer::Poker(_) | BotAnswer::Failed => {
                Err(GameError::Malformed)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::duel::Duel;
    use crate::activities::games::{GameEffect, GameEngine, Member, Table};
    use rcord_proto::activity::ActivityPhase;
    use rcord_proto::ids::UserId;

    const ALICE: UserId = UserId::from_u64(1);
    const BOB: UserId = UserId::from_u64(2);
    const CAROL: UserId = UserId::from_u64(3);
    const SECOND: Duration = Duration::from_secs(1);

    fn untimed() -> ChessOptions {
        ChessOptions {
            base_s: 0,
            ..ChessOptions::default()
        }
    }

    fn game(options: ChessOptions, now: Instant) -> Chess {
        Chess::begin(&options, 0, now)
    }

    fn from_fen(options: ChessOptions, fen: &str, now: Instant) -> Chess {
        Chess::with_position(&options, 0, Position::from_fen(fen).expect("fen"), now)
    }

    fn mv(chess: &mut Chess, uci: &str, now: Instant) -> Step {
        let seat = chess.seat_of(chess.position.turn());
        chess
            .act(seat, "move", &json!({ "uci": uci }), now)
            .unwrap_or_else(|error| panic!("{uci}: {error:?}"))
    }

    fn line(chess: &mut Chess, moves: &[&str], now: Instant) -> Step {
        let mut last = Step::Unchanged;
        for uci in moves {
            last = mv(chess, uci, now);
        }
        last
    }

    fn table(now: Instant) -> Table {
        Table {
            host_id: ALICE,
            members: vec![
                Member {
                    user_id: ALICE,
                    player: true,
                    connected: true,
                },
                Member {
                    user_id: BOB,
                    player: true,
                    connected: true,
                },
                Member {
                    user_id: CAROL,
                    player: false,
                    connected: true,
                },
            ],
            now,
            wall_ms: 1_796_569_000_000,
            coin: false,
        }
    }

    #[test]
    fn the_scholars_mate_ends_with_checkmate_san_and_a_pgn() {
        let start = Instant::now();
        let mut duel = Duel::<Chess>::new(
            &json!({ "opening": "host", "rules": { "base_s": 300, "increment_s": 2 } }),
            Engines::default(),
        );
        let at = table(start);
        duel.apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        let moves = [
            (ALICE, "e2e4"),
            (BOB, "e7e5"),
            (ALICE, "f1c4"),
            (BOB, "b8c6"),
            (ALICE, "d1h5"),
            (BOB, "g8f6"),
        ];
        for (user, uci) in moves {
            duel.apply(user, &json!({ "type": "move", "uci": uci }), &at)
                .expect(uci);
        }
        assert_eq!(
            duel.apply(BOB, &json!({ "type": "move", "uci": "a7a6" }), &at),
            Err(GameError::NotYourTurn)
        );
        assert_eq!(
            duel.apply(ALICE, &json!({ "type": "move", "uci": "h5h8" }), &at),
            Err(GameError::IllegalMove)
        );
        assert_eq!(
            duel.apply(ALICE, &json!({ "type": "move", "uci": "zz" }), &at),
            Err(GameError::Malformed)
        );
        let mate = duel
            .apply(ALICE, &json!({ "type": "move", "uci": "h5f7" }), &at)
            .expect("mate");
        assert!(mate.contains(&GameEffect::Phase(ActivityPhase::Finished)));
        let summary = mate
            .iter()
            .find_map(|effect| match effect {
                GameEffect::Concluded(ending) => Some(ending.summary.clone()),
                _ => None,
            })
            .expect("summary");
        assert_eq!(summary["winner"], json!(ALICE));
        assert_eq!(summary["reason"], "checkmate");
        assert_eq!(summary["moves"], 4);
        let sans: Vec<String> =
            serde_json::from_value(summary["record"]["sans"].clone()).expect("sans");
        assert_eq!(sans, ["e4", "e5", "Bc4", "Nc6", "Qh5", "Nf6", "Qxf7#"]);
        assert_eq!(summary["record"]["time_control"], "300+2");
        let view = duel.state_for(CAROL, 0, &at);
        assert_eq!(view["board"]["termination"], "checkmate");
        assert_eq!(view["journal"]["entries"].as_array().map(Vec::len), Some(7));
        assert_eq!(view["journal"]["entries"][6]["san"], "Qxf7#");
        assert_eq!(
            view["board"]["fen"],
            "r1bqkb1r/pppp1Qpp/2n2n2/4p3/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 0 4"
        );
        let delta = duel.state_for(BOB, 5, &at);
        assert_eq!(delta["journal"]["from"], 5);
        assert_eq!(
            delta["journal"]["entries"].as_array().map(Vec::len),
            Some(2)
        );
        let headers = notation::PgnHeaders {
            event: "Partie rcord".into(),
            site: "rcord".into(),
            date: "2026.12.06".into(),
            round: "1".into(),
            white: "alice".into(),
            black: "bob".into(),
            result: "1-0".into(),
            time_control: "300+2".into(),
            termination: "alice won by checkmate".into(),
            start_fen: None,
        };
        let moves: Vec<notation::PgnMove> = sans
            .iter()
            .map(|san| notation::PgnMove {
                san: san.clone(),
                clock_ms: None,
            })
            .collect();
        assert!(notation::pgn(&headers, &moves, 1, false)
            .ends_with("1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7# 1-0\n"));
        let exported = export(&summary, &["alice".into(), "bob".into()]).expect("pgn");
        for header in [
            "[Event \"Partie amicale rcord\"]",
            "[Date \"2026.12.06\"]",
            "[Round \"1\"]",
            "[White \"alice\"]",
            "[Black \"bob\"]",
            "[Result \"1-0\"]",
            "[TimeControl \"300+2\"]",
            "[Termination \"alice won by checkmate\"]",
        ] {
            assert!(exported.contains(header), "{header} in {exported}");
        }
        assert!(
            exported.contains("1. e4 {[%clk 0:05:00.0]} e5 {[%clk 0:05:00.0]}"),
            "{exported}"
        );
        let flat = exported.replace('\n', " ");
        assert!(
            flat.contains("4. Qxf7# {[%clk 0:05:06.0]} 1-0"),
            "{exported}"
        );
        let ongoing = json!({
            "board": 2,
            "ended_at": 0,
            "record": { "white": 1, "sans": ["d4"], "clocks": [null], "termination": null, "time_control": "-" }
        });
        let partial = export(&ongoing, &["alice".into(), "bob".into()]).expect("ongoing");
        assert!(partial.contains("[White \"bob\"]") && partial.contains("[Result \"*\"]"));
        assert!(partial.contains("[Round \"2\"]"));
        assert!(partial.contains("[Termination \"unterminated\"]"));
        assert!(partial.ends_with("1. d4 *\n"), "{partial}");
        assert_eq!(pgn_date(1_796_569_000_000), "2026.12.06");
    }

    #[test]
    fn stalemate_and_insufficient_material_end_in_a_draw() {
        let now = Instant::now();
        let mut stale = from_fen(untimed(), "7k/8/6Q1/8/8/8/8/K7 w - - 0 1", now);
        assert_eq!(
            mv(&mut stale, "g6f7", now),
            Step::Over(Outcome::draw("stalemate"))
        );
        let mut bare = from_fen(untimed(), "7k/8/8/8/8/8/6r1/K5B1 w - - 0 1", now);
        assert_eq!(
            mv(&mut bare, "g1h2", now),
            Step::Public,
            "a bishop against a rook is not yet a draw"
        );
        let mut taken = from_fen(untimed(), "7k/8/8/8/8/8/6r1/K6B w - - 0 1", now);
        assert_eq!(
            mv(&mut taken, "h1g2", now),
            Step::Over(Outcome::draw("insufficient_material"))
        );
    }

    #[test]
    fn threefold_repetition_is_automatic_or_claimed_and_fivefold_always_ends() {
        let now = Instant::now();
        let shuffle = ["g1f3", "g8f6", "f3g1", "f6g8", "g1f3", "g8f6", "f3g1"];
        let mut automatic = game(untimed(), now);
        assert_eq!(line(&mut automatic, &shuffle, now), Step::Public);
        assert_eq!(
            mv(&mut automatic, "f6g8", now),
            Step::Over(Outcome::draw("repetition"))
        );

        let fide = ChessOptions {
            auto_draw: false,
            ..untimed()
        };
        let mut claimed = game(fide, now);
        line(&mut claimed, &shuffle, now);
        assert_eq!(claimed.claimable(), None);
        assert_eq!(
            claimed.act(1, "draw_claim", &json!({}), now),
            Err(GameError::NoClaim)
        );
        assert_eq!(mv(&mut claimed, "f6g8", now), Step::Public);
        assert_eq!(claimed.claimable(), Some("repetition"));
        assert_eq!(
            claimed.act(1, "draw_claim", &json!({}), now),
            Err(GameError::NotYourTurn)
        );
        assert_eq!(
            claimed.act(0, "draw_claim", &json!({}), now),
            Ok(Step::Over(Outcome::draw("repetition")))
        );

        let mut fivefold = game(fide, now);
        line(&mut fivefold, &shuffle, now);
        line(
            &mut fivefold,
            &[
                "f6g8", "g1f3", "g8f6", "f3g1", "f6g8", "g1f3", "g8f6", "f3g1",
            ],
            now,
        );
        assert_eq!(
            mv(&mut fivefold, "f6g8", now),
            Step::Over(Outcome::draw("fivefold_repetition"))
        );
    }

    #[test]
    fn the_fifty_and_seventy_five_move_rules_count_half_moves() {
        let now = Instant::now();
        let mut automatic = from_fen(untimed(), "7k/8/8/8/8/8/R7/K7 w - - 99 80", now);
        assert_eq!(
            mv(&mut automatic, "a2b2", now),
            Step::Over(Outcome::draw("fifty_moves"))
        );
        let mut reset = from_fen(untimed(), "7k/8/8/8/8/8/R6p/K7 w - - 99 80", now);
        assert_eq!(
            mv(&mut reset, "a2h2", now),
            Step::Public,
            "a capture resets the count"
        );
        assert_eq!(reset.position.halfmove(), 0);
        let fide = ChessOptions {
            auto_draw: false,
            ..untimed()
        };
        let mut claim = from_fen(fide, "7k/8/8/8/8/8/R7/K7 w - - 99 80", now);
        assert_eq!(mv(&mut claim, "a2b2", now), Step::Public);
        assert_eq!(claim.claimable(), Some("fifty_moves"));
        let mut hard = from_fen(fide, "7k/8/8/8/8/8/R7/K7 w - - 149 80", now);
        assert_eq!(
            mv(&mut hard, "a2b2", now),
            Step::Over(Outcome::draw("seventy_five_moves"))
        );
        let mut mate_first = from_fen(untimed(), "7k/8/6K1/8/8/8/8/R7 w - - 99 80", now);
        assert_eq!(
            mv(&mut mate_first, "a1a8", now),
            Step::Over(Outcome::win(0, "checkmate")),
            "checkmate on the hundredth half-move wins"
        );
    }

    #[test]
    fn the_clock_starts_after_both_first_moves_adds_the_increment_and_flags() {
        let start = Instant::now();
        let options = ChessOptions {
            base_s: 60,
            increment_s: 1,
            ..ChessOptions::default()
        };
        assert_eq!(options.first_move_window(), Some(SECOND * 15));
        let mut chess = game(options, start);
        assert_eq!(chess.view(Some(0), start)["first_move_ms"], 15_000);
        mv(&mut chess, "e2e4", start + SECOND * 5);
        let after_white = chess.view(None, start + SECOND * 9);
        assert_eq!(
            after_white["clock"]["white_ms"], 60_000,
            "no time is spent on the first move"
        );
        assert_eq!(after_white["clock"]["running"], Value::Null);
        assert_eq!(
            after_white["first_move_ms"], 11_000,
            "black gets a fresh window"
        );
        mv(&mut chess, "e7e5", start + SECOND * 10);
        let running = chess.view(None, start + SECOND * 13);
        assert_eq!(running["clock"]["running"], "white");
        assert_eq!(running["clock"]["white_ms"], 57_000);
        assert_eq!(running["first_move_ms"], Value::Null);
        mv(&mut chess, "g1f3", start + SECOND * 14);
        assert_eq!(
            chess.view(None, start + SECOND * 14)["clock"]["white_ms"],
            57_000
        );
        assert_eq!(chess.journal(2)[0]["clock_ms"], 57_000);
        assert_eq!(chess.tick(start + SECOND * 73), Step::Unchanged);
        assert_eq!(
            chess.tick(start + SECOND * 74),
            Step::Over(Outcome::win(0, "timeout"))
        );

        let mut bare = from_fen(options, "7k/8/8/8/8/8/1n6/K3R3 w - - 0 40", start);
        mv(&mut bare, "a1a2", start);
        mv(&mut bare, "h8h7", start);
        assert_eq!(
            bare.tick(start + SECOND * 61),
            Step::Over(Outcome::draw("timeout_vs_insufficient")),
            "a lone knight cannot win on time"
        );
        let mut late = from_fen(options, "7k/8/8/8/8/5q2/8/K7 w - - 0 40", start);
        mv(&mut late, "a1b1", start);
        mv(&mut late, "h8h7", start);
        assert_eq!(
            late.act(0, "move", &json!({ "uci": "b1a1" }), start + SECOND * 61),
            Ok(Step::Over(Outcome::win(1, "timeout"))),
            "a move after the flag is not played"
        );
    }

    #[test]
    fn a_missed_first_move_aborts_and_abort_is_refused_once_both_moved() {
        let start = Instant::now();
        let blitz = ChessOptions {
            base_s: 180,
            increment_s: 2,
            ..ChessOptions::default()
        };
        assert_eq!(blitz.first_move_window(), Some(SECOND * 20));
        assert_eq!(
            ChessOptions {
                base_s: 60,
                increment_s: 0,
                ..blitz
            }
            .first_move_window(),
            Some(SECOND * 15)
        );
        assert_eq!(
            ChessOptions {
                base_s: 600,
                increment_s: 0,
                ..blitz
            }
            .first_move_window(),
            Some(SECOND * 60)
        );
        assert_eq!(untimed().first_move_window(), None);
        let mut idle = game(blitz, start);
        assert_eq!(
            idle.tick(start + SECOND * 20),
            Step::Over(Outcome::aborted("first_move_timeout", 0))
        );
        let mut early = game(blitz, start);
        assert_eq!(
            early.act(1, "abort", &json!({}), start),
            Ok(Step::Over(Outcome::aborted("aborted", 1)))
        );
        let mut late = game(blitz, start);
        line(&mut late, &["e2e4", "e7e5"], start);
        assert_eq!(
            late.act(0, "abort", &json!({}), start),
            Err(GameError::WrongPhase)
        );
        assert!(!Chess::valid(&ChessOptions {
            base_s: 10,
            ..blitz
        }));
        assert!(!Chess::valid(&ChessOptions {
            increment_s: 61,
            ..blitz
        }));
        assert!(!Chess::valid(&ChessOptions {
            base_s: 0,
            increment_s: 5,
            ..blitz
        }));
        assert!(Chess::valid(&ChessOptions {
            base_s: 10_800,
            increment_s: 60,
            ..blitz
        }));
        assert_eq!(untimed().time_control(), "-");
    }

    #[test]
    fn premoves_stay_private_and_run_on_the_opponent_move() {
        let start = Instant::now();
        let mut duel = Duel::<Chess>::new(
            &json!({ "opening": "host", "rules": { "base_s": 300 } }),
            Engines::default(),
        );
        let at = table(start);
        duel.apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        let queued = duel
            .apply(BOB, &json!({ "type": "premove", "uci": "e7e5" }), &at)
            .expect("premove");
        assert_eq!(queued, vec![GameEffect::Private(BOB)]);
        assert_eq!(
            duel.state_for(BOB, 0, &at)["board"]["premoves"],
            json!(["e7e5"])
        );
        for viewer in [ALICE, CAROL] {
            let seen = duel.state_for(viewer, 0, &at);
            assert_eq!(seen["board"]["premoves"], json!([]), "hidden from {viewer}");
            assert!(!seen.to_string().contains("e7e5"), "no trace for {viewer}");
        }
        let played = duel
            .apply(ALICE, &json!({ "type": "move", "uci": "e2e4" }), &at)
            .expect("e4");
        assert_eq!(played, vec![GameEffect::Public]);
        let view = duel.state_for(ALICE, 0, &at);
        assert_eq!(view["journal"]["entries"][1]["san"], "e5");
        assert_eq!(view["journal"]["entries"][1]["premove"], true);
        assert_eq!(view["board"]["turn"], "white");

        duel.apply(BOB, &json!({ "type": "premove", "uci": "d8h4" }), &at)
            .expect("queued");
        assert!(!duel.state_for(ALICE, 0, &at).to_string().contains("d8h4"));
        duel.apply(ALICE, &json!({ "type": "move", "uci": "g2g3" }), &at)
            .expect("g3");
        let view = duel.state_for(BOB, 0, &at);
        assert_eq!(view["board"]["premoves"], json!([]));
        assert_eq!(view["journal"]["entries"][3]["san"], "Qh4");
        assert_eq!(view["board"]["turn"], "white");
        assert_eq!(
            view["board"]["legal"],
            json!([]),
            "legal moves go to the mover only"
        );
        let mover = duel.state_for(ALICE, 0, &at);
        assert!(mover["board"]["legal"]
            .as_array()
            .is_some_and(|legal| !legal.is_empty()));
    }

    #[test]
    fn a_premove_made_illegal_is_dropped_and_the_queue_is_bounded() {
        let start = Instant::now();
        let mut chess = game(
            ChessOptions {
                base_s: 300,
                ..ChessOptions::default()
            },
            start,
        );
        mv(&mut chess, "e2e4", start);
        for uci in ["d2d4", "g1f3", "f1c4", "e1g1", "b1c3"] {
            assert_eq!(
                chess.act(0, "premove", &json!({ "uci": uci }), start),
                Ok(Step::Private(0))
            );
        }
        assert_eq!(
            chess.act(0, "premove", &json!({ "uci": "a2a3" }), start),
            Err(GameError::TooManyPremoves)
        );
        assert_eq!(
            chess.act(0, "premove_cancel", &json!({}), start),
            Ok(Step::Private(0))
        );
        assert!(chess.premoves[0].is_empty());
        chess
            .act(0, "premove", &json!({ "uci": "e4e5" }), start)
            .expect("queued");
        assert_eq!(mv(&mut chess, "e7e5", start), Step::Public);
        assert!(chess.premoves[0].is_empty(), "e4e5 is blocked now");
        assert_eq!(chess.position.turn(), Color::White);
        chess
            .act(0, "premove", &json!({ "uci": "g1f3" }), start)
            .expect("own turn");
        assert_eq!(
            chess.position.turn(),
            Color::Black,
            "a premove on one's own turn is a move"
        );
        assert_eq!(
            chess.act(1, "move", &json!({ "uci": "e2e4" }), start),
            Err(GameError::IllegalMove)
        );
    }

    #[test]
    fn a_premove_costs_a_tenth_of_a_second() {
        let start = Instant::now();
        let mut chess = game(
            ChessOptions {
                base_s: 60,
                ..ChessOptions::default()
            },
            start,
        );
        line(&mut chess, &["e2e4", "e7e5"], start);
        chess
            .act(1, "premove", &json!({ "uci": "g8f6" }), start)
            .expect("queued");
        mv(&mut chess, "g1f3", start + SECOND);
        let view = chess.view(Some(1), start + SECOND);
        assert_eq!(view["clock"]["black_ms"], 59_900);
        assert_eq!(view["clock"]["white_ms"], 59_000);
        assert_eq!(view["clock"]["running"], "white");
    }

    #[test]
    fn draw_offers_cannot_be_repeated_until_the_opponent_moves() {
        let now = Instant::now();
        let mut chess = game(untimed(), now);
        assert_eq!(
            chess.act(0, "draw_accept", &json!({}), now),
            Err(GameError::NothingPending)
        );
        assert_eq!(
            chess.act(0, "draw_offer", &json!({}), now),
            Ok(Step::Public)
        );
        assert_eq!(chess.view(Some(1), now)["draw_offer"], "white");
        assert_eq!(
            chess.act(0, "draw_offer", &json!({}), now),
            Err(GameError::AlreadyAsked)
        );
        assert_eq!(
            chess.act(1, "draw_decline", &json!({}), now),
            Ok(Step::Public)
        );
        assert_eq!(
            chess.act(0, "draw_offer", &json!({}), now),
            Err(GameError::AlreadyAsked)
        );
        assert_eq!(chess.view(Some(0), now)["can_offer_draw"], false);
        mv(&mut chess, "e2e4", now);
        assert_eq!(
            chess.act(0, "draw_offer", &json!({}), now),
            Err(GameError::AlreadyAsked)
        );
        mv(&mut chess, "e7e5", now);
        assert_eq!(chess.view(Some(0), now)["can_offer_draw"], true);
        assert_eq!(
            chess.act(0, "draw_offer", &json!({}), now),
            Ok(Step::Public)
        );
        mv(&mut chess, "g1f3", now);
        mv(&mut chess, "b8c6", now);
        assert_eq!(
            chess.view(None, now)["draw_offer"],
            Value::Null,
            "a reply declines the offer"
        );
        assert_eq!(
            chess.act(1, "draw_offer", &json!({}), now),
            Ok(Step::Public)
        );
        assert_eq!(
            chess.act(0, "draw_offer", &json!({}), now),
            Ok(Step::Over(Outcome::draw("agreement"))),
            "offering back accepts"
        );
    }

    #[test]
    fn a_takeback_needs_the_option_and_the_opponent_and_cannot_be_spammed() {
        let now = Instant::now();
        let mut strict = game(untimed(), now);
        mv(&mut strict, "e2e4", now);
        assert_eq!(
            strict.act(0, "takeback", &json!({}), now),
            Err(GameError::Disabled)
        );

        let friendly = ChessOptions {
            takeback: true,
            ..untimed()
        };
        let mut chess = game(friendly, now);
        assert_eq!(
            chess.act(0, "takeback", &json!({}), now),
            Err(GameError::NothingPending)
        );
        line(&mut chess, &["e2e4", "e7e5", "g1f3"], now);
        assert_eq!(chess.act(0, "takeback", &json!({}), now), Ok(Step::Public));
        assert_eq!(
            chess.act(0, "takeback", &json!({}), now),
            Err(GameError::AlreadyAsked)
        );
        assert_eq!(
            chess.act(1, "takeback_decline", &json!({}), now),
            Ok(Step::Public)
        );
        assert_eq!(
            chess.act(0, "takeback", &json!({}), now),
            Err(GameError::AlreadyAsked)
        );
        mv(&mut chess, "b8c6", now);
        assert_eq!(chess.act(0, "takeback", &json!({}), now), Ok(Step::Public));
        assert_eq!(
            chess.act(0, "takeback_accept", &json!({}), now),
            Err(GameError::NothingPending)
        );
        assert_eq!(
            chess.act(1, "takeback_accept", &json!({}), now),
            Ok(Step::Public)
        );
        assert_eq!(chess.plies.len(), 2, "back to white's turn before Nf3");
        assert_eq!(chess.position, {
            let mut expected = Position::start();
            for uci in ["e2e4", "e7e5"] {
                expected.apply(expected.find(Uci::parse(uci).expect("uci")).expect("legal"));
            }
            expected
        });
        assert_eq!(chess.keys.len(), 3);
        mv(&mut chess, "g1f3", now);
        assert_eq!(chess.act(1, "takeback", &json!({}), now), Ok(Step::Public));
        assert_eq!(
            chess.act(0, "takeback_accept", &json!({}), now),
            Ok(Step::Public)
        );
        assert_eq!(chess.plies.len(), 1, "black's own move only");
        mv(&mut chess, "d7d5", now);
        mv(&mut chess, "d2d4", now);
        assert_eq!(
            chess.act(1, "takeback", &json!({}), now),
            Ok(Step::Public),
            "an accepted takeback leaves no stale mark"
        );
    }

    #[test]
    fn an_abort_after_a_finished_round_loses_that_round() {
        let start = Instant::now();
        let mut duel = Duel::<Chess>::new(
            &json!({
                "series": "bo3",
                "opening": "host",
                "rules": { "base_s": 60 }
            }),
            Engines::default(),
        );
        let at = table(start);
        duel.apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        duel.apply(BOB, &json!({ "type": "abort" }), &at)
            .expect("abort");
        let view = duel.state_for(ALICE, 0, &at);
        assert_eq!(
            view["phase"], "match_over",
            "an abort before any result ends the series"
        );
        assert_eq!(view["concluded"]["aborted"], true);
        duel.apply(ALICE, &json!({ "type": "lobby" }), &at)
            .expect("lobby");
        duel.apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("again");
        duel.apply(ALICE, &json!({ "type": "resign" }), &at)
            .expect("resign");
        let next = table(start + crate::activities::games::duel::NEXT_ROUND_DELAY);
        duel.tick(&next);
        assert_eq!(duel.state_for(ALICE, 0, &next)["board"]["white"], 1);
        let lost = duel.tick(&table(next.now + SECOND * 16));
        assert!(!lost
            .iter()
            .any(|effect| matches!(effect, GameEffect::Phase(_))));
        let view = duel.state_for(ALICE, 0, &next);
        assert_eq!(
            view["score"],
            json!([2, 2]),
            "white never moved: the round goes to black"
        );
        assert_eq!(view["rounds"][1]["reason"], "abandon");
        assert_eq!(view["phase"], "round_over");
    }
}
