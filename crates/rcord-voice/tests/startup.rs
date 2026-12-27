use rcord_voice::sfu::EGRESS_CAP_WARNING;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const EGRESS_CAP: &str = "RCORD_VOICE_EGRESS_MAX_KBPS";
const READY: &str = "SFU bound";
const START_TIMEOUT: Duration = Duration::from_secs(30);

struct Relay(Child);

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn startup_log(egress_cap: Option<&str>) -> Vec<String> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rcord-voice"));
    command
        .env("RCORD_VOICE_BIND", "127.0.0.1:0")
        .env("RCORD_VOICE_CONTROL_BIND", "127.0.0.1:0")
        .env("RCORD_VOICE_PUBLIC_ADDR", "127.0.0.1:50000")
        .env(
            "RCORD_VOICE_TOKEN_SECRET",
            "0123456789abcdef0123456789abcdef",
        )
        .env("RUST_LOG", "info")
        .env("NO_COLOR", "1")
        .env_remove("RCORD_VOICE_LAYER_MAX_KBPS")
        .env_remove(EGRESS_CAP)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(value) = egress_cap {
        command.env(EGRESS_CAP, value);
    }
    let mut relay = Relay(command.spawn().expect("rcord-voice starts"));
    let output = relay.0.stdout.take().expect("a piped output");
    let (sender, journal) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    let mut seen = Vec::new();
    loop {
        let line = journal
            .recv_timeout(START_TIMEOUT)
            .unwrap_or_else(|failure| panic!("no line with {READY}: {failure}, {seen:?}"));
        let ready = line.contains(READY);
        seen.push(line);
        if ready {
            return seen;
        }
    }
}

#[test]
fn an_egress_cap_is_announced_at_startup_as_experimental_and_not_recommended() {
    let journal = startup_log(Some("40000"));
    let warnings: Vec<&String> = journal
        .iter()
        .filter(|line| line.contains("WARN"))
        .collect();
    assert_eq!(warnings.len(), 1, "{journal:?}");
    for expected in [
        EGRESS_CAP_WARNING,
        EGRESS_CAP,
        "experimental",
        "not recommended",
        "known defects",
        "quality some viewers receive can drop",
    ] {
        assert!(
            warnings[0].contains(expected),
            "{expected:?} is missing from {warnings:?}"
        );
    }
    let ready = journal.last().expect("the ready line");
    assert!(ready.contains("egress_max_kbps=Some(40000)"), "{ready}");
}

#[test]
fn no_egress_cap_starts_without_any_warning() {
    for value in [None, Some(""), Some("  "), Some("0")] {
        let journal = startup_log(value);
        assert!(
            journal.iter().all(|line| !line.contains("WARN")),
            "{value:?}: {journal:?}"
        );
        let ready = journal.last().expect("the ready line");
        assert!(ready.contains("egress_max_kbps=None"), "{value:?}: {ready}");
    }
}

#[test]
fn a_relay_with_its_own_account_receives_every_setting_it_reads_and_no_other() {
    let read: std::collections::BTreeSet<&str> = include_str!("../src/sfu.rs")
        .split('"')
        .filter(|text| {
            text.starts_with("RCORD_")
                && text
                    .chars()
                    .all(|letter| letter.is_ascii_uppercase() || letter == '_')
                && *text != "RCORD_VOICE_"
        })
        .chain(["RUST_LOG"])
        .collect();
    assert!(read.contains("RCORD_VOICE_TOKEN_SECRET"), "{read:?}");
    let copied: std::collections::BTreeSet<&str> = include_str!("../../../deploy/voice-env.sh")
        .lines()
        .skip_while(|line| *line != "NAMES=(")
        .skip(1)
        .take_while(|line| *line != ")")
        .map(str::trim)
        .collect();
    assert_eq!(copied, read, "deploy/voice-env.sh");
    let container: std::collections::BTreeSet<&str> =
        include_str!("../../../deploy/docker/docker-compose.yml")
            .lines()
            .skip_while(|line| !line.contains("/usr/bin/env -i"))
            .skip(1)
            .take_while(|line| !line.contains("/opt/rcord/rcord-voice"))
            .filter_map(|line| line.trim().split_once('='))
            .map(|(name, _)| name)
            .collect();
    assert_eq!(container, read, "deploy/docker/docker-compose.yml");
}
