use super::dice::Dice;
use super::{scored, GameEffect, GameEngine, Table};
use rcord_proto::activity::{ActivityPhase, GameError};
use rcord_proto::ids::UserId;
use rcord_proto::wordplay::fold_guess;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const KIND: &str = "petitbac";
pub const ROUNDS_MIN: u8 = 3;
pub const ROUNDS_MAX: u8 = 8;
pub const TIMER_CHOICES: [u16; 3] = [60, 75, 90];
pub const PER_ROUND: usize = 7;
pub const POOL_MAX: usize = 40;
pub const CUSTOM_MAX: usize = 10;
pub const CATEGORY_MIN_CHARS: usize = 2;
pub const CATEGORY_MAX_CHARS: usize = 32;
pub const ANSWER_MAX_CHARS: usize = 40;
pub const STOP_GRACE: Duration = Duration::from_secs(10);
pub const REVIEW_TIME: Duration = Duration::from_secs(45);
pub const UNIQUE_POINTS: u32 = 10;
pub const SHARED_POINTS: u32 = 5;
pub const RARE_LETTERS: [char; 6] = ['k', 'q', 'w', 'x', 'y', 'z'];

const BANK_SOURCE: &str = include_str!("../../../../../data/games/petitbac_fr.json");

#[derive(Deserialize)]
struct BankFile {
    categories: Vec<Category>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Category {
    pub id: String,
    pub name: String,
}

pub fn bank() -> &'static [Category] {
    static BANK: OnceLock<Vec<Category>> = OnceLock::new();
    BANK.get_or_init(|| {
        serde_json::from_str::<BankFile>(BANK_SOURCE)
            .map(|file| file.categories)
            .unwrap_or_default()
    })
}

pub fn answer_key(raw: &str) -> String {
    fold_guess(raw)
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .collect()
}

pub fn clean_answer(raw: &str) -> Option<String> {
    let text: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|letter| !letter.is_control())
        .collect();
    (text.chars().count() <= ANSWER_MAX_CHARS).then_some(text)
}

pub fn clean_category(raw: &str) -> Option<String> {
    let label = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let length = label.chars().count();
    let allowed = label
        .chars()
        .all(|letter| letter.is_alphanumeric() || matches!(letter, ' ' | '-' | '\'' | '\u{2019}'));
    let letters = label
        .chars()
        .filter(|letter| letter.is_alphabetic())
        .count();
    ((CATEGORY_MIN_CHARS..=CATEGORY_MAX_CHARS).contains(&length) && allowed && letters >= 2)
        .then(|| label.replace('\u{2019}', "'"))
}

pub fn starts_with(letter: char, answer: &str) -> bool {
    let key = answer_key(answer);
    key.chars().filter(|letter| letter.is_alphabetic()).count() >= 2
        && key.starts_with(letter.to_ascii_lowercase())
}

pub fn score_answers(
    letter: char,
    answers: &BTreeMap<UserId, Vec<String>>,
    categories: usize,
    refused: &[(usize, String)],
) -> BTreeMap<UserId, Vec<u32>> {
    let solo = answers.len() <= 1;
    let valid = |category: usize, text: &str| {
        starts_with(letter, text)
            && !refused
                .iter()
                .any(|(index, key)| *index == category && *key == answer_key(text))
    };
    let mut counts: BTreeMap<(usize, String), usize> = BTreeMap::new();
    for texts in answers.values() {
        for (category, text) in texts.iter().enumerate().take(categories) {
            if valid(category, text) {
                *counts.entry((category, answer_key(text))).or_insert(0) += 1;
            }
        }
    }
    answers
        .iter()
        .map(|(user_id, texts)| {
            let points = (0..categories)
                .map(|category| {
                    let text = texts.get(category).map_or("", String::as_str);
                    if !valid(category, text) {
                        return 0;
                    }
                    let shared = counts
                        .get(&(category, answer_key(text)))
                        .copied()
                        .unwrap_or(0);
                    if solo || shared <= 1 {
                        UNIQUE_POINTS
                    } else {
                        SHARED_POINTS
                    }
                })
                .collect();
            (*user_id, points)
        })
        .collect()
}

const fn default_rounds() -> u8 {
    5
}

const fn default_timer() -> u16 {
    75
}

fn default_categories() -> Vec<String> {
    bank()
        .iter()
        .map(|category| category.name.clone())
        .collect()
}

const fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PetitBacOptions {
    #[serde(default = "default_rounds")]
    pub rounds: u8,
    #[serde(default = "default_timer")]
    pub timer_s: u16,
    #[serde(default)]
    pub rare_letters: bool,
    #[serde(default = "default_categories")]
    pub categories: Vec<String>,
    #[serde(default = "yes")]
    pub announce: bool,
}

impl Default for PetitBacOptions {
    fn default() -> Self {
        Self {
            rounds: default_rounds(),
            timer_s: default_timer(),
            rare_letters: false,
            categories: default_categories(),
            announce: true,
        }
    }
}

impl PetitBacOptions {
    fn parse(value: &Value) -> Result<Self, GameError> {
        let mut options: Self =
            serde_json::from_value(value.clone()).map_err(|_| GameError::InvalidOptions)?;
        if !(ROUNDS_MIN..=ROUNDS_MAX).contains(&options.rounds)
            || !TIMER_CHOICES.contains(&options.timer_s)
        {
            return Err(GameError::InvalidOptions);
        }
        if !(PER_ROUND..=POOL_MAX).contains(&options.categories.len()) {
            return Err(GameError::InvalidCategories);
        }
        let mut seen: Vec<String> = Vec::new();
        let mut custom = 0;
        let mut cleaned = Vec::with_capacity(options.categories.len());
        for raw in &options.categories {
            let label = clean_category(raw).ok_or(GameError::InvalidCategories)?;
            let key = answer_key(&label);
            if seen.contains(&key) {
                return Err(GameError::InvalidCategories);
            }
            if !bank()
                .iter()
                .any(|category| answer_key(&category.name) == key)
            {
                custom += 1;
            }
            seen.push(key);
            cleaned.push(label);
        }
        if custom > CUSTOM_MAX {
            return Err(GameError::InvalidCategories);
        }
        options.categories = cleaned;
        Ok(options)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Writing,
    Countdown,
    Review,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Contest {
    pub category: usize,
    pub key: String,
    pub text: String,
    pub by: UserId,
    pub votes: BTreeMap<UserId, bool>,
    pub refused: bool,
}

#[derive(Clone, Debug)]
pub struct Round {
    pub number: u8,
    pub letter: char,
    pub categories: Vec<String>,
    pub stage: Stage,
    deadline: (Instant, i64),
    pub stop_by: Option<UserId>,
    pub answers: BTreeMap<UserId, Vec<String>>,
    pub contests: Vec<Contest>,
    pub points: BTreeMap<UserId, Vec<u32>>,
    pub bonus: BTreeMap<UserId, u32>,
}

impl Round {
    fn refused(&self) -> Vec<(usize, String)> {
        self.contests
            .iter()
            .filter(|contest| contest.refused)
            .map(|contest| (contest.category, contest.key.clone()))
            .collect()
    }

    fn total(&self, user_id: UserId) -> u32 {
        self.points
            .get(&user_id)
            .map_or(0, |points| points.iter().sum::<u32>())
            + self.bonus.get(&user_id).copied().unwrap_or(0)
    }

    fn filled(&self, user_id: UserId) -> usize {
        self.answers.get(&user_id).map_or(0, |texts| {
            texts.iter().filter(|text| !text.trim().is_empty()).count()
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RoundRecord {
    pub letter: char,
    pub points: BTreeMap<UserId, u32>,
}

pub struct PetitBac {
    options: PetitBacOptions,
    pub phase: Phase,
    dice: Dice,
    match_no: u64,
    pub players: Vec<UserId>,
    pub solo: bool,
    pub used: Vec<char>,
    pub round: Option<Round>,
    pub totals: BTreeMap<UserId, u32>,
    pub history: Vec<RoundRecord>,
}

impl PetitBac {
    pub fn new(settings: &Value) -> Self {
        Self {
            options: PetitBacOptions::parse(settings).unwrap_or_default(),
            phase: Phase::Lobby,
            dice: Dice::System,
            match_no: 0,
            players: Vec::new(),
            solo: false,
            used: Vec::new(),
            round: None,
            totals: BTreeMap::new(),
            history: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn seeded(settings: &Value, seed: u64) -> Self {
        let mut game = Self::new(settings);
        game.dice = Dice::seeded(seed);
        game
    }

    fn options_value(&self) -> Value {
        serde_json::to_value(&self.options).unwrap_or(Value::Null)
    }

    fn host_only(user_id: UserId, table: &Table) -> Result<(), GameError> {
        if user_id == table.host_id {
            Ok(())
        } else {
            Err(GameError::NotHost)
        }
    }

    fn connected(table: &Table) -> Vec<UserId> {
        table
            .members
            .iter()
            .filter(|member| member.player && member.connected)
            .map(|member| member.user_id)
            .collect()
    }

    fn configure(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if self.phase != Phase::Lobby {
            return Err(GameError::WrongPhase);
        }
        let options = PetitBacOptions::parse(action.get("options").unwrap_or(&Value::Null))?;
        if options == self.options {
            return Ok(Vec::new());
        }
        self.options = options;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Settings(self.options_value()),
        ])
    }

    pub fn letters(&self) -> Vec<char> {
        ('a'..='z')
            .filter(|letter| self.options.rare_letters || !RARE_LETTERS.contains(letter))
            .filter(|letter| !self.used.contains(letter))
            .collect()
    }

    fn draw_categories(&mut self) -> Vec<String> {
        let pool = &self.options.categories;
        if pool.len() <= PER_ROUND {
            return pool.clone();
        }
        let mut indexes: Vec<usize> = (0..pool.len()).collect();
        self.dice.shuffle(&mut indexes);
        let mut chosen: Vec<usize> = indexes.into_iter().take(PER_ROUND).collect();
        chosen.sort_unstable();
        chosen
            .into_iter()
            .map(|index| pool[index].clone())
            .collect()
    }

    fn open_round(&mut self, table: &Table) -> Result<(), GameError> {
        let letters = self.letters();
        if letters.is_empty() {
            return Err(GameError::InvalidOptions);
        }
        let letter = letters[self.dice.below(letters.len())];
        self.used.push(letter);
        for user_id in Self::connected(table) {
            if !self.players.contains(&user_id) && !self.solo {
                self.players.push(user_id);
                self.totals.entry(user_id).or_insert(0);
            }
        }
        let categories = self.draw_categories();
        let seconds = u64::from(self.options.timer_s);
        let number = self.round.as_ref().map_or(1, |round| round.number + 1);
        self.round = Some(Round {
            number,
            letter,
            categories,
            stage: Stage::Writing,
            deadline: (
                table.now + Duration::from_secs(seconds),
                table
                    .wall_ms
                    .saturating_add(i64::try_from(seconds * 1000).unwrap_or(0)),
            ),
            stop_by: None,
            answers: self
                .players
                .iter()
                .map(|user_id| (*user_id, vec![String::new(); PER_ROUND]))
                .collect(),
            contests: Vec::new(),
            points: BTreeMap::new(),
            bonus: BTreeMap::new(),
        });
        Ok(())
    }

    fn start(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if !matches!(self.phase, Phase::Lobby | Phase::Over) {
            return Err(GameError::WrongPhase);
        }
        let players = Self::connected(table);
        if !players.contains(&table.host_id) {
            return Err(GameError::NotAPlayer);
        }
        self.solo = players.len() == 1;
        self.totals = players.iter().map(|user_id| (*user_id, 0)).collect();
        self.players = players;
        self.used.clear();
        self.history.clear();
        self.round = None;
        self.match_no += 1;
        self.open_round(table)?;
        self.phase = Phase::Playing;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Playing),
        ])
    }

    fn writing_round(&mut self, user_id: UserId) -> Result<&mut Round, GameError> {
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        if !self.players.contains(&user_id) {
            return Err(GameError::NotAPlayer);
        }
        let round = self.round.as_mut().ok_or(GameError::WrongPhase)?;
        if round.stage == Stage::Review {
            return Err(GameError::WrongPhase);
        }
        Ok(round)
    }

    fn answer(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        let round = self.writing_round(user_id)?;
        if round.deadline.0 <= table.now {
            return Err(GameError::WrongPhase);
        }
        let before = round.filled(user_id);
        let texts = round
            .answers
            .entry(user_id)
            .or_insert_with(|| vec![String::new(); PER_ROUND]);
        if let Some(all) = action.get("texts").and_then(Value::as_array) {
            if all.len() > texts.len() {
                return Err(GameError::InvalidAnswer);
            }
            let cleaned: Vec<String> = all
                .iter()
                .map(|text| {
                    text.as_str()
                        .and_then(clean_answer)
                        .ok_or(GameError::InvalidAnswer)
                })
                .collect::<Result<_, _>>()?;
            for (slot, text) in texts.iter_mut().zip(cleaned) {
                *slot = text;
            }
        } else {
            let category = action
                .get("category")
                .and_then(Value::as_u64)
                .and_then(|index| usize::try_from(index).ok())
                .filter(|index| *index < texts.len())
                .ok_or(GameError::Malformed)?;
            let text = action
                .get("text")
                .and_then(Value::as_str)
                .and_then(clean_answer)
                .ok_or(GameError::InvalidAnswer)?;
            texts[category] = text;
        }
        if round.filled(user_id) != before {
            Ok(vec![GameEffect::Public])
        } else {
            Ok(Vec::new())
        }
    }

    fn stop_call(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        let solo = self.solo;
        let round = self.writing_round(user_id)?;
        if round.stage != Stage::Writing {
            return Err(GameError::WrongPhase);
        }
        if round.filled(user_id) < round.categories.len() {
            return Err(GameError::NotReady);
        }
        round.stop_by = Some(user_id);
        if solo {
            let left = round
                .deadline
                .0
                .saturating_duration_since(table.now)
                .as_secs();
            round
                .bonus
                .insert(user_id, u32::try_from(left).unwrap_or(0));
            return Ok(self.open_review(table));
        }
        round.stage = Stage::Countdown;
        let grace = table.now + STOP_GRACE;
        if grace < round.deadline.0 {
            round.deadline = (
                grace,
                table
                    .wall_ms
                    .saturating_add(i64::try_from(STOP_GRACE.as_millis()).unwrap_or(0)),
            );
        }
        Ok(vec![GameEffect::Public])
    }

    fn rescore(&mut self) {
        let Some(round) = self.round.as_mut() else {
            return;
        };
        let refused = round.refused();
        round.points = score_answers(
            round.letter,
            &round.answers,
            round.categories.len(),
            &refused,
        );
    }

    fn open_review(&mut self, table: &Table) -> Vec<GameEffect> {
        if let Some(round) = self.round.as_mut() {
            round.stage = Stage::Review;
            round.deadline = (
                table.now + REVIEW_TIME,
                table
                    .wall_ms
                    .saturating_add(i64::try_from(REVIEW_TIME.as_millis()).unwrap_or(0)),
            );
        }
        self.rescore();
        vec![GameEffect::Public]
    }

    fn review_round(&mut self, user_id: UserId) -> Result<&mut Round, GameError> {
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        if !self.players.contains(&user_id) {
            return Err(GameError::NotAPlayer);
        }
        if self.solo {
            return Err(GameError::WrongPhase);
        }
        let round = self.round.as_mut().ok_or(GameError::WrongPhase)?;
        if round.stage != Stage::Review {
            return Err(GameError::WrongPhase);
        }
        Ok(round)
    }

    fn voters(round: &Round, category: usize, key: &str, players: &[UserId]) -> Vec<UserId> {
        players
            .iter()
            .copied()
            .filter(|user_id| {
                round
                    .answers
                    .get(user_id)
                    .and_then(|texts| texts.get(category))
                    .is_none_or(|text| answer_key(text) != key)
            })
            .collect()
    }

    fn settle(contest: &mut Contest) {
        let refuse = contest.votes.values().filter(|keep| !**keep).count();
        let keep = contest.votes.values().filter(|keep| **keep).count();
        contest.refused = refuse > keep;
    }

    fn contest(&mut self, user_id: UserId, action: &Value) -> Result<Vec<GameEffect>, GameError> {
        let players = self.players.clone();
        let round = self.review_round(user_id)?;
        let category = action
            .get("category")
            .and_then(Value::as_u64)
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < round.categories.len())
            .ok_or(GameError::Malformed)?;
        let author = action
            .get("user_id")
            .and_then(|raw| serde_json::from_value::<UserId>(raw.clone()).ok())
            .ok_or(GameError::Malformed)?;
        let text = round
            .answers
            .get(&author)
            .and_then(|texts| texts.get(category))
            .cloned()
            .ok_or(GameError::Malformed)?;
        if !starts_with(round.letter, &text) {
            return Err(GameError::NothingToReview);
        }
        let key = answer_key(&text);
        if round
            .contests
            .iter()
            .any(|contest| contest.category == category && contest.key == key)
        {
            return Err(GameError::AlreadyAsked);
        }
        let voters = Self::voters(round, category, &key, &players);
        if !voters.contains(&user_id) {
            return Err(GameError::IllegalMove);
        }
        let mut contest = Contest {
            category,
            key,
            text,
            by: user_id,
            votes: BTreeMap::from([(user_id, false)]),
            refused: false,
        };
        Self::settle(&mut contest);
        round.contests.push(contest);
        self.rescore();
        Ok(vec![GameEffect::Public])
    }

    fn vote(&mut self, user_id: UserId, action: &Value) -> Result<Vec<GameEffect>, GameError> {
        let players = self.players.clone();
        let round = self.review_round(user_id)?;
        let index = action
            .get("contest")
            .and_then(Value::as_u64)
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < round.contests.len())
            .ok_or(GameError::Malformed)?;
        let keep = action
            .get("keep")
            .and_then(Value::as_bool)
            .ok_or(GameError::Malformed)?;
        let (category, key) = {
            let contest = &round.contests[index];
            (contest.category, contest.key.clone())
        };
        if !Self::voters(round, category, &key, &players).contains(&user_id) {
            return Err(GameError::IllegalMove);
        }
        let contest = &mut round.contests[index];
        contest.votes.insert(user_id, keep);
        Self::settle(contest);
        self.rescore();
        Ok(vec![GameEffect::Public])
    }

    fn close_round(&mut self, table: &Table) -> Vec<GameEffect> {
        self.rescore();
        let Some(round) = self.round.as_ref() else {
            return Vec::new();
        };
        let points: BTreeMap<UserId, u32> = self
            .players
            .iter()
            .map(|user_id| (*user_id, round.total(*user_id)))
            .collect();
        for (user_id, gained) in &points {
            *self.totals.entry(*user_id).or_insert(0) += gained;
        }
        self.history.push(RoundRecord {
            letter: round.letter,
            points,
        });
        if round.number >= self.options.rounds {
            return self.finish(table);
        }
        if self.open_round(table).is_err() {
            return self.finish(table);
        }
        vec![GameEffect::Public]
    }

    fn next(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        let stage = self.round.as_ref().map(|round| round.stage);
        if stage != Some(Stage::Review) {
            return Err(GameError::WrongPhase);
        }
        Ok(self.close_round(table))
    }

    pub fn ranking(&self) -> Vec<(UserId, u32)> {
        let mut ranked: Vec<(UserId, u32)> = self
            .players
            .iter()
            .map(|user_id| (*user_id, self.totals.get(user_id).copied().unwrap_or(0)))
            .collect();
        ranked.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
        ranked
    }

    fn summary_value(&self, table: &Table) -> Value {
        let ranking: Vec<Value> = self
            .ranking()
            .into_iter()
            .enumerate()
            .map(|(index, (user_id, score))| json!({ "rank": index + 1, "user_id": user_id, "score": score }))
            .collect();
        json!({
            "kind": KIND,
            "match": self.match_no,
            "solo": self.solo,
            "rounds": self.history.len(),
            "letters": self.history.iter().map(|record| record.letter.to_ascii_uppercase().to_string()).collect::<Vec<_>>(),
            "ranking": ranking,
            "ended_at": table.wall_ms,
        })
    }

    fn finish(&mut self, table: &Table) -> Vec<GameEffect> {
        self.phase = Phase::Over;
        let mut effects = vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Finished),
        ];
        if !self.solo && !self.history.is_empty() {
            let entries: Vec<(UserId, i64)> = self
                .ranking()
                .into_iter()
                .map(|(user_id, score)| (user_id, i64::from(score)))
                .collect();
            effects.extend(GameEffect::concluded(
                self.summary_value(table),
                self.options.announce,
                scored(&entries),
            ));
        }
        effects
    }

    fn stop_game(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        self.phase = Phase::Over;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Finished),
        ])
    }

    fn back_to_lobby(
        &mut self,
        user_id: UserId,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if self.phase != Phase::Over {
            return Err(GameError::WrongPhase);
        }
        self.phase = Phase::Lobby;
        self.round = None;
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Lobby),
        ])
    }

    fn round_view(&self, viewer: UserId) -> Value {
        let Some(round) = self.round.as_ref() else {
            return Value::Null;
        };
        let reviewing = round.stage == Stage::Review || self.phase == Phase::Over;
        let filled: BTreeMap<String, usize> = self
            .players
            .iter()
            .map(|user_id| (user_id.to_string(), round.filled(*user_id)))
            .collect();
        let answers: Value = if reviewing {
            let rows: Vec<Value> = self
                .players
                .iter()
                .map(|user_id| {
                    json!({
                        "user_id": user_id,
                        "texts": round.answers.get(user_id).cloned().unwrap_or_default(),
                        "points": round.points.get(user_id).cloned().unwrap_or_default(),
                        "bonus": round.bonus.get(user_id).copied().unwrap_or(0),
                        "total": round.total(*user_id),
                    })
                })
                .collect();
            json!(rows)
        } else {
            Value::Null
        };
        let contests: Vec<Value> = round
            .contests
            .iter()
            .enumerate()
            .map(|(index, contest)| {
                json!({
                    "index": index,
                    "category": contest.category,
                    "text": contest.text,
                    "by": contest.by,
                    "keep": contest.votes.values().filter(|keep| **keep).count(),
                    "refuse": contest.votes.values().filter(|keep| !**keep).count(),
                    "refused": contest.refused,
                    "mine": contest.votes.get(&viewer),
                    "voters": Self::voters(round, contest.category, &contest.key, &self.players),
                })
            })
            .collect();
        json!({
            "number": round.number,
            "rounds": self.options.rounds,
            "letter": round.letter.to_ascii_uppercase().to_string(),
            "categories": round.categories,
            "stage": round.stage,
            "deadline_ms": round.deadline.1,
            "stop_by": round.stop_by,
            "mine": round.answers.get(&viewer),
            "filled": filled,
            "answers": answers,
            "contests": contests,
        })
    }
}

