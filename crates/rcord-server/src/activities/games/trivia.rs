use super::clock::millis;
use super::{scored, GameEffect, GameEngine, Table};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::SeedableRng;
use rcord_proto::activity::{ActivityPhase, GameError, QUIZ_IMPORT_MAX_BYTES};
use rcord_proto::ids::UserId;
use rcord_proto::wordplay::fold_guess;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const KIND: &str = "trivia";
pub const COUNT_CHOICES: [u8; 4] = [5, 10, 15, 20];
pub const ANSWER_CHOICES: [u8; 2] = [15, 20];
pub const CHOICES: usize = 4;
pub const REVEAL_TIME: Duration = Duration::from_secs(6);
pub const STANDINGS_TIME: Duration = Duration::from_secs(4);
pub const POINTS_MAX: f64 = 1_000.0;
pub const STREAK_STEP: u32 = 100;
pub const STREAK_MAX: u32 = 500;
pub const IMPORT_QUESTIONS_MAX: usize = 50;
pub const TITLE_MAX: usize = 80;
pub const QUESTION_MAX: usize = 200;
pub const CHOICE_MAX: usize = 80;
pub const EXPLANATION_MAX: usize = 300;
pub const SOURCE_MAX: usize = 200;
pub const CATEGORY_MAX: usize = 40;
pub const DEFAULT_TITLE: &str = "Quiz importé";

const BANK_SOURCE: &str = include_str!("../../../../../data/games/trivia_fr.json");

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Category {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub category: String,
    pub question: String,
    pub choices: Vec<String>,
    pub answer: usize,
    #[serde(default)]
    pub explanation: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Deserialize)]
struct BankFile {
    categories: Vec<Category>,
    questions: Vec<Question>,
}

pub struct Bank {
    pub categories: Vec<Category>,
    pub questions: Vec<Question>,
}

