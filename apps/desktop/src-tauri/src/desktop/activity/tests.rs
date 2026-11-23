use super::detect::{
    admits, clean_executable, filetime_to_unix_ms, media_app, media_from, publishable,
    running_game, same_report, sanitize_games, ActivityReport, GameSeen, GameTracker, MediaFilter,
    MediaSeen, RawMedia, RegisteredGame, WatcherConfig, REGISTERED_GAMES_MAX,
};
use super::session::{GameSession, SessionPhase, SessionSignal};
use super::system::{process_names, running_apps, Apartment, MediaReader};
use rcord_proto::presence::{validated_activities, ActivityKind};

const NOW: i64 = 1_800_000_000_000;
const FILETIME_UNIX_OFFSET: i64 = 116_444_736_000_000_000;

fn registered(name: &str, executable: &str) -> RegisteredGame {
    RegisteredGame {
        name: name.into(),
        executable: executable.into(),
    }
}

fn sharing() -> WatcherConfig {
    WatcherConfig {
        games: true,
        media: true,
        registered: vec![registered("Elden Ring", "eldenring.exe")],
        filter: MediaFilter::All,
        game_session: true,
        share: true,
        invisible: false,
    }
}

fn spotify(playing: bool, position_ms: i64) -> RawMedia {
    RawMedia {
        source: "Spotify.exe".into(),
        title: "Song 2".into(),
        artist: "Blur".into(),
        album: "Blur".into(),
        playing,
        video: false,
        start_ticks: 0,
        end_ticks: 122_000 * 10_000,
        position_ticks: position_ms * 10_000,
        updated_filetime: (NOW - 1_000) * 10_000 + FILETIME_UNIX_OFFSET,
    }
}

fn seen_game() -> GameSeen {
    GameSeen {
        name: "Elden Ring".into(),
        executable: "eldenring.exe".into(),
        started_at: NOW - 60_000,
    }
}

fn signal(phase: SessionPhase, game: &str) -> Option<SessionSignal> {
    Some(SessionSignal {
        phase,
        game: Some(game.into()),
    })
}

#[test]
fn registered_games_are_cleaned_deduplicated_and_capped() {
    assert_eq!(
        clean_executable(r"C:\Games\ELDEN RING\Game\EldenRing.exe").as_deref(),
        Some("eldenring.exe")
    );
    assert_eq!(clean_executable("eldenring.exe.bak"), None);
    assert_eq!(clean_executable(".exe"), None);
    assert_eq!(clean_executable("evil<script>.exe"), None);
    let kept = sanitize_games(vec![
        registered(" Elden Ring ", "EldenRing.exe"),
        registered("Doublon", "eldenring.exe"),
        registered("", "hades.exe"),
        registered("Sans exécutable", "hades"),
        registered("Hades", r"D:\Steam\Hades\x64\Hades.exe"),
    ]);
    assert_eq!(
        kept,
        vec![
            registered("Elden Ring", "eldenring.exe"),
            registered("Hades", "hades.exe")
        ]
    );
    let many = (0..REGISTERED_GAMES_MAX + 5)
        .map(|index| registered(&format!("Jeu {index}"), &format!("jeu{index}.exe")))
        .collect();
    assert_eq!(sanitize_games(many).len(), REGISTERED_GAMES_MAX);
}

#[test]
fn only_registered_executables_are_recognised() {
    let games = vec![
        registered("Elden Ring", "eldenring.exe"),
        registered("Hades", "hades.exe"),
    ];
    let processes: Vec<String> = ["svchost.exe", "chrome.exe", "HADES.EXE"]
        .into_iter()
        .map(str::to_string)
        .collect();
    assert_eq!(
        running_game(&processes, &games).map(|game| game.name.as_str()),
        Some("Hades")
    );
    let unrelated: Vec<String> = vec!["notepad.exe".into(), "eldenring.exe.bak".into()];
    assert_eq!(running_game(&unrelated, &games), None);
    assert_eq!(running_game(&processes, &[]), None);
    let both: Vec<String> = vec!["hades.exe".into(), "eldenring.exe".into()];
    assert_eq!(
        running_game(&both, &games).map(|game| game.name.as_str()),
        Some("Elden Ring")
    );
}

#[test]
fn a_running_game_keeps_its_start_time_until_it_changes() {
    let elden = registered("Elden Ring", "eldenring.exe");
    let hades = registered("Hades", "hades.exe");
    let mut tracker = GameTracker::default();
    let first = tracker.observe(Some(&elden), NOW).expect("seen");
    assert_eq!(first.started_at, NOW);
    let later = tracker
        .observe(Some(&elden), NOW + 5_000)
        .expect("still seen");
    assert_eq!(later.started_at, NOW);
    let switched = tracker
        .observe(Some(&hades), NOW + 10_000)
        .expect("switched");
    assert_eq!(switched.name, "Hades");
    assert_eq!(switched.started_at, NOW + 10_000);
    assert_eq!(tracker.observe(None, NOW + 15_000), None);
    let again = tracker
        .observe(Some(&elden), NOW + 20_000)
        .expect("relaunched");
    assert_eq!(again.started_at, NOW + 20_000);
}