impl GameEngine for PetitBac {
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
            "start" | "rematch" => self.start(user_id, table),
            "answer" => self.answer(user_id, action, table),
            "bac" => self.stop_call(user_id, table),
            "contest" => self.contest(user_id, action),
            "vote" => self.vote(user_id, action),
            "next" => self.next(user_id, table),
            "stop" => self.stop_game(user_id, table),
            "lobby" => self.back_to_lobby(user_id, table),
            _ => Err(GameError::Malformed),
        }
    }

    fn state_for(&self, viewer: UserId, _journal_from: usize, table: &Table) -> Value {
        let ranking: Vec<Value> = self
            .ranking()
            .into_iter()
            .map(|(user_id, score)| json!({ "user_id": user_id, "score": score }))
            .collect();
        json!({
            "kind": KIND,
            "phase": self.phase.name(),
            "options": self.options_value(),
            "match": self.match_no,
            "server_now": table.wall_ms,
            "solo": self.solo,
            "players": if self.phase == Phase::Lobby { table.players() } else { self.players.clone() },
            "bank": if self.phase == Phase::Lobby { json!(bank()) } else { Value::Null },
            "round": self.round_view(viewer),
            "ranking": ranking,
            "history": self.history,
        })
    }

    fn tick(&mut self, table: &Table) -> Vec<GameEffect> {
        if self.phase != Phase::Playing {
            return Vec::new();
        }
        let Some((stage, deadline)) = self
            .round
            .as_ref()
            .map(|round| (round.stage, round.deadline.0))
        else {
            return Vec::new();
        };
        if table.now < deadline {
            return Vec::new();
        }
        match stage {
            Stage::Writing | Stage::Countdown => self.open_review(table),
            Stage::Review => self.close_round(table),
        }
    }

    fn roster(&mut self, table: &Table) -> Vec<GameEffect> {
        match self.phase {
            Phase::Lobby => vec![GameEffect::Public],
            Phase::Playing => {
                let anyone = self.players.iter().any(|user_id| {
                    table
                        .members
                        .iter()
                        .any(|member| member.user_id == *user_id)
                });
                if anyone {
                    Vec::new()
                } else {
                    self.phase = Phase::Over;
                    vec![
                        GameEffect::Public,
                        GameEffect::Phase(ActivityPhase::Finished),
                    ]
                }
            }
            Phase::Over => Vec::new(),
        }
    }

    fn journal_len(&self) -> usize {
        0
    }

    fn journal_key(&self) -> u64 {
        self.match_no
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
        self.phase == Phase::Playing && self.players.contains(&user_id)
    }
}

#[cfg(test)]
#[path = "petitbac_tests.rs"]
mod tests;
