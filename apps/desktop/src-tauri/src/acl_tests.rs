use super::acl::{ALL, MAIN, OVERLAY};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

fn read(path: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).expect("file")
}

fn granted(file: &str, window: &str) -> BTreeSet<String> {
    let capability: Value = serde_json::from_str(&read(file)).expect("json");
    assert_eq!(capability["windows"], serde_json::json!([window]), "{file}");
    assert!(capability.get("remote").is_none(), "{file}");
    capability["permissions"]
        .as_array()
        .expect("permissions")
        .iter()
        .map(|permission| permission.as_str().expect("name").to_owned())
        .collect()
}

fn commands(granted: &BTreeSet<String>) -> BTreeSet<String> {
    granted
        .iter()
        .filter_map(|permission| permission.strip_prefix("allow-"))
        .map(|name| name.replace('-', "_"))
        .collect()
}

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

fn registered() -> BTreeSet<String> {
    let source = read("src/desktop/mod.rs");
    let start = source.find("generate_handler![").expect("handler") + "generate_handler![".len();
    let end = start + source[start..].find("])").expect("end");
    source[start..end]
        .split(',')
        .map(|entry| {
            entry
                .trim()
                .rsplit("::")
                .next()
                .unwrap_or_default()
                .to_owned()
        })
        .filter(|entry| !entry.is_empty())
        .collect()
}

#[test]
fn each_window_reaches_its_own_commands_and_no_other() {
    let main = granted("capabilities/default.json", "main");
    let overlay = granted("capabilities/overlay.json", "voice-overlay");
    let pip = granted("capabilities/stream-pip.json", "stream-pip");
    assert_eq!(commands(&main), names(MAIN));
    assert_eq!(commands(&overlay), names(OVERLAY));
    assert!(pip.is_empty());
    assert!(names(MAIN).is_disjoint(&names(OVERLAY)));
    let files = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities"))
        .expect("folder")
        .count();
    assert_eq!(files, 3);
}

#[test]
fn a_window_other_than_main_never_reaches_the_vault() {
    for command in OVERLAY {
        assert!(!command.starts_with("vault_"), "{command}");
    }
    assert_eq!(
        MAIN.iter()
            .filter(|name| name.starts_with("vault_"))
            .count(),
        5
    );
}

#[test]
fn every_command_of_the_application_is_declared_once() {
    assert_eq!(names(ALL).len(), ALL.len());
    assert_eq!(registered(), names(ALL));
}