#[test]
fn the_game_session_starts_lasts_and_ends_with_the_last_registered_game() {
    let mut session = GameSession::default();
    assert_eq!(session.observe(true, None), None);
    assert_eq!(
        session.observe(true, Some("Elden Ring")),
        signal(SessionPhase::Start, "Elden Ring")
    );
    assert_eq!(session.current(), Some("Elden Ring"));
    assert_eq!(session.observe(true, Some("Elden Ring")), None);
    assert_eq!(session.observe(true, Some("Hades")), None);
    assert_eq!(session.current(), Some("Hades"));
    assert_eq!(
        session.observe(true, None),
        signal(SessionPhase::End, "Hades")
    );
    assert_eq!(session.current(), None);
    assert_eq!(session.observe(true, None), None);
}

#[test]
fn turning_the_game_session_off_mid_game_restores_at_once() {
    let mut session = GameSession::default();
    assert_eq!(session.observe(false, Some("Elden Ring")), None);
    assert_eq!(
        session.observe(true, Some("Elden Ring")),
        signal(SessionPhase::Start, "Elden Ring")
    );
    assert_eq!(
        session.observe(false, Some("Elden Ring")),
        signal(SessionPhase::End, "Elden Ring")
    );
    assert_eq!(session.observe(false, Some("Elden Ring")), None);
    assert_eq!(
        session.observe(true, Some("Elden Ring")),
        signal(SessionPhase::Start, "Elden Ring")
    );
}

#[test]
fn spotify_media_becomes_a_listening_activity_with_a_progress_window() {
    let media = media_from(&spotify(true, 30_000), NOW).expect("media");
    assert_eq!(media.app, "Spotify");
    assert_eq!(media.icon, "spotify");
    assert_eq!(media.artist.as_deref(), Some("Blur"));
    assert_eq!(media.started_at, Some(NOW - 1_000 - 30_000));
    assert_eq!(media.ends_at, Some(NOW - 1_000 - 30_000 + 122_000));
    let activities = publishable(Some(&seen_game()), Some(&media), &sharing(), NOW);
    assert_eq!(activities.len(), 2);
    assert_eq!(activities[0].kind, ActivityKind::Playing);
    assert_eq!(activities[0].name, "Elden Ring");
    assert_eq!(activities[0].app_icon_hint.as_deref(), Some("game"));
    assert_eq!(activities[1].kind, ActivityKind::Listening);
    assert_eq!(activities[1].name, "Spotify");
    assert_eq!(activities[1].details.as_deref(), Some("Song 2"));
    assert_eq!(activities[1].state.as_deref(), Some("Blur"));
    assert_eq!(
        validated_activities(&activities, NOW).expect("accepted by the server"),
        activities
    );
    let paused = media_from(&spotify(false, 30_000), NOW).expect("paused media");
    assert_eq!(paused.started_at, None);
    assert_eq!(paused.ends_at, None);
    assert!(publishable(None, Some(&paused), &sharing(), NOW).is_empty());
    let mut clip = spotify(true, 5_000);
    clip.source = "vlc.exe".into();
    clip.video = true;
    let watched = publishable(None, media_from(&clip, NOW).as_ref(), &sharing(), NOW);
    assert_eq!(watched[0].kind, ActivityKind::Watching);
    assert_eq!(watched[0].name, "VLC");
    let mut untitled = spotify(true, 0);
    untitled.title = "  ".into();
    assert_eq!(media_from(&untitled, NOW), None);
}

#[test]
fn a_session_without_a_usable_timeline_never_drifts() {
    let mut live = spotify(true, 0);
    live.source = "Chrome".into();
    live.updated_filetime = 0;
    live.end_ticks = 0;
    let first = media_from(&live, NOW).expect("live media");
    let later = media_from(&live, NOW + 5_000).expect("live media later");
    assert_eq!(first.started_at, None);
    assert_eq!(first.ends_at, None);
    assert_eq!(first, later);
    let report = |media: MediaSeen, now: i64| ActivityReport {
        activities: publishable(None, Some(&media), &sharing(), now),
        media: Some(media),
        game: None,
        session: None,
    };
    assert!(same_report(
        &report(first, NOW),
        &report(later, NOW + 5_000)
    ));
    let mut future = spotify(true, 0);
    future.updated_filetime = (NOW + 60_000) * 10_000 + FILETIME_UNIX_OFFSET;
    assert_eq!(media_from(&future, NOW).expect("media").started_at, None);
}

#[test]
fn activities_the_server_would_refuse_lose_their_times_instead_of_freezing() {
    let marathon = GameSeen {
        started_at: NOW - 8 * 86_400_000,
        ..seen_game()
    };
    let shown = publishable(Some(&marathon), None, &sharing(), NOW);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].started_at, None);
    assert_eq!(validated_activities(&shown, NOW).expect("accepted"), shown);
    let endless = MediaSeen {
        app: "Spotify".into(),
        icon: "spotify".into(),
        title: "Livre audio".into(),
        artist: None,
        album: None,
        playing: true,
        video: false,
        started_at: Some(NOW - 1_000),
        ends_at: Some(NOW + 30 * 3_600_000),
    };
    let listened = publishable(None, Some(&endless), &sharing(), NOW);
    assert_eq!(listened[0].started_at, None);
    assert_eq!(listened[0].ends_at, None);
    assert_eq!(listened[0].details.as_deref(), Some("Livre audio"));
}

