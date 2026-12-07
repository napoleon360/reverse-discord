use super::dice::Dice;
use super::ink::{Ink, InkLimits};
use super::{GameEffect, GameEngine, Standing, Table};
use rcord_proto::activity::{ActivityPhase, GameError};
use rcord_proto::ids::UserId;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const KIND: &str = "gartic";
pub const WRITE_CHOICES: [u16; 6] = [20, 30, 45, 60, 90, 120];
pub const DRAW_CHOICES: [u16; 7] = [30, 45, 60, 90, 120, 150, 180];
pub const CLASSIC: (u16, u16) = (45, 90);
pub const EXPRESS: (u16, u16) = (30, 45);
pub const SENTENCE_MAX_CHARS: usize = 120;
pub const DUO_STEPS: usize = 4;
pub const SOLO_STEPS: usize = 4;
pub const OPS_PER_ACTION: usize = 24;
pub const PAGE_POINTS_MAX: usize = 6_000;
pub const PAGE_ITEMS_MAX: usize = 600;
pub const PAGE_OPS_MAX: usize = 1_500;
pub const AUTO_PAGE: Duration = Duration::from_secs(4);
pub const REACTIONS: [&str; 5] = ["rire", "bravo", "coeur", "surprise", "feu"];
pub const EXCERPT_POINTS_PER_PAGE: usize = 900;
pub const EXCERPT_BYTES_MAX: usize = 40 * 1024;
pub const EXCERPT_GRID: i32 = 5;
const DEFAULT_BACKGROUND: &str = "#ffffff";
const PAGE_LIMITS: InkLimits = InkLimits {
    per_action: OPS_PER_ACTION,
    points: PAGE_POINTS_MAX,
    items: PAGE_ITEMS_MAX,
    ops: PAGE_OPS_MAX,
};
const ALBUM_TAG: u64 = 1 << 16;

pub const fn steps_for(players: usize) -> usize {
    match players {
        0 | 1 => SOLO_STEPS,
        2 => DUO_STEPS,
        many => many,
    }
}

pub const fn notebook_of(players: usize, slot: usize, step: usize) -> usize {
    if players == 0 {
        0
    } else {
        (slot + step) % players
    }
}

