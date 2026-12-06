use super::clock::millis;
use super::{GameEffect, GameEngine, Table};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rcord_proto::activity::{ActivityPhase, GameError};
use rcord_proto::ids::UserId;
use rcord_proto::whiteboard::{
    is_board_color, validated_op, WhiteboardOp, WHITEBOARD_POINTS_PER_STROKE,
};
use rcord_proto::wordplay::{fold_guess, within_one};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const KIND: &str = "sketch";
pub const ROUNDS_MIN: u8 = 2;
pub const ROUNDS_MAX: u8 = 5;
pub const DRAW_CHOICES: [u16; 3] = [60, 75, 90];
pub const SOLO_CHOICES: [u16; 3] = [0, 60, 90];
pub const HINTS_MAX: u8 = 3;
pub const CHOOSE_TIME: Duration = Duration::from_secs(15);
pub const RECAP_TIME: Duration = Duration::from_secs(6);
pub const WORD_CHOICES: usize = 3;
pub const CUSTOM_WORDS_MAX: usize = 100;
pub const CUSTOM_WORD_MIN_CHARS: usize = 2;
pub const CUSTOM_WORD_MAX_CHARS: usize = 30;
pub const CUSTOM_SOURCE_MAX_BYTES: usize = 8 * 1024;
pub const GUESS_MAX_CHARS: usize = 100;
pub const OPS_PER_ACTION: usize = 24;
pub const CANVAS_POINTS_MAX: usize = 30_000;
pub const CANVAS_ITEMS_MAX: usize = 2_000;
pub const OPS_MAX: usize = 6_000;
pub const FEED_MAX: usize = 1_500;
pub const GUESS_BASE: u32 = 50;
pub const GUESS_SPEED: u32 = 450;
pub const DEFAULT_BACKGROUND: &str = "#ffffff";
pub const DEFAULT_PACK: &str = "general";

const BANK_SOURCE: &str = include_str!("../../../../../data/games/sketch_fr.json");

#[derive(Deserialize)]
struct BankFile {
    packs: Vec<Pack>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub words: Vec<String>,
}

pub fn bank() -> &'static [Pack] {
    static BANK: OnceLock<Vec<Pack>> = OnceLock::new();
    BANK.get_or_init(|| {
        serde_json::from_str::<BankFile>(BANK_SOURCE)
            .map(|file| file.packs)
            .unwrap_or_default()
    })
}

fn pack(id: &str) -> Option<&'static Pack> {
    bank().iter().find(|pack| pack.id == id)
}

const fn default_rounds() -> u8 {
    3
}

const fn default_draw() -> u16 {
    75
}

const fn default_hints() -> u8 {
    2
}

fn default_pack() -> String {
    DEFAULT_PACK.to_string()
}

const fn default_solo() -> u16 {
    90
}

const fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchOptions {
    #[serde(default = "default_rounds")]
    pub rounds: u8,
    #[serde(default = "default_draw")]
    pub draw_s: u16,
    #[serde(default = "default_hints")]
    pub hints: u8,
    #[serde(default = "default_pack")]
    pub pack: String,
    #[serde(default)]
    pub custom_only: bool,
    #[serde(default = "default_solo")]
    pub solo_s: u16,
    #[serde(default = "yes")]
    pub announce: bool,
    #[serde(default = "yes")]
    pub gallery: bool,
}

impl Default for SketchOptions {
    fn default() -> Self {
        Self {
            rounds: default_rounds(),
            draw_s: default_draw(),
            hints: default_hints(),
            pack: default_pack(),
            custom_only: false,
            solo_s: default_solo(),
            announce: true,
            gallery: true,
        }
    }
}

impl SketchOptions {
    fn valid(&self) -> bool {
        (ROUNDS_MIN..=ROUNDS_MAX).contains(&self.rounds)
            && DRAW_CHOICES.contains(&self.draw_s)
            && self.hints <= HINTS_MAX
            && SOLO_CHOICES.contains(&self.solo_s)
            && pack(&self.pack).is_some()
    }

    fn parse(value: &Value) -> Option<Self> {
        let mut value = value.clone();
        if let Some(object) = value.as_object_mut() {
            object.remove("custom_words");
        }
        let options: Self = serde_json::from_value(value).ok()?;
        options.valid().then_some(options)
    }
}

fn clean_word(raw: &str) -> Option<String> {
    let word = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let length = word.chars().count();
    if !(CUSTOM_WORD_MIN_CHARS..=CUSTOM_WORD_MAX_CHARS).contains(&length) {
        return None;
    }
    let allowed = word
        .chars()
        .all(|letter| letter.is_alphabetic() || matches!(letter, ' ' | '-' | '\'' | '’'));
    let letters = word.chars().filter(|letter| letter.is_alphabetic()).count();
    (allowed && letters >= CUSTOM_WORD_MIN_CHARS).then(|| word.replace('’', "'"))
}

pub fn parse_custom_words(value: &Value) -> Result<Vec<String>, GameError> {
    let pieces: Vec<String> = match value {
        Value::String(text) => {
            if text.len() > CUSTOM_SOURCE_MAX_BYTES {
                return Err(GameError::InvalidWords);
            }
            text.split([',', '\n', ';']).map(str::to_string).collect()
        }
        Value::Array(items) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or(GameError::InvalidWords)
            })
            .collect::<Result<_, _>>()?,
        _ => return Err(GameError::InvalidWords),
    };
    let mut words: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for piece in pieces {
        if piece.trim().is_empty() {
            continue;
        }
        let word = clean_word(&piece).ok_or(GameError::InvalidWords)?;
        let folded = fold_guess(&word);
        if seen.contains(&folded) {
            continue;
        }
        seen.push(folded);
        words.push(word);
        if words.len() > CUSTOM_WORDS_MAX {
            return Err(GameError::InvalidWords);
        }
    }
    Ok(words)
}

fn contains_word(text: &str, word: &str) -> bool {
    format!(" {text} ").contains(&format!(" {word} "))
}

