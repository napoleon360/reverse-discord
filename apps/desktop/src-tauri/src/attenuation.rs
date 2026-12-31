use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const JOURNAL_FILE: &str = "attenuation.json";
pub const RAMP_DOWN: Duration = Duration::from_millis(180);
pub const RAMP_UP: Duration = Duration::from_millis(700);
pub const WATCHDOG: Duration = Duration::from_secs(4);
pub const RAMP_TICK: Duration = Duration::from_millis(40);
pub const HOLD_TICK: Duration = Duration::from_millis(400);
pub const SETTLE: Duration = Duration::from_secs(12);
pub const SETTLE_TICK: Duration = Duration::from_secs(1);
pub const STALE_TICK: Duration = Duration::from_secs(5);
pub const STALE_SLOW_TICK: Duration = Duration::from_secs(60);
pub const STALE_WINDOW: Duration = Duration::from_secs(300);
const GRAIN: f32 = 0.005;
const MARK: f32 = 0.0007;
const EXACT: f32 = 0.000_05;
const UNMARKED_TOLERANCE: f32 = 0.02;
const SETTLED: f32 = 0.001;
const MAX_DEPTH: usize = 16;
const MAX_SESSIONS: usize = 512;
const MAX_KEY: usize = 1024;
const OWN_EXECUTABLE: &str = "rcord.exe";
const WEBVIEW_EXECUTABLE: &str = "msedgewebview2.exe";

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub key: String,
    pub group: String,
    pub pid: u32,
    pub volume: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Processes {
    entries: HashMap<u32, (u32, String)>,
}

impl Processes {
    #[cfg(any(test, windows))]
    pub fn insert(&mut self, pid: u32, parent: u32, executable: &str) {
        self.entries
            .insert(pid, (parent, executable.to_ascii_lowercase()));
    }

    fn knows(&self, pid: u32) -> bool {
        self.entries.contains_key(&pid)
    }

    pub fn executable(&self, pid: u32) -> Option<&str> {
        self.entries.get(&pid).map(|(_, name)| name.as_str())
    }

    fn ancestors(&self, pid: u32) -> Vec<u32> {
        let mut chain = Vec::new();
        let mut seen = BTreeSet::from([pid]);
        let mut current = pid;
        while chain.len() < MAX_DEPTH {
            let Some((parent, _)) = self.entries.get(&current) else {
                break;
            };
            if *parent == 0 || !seen.insert(*parent) {
                break;
            }
            chain.push(*parent);
            current = *parent;
        }
        chain
    }

    pub fn excluded(&self, pid: u32, own: u32) -> bool {
        if pid == own || self.executable(pid) == Some(OWN_EXECUTABLE) {
            return true;
        }
        if self.executable(pid) != Some(WEBVIEW_EXECUTABLE) {
            return false;
        }
        self.ancestors(pid)
            .into_iter()
            .any(|ancestor| ancestor == own || self.executable(ancestor) == Some(OWN_EXECUTABLE))
    }
}

pub trait SessionManager {
    fn sessions(&mut self) -> Result<(Vec<Session>, Option<Processes>), String>;
    fn set_volume(&mut self, key: &str, volume: f32) -> Result<(), String>;
}

impl SessionManager for Box<dyn SessionManager> {
    fn sessions(&mut self) -> Result<(Vec<Session>, Option<Processes>), String> {
        self.as_mut().sessions()
    }

    fn set_volume(&mut self, key: &str, volume: f32) -> Result<(), String> {
        self.as_mut().set_volume(key, volume)
    }
}

fn unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn same(left: f32, right: f32) -> bool {
    (unit(left) - unit(right)).abs() <= EXACT
}

fn near(left: f32, right: f32) -> bool {
    (unit(left) - unit(right)).abs() <= UNMARKED_TOLERANCE
}

fn marked(volume: f32) -> bool {
    let grains = ((volume - MARK) / GRAIN).round();
    grains >= 0.0 && (volume - grains * GRAIN - MARK).abs() <= EXACT
}