pub const fn author_of(players: usize, notebook: usize, step: usize) -> usize {
    if players == 0 {
        0
    } else {
        (notebook + players - step % players) % players
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    Write,
    Draw,
}

pub const fn task_at(solo: bool, step: usize) -> Task {
    if solo || step % 2 == 1 {
        Task::Draw
    } else {
        Task::Write
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    #[default]
    Classic,
    Express,
    Custom,
}

const fn default_write() -> u16 {
    CLASSIC.0
}

const fn default_draw() -> u16 {
    CLASSIC.1
}

const fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GarticOptions {
    #[serde(default)]
    pub pace: Pace,
    #[serde(default = "default_write")]
    pub write_s: u16,
    #[serde(default = "default_draw")]
    pub draw_s: u16,
    #[serde(default)]
    pub post_summary: bool,
    #[serde(default = "yes")]
    pub announce: bool,
}

impl Default for GarticOptions {
    fn default() -> Self {
        Self {
            pace: Pace::Classic,
            write_s: CLASSIC.0,
            draw_s: CLASSIC.1,
            post_summary: false,
            announce: true,
        }
    }
}

impl GarticOptions {
    fn parse(value: &Value) -> Option<Self> {
        let mut options: Self = serde_json::from_value(value.clone()).ok()?;
        match options.pace {
            Pace::Classic => (options.write_s, options.draw_s) = CLASSIC,
            Pace::Express => (options.write_s, options.draw_s) = EXPRESS,
            Pace::Custom => {}
        }
        (WRITE_CHOICES.contains(&options.write_s) && DRAW_CHOICES.contains(&options.draw_s))
            .then_some(options)
    }

    const fn seconds(&self, task: Task) -> u16 {
        match task {
            Task::Write => self.write_s,
            Task::Draw => self.draw_s,
        }
    }
}

pub fn clean_sentence(raw: &str) -> Option<String> {
    let text: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|letter| !letter.is_control())
        .collect();
    (text.chars().count() <= SENTENCE_MAX_CHARS).then_some(text)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub author: Option<UserId>,
    pub task: Task,
    pub text: String,
    pub ink: Ink,
    pub ops: Vec<Value>,
    pub done: bool,
    pub blank: bool,
    pub reactions: BTreeMap<UserId, &'static str>,
}

impl Page {
    fn new(author: Option<UserId>, task: Task) -> Self {
        Self {
            author,
            task,
            text: String::new(),
            ink: Ink::new(DEFAULT_BACKGROUND),
            ops: Vec::new(),
            done: false,
            blank: false,
            reactions: BTreeMap::new(),
        }
    }

    fn empty(&self) -> bool {
        match self.task {
            Task::Write => self.text.trim().is_empty(),
            Task::Draw => self.ops.is_empty(),
        }
    }

    fn seal(&mut self) {
        self.done = true;
        self.blank = self.empty();
    }

    fn header(&self, index: usize) -> Value {
        json!({
            "t": "page",
            "index": index,
            "task": self.task,
            "author": self.author,
            "text": self.text,
            "blank": self.blank,
            "background": self.ink.background,
        })
    }

    fn reaction_counts(&self) -> BTreeMap<&'static str, usize> {
        let mut counts = BTreeMap::new();
        for kind in self.reactions.values() {
            *counts.entry(*kind).or_insert(0) += 1;
        }
        counts
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notebook {
    pub owner: UserId,
    pub pages: Vec<Page>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Album {
    pub notebook: usize,
    pub cursor: usize,
    pub seen: Vec<usize>,
    pub auto: bool,
    next_at: Option<Instant>,
    pub entries: Vec<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Lobby,
    Playing,
    Reveal,
    Over,
}

impl Phase {
    const fn name(self) -> &'static str {
        match self {
            Self::Lobby => "lobby",
            Self::Playing => "playing",
            Self::Reveal => "reveal",
            Self::Over => "match_over",
        }
    }
}

pub struct Gartic {
    options: GarticOptions,
    pub phase: Phase,
    dice: Dice,
    match_no: u64,
    pub order: Vec<UserId>,
    pub notebooks: Vec<Notebook>,
    pub step: usize,
    pub steps: usize,
    pub solo: bool,
    deadline: Option<(Instant, i64)>,
    pub album: Album,
}

impl Gartic {
    pub fn new(settings: &Value) -> Self {
        Self {
            options: GarticOptions::parse(settings).unwrap_or_default(),
            phase: Phase::Lobby,
            dice: Dice::System,
            match_no: 0,
            order: Vec::new(),
            notebooks: Vec::new(),
            step: 0,
            steps: 0,
            solo: false,
            deadline: None,
            album: Album::default(),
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

    pub fn handled(&self, viewer: UserId) -> Option<(usize, usize)> {
        if self.phase != Phase::Playing {
            return None;
        }
        let slot = self.order.iter().position(|user_id| *user_id == viewer)?;
        if self.solo {
            let pages = self.notebooks.first()?.pages.len();
            return pages.checked_sub(1).map(|page| (0, page));
        }
        Some((notebook_of(self.order.len(), slot, self.step), self.step))
    }

    fn page(&self, at: (usize, usize)) -> Option<&Page> {
        self.notebooks
            .get(at.0)
            .and_then(|notebook| notebook.pages.get(at.1))
    }

    fn prompt_of(&self, viewer: UserId) -> Option<&Page> {
        let (notebook, page) = self.handled(viewer)?;
        let previous = page.checked_sub(1)?;
        self.page((notebook, previous))
    }

    fn view_ops(&self, viewer: UserId) -> &[Value] {
        match self.phase {
            Phase::Playing => {
                let Some(at) = self.handled(viewer) else {
                    return &[];
                };
                match self.page(at) {
                    Some(own) if own.task == Task::Draw => &own.ops,
                    _ => self
                        .prompt_of(viewer)
                        .filter(|prompt| prompt.task == Task::Draw)
                        .map_or(&[], |prompt| prompt.ops.as_slice()),
                }
            }
            Phase::Lobby | Phase::Reveal | Phase::Over => &[],
        }
    }

    fn view_key(&self, viewer: UserId) -> u64 {
        let base = self.match_no << 24;
        match self.phase {
            Phase::Playing => {
                let step = u64::try_from(self.step).unwrap_or(0) + 1;
                let notebook = self
                    .handled(viewer)
                    .map_or(0, |(notebook, _)| u64::try_from(notebook).unwrap_or(0) + 1);
                base | (step << 8) | notebook
            }
            Phase::Reveal | Phase::Over => {
                base | ALBUM_TAG | u64::try_from(self.album.notebook).unwrap_or(0)
            }
            Phase::Lobby => base,
        }
    }

    fn view_len(&self, viewer: UserId) -> usize {
        match self.phase {
            Phase::Reveal | Phase::Over => self.album.entries.len(),
            Phase::Playing => self.view_ops(viewer).len(),
            Phase::Lobby => 0,
        }
    }

    fn view_entries(&self, viewer: UserId, from: usize) -> Vec<Value> {
        match self.phase {
            Phase::Reveal | Phase::Over => self.album.entries.iter().skip(from).cloned().collect(),
            Phase::Playing => self
                .view_ops(viewer)
                .iter()
                .skip(from)
                .map(|op| json!({ "t": "op", "op": op }))
                .collect(),
            Phase::Lobby => Vec::new(),
        }
    }

    fn journal_for(&self, viewer: UserId, from: usize) -> Value {
        let from = from.min(self.view_len(viewer));
        json!({
            "round": self.view_key(viewer),
            "from": from,
            "entries": self.view_entries(viewer, from),
        })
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
            .and_then(GarticOptions::parse)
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

    fn solo_prompt(&mut self) -> String {
        let words: Vec<&String> = super::sketch::bank()
            .iter()
            .flat_map(|pack| &pack.words)
            .collect();
        let used: Vec<&str> = self
            .notebooks
            .first()
            .map(|notebook| {
                notebook
                    .pages
                    .iter()
                    .filter(|page| page.author.is_none())
                    .map(|page| page.text.as_str())
                    .collect()
            })
            .unwrap_or_default();
        let fresh: Vec<&String> = words
            .iter()
            .copied()
            .filter(|word| !used.contains(&word.as_str()))
            .collect();
        let pool = if fresh.is_empty() { words } else { fresh };
        let index = self.dice.below(pool.len());
        pool.get(index)
            .map_or_else(String::new, |word| (*word).clone())
    }

    fn open_step(&mut self, table: &Table) {
        let task = task_at(self.solo, self.step);
        let seconds = u64::from(self.options.seconds(task));
        self.deadline = Some((
            table.now + Duration::from_secs(seconds),
            table
                .wall_ms
                .saturating_add(i64::try_from(seconds * 1000).unwrap_or(0)),
        ));
        if self.solo {
            let prompt = self.solo_prompt();
            let author = self.order.first().copied();
            if let Some(notebook) = self.notebooks.first_mut() {
                let mut given = Page::new(None, Task::Write);
                given.text = prompt;
                given.done = true;
                notebook.pages.push(given);
                notebook.pages.push(Page::new(author, Task::Draw));
            }
            return;
        }
        let players = self.order.len();
        for (index, notebook) in self.notebooks.iter_mut().enumerate() {
            let author = self.order[author_of(players, index, self.step)];
            notebook.pages.push(Page::new(Some(author), task));
        }
    }

    fn start(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if !matches!(self.phase, Phase::Lobby | Phase::Over) {
            return Err(GameError::WrongPhase);
        }
        let mut players: Vec<UserId> = table
            .members
            .iter()
            .filter(|member| member.player && member.connected)
            .map(|member| member.user_id)
            .collect();
        if !players.contains(&table.host_id) {
            return Err(GameError::NotAPlayer);
        }
        self.dice.shuffle(&mut players);
        self.solo = players.len() == 1;
        self.steps = steps_for(players.len());
        self.notebooks = players
            .iter()
            .take(if self.solo { 1 } else { players.len() })
            .map(|owner| Notebook {
                owner: *owner,
                pages: Vec::new(),
            })
            .collect();
        self.order = players;
        self.step = 0;
        self.match_no += 1;
        self.album = Album::default();
        self.phase = Phase::Playing;
        self.open_step(table);
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Playing),
        ])
    }

    fn own_page(&mut self, user_id: UserId) -> Result<&mut Page, GameError> {
        if self.phase != Phase::Playing {
            return Err(GameError::WrongPhase);
        }
        let (notebook, page) = self.handled(user_id).ok_or(GameError::NotAPlayer)?;
        self.notebooks
            .get_mut(notebook)
            .and_then(|notebook| notebook.pages.get_mut(page))
            .ok_or(GameError::WrongPhase)
    }

    fn write(&mut self, user_id: UserId, action: &Value) -> Result<Vec<GameEffect>, GameError> {
        let text = action
            .get("text")
            .and_then(Value::as_str)
            .and_then(clean_sentence)
            .ok_or(GameError::InvalidAnswer)?;
        let page = self.own_page(user_id)?;
        if page.task != Task::Write {
            return Err(GameError::WrongPhase);
        }
        if page.done {
            return Err(GameError::AlreadyAnswered);
        }
        page.text = text;
        Ok(Vec::new())
    }

    fn draw(&mut self, user_id: UserId, action: &Value) -> Result<Vec<GameEffect>, GameError> {
        let page = self.own_page(user_id)?;
        if page.task != Task::Draw {
            return Err(GameError::NotDrawer);
        }
        if page.done {
            return Err(GameError::AlreadyAnswered);
        }
        let accepted = page.ink.absorb(action.get("ops"), PAGE_LIMITS)?;
        page.ops.extend(accepted);
        Ok(vec![GameEffect::Echo(user_id)])
    }

    fn mark(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        let done = action.get("done").and_then(Value::as_bool).unwrap_or(true);
        let page = self.own_page(user_id)?;
        if done && page.task == Task::Write && page.empty() {
            return Err(GameError::InvalidAnswer);
        }
        if page.done == done {
            return Ok(Vec::new());
        }
        page.done = done;
        if self.everyone_done(table) {
            return Ok(self.advance(table));
        }
        Ok(vec![GameEffect::Public])
    }

    fn connected(table: &Table, user_id: UserId) -> bool {
        table
            .members
            .iter()
            .any(|member| member.user_id == user_id && member.player && member.connected)
    }

    fn everyone_done(&self, table: &Table) -> bool {
        self.order
            .iter()
            .filter(|user_id| Self::connected(table, **user_id))
            .all(|user_id| {
                self.handled(*user_id)
                    .and_then(|at| self.page(at))
                    .is_none_or(|page| page.done)
            })
    }

    fn ready(&self) -> Vec<UserId> {
        self.order
            .iter()
            .copied()
            .filter(|user_id| {
                self.handled(*user_id)
                    .and_then(|at| self.page(at))
                    .is_some_and(|page| page.done)
            })
            .collect()
    }

    fn advance(&mut self, table: &Table) -> Vec<GameEffect> {
        let current = self.step;
        let solo = self.solo;
        for notebook in &mut self.notebooks {
            let index = if solo {
                notebook.pages.len().saturating_sub(1)
            } else {
                current
            };
            if let Some(page) = notebook.pages.get_mut(index) {
                page.seal();
            }
        }
        self.step += 1;
        if self.step >= self.steps {
            return self.open_album();
        }
        self.open_step(table);
        vec![GameEffect::Public]
    }

    fn open_album(&mut self) -> Vec<GameEffect> {
        self.phase = Phase::Reveal;
        self.deadline = None;
        self.album = Album {
            notebook: 0,
            cursor: 0,
            seen: vec![0; self.notebooks.len()],
            auto: false,
            next_at: None,
            entries: Vec::new(),
        };
        self.switch_notebook(0);
        vec![GameEffect::Public]
    }

    fn page_entries(page: &Page, index: usize) -> Vec<Value> {
        let mut entries = Vec::with_capacity(page.ops.len() + 1);
        entries.push(page.header(index));
        entries.extend(
            page.ops
                .iter()
                .map(|op| json!({ "t": "op", "page": index, "op": op })),
        );
        entries
    }

    fn switch_notebook(&mut self, index: usize) {
        let Some(notebook) = self.notebooks.get(index) else {
            return;
        };
        let seen = self.album.seen.get(index).copied().unwrap_or(0).max(1);
        if let Some(slot) = self.album.seen.get_mut(index) {
            *slot = seen;
        }
        self.album.notebook = index;
        self.album.cursor = seen;
        self.album.entries = notebook
            .pages
            .iter()
            .take(seen)
            .enumerate()
            .flat_map(|(page_index, page)| Self::page_entries(page, page_index))
            .collect();
    }

    fn album_next(&mut self, table: &Table) -> Vec<GameEffect> {
        let index = self.album.notebook;
        let total = self
            .notebooks
            .get(index)
            .map_or(0, |notebook| notebook.pages.len());
        let seen = self.album.seen.get(index).copied().unwrap_or(0);
        if self.album.cursor < seen {
            self.album.cursor += 1;
        } else if seen < total {
            let page_entries = self.notebooks[index]
                .pages
                .get(seen)
                .map(|page| Self::page_entries(page, seen))
                .unwrap_or_default();
            self.album.entries.extend(page_entries);
            if let Some(slot) = self.album.seen.get_mut(index) {
                *slot = seen + 1;
            }
            self.album.cursor = seen + 1;
        } else if index + 1 < self.notebooks.len() {
            self.switch_notebook(index + 1);
        } else if self.phase == Phase::Reveal {
            return self.finish(table);
        } else {
            self.album.auto = false;
            self.album.next_at = None;
        }
        vec![GameEffect::Public]
    }

    fn album_prev(&mut self) -> Vec<GameEffect> {
        if self.album.cursor > 1 {
            self.album.cursor -= 1;
        } else if self.album.notebook > 0 {
            self.switch_notebook(self.album.notebook - 1);
        } else {
            return Vec::new();
        }
        vec![GameEffect::Public]
    }

    fn album_move(
        &mut self,
        user_id: UserId,
        action: &Value,
        table: &Table,
    ) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        if !matches!(self.phase, Phase::Reveal | Phase::Over) || self.album.seen.is_empty() {
            return Err(GameError::WrongPhase);
        }
        let effects = match action.get("move").and_then(Value::as_str) {
            Some("next") => self.album_next(table),
            Some("prev") => self.album_prev(),
            Some("notebook") => {
                let next = self.album.notebook + 1;
                if next < self.notebooks.len() {
                    self.switch_notebook(next);
                    vec![GameEffect::Public]
                } else if self.phase == Phase::Reveal {
                    self.finish(table)
                } else {
                    Vec::new()
                }
            }
            Some("auto") => {
                self.album.auto = !self.album.auto;
                self.album.next_at = self.album.auto.then(|| table.now + AUTO_PAGE);
                vec![GameEffect::Public]
            }
            Some("finish") if self.phase == Phase::Reveal => self.finish(table),
            _ => return Err(GameError::Malformed),
        };
        Ok(effects)
    }

    fn react(&mut self, user_id: UserId, action: &Value) -> Result<Vec<GameEffect>, GameError> {
        if !matches!(self.phase, Phase::Reveal | Phase::Over) || self.album.seen.is_empty() {
            return Err(GameError::WrongPhase);
        }
        let kind = action
            .get("reaction")
            .and_then(Value::as_str)
            .and_then(|raw| REACTIONS.iter().copied().find(|kind| *kind == raw))
            .ok_or(GameError::Malformed)?;
        let page_index = action
            .get("page")
            .and_then(Value::as_u64)
            .and_then(|page| usize::try_from(page).ok())
            .ok_or(GameError::Malformed)?;
        let notebook = self.album.notebook;
        if page_index >= self.album.seen.get(notebook).copied().unwrap_or(0) {
            return Err(GameError::IllegalMove);
        }
        let page = self
            .notebooks
            .get_mut(notebook)
            .and_then(|notebook| notebook.pages.get_mut(page_index))
            .ok_or(GameError::IllegalMove)?;
        if page.reactions.get(&user_id) == Some(&kind) {
            page.reactions.remove(&user_id);
        } else {
            page.reactions.insert(user_id, kind);
        }
        Ok(vec![GameEffect::Public])
    }

    fn excerpt_strokes(page: &Page) -> Vec<Value> {
        let mut strokes: Vec<(String, Value, Vec<[i32; 2]>)> = Vec::new();
        let mut hidden: Vec<String> = Vec::new();
        for op in &page.ops {
            match op.get("kind").and_then(Value::as_str) {
                Some("stroke") => {
                    let Some(id) = op.get("id").and_then(Value::as_str) else {
                        continue;
                    };
                    let points: Vec<[i32; 2]> = op
                        .get("points")
                        .and_then(Value::as_array)
                        .map(|points| {
                            points
                                .iter()
                                .filter_map(|point| {
                                    let x = point.get(0).and_then(Value::as_i64)?;
                                    let y = point.get(1).and_then(Value::as_i64)?;
                                    Some([i32::try_from(x).ok()?, i32::try_from(y).ok()?])
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if let Some(found) = strokes.iter_mut().find(|(known, _, _)| known == id) {
                        found.2.extend(points);
                    } else {
                        let style = json!({
                            "c": op.get("color").cloned().unwrap_or(Value::Null),
                            "w": op.get("width").cloned().unwrap_or(Value::Null),
                            "t": op.get("tool").cloned().unwrap_or(Value::Null),
                        });
                        strokes.push((id.to_string(), style, points));
                    }
                }
                Some("remove") => {
                    if let Some(id) = op.get("id").and_then(Value::as_str) {
                        hidden.push(id.to_string());
                    }
                }
                Some("restore") => {
                    if let Some(id) = op.get("id").and_then(Value::as_str) {
                        hidden.retain(|known| known != id);
                    }
                }
                Some("clear") => {
                    hidden = strokes.iter().map(|(id, _, _)| id.clone()).collect();
                }
                _ => {}
            }
        }
        let visible: Vec<(Value, Vec<[i32; 2]>)> = strokes
            .into_iter()
            .filter(|(id, _, _)| !hidden.contains(id))
            .map(|(_, style, points)| (style, points))
            .collect();
        let total: usize = visible.iter().map(|(_, points)| points.len()).sum();
        let stride = total.div_ceil(EXCERPT_POINTS_PER_PAGE).max(1);
        let mut counted = 0usize;
        visible
            .into_iter()
            .filter_map(|(style, points)| {
                let mut kept: Vec<i32> = Vec::new();
                for point in &points {
                    if counted.is_multiple_of(stride) {
                        kept.push(point[0] / EXCERPT_GRID);
                        kept.push(point[1] / EXCERPT_GRID);
                    }
                    counted += 1;
                }
                (!kept.is_empty()).then(|| {
                    let mut stroke = style;
                    if let Some(object) = stroke.as_object_mut() {
                        object.insert("p".into(), json!(kept));
                    }
                    stroke
                })
            })
            .collect()
    }

    fn excerpt(&self) -> Option<Value> {
        if self.solo || !self.options.post_summary {
            return None;
        }
        let best = self
            .notebooks
            .iter()
            .enumerate()
            .max_by_key(|(index, notebook)| {
                let liked: usize = notebook.pages.iter().map(|page| page.reactions.len()).sum();
                (liked, std::cmp::Reverse(*index))
            })
            .map(|(index, _)| index)?;
        let notebook = &self.notebooks[best];
        let mut pages: Vec<Value> = notebook
            .pages
            .iter()
            .map(|page| match page.task {
                Task::Write => json!({
                    "task": "write",
                    "author": page.author,
                    "text": page.text,
                    "blank": page.blank,
                }),
                Task::Draw => json!({
                    "task": "draw",
                    "author": page.author,
                    "background": page.ink.background,
                    "blank": page.blank,
                    "strokes": Self::excerpt_strokes(page),
                }),
            })
            .collect();
        loop {
            let value = json!({ "owner": notebook.owner, "grid": EXCERPT_GRID, "pages": pages });
            if value.to_string().len() <= EXCERPT_BYTES_MAX {
                return Some(value);
            }
            pages.pop()?;
        }
    }

    fn summary_value(&self, table: &Table) -> Value {
        json!({
            "kind": KIND,
            "match": self.match_no,
            "solo": self.solo,
            "players": self.order,
            "notebooks": self.notebooks.len(),
            "steps": self.steps,
            "pace": self.options.pace,
            "notebook": self.excerpt(),
            "ended_at": table.wall_ms,
        })
    }

    fn finish(&mut self, table: &Table) -> Vec<GameEffect> {
        self.phase = Phase::Over;
        self.deadline = None;
        self.album.auto = false;
        self.album.next_at = None;
        let mut effects = vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Finished),
        ];
        if !self.solo {
            let standings: Vec<Standing> = self
                .order
                .iter()
                .map(|user_id| Standing {
                    user_id: *user_id,
                    won: false,
                    score: None,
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

    fn stop(&mut self, user_id: UserId, table: &Table) -> Result<Vec<GameEffect>, GameError> {
        Self::host_only(user_id, table)?;
        match self.phase {
            Phase::Playing => {
                self.phase = Phase::Over;
                self.deadline = None;
                Ok(vec![
                    GameEffect::Public,
                    GameEffect::Phase(ActivityPhase::Finished),
                ])
            }
            Phase::Reveal => Ok(self.finish(table)),
            Phase::Lobby | Phase::Over => Err(GameError::WrongPhase),
        }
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
        self.notebooks.clear();
        self.order.clear();
        self.album = Album::default();
        Ok(vec![
            GameEffect::Public,
            GameEffect::Phase(ActivityPhase::Lobby),
        ])
    }

    fn play_view(&self, viewer: UserId) -> Value {
        let task = self
            .handled(viewer)
            .and_then(|at| self.page(at))
            .map(|page| page.task);
        let own = self.handled(viewer).and_then(|at| self.page(at));
        let prompt = self.prompt_of(viewer).map(|page| {
            json!({
                "task": page.task,
                "text": if page.task == Task::Write { Some(page.text.clone()) } else { None },
                "blank": page.empty(),
                "background": page.ink.background,
            })
        });
        let draft = own.map(|page| {
            json!({
                "text": page.text,
                "background": page.ink.background,
                "done": page.done,
                "points": page.ink.points,
            })
        });
        json!({
            "step": self.step,
            "steps": self.steps,
            "task": task,
            "prompt": prompt,
            "draft": draft,
            "ready": self.ready(),
            "total": self.order.len(),
            "deadline_ms": self.deadline.map(|(_, wall)| wall),
        })
    }

    fn album_view(&self, viewer: UserId) -> Value {
        let index = self.album.notebook;
        let seen = self.album.seen.get(index).copied().unwrap_or(0);
        let pages: Vec<Value> = self
            .notebooks
            .get(index)
            .map(|notebook| {
                notebook
                    .pages
                    .iter()
                    .take(seen)
                    .enumerate()
                    .map(|(page_index, page)| {
                        json!({
                            "index": page_index,
                            "task": page.task,
                            "author": page.author,
                            "text": page.text,
                            "blank": page.blank,
                            "reactions": page.reaction_counts(),
                            "mine": page.reactions.get(&viewer),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let notebooks: Vec<Value> = self
            .notebooks
            .iter()
            .map(|notebook| json!({ "owner": notebook.owner, "pages": notebook.pages.len() }))
            .collect();
        json!({
            "notebook": index,
            "cursor": self.album.cursor,
            "seen": self.album.seen,
            "auto": self.album.auto,
            "notebooks": notebooks,
            "pages": pages,
        })
    }
}

impl GameEngine for Gartic {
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
            "write" => self.write(user_id, action),
            "draw" => self.draw(user_id, action),
            "done" => self.mark(user_id, action, table),
            "album" => self.album_move(user_id, action, table),
            "react" => self.react(user_id, action),
            "stop" => self.stop(user_id, table),
            "lobby" => self.back_to_lobby(user_id, table),
            _ => Err(GameError::Malformed),
        }
    }

    fn state_for(&self, viewer: UserId, journal_from: usize, table: &Table) -> Value {
        let players: Vec<UserId> = if self.phase == Phase::Lobby {
            table.players()
        } else {
            self.order.clone()
        };
        json!({
            "kind": KIND,
            "phase": self.phase.name(),
            "options": self.options_value(),
            "match": self.match_no,
            "server_now": table.wall_ms,
            "solo": self.solo,
            "players": players,
            "play": if self.phase == Phase::Playing { self.play_view(viewer) } else { Value::Null },
            "album": if matches!(self.phase, Phase::Reveal | Phase::Over) { self.album_view(viewer) } else { Value::Null },
            "journal": self.journal_for(viewer, journal_from),
        })
    }

    fn delta_for(&self, viewer: UserId, journal_from: usize, _table: &Table) -> Value {
        json!({
            "kind": KIND,
            "delta": true,
            "journal": self.journal_for(viewer, journal_from),
        })
    }

    fn tick(&mut self, table: &Table) -> Vec<GameEffect> {
        match self.phase {
            Phase::Playing => {
                let expired = self
                    .deadline
                    .is_some_and(|(deadline, _)| table.now >= deadline);
                if expired {
                    self.advance(table)
                } else {
                    Vec::new()
                }
            }
            Phase::Reveal | Phase::Over => {
                let due =
                    self.album.auto && self.album.next_at.is_some_and(|next| table.now >= next);
                if !due {
                    return Vec::new();
                }
                self.album.next_at = Some(table.now + AUTO_PAGE);
                self.album_next(table)
            }
            Phase::Lobby => Vec::new(),
        }
    }

    fn roster(&mut self, table: &Table) -> Vec<GameEffect> {
        match self.phase {
            Phase::Lobby => vec![GameEffect::Public],
            Phase::Playing => {
                let anyone = self.order.iter().any(|user_id| {
                    table
                        .members
                        .iter()
                        .any(|member| member.user_id == *user_id)
                });
                if !anyone {
                    self.phase = Phase::Over;
                    self.deadline = None;
                    return vec![
                        GameEffect::Public,
                        GameEffect::Phase(ActivityPhase::Finished),
                    ];
                }
                if self.everyone_done(table) {
                    return self.advance(table);
                }
                Vec::new()
            }
            Phase::Reveal | Phase::Over => Vec::new(),
        }
    }

    fn journal_len(&self) -> usize {
        self.album.entries.len()
    }

    fn journal_key(&self) -> u64 {
        (self.match_no << 24) | ALBUM_TAG | u64::try_from(self.album.notebook).unwrap_or(0)
    }

    fn journal_len_for(&self, viewer: UserId) -> usize {
        self.view_len(viewer)
    }

    fn journal_key_for(&self, viewer: UserId) -> u64 {
        self.view_key(viewer)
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
            Phase::Playing | Phase::Reveal => ActivityPhase::Playing,
            Phase::Over => ActivityPhase::Finished,
        }
    }

    fn holds(&self, user_id: UserId) -> bool {
        self.phase == Phase::Playing && self.order.contains(&user_id)
    }
}

#[cfg(test)]
#[path = "gartic_tests.rs"]
mod tests;