#[test]
fn nothing_is_published_when_invisible_unshared_or_filtered() {
    let media = media_from(&spotify(true, 30_000), NOW);
    let invisible = WatcherConfig {
        invisible: true,
        ..sharing()
    };
    assert!(publishable(Some(&seen_game()), media.as_ref(), &invisible, NOW).is_empty());
    let private = WatcherConfig {
        share: false,
        ..sharing()
    };
    assert!(publishable(Some(&seen_game()), media.as_ref(), &private, NOW).is_empty());
    let music_only = WatcherConfig {
        games: false,
        ..sharing()
    };
    let shown = publishable(Some(&seen_game()), media.as_ref(), &music_only, NOW);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].name, "Spotify");
    let games_only = WatcherConfig {
        media: false,
        ..sharing()
    };
    assert_eq!(
        publishable(Some(&seen_game()), media.as_ref(), &games_only, NOW).len(),
        1
    );
    let idle = WatcherConfig {
        games: false,
        media: false,
        game_session: false,
        ..sharing()
    };
    assert!(idle.idle());
    let session_only = WatcherConfig {
        games: false,
        media: false,
        ..sharing()
    };
    assert!(session_only.scans_processes());
    let nothing_registered = WatcherConfig {
        registered: Vec::new(),
        media: false,
        ..sharing()
    };
    assert!(nothing_registered.idle());
}

#[test]
fn media_sources_are_named_and_filtered() {
    for (source, name, icon) in [
        ("Spotify.exe", "Spotify", "spotify"),
        (
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            "Spotify",
            "spotify",
        ),
        (
            "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App",
            "Apple Music",
            "music",
        ),
        (
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
            "Lecteur multimédia",
            "music",
        ),
        ("Chrome", "Google Chrome", "browser"),
        ("MSEdge", "Microsoft Edge", "browser"),
        ("308046B0AF4A39CB", "Firefox", "browser"),
        ("vlc.exe", "VLC", "video"),
        ("foobar2000.exe", "foobar2000", "music"),
    ] {
        assert_eq!(media_app(source), (name.to_string(), icon), "{source}");
        assert!(admits(MediaFilter::All, source));
    }
    assert!(admits(MediaFilter::Spotify, "Spotify.exe"));
    assert!(admits(
        MediaFilter::Spotify,
        "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"
    ));
    assert!(!admits(MediaFilter::Spotify, "Chrome"));
    assert_eq!(filetime_to_unix_ms(FILETIME_UNIX_OFFSET), 0);
    assert_eq!(filetime_to_unix_ms(FILETIME_UNIX_OFFSET + 10_000), 1);
}

#[test]
fn progress_drift_is_not_a_change_but_a_seek_or_a_new_track_is() {
    let report = |raw: RawMedia| {
        let media: Option<MediaSeen> = media_from(&raw, NOW);
        ActivityReport {
            activities: publishable(None, media.as_ref(), &sharing(), NOW),
            media,
            game: None,
            session: None,
        }
    };
    let base = report(spotify(true, 30_000));
    let mut drifted = spotify(true, 31_200);
    drifted.updated_filetime += 10_000_000;
    assert!(same_report(&base, &report(drifted)));
    assert!(!same_report(&base, &report(spotify(true, 60_000))));
    let mut next = spotify(true, 30_000);
    next.title = "Parklife".into();
    assert!(!same_report(&base, &report(next)));
    assert!(!same_report(&base, &report(spotify(false, 30_000))));
    assert!(same_report(
        &ActivityReport::default(),
        &ActivityReport::default()
    ));
}

#[test]
fn the_process_snapshot_and_window_list_run_without_opening_games() {
    let own = std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
        })
        .unwrap_or_default();
    assert!(process_names()
        .iter()
        .any(|name| name.to_lowercase() == own));
    for app in running_apps() {
        assert!(app.executable.ends_with(".exe"), "{app:?}");
        assert!(!app.name.trim().is_empty());
        assert!(app.executable != "explorer.exe");
    }
}

#[test]
fn the_system_media_session_manager_answers_on_a_worker_thread() {
    let outcome = std::thread::spawn(|| {
        let _apartment = Apartment::enter();
        let mut reader = MediaReader::new();
        let first = reader.read(MediaFilter::All).map(|media| media.is_some());
        let again = reader
            .read(MediaFilter::Spotify)
            .map(|media| media.is_some());
        (first, again)
    })
    .join()
    .expect("media thread");
    assert!(outcome.0.is_ok(), "{:?}", outcome.0);
    assert!(outcome.1.is_ok(), "{:?}", outcome.1);
}
