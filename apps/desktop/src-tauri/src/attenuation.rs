use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const JOURNAL_FILE: &str = "attenuation.json";
pub const RAMP_DOWN: Duration = Duration::from_millis(180);
pub const RAMP_UP: Duration = Duration::from_millis(700);
pub const WATCHDOG: Duration = Duration::from_secs(4);
pub const RAMP_TICK: Duration = Duration::from_millis(40);
pub const HOLD_TICK: Duration = Duration::from_millis(400);
pub const ORPHAN_TICK: Duration = Duration::from_secs(5);
pub const USER_TOLERANCE: f32 = 0.02;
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
    pub fn insert(&mut self, pid: u32, parent: u32, executable: &str) {
        self.entries
            .insert(pid, (parent, executable.to_ascii_lowercase()));
    }

    fn executable(&self, pid: u32) -> Option<&str> {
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
    fn sessions(&mut self) -> Result<(Vec<Session>, Processes), String>;
    fn set_volume(&mut self, key: &str, volume: f32) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub original: f32,
    pub applied: f32,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub orphan: bool,
}

fn near(left: f32, right: f32) -> bool {
    (unit(left) - unit(right)).abs() <= USER_TOLERANCE
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Journal {
    pub sessions: BTreeMap<String, Saved>,
}

fn unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

impl Journal {
    pub fn from_json(text: &str) -> Self {
        let parsed: Journal = serde_json::from_str(text).unwrap_or_default();
        Journal {
            sessions: parsed
                .sessions
                .into_iter()
                .filter(|(key, saved)| {
                    !key.is_empty() && key.len() <= MAX_KEY && saved.group.len() <= MAX_KEY
                })
                .take(MAX_SESSIONS)
                .map(|(key, saved)| {
                    (
                        key,
                        Saved {
                            original: unit(saved.original),
                            applied: unit(saved.applied),
                            group: saved.group,
                            orphan: saved.orphan,
                        },
                    )
                })
                .collect(),
        }
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|text| Self::from_json(&text))
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        let staging = path.with_extension("json.tmp");
        std::fs::write(&staging, text)?;
        std::fs::rename(&staging, path)
    }

    pub fn forget(path: &Path) -> std::io::Result<()> {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

pub struct Attenuator<M: SessionManager> {
    manager: M,
    own: u32,
    path: Option<PathBuf>,
    journal: Journal,
    released: BTreeSet<String>,
    factor: f32,
    target: f32,
    heartbeat: Option<Instant>,
}

impl<M: SessionManager> Attenuator<M> {
    pub fn new(manager: M, own: u32, path: Option<PathBuf>) -> Self {
        let journal = path.as_deref().map(Journal::load).unwrap_or_default();
        Self {
            manager,
            own,
            path,
            journal,
            released: BTreeSet::new(),
            factor: 1.0,
            target: 1.0,
            heartbeat: None,
        }
    }

    pub fn idle(&self) -> bool {
        self.target >= 1.0
            && self.factor >= 1.0
            && self.journal.sessions.values().all(|saved| saved.orphan)
    }

    pub fn ramping(&self) -> bool {
        (self.factor - self.target).abs() > SETTLED
    }

    pub fn next_wait(&self) -> Option<Duration> {
        if self.ramping() {
            Some(RAMP_TICK)
        } else if !self.idle() {
            Some(HOLD_TICK)
        } else if self.journal.sessions.is_empty() {
            None
        } else {
            Some(ORPHAN_TICK)
        }
    }

    fn persist(&self) -> Result<(), String> {
        let Some(path) = self.path.as_deref() else {
            return Ok(());
        };
        if self.journal.sessions.is_empty() {
            Journal::forget(path).map_err(|error| error.to_string())
        } else {
            self.journal.save(path).map_err(|error| error.to_string())
        }
    }

    pub fn recover(&mut self) -> usize {
        self.settle(false)
    }

    fn settle(&mut self, strict: bool) -> usize {
        if self.journal.sessions.is_empty() {
            return 0;
        }
        let Ok((sessions, _)) = self.manager.sessions() else {
            return 0;
        };
        let journaled: BTreeSet<String> = self.journal.sessions.keys().cloned().collect();
        let mut claimed = BTreeSet::new();
        let mut kept = BTreeMap::new();
        let mut restored = 0;
        for (key, saved) in std::mem::take(&mut self.journal.sessions) {
            if let Some(session) = sessions.iter().find(|session| session.key == key) {
                if strict && !near(session.volume, saved.applied) {
                    continue;
                }
                if self.manager.set_volume(&key, saved.original).is_ok() {
                    restored += 1;
                } else {
                    kept.insert(key, saved);
                }
                continue;
            }
            let heir = sessions.iter().find(|session| {
                !saved.group.is_empty()
                    && session.group == saved.group
                    && !journaled.contains(&session.key)
                    && !claimed.contains(&session.key)
                    && near(session.volume, saved.applied)
            });
            if let Some(heir) = heir {
                if self.manager.set_volume(&heir.key, saved.original).is_ok() {
                    claimed.insert(heir.key.clone());
                    restored += 1;
                    continue;
                }
            }
            kept.insert(
                key,
                Saved {
                    orphan: true,
                    ..saved
                },
            );
        }
        self.journal.sessions = kept;
        let _ = self.persist();
        restored
    }

    pub fn update(&mut self, engaged: bool, amount: f32, now: Instant) {
        self.heartbeat = Some(now);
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
        if self.target >= 1.0 && self.factor >= 1.0 {
            self.restore();
            return Ok(());
        }
        self.apply()
    }

    fn apply(&mut self) -> Result<(), String> {
        let (sessions, processes) = self.manager.sessions()?;
        let fresh: Vec<Session> = sessions
            .iter()
            .filter(|session| {
                !processes.excluded(session.pid, self.own)
                    && !self.released.contains(&session.key)
                    && !self.journal.sessions.contains_key(&session.key)
                    && self.journal.sessions.len() < MAX_SESSIONS
            })
            .cloned()
            .collect();
        let before = self.journal.clone();
        let present: BTreeSet<&str> = sessions
            .iter()
            .map(|session| session.key.as_str())
            .collect();
        for session in &fresh {
            let volume = unit(session.volume);
            let orphan = self
                .journal
                .sessions
                .iter()
                .find(|(key, saved)| {
                    (saved.orphan || !present.contains(key.as_str()))
                        && !saved.group.is_empty()
                        && saved.group == session.group
                        && near(volume, saved.applied)
                })
                .map(|(key, saved)| (key.clone(), saved.original));
            let original = match orphan {
                Some((key, original)) => {
                    self.journal.sessions.remove(&key);
                    original
                }
                None => volume,
            };
            self.journal.sessions.insert(
                session.key.clone(),
                Saved {
                    original,
                    applied: volume,
                    group: session.group.clone(),
                    orphan: false,
                },
            );
        }
        if !fresh.is_empty() {
            if let Err(error) = self.persist() {
                self.journal = before;
                return Err(error);
            }
        }
        let staged = self.journal.clone();
        let mut changed = false;
        let mut pending = Vec::new();
        for session in sessions {
            let Some(saved) = self.journal.sessions.get(&session.key).cloned() else {
                continue;
            };
            if (unit(session.volume) - saved.applied).abs() > USER_TOLERANCE {
                self.journal.sessions.remove(&session.key);
                self.released.insert(session.key);
                changed = true;
                continue;
            }
            let wanted = unit(saved.original * self.factor);
            if (wanted - saved.applied).abs() > SETTLED {
                self.journal.sessions.insert(
                    session.key.clone(),
                    Saved {
                        applied: wanted,
                        ..saved
                    },
                );
                pending.push((session.key, saved.applied, wanted));
                changed = true;
            }
        }
        if changed {
            if let Err(error) = self.persist() {
                self.journal = staged;
                return Err(error);
            }
        }
        let mut failure = None;
        for (key, previous, wanted) in pending {
            if let Err(error) = self.manager.set_volume(&key, wanted) {
                if let Some(saved) = self.journal.sessions.get_mut(&key) {
                    saved.applied = previous;
                }
                failure.get_or_insert(error);
            }
        }
        match failure {
            Some(error) => {
                let _ = self.persist();
                Err(error)
            }
            None => Ok(()),
        }
    }

    pub fn restore(&mut self) -> usize {
        self.target = 1.0;
        self.factor = 1.0;
        self.released.clear();
        self.settle(true)
    }
}

#[cfg(test)]
impl<M: SessionManager> Attenuator<M> {
    pub fn manager(&self) -> &M {
        &self.manager
    }

    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    pub fn factor(&self) -> f32 {
        self.factor
    }
}

#[cfg(test)]
#[path = "attenuation_tests.rs"]
mod tests;