fn clean_text(raw: &str) -> Option<String> {
    let text: String = raw
        .chars()
        .filter(|letter| !letter.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let length = text.chars().count();
    (length > 0 && length <= GUESS_MAX_CHARS).then_some(text)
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
    Choosing,
    Drawing,
    Recap,
}

impl Stage {
    const fn name(self) -> &'static str {
        match self {
            Self::Choosing => "choosing",
            Self::Drawing => "drawing",
            Self::Recap => "recap",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    value: Value,
    audience: Option<Vec<UserId>>,
}

struct Turn {
    number: u64,
    round: u8,
    drawer: UserId,
    stage: Stage,
    choices: Vec<String>,
    word: Option<String>,
    folded: String,
    deadline: Option<Instant>,
    total: Option<Duration>,
    hints_at: Vec<Instant>,
    reveal_order: Vec<usize>,
    revealed: Vec<usize>,
    found: Vec<(UserId, u32)>,
    guessers: usize,
    journal: Vec<Entry>,
    ops: usize,
    feed: usize,
    strokes: HashMap<String, usize>,
    removed: HashSet<String>,
    points: usize,
    background: String,
    votes: HashMap<UserId, bool>,
    drawer_points: u32,
    ended: Option<&'static str>,
}

impl Turn {
    fn mask(&self) -> Vec<Value> {
        let Some(word) = &self.word else {
            return Vec::new();
        };
        word.chars()
            .enumerate()
            .map(|(index, letter)| {
                if !letter.is_alphabetic() || self.revealed.contains(&index) {
                    Value::from(letter.to_string())
                } else {
                    Value::Null
                }
            })
            .collect()
    }

    fn has_found(&self, user_id: UserId) -> bool {
        self.found.iter().any(|(finder, _)| *finder == user_id)
    }

    fn knows(&self, user_id: UserId) -> bool {
        user_id == self.drawer || self.has_found(user_id) || self.stage == Stage::Recap
    }

    fn say(&mut self, value: Value, audience: Option<Vec<UserId>>) -> Result<(), GameError> {
        if self.feed >= FEED_MAX {
            return Err(GameError::CanvasFull);
        }
        self.feed += 1;
        self.journal.push(Entry { value, audience });
        Ok(())
    }

    fn everyone_found(&self, present: &[UserId]) -> bool {
        let mut guessers = present
            .iter()
            .filter(|user_id| **user_id != self.drawer)
            .peekable();
        guessers.peek().is_some() && guessers.all(|user_id| self.has_found(*user_id))
    }

    fn entry_for(entry: &Entry, viewer: UserId) -> Value {
        match &entry.audience {
            Some(audience) if !audience.contains(&viewer) => json!({ "t": "hidden" }),
            _ => entry.value.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Score {
    user_id: UserId,
    score: u32,
    found: u32,
    drawn: u32,
}

pub struct Sketch {
    options: SketchOptions,
    custom: Vec<String>,
    phase: Phase,
    solo: bool,
    match_no: u32,
    round: u8,
    order: Vec<UserId>,
    drawn: Vec<UserId>,
    scores: Vec<Score>,
    turn: Option<Turn>,
    turns: u64,
    used: Vec<String>,
    words: Vec<(String, UserId)>,
    rng: StdRng,
}

impl Sketch {
    pub fn new(settings: &Value) -> Self {
        Self {
            options: SketchOptions::parse(settings).unwrap_or_default(),
            custom: Vec::new(),
            phase: Phase::Lobby,
            solo: false,
            match_no: 0,
            round: 0,
            order: Vec::new(),
            drawn: Vec::new(),
            scores: Vec::new(),
            turn: None,
            turns: 0,
            used: Vec::new(),
            words: Vec::new(),
            rng: StdRng::from_entropy(),
        }
    }

    #[cfg(test)]
    pub fn seeded(settings: &Value, seed: u64) -> Self {
        let mut sketch = Self::new(settings);
        sketch.rng = StdRng::seed_from_u64(seed);
        sketch
    }

    fn options_value(&self) -> Value {
        let mut value = serde_json::to_value(&self.options).unwrap_or(Value::Null);
        if let Some(object) = value.as_object_mut() {
            object.insert("custom_words".into(), Value::from(self.custom.len()));
        }
        value
    }

    fn pool(&self) -> Vec<String> {
        let mut pool: Vec<String> = Vec::new();
        if !self.options.custom_only {
            if let Some(pack) = pack(&self.options.pack) {
                pool.extend(pack.words.iter().cloned());
            }
        }
        for word in &self.custom {
            let folded = fold_guess(word);
            if !pool.iter().any(|known| fold_guess(known) == folded) {
                pool.push(word.clone());
            }
        }
        pool
    }

    fn score_mut(&mut self, user_id: UserId) -> &mut Score {
        if let Some(index) = self
            .scores
            .iter()
            .position(|score| score.user_id == user_id)
        {
            return &mut self.scores[index];
        }
        self.scores.push(Score {
            user_id,
            score: 0,
            found: 0,
            drawn: 0,
        });
        let last = self.scores.len() - 1;
        &mut self.scores[last]
    }

    fn present(table: &Table) -> Vec<UserId> {
        table
            .members
            .iter()
            .filter(|member| member.player)
            .map(|member| member.user_id)
            .collect()
    }

    fn ranking(&self) -> Vec<Value> {
        let mut ranked: Vec<(usize, &Score)> = self.scores.iter().enumerate().collect();
        ranked.sort_by(|(left_index, left), (right_index, right)| {
            right
                .score
                .cmp(&left.score)
                .then(left_index.cmp(right_index))
        });
        let mut rank = 0;
        let mut previous: Option<u32> = None;
        ranked
            .iter()
            .enumerate()
            .map(|(position, (_, score))| {
                if previous != Some(score.score) {
                    rank = position + 1;
                    previous = Some(score.score);
                }
                json!({
                    "user_id": score.user_id,
                    "score": score.score,
                    "found": score.found,
                    "drawn": score.drawn,
                    "rank": rank,
                })
            })
            .collect()
    }

    fn pick_choices(&mut self) -> Vec<String> {
        let pool = self.pool();
        let mut fresh: Vec<String> = pool
            .iter()
            .filter(|word| !self.used.contains(&fold_guess(word)))
            .cloned()
            .collect();
        if fresh.len() < WORD_CHOICES {
            self.used.clear();
            fresh = pool;
        }
        fresh.shuffle(&mut self.rng);
        fresh.truncate(WORD_CHOICES);
        fresh
    }

    fn begin_turn(&mut self, drawer: UserId, now: Instant) {
        self.turns += 1;
        let choices = self.pick_choices();
        let background = DEFAULT_BACKGROUND.to_string();
        self.turn = Some(Turn {
            number: self.turns,
            round: self.round,
            drawer,
            stage: Stage::Choosing,
            choices,
            word: None,
            folded: String::new(),
            deadline: Some(now + CHOOSE_TIME),
            total: None,
            hints_at: Vec::new(),
            reveal_order: Vec::new(),
            revealed: Vec::new(),
            found: Vec::new(),
            guessers: 0,
            journal: Vec::new(),
            ops: 0,
            feed: 0,
            strokes: HashMap::new(),
            removed: HashSet::new(),
            points: 0,
            background,
            votes: HashMap::new(),
            drawer_points: 0,
            ended: None,
        });
    }

    fn start_drawing(&mut self, index: usize, table: &Table) {
        let solo = self.solo;
        let total = if solo {
            (self.options.solo_s > 0).then(|| Duration::from_secs(u64::from(self.options.solo_s)))
        } else {
            Some(Duration::from_secs(u64::from(self.options.draw_s)))
        };
        let hints = if solo { 0 } else { self.options.hints };
        let present = Self::present(table);
        let mut order_seed: Vec<usize> = Vec::new();
        let Some(turn) = self.turn.as_mut() else {
            return;
        };
        let word = turn
            .choices
            .get(index)
            .or_else(|| turn.choices.first())
            .cloned()
            .unwrap_or_default();
        let letters: Vec<usize> = word
            .chars()
            .enumerate()
            .filter(|(_, letter)| letter.is_alphabetic())
            .map(|(position, _)| position)
            .collect();
        order_seed.extend(letters.iter().copied());
        order_seed.shuffle(&mut self.rng);
        let reveals = usize::from(hints).min(letters.len() / 2);
        let now = table.now;
        turn.hints_at = match total {
            Some(total) if reveals > 0 => (1..=reveals)
                .map(|step| {
                    let fraction = u32::try_from(step).unwrap_or(1);
                    let parts = u32::try_from(reveals + 1).unwrap_or(1);
                    now + total * fraction / parts
                })
                .collect(),
            _ => Vec::new(),
        };
        turn.reveal_order = order_seed;
        turn.folded = fold_guess(&word);
        self.used.push(turn.folded.clone());
        self.words.push((word.clone(), turn.drawer));
        turn.word = Some(word);
        turn.stage = Stage::Drawing;
        turn.total = total;
        turn.deadline = total.map(|total| now + total);
        turn.guessers = present
            .iter()
            .filter(|user_id| **user_id != turn.drawer)
            .count();
    }

    fn end_turn(&mut self, reason: &'static str, table: &Table) -> Vec<GameEffect> {
        let solo = self.solo;
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        if turn.stage == Stage::Recap {
            return Vec::new();
        }
        if turn.word.is_none() {
            let chosen = turn.choices.first().cloned().unwrap_or_default();
            turn.folded = fold_guess(&chosen);
            turn.word = Some(chosen);
        }
        turn.stage = Stage::Recap;
        turn.ended = Some(reason);
        turn.deadline = (!solo).then(|| table.now + RECAP_TIME);
        let earned: u32 = turn.found.iter().map(|(_, points)| *points).sum();
        let guessers = u32::try_from(turn.guessers.max(1)).unwrap_or(1);
        let drawer_points = if reason == "drawer_left" || turn.found.is_empty() {
            0
        } else {
            earned / guessers
        };
        turn.drawer_points = drawer_points;
        let drawer = turn.drawer;
        let score = self.score_mut(drawer);
        score.score += drawer_points;
        score.drawn += 1;
        vec![GameEffect::Public]
    }

    fn finish(&mut self, table: &Table) -> Vec<GameEffect> {
        self.phase = Phase::Over;
        if let Some(turn) = self.turn.as_mut() {
            if turn.stage != Stage::Recap {
                turn.stage = Stage::Recap;
                turn.ended = Some("stopped");
            }
            turn.deadline = None;
        }
        let mut effects = vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Finished),
        ];
        if self.options.announce && !self.solo && !self.scores.is_empty() {
            effects.push(GameEffect::Concluded(self.summary_value(table)));
        }
        effects
    }

    fn advance(&mut self, table: &Table) -> Vec<GameEffect> {
        let present = Self::present(table);
        if self.solo {
            let Some(player) = self
                .order
                .first()
                .copied()
                .filter(|user_id| present.contains(user_id))
            else {
                return self.finish(table);
            };
            self.begin_turn(player, table.now);
            return vec![GameEffect::Public];
        }
        if present.len() < 2 {
            return self.finish(table);
        }
        for joiner in &present {
            if !self.order.contains(joiner) {
                self.order.push(*joiner);
            }
        }
        loop {
            let next = self
                .order
                .iter()
                .copied()
                .find(|user_id| !self.drawn.contains(user_id) && present.contains(user_id));
            if let Some(drawer) = next {
                self.drawn.push(drawer);
                self.begin_turn(drawer, table.now);
                return vec![GameEffect::Public];
            }
            if self.round >= self.options.rounds {
                return self.finish(table);
            }
            self.round += 1;
            self.drawn.clear();
        }
    }

    fn summary_value(&self, table: &Table) -> Value {
        json!({
            "kind": KIND,
            "match": self.match_no,
            "solo": self.solo,
            "rounds": self.options.rounds,
            "turns": self.words.len(),
            "ranking": self.ranking(),
            "ended_at": table.wall_ms,
        })
    }

    fn host_lobby(&self, user_id: UserId, table: &Table) -> Result<(), GameError> {
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(GameError::WrongPhase);
        }
        Ok(())
    }

    fn configure(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        self.host_lobby(user_id, table)?;
        let options = action
            .get("options")
            .and_then(SketchOptions::parse)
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

    fn set_words(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        self.host_lobby(user_id, table)?;
        let words = parse_custom_words(action.get("words").unwrap_or(&Value::Null))?;
        self.custom = words;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Settings(self.options_value()),
        ])
    }

    fn start(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        if !matches!(self.phase, Phase::Lobby | Phase::Over) {
            return Err(GameError::WrongPhase);
        }
        let players: Vec<UserId> = table
            .members
            .iter()
            .filter(|member| member.player && member.connected)
            .map(|member| member.user_id)
            .collect();
        if !players.contains(&table.host_id) {
            return Err(GameError::NotAPlayer);
        }
        if self.pool().len() < WORD_CHOICES {
            return Err(GameError::InvalidWords);
        }
        let mut order = vec![table.host_id];
        order.extend(
            players
                .iter()
                .copied()
                .filter(|user_id| *user_id != table.host_id),
        );
        self.solo = order.len() == 1;
        self.order = order;
        self.scores = self
            .order
            .iter()
            .map(|user_id| Score {
                user_id: *user_id,
                score: 0,
                found: 0,
                drawn: 0,
            })
            .collect();
        self.match_no += 1;
        self.round = 1;
        self.drawn.clear();
        self.used.clear();
        self.words.clear();
        self.phase = Phase::Playing;
        let first = self.order[0];
        self.drawn.push(first);
        self.begin_turn(first, table.now);
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Playing),
        ])
    }

    fn playing_turn(&mut self) -> Result<&mut Turn, GameError> {
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        self.turn.as_mut().ok_or(GameError::WrongPhase)
    }

    fn choose(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        let turn = self.playing_turn()?;
        if turn.stage != Stage::Choosing {
            return Err(GameError::WrongPhase);
        }
        if turn.drawer != user_id {
            return Err(GameError::NotDrawer);
        }
        let index = action
            .get("index")
            .and_then(Value::as_u64)
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < turn.choices.len())
            .ok_or(GameError::Malformed)?;
        self.start_drawing(index, table);
        Ok(vec![GameEffect::Public])
    }

    fn draw(&mut self, user_id: UserId, action: &Value) -> Result<Vec<GameEffect>, GameError> {
        let turn = self.playing_turn()?;
        if turn.stage != Stage::Drawing {
            return Err(GameError::WrongPhase);
        }
        if turn.drawer != user_id {
            return Err(GameError::NotDrawer);
        }
        let ops = action
            .get("ops")
            .and_then(Value::as_array)
            .filter(|ops| !ops.is_empty() && ops.len() <= OPS_PER_ACTION)
            .ok_or(GameError::Malformed)?;
        let mut accepted: Vec<Value> = Vec::with_capacity(ops.len());
        let mut points = turn.points;
        let mut strokes = turn.strokes.clone();
        let mut removed = turn.removed.clone();
        let mut background = None;
        for raw in ops {
            if raw.get("kind").and_then(Value::as_str) == Some("restore") {
                let id = raw
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|id| removed.contains(*id))
                    .ok_or(GameError::Malformed)?;
                removed.remove(id);
                accepted.push(json!({ "kind": "restore", "id": id }));
                continue;
            }
            if raw.get("kind").and_then(Value::as_str) == Some("background") {
                let color = raw
                    .get("color")
                    .and_then(Value::as_str)
                    .filter(|color| is_board_color(color))
                    .ok_or(GameError::Malformed)?;
                background = Some(color.to_ascii_lowercase());
                accepted.push(json!({ "kind": "background", "color": color.to_ascii_lowercase() }));
                continue;
            }
            let op: WhiteboardOp =
                serde_json::from_value(raw.clone()).map_err(|_| GameError::Malformed)?;
            validated_op(&op).map_err(|_| GameError::Malformed)?;
            match &op {
                WhiteboardOp::Stroke {
                    id, points: chunk, ..
                } => {
                    if removed.contains(id) {
                        return Err(GameError::Malformed);
                    }
                    let known = strokes.len();
                    let drawn = strokes.entry(id.clone()).or_insert(0);
                    if *drawn == 0 && known >= CANVAS_ITEMS_MAX {
                        return Err(GameError::CanvasFull);
                    }
                    *drawn += chunk.len();
                    if *drawn > WHITEBOARD_POINTS_PER_STROKE {
                        return Err(GameError::CanvasFull);
                    }
                    points += chunk.len();
                    if points > CANVAS_POINTS_MAX {
                        return Err(GameError::CanvasFull);
                    }
                }
                WhiteboardOp::Remove { id } => {
                    if !strokes.contains_key(id) || !removed.insert(id.clone()) {
                        return Err(GameError::Malformed);
                    }
                }
                WhiteboardOp::Clear => removed.clear(),
                WhiteboardOp::Shape { .. }
                | WhiteboardOp::Text { .. }
                | WhiteboardOp::Cursor { .. } => {
                    return Err(GameError::Malformed);
                }
            }
            accepted.push(serde_json::to_value(&op).map_err(|_| GameError::Malformed)?);
        }
        if turn.ops + accepted.len() > OPS_MAX {
            return Err(GameError::CanvasFull);
        }
        turn.points = points;
        turn.strokes = strokes;
        turn.removed = removed;
        if let Some(color) = background {
            turn.background = color;
        }
        turn.ops += accepted.len();
        for op in accepted {
            turn.journal.push(Entry {
                value: json!({ "t": "op", "op": op }),
                audience: None,
            });
        }
        Ok(vec![GameEffect::Journal])
    }

    fn guess(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if self.solo {
            return Err(GameError::WrongPhase);
        }
        if !table.is_player(user_id) {
            return Err(GameError::NotAPlayer);
        }
        let text = action
            .get("text")
            .and_then(Value::as_str)
            .and_then(clean_text)
            .ok_or(GameError::Malformed)?;
        let now = table.now;
        let present = Self::present(table);
        let turn = self.playing_turn()?;
        if turn.stage != Stage::Drawing || turn.deadline.is_some_and(|deadline| now >= deadline) {
            return Err(GameError::WrongPhase);
        }
        if turn.knows(user_id) {
            let mut audience: Vec<UserId> = turn.found.iter().map(|(finder, _)| *finder).collect();
            audience.push(turn.drawer);
            turn.say(
                json!({ "t": "finders", "user": user_id, "text": text }),
                Some(audience),
            )?;
            return Ok(vec![GameEffect::Journal]);
        }
        let folded = fold_guess(&text);
        if folded.is_empty() {
            return Err(GameError::Malformed);
        }
        if folded == turn.folded {
            let total = turn.total.unwrap_or(Duration::from_secs(1));
            let left = turn.deadline.map_or(Duration::ZERO, |deadline| {
                deadline.saturating_duration_since(now)
            });
            let speed = (f64::from(GUESS_SPEED) * left.as_secs_f64()
                / total.as_secs_f64().max(0.001))
            .round();
            let points = GUESS_BASE + u32::try_from(speed as i64).unwrap_or(0).min(GUESS_SPEED);
            turn.found.push((user_id, points));
            turn.journal.push(Entry {
                value: json!({ "t": "found", "user": user_id, "points": points }),
                audience: None,
            });
            let everyone = turn.everyone_found(&present);
            let score = self.score_mut(user_id);
            score.score += points;
            score.found += 1;
            if everyone {
                return Ok(self.end_turn("all_found", table));
            }
            return Ok(vec![GameEffect::Public]);
        }
        if within_one(&folded, &turn.folded) || contains_word(&folded, &turn.folded) {
            turn.say(
                json!({ "t": "close", "user": user_id, "text": text }),
                Some(vec![user_id]),
            )?;
            return Ok(vec![GameEffect::Journal]);
        }
        turn.say(json!({ "t": "chat", "user": user_id, "text": text }), None)?;
        Ok(vec![GameEffect::Journal])
    }

    fn vote(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if !table.is_player(user_id) {
            return Err(GameError::NotAPlayer);
        }
        let up = action
            .get("up")
            .and_then(Value::as_bool)
            .ok_or(GameError::Malformed)?;
        let turn = self.playing_turn()?;
        if !matches!(turn.stage, Stage::Drawing | Stage::Recap) {
            return Err(GameError::WrongPhase);
        }
        if turn.drawer == user_id {
            return Err(GameError::NotAPlayer);
        }
        if turn.votes.get(&user_id) == Some(&up) {
            return Ok(Vec::new());
        }
        turn.votes.insert(user_id, up);
        Ok(vec![GameEffect::Public])
    }

    fn finish_drawing(
        &mut self,
        user_id: UserId,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        let solo = self.solo;
        let turn = self.playing_turn()?;
        if turn.drawer != user_id {
            return Err(GameError::NotDrawer);
        }
        if !solo || turn.stage != Stage::Drawing {
            return Err(GameError::WrongPhase);
        }
        Ok(self.end_turn("finished", table))
    }

    fn next(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        let solo = self.solo;
        let turn = self.playing_turn()?;
        if turn.drawer != user_id {
            return Err(GameError::NotDrawer);
        }
        if !solo || turn.stage != Stage::Recap {
            return Err(GameError::WrongPhase);
        }
        Ok(self.advance(table))
    }

    fn stop(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        if let Some(turn) = self.turn.as_ref() {
            if turn.stage == Stage::Drawing && !self.solo {
                let mut effects = self.end_turn("stopped", table);
                effects.extend(self.finish(table));
                return Ok(effects);
            }
        }
        Ok(self.finish(table))
    }

    fn back_to_lobby(
        &mut self,
        user_id: UserId,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        if self.phase != Phase::Over {
            return Err(GameError::WrongPhase);
        }
        self.phase = Phase::Lobby;
        self.turn = None;
        self.scores.clear();
        self.order.clear();
        self.drawn.clear();
        self.words.clear();
        self.turns += 1;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Lobby),
        ])
    }

    fn body(&self, viewer: UserId, table: &Table) -> Value {
        let now = table.now;
        let present = Self::present(table);
        let turn = self.turn.as_ref().map(|turn| {
            let drawer = turn.drawer == viewer;
            let reveal = turn.knows(viewer) || self.phase == Phase::Over;
            let up = turn.votes.values().filter(|up| **up).count();
            let down = turn.votes.len() - up;
            json!({
                "number": turn.number,
                "round": turn.round,
                "stage": turn.stage.name(),
                "drawer": turn.drawer,
                "choices": if drawer && turn.stage == Stage::Choosing { turn.choices.clone() } else { Vec::new() },
                "word": if reveal { turn.word.clone() } else { None },
                "mask": turn.mask(),
                "deadline_ms": turn.deadline.map(|deadline| millis(deadline.saturating_duration_since(now))),
                "total_ms": turn.total.map(millis),
                "found": turn.found.iter().map(|(finder, points)| json!({ "user_id": finder, "points": points })).collect::<Vec<_>>(),
                "you_found": turn.has_found(viewer),
                "guessers": turn.guessers,
                "background": turn.background,
                "points": turn.points,
                "items": turn.strokes.len(),
                "votes": { "up": up, "down": down },
                "your_vote": turn.votes.get(&viewer),
                "drawer_points": if turn.stage == Stage::Recap { Some(turn.drawer_points) } else { None },
                "ended": turn.ended,
                "drawer_present": present.contains(&turn.drawer),
            })
        });
        let packs: Vec<Value> = bank()
            .iter()
            .map(|pack| json!({ "id": pack.id, "name": pack.name, "size": pack.words.len() }))
            .collect();
        json!({
            "solo": self.solo,
            "round": self.round,
            "rounds": self.options.rounds,
            "order": self.order,
            "ranking": self.ranking(),
            "turn": turn,
            "packs": packs,
            "custom": if viewer == table.host_id && self.phase == Phase::Lobby { self.custom.clone() } else { Vec::new() },
            "words": if self.phase == Phase::Over { self.words.iter().map(|(word, drawer)| json!({ "word": word, "drawer": drawer })).collect::<Vec<_>>() } else { Vec::new() },
            "limits": {
                "points": CANVAS_POINTS_MAX,
                "items": CANVAS_ITEMS_MAX,
                "ops_total": OPS_MAX,
                "ops": OPS_PER_ACTION,
                "guess": GUESS_MAX_CHARS,
                "custom_words": CUSTOM_WORDS_MAX,
                "custom_chars": CUSTOM_WORD_MAX_CHARS,
            },
        })
    }

    fn journal_for(&self, viewer: UserId, from: usize) -> Value {
        let (number, entries) = match &self.turn {
            Some(turn) => (
                turn.number,
                turn.journal
                    .iter()
                    .skip(from)
                    .map(|entry| Turn::entry_for(entry, viewer))
                    .collect::<Vec<_>>(),
            ),
            None => (self.turns, Vec::new()),
        };
        json!({ "round": number, "from": from, "entries": entries })
    }

    fn tick_turn(&mut self, table: &Table) -> Vec<GameEffect> {
        let now = table.now;
        let solo = self.solo;
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        match turn.stage {
            Stage::Choosing => {
                if turn.deadline.is_some_and(|deadline| now >= deadline) {
                    let index = self.rng.gen_range(0..WORD_CHOICES.max(1));
                    self.start_drawing(index, table);
                    return vec![GameEffect::Public];
                }
                Vec::new()
            }
            Stage::Drawing => {
                if turn.deadline.is_some_and(|deadline| now >= deadline) {
                    return self.end_turn("time", table);
                }
                let due = turn.hints_at.iter().filter(|at| now >= **at).count();
                if due > turn.revealed.len() {
                    let next = turn.reveal_order.get(turn.revealed.len()).copied();
                    if let Some(position) = next {
                        turn.revealed.push(position);
                        return vec![GameEffect::Public];
                    }
                }
                Vec::new()
            }
            Stage::Recap => {
                if !solo && turn.deadline.is_some_and(|deadline| now >= deadline) {
                    return self.advance(table);
                }
                Vec::new()
            }
        }
    }
}

