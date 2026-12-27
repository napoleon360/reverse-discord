use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

const OWN: u32 = 4000;
const TICK: Duration = Duration::from_millis(40);

#[derive(Clone, Default)]
struct FakeSessions {
    volumes: BTreeMap<String, (u32, f32)>,
    processes: Vec<(u32, u32, &'static str)>,
    writes: Vec<(String, f32)>,
    broken: bool,
    refused: Option<String>,
    refusals: u32,
    journal: Option<PathBuf>,
    blind: Vec<String>,
    no_snapshot: bool,
}

impl FakeSessions {
    fn with(sessions: &[(&str, u32, f32)], processes: &[(u32, u32, &'static str)]) -> Self {
        Self {
            volumes: sessions
                .iter()
                .map(|(key, pid, volume)| ((*key).to_string(), (*pid, *volume)))
                .collect(),
            processes: processes.to_vec(),
            writes: Vec::new(),
            broken: false,
            refused: None,
            refusals: 0,
            journal: None,
            blind: Vec::new(),
            no_snapshot: false,
        }
    }

    fn volume(&self, key: &str) -> f32 {
        self.volumes
            .get(key)
            .map(|(_, volume)| *volume)
            .unwrap_or(-1.0)
    }
}

impl SessionManager for FakeSessions {
    fn sessions(&mut self) -> Result<(Vec<Session>, Option<Processes>), String> {
        if self.broken {
            return Err("audio service unavailable".to_string());
        }
        let mut processes = Processes::default();
        for (pid, parent, name) in &self.processes {
            processes.insert(*pid, *parent, name);
        }
        let sessions = self
            .volumes
            .iter()
            .map(|(key, (pid, volume))| Session {
                key: key.clone(),
                group: key.split('#').next().unwrap_or_default().to_string(),
                pid: *pid,
                volume: *volume,
            })
            .collect();
        Ok((sessions, (!self.no_snapshot).then_some(processes)))
    }

    fn set_volume(&mut self, key: &str, volume: f32) -> Result<(), String> {
        if self.refused.as_deref() == Some(key) {
            self.refusals += 1;
            return Err("the audio session refused the change".to_string());
        }
        if let Some(path) = &self.journal {
            let on_disk = Journal::load(path);
            let covered = on_disk
                .apps
                .get(key.split('#').next().unwrap_or_default())
                .is_some_and(|app| {
                    app.windows
                        .get(key)
                        .is_some_and(|own| volume >= lowered_to(*own, app.depth) - EXACT)
                });
            if !covered {
                self.blind.push(key.to_string());
            }
        }
        let entry = self
            .volumes
            .get_mut(key)
            .ok_or_else(|| "session gone".to_string())?;
        entry.1 = volume;
        self.writes.push((key.to_string(), volume));
        Ok(())
    }
}

fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = std::env::temp_dir().join(format!(
        "rcord-attenuation-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    folder.join(JOURNAL_FILE)
}

fn household() -> FakeSessions {
    FakeSessions::with(
        &[
            ("game", 100, 0.8),
            ("music", 200, 0.5),
            ("rcord", OWN, 1.0),
            ("webview-renderer", 4020, 0.9),
            ("edge-browser", 5010, 0.7),
        ],
        &[
            (100, 1, "Game.exe"),
            (200, 1, "Spotify.exe"),
            (OWN, 1, "rcord.exe"),
            (4010, OWN, "msedgewebview2.exe"),
            (4020, 4010, "msedgewebview2.exe"),
            (5000, 1, "explorer.exe"),
            (5010, 5000, "msedgewebview2.exe"),
        ],
    )
}

fn settle<M: SessionManager>(
    attenuator: &mut Attenuator<M>,
    start: Instant,
    ticks: u32,
) -> Instant {
    let mut now = start;
    for _ in 0..ticks {
        now += TICK;
        attenuator
            .tick(now, TICK)
            .expect("the fake manager never fails here");
    }
    now
}

fn rest<M: SessionManager>(attenuator: &mut Attenuator<M>, start: Instant) -> Instant {
    let mut now = start;
    for _ in 0..=SETTLE.as_secs() {
        now += SETTLE_TICK;
        attenuator
            .tick(now, RAMP_TICK)
            .expect("the fake manager never fails here");
    }
    now
}

fn close(left: f32, right: f32) -> bool {
    (left - right).abs() < 0.001
}

#[test]
fn rcord_and_its_own_webview_processes_are_never_lowered() {
    let path = scratch("exclusion");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.6, start);
    settle(&mut attenuator, start, 20);
    let sessions = attenuator.manager();
    assert!(close(sessions.volume("game"), 0.32));
    assert!(close(sessions.volume("music"), 0.2));
    assert!(close(sessions.volume("rcord"), 1.0));
    assert!(close(sessions.volume("webview-renderer"), 0.9));
    assert!(close(sessions.volume("edge-browser"), 0.28));
    assert!(!sessions
        .writes
        .iter()
        .any(|(key, _)| key == "rcord" || key == "webview-renderer"));
    let journal = Journal::load(&path);
    assert_eq!(journal.apps.len(), 3);
    assert!(close(journal.apps["game"].original, 0.8));
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn originals_reach_the_disk_before_the_first_lowering() {
    let path = scratch("journal-first");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 1.0, start);
    attenuator.tick(start + TICK, TICK).expect("first step");
    let journal = Journal::load(&path);
    assert!(close(journal.apps["game"].original, 0.8));
    assert!(close(journal.apps["music"].original, 0.5));
    assert!(attenuator.manager().volume("game") < 0.8);
    let game = &journal.apps["game"];
    assert!(close(game.windows["game"], 0.8));
    assert!(lowered_to(game.windows["game"], game.depth) <= attenuator.manager().volume("game"));
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn every_lowering_step_reaches_the_disk_before_the_volume_changes() {
    let path = scratch("write-ahead");
    let mut sessions = household();
    sessions.journal = Some(path.clone());
    let mut attenuator = Attenuator::new(sessions, OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let now = settle(&mut attenuator, start, 10);
    assert!(close(attenuator.manager().volume("game"), 0.4));
    assert!(attenuator.manager().writes.len() >= 6);
    assert!(
        attenuator.manager().blind.is_empty(),
        "{:?}",
        attenuator.manager().blind
    );
    attenuator.update(false, 0.5, now);
    settle(&mut attenuator, now, 30);
    assert!(close(attenuator.manager().volume("game"), 0.8));
    assert!(
        attenuator.manager().blind.is_empty(),
        "{:?}",
        attenuator.manager().blind
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn volumes_ramp_down_quickly_and_back_up_smoothly() {
    let mut attenuator = Attenuator::new(household(), OWN, None);
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    attenuator.tick(start + TICK, TICK).expect("step");
    let first = attenuator.manager().volume("game");
    assert!(first < 0.8 && first > 0.4, "{first}");
    assert!(attenuator.ramping());
    assert!(attenuator.factor() < 1.0);
    let lowered = settle(&mut attenuator, start + TICK, 10);
    assert!(close(attenuator.manager().volume("game"), 0.4));
    attenuator.update(false, 0.5, lowered);
    attenuator.tick(lowered + TICK, TICK).expect("step");
    let rising = attenuator.manager().volume("game");
    assert!(rising > 0.4 && rising < 0.8, "{rising}");
    settle(&mut attenuator, lowered + TICK, 30);
    assert!(close(attenuator.manager().volume("game"), 0.8));
    assert!(!attenuator.ramping());
    assert!(attenuator.idle());
}

#[test]
fn a_volume_the_user_changes_during_attenuation_is_kept() {
    let path = scratch("user-change");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let now = settle(&mut attenuator, start, 10);
    attenuator
        .manager
        .volumes
        .get_mut("music")
        .expect("music session")
        .1 = 0.9;
    let now = settle(&mut attenuator, now, 3);
    assert!(close(attenuator.manager().volume("music"), 0.9));
    assert!(close(attenuator.journal().apps["music"].original, 0.9));
    attenuator.update(false, 0.5, now);
    let now = settle(&mut attenuator, now, 30);
    assert!(close(attenuator.manager().volume("music"), 0.9));
    assert!(close(attenuator.manager().volume("game"), 0.8));
    rest(&mut attenuator, now);
    assert!(close(attenuator.manager().volume("music"), 0.9));
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn volumes_are_restored_at_the_next_start_after_a_crash() {
    let path = scratch("crash");
    let mut sessions = household();
    {
        let mut attenuator = Attenuator::new(sessions.clone(), OWN, Some(path.clone()));
        let start = Instant::now();
        attenuator.update(true, 0.75, start);
        settle(&mut attenuator, start, 12);
        sessions = attenuator.manager().clone();
    }
    assert!(close(sessions.volume("game"), 0.2));
    assert!(path.exists());
    let mut restarted = Attenuator::new(sessions, OWN, Some(path.clone()));
    assert_eq!(restarted.recover(Instant::now()), 3);
    assert!(close(restarted.manager().volume("game"), 0.8));
    assert!(close(restarted.manager().volume("music"), 0.5));
    assert!(close(restarted.manager().volume("edge-browser"), 0.7));
    rest(&mut restarted, Instant::now());
    assert!(!path.exists());
    assert!(restarted.idle());
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn the_watchdog_restores_volumes_when_the_interface_goes_quiet() {
    let mut attenuator = Attenuator::new(household(), OWN, None);
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let now = settle(&mut attenuator, start, 10);
    assert!(close(attenuator.manager().volume("game"), 0.4));
    let later = now + WATCHDOG + Duration::from_millis(100);
    settle(&mut attenuator, later, 30);
    assert!(close(attenuator.manager().volume("game"), 0.8));
}

#[test]
fn a_restore_at_call_end_puts_back_every_lowered_session() {
    let mut attenuator = Attenuator::new(household(), OWN, None);
    let start = Instant::now();
    attenuator.update(true, 1.0, start);
    let now = settle(&mut attenuator, start, 10);
    assert!(close(attenuator.manager().volume("game"), 0.0));
    assert_eq!(attenuator.restore(now), 3);
    assert!(close(attenuator.manager().volume("game"), 0.8));
    assert!(attenuator.idle());
}

#[test]
fn a_broken_audio_service_neither_lowers_nor_forgets_the_journal() {
    let path = scratch("broken");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let now = settle(&mut attenuator, start, 10);
    attenuator.manager.broken = true;
    attenuator.update(false, 0.5, now);
    assert!(attenuator.tick(now + TICK, TICK).is_err());
    assert_eq!(attenuator.restore(now), 0);
    assert_eq!(Journal::load(&path).apps.len(), 3);
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn a_tampered_journal_is_bounded_and_clamped() {
    let text = format!(
        "{{\"sessions\":{{\"a\":{{\"original\":7.5,\"applied\":-2}},\"\":{{\"original\":0.5,\"applied\":0.5}},\"{}\":{{\"original\":0.5,\"applied\":0.5}}}}}}",
        "k".repeat(MAX_KEY + 1)
    );
    let journal = Journal::from_json(&text);
    assert_eq!(journal.apps.len(), 1);
    assert!(close(journal.apps["a"].original, 1.0));
    assert!(close(journal.apps["a"].depth, 0.0));
    assert!(Journal::from_json("not json").apps.is_empty());
    let text = format!(
        "{{\"apps\":{{\"a\":{{\"original\":7.5,\"depth\":-2,\"windows\":{{\"w\":9,\"\":0.5}}}},\"\":{{\"original\":0.5,\"depth\":0.5}},\"{}\":{{\"original\":0.5,\"depth\":0.5}}}}}}",
        "k".repeat(MAX_KEY + 1)
    );
    let journal = Journal::from_json(&text);
    assert_eq!(journal.apps.len(), 1);
    assert!(close(journal.apps["a"].original, 1.0));
    assert!(close(journal.apps["a"].depth, 0.0));
    assert_eq!(journal.apps["a"].windows.len(), 1);
    assert!(close(journal.apps["a"].windows["w"], 1.0));
}

#[test]
fn process_cycles_do_not_hang_the_exclusion_walk() {
    let mut processes = Processes::default();
    processes.insert(10, 11, "msedgewebview2.exe");
    processes.insert(11, 10, "msedgewebview2.exe");
    assert!(!processes.excluded(10, OWN));
    processes.insert(12, OWN, "MsEdgeWebView2.exe");
    assert!(processes.excluded(12, OWN));
    processes.insert(13, 1, "RCORD.EXE");
    assert!(processes.excluded(13, OWN));
    processes.insert(14, 15, "msedgewebview2.exe");
    processes.insert(15, 16, "msedgewebview2.exe");
    processes.insert(16, 1, "rcord.exe");
    assert!(processes.excluded(14, OWN));
    processes.insert(17, 18, "msedgewebview2.exe");
    processes.insert(18, 1, "Teams.exe");
    assert!(!processes.excluded(17, OWN));
}

#[test]
fn an_application_relaunched_while_lowered_gets_its_original_volume_back() {
    let path = scratch("relaunch");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let now = settle(&mut attenuator, start, 10);
    assert!(close(attenuator.manager().volume("game"), 0.4));
    let left = attenuator.manager().volume("game");
    attenuator.manager.volumes.remove("game");
    attenuator
        .manager
        .volumes
        .insert("game#2".to_string(), (101, left));
    let now = settle(&mut attenuator, now, 3);
    assert!(close(attenuator.manager().volume("game#2"), 0.4));
    attenuator.update(false, 0.5, now);
    let now = settle(&mut attenuator, now, 30);
    assert!(close(attenuator.manager().volume("game#2"), 0.8));
    assert!(close(attenuator.manager().volume("music"), 0.5));
    assert!(attenuator.idle());
    rest(&mut attenuator, now);
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn an_application_closed_while_lowered_is_restored_when_it_comes_back_later() {
    let path = scratch("orphan");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let now = settle(&mut attenuator, start, 10);
    let left = attenuator.manager().volume("game");
    attenuator.manager.volumes.remove("game");
    attenuator.update(false, 0.5, now);
    let now = settle(&mut attenuator, now, 30);
    assert!(attenuator.idle());
    rest(&mut attenuator, now);
    let journal = Journal::load(&path);
    assert_eq!(journal.apps.len(), 1);
    assert!(journal.apps["game"].windows.is_empty());
    let mut sessions = attenuator.manager().clone();
    sessions.volumes.insert("game#3".to_string(), (102, left));
    sessions
        .volumes
        .insert("game-other".to_string(), (103, left));
    let mut restarted = Attenuator::new(sessions, OWN, Some(path.clone()));
    assert_eq!(restarted.recover(Instant::now()), 1);
    assert!(close(restarted.manager().volume("game#3"), 0.8));
    assert!(close(restarted.manager().volume("game-other"), 0.4));
    rest(&mut restarted, Instant::now());
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn a_refused_volume_change_never_leaves_a_session_lowered() {
    let path = scratch("refused");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let now = settle(&mut attenuator, start, 1);
    attenuator.manager.refused = Some("edge-browser".to_string());
    assert!(attenuator.tick(now + TICK, TICK).is_err());
    attenuator.manager.refused = None;
    let now = settle(&mut attenuator, now + TICK, 10);
    assert!(close(attenuator.manager().volume("game"), 0.4));
    assert!(close(attenuator.manager().volume("music"), 0.25));
    assert!(close(attenuator.manager().volume("edge-browser"), 0.35));
    attenuator.update(false, 0.5, now);
    attenuator.manager.refused = Some("game".to_string());
    assert_eq!(attenuator.restore(now), 2);
    assert!(attenuator.journal().apps.contains_key("game"));
    assert!(!attenuator.idle());
    attenuator.manager.refused = None;
    let now = settle(&mut attenuator, now, 3);
    assert!(close(attenuator.manager().volume("game"), 0.8));
    assert!(close(attenuator.manager().volume("music"), 0.5));
    assert!(close(attenuator.manager().volume("edge-browser"), 0.7));
    assert!(attenuator.idle());
    rest(&mut attenuator, now);
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn a_journal_that_cannot_be_written_never_leaves_a_session_lowered() {
    let path = scratch("unwritable");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.25, start);
    let staging = path.with_extension("json.tmp");
    std::fs::create_dir_all(&staging).expect("blocking folder");
    assert!(attenuator.tick(start + TICK, TICK).is_err());
    assert!(attenuator.blocked());
    assert!(close(attenuator.manager().volume("game"), 0.8));
    std::fs::remove_dir_all(&staging).expect("blocking folder removed");
    let now = settle(&mut attenuator, start + TICK, 10);
    assert!(!attenuator.blocked());
    assert!(close(attenuator.manager().volume("game"), 0.6));
    std::fs::create_dir_all(&staging).expect("blocking folder");
    attenuator.update(true, 0.5, now);
    assert!(attenuator.tick(now + TICK, TICK).is_err());
    assert!(attenuator.blocked());
    assert!(close(attenuator.manager().volume("game"), 0.6));
    std::fs::remove_dir_all(&staging).expect("blocking folder removed");
    let now = settle(&mut attenuator, now + TICK, 10);
    assert!(close(attenuator.manager().volume("game"), 0.4));
    assert!(close(attenuator.manager().volume("music"), 0.25));
    attenuator.update(false, 0.5, now);
    let now = settle(&mut attenuator, now, 30);
    assert!(close(attenuator.manager().volume("game"), 0.8));
    assert!(close(attenuator.manager().volume("music"), 0.5));
    assert!(close(attenuator.manager().volume("edge-browser"), 0.7));
    rest(&mut attenuator, now);
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn an_application_reopened_between_calls_is_restored_without_waiting_for_the_next_call() {
    let path = scratch("orphan-poll");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let now = settle(&mut attenuator, start, 10);
    let left = attenuator.manager().volume("game");
    attenuator.manager.volumes.remove("game");
    attenuator.update(false, 0.5, now);
    let now = settle(&mut attenuator, now, 30);
    assert!(attenuator.idle());
    let now = rest(&mut attenuator, now);
    assert_eq!(attenuator.next_wait(), Some(STALE_TICK));
    attenuator
        .manager
        .volumes
        .insert("game#4".to_string(), (104, left));
    attenuator
        .tick(now + STALE_TICK, STALE_TICK)
        .expect("orphan step");
    assert!(close(attenuator.manager().volume("game#4"), 0.8));
    rest(&mut attenuator, now + STALE_TICK);
    assert_eq!(attenuator.next_wait(), None);
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn an_orphan_that_never_comes_back_is_polled_ever_less_often_without_rewriting_the_journal() {
    let path = scratch("orphan-cost");
    let mut attenuator = Attenuator::new(household(), OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let now = settle(&mut attenuator, start, 10);
    let left = attenuator.manager().volume("game");
    attenuator.manager.volumes.remove("game");
    attenuator.update(false, 0.5, now);
    let now = settle(&mut attenuator, now, 30);
    let mut now = rest(&mut attenuator, now);
    assert_eq!(attenuator.next_wait(), Some(STALE_TICK));
    std::fs::remove_file(&path).expect("journal on disk");
    for _ in 0..3 {
        now += STALE_TICK;
        attenuator.tick(now, RAMP_TICK).expect("orphan poll");
        assert_eq!(attenuator.next_wait(), Some(STALE_TICK));
    }
    now += STALE_WINDOW;
    attenuator.tick(now, RAMP_TICK).expect("orphan poll");
    assert_eq!(attenuator.next_wait(), Some(STALE_SLOW_TICK));
    assert!(!path.exists());
    assert_eq!(attenuator.journal().apps.len(), 1);
    attenuator
        .manager
        .volumes
        .insert("game#5".to_string(), (105, left));
    now += STALE_SLOW_TICK;
    attenuator.tick(now, RAMP_TICK).expect("orphan poll");
    assert!(close(attenuator.manager().volume("game#5"), 0.8));
    rest(&mut attenuator, now);
    assert_eq!(attenuator.next_wait(), None);
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn a_session_that_keeps_refusing_is_retried_without_rewriting_the_journal_every_tick() {
    let path = scratch("refusing");
    let mut sessions = household();
    sessions.refused = Some("game".to_string());
    let mut attenuator = Attenuator::new(sessions, OWN, Some(path.clone()));
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    let mut now = start;
    for _ in 0..10 {
        now += TICK;
        assert!(attenuator.tick(now, TICK).is_err());
    }
    assert!(close(attenuator.manager().volume("music"), 0.25));
    assert!(close(attenuator.manager().volume("game"), 0.8));
    assert_eq!(attenuator.manager().refusals, 10);
    std::fs::remove_file(&path).expect("journal on disk");
    let tried = attenuator.manager().refusals;
    for step in 1..=5 {
        let at = now + TICK * step;
        attenuator.update(true, 0.5, at);
        assert!(attenuator.tick(at, TICK).is_err());
    }
    assert_eq!(attenuator.manager().refusals, tried + 5);
    assert!(!path.exists());
    attenuator.manager.refused = None;
    let now = settle(&mut attenuator, now + TICK * 6, 1);
    assert!(close(attenuator.manager().volume("game"), 0.4));
    attenuator.update(false, 0.5, now);
    let now = settle(&mut attenuator, now, 30);
    assert!(close(attenuator.manager().volume("game"), 0.8));
    rest(&mut attenuator, now);
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn a_journal_unreadable_at_start_is_kept_and_used_once_it_can_be_read() {
    let path = scratch("unreadable");
    let mut sessions = household();
    sessions.volumes.insert("game".to_string(), (100, 0.4));
    std::fs::create_dir_all(&path).expect("journal path held by a folder");
    let mut attenuator = Attenuator::new(sessions, OWN, Some(path.clone()));
    assert_eq!(attenuator.recover(Instant::now()), 0);
    let start = Instant::now();
    attenuator.update(true, 0.5, start);
    assert!(attenuator.tick(start + TICK, TICK).is_err());
    assert!(attenuator.blocked());
    assert_eq!(attenuator.next_wait(), Some(RAMP_TICK));
    assert!(close(attenuator.manager().volume("game"), 0.4));
    assert!(close(attenuator.manager().volume("music"), 0.5));
    std::fs::remove_dir_all(&path).expect("folder removed");
    std::fs::write(
        &path,
        "{\"sessions\":{\"game\":{\"original\":0.8,\"applied\":0.4,\"group\":\"game\"}}}",
    )
    .expect("journal of the previous run");
    let now = settle(&mut attenuator, start + TICK, 10);
    assert!(close(Journal::load(&path).apps["game"].original, 0.8));
    attenuator.update(false, 0.5, now);
    let now = settle(&mut attenuator, now, 30);
    assert!(close(attenuator.manager().volume("game"), 0.8));
    assert!(close(attenuator.manager().volume("music"), 0.5));
    rest(&mut attenuator, now);
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}

#[test]
fn one_damaged_journal_entry_does_not_cost_the_others() {
    let journal = Journal::from_json(
        "{\"sessions\":{\"game\":{\"original\":0.8,\"applied\":0.4},\"music\":{\"original\":\"loud\",\"applied\":0.2}}}",
    );
    assert_eq!(journal.apps.len(), 1);
    assert!(close(journal.apps["game"].original, 0.8));
    let path = scratch("damaged");
    std::fs::create_dir_all(path.parent().expect("journal folder")).expect("journal folder");
    let mut bytes =
        b"{\"sessions\":{\"game\":{\"original\":0.8,\"applied\":0.4,\"group\":\"g".to_vec();
    bytes.push(0xFF);
    bytes.extend_from_slice(b"\"}}}");
    std::fs::write(&path, bytes).expect("damaged journal");
    let read = Journal::read(&path).expect("readable bytes");
    assert!(close(read.apps["g\u{fffd}"].windows["game"], 0.8));
    let _ = std::fs::remove_dir_all(path.parent().expect("journal folder"));
}