pub fn bank() -> &'static Bank {
    static BANK: OnceLock<Bank> = OnceLock::new();
    BANK.get_or_init(|| match serde_json::from_str::<BankFile>(BANK_SOURCE) {
        Ok(file) => Bank {
            categories: file.categories,
            questions: file.questions,
        },
        Err(_) => Bank {
            categories: Vec::new(),
            questions: Vec::new(),
        },
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quiz {
    pub title: String,
    pub questions: Vec<Question>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportProblem {
    pub code: &'static str,
    pub question: Option<usize>,
}

impl ImportProblem {
    const fn file(code: &'static str) -> Self {
        Self {
            code,
            question: None,
        }
    }

    const fn at(code: &'static str, index: usize) -> Self {
        Self {
            code,
            question: Some(index + 1),
        }
    }
}

fn markup(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(2).any(|pair| {
        pair[0] == b'<' && (pair[1].is_ascii_alphabetic() || matches!(pair[1], b'/' | b'!' | b'?'))
    })
}

fn plain(text: &str, min: usize, max: usize) -> Result<String, &'static str> {
    if text
        .chars()
        .any(|letter| letter.is_control() && letter != '\n')
    {
        return Err("control");
    }
    if markup(text) {
        return Err("html");
    }
    let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let length = cleaned.chars().count();
    if length < min {
        return Err("empty");
    }
    if length > max {
        return Err("too_long");
    }
    Ok(cleaned)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportFile {
    #[serde(default)]
    title: Option<String>,
    questions: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportQuestion {
    question: String,
    choices: Vec<String>,
    answer: i64,
    #[serde(default)]
    explanation: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    category: Option<String>,
}

pub fn parse_import(raw: &str) -> Result<Quiz, ImportProblem> {
    if raw.len() > QUIZ_IMPORT_MAX_BYTES {
        return Err(ImportProblem::file("too_large"));
    }
    let root: Value = serde_json::from_str(raw).map_err(|_| ImportProblem::file("json"))?;
    let file: ImportFile =
        serde_json::from_value(root).map_err(|_| ImportProblem::file("schema"))?;
    let title = match file.title {
        Some(title) => plain(&title, 1, TITLE_MAX).map_err(ImportProblem::file)?,
        None => DEFAULT_TITLE.to_string(),
    };
    if file.questions.is_empty() || file.questions.len() > IMPORT_QUESTIONS_MAX {
        return Err(ImportProblem::file("count"));
    }
    let mut questions = Vec::with_capacity(file.questions.len());
    for (index, value) in file.questions.into_iter().enumerate() {
        let item: ImportQuestion =
            serde_json::from_value(value).map_err(|_| ImportProblem::at("schema", index))?;
        let question = plain(&item.question, 1, QUESTION_MAX)
            .map_err(|code| ImportProblem::at(code, index))?;
        if item.choices.len() != CHOICES {
            return Err(ImportProblem::at("choices", index));
        }
        let mut choices = Vec::with_capacity(CHOICES);
        let mut folded: Vec<String> = Vec::with_capacity(CHOICES);
        for choice in &item.choices {
            let cleaned =
                plain(choice, 1, CHOICE_MAX).map_err(|code| ImportProblem::at(code, index))?;
            let key = fold_guess(&cleaned);
            if folded.contains(&key) {
                return Err(ImportProblem::at("duplicate_choice", index));
            }
            folded.push(key);
            choices.push(cleaned);
        }
        let answer = usize::try_from(item.answer)
            .ok()
            .filter(|answer| *answer < CHOICES)
            .ok_or(ImportProblem::at("answer", index))?;
        let explanation = match item.explanation {
            Some(text) if !text.trim().is_empty() => {
                plain(&text, 1, EXPLANATION_MAX).map_err(|code| ImportProblem::at(code, index))?
            }
            _ => String::new(),
        };
        let source = match item.source {
            Some(text) if !text.trim().is_empty() => {
                plain(&text, 1, SOURCE_MAX).map_err(|code| ImportProblem::at(code, index))?
            }
            _ => String::new(),
        };
        let category = match item.category {
            Some(text) if !text.trim().is_empty() => {
                plain(&text, 1, CATEGORY_MAX).map_err(|code| ImportProblem::at(code, index))?
            }
            _ => String::new(),
        };
        questions.push(Question {
            id: format!("import-{}", index + 1),
            category,
            question,
            choices,
            answer,
            explanation,
            source,
        });
    }
    Ok(Quiz { title, questions })
}

const fn default_count() -> u8 {
    10
}

const fn default_answer() -> u8 {
    20
}

const fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Bank,
    Import,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriviaOptions {
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default = "default_count")]
    pub count: u8,
    #[serde(default = "default_answer")]
    pub answer_s: u8,
    #[serde(default)]
    pub source: Source,
    #[serde(default = "yes")]
    pub announce: bool,
    #[serde(default = "yes")]
    pub review: bool,
}

impl Default for TriviaOptions {
    fn default() -> Self {
        Self {
            categories: Vec::new(),
            count: default_count(),
            answer_s: default_answer(),
            source: Source::Bank,
            announce: true,
            review: true,
        }
    }
}

impl TriviaOptions {
    fn valid(&self) -> bool {
        let known = &bank().categories;
        COUNT_CHOICES.contains(&self.count)
            && ANSWER_CHOICES.contains(&self.answer_s)
            && self.categories.len() <= known.len()
            && self
                .categories
                .iter()
                .all(|id| known.iter().any(|category| category.id == *id))
    }

    fn parse(value: &Value) -> Option<Self> {
        let mut value = value.clone();
        if let Some(object) = value.as_object_mut() {
            object.remove("import");
        }
        let options: Self = serde_json::from_value(value).ok()?;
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
    Question,
    Reveal,
    Standings,
}

impl Stage {
    const fn name(self) -> &'static str {
        match self {
            Self::Question => "question",
            Self::Reveal => "reveal",
            Self::Standings => "standings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Round {
    Bank,
    Import,
    Review,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    question: Question,
    order: [usize; CHOICES],
}

impl Asked {
    fn correct(&self) -> usize {
        self.order
            .iter()
            .position(|original| *original == self.question.answer)
            .unwrap_or(0)
    }

    fn shown(&self) -> Vec<&str> {
        self.order
            .iter()
            .map(|original| self.question.choices[*original].as_str())
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Answer {
    choice: usize,
    elapsed: Duration,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Player {
    score: u32,
    correct: u32,
    answered: u32,
    streak: u32,
    best_streak: u32,
    last_gain: u32,
    last_bonus: u32,
    last_correct: bool,
}

pub struct Trivia {
    options: TriviaOptions,
    imported: Option<Quiz>,
    phase: Phase,
    solo: bool,
    match_no: u32,
    round: Round,
    asked: Vec<Asked>,
    index: usize,
    stage: Stage,
    opened: Instant,
    deadline: Option<Instant>,
    answers: HashMap<UserId, Answer>,
    players: Vec<(UserId, Player)>,
    missed: Vec<Question>,
    counter: u64,
    rng: StdRng,
}

fn points_for(elapsed: Duration, limit: Duration) -> u32 {
    let ratio = (elapsed.as_secs_f64() / limit.as_secs_f64().max(0.001)).clamp(0.0, 1.0);
    let points = (POINTS_MAX * (1.0 - ratio / 2.0)).round();
    u32::try_from(points as i64).unwrap_or(0)
}

fn streak_bonus(streak: u32) -> u32 {
    if streak < 2 {
        0
    } else {
        (STREAK_STEP * (streak - 1)).min(STREAK_MAX)
    }
}

impl Trivia {
    pub fn new(settings: &Value) -> Self {
        Self {
            options: TriviaOptions::parse(settings).unwrap_or_default(),
            imported: None,
            phase: Phase::Lobby,
            solo: false,
            match_no: 0,
            round: Round::Bank,
            asked: Vec::new(),
            index: 0,
            stage: Stage::Question,
            opened: Instant::now(),
            deadline: None,
            answers: HashMap::new(),
            players: Vec::new(),
            missed: Vec::new(),
            counter: 0,
            rng: StdRng::from_entropy(),
        }
    }

    #[cfg(test)]
    pub fn seeded(settings: &Value, seed: u64) -> Self {
        let mut trivia = Self::new(settings);
        trivia.rng = StdRng::seed_from_u64(seed);
        trivia
    }

    fn limit(&self) -> Duration {
        Duration::from_secs(u64::from(self.options.answer_s))
    }

    fn options_value(&self) -> Value {
        let mut value = serde_json::to_value(&self.options).unwrap_or(Value::Null);
        if let Some(object) = value.as_object_mut() {
            object.insert(
                "import".into(),
                self.imported.as_ref().map_or(
                    Value::Null,
                    |quiz| json!({ "title": quiz.title, "count": quiz.questions.len() }),
                ),
            );
        }
        value
    }

    fn player_mut(&mut self, user_id: UserId) -> &mut Player {
        if let Some(index) = self.players.iter().position(|(id, _)| *id == user_id) {
            return &mut self.players[index].1;
        }
        self.players.push((user_id, Player::default()));
        let last = self.players.len() - 1;
        &mut self.players[last].1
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
        let mut ranked: Vec<(usize, &(UserId, Player))> = self.players.iter().enumerate().collect();
        ranked.sort_by(|(left_index, left), (right_index, right)| {
            right
                .1
                .score
                .cmp(&left.1.score)
                .then(left_index.cmp(right_index))
        });
        let mut rank = 0;
        let mut previous = None;
        ranked
            .iter()
            .enumerate()
            .map(|(position, (_, (user_id, player)))| {
                if previous != Some(player.score) {
                    rank = position + 1;
                    previous = Some(player.score);
                }
                json!({
                    "user_id": user_id,
                    "score": player.score,
                    "correct": player.correct,
                    "answered": player.answered,
                    "streak": player.streak,
                    "best_streak": player.best_streak,
                    "gain": player.last_gain,
                    "bonus": player.last_bonus,
                    "last_correct": player.last_correct,
                    "rank": rank,
                })
            })
            .collect()
    }

    fn draw_bank(&mut self) -> Vec<Question> {
        let wanted = &self.options.categories;
        let mut pool: Vec<Question> = bank()
            .questions
            .iter()
            .filter(|question| wanted.is_empty() || wanted.contains(&question.category))
            .cloned()
            .collect();
        pool.shuffle(&mut self.rng);
        pool.truncate(usize::from(self.options.count));
        pool
    }

    fn ask(&mut self, questions: Vec<Question>, round: Round, table: &Table) {
        let mut asked = Vec::with_capacity(questions.len());
        for question in questions {
            let mut order = [0, 1, 2, 3];
            order.shuffle(&mut self.rng);
            asked.push(Asked { question, order });
        }
        self.asked = asked;
        self.round = round;
        self.index = 0;
        self.missed.clear();
        self.players = Self::present(table)
            .into_iter()
            .map(|user_id| (user_id, Player::default()))
            .collect();
        self.solo = self.players.len() == 1;
        self.match_no += 1;
        self.phase = Phase::Playing;
        self.open_question(table.now);
    }

    fn open_question(&mut self, now: Instant) {
        self.counter += 1;
        self.stage = Stage::Question;
        self.opened = now;
        self.deadline = Some(now + self.limit());
        self.answers.clear();
    }

    fn reveal(&mut self, table: &Table) -> Vec<GameEffect> {
        if self.stage != Stage::Question {
            return Vec::new();
        }
        let Some(asked) = self.asked.get(self.index).cloned() else {
            return Vec::new();
        };
        let correct = asked.correct();
        let limit = self.limit();
        let mut anyone_missed = false;
        let ids: Vec<UserId> = self.players.iter().map(|(user_id, _)| *user_id).collect();
        for user_id in ids {
            let answer = self.answers.get(&user_id).copied();
            let player = self.player_mut(user_id);
            player.last_gain = 0;
            player.last_bonus = 0;
            player.last_correct = false;
            match answer {
                Some(answer) if answer.choice == correct => {
                    player.answered += 1;
                    player.correct += 1;
                    player.streak += 1;
                    player.best_streak = player.best_streak.max(player.streak);
                    let bonus = streak_bonus(player.streak);
                    let gain = points_for(answer.elapsed, limit);
                    player.last_gain = gain;
                    player.last_bonus = bonus;
                    player.last_correct = true;
                    player.score += gain + bonus;
                }
                Some(_) => {
                    player.answered += 1;
                    player.streak = 0;
                    anyone_missed = true;
                }
                None => {
                    player.streak = 0;
                    anyone_missed = true;
                }
            }
        }
        if anyone_missed {
            self.missed.push(asked.question);
        }
        self.stage = Stage::Reveal;
        self.deadline = (!self.solo).then(|| table.now + REVEAL_TIME);
        vec![GameEffect::Public]
    }

    fn proceed(&mut self, table: &Table) -> Vec<GameEffect> {
        match self.stage {
            Stage::Question => self.reveal(table),
            Stage::Reveal if !self.solo && self.index + 1 < self.asked.len() => {
                self.stage = Stage::Standings;
                self.deadline = Some(table.now + STANDINGS_TIME);
                vec![GameEffect::Public]
            }
            Stage::Reveal | Stage::Standings => {
                if self.index + 1 < self.asked.len() {
                    self.index += 1;
                    self.open_question(table.now);
                    vec![GameEffect::Public]
                } else {
                    self.finish(table)
                }
            }
        }
    }

    fn finish(&mut self, table: &Table) -> Vec<GameEffect> {
        self.phase = Phase::Over;
        self.deadline = None;
        let mut effects = vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Finished),
        ];
        if self.players.iter().any(|(_, player)| player.answered > 0) {
            let entries: Vec<(UserId, i64)> = if self.solo {
                Vec::new()
            } else {
                self.players
                    .iter()
                    .map(|(user_id, player)| (*user_id, i64::from(player.score)))
                    .collect()
            };
            effects.extend(GameEffect::concluded(
                self.summary_value(table),
                self.options.announce,
                scored(&entries),
            ));
        }
        effects
    }

    fn summary_value(&self, table: &Table) -> Value {
        json!({
            "kind": KIND,
            "match": self.match_no,
            "solo": self.solo,
            "source": self.round,
            "title": self.imported.as_ref().filter(|_| self.round == Round::Import).map(|quiz| quiz.title.clone()),
            "questions": self.asked.len(),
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
            .and_then(TriviaOptions::parse)
            .ok_or(GameError::InvalidOptions)?;
        if options.source == Source::Import && self.imported.is_none() {
            return Err(GameError::InvalidOptions);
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
        review: bool,
    ) -> Result<Vec<GameEffect>, GameError> {
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        if !matches!(self.phase, Phase::Lobby | Phase::Over)
            || (review && self.phase != Phase::Over)
        {
            return Err(GameError::WrongPhase);
        }
        let host_ready = table
            .members
            .iter()
            .any(|member| member.user_id == table.host_id && member.player && member.connected);
        if !host_ready {
            return Err(GameError::NotAPlayer);
        }
        let (questions, round) = if review {
            if !self.options.review {
                return Err(GameError::Disabled);
            }
            if self.missed.is_empty() {
                return Err(GameError::NothingToReview);
            }
            let mut missed = self.missed.clone();
            missed.shuffle(&mut self.rng);
            (missed, Round::Review)
        } else if self.options.source == Source::Import {
            let mut questions = self
                .imported
                .as_ref()
                .map(|quiz| quiz.questions.clone())
                .ok_or(GameError::InvalidOptions)?;
            questions.shuffle(&mut self.rng);
            (questions, Round::Import)
        } else {
            (self.draw_bank(), Round::Bank)
        };
        if questions.is_empty() {
            return Err(GameError::InvalidOptions);
        }
        self.ask(questions, round, table);
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Playing),
        ])
    }

    fn answer(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if self.phase != Phase::Playing || self.stage != Stage::Question {
            return Err(GameError::WrongPhase);
        }
        if !table.is_player(user_id) {
            return Err(GameError::NotAPlayer);
        }
        if self.deadline.is_some_and(|deadline| table.now >= deadline) {
            return Err(GameError::WrongPhase);
        }
        if self.answers.contains_key(&user_id) {
            return Err(GameError::AlreadyAnswered);
        }
        let choice = action
            .get("choice")
            .and_then(Value::as_u64)
            .and_then(|choice| usize::try_from(choice).ok())
            .filter(|choice| *choice < CHOICES)
            .ok_or(GameError::Malformed)?;
        self.player_mut(user_id);
        self.answers.insert(
            user_id,
            Answer {
                choice,
                elapsed: table.now.saturating_duration_since(self.opened),
            },
        );
        let present = Self::present(table);
        let everyone = present
            .iter()
            .all(|player| self.answers.contains_key(player));
        if everyone {
            return Ok(self.reveal(table));
        }
        Ok(vec![GameEffect::Public])
    }

    fn next(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        if self.phase != Phase::Playing || self.stage == Stage::Question {
            return Err(GameError::WrongPhase);
        }
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        Ok(self.proceed(table))
    }

    fn stop(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        if user_id != table.host_id {
            return Err(GameError::NotHost);
        }
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        let mut effects = self.reveal(table);
        effects.extend(self.finish(table));
        Ok(effects)
    }

    fn clear_import(
        &mut self,
        user_id: UserId,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        self.host_lobby(user_id, table)?;
        if self.imported.is_none() {
            return Err(GameError::NothingPending);
        }
        self.imported = None;
        self.options.source = Source::Bank;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Settings(self.options_value()),
        ])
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
        self.asked.clear();
        self.players.clear();
        self.answers.clear();
        self.missed.clear();
        self.counter += 1;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Lobby),
        ])
    }

    fn question_value(&self, viewer: UserId, table: &Table) -> Value {
        let Some(asked) = self.asked.get(self.index) else {
            return Value::Null;
        };
        let revealed = self.stage != Stage::Question || self.phase == Phase::Over;
        let categories = &bank().categories;
        let category = categories
            .iter()
            .find(|category| category.id == asked.question.category)
            .map_or_else(
                || {
                    if asked.question.category.is_empty() {
                        Value::Null
                    } else {
                        json!({ "id": "import", "name": asked.question.category })
                    }
                },
                |category| json!({ "id": category.id, "name": category.name }),
            );
        let reveal = revealed.then(|| {
            let mut counts = [0usize; CHOICES];
            for answer in self.answers.values() {
                counts[answer.choice] += 1;
            }
            json!({
                "answer": asked.correct(),
                "counts": counts,
                "explanation": asked.question.explanation,
                "source": asked.question.source,
            })
        });
        json!({
            "id": asked.question.id,
            "number": self.index + 1,
            "total": self.asked.len(),
            "text": asked.question.question,
            "category": category,
            "choices": asked.shown(),
            "your_choice": self.answers.get(&viewer).map(|answer| answer.choice),
            "answered": self.answers.len(),
            "players": Self::present(table).len(),
            "reveal": reveal,
        })
    }

    fn body(&self, viewer: UserId, table: &Table) -> Value {
        let now = table.now;
        let categories: Vec<Value> = bank()
            .categories
            .iter()
            .map(|category| {
                let size = bank()
                    .questions
                    .iter()
                    .filter(|question| question.category == category.id)
                    .count();
                json!({ "id": category.id, "name": category.name, "size": size })
            })
            .collect();
        json!({
            "solo": self.solo,
            "stage": self.stage.name(),
            "source": self.round,
            "title": self.imported.as_ref().filter(|_| self.round == Round::Import).map(|quiz| quiz.title.clone()),
            "question": if self.phase == Phase::Lobby { Value::Null } else { self.question_value(viewer, table) },
            "deadline_ms": self.deadline.map(|deadline| millis(deadline.saturating_duration_since(now))),
            "limit_ms": millis(self.limit()),
            "ranking": self.ranking(),
            "categories": categories,
            "review": {
                "enabled": self.options.review,
                "count": self.missed.len(),
            },
            "limits": {
                "import_bytes": QUIZ_IMPORT_MAX_BYTES,
                "import_questions": IMPORT_QUESTIONS_MAX,
                "title": TITLE_MAX,
                "question": QUESTION_MAX,
                "choice": CHOICE_MAX,
                "explanation": EXPLANATION_MAX,
                "source": SOURCE_MAX,
            },
        })
    }
}

