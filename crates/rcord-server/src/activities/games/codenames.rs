use super::dice::Dice;
use super::{GameEffect, GameEngine, Standing, Table};
use rcord_proto::activity::{ActivityPhase, GameError};
use rcord_proto::ids::UserId;
use rcord_proto::wordplay::{fold_guess, within_one};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const KIND: &str = "codenames";
pub const GRID: usize = 25;
pub const STARTING_CARDS: usize = 9;
pub const OTHER_CARDS: usize = 8;
pub const NEUTRAL_CARDS: usize = 7;
pub const VERSUS_MIN: usize = 4;
pub const TIMER_CHOICES: [u16; 4] = [0, 60, 90, 120];
pub const COOP_TURNS_MIN: u8 = 5;
pub const COOP_TURNS_MAX: u8 = 12;
pub const CLUE_MAX_CHARS: usize = 24;
pub const NUMBER_MAX: u8 = 9;
pub const HISTORY_MAX: usize = 80;

const BANK_SOURCE: &str = include_str!("../../../../../data/games/codenames_fr.json");

#[derive(Deserialize)]
struct BankFile {
    themes: Vec<Theme>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub clue: String,
    pub words: Vec<String>,
}

pub fn bank() -> &'static [Theme] {
    static BANK: OnceLock<Vec<Theme>> = OnceLock::new();
    BANK.get_or_init(|| {
        serde_json::from_str::<BankFile>(BANK_SOURCE)
            .map(|file| file.themes)
            .unwrap_or_default()
    })
}

fn compact(raw: &str) -> String {
    fold_guess(raw)
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .collect()
}

pub fn clue_conflict(clue: &str, word: &str) -> bool {
    let clue = compact(clue);
    let word = compact(word);
    if clue.is_empty() || word.is_empty() {
        return false;
    }
    if clue == word {
        return true;
    }
    let (short, long) = if clue.chars().count() <= word.chars().count() {
        (&clue, &word)
    } else {
        (&word, &clue)
    };
    let length = short.chars().count();
    if length >= 3 && long.contains(short.as_str()) {
        return true;
    }
    let common = short
        .chars()
        .zip(long.chars())
        .take_while(|(left, right)| left == right)
        .count();
    if length >= 5 && common + 1 >= length {
        return true;
    }
    length >= 4 && within_one(short, long)
}