fn lowered_to(own: f32, factor: f32) -> f32 {
    if factor >= 1.0 {
        return own;
    }
    let level = (own * unit(factor) / GRAIN).round() * GRAIN + MARK;
    if level < own {
        level
    } else {
        own
    }
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= MAX_KEY
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct App {
    pub original: f32,
    pub depth: f32,
    #[serde(default)]
    pub windows: BTreeMap<String, f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unmarked: bool,
}

impl App {
    fn own(&self, key: &str, volume: f32) -> f32 {
        self.windows.get(key).copied().unwrap_or_else(|| {
            self.windows
                .values()
                .copied()
                .find(|own| same(lowered_to(*own, self.depth), volume))
                .unwrap_or(self.original)
        })
    }

    fn lowered(&self, key: &str, volume: f32) -> bool {
        let own = self.own(key, volume);
        if marked(volume) {
            return !same(volume, own);
        }
        let floor = lowered_to(own, self.depth);
        self.unmarked
            && volume < own - UNMARKED_TOLERANCE
            && if self.windows.contains_key(key) {
                volume >= floor - UNMARKED_TOLERANCE
            } else {
                near(volume, floor)
            }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Saved {
    original: f32,
    applied: f32,
    #[serde(default)]
    group: String,
    #[serde(default)]
    orphan: bool,
}

#[derive(Serialize)]
struct Document<'a> {
    apps: &'a BTreeMap<String, App>,
    sessions: BTreeMap<String, Saved>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Journal {
    pub apps: BTreeMap<String, App>,
}

fn entries<T: serde::de::DeserializeOwned>(
    document: &serde_json::Value,
    name: &str,
) -> Option<Vec<(String, T)>> {
    Some(
        document
            .get(name)?
            .as_object()?
            .iter()
            .filter(|(key, _)| valid_key(key))
            .filter_map(|(key, value)| {
                serde_json::from_value(value.clone())
                    .ok()
                    .map(|entry| (key.clone(), entry))
            })
            .take(MAX_SESSIONS)
            .collect(),
    )
}

fn from_sessions(sessions: Vec<(String, Saved)>) -> BTreeMap<String, App> {
    let mut apps = BTreeMap::new();
    for (key, saved) in sessions {
        let (original, applied) = (unit(saved.original), unit(saved.applied));
        let name = if saved.group.is_empty() {
            key.clone()
        } else {
            saved.group
        };
        if name.len() > MAX_KEY {
            continue;
        }
        let app = apps.entry(name).or_insert(App {
            original,
            depth: 1.0,
            windows: BTreeMap::new(),
            unmarked: true,
        });
        app.original = app.original.max(original);
        if original > 0.0 {
            app.depth = app.depth.min(unit(applied / original));
        }
        if !saved.orphan {
            app.windows.insert(key, original);
        }
    }
    apps
}

impl Journal {
    pub fn from_json(text: &str) -> Self {
        let document: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
        let apps = match entries::<App>(&document, "apps") {
            Some(apps) => apps
                .into_iter()
                .map(|(name, app)| {
                    let windows = app
                        .windows
                        .into_iter()
                        .filter(|(key, _)| valid_key(key))
                        .take(MAX_SESSIONS)
                        .map(|(key, own)| (key, unit(own)))
                        .collect();
                    (
                        name,
                        App {
                            original: unit(app.original),
                            depth: unit(app.depth),
                            windows,
                            unmarked: app.unmarked,
                        },
                    )
                })
                .collect(),
            None => from_sessions(entries(&document, "sessions").unwrap_or_default()),
        };
        Self { apps }
    }

    pub fn to_json(&self) -> serde_json::Result<String> {
        let mut sessions = BTreeMap::new();
        for (name, app) in &self.apps {
            for (key, own) in &app.windows {
                sessions.insert(
                    key.clone(),
                    Saved {
                        original: *own,
                        applied: lowered_to(*own, app.depth),
                        group: name.clone(),
                        orphan: false,
                    },
                );
            }
            if app.windows.is_empty() {
                sessions.insert(
                    name.clone(),
                    Saved {
                        original: app.original,
                        applied: lowered_to(app.original, app.depth),
                        group: name.clone(),
                        orphan: true,
                    },
                );
            }
        }
        serde_json::to_string(&Document {
            apps: &self.apps,
            sessions,
        })
    }

    pub fn read(path: &Path) -> std::io::Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Self::from_json(&String::from_utf8_lossy(&bytes))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = self.to_json().map_err(std::io::Error::other)?;
        let staging = path.with_extension("json.tmp");
        let mut file = std::fs::File::create(&staging)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&staging, path)
    }

    pub fn forget(path: &Path) -> std::io::Result<()> {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Held {
    app: String,
    volume: f32,
    ours: bool,
}

#[derive(Clone, Debug, Default)]
struct Ledger {
    journal: Journal,
    held: BTreeMap<String, Held>,
    released: BTreeSet<String>,
    stale: BTreeSet<String>,
}

impl Ledger {
    fn notice_closed(&mut self, sessions: &[Session], resumed: bool) {
        let live: BTreeSet<&str> = sessions
            .iter()
            .map(|session| session.key.as_str())
            .collect();
        let open: BTreeSet<&str> = sessions.iter().map(app_of).collect();
        let stale = &mut self.stale;
        self.held.retain(|key, held| {
            let here = live.contains(key.as_str());
            if !here && !held.ours {
                stale.insert(held.app.clone());
            }
            here
        });
        self.released.retain(|key| live.contains(key.as_str()));
        for (name, app) in &mut self.journal.apps {
            app.windows.retain(|key, _| live.contains(key.as_str()));
            if resumed && !open.contains(name.as_str()) {
                stale.insert(name.clone());
            }
        }
    }

    fn change(&mut self, session: &Session, volume: f32) {
        let name = app_of(session);
        self.stale.remove(name);
        if let Some(app) = self.journal.apps.get_mut(name) {
            app.original = volume;
            app.windows.insert(session.key.clone(), volume);
        }
    }

    fn judge(&mut self, session: &Session, ours: Option<bool>, lowering: bool) {
        let name = app_of(session);
        let volume = unit(session.volume);
        if let Some(held) = self.held.get(&session.key) {
            if !same(volume, held.volume) {
                let ours = held.ours;
                self.held.remove(&session.key);
                self.released.insert(session.key.clone());
                if !ours {
                    self.change(session, volume);
                }
            }
            return;
        }
        if let Some(app) = self.journal.apps.get_mut(name) {
            if app.lowered(&session.key, volume) {
                if let Some(ours) = ours {
                    if !ours {
                        let own = app.own(&session.key, volume);
                        app.windows.insert(session.key.clone(), own);
                    }
                    self.released.remove(&session.key);
                    self.held.insert(
                        session.key.clone(),
                        Held {
                            app: name.to_string(),
                            volume,
                            ours,
                        },
                    );
                }
                return;
            }
            if ours == Some(false) {
                match app.windows.get(&session.key).copied() {
                    Some(own) if same(own, volume) => {}
                    Some(_) => self.change(session, volume),
                    None => {
                        app.original = if app.windows.is_empty() {
                            volume
                        } else {
                            app.original.max(volume)
                        };
                        app.windows.insert(session.key.clone(), volume);
                        self.stale.remove(name);
                    }
                }
            }
        }
        if !lowering
            || ours != Some(false)
            || self.released.contains(&session.key)
            || self.held.len() >= MAX_SESSIONS
            || self.journal.apps.len() >= MAX_SESSIONS
        {
            return;
        }
        let app = self
            .journal
            .apps
            .entry(name.to_string())
            .or_insert_with(|| App {
                original: volume,
                depth: 1.0,
                windows: BTreeMap::new(),
                unmarked: false,
            });
        app.windows.insert(session.key.clone(), volume);
        self.held.insert(
            session.key.clone(),
            Held {
                app: name.to_string(),
                volume,
                ours: false,
            },
        );
    }

    fn deepen(&mut self, floor: f32) {
        for held in self.held.values().filter(|held| !held.ours) {
            if let Some(app) = self.journal.apps.get_mut(&held.app) {
                app.depth = app.depth.min(floor);
            }
        }
    }

    fn holds(&self, name: &str) -> bool {
        self.held.values().any(|held| held.app == name)
    }
}

pub struct Attenuator<M: SessionManager> {
    manager: M,
    own: u32,
    path: Option<PathBuf>,
    ledger: Ledger,
    written: Journal,
    unread: bool,
    resumed: bool,
    blocked: bool,
    touched: BTreeMap<String, Instant>,
    factor: f32,
    target: f32,
    heartbeat: Option<Instant>,
    quiet_since: Instant,
    retry: Duration,
}

impl<M: SessionManager> Attenuator<M> {
    pub fn new(manager: M, own: u32, path: Option<PathBuf>) -> Self {
        let (journal, unread) = match path.as_deref().map(Journal::read) {
            Some(Err(_)) => (Journal::default(), true),
            Some(Ok(journal)) => (journal, false),
            None => (Journal::default(), false),
        };
        Self {
            manager,
            own,
            path,
            written: journal.clone(),
            ledger: Ledger {
                journal,
                ..Ledger::default()
            },
            unread,
            resumed: true,
            blocked: false,
            touched: BTreeMap::new(),
            factor: 1.0,
            target: 1.0,
            heartbeat: None,
            quiet_since: Instant::now(),
            retry: STALE_TICK,
        }
    }

    pub fn ramping(&self) -> bool {
        (self.factor - self.target).abs() > SETTLED
    }

    pub fn blocked(&self) -> bool {
        self.blocked
    }

    fn lowering(&self) -> bool {
        self.target < 1.0 || self.factor < 1.0
    }

    pub fn next_wait(&self) -> Option<Duration> {
        if self.ramping() {
            Some(RAMP_TICK)
        } else if self.lowering() {
            Some(HOLD_TICK)
        } else if self.unread
            || !self.ledger.journal.apps.is_empty()
            || self.ledger.journal != self.written
        {
            Some(self.retry)
        } else {
            None
        }
    }

    fn persist(&mut self, journal: &Journal) -> Result<(), String> {
        if *journal != self.written {
            if let Some(path) = self.path.as_deref() {
                if journal.apps.is_empty() {
                    Journal::forget(path)
                } else {
                    journal.save(path)
                }
                .map_err(|error| {
                    self.blocked = true;
                    error.to_string()
                })?;
            }
            self.written = journal.clone();
        }
        self.blocked = false;
        Ok(())
    }

    fn reread(&mut self) -> Result<(), String> {
        if !self.unread {
            return Ok(());
        }
        if let Some(path) = self.path.as_deref() {
            let journal = Journal::read(path).map_err(|error| {
                self.blocked = true;
                error.to_string()
            })?;
            self.written = journal.clone();
            self.ledger.journal = journal;
        }
        self.unread = false;
        Ok(())
    }

    pub fn recover(&mut self, now: Instant) -> usize {
        self.pass(now).0
    }

    pub fn restore(&mut self, now: Instant) -> usize {
        self.target = 1.0;
        self.factor = 1.0;
        self.pass(now).0
    }

    pub fn update(&mut self, engaged: bool, amount: f32, now: Instant) {
        self.heartbeat = Some(now);
        self.quiet_since = now;
        self.target = if engaged { 1.0 - unit(amount) } else { 1.0 };
    }

    fn advance(&mut self, elapsed: Duration) {
        let ramp = if self.target < self.factor {
            RAMP_DOWN
        } else {
            RAMP_UP
        };
        let stride = elapsed.as_secs_f32() / ramp.as_secs_f32();
        self.factor = if self.target < self.factor {
            (self.factor - stride).max(self.target)
        } else {
            (self.factor + stride).min(self.target)
        };
    }

    pub fn tick(&mut self, now: Instant, elapsed: Duration) -> Result<(), String> {
        if self.target < 1.0
            && self
                .heartbeat
                .is_none_or(|beat| now.saturating_duration_since(beat) > WATCHDOG)
        {
            self.target = 1.0;
        }
        self.advance(elapsed);
        self.pass(now).1
    }

    fn pass(&mut self, now: Instant) -> (usize, Result<(), String>) {
        let mut restored = 0;
        let outcome = self.sweep(now, &mut restored);
        if restored > 0 {
            self.quiet_since = now;
        }
        if !self.lowering() {
            let settling = self
                .ledger
                .journal
                .apps
                .keys()
                .any(|name| !self.ledger.stale.contains(name));
            self.retry = if now.saturating_duration_since(self.quiet_since) >= STALE_WINDOW {
                STALE_SLOW_TICK
            } else if settling {
                SETTLE_TICK
            } else {
                STALE_TICK
            };
        }
        (restored, outcome)
    }

    fn sweep(&mut self, now: Instant, restored: &mut usize) -> Result<(), String> {
        self.reread()?;
        if !self.lowering() && self.ledger.journal.apps.is_empty() {
            self.ledger.released.clear();
            return self.persist(&Journal::default());
        }
        let (sessions, processes) = self.manager.sessions()?;
        let processes = processes.filter(|processes| processes.knows(self.own));
        let lowering = self.target < 1.0;
        let mut next = self.ledger.clone();
        next.notice_closed(&sessions, self.resumed);
        for session in &sessions {
            let ours = match &processes {
                Some(processes) => Some(processes.excluded(session.pid, self.own)),
                None if lowering => None,
                None => Some(true),
            };
            let listed = processes
                .as_ref()
                .is_some_and(|processes| processes.knows(session.pid));
            next.judge(session, ours, lowering && listed);
        }
        next.deepen(self.factor.min(self.target));
        let written = self.persist(&next.journal);
        if lowering {
            written?;
        }
        self.resumed = false;
        self.ledger = next;
        let failure = self.place(now, restored);
        if !self.lowering() {
            self.settle(now);
        }
        let journal = self.ledger.journal.clone();
        let persisted = self.persist(&journal);
        match failure {
            Some(error) => Err(error),
            None => persisted,
        }
    }

    fn place(&mut self, now: Instant, restored: &mut usize) -> Option<String> {
        let mut failure = None;
        let journal = &self.ledger.journal;
        let stale = &mut self.ledger.stale;
        let (manager, touched, step) = (&mut self.manager, &mut self.touched, self.factor);
        self.ledger.held.retain(|key, held| {
            let Some(app) = journal.apps.get(&held.app) else {
                return false;
            };
            let factor = if held.ours { 1.0 } else { step };
            let wanted = lowered_to(app.own(key, held.volume), factor);
            if !same(wanted, held.volume) {
                if let Err(error) = manager.set_volume(key, wanted) {
                    failure.get_or_insert(error);
                    return true;
                }
                held.volume = wanted;
                touched.insert(held.app.clone(), now);
            }
            if factor >= 1.0 {
                stale.remove(&held.app);
                *restored += 1;
            }
            factor < 1.0
        });
        failure
    }

    fn settle(&mut self, now: Instant) {
        self.ledger.released.clear();
        let mut kept = BTreeSet::new();
        for name in self.ledger.journal.apps.keys() {
            let since = *self.touched.entry(name.clone()).or_insert(now);
            if self.ledger.stale.contains(name)
                || self.ledger.holds(name)
                || now.saturating_duration_since(since) < SETTLE
            {
                kept.insert(name.clone());
            }
        }
        self.ledger
            .journal
            .apps
            .retain(|name, _| kept.contains(name));
        self.ledger.stale.retain(|name| kept.contains(name));
        self.touched.retain(|name, _| kept.contains(name));
    }
}

fn app_of(session: &Session) -> &str {
    if session.group.is_empty() {
        &session.key
    } else {
        &session.group
    }
}

#[cfg(test)]
impl Journal {
    pub fn load(path: &Path) -> Self {
        Self::read(path).unwrap_or_default()
    }
}

#[cfg(test)]
impl<M: SessionManager> Attenuator<M> {
    pub fn idle(&self) -> bool {
        self.target >= 1.0 && self.factor >= 1.0 && self.ledger.held.is_empty()
    }

    pub fn manager(&self) -> &M {
        &self.manager
    }

    pub fn journal(&self) -> &Journal {
        &self.ledger.journal
    }

    pub fn factor(&self) -> f32 {
        self.factor
    }
}

#[cfg(test)]
#[path = "attenuation_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "attenuation_mixer_tests.rs"]
mod mixer_tests;
