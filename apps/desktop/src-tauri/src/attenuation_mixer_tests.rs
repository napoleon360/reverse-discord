use super::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

const OWN: u32 = 9000;
const OWN_VIEW: u32 = 9001;
const GAME: &str = "C:\\Games\\game.exe";
const VIEW: &str = "C:\\WebView2\\msedgewebview2.exe";
const DELAYS: [u64; 3] = [2_500, 5_100, 7_500];

struct Window {
    app: String,
    pid: u32,
    volume: f32,
    written_at: Option<Instant>,
}

struct Mixer {
    now: Instant,
    delay: Duration,
    memory: BTreeMap<String, f32>,
    windows: BTreeMap<String, Window>,
    processes: Vec<(u32, u32, String)>,
    opened: u32,
    sets: usize,
    cut: Option<usize>,
    no_snapshot: bool,
}

impl Mixer {
    fn write(&mut self, now: Instant) {
        self.now = now;
        for window in self.windows.values_mut() {
            if window.written_at.is_some_and(|due| due <= now) {
                window.written_at = None;
                self.memory.insert(window.app.clone(), window.volume);
            }
        }
    }

    fn put(&mut self, key: &str, volume: f32) {
        let due = self.now + self.delay;
        let window = self.windows.get_mut(key).expect("an open window");
        window.volume = volume;
        window.written_at = Some(due);
    }
}

#[derive(Clone)]
struct Desk(Rc<RefCell<Mixer>>);

impl Desk {
    fn new(delay: u64) -> Self {
        Self(Rc::new(RefCell::new(Mixer {
            now: Instant::now(),
            delay: Duration::from_millis(delay),
            memory: BTreeMap::new(),
            windows: BTreeMap::new(),
            processes: vec![
                (OWN, 1, "rcord.exe".to_string()),
                (OWN_VIEW, OWN, "msedgewebview2.exe".to_string()),
            ],
            opened: 0,
            sets: 0,
            cut: None,
            no_snapshot: false,
        })))
    }

    fn open_as(&self, app: &str, pid: Option<u32>) -> String {
        let mut mixer = self.0.borrow_mut();
        mixer.opened += 1;
        let key = format!("{app}|{}", mixer.opened);
        let name = app.rsplit('\\').next().unwrap_or(app).to_string();
        let pid = pid.unwrap_or_else(|| {
            let pid = 100 + mixer.opened;
            mixer.processes.push((pid, 1, name));
            pid
        });
        let volume = mixer.memory.get(app).copied().unwrap_or(1.0);
        mixer.windows.insert(
            key.clone(),
            Window {
                app: app.to_string(),
                pid,
                volume,
                written_at: None,
            },
        );
        key
    }

    fn open(&self, app: &str) -> String {
        self.open_as(app, None)
    }

    fn close(&self, key: &str) {
        let mut mixer = self.0.borrow_mut();
        if let Some(window) = mixer.windows.remove(key) {
            mixer.memory.insert(window.app, window.volume);
        }
    }

    fn put(&self, key: &str, volume: f32) {
        self.0.borrow_mut().put(key, volume);
    }

    fn level(&self, key: &str) -> f32 {
        self.0.borrow().windows[key].volume
    }
}

impl SessionManager for Desk {
    fn sessions(&mut self) -> Result<(Vec<Session>, Option<Processes>), String> {
        let mixer = self.0.borrow();
        let mut processes = Processes::default();
        for (pid, parent, name) in &mixer.processes {
            processes.insert(*pid, *parent, name);
        }
        let sessions = mixer
            .windows
            .iter()
            .map(|(key, window)| Session {
                key: key.clone(),
                group: window.app.clone(),
                pid: window.pid,
                volume: window.volume,
            })
            .collect();
        Ok((sessions, (!mixer.no_snapshot).then_some(processes)))
    }

    fn set_volume(&mut self, key: &str, volume: f32) -> Result<(), String> {
        let mut mixer = self.0.borrow_mut();
        if mixer.cut.is_some_and(|cut| mixer.sets >= cut) {
            return Err("rcord was cut here".to_string());
        }
        mixer.sets += 1;
        mixer.put(key, volume);
        Ok(())
    }
}