pub fn clean_clue(raw: &str) -> Option<String> {
    let clue = raw.trim();
    let length = clue.chars().count();
    if length == 0 || length > CLUE_MAX_CHARS {
        return None;
    }
    let allowed = clue
        .chars()
        .all(|letter| letter.is_alphabetic() || matches!(letter, '-' | '\'' | '\u{2019}'));
    let letters = clue.chars().filter(|letter| letter.is_alphabetic()).count();
    (allowed && letters >= 2).then(|| clue.replace('\u{2019}', "'"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Team {
    Red,
    Blue,
}

impl Team {
    pub const fn other(self) -> Self {
        match self {
            Self::Red => Self::Blue,
            Self::Blue => Self::Red,
        }
    }

    const fn color(self) -> Color {
        match self {
            Self::Red => Color::Red,
            Self::Blue => Color::Blue,
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "red" => Some(Self::Red),
            "blue" => Some(Self::Blue),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Spymaster,
    Agent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Color {
    Red,
    Blue,
    Neutral,
    Assassin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Versus,
    Coop,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Clue,
    Guess,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Seat {
    pub user_id: UserId,
    pub team: Option<Team>,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub word: String,
    pub theme: usize,
    pub color: Color,
    pub revealed: bool,
    pub by: Option<Team>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reveal {
    pub card: usize,
    pub color: Color,
    pub by: UserId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ClueRecord {
    pub team: Team,
    pub word: String,
    pub number: Option<u8>,
    pub by: Option<UserId>,
    pub reveals: Vec<Reveal>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clue {
    pub word: String,
    pub number: Option<u8>,
    pub guessed: u8,
}

impl Clue {
    fn allowed(&self) -> Option<u8> {
        match self.number {
            Some(0) | None => None,
            Some(number) => Some(number + 1),
        }
    }

    fn left(&self) -> Option<u8> {
        self.allowed()
            .map(|allowed| allowed.saturating_sub(self.guessed))
    }
}

#[derive(Clone, Debug)]
pub struct Round {
    pub mode: Mode,
    pub cards: Vec<Card>,
    pub starting: Team,
    pub turn: Team,
    pub stage: Stage,
    pub clue: Option<Clue>,
    pub history: Vec<ClueRecord>,
    pub picks: BTreeMap<usize, Vec<UserId>>,
    deadline: Option<(Instant, i64)>,
    pub turns: u32,
    pub turns_left: Option<u8>,
    pub winner: Option<Team>,
    pub reason: Option<&'static str>,
    pub ended: Option<&'static str>,
}

impl Round {
    pub fn remaining(&self, team: Team) -> usize {
        self.cards
            .iter()
            .filter(|card| card.color == team.color() && !card.revealed)
            .count()
    }

    fn unrevealed_words(&self) -> impl Iterator<Item = &str> {
        self.cards
            .iter()
            .filter(|card| !card.revealed)
            .map(|card| card.word.as_str())
    }
}

const fn default_coop_turns() -> u8 {
    9
}

const fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodenamesOptions {
    #[serde(default)]
    pub timer_s: u16,
    #[serde(default = "default_coop_turns")]
    pub coop_turns: u8,
    #[serde(default = "yes")]
    pub announce: bool,
}

impl Default for CodenamesOptions {
    fn default() -> Self {
        Self {
            timer_s: 0,
            coop_turns: default_coop_turns(),
            announce: true,
        }
    }
}

impl CodenamesOptions {
    fn valid(&self) -> bool {
        TIMER_CHOICES.contains(&self.timer_s)
            && (COOP_TURNS_MIN..=COOP_TURNS_MAX).contains(&self.coop_turns)
    }

    fn parse(value: &Value) -> Option<Self> {
        let options: Self = serde_json::from_value(value.clone()).ok()?;
        options.valid().then_some(options)
    }
}

pub struct Codenames {
    options: CodenamesOptions,
    phase: Phase,
    dice: Dice,
    match_no: u64,
    pub seats: Vec<Seat>,
    spied: BTreeMap<UserId, u32>,
    pub round: Option<Round>,
}

fn parse_number(value: Option<&Value>) -> Result<Option<u8>, GameError> {
    match value {
        Some(Value::String(text)) if text == "inf" || text == "\u{221e}" => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|number| u8::try_from(number).ok())
            .filter(|number| *number <= NUMBER_MAX)
            .map(Some)
            .ok_or(GameError::InvalidClue),
        _ => Err(GameError::InvalidClue),
    }
}

fn card_index(action: &Value) -> Result<usize, GameError> {
    action
        .get("card")
        .and_then(Value::as_u64)
        .and_then(|card| usize::try_from(card).ok())
        .filter(|card| *card < GRID)
        .ok_or(GameError::Malformed)
}

impl Codenames {
    pub fn new(settings: &Value) -> Self {
        Self {
            options: CodenamesOptions::parse(settings).unwrap_or_default(),
            phase: Phase::Lobby,
            dice: Dice::System,
            match_no: 0,
            seats: Vec::new(),
            spied: BTreeMap::new(),
            round: None,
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

    fn present(table: &Table) -> Vec<UserId> {
        table
            .members
            .iter()
            .filter(|member| member.player)
            .map(|member| member.user_id)
            .collect()
    }

    fn connected(table: &Table) -> Vec<UserId> {
        table
            .members
            .iter()
            .filter(|member| member.player && member.connected)
            .map(|member| member.user_id)
            .collect()
    }

    pub fn seat_of(&self, user_id: UserId) -> Option<Seat> {
        self.seats
            .iter()
            .find(|seat| seat.user_id == user_id)
            .copied()
    }

    fn seat_mut(&mut self, user_id: UserId) -> Option<&mut Seat> {
        self.seats.iter_mut().find(|seat| seat.user_id == user_id)
    }

    fn team_of(&self, team: Team) -> Vec<Seat> {
        self.seats
            .iter()
            .filter(|seat| seat.team == Some(team))
            .copied()
            .collect()
    }

    fn spymaster(&self, team: Team) -> Option<UserId> {
        self.seats
            .iter()
            .find(|seat| seat.team == Some(team) && seat.role == Role::Spymaster)
            .map(|seat| seat.user_id)
    }

    fn sync_lobby(&mut self, table: &Table) -> bool {
        let present = Self::present(table);
        let before = self.seats.len();
        self.seats.retain(|seat| present.contains(&seat.user_id));
        let mut changed = before != self.seats.len();
        for user_id in present {
            if self.seat_of(user_id).is_none() {
                self.seats.push(Seat {
                    user_id,
                    team: None,
                    role: Role::Agent,
                });
                changed = true;
            }
        }
        changed
    }

    fn host_only(user_id: UserId, table: &Table) -> Result<(), GameError> {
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
        Self::host_only(user_id, table)?;
        if self.phase != Phase::Lobby {
            return Err(GameError::WrongPhase);
        }
        let options = action
            .get("options")
            .and_then(CodenamesOptions::parse)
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

    fn seat(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if self.phase != Phase::Lobby {
            return Err(GameError::WrongPhase);
        }
        if !table.is_player(user_id) {
            return Err(GameError::NotAPlayer);
        }
        self.sync_lobby(table);
        let team = match action.get("team") {
            Some(Value::Null) | None => None,
            Some(Value::String(raw)) => Some(Team::parse(raw).ok_or(GameError::Malformed)?),
            Some(_) => return Err(GameError::Malformed),
        };
        let role = match action.get("role").and_then(Value::as_str) {
            Some("spymaster") => Role::Spymaster,
            Some("agent") | None => Role::Agent,
            Some(_) => return Err(GameError::Malformed),
        };
        if role == Role::Spymaster {
            let Some(team) = team else {
                return Err(GameError::Malformed);
            };
            if self.spymaster(team).is_some_and(|holder| holder != user_id) {
                return Err(GameError::IllegalMove);
            }
        }
        let seat = self.seat_mut(user_id).ok_or(GameError::NotAPlayer)?;
        if seat.team == team && seat.role == role {
            return Ok(Vec::new());
        }
        seat.team = team;
        seat.role = role;
        Ok(vec![GameEffect::Public])
    }

    fn least_spied(&mut self, members: &[UserId]) -> Option<UserId> {
        let fewest = members
            .iter()
            .map(|user_id| self.spied.get(user_id).copied().unwrap_or(0))
            .min()?;
        let candidates: Vec<UserId> = members
            .iter()
            .copied()
            .filter(|user_id| self.spied.get(user_id).copied().unwrap_or(0) == fewest)
            .collect();
        let pick = self.dice.below(candidates.len());
        candidates.get(pick).copied()
    }

    fn balance(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if self.phase != Phase::Lobby {
            return Err(GameError::WrongPhase);
        }
        self.sync_lobby(table);
        let keep: Vec<(UserId, Team)> = [Team::Red, Team::Blue]
            .into_iter()
            .filter_map(|team| self.spymaster(team).map(|holder| (holder, team)))
            .collect();
        let mut rest: Vec<UserId> = self
            .seats
            .iter()
            .filter(|seat| !keep.iter().any(|(holder, _)| *holder == seat.user_id))
            .map(|seat| seat.user_id)
            .collect();
        self.dice.shuffle(&mut rest);
        let mut sizes = [0usize, 0usize];
        for (_, team) in &keep {
            sizes[usize::from(*team == Team::Blue)] += 1;
        }
        let mut placed: Vec<(UserId, Team)> = keep.clone();
        for user_id in rest {
            let team = if sizes[0] <= sizes[1] {
                Team::Red
            } else {
                Team::Blue
            };
            sizes[usize::from(team == Team::Blue)] += 1;
            placed.push((user_id, team));
        }
        for seat in &mut self.seats {
            if let Some((_, team)) = placed.iter().find(|(user_id, _)| *user_id == seat.user_id) {
                seat.team = Some(*team);
                if !keep.iter().any(|(holder, _)| *holder == seat.user_id) {
                    seat.role = Role::Agent;
                }
            }
        }
        for team in [Team::Red, Team::Blue] {
            if self.spymaster(team).is_none() {
                let members: Vec<UserId> =
                    self.team_of(team).iter().map(|seat| seat.user_id).collect();
                if let Some(chosen) = self.least_spied(&members) {
                    if let Some(seat) = self.seat_mut(chosen) {
                        seat.role = Role::Spymaster;
                    }
                }
            }
        }
        Ok(vec![GameEffect::Public])
    }

    fn shuffle_teams(
        &mut self,
        user_id: UserId,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if !matches!(self.phase, Phase::Lobby | Phase::Over) {
            return Err(GameError::WrongPhase);
        }
        let mut effects = vec![GameEffect::Public];
        if self.phase == Phase::Over {
            self.phase = Phase::Lobby;
            self.round = None;
            effects.push(GameEffect::Phase(ActivityPhase::Lobby));
        }
        self.sync_lobby(table);
        let mut everyone: Vec<UserId> = self.seats.iter().map(|seat| seat.user_id).collect();
        self.dice.shuffle(&mut everyone);
        everyone.sort_by_key(|user_id| self.spied.get(user_id).copied().unwrap_or(0));
        let chosen: Vec<UserId> = everyone.iter().take(2).copied().collect();
        let mut rest: Vec<UserId> = everyone.iter().skip(2).copied().collect();
        self.dice.shuffle(&mut rest);
        let mut teams: [Vec<UserId>; 2] = [Vec::new(), Vec::new()];
        for (index, leader) in chosen.iter().enumerate() {
            teams[index].push(*leader);
        }
        for user_id in rest {
            let smaller = usize::from(teams[1].len() < teams[0].len());
            teams[smaller].push(user_id);
        }
        if self.dice.coin() {
            teams.swap(0, 1);
        }
        for seat in &mut self.seats {
            let team = if teams[0].contains(&seat.user_id) {
                Team::Red
            } else {
                Team::Blue
            };
            seat.team = Some(team);
            seat.role = if chosen.contains(&seat.user_id) {
                Role::Spymaster
            } else {
                Role::Agent
            };
        }
        Ok(effects)
    }

    fn draw_cards(&mut self, starting: Team) -> Vec<Card> {
        let mut pool: Vec<(usize, &'static str)> = bank()
            .iter()
            .enumerate()
            .flat_map(|(theme, entry)| entry.words.iter().map(move |word| (theme, word.as_str())))
            .collect();
        self.dice.shuffle(&mut pool);
        let mut chosen: Vec<(usize, &'static str)> = Vec::with_capacity(GRID);
        for (theme, word) in pool {
            if chosen.len() == GRID {
                break;
            }
            if chosen.iter().any(|(_, kept)| clue_conflict(kept, word)) {
                continue;
            }
            chosen.push((theme, word));
        }
        let mut colors: Vec<Color> = Vec::with_capacity(GRID);
        colors.extend(std::iter::repeat_n(starting.color(), STARTING_CARDS));
        colors.extend(std::iter::repeat_n(starting.other().color(), OTHER_CARDS));
        colors.extend(std::iter::repeat_n(Color::Neutral, NEUTRAL_CARDS));
        colors.push(Color::Assassin);
        self.dice.shuffle(&mut colors);
        chosen
            .into_iter()
            .zip(colors)
            .map(|((theme, word), color)| Card {
                word: word.to_string(),
                theme,
                color,
                revealed: false,
                by: None,
            })
            .collect()
    }

    fn start(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if !matches!(self.phase, Phase::Lobby | Phase::Over) {
            return Err(GameError::WrongPhase);
        }
        let connected = Self::connected(table);
        if !connected.contains(&table.host_id) {
            return Err(GameError::NotAPlayer);
        }
        let saved = self.seats.clone();
        let mode = match self.seat_everyone(&connected, table) {
            Ok(mode) => mode,
            Err(error) => {
                self.seats = saved;
                return Err(error);
            }
        };
        let starting = match mode {
            Mode::Versus if self.dice.coin() => Team::Blue,
            Mode::Versus | Mode::Coop => Team::Red,
        };
        let cards = self.draw_cards(starting);
        if cards.len() != GRID {
            self.seats = saved;
            return Err(GameError::InvalidWords);
        }
        Ok(self.launch(mode, starting, cards, table))
    }

    fn seat_everyone(&mut self, connected: &[UserId], table: &Table) -> Result<Mode, GameError> {
        self.sync_lobby(table);
        self.seats.retain(|seat| connected.contains(&seat.user_id));
        let mode = if self.seats.len() >= VERSUS_MIN {
            Mode::Versus
        } else {
            Mode::Coop
        };
        if mode == Mode::Versus {
            let unseated: Vec<UserId> = self
                .seats
                .iter()
                .filter(|seat| seat.team.is_none())
                .map(|seat| seat.user_id)
                .collect();
            for user_id in unseated {
                let red = self.team_of(Team::Red).len();
                let blue = self.team_of(Team::Blue).len();
                let team = if red <= blue { Team::Red } else { Team::Blue };
                if let Some(seat) = self.seat_mut(user_id) {
                    seat.team = Some(team);
                    seat.role = Role::Agent;
                }
            }
            for team in [Team::Red, Team::Blue] {
                let members = self.team_of(team);
                let spymasters = members
                    .iter()
                    .filter(|seat| seat.role == Role::Spymaster)
                    .count();
                if spymasters != 1 || members.len() < 2 {
                    return Err(GameError::TeamsUnbalanced);
                }
            }
        } else {
            for seat in &mut self.seats {
                seat.team = Some(Team::Red);
                seat.role = Role::Agent;
            }
        }
        Ok(mode)
    }

    fn launch(
        &mut self,
        mode: Mode,
        starting: Team,
        cards: Vec<Card>,
        table: &Table,
    ) -> Vec<GameEffect> {
        for seat in &self.seats {
            if seat.role == Role::Spymaster {
                *self.spied.entry(seat.user_id).or_insert(0) += 1;
            }
        }
        self.match_no += 1;
        self.phase = Phase::Playing;
        self.round = Some(Round {
            mode,
            cards,
            starting,
            turn: starting,
            stage: Stage::Clue,
            clue: None,
            history: Vec::new(),
            picks: BTreeMap::new(),
            deadline: None,
            turns: 0,
            turns_left: (mode == Mode::Coop).then_some(self.options.coop_turns),
            winner: None,
            reason: None,
            ended: None,
        });
        let mut effects = vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Playing),
        ];
        effects.extend(self.begin_turn(starting, table));
        effects
    }

    fn set_deadline(&mut self, table: &Table) {
        let seconds = u64::from(self.options.timer_s);
        if let Some(round) = self.round.as_mut() {
            round.deadline = (seconds > 0).then(|| {
                (
                    table.now + Duration::from_secs(seconds),
                    table
                        .wall_ms
                        .saturating_add(i64::try_from(seconds * 1000).unwrap_or(0)),
                )
            });
        }
    }

    fn begin_turn(&mut self, team: Team, table: &Table) -> Vec<GameEffect> {
        let Some(round) = self.round.as_mut() else {
            return Vec::new();
        };
        round.turn = team;
        round.stage = Stage::Clue;
        round.clue = None;
        round.picks.clear();
        round.turns += 1;
        let coop = round.mode == Mode::Coop;
        self.set_deadline(table);
        if coop {
            return self.bot_clue(table);
        }
        Vec::new()
    }

    pub fn bot_choice(round: &Round) -> Option<(String, u8)> {
        let themes = bank();
        let team_color = round.turn.color();
        let mut ranked: Vec<(usize, usize, usize, bool)> = themes
            .iter()
            .enumerate()
            .map(|(index, _)| {
                let ours = round
                    .cards
                    .iter()
                    .filter(|card| {
                        !card.revealed && card.theme == index && card.color == team_color
                    })
                    .count();
                let theirs = round
                    .cards
                    .iter()
                    .filter(|card| {
                        !card.revealed && card.theme == index && card.color != team_color
                    })
                    .count();
                let deadly = round.cards.iter().any(|card| {
                    !card.revealed && card.theme == index && card.color == Color::Assassin
                });
                (index, ours, theirs, deadly)
            })
            .filter(|(_, ours, _, _)| *ours > 0)
            .collect();
        ranked.sort_by(|left, right| {
            left.3
                .cmp(&right.3)
                .then(right.1.cmp(&left.1))
                .then(left.2.cmp(&right.2))
                .then(left.0.cmp(&right.0))
        });
        ranked.into_iter().find_map(|(index, ours, _, _)| {
            let clue = &themes[index].clue;
            let free = round
                .unrevealed_words()
                .all(|word| !clue_conflict(clue, word));
            free.then(|| {
                (
                    clue.clone(),
                    u8::try_from(ours).unwrap_or(NUMBER_MAX).min(NUMBER_MAX),
                )
            })
        })
    }

    fn bot_clue(&mut self, table: &Table) -> Vec<GameEffect> {
        let Some(round) = self.round.as_mut() else {
            return Vec::new();
        };
        match Self::bot_choice(round) {
            Some((word, number)) => {
                round.clue = Some(Clue {
                    word: word.clone(),
                    number: Some(number),
                    guessed: 0,
                });
                round.stage = Stage::Guess;
                round.history.push(ClueRecord {
                    team: round.turn,
                    word,
                    number: Some(number),
                    by: None,
                    reveals: Vec::new(),
                });
                if round.history.len() > HISTORY_MAX {
                    round.history.remove(0);
                }
                Vec::new()
            }
            None => self.finish(None, "bot", table),
        }
    }

    fn give_clue(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        let seat = self.seat_of(user_id).ok_or(GameError::NotAPlayer)?;
        let round = self.round.as_mut().ok_or(GameError::WrongPhase)?;
        if round.mode != Mode::Versus || round.stage != Stage::Clue {
            return Err(GameError::WrongPhase);
        }
        if seat.team != Some(round.turn) {
            return Err(GameError::NotYourTeam);
        }
        if seat.role != Role::Spymaster {
            return Err(GameError::NotYourTurn);
        }
        let word = action
            .get("word")
            .and_then(Value::as_str)
            .and_then(clean_clue)
            .ok_or(GameError::InvalidClue)?;
        let number = parse_number(action.get("number"))?;
        if round
            .unrevealed_words()
            .any(|grid| clue_conflict(&word, grid))
        {
            return Err(GameError::InvalidClue);
        }
        round.clue = Some(Clue {
            word: word.clone(),
            number,
            guessed: 0,
        });
        round.stage = Stage::Guess;
        round.picks.clear();
        round.history.push(ClueRecord {
            team: round.turn,
            word,
            number,
            by: Some(user_id),
            reveals: Vec::new(),
        });
        if round.history.len() > HISTORY_MAX {
            round.history.remove(0);
        }
        self.set_deadline(table);
        Ok(vec![GameEffect::Public])
    }

    fn guesser(&self, user_id: UserId) -> Result<(), GameError> {
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        let seat = self.seat_of(user_id).ok_or(GameError::NotAPlayer)?;
        let round = self.round.as_ref().ok_or(GameError::WrongPhase)?;
        if round.stage != Stage::Guess {
            return Err(GameError::WrongPhase);
        }
        if seat.team != Some(round.turn) {
            return Err(GameError::NotYourTeam);
        }
        if seat.role != Role::Agent {
            return Err(GameError::NotYourTurn);
        }
        Ok(())
    }

    fn pick(&mut self, user_id: UserId, action: &Value) -> Result<Vec<GameEffect>, GameError> {
        self.guesser(user_id)?;
        let card = card_index(action)?;
        let round = self.round.as_mut().ok_or(GameError::WrongPhase)?;
        if round.cards[card].revealed {
            return Err(GameError::IllegalMove);
        }
        let pickers = round.picks.entry(card).or_default();
        if let Some(position) = pickers.iter().position(|picker| *picker == user_id) {
            pickers.remove(position);
        } else {
            pickers.push(user_id);
        }
        if pickers.is_empty() {
            round.picks.remove(&card);
        }
        Ok(vec![GameEffect::Public])
    }

    fn reveal(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        self.guesser(user_id)?;
        let card = card_index(action)?;
        let round = self.round.as_mut().ok_or(GameError::WrongPhase)?;
        if round.cards[card].revealed {
            return Err(GameError::IllegalMove);
        }
        let team = round.turn;
        let color = round.cards[card].color;
        round.cards[card].revealed = true;
        round.cards[card].by = Some(team);
        round.picks.remove(&card);
        if let Some(record) = round.history.last_mut() {
            record.reveals.push(Reveal {
                card,
                color,
                by: user_id,
            });
        }
        let coop = round.mode == Mode::Coop;
        if color == Color::Assassin {
            return Ok(self.finish(Some(team.other()), "assassin", table));
        }
        if round.remaining(team) == 0 {
            return Ok(self.finish(Some(team), "agents", table));
        }
        if !coop && round.remaining(team.other()) == 0 {
            return Ok(self.finish(Some(team.other()), "agents", table));
        }
        if color == team.color() {
            let clue = round.clue.as_mut().ok_or(GameError::WrongPhase)?;
            clue.guessed = clue.guessed.saturating_add(1);
            if clue.left() == Some(0) {
                return Ok(self.end_turn("limit", table));
            }
            return Ok(vec![GameEffect::Public]);
        }
        let reason = if color == Color::Neutral {
            "neutral"
        } else {
            "opponent"
        };
        Ok(self.end_turn(reason, table))
    }

    fn pass(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        self.guesser(user_id)?;
        let round = self.round.as_ref().ok_or(GameError::WrongPhase)?;
        if round.clue.as_ref().is_none_or(|clue| clue.guessed == 0) {
            return Err(GameError::NothingPending);
        }
        Ok(self.end_turn("pass", table))
    }

    fn end_turn(&mut self, reason: &'static str, table: &Table) -> Vec<GameEffect> {
        let Some(round) = self.round.as_mut() else {
            return Vec::new();
        };
        round.ended = Some(reason);
        let next = match round.mode {
            Mode::Versus => round.turn.other(),
            Mode::Coop => {
                let left = round.turns_left.unwrap_or(0).saturating_sub(1);
                round.turns_left = Some(left);
                if left == 0 {
                    return self.finish(Some(Team::Blue), "turns", table);
                }
                round.turn
            }
        };
        let mut effects = vec![GameEffect::Public];
        effects.extend(self.begin_turn(next, table));
        effects
    }

    fn standings(&self, winner: Option<Team>) -> Vec<Standing> {
        let Some(round) = self.round.as_ref() else {
            return Vec::new();
        };
        if round.mode != Mode::Versus {
            return Vec::new();
        }
        let Some(winner) = winner else {
            return Vec::new();
        };
        self.seats
            .iter()
            .filter_map(|seat| {
                seat.team.map(|team| Standing {
                    user_id: seat.user_id,
                    won: team == winner,
                    score: None,
                })
            })
            .collect()
    }

    fn finish(
        &mut self,
        winner: Option<Team>,
        reason: &'static str,
        table: &Table,
    ) -> Vec<GameEffect> {
        self.phase = Phase::Over;
        if let Some(round) = self.round.as_mut() {
            round.winner = winner;
            round.reason = Some(reason);
            round.deadline = None;
            round.picks.clear();
        }
        let mut effects = vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Finished),
        ];
        if reason != "stopped" && reason != "bot" {
            effects.extend(GameEffect::concluded(
                self.summary_value(table),
                self.options.announce,
                self.standings(winner),
            ));
        }
        effects
    }

    fn stop(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        Ok(self.finish(None, "stopped", table))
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
        self.sync_lobby(table);
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Lobby),
        ])
    }

    fn sees_key(&self, viewer: UserId) -> bool {
        if self.phase == Phase::Over {
            return true;
        }
        let Some(round) = self.round.as_ref() else {
            return false;
        };
        round.mode == Mode::Versus
            && self
                .seat_of(viewer)
                .is_some_and(|seat| seat.role == Role::Spymaster && seat.team.is_some())
    }

    fn board_value(&self, viewer: UserId) -> Value {
        let Some(round) = self.round.as_ref() else {
            return Value::Null;
        };
        let key = self.sees_key(viewer);
        let cards: Vec<Value> = round
            .cards
            .iter()
            .map(|card| {
                let color = (card.revealed || key).then_some(card.color);
                json!({
                    "word": card.word,
                    "revealed": card.revealed,
                    "color": color,
                    "by": card.by,
                })
            })
            .collect();
        let picks: Vec<Value> = round
            .picks
            .iter()
            .map(|(card, users)| json!({ "card": card, "users": users }))
            .collect();
        json!({
            "mode": round.mode,
            "cards": cards,
            "starting": round.starting,
            "turn": round.turn,
            "stage": round.stage,
            "clue": round.clue.as_ref().map(|clue| json!({
                "word": clue.word,
                "number": clue.number,
                "guessed": clue.guessed,
                "left": clue.left(),
            })),
            "history": round.history,
            "picks": picks,
            "remaining": { "red": round.remaining(Team::Red), "blue": round.remaining(Team::Blue) },
            "deadline_ms": round.deadline.map(|(_, wall)| wall),
            "turns": round.turns,
            "turns_left": round.turns_left,
            "winner": round.winner,
            "reason": round.reason,
            "ended": round.ended,
            "key": key,
        })
    }

    fn summary_value(&self, table: &Table) -> Value {
        let round = self.round.as_ref();
        let team = |team: Team| -> Vec<UserId> {
            self.seats
                .iter()
                .filter(|seat| seat.team == Some(team))
                .map(|seat| seat.user_id)
                .collect()
        };
        json!({
            "kind": KIND,
            "match": self.match_no,
            "mode": round.map(|round| round.mode),
            "winner": round.and_then(|round| round.winner),
            "reason": round.and_then(|round| round.reason),
            "teams": { "red": team(Team::Red), "blue": team(Team::Blue) },
            "spymasters": {
                "red": self.spymaster(Team::Red),
                "blue": self.spymaster(Team::Blue),
            },
            "remaining": round.map(|round| json!({
                "red": round.remaining(Team::Red),
                "blue": round.remaining(Team::Blue),
            })),
            "clues": round.map_or(0, |round| round.history.len()),
            "turns": round.map_or(0, |round| round.turns),
            "ended_at": table.wall_ms,
        })
    }

    fn roster_playing(&mut self, table: &Table) -> Vec<GameEffect> {
        let present = Self::present(table);
        let Some(mode) = self.round.as_ref().map(|round| round.mode) else {
            return Vec::new();
        };
        if mode == Mode::Coop {
            if self
                .seats
                .iter()
                .all(|seat| !present.contains(&seat.user_id))
            {
                return self.finish(None, "stopped", table);
            }
            let mut joined = false;
            for user_id in &present {
                if self.seat_of(*user_id).is_none() {
                    self.seats.push(Seat {
                        user_id: *user_id,
                        team: Some(Team::Red),
                        role: Role::Agent,
                    });
                    joined = true;
                }
            }
            return if joined {
                vec![GameEffect::Public]
            } else {
                Vec::new()
            };
        }
        let mut changed = false;
        for user_id in &present {
            if self.seat_of(*user_id).is_none() {
                let red = self.team_of(Team::Red).len();
                let blue = self.team_of(Team::Blue).len();
                let team = if red <= blue { Team::Red } else { Team::Blue };
                self.seats.push(Seat {
                    user_id: *user_id,
                    team: Some(team),
                    role: Role::Agent,
                });
                changed = true;
            }
        }
        for team in [Team::Red, Team::Blue] {
            let here: Vec<Seat> = self
                .team_of(team)
                .into_iter()
                .filter(|seat| present.contains(&seat.user_id))
                .collect();
            if here.is_empty() {
                return self.finish(Some(team.other()), "forfeit", table);
            }
            let leader_here = here.iter().any(|seat| seat.role == Role::Spymaster);
            if !leader_here {
                if let Some(old) = self.spymaster(team) {
                    if let Some(seat) = self.seat_mut(old) {
                        seat.role = Role::Agent;
                    }
                }
                let successor = here[0].user_id;
                if let Some(seat) = self.seat_mut(successor) {
                    seat.role = Role::Spymaster;
                }
                *self.spied.entry(successor).or_insert(0) += 1;
                changed = true;
            }
        }
        if changed {
            vec![GameEffect::Public]
        } else {
            Vec::new()
        }
    }
}

impl GameEngine for Codenames {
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
            "seat" => self.seat(user_id, action, table),
            "balance" => self.balance(user_id, table),
            "shuffle" => self.shuffle_teams(user_id, table),
            "start" | "rematch" => self.start(user_id, table),
            "clue" => self.give_clue(user_id, action, table),
            "pick" => self.pick(user_id, action),
            "reveal" => self.reveal(user_id, action, table),
            "pass" => self.pass(user_id, table),
            "stop" => self.stop(user_id, table),
            "lobby" => self.back_to_lobby(user_id, table),
            _ => Err(GameError::Malformed),
        }
    }

    fn state_for(&self, viewer: UserId, _journal_from: usize, table: &Table) -> Value {
        let you = self.seat_of(viewer);
        json!({
            "kind": KIND,
            "phase": self.phase.name(),
            "options": self.options_value(),
            "match": self.match_no,
            "server_now": table.wall_ms,
            "seats": self.seats,
            "you": you.map(|seat| json!({ "team": seat.team, "role": seat.role })),
            "mode_hint": if Self::present(table).len() >= VERSUS_MIN { Mode::Versus } else { Mode::Coop },
            "board": self.board_value(viewer),
        })
    }

    fn tick(&mut self, table: &Table) -> Vec<GameEffect> {
        if self.phase != Phase::Playing {
            return Vec::new();
        }
        let expired = self
            .round
            .as_ref()
            .and_then(|round| round.deadline)
            .is_some_and(|(deadline, _)| table.now >= deadline);
        if expired {
            self.end_turn("timeout", table)
        } else {
            Vec::new()
        }
    }

    fn roster(&mut self, table: &Table) -> Vec<GameEffect> {
        match self.phase {
            Phase::Lobby => {
                if self.sync_lobby(table) {
                    vec![GameEffect::Public]
                } else {
                    Vec::new()
                }
            }
            Phase::Playing => self.roster_playing(table),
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
        self.phase == Phase::Playing && self.seat_of(user_id).is_some()
    }
}

#[cfg(test)]
#[path = "codenames_tests.rs"]
mod tests;