impl GameEngine for Sketch {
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
            "words" => self.set_words(user_id, action, table),
            "start" | "rematch" => self.start(user_id, table),
            "choose" => self.choose(user_id, action, table),
            "draw" => self.draw(user_id, action),
            "guess" => self.guess(user_id, action, table),
            "vote" => self.vote(user_id, action, table),
            "finish" => self.finish_drawing(user_id, table),
            "next" => self.next(user_id, table),
            "stop" => self.stop(user_id, table),
            "lobby" => self.back_to_lobby(user_id, table),
            _ => Err(GameError::Malformed),
        }
    }

    fn state_for(&self, viewer: UserId, journal_from: usize, table: &Table) -> Value {
        let from = journal_from.min(self.journal_len());
        json!({
            "kind": KIND,
            "phase": self.phase.name(),
            "options": self.options_value(),
            "match": self.match_no,
            "server_now": table.wall_ms,
            "board": self.body(viewer, table),
            "journal": self.journal_for(viewer, from),
        })
    }

    fn delta_for(&self, viewer: UserId, journal_from: usize, _table: &Table) -> Value {
        let from = journal_from.min(self.journal_len());
        json!({
            "kind": KIND,
            "delta": true,
            "journal": self.journal_for(viewer, from),
        })
    }

    fn tick(&mut self, table: &Table) -> Vec<GameEffect> {
        if self.phase != Phase::Playing {
            return Vec::new();
        }
        self.tick_turn(table)
    }

    fn roster(&mut self, table: &Table) -> Vec<GameEffect> {
        if self.phase != Phase::Playing {
            return Vec::new();
        }
        let present = Self::present(table);
        if self.solo {
            if self.order.iter().all(|user_id| !present.contains(user_id)) {
                return self.finish(table);
            }
            return Vec::new();
        }
        let mut effects = Vec::new();
        let mut joined = false;
        for user_id in &present {
            if !self.order.contains(user_id) {
                self.order.push(*user_id);
                joined = true;
            }
            if !self.scores.iter().any(|score| score.user_id == *user_id) {
                self.score_mut(*user_id);
                joined = true;
            }
        }
        if joined {
            effects.push(GameEffect::Public);
        }
        if present.len() < 2 {
            effects.extend(self.finish(table));
            return effects;
        }
        let drawer_gone = self.turn.as_ref().is_some_and(|turn| {
            matches!(turn.stage, Stage::Choosing | Stage::Drawing)
                && !present.contains(&turn.drawer)
        });
        let all_found = self
            .turn
            .as_ref()
            .is_some_and(|turn| turn.stage == Stage::Drawing && turn.everyone_found(&present));
        if drawer_gone {
            effects.extend(self.end_turn("drawer_left", table));
        } else if all_found {
            effects.extend(self.end_turn("all_found", table));
        }
        effects
    }

    fn journal_len(&self) -> usize {
        self.turn.as_ref().map_or(0, |turn| turn.journal.len())
    }

    fn journal_key(&self) -> u64 {
        self.turn.as_ref().map_or(self.turns, |turn| turn.number)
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
        self.phase == Phase::Playing && self.order.contains(&user_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::Member;

    const ALICE: UserId = UserId::from_u64(1);
    const BOB: UserId = UserId::from_u64(2);
    const CAROL: UserId = UserId::from_u64(3);
    const DAVE: UserId = UserId::from_u64(4);
    const WORDS: [&str; 3] = ["zorglub", "kwyjibo", "flibustier"];

    fn table(now: Instant, players: &[UserId]) -> Table {
        let mut members: Vec<Member> = players
            .iter()
            .map(|user_id| Member {
                user_id: *user_id,
                player: true,
                connected: true,
            })
            .collect();
        members.push(Member {
            user_id: DAVE,
            player: false,
            connected: true,
        });
        Table {
            host_id: ALICE,
            members,
            now,
            wall_ms: 1_796_569_000_000,
            coin: false,
        }
    }

    fn crowd(now: Instant) -> Table {
        table(now, &[ALICE, BOB, CAROL])
    }

    fn game(options: Value, seed: u64) -> Sketch {
        let mut sketch = Sketch::seeded(&json!({}), seed);
        let at = crowd(Instant::now());
        let mut merged = json!({ "custom_only": true });
        if let (Some(target), Some(extra)) = (merged.as_object_mut(), options.as_object()) {
            for (key, value) in extra {
                target.insert(key.clone(), value.clone());
            }
        }
        sketch
            .apply(
                ALICE,
                &json!({ "type": "configure", "options": merged }),
                &at,
            )
            .expect("configure");
        sketch
            .apply(
                ALICE,
                &json!({ "type": "words", "words": WORDS.join(", ") }),
                &at,
            )
            .expect("words");
        sketch
    }

    fn text_of(sketch: &Sketch, viewer: UserId, table: &Table) -> String {
        sketch.state_for(viewer, 0, table).to_string()
    }

    fn word_of(sketch: &Sketch, table: &Table) -> String {
        let drawer = sketch.turn.as_ref().expect("turn").drawer;
        sketch.state_for(drawer, 0, table)["board"]["turn"]["word"]
            .as_str()
            .expect("the drawer sees the word")
            .to_string()
    }

    fn stroke(id: &str, points: usize) -> Value {
        let points: Vec<[i32; 2]> = (0..points)
            .map(|index| [i32::try_from(index % 1_600).unwrap_or(0), 10])
            .collect();
        json!({ "kind": "stroke", "id": id, "tool": "pen", "color": "#112233", "width": 4, "points": points, "done": true })
    }

    #[test]
    fn the_bank_holds_three_hundred_plain_common_words_per_pack_without_duplicates() {
        let raw: Value = serde_json::from_str(BANK_SOURCE).expect("json");
        assert_eq!(raw["language"], "fr");
        let packs = bank();
        assert!(packs.len() >= 2);
        let general = pack(DEFAULT_PACK).expect("general pack");
        assert!(general.words.len() >= 300, "{}", general.words.len());
        for pack in packs {
            assert!(!pack.name.is_empty());
            let mut seen: Vec<String> = Vec::new();
            for word in &pack.words {
                assert_eq!(clean_word(word).as_deref(), Some(word.as_str()), "{word}");
                assert_eq!(word.to_lowercase(), *word, "{word}");
                let folded = fold_guess(word);
                assert!(!seen.contains(&folded), "{} twice in {}", word, pack.id);
                seen.push(folded);
            }
        }
    }

    #[test]
    fn custom_words_are_cleaned_bounded_and_never_broadcast() {
        assert_eq!(
            parse_custom_words(&json!("chat,  Chien , arc-en-ciel;\nchat, l’été")),
            Ok(vec![
                "chat".into(),
                "Chien".into(),
                "arc-en-ciel".into(),
                "l'été".into()
            ])
        );
        for refused in [
            json!("<b>chat</b>"),
            json!("a"),
            json!("r2d2"),
            json!(42),
            json!([1]),
        ] {
            assert_eq!(
                parse_custom_words(&refused),
                Err(GameError::InvalidWords),
                "{refused}"
            );
        }
        let many: Vec<String> = (0..=CUSTOM_WORDS_MAX)
            .map(|index| {
                let letters: String = format!("{index:03}")
                    .bytes()
                    .map(|digit| char::from(digit - b'0' + b'a'))
                    .collect();
                format!("mot{letters}")
            })
            .collect();
        assert_eq!(
            parse_custom_words(&json!(many)),
            Err(GameError::InvalidWords)
        );
        let sketch = game(json!({}), 1);
        let at = crowd(Instant::now());
        assert_eq!(sketch.options()["custom_words"], 3);
        for word in WORDS {
            assert!(!sketch.options().to_string().contains(word));
            assert!(!text_of(&sketch, BOB, &at).contains(word));
        }
        assert_eq!(
            sketch.state_for(ALICE, 0, &at)["board"]["custom"],
            json!(WORDS)
        );
        let mut other = game(json!({}), 1);
        assert_eq!(
            other.apply(BOB, &json!({ "type": "words", "words": "chat" }), &at),
            Err(GameError::NotHost)
        );
    }

    #[test]
    fn a_full_turn_keeps_the_word_and_close_guesses_secret_until_the_recap() {
        let start = Instant::now();
        let mut sketch = game(json!({}), 7);
        let at = crowd(start);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        let choices = sketch.state_for(ALICE, 0, &at)["board"]["turn"]["choices"].clone();
        assert_eq!(choices.as_array().map(Vec::len), Some(3));
        for viewer in [BOB, CAROL, DAVE] {
            let seen = text_of(&sketch, viewer, &at);
            assert!(WORDS.iter().all(|word| !seen.contains(word)), "{seen}");
        }
        assert_eq!(
            sketch.apply(BOB, &json!({ "type": "choose", "index": 0 }), &at),
            Err(GameError::NotDrawer)
        );
        sketch
            .apply(ALICE, &json!({ "type": "choose", "index": 1 }), &at)
            .expect("choose");
        let word = word_of(&sketch, &at);
        let ops = json!({ "type": "draw", "ops": [stroke("s1", 40), { "kind": "background", "color": "#FFEEAA" }, { "kind": "remove", "id": "s1" }, { "kind": "restore", "id": "s1" }] });
        assert_eq!(
            sketch.apply(ALICE, &ops, &at),
            Ok(vec![GameEffect::Journal])
        );
        assert_eq!(sketch.apply(BOB, &ops, &at), Err(GameError::NotDrawer));
        let mut close: Vec<char> = word.chars().collect();
        let last = close.len() - 1;
        close[last] = if close[last] == 'x' { 'y' } else { 'x' };
        let close: String = close.into_iter().collect();
        let shouted = format!("  {}  ", close.to_uppercase());
        assert_eq!(
            sketch.apply(BOB, &json!({ "type": "guess", "text": shouted }), &at),
            Ok(vec![GameEffect::Journal])
        );
        sketch
            .apply(BOB, &json!({ "type": "guess", "text": "bonjour" }), &at)
            .expect("chat");
        let accented: String = word.to_uppercase();
        let found = sketch
            .apply(
                CAROL,
                &json!({ "type": "guess", "text": accented }),
                &table(start + Duration::from_secs(5), &[ALICE, BOB, CAROL]),
            )
            .expect("found");
        assert_eq!(found, vec![GameEffect::Public]);
        sketch
            .apply(
                CAROL,
                &json!({ "type": "guess", "text": format!("{word} haha") }),
                &at,
            )
            .expect("finders chat");
        let bob = text_of(&sketch, BOB, &at);
        let dave = text_of(&sketch, DAVE, &at);
        let carol = text_of(&sketch, CAROL, &at);
        let alice = text_of(&sketch, ALICE, &at);
        assert!(!bob.contains(&word), "{bob}");
        assert!(!dave.contains(&word), "{dave}");
        assert!(!dave.contains(&close.to_uppercase()), "{dave}");
        assert!(!carol.contains(&close.to_uppercase()), "{carol}");
        assert!(bob.contains(&close.to_uppercase()));
        assert!(carol.contains(&word));
        assert!(alice.contains(&format!("{word} haha")));
        let lengths: Vec<usize> = [ALICE, BOB, CAROL, DAVE]
            .iter()
            .map(|viewer| {
                sketch.state_for(*viewer, 0, &at)["journal"]["entries"]
                    .as_array()
                    .map_or(0, Vec::len)
            })
            .collect();
        assert!(
            lengths.iter().all(|length| *length == sketch.journal_len()),
            "{lengths:?}"
        );
        let bob_entries = sketch.state_for(BOB, 0, &at)["journal"]["entries"].clone();
        assert_eq!(bob_entries[4]["t"], "close");
        assert_eq!(bob_entries[7]["t"], "hidden");
        assert_eq!(
            sketch.state_for(DAVE, 0, &at)["journal"]["entries"][4]["t"],
            "hidden"
        );
        let recap = sketch
            .apply(
                BOB,
                &json!({ "type": "guess", "text": word }),
                &table(start + Duration::from_secs(30), &[ALICE, BOB, CAROL]),
            )
            .expect("found");
        assert!(recap.contains(&GameEffect::Public));
        let view = sketch.state_for(DAVE, 0, &at);
        assert_eq!(view["board"]["turn"]["stage"], "recap");
        assert_eq!(view["board"]["turn"]["word"], word.as_str());
        assert_eq!(view["board"]["turn"]["ended"], "all_found");
    }

    #[test]
    fn the_whole_canvas_comes_back_after_a_reload_and_deltas_carry_only_new_entries() {
        let start = Instant::now();
        let mut sketch = game(json!({}), 3);
        let at = crowd(start);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        sketch
            .apply(ALICE, &json!({ "type": "choose", "index": 0 }), &at)
            .expect("choose");
        let mut drawn = 0;
        for batch in 0..40 {
            let ops: Vec<Value> = (0..OPS_PER_ACTION)
                .map(|index| stroke(&format!("b{batch}-{index}"), 30))
                .collect();
            sketch
                .apply(ALICE, &json!({ "type": "draw", "ops": ops }), &at)
                .expect("draw");
            drawn += OPS_PER_ACTION;
            if sketch.turn.as_ref().map_or(0, |turn| turn.points) + OPS_PER_ACTION * 30
                > CANVAS_POINTS_MAX
            {
                break;
            }
        }
        let resumed = sketch.state_for(DAVE, 0, &at);
        let entries = resumed["journal"]["entries"].as_array().expect("entries");
        assert_eq!(entries.len(), drawn);
        assert!(entries.iter().all(|entry| entry["t"] == "op"));
        let delta = sketch.delta_for(DAVE, drawn - 3, &at);
        assert_eq!(delta["delta"], true);
        assert_eq!(delta["board"], Value::Null);
        assert_eq!(delta["journal"]["from"], drawn - 3);
        assert_eq!(
            delta["journal"]["entries"].as_array().map(Vec::len),
            Some(3)
        );
        let overflow: Vec<Value> = (0..OPS_PER_ACTION)
            .map(|index| stroke(&format!("x{index}"), 60))
            .collect();
        assert_eq!(
            sketch.apply(ALICE, &json!({ "type": "draw", "ops": overflow }), &at),
            Err(GameError::CanvasFull)
        );
        assert_eq!(
            sketch.state_for(DAVE, 0, &at)["journal"]["entries"]
                .as_array()
                .map(Vec::len),
            Some(drawn)
        );
    }

    #[test]
    fn malformed_or_oversized_drawing_is_refused_without_side_effects() {
        let mut sketch = game(json!({}), 5);
        let at = crowd(Instant::now());
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        assert_eq!(
            sketch.apply(
                ALICE,
                &json!({ "type": "draw", "ops": [stroke("early", 3)] }),
                &at
            ),
            Err(GameError::WrongPhase)
        );
        sketch
            .apply(ALICE, &json!({ "type": "choose", "index": 2 }), &at)
            .expect("choose");
        let crowded: Vec<Value> = (0..=OPS_PER_ACTION).map(|_| stroke("far", 3)).collect();
        let refused = [
            json!({ "type": "draw", "ops": [] }),
            json!({ "type": "draw", "ops": [{ "kind": "restore", "id": "ghost" }] }),
            json!({ "type": "draw", "ops": [{ "kind": "remove", "id": "ghost" }] }),
            json!({ "type": "draw", "ops": [{ "kind": "background", "color": "red" }] }),
            json!({ "type": "draw", "ops": [{ "kind": "text", "id": "t", "color": "#000000", "size": 12, "at": [1, 1], "text": "indice" }] }),
            json!({ "type": "draw", "ops": crowded }),
        ];
        for action in refused {
            assert_eq!(
                sketch.apply(ALICE, &action, &at),
                Err(GameError::Malformed),
                "{action}"
            );
        }
        for chunk in 0..16 {
            sketch
                .apply(
                    ALICE,
                    &json!({ "type": "draw", "ops": [stroke("long", 256)] }),
                    &at,
                )
                .unwrap_or_else(|error| panic!("chunk {chunk}: {error:?}"));
        }
        assert_eq!(
            sketch.apply(
                ALICE,
                &json!({ "type": "draw", "ops": [stroke("long", 1)] }),
                &at
            ),
            Err(GameError::CanvasFull)
        );
        sketch
            .apply(ALICE, &json!({ "type": "draw", "ops": [{ "kind": "remove", "id": "long" }, { "kind": "restore", "id": "long" }, { "kind": "clear" }] }), &at)
            .expect("undo, redo and clear");
        assert_eq!(
            sketch.apply(
                ALICE,
                &json!({ "type": "draw", "ops": [{ "kind": "restore", "id": "long" }] }),
                &at
            ),
            Err(GameError::Malformed)
        );
        assert_eq!(sketch.journal_len(), 19);
    }

    #[test]
    fn hints_reveal_letters_over_time_but_never_half_the_word() {
        let start = Instant::now();
        let mut sketch = game(json!({ "hints": 3, "draw_s": 60 }), 11);
        let at = crowd(start);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        sketch
            .apply(ALICE, &json!({ "type": "choose", "index": 2 }), &at)
            .expect("choose");
        let word = word_of(&sketch, &at);
        let letters = word.chars().filter(|letter| letter.is_alphabetic()).count();
        let mut shown = 0;
        for second in 1..60 {
            let later = crowd(start + Duration::from_secs(second));
            sketch.tick(&later);
            let mask = sketch.state_for(BOB, 0, &later)["board"]["turn"]["mask"].clone();
            let mask = mask.as_array().expect("mask");
            assert_eq!(mask.len(), word.chars().count());
            shown = mask
                .iter()
                .zip(word.chars())
                .filter(|(cell, letter)| letter.is_alphabetic() && !cell.is_null())
                .count();
            assert!(shown <= letters / 2, "{mask:?}");
            for (cell, letter) in mask.iter().zip(word.chars()) {
                if let Some(text) = cell.as_str() {
                    assert_eq!(text, letter.to_string());
                }
            }
        }
        assert_eq!(shown, 3.min(letters / 2));
        sketch.tick(&crowd(start + Duration::from_secs(61)));
        assert_eq!(
            sketch.state_for(BOB, 0, &at)["board"]["turn"]["stage"],
            "recap"
        );
    }

    #[test]
    fn guessers_score_by_speed_and_the_drawer_by_their_average() {
        let start = Instant::now();
        let mut sketch = game(json!({ "draw_s": 60 }), 13);
        let at = crowd(start);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        sketch
            .apply(ALICE, &json!({ "type": "choose", "index": 0 }), &at)
            .expect("choose");
        let word = word_of(&sketch, &at);
        sketch
            .apply(
                CAROL,
                &json!({ "type": "guess", "text": word }),
                &crowd(start),
            )
            .expect("fast");
        sketch
            .apply(
                BOB,
                &json!({ "type": "guess", "text": word }),
                &crowd(start + Duration::from_secs(45)),
            )
            .expect("slow");
        let view = sketch.state_for(DAVE, 0, &at)["board"].clone();
        let score = |user: UserId| -> u64 {
            view["ranking"]
                .as_array()
                .and_then(|ranking| ranking.iter().find(|row| row["user_id"] == json!(user)))
                .and_then(|row| row["score"].as_u64())
                .unwrap_or(0)
        };
        assert_eq!(score(CAROL), u64::from(GUESS_BASE + GUESS_SPEED));
        assert_eq!(score(BOB), u64::from(GUESS_BASE) + 113);
        assert_eq!(score(ALICE), (score(CAROL) + score(BOB)) / 2);
        assert_eq!(view["turn"]["drawer_points"], score(ALICE));
        assert_eq!(view["ranking"][0]["user_id"], json!(CAROL));
    }

    #[test]
    fn a_departed_drawer_ends_the_turn_without_points_and_the_game_goes_on() {
        let start = Instant::now();
        let mut sketch = game(json!({}), 17);
        let at = crowd(start);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        sketch
            .apply(ALICE, &json!({ "type": "choose", "index": 0 }), &at)
            .expect("choose");
        let left = table(start, &[BOB, CAROL]);
        let effects = sketch.roster(&left);
        assert!(effects.contains(&GameEffect::Public));
        let view = sketch.state_for(BOB, 0, &left)["board"]["turn"].clone();
        assert_eq!(view["ended"], "drawer_left");
        assert_eq!(view["drawer_points"], 0);
        sketch.tick(&table(
            start + RECAP_TIME + Duration::from_secs(1),
            &[BOB, CAROL],
        ));
        let next = sketch.state_for(BOB, 0, &left)["board"]["turn"].clone();
        assert_eq!(next["stage"], "choosing");
        assert_eq!(next["drawer"], json!(BOB));
        let alone = table(start + Duration::from_secs(20), &[BOB]);
        let ended = sketch.roster(&alone);
        assert!(ended.contains(&GameEffect::Phase(ActivityPhase::Finished)));
    }

    #[test]
    fn a_guesser_leaving_lets_the_others_finish_the_turn() {
        let start = Instant::now();
        let mut sketch = game(json!({}), 19);
        let at = crowd(start);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        sketch
            .apply(ALICE, &json!({ "type": "choose", "index": 0 }), &at)
            .expect("choose");
        let word = word_of(&sketch, &at);
        sketch
            .apply(BOB, &json!({ "type": "guess", "text": word }), &at)
            .expect("found");
        sketch.roster(&table(start, &[ALICE, BOB]));
        assert_eq!(
            sketch.state_for(BOB, 0, &at)["board"]["turn"]["ended"],
            "all_found"
        );
    }

    #[test]
    fn solo_training_draws_freely_and_ends_without_a_channel_card() {
        let start = Instant::now();
        let mut sketch = Sketch::seeded(&json!({ "solo_s": 0 }), 23);
        let at = table(start, &[ALICE]);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        assert_eq!(sketch.state_for(ALICE, 0, &at)["board"]["solo"], true);
        sketch
            .apply(ALICE, &json!({ "type": "choose", "index": 0 }), &at)
            .expect("choose");
        let later = table(start + Duration::from_secs(600), &[ALICE]);
        assert!(sketch.tick(&later).is_empty());
        assert_eq!(
            sketch.state_for(ALICE, 0, &later)["board"]["turn"]["deadline_ms"],
            Value::Null
        );
        assert_eq!(
            sketch.apply(ALICE, &json!({ "type": "guess", "text": "chat" }), &later),
            Err(GameError::WrongPhase)
        );
        sketch
            .apply(
                ALICE,
                &json!({ "type": "draw", "ops": [stroke("solo", 12)] }),
                &later,
            )
            .expect("draw");
        sketch
            .apply(ALICE, &json!({ "type": "finish" }), &later)
            .expect("finish");
        assert_eq!(
            sketch.state_for(ALICE, 0, &later)["board"]["turn"]["stage"],
            "recap"
        );
        assert!(sketch
            .tick(&table(start + Duration::from_secs(900), &[ALICE]))
            .is_empty());
        sketch
            .apply(ALICE, &json!({ "type": "next" }), &later)
            .expect("next");
        assert_eq!(
            sketch.state_for(ALICE, 0, &later)["board"]["turn"]["stage"],
            "choosing"
        );
        let stopped = sketch
            .apply(ALICE, &json!({ "type": "stop" }), &later)
            .expect("stop");
        assert!(stopped.contains(&GameEffect::Phase(ActivityPhase::Finished)));
        assert!(!stopped
            .iter()
            .any(|effect| matches!(effect, GameEffect::Concluded(_))));
        assert_eq!(sketch.state_for(ALICE, 0, &later)["phase"], "match_over");
    }

    #[test]
    fn a_lobby_joined_before_the_start_becomes_multiplayer() {
        let mut sketch = Sketch::seeded(&json!({}), 29);
        let at = table(Instant::now(), &[ALICE, BOB]);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        assert_eq!(sketch.state_for(BOB, 0, &at)["board"]["solo"], false);
        assert_eq!(
            sketch.state_for(BOB, 0, &at)["board"]["order"],
            json!([ALICE, BOB])
        );
    }

    #[test]
    fn every_player_draws_once_per_round_then_a_podium_and_a_card_close_the_game() {
        let mut now = Instant::now();
        let mut sketch = game(json!({ "rounds": 2, "hints": 0 }), 31);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &crowd(now))
            .expect("start");
        let mut drawers = Vec::new();
        let mut concluded = None;
        for _ in 0..40 {
            if let Some(turn) = sketch.turn.as_ref() {
                if turn.stage == Stage::Choosing
                    && drawers.last() != Some(&(turn.number, turn.drawer))
                {
                    drawers.push((turn.number, turn.drawer));
                }
            }
            now += Duration::from_secs(91);
            for effect in sketch.tick(&crowd(now)) {
                if let GameEffect::Concluded(summary) = effect {
                    concluded = Some(summary);
                }
            }
            if sketch.phase == Phase::Over {
                break;
            }
        }
        let order: Vec<UserId> = drawers.iter().map(|(_, drawer)| *drawer).collect();
        assert_eq!(order, vec![ALICE, BOB, CAROL, ALICE, BOB, CAROL]);
        let summary = concluded.expect("a result card");
        assert_eq!(summary["kind"], "sketch");
        assert_eq!(summary["turns"], 6);
        assert_eq!(summary["ranking"].as_array().map(Vec::len), Some(3));
        let rematch = sketch
            .apply(ALICE, &json!({ "type": "rematch" }), &crowd(now))
            .expect("rematch");
        assert!(rematch.contains(&GameEffect::Phase(ActivityPhase::Playing)));
        assert_eq!(sketch.match_no, 2);
    }

    #[test]
    fn the_guess_feed_has_its_own_cap_and_a_find_always_lands() {
        let start = Instant::now();
        let mut sketch = game(json!({}), 37);
        let at = crowd(start);
        sketch
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        sketch
            .apply(ALICE, &json!({ "type": "choose", "index": 0 }), &at)
            .expect("choose");
        for index in 0..FEED_MAX {
            sketch
                .apply(
                    BOB,
                    &json!({ "type": "guess", "text": format!("essai {index}") }),
                    &at,
                )
                .expect("guess");
        }
        assert_eq!(
            sketch.apply(BOB, &json!({ "type": "guess", "text": "encore" }), &at),
            Err(GameError::CanvasFull)
        );
        sketch
            .apply(
                ALICE,
                &json!({ "type": "draw", "ops": [stroke("still", 5)] }),
                &at,
            )
            .expect("draw");
        let word = word_of(&sketch, &at);
        assert_eq!(
            sketch.apply(CAROL, &json!({ "type": "guess", "text": word }), &at),
            Ok(vec![GameEffect::Public])
        );
    }
}