impl GameEngine for Trivia {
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
            "start" | "rematch" => self.start(user_id, table, false),
            "review" => self.start(user_id, table, true),
            "answer" => self.answer(user_id, action, table),
            "next" => self.next(user_id, table),
            "stop" => self.stop(user_id, table),
            "import_clear" => self.clear_import(user_id, table),
            "lobby" => self.back_to_lobby(user_id, table),
            _ => Err(GameError::Malformed),
        }
    }

    fn state_for(&self, viewer: UserId, journal_from: usize, table: &Table) -> Value {
        json!({
            "kind": KIND,
            "phase": self.phase.name(),
            "options": self.options_value(),
            "match": self.match_no,
            "server_now": table.wall_ms,
            "board": self.body(viewer, table),
            "journal": { "round": self.counter, "from": journal_from.min(self.journal_len()), "entries": [] },
        })
    }

    fn tick(&mut self, table: &Table) -> Vec<GameEffect> {
        if self.phase != Phase::Playing {
            return Vec::new();
        }
        if self.deadline.is_some_and(|deadline| table.now >= deadline) {
            return self.proceed(table);
        }
        Vec::new()
    }

    fn roster(&mut self, table: &Table) -> Vec<GameEffect> {
        if self.phase != Phase::Playing {
            return Vec::new();
        }
        let present = Self::present(table);
        if present.is_empty() {
            return self.finish(table);
        }
        let mut effects = Vec::new();
        let mut joined = false;
        for user_id in &present {
            if !self.players.iter().any(|(id, _)| id == user_id) {
                self.player_mut(*user_id);
                joined = true;
            }
        }
        if joined {
            effects.push(GameEffect::Public);
        }
        if self.stage == Stage::Question
            && present
                .iter()
                .all(|player| self.answers.contains_key(player))
        {
            effects.extend(self.reveal(table));
        }
        effects
    }

    fn journal_len(&self) -> usize {
        0
    }

    fn journal_key(&self) -> u64 {
        self.counter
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
        self.phase == Phase::Playing && self.players.iter().any(|(id, _)| *id == user_id)
    }

    fn import(
        &mut self,
        user_id: UserId,
        raw: &str,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        self.host_lobby(user_id, table)?;
        let quiz = parse_import(raw).map_err(|_| GameError::InvalidOptions)?;
        self.imported = Some(quiz);
        self.options.source = Source::Import;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Settings(self.options_value()),
        ])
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

    fn quiz_json(count: usize) -> String {
        let questions: Vec<Value> = (0..count)
            .map(|index| {
                json!({
                    "question": format!("Question numéro {index} ?"),
                    "choices": [format!("Bonne {index}"), "Faux un", "Faux deux", "Faux trois"],
                    "answer": 0,
                    "explanation": format!("Explication secrète {index}"),
                    "source": "Manuel de test",
                    "category": "Maison",
                })
            })
            .collect();
        json!({ "title": "Mon quiz", "questions": questions }).to_string()
    }

    fn current(trivia: &Trivia) -> &Asked {
        &trivia.asked[trivia.index]
    }

    fn correct_choice(trivia: &Trivia) -> usize {
        current(trivia).correct()
    }

    fn wrong_choice(trivia: &Trivia) -> usize {
        (correct_choice(trivia) + 1) % CHOICES
    }

    fn answer(
        trivia: &mut Trivia,
        user: UserId,
        choice: usize,
        at: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        trivia.apply(user, &json!({ "type": "answer", "choice": choice }), at)
    }

    fn right(trivia: &mut Trivia, user: UserId, at: &Table) -> Result<Vec<GameEffect>, GameError> {
        let choice = correct_choice(trivia);
        answer(trivia, user, choice, at)
    }

    fn wrong(trivia: &mut Trivia, user: UserId, at: &Table) -> Result<Vec<GameEffect>, GameError> {
        let choice = wrong_choice(trivia);
        answer(trivia, user, choice, at)
    }

    fn started(players: &[UserId], options: Value, seed: u64, now: Instant) -> Trivia {
        let mut trivia = Trivia::seeded(&options, seed);
        trivia
            .apply(ALICE, &json!({ "type": "start" }), &table(now, players))
            .expect("start");
        trivia
    }

    #[test]
    fn the_bank_holds_six_categories_of_twenty_five_sourced_questions() {
        let bank = bank();
        assert_eq!(bank.categories.len(), 6);
        assert_eq!(bank.questions.len(), 150);
        let mut ids: Vec<&str> = Vec::new();
        for category in &bank.categories {
            let size = bank
                .questions
                .iter()
                .filter(|question| question.category == category.id)
                .count();
            assert_eq!(size, 25, "{}", category.id);
        }
        for question in &bank.questions {
            assert!(!ids.contains(&question.id.as_str()), "{}", question.id);
            ids.push(&question.id);
            assert_eq!(question.choices.len(), CHOICES, "{}", question.id);
            assert!(question.answer < CHOICES, "{}", question.id);
            let mut folded: Vec<String> = question
                .choices
                .iter()
                .map(|choice| fold_guess(choice))
                .collect();
            folded.sort();
            folded.dedup();
            assert_eq!(folded.len(), CHOICES, "{}", question.id);
            assert_eq!(
                plain(&question.question, 1, QUESTION_MAX).as_deref(),
                Ok(question.question.as_str())
            );
            assert!(
                plain(&question.explanation, 1, EXPLANATION_MAX).is_ok(),
                "{}",
                question.id
            );
            assert!(
                plain(&question.source, 1, SOURCE_MAX).is_ok(),
                "{}",
                question.id
            );
            for choice in &question.choices {
                assert!(plain(choice, 1, CHOICE_MAX).is_ok(), "{}", question.id);
            }
        }
        let positions: Vec<usize> = (0..CHOICES)
            .map(|position| {
                bank.questions
                    .iter()
                    .filter(|question| question.answer == position)
                    .count()
            })
            .collect();
        assert!(positions.iter().all(|count| *count >= 30), "{positions:?}");
    }

    #[test]
    fn an_import_is_checked_field_by_field_with_numbered_errors() {
        let quiz = parse_import(&quiz_json(3)).expect("valid");
        assert_eq!(quiz.title, "Mon quiz");
        assert_eq!(quiz.questions.len(), 3);
        assert_eq!(quiz.questions[2].id, "import-3");
        let untitled = parse_import(
            r#"{"questions":[{"question":"Q ?","choices":["a","b","c","d"],"answer":3}]}"#,
        )
        .expect("minimal");
        assert_eq!(untitled.title, DEFAULT_TITLE);
        assert_eq!(untitled.questions[0].explanation, "");
        let one = |question: Value| {
            json!({ "questions": [ { "question": "Ok ?", "choices": ["a", "b", "c", "d"], "answer": 0 }, question ] }).to_string()
        };
        let cases: Vec<(String, &str, Option<usize>)> = vec![
            ("{".into(), "json", None),
            ("[]".into(), "schema", None),
            (r#"{"questions":[],"extra":1}"#.into(), "schema", None),
            (r#"{"questions":[]}"#.into(), "count", None),
            (quiz_json(IMPORT_QUESTIONS_MAX + 1), "count", None),
            (
                r#"{"title":"<b>x</b>","questions":[]}"#.into(),
                "html",
                None,
            ),
            (
                one(json!({ "question": "Q ?", "choices": ["a", "b", "c"], "answer": 0 })),
                "choices",
                Some(2),
            ),
            (
                one(
                    json!({ "question": "Q ?", "choices": ["Paris", "paris ", "c", "d"], "answer": 0 }),
                ),
                "duplicate_choice",
                Some(2),
            ),
            (
                one(json!({ "question": "Q ?", "choices": ["a", "b", "c", "d"], "answer": 4 })),
                "answer",
                Some(2),
            ),
            (
                one(json!({ "question": "Q ?", "choices": ["a", "b", "c", "d"], "answer": -1 })),
                "answer",
                Some(2),
            ),
            (
                one(json!({ "question": "Q ?", "choices": ["a", "b", "c", "d"] })),
                "schema",
                Some(2),
            ),
            (
                one(
                    json!({ "question": "Q ?", "choices": ["a", "b", "c", "d"], "answer": 0, "image": "x" }),
                ),
                "schema",
                Some(2),
            ),
            (
                one(
                    json!({ "question": "<img src=x>", "choices": ["a", "b", "c", "d"], "answer": 0 }),
                ),
                "html",
                Some(2),
            ),
            (
                one(
                    json!({ "question": "Q\u{0007} ?", "choices": ["a", "b", "c", "d"], "answer": 0 }),
                ),
                "control",
                Some(2),
            ),
            (
                one(json!({ "question": "   ", "choices": ["a", "b", "c", "d"], "answer": 0 })),
                "empty",
                Some(2),
            ),
            (
                one(
                    json!({ "question": "q".repeat(QUESTION_MAX + 1), "choices": ["a", "b", "c", "d"], "answer": 0 }),
                ),
                "too_long",
                Some(2),
            ),
            (
                one(
                    json!({ "question": "Q ?", "choices": ["a", "b", "c", "d"], "answer": 0, "source": "s".repeat(SOURCE_MAX + 1) }),
                ),
                "too_long",
                Some(2),
            ),
        ];
        for (raw, code, question) in cases {
            assert_eq!(
                parse_import(&raw),
                Err(ImportProblem { code, question }),
                "{raw}"
            );
        }
        let padded = format!("{}{}", quiz_json(1), " ".repeat(QUIZ_IMPORT_MAX_BYTES));
        assert_eq!(parse_import(&padded), Err(ImportProblem::file("too_large")));
        assert!(parse_import("1 < 2 et 3 > 2").is_err());
        assert_eq!(
            parse_import(&one(json!({ "question": "Est-ce que 1 < 2 ?", "choices": ["a", "b", "c", "d"], "answer": 0 }))).map(|quiz| quiz.questions[1].question.clone()),
            Ok("Est-ce que 1 < 2 ?".to_string())
        );
    }

    #[test]
    fn the_answer_explanation_and_source_stay_on_the_server_until_the_reveal() {
        let start = Instant::now();
        let players = [ALICE, BOB, CAROL];
        let mut trivia = started(&players, json!({ "count": 5 }), 3, start);
        let at = table(start, &players);
        let secret = |trivia: &Trivia| {
            let question = &current(trivia).question;
            (question.explanation.clone(), question.source.clone())
        };
        for _ in 0..5 {
            let (explanation, source) = secret(&trivia);
            right(&mut trivia, BOB, &at).expect("bob");
            for viewer in [ALICE, BOB, CAROL, DAVE] {
                let text = trivia.state_for(viewer, 0, &at).to_string();
                assert!(!text.contains(&explanation), "{text}");
                assert!(!text.contains(&source), "{text}");
                assert!(!text.contains("\"answer\":"), "{text}");
                assert!(!text.contains("\"counts\""), "{text}");
            }
            assert_eq!(
                trivia.state_for(BOB, 0, &at)["board"]["question"]["your_choice"],
                correct_choice(&trivia)
            );
            assert_eq!(
                trivia.state_for(CAROL, 0, &at)["board"]["question"]["your_choice"],
                Value::Null
            );
            assert_eq!(
                trivia.state_for(DAVE, 0, &at)["board"]["question"]["answered"],
                1
            );
            wrong(&mut trivia, ALICE, &at).expect("alice");
            let revealed = right(&mut trivia, CAROL, &at).expect("carol");
            assert!(revealed.contains(&GameEffect::Public));
            let view = trivia.state_for(DAVE, 0, &at)["board"]["question"].clone();
            assert_eq!(view["reveal"]["answer"], correct_choice(&trivia));
            assert_eq!(view["reveal"]["explanation"], explanation.as_str());
            assert_eq!(
                view["reveal"]["counts"]
                    .as_array()
                    .map(|counts| counts.iter().filter_map(Value::as_u64).sum::<u64>()),
                Some(3)
            );
            trivia.next(ALICE, &at).ok();
            trivia.next(ALICE, &at).ok();
        }
        assert_eq!(trivia.phase, Phase::Over);
    }

    #[test]
    fn the_choices_are_shuffled_but_the_correct_one_follows_its_text() {
        let start = Instant::now();
        let mut positions = [0usize; CHOICES];
        for seed in 0..20 {
            let trivia = started(&[ALICE], json!({ "count": 20 }), seed, start);
            for asked in &trivia.asked {
                let original = &asked.question.choices[asked.question.answer];
                assert_eq!(asked.shown()[asked.correct()], original.as_str());
                let mut shown: Vec<&str> = asked.shown();
                shown.sort_unstable();
                let mut expected: Vec<&str> =
                    asked.question.choices.iter().map(String::as_str).collect();
                expected.sort_unstable();
                assert_eq!(shown, expected);
                positions[asked.correct()] += 1;
            }
        }
        assert!(positions.iter().all(|count| *count > 60), "{positions:?}");
        let first = started(&[ALICE], json!({ "count": 20 }), 1, start);
        let second = started(&[ALICE], json!({ "count": 20 }), 2, start);
        let ids = |trivia: &Trivia| {
            trivia
                .asked
                .iter()
                .map(|asked| asked.question.id.clone())
                .collect::<Vec<_>>()
        };
        assert_ne!(ids(&first), ids(&second));
    }

    #[test]
    fn categories_limit_the_drawn_questions() {
        let trivia = started(
            &[ALICE],
            json!({ "count": 20, "categories": ["sports", "arts"] }),
            5,
            Instant::now(),
        );
        assert_eq!(trivia.asked.len(), 20);
        assert!(trivia
            .asked
            .iter()
            .all(|asked| asked.question.category == "sports" || asked.question.category == "arts"));
        let mut lobby = Trivia::seeded(&json!({}), 1);
        let at = table(Instant::now(), &[ALICE]);
        for refused in [
            json!({ "count": 7 }),
            json!({ "answer_s": 30 }),
            json!({ "categories": ["cuisine"] }),
            json!({ "source": "import" }),
            json!({ "bonus": true }),
        ] {
            assert_eq!(
                lobby.apply(
                    ALICE,
                    &json!({ "type": "configure", "options": refused }),
                    &at
                ),
                Err(GameError::InvalidOptions),
                "{refused}"
            );
        }
    }

    #[test]
    fn speed_and_streaks_make_the_score() {
        let limit = Duration::from_secs(20);
        assert_eq!(points_for(Duration::ZERO, limit), 1_000);
        assert_eq!(points_for(Duration::from_secs(10), limit), 750);
        assert_eq!(points_for(limit, limit), 500);
        assert_eq!(points_for(Duration::from_secs(99), limit), 500);
        assert_eq!(
            (1..=8).map(streak_bonus).collect::<Vec<_>>(),
            vec![0, 100, 200, 300, 400, 500, 500, 500]
        );
        let start = Instant::now();
        let players = [ALICE, BOB];
        let mut trivia = started(&players, json!({ "count": 5, "answer_s": 20 }), 9, start);
        right(&mut trivia, ALICE, &table(start, &players)).expect("fast");
        right(
            &mut trivia,
            BOB,
            &table(start + Duration::from_secs(10), &players),
        )
        .expect("slow");
        let at = table(start + Duration::from_secs(10), &players);
        let score = |trivia: &Trivia, user: UserId| {
            trivia
                .players
                .iter()
                .find(|(id, _)| *id == user)
                .map(|(_, player)| player.clone())
                .expect("player")
        };
        assert_eq!(score(&trivia, ALICE).score, 1_000);
        assert_eq!(score(&trivia, BOB).score, 750);
        trivia.next(ALICE, &at).expect("standings");
        assert_eq!(trivia.stage, Stage::Standings);
        trivia.next(ALICE, &at).expect("next question");
        let second = at.now;
        right(&mut trivia, ALICE, &table(second, &players)).expect("streak");
        wrong(&mut trivia, BOB, &table(second, &players)).expect("miss");
        assert_eq!(score(&trivia, ALICE).score, 2_100);
        assert_eq!(score(&trivia, ALICE).last_bonus, 100);
        assert_eq!(score(&trivia, ALICE).best_streak, 2);
        assert_eq!(score(&trivia, BOB).streak, 0);
        assert_eq!(score(&trivia, BOB).answered, 2);
        assert_eq!(
            trivia.state_for(BOB, 0, &at)["board"]["ranking"][0]["user_id"],
            json!(ALICE)
        );
    }

    #[test]
    fn one_locked_answer_per_player_and_only_while_the_question_is_open() {
        let start = Instant::now();
        let players = [ALICE, BOB, CAROL];
        let at = table(start, &players);
        let mut trivia = started(&players, json!({ "count": 5, "answer_s": 15 }), 11, start);
        answer(&mut trivia, BOB, 0, &at).expect("first");
        assert_eq!(
            answer(&mut trivia, BOB, 1, &at),
            Err(GameError::AlreadyAnswered)
        );
        assert_eq!(
            answer(&mut trivia, DAVE, 0, &at),
            Err(GameError::NotAPlayer)
        );
        assert_eq!(
            answer(&mut trivia, CAROL, 4, &at),
            Err(GameError::Malformed)
        );
        assert_eq!(
            trivia.apply(CAROL, &json!({ "type": "answer", "choice": "A" }), &at),
            Err(GameError::Malformed)
        );
        assert_eq!(trivia.next(BOB, &at), Err(GameError::WrongPhase));
        let late = table(start + Duration::from_secs(15), &players);
        assert_eq!(
            answer(&mut trivia, CAROL, 0, &late),
            Err(GameError::WrongPhase)
        );
        let revealed = trivia.tick(&late);
        assert!(revealed.contains(&GameEffect::Public));
        assert_eq!(trivia.stage, Stage::Reveal);
        assert_eq!(trivia.next(BOB, &late), Err(GameError::NotHost));
        trivia.tick(&table(
            start + Duration::from_secs(15) + REVEAL_TIME,
            &players,
        ));
        assert_eq!(trivia.stage, Stage::Standings);
        trivia.tick(&table(
            start + Duration::from_secs(15) + REVEAL_TIME + STANDINGS_TIME,
            &players,
        ));
        assert_eq!(trivia.stage, Stage::Question);
        assert_eq!(trivia.index, 1);
    }

    #[test]
    fn a_player_leaving_mid_question_lets_the_others_see_the_answer() {
        let start = Instant::now();
        let players = [ALICE, BOB, CAROL];
        let mut trivia = started(&players, json!({ "count": 5 }), 13, start);
        answer(&mut trivia, ALICE, 0, &table(start, &players)).expect("alice");
        answer(&mut trivia, BOB, 0, &table(start, &players)).expect("bob");
        assert_eq!(trivia.stage, Stage::Question);
        let effects = trivia.roster(&table(start, &[ALICE, BOB]));
        assert!(effects.contains(&GameEffect::Public));
        assert_eq!(trivia.stage, Stage::Reveal);
        assert!(trivia.holds(CAROL));
        let ended = trivia.roster(&table(start, &[]));
        assert!(ended.contains(&GameEffect::Phase(ActivityPhase::Finished)));
    }

    #[test]
    fn a_solo_quiz_reveals_at_once_and_waits_for_the_player() {
        let start = Instant::now();
        let alone = table(start, &[ALICE]);
        let mut trivia = started(&[ALICE], json!({ "count": 5 }), 17, start);
        assert!(trivia.solo);
        let effects = right(&mut trivia, ALICE, &alone).expect("answer");
        assert!(effects.contains(&GameEffect::Public));
        assert_eq!(trivia.stage, Stage::Reveal);
        assert_eq!(trivia.deadline, None);
        assert!(trivia
            .tick(&table(start + Duration::from_secs(3_600), &[ALICE]))
            .is_empty());
        trivia.next(ALICE, &alone).expect("next");
        assert_eq!(trivia.stage, Stage::Question);
        let mut concluded = None;
        for _ in 1..5 {
            wrong(&mut trivia, ALICE, &alone).expect("answer");
            for effect in trivia.next(ALICE, &alone).expect("next") {
                if let GameEffect::Concluded(ending) = effect {
                    concluded = Some(ending.summary);
                }
            }
        }
        assert_eq!(trivia.phase, Phase::Over);
        let summary = concluded.expect("a result card");
        assert_eq!(summary["kind"], "trivia");
        assert_eq!(summary["ranking"][0]["correct"], 1);
        assert_eq!(summary["ranking"][0]["answered"], 5);
        let view = trivia.state_for(ALICE, 0, &alone);
        assert_eq!(view["board"]["review"]["count"], 4);
    }

    #[test]
    fn the_review_replays_only_the_missed_questions() {
        let start = Instant::now();
        let alone = table(start, &[ALICE]);
        let mut trivia = started(&[ALICE], json!({ "count": 5 }), 19, start);
        assert_eq!(
            trivia.apply(ALICE, &json!({ "type": "review" }), &alone),
            Err(GameError::WrongPhase)
        );
        let mut missed: Vec<String> = Vec::new();
        for number in 0..5 {
            let choice = if number % 2 == 0 {
                missed.push(current(&trivia).question.id.clone());
                wrong_choice(&trivia)
            } else {
                correct_choice(&trivia)
            };
            answer(&mut trivia, ALICE, choice, &alone).expect("answer");
            trivia.next(ALICE, &alone).expect("next");
        }
        trivia
            .apply(ALICE, &json!({ "type": "review" }), &alone)
            .expect("review");
        assert_eq!(trivia.round, Round::Review);
        let mut replayed: Vec<String> = trivia
            .asked
            .iter()
            .map(|asked| asked.question.id.clone())
            .collect();
        replayed.sort();
        missed.sort();
        assert_eq!(replayed, missed);
        assert_eq!(
            trivia.state_for(ALICE, 0, &alone)["board"]["source"],
            "review"
        );
        for _ in 0..3 {
            right(&mut trivia, ALICE, &alone).expect("answer");
            trivia.next(ALICE, &alone).expect("next");
        }
        assert_eq!(
            trivia.apply(ALICE, &json!({ "type": "review" }), &alone),
            Err(GameError::NothingToReview)
        );
        let mut strict = started(&[ALICE], json!({ "count": 5, "review": false }), 19, start);
        for _ in 0..5 {
            wrong(&mut strict, ALICE, &alone).expect("answer");
            strict.next(ALICE, &alone).expect("next");
        }
        assert_eq!(
            strict.apply(ALICE, &json!({ "type": "review" }), &alone),
            Err(GameError::Disabled)
        );
    }

    #[test]
    fn an_imported_quiz_lives_in_the_session_and_is_played_on_demand() {
        let start = Instant::now();
        let players = [ALICE, BOB];
        let at = table(start, &players);
        let mut trivia = Trivia::seeded(&json!({}), 23);
        let raw = quiz_json(4);
        assert_eq!(trivia.import(BOB, &raw, &at), Err(GameError::NotHost));
        assert_eq!(
            trivia.import(ALICE, "{}", &at),
            Err(GameError::InvalidOptions)
        );
        let effects = trivia.import(ALICE, &raw, &at).expect("import");
        assert!(effects.iter().any(|effect| matches!(effect, GameEffect::Settings(options) if options["import"]["count"] == 4 && options["source"] == "import")));
        let lobby = trivia.state_for(BOB, 0, &at).to_string();
        assert!(!lobby.contains("Question numéro"), "{lobby}");
        assert!(!lobby.contains("Explication secrète"), "{lobby}");
        trivia
            .apply(ALICE, &json!({ "type": "start" }), &at)
            .expect("start");
        assert_eq!(trivia.asked.len(), 4);
        assert_eq!(trivia.state_for(BOB, 0, &at)["board"]["title"], "Mon quiz");
        assert_eq!(
            trivia.state_for(BOB, 0, &at)["board"]["question"]["category"]["name"],
            "Maison"
        );
        assert_eq!(trivia.import(ALICE, &raw, &at), Err(GameError::WrongPhase));
        trivia
            .apply(ALICE, &json!({ "type": "stop" }), &at)
            .expect("stop");
        trivia
            .apply(ALICE, &json!({ "type": "lobby" }), &at)
            .expect("lobby");
        trivia
            .apply(ALICE, &json!({ "type": "import_clear" }), &at)
            .expect("clear");
        assert_eq!(trivia.options()["import"], Value::Null);
        assert_eq!(trivia.options()["source"], "bank");
        assert_eq!(
            trivia.apply(ALICE, &json!({ "type": "import_clear" }), &at),
            Err(GameError::NothingPending)
        );
    }

    #[test]
    fn stopping_reveals_the_current_question_and_ends_with_a_card() {
        let start = Instant::now();
        let players = [ALICE, BOB];
        let at = table(start, &players);
        let mut trivia = started(&players, json!({ "count": 10 }), 29, start);
        right(&mut trivia, BOB, &at).expect("bob");
        assert_eq!(
            trivia.apply(BOB, &json!({ "type": "stop" }), &at),
            Err(GameError::NotHost)
        );
        let effects = trivia
            .apply(ALICE, &json!({ "type": "stop" }), &at)
            .expect("stop");
        assert!(effects.contains(&GameEffect::Phase(ActivityPhase::Finished)));
        assert!(effects
            .iter()
            .any(|effect| matches!(effect, GameEffect::Concluded(_))));
        assert_eq!(
            trivia.state_for(BOB, 0, &at)["board"]["question"]["reveal"]["answer"],
            correct_choice(&trivia)
        );
        let rematch = trivia
            .apply(ALICE, &json!({ "type": "rematch" }), &at)
            .expect("rematch");
        assert!(rematch.contains(&GameEffect::Phase(ActivityPhase::Playing)));
        assert_eq!(trivia.match_no, 2);
    }
}