fn folder(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = std::env::temp_dir().join(format!(
        "rcord-attenuation-mixer-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    folder.join(JOURNAL_FILE)
}

struct Bench {
    desk: Desk,
    path: PathBuf,
    now: Instant,
    engine: Attenuator<Desk>,
    engaged: bool,
    beat: Instant,
}

impl Bench {
    fn new(name: &str, delay: u64) -> Self {
        let desk = Desk::new(delay);
        let path = folder(name);
        let now = desk.0.borrow().now;
        let engine = Attenuator::new(desk.clone(), OWN, Some(path.clone()));
        Self {
            desk,
            path,
            now,
            engine,
            engaged: false,
            beat: now,
        }
    }

    fn game(name: &str, delay: u64) -> (Self, String) {
        let mut bench = Self::new(name, delay);
        let game = bench.desk.open(GAME);
        bench.desk.put(&game, 0.8);
        bench.run(9.0);
        (bench, game)
    }

    fn restart(&mut self) {
        self.engaged = false;
        self.engine = Attenuator::new(self.desk.clone(), OWN, Some(self.path.clone()));
        self.engine.recover(self.now);
    }

    fn step(&mut self, elapsed: Duration) {
        self.now += elapsed;
        self.desk.0.borrow_mut().write(self.now);
        if self.engaged && self.now >= self.beat + Duration::from_secs(1) {
            self.beat = self.now;
            self.engine.update(true, 0.5, self.now);
        }
        let _ = self.engine.tick(self.now, elapsed.min(RAMP_TICK));
    }

    fn say(&mut self, engaged: bool) {
        self.engaged = engaged;
        self.beat = self.now;
        self.engine.update(engaged, 0.5, self.now);
        let _ = self.engine.tick(self.now, Duration::ZERO);
    }

    fn run(&mut self, seconds: f32) {
        let end = self.now + Duration::from_secs_f32(seconds);
        while self.now < end {
            let beat = self.engaged.then_some(Duration::from_secs(1));
            let wait = [self.engine.next_wait(), beat].into_iter().flatten().min();
            match wait {
                Some(wait) if self.now + wait <= end => self.step(wait),
                _ => {
                    self.now = end;
                    self.desk.0.borrow_mut().write(end);
                }
            }
        }
    }

    fn spoken(&mut self, seconds: f32) {
        self.say(true);
        self.run(seconds);
    }

    fn quiet(&mut self, seconds: f32) {
        self.say(false);
        self.run(seconds);
    }

    fn expect(&self, label: &str, wanted: f32, keys: &[&str]) {
        for key in keys {
            let found = self.desk.level(key);
            assert!(
                (found - wanted).abs() < 0.001,
                "{label} ({:?}): {key} is at {found}, {wanted} was expected",
                self.desk.0.borrow().delay
            );
        }
    }

    fn expect_rest(&self, label: &str) {
        assert_eq!(self.engine.next_wait(), None, "{label}: no more wake-ups");
        assert!(!self.path.exists(), "{label}: no file left");
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        if let Some(folder) = self.path.parent() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

#[test]
fn an_application_goes_down_while_someone_speaks_and_comes_back() {
    for delay in DELAYS {
        let (mut bench, game) = Bench::game("plain", delay);
        bench.spoken(1.0);
        bench.expect("lowered by half", 0.4, &[&game]);
        bench.quiet(1.5);
        bench.expect("back after the speech", 0.8, &[&game]);
        for _ in 0..4 {
            bench.spoken(1.5);
            bench.quiet(0.3);
        }
        bench.run(2.0);
        bench.expect("four speeches in a row", 0.8, &[&game]);
        bench.desk.close(&game);
        bench.run(16.0);
        bench.expect_rest("after four speeches");
    }
}

#[test]
fn two_windows_reopened_during_the_same_speech_both_come_back() {
    for delay in DELAYS {
        let (mut bench, game) = Bench::game("reopened-during", delay);
        bench.spoken(1.0);
        bench.desk.close(&game);
        bench.run(1.0);
        let first = bench.desk.open(GAME);
        let second = bench.desk.open(GAME);
        bench.expect(
            "Windows hands the lowered volume over",
            0.4,
            &[&first, &second],
        );
        bench.run(1.0);
        bench.expect("never lowered twice", 0.4, &[&first, &second]);
        bench.quiet(2.0);
        bench.expect("both come back", 0.8, &[&first, &second]);
    }
}

#[test]
fn windows_reopened_long_after_the_speech_all_come_back() {
    for delay in DELAYS {
        let (mut bench, game) = Bench::game("reopened-later", delay);
        bench.spoken(1.0);
        bench.desk.close(&game);
        bench.run(0.5);
        bench.quiet(20.0);
        let first = bench.desk.open(GAME);
        let second = bench.desk.open(GAME);
        bench.expect("opened lowered", 0.4, &[&first, &second]);
        bench.run(6.0);
        let third = bench.desk.open(GAME);
        bench.run(6.0);
        bench.expect("three windows", 0.8, &[&first, &second, &third]);
        for key in [&first, &second, &third] {
            bench.desk.close(key);
        }
        bench.run(16.0);
        bench.expect_rest("once everything is closed");
    }
}

#[test]
fn a_second_window_opened_during_a_long_speech_comes_back_too() {
    for delay in DELAYS {
        let (mut bench, game) = Bench::game("second-window", delay);
        bench.spoken(9.0);
        let second = bench.desk.open(GAME);
        bench.expect("opened lowered", 0.4, &[&second]);
        bench.run(1.0);
        bench.expect("never lowered twice", 0.4, &[&game, &second]);
        bench.quiet(2.0);
        bench.expect("both come back", 0.8, &[&game, &second]);
    }
}

#[test]
fn windows_opened_in_the_seconds_after_the_speech_come_back() {
    for delay in DELAYS {
        let (mut bench, game) = Bench::game("just-after", delay);
        bench.spoken(9.0);
        bench.quiet(1.2);
        for wait in [0.0, 1.0, 2.0, 4.0] {
            bench.run(wait);
            let late = bench.desk.open(GAME);
            bench.run(2.5);
            bench.expect("opened after the speech", 0.8, &[&late, &game]);
            bench.desk.close(&late);
        }
        bench.run(16.0);
        bench.expect_rest("after late windows");
    }
}

#[test]
fn a_journal_locked_at_start_is_used_as_soon_as_it_opens() {
    for delay in DELAYS {
        let (mut bench, game) = Bench::game("locked", delay);
        bench.spoken(1.0);
        let aside = bench.path.with_extension("aside");
        std::fs::rename(&bench.path, &aside).expect("journal moved aside");
        std::fs::create_dir_all(&bench.path).expect("journal path held");
        bench.restart();
        bench.run(1.0);
        bench.expect("still locked", 0.4, &[&game]);
        std::fs::remove_dir(&bench.path).expect("journal path freed");
        std::fs::rename(&aside, &bench.path).expect("journal back");
        bench.run(7.0);
        bench.expect("restored without a new start", 0.8, &[&game]);
        bench.restart();
        bench.run(1.0);
        bench.expect("nothing changes at the next start", 0.8, &[&game]);
    }
}

#[test]
fn a_volume_chosen_by_hand_is_kept_and_given_to_the_next_windows() {
    for delay in DELAYS {
        for chosen in [0.55, 0.4, 0.3, 0.9] {
            let (mut bench, game) = Bench::game("by-hand", delay);
            bench.spoken(9.0);
            bench.desk.put(&game, chosen);
            bench.run(1.5);
            bench.expect("kept during the speech", chosen, &[&game]);
            let second = bench.desk.open(GAME);
            bench.quiet(2.0);
            bench.expect("kept after the speech", chosen, &[&game]);
            bench.expect("given to the next window", chosen, &[&second]);
        }
    }
}

#[test]
fn a_volume_chosen_by_hand_after_the_speech_is_never_raised() {
    for delay in DELAYS {
        for chosen in [0.4, 0.6, 0.79] {
            let (mut bench, game) = Bench::game("after-hand", delay);
            bench.spoken(9.0);
            bench.quiet(3.0);
            bench.desk.put(&game, chosen);
            let second = bench.desk.open(GAME);
            bench.desk.put(&second, chosen);
            bench.run(16.0);
            bench.expect("kept while the entry lives", chosen, &[&game, &second]);
            bench.expect_rest("after a choice by hand");
        }
    }
}

#[test]
fn two_windows_set_apart_keep_their_own_volumes() {
    for delay in DELAYS {
        let (mut bench, loud) = Bench::game("apart", delay);
        bench.desk.put(&loud, 0.9);
        let low = bench.desk.open(GAME);
        bench.desk.put(&low, 0.3);
        bench.run(13.0);
        bench.spoken(9.0);
        bench.expect("first lowered", 0.45, &[&loud]);
        bench.expect("second lowered", 0.15, &[&low]);
        let third = bench.desk.open(GAME);
        bench.quiet(2.0);
        bench.expect("first back", 0.9, &[&loud]);
        bench.expect("second back", 0.3, &[&low]);
        let given = bench.desk.level(&third);
        assert!([0.9, 0.3].iter().any(|own| same(*own, given)), "{given}");
        bench.desk.close(&low);
        bench.run(16.0);
        bench.expect("untouched by the other window", 0.9, &[&loud]);
        bench.expect_rest("after windows set apart");
    }
}

#[test]
fn an_application_killed_while_lowered_comes_back_at_its_volume() {
    for delay in DELAYS {
        let (mut bench, game) = Bench::game("killed", delay);
        bench.spoken(9.0);
        bench.desk.close(&game);
        bench.run(1.0);
        bench.quiet(2.0);
        let second = bench.desk.open(GAME);
        bench.expect("opened lowered", 0.4, &[&second]);
        bench.run(6.0);
        bench.expect("restored", 0.8, &[&second]);
        bench.desk.close(&second);
        bench.run(16.0);
        bench.expect_rest("after a killed application");
    }
}

#[test]
fn rcord_then_the_application_closed_while_lowered_come_back() {
    for delay in DELAYS {
        let (mut bench, game) = Bench::game("both-closed", delay);
        bench.spoken(2.0);
        bench.engine = Attenuator::new(bench.desk.clone(), OWN, None);
        bench.engaged = false;
        bench.desk.close(&game);
        bench.restart();
        bench.run(400.0);
        assert_eq!(bench.engine.next_wait(), Some(STALE_SLOW_TICK));
        let first = bench.desk.open(GAME);
        let second = bench.desk.open(GAME);
        bench.run(61.0);
        bench.expect("restored after both were closed", 0.8, &[&first, &second]);
        bench.run(16.0);
        bench.expect_rest("after both were closed");
    }
}

#[test]
fn a_window_closed_low_beside_one_set_by_hand_is_not_forgotten() {
    for delay in DELAYS {
        let (mut bench, game) = Bench::game("closed-beside", delay);
        let second = bench.desk.open(GAME);
        bench.spoken(9.0);
        bench.desk.put(&game, 0.6);
        bench.run(8.0);
        bench.desk.close(&second);
        bench.quiet(30.0);
        let third = bench.desk.open(GAME);
        bench.expect("opened lowered", 0.4, &[&third]);
        bench.run(6.0);
        bench.expect("given the last choice", 0.6, &[&game, &third]);
        bench.run(16.0);
        bench.expect_rest("after a window closed low");
    }
}

#[test]
fn a_cut_at_any_step_never_leaves_a_reopened_application_lowered() {
    for reopened in [false, true] {
        let mut steps = 0;
        for cut in 0.. {
            let (mut bench, game) = Bench::game("cut", 5_100);
            let done = bench.desk.0.borrow().sets;
            bench.desk.0.borrow_mut().cut = Some(done + cut);
            bench.spoken(1.0);
            bench.quiet(2.0);
            let reached = bench.desk.0.borrow().sets - done;
            if reached < cut {
                break;
            }
            steps += 1;
            let left = bench.desk.level(&game);
            bench.desk.0.borrow_mut().cut = None;
            let keys = if reopened {
                bench.engine = Attenuator::new(bench.desk.clone(), OWN, None);
                bench.desk.close(&game);
                let first = bench.desk.open(GAME);
                vec![first, bench.desk.open(GAME)]
            } else {
                vec![game]
            };
            bench.restart();
            bench.run(2.0);
            for key in &keys {
                let found = bench.desk.level(key);
                assert!(
                    (found - 0.8).abs() < 0.001,
                    "cut after {cut} changes at {left}, reopened {reopened}: {found}"
                );
            }
        }
        assert!(steps >= 12, "{steps} steps were cut");
    }
}

#[test]
fn rcord_never_ends_up_lowered_by_the_shared_webview_volume() {
    for delay in DELAYS {
        let mut bench = Bench::new("webview", delay);
        let other = bench.desk.open(VIEW);
        bench.desk.put(&other, 0.8);
        let ours = bench.desk.open_as(VIEW, Some(OWN_VIEW));
        bench.desk.put(&ours, 1.0);
        bench.run(9.0);
        bench.spoken(9.0);
        bench.expect("the other application goes down", 0.4, &[&other]);
        bench.expect("rcord does not", 1.0, &[&ours]);
        let voice = bench.desk.open_as(VIEW, Some(OWN_VIEW));
        bench.expect("Windows hands the lowered volume to rcord", 0.4, &[&voice]);
        bench.run(1.0);
        bench.expect("rcord is put back at once", 0.8, &[&voice]);
        bench.expect("the other stays down", 0.4, &[&other]);
        bench.run(8.0);
        bench.desk.close(&other);
        bench.quiet(30.0);
        let later = bench.desk.open_as(VIEW, Some(OWN_VIEW));
        bench.expect("lowered again by Windows", 0.4, &[&later]);
        bench.run(6.0);
        bench.expect("put back between two speeches", 0.8, &[&later]);
        bench.expect("untouched", 1.0, &[&ours]);
    }
}

#[test]
fn without_the_list_of_processes_nothing_new_goes_down_and_everything_comes_back() {
    let (mut bench, game) = Bench::game("no-snapshot", 5_100);
    let ours = bench.desk.open_as(VIEW, Some(OWN_VIEW));
    bench.desk.0.borrow_mut().no_snapshot = true;
    bench.spoken(2.0);
    bench.expect("nothing is lowered blindly", 0.8, &[&game]);
    bench.expect("rcord is not lowered", 1.0, &[&ours]);
    bench.desk.0.borrow_mut().no_snapshot = false;
    bench.run(2.0);
    bench.expect("lowered once the list is back", 0.4, &[&game]);
    bench.expect("rcord is still not lowered", 1.0, &[&ours]);
    bench.desk.0.borrow_mut().no_snapshot = true;
    let second = bench.desk.open(GAME);
    bench.desk.put(&second, bench.desk.level(&game));
    bench.quiet(3.0);
    bench.expect("restoring needs no list", 0.8, &[&game, &second]);
}

#[test]
fn a_journal_that_cannot_be_erased_is_tried_again_and_never_undoes_a_choice() {
    let (mut bench, game) = Bench::game("undeletable", 5_100);
    bench.spoken(1.0);
    bench.quiet(2.0);
    std::fs::remove_file(&bench.path).expect("journal on disk");
    std::fs::create_dir_all(bench.path.join("held")).expect("journal path held");
    bench.run(20.0);
    assert!(bench.engine.next_wait().is_some());
    assert!(bench.engine.blocked());
    std::fs::remove_dir_all(&bench.path).expect("journal path freed");
    bench.run(61.0);
    assert!(!bench.engine.blocked());
    bench.expect_rest("once Windows lets go of the file");

    bench.spoken(1.0);
    let kept = std::fs::read(&bench.path).expect("journal of the speech");
    bench.quiet(20.0);
    bench.desk.put(&game, 0.5);
    std::fs::write(&bench.path, kept).expect("journal that was never erased");
    bench.restart();
    bench.run(20.0);
    bench.expect("the choice made since is kept", 0.5, &[&game]);
    bench.expect_rest("after an old journal");
}

#[test]
fn applications_that_share_a_name_or_a_level_are_left_alone() {
    let (mut bench, game) = Bench::game("strangers", 5_100);
    bench.spoken(9.0);
    let left = bench.desk.level(&game);
    bench.desk.close(&game);
    bench.quiet(20.0);
    let namesake = bench.desk.open("D:\\Other\\game.exe");
    bench.desk.put(&namesake, left);
    let stranger = bench.desk.open("C:\\Music\\player.exe");
    bench.desk.put(&stranger, 0.4);
    bench.run(12.0);
    bench.expect("same executable name, another folder", 0.4, &[&namesake]);
    bench.expect("another application", 0.4, &[&stranger]);
    let back = bench.desk.open(GAME);
    bench.run(6.0);
    bench.expect("only the lowered application", 0.8, &[&back]);
}

#[test]
fn a_journal_written_by_the_previous_version_is_read_and_restored() {
    let journal = |key: &str, orphan: bool| {
        serde_json::json!({
            "sessions": {
                key: { "original": 0.8, "applied": 0.4, "group": GAME, "orphan": orphan },
                "C:\\Music\\player.exe|77": {
                    "original": 0.6, "applied": 0.3, "group": "C:\\Music\\player.exe", "orphan": true
                },
            }
        })
        .to_string()
    };
    for (applied, reopened) in [(0.4, false), (0.45, false), (0.4, true)] {
        let mut bench = Bench::new("previous", 5_100);
        let game = bench.desk.open(GAME);
        bench.desk.put(&game, applied);
        let stranger = bench.desk.open("C:\\Games\\other.exe");
        bench.desk.put(&stranger, 0.4);
        std::fs::create_dir_all(bench.path.parent().expect("journal folder"))
            .expect("journal folder");
        std::fs::write(&bench.path, journal(&game, false)).expect("previous journal");
        let keys = if reopened {
            bench.desk.close(&game);
            vec![bench.desk.open(GAME), bench.desk.open(GAME)]
        } else {
            vec![game]
        };
        bench.restart();
        bench.run(2.0);
        for key in &keys {
            bench.expect("restored from the previous journal", 0.8, &[key]);
        }
        bench.expect("a stranger is left alone", 0.4, &[&stranger]);
        bench.run(20.0);
        let player = bench.desk.open("C:\\Music\\player.exe");
        bench.desk.put(&player, 0.3);
        bench.run(6.0);
        bench.expect(
            "an application closed low before the update",
            0.6,
            &[&player],
        );
        bench.run(16.0);
        bench.expect_rest("after a previous journal");
    }
}

#[test]
fn the_previous_version_still_finds_what_it_needs_in_the_journal() {
    let (mut bench, game) = Bench::game("downgrade", 5_100);
    let read = |bench: &Bench| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(&bench.path).expect("journal")).expect("document")
    };
    bench.spoken(1.0);
    let document = read(&bench);
    let saved: Saved =
        serde_json::from_value(document["sessions"][&game].clone()).expect("previous entry");
    assert!(same(saved.original, 0.8));
    assert!(same(saved.applied, bench.desk.level(&game)));
    assert_eq!(saved.group, GAME);
    assert!(!saved.orphan);
    bench.desk.close(&game);
    bench.quiet(20.0);
    let document = read(&bench);
    let saved: Saved =
        serde_json::from_value(document["sessions"][GAME].clone()).expect("previous entry");
    assert!(same(saved.original, 0.8) && (saved.applied - 0.4).abs() < 0.001);
    assert!(saved.orphan);
    assert_eq!(saved.group, GAME);
}
