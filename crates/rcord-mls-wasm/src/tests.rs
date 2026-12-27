use sha2::{Digest, Sha256};

use crate::VoiceMls;

const MODULE: &[u8] = include_bytes!("../../../apps/desktop/ui/src/lib/mls/rcord_mls_wasm_bg.wasm");
const GLUE: &[u8] = include_bytes!("../../../apps/desktop/ui/src/lib/mls/rcord_mls_wasm.js");
const FINGERPRINT: &str = include_str!("../../../apps/desktop/ui/src/lib/mls/rcord-mls.sha256");

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn recorded(file: &str) -> String {
    FINGERPRINT
        .lines()
        .find_map(|line| {
            let (sum, name) = line.split_once("  ")?;
            (name.trim() == file).then(|| sum.to_owned())
        })
        .expect("fingerprint line")
}

#[test]
fn the_committed_module_and_glue_match_their_recorded_fingerprints() {
    assert_eq!(
        hex(&Sha256::digest(MODULE)),
        recorded("rcord_mls_wasm_bg.wasm")
    );
    assert_eq!(hex(&Sha256::digest(GLUE)), recorded("rcord_mls_wasm.js"));
    assert_eq!(FINGERPRINT.lines().count(), 2);
    assert!(MODULE.starts_with(b"\0asm"));
}

#[test]
fn the_glue_exposes_the_binding_and_carries_no_dynamic_code() {
    let glue = std::str::from_utf8(GLUE).expect("utf-8 glue");
    for name in [
        "VoiceMls",
        "Reply",
        "Senders",
        "initSync",
        "external_sender",
        "proposals",
        "authenticator",
        "signers",
    ] {
        assert!(glue.contains(name), "{name}");
    }
    for forbidden in ["eval(", "new Function", "/*", "export_secret"] {
        assert!(!glue.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn the_binding_founds_a_group_and_hands_out_sender_keys_only() {
    assert!(VoiceMls::open("not a user").is_none());
    let mut session = VoiceMls::open("42").expect("session");
    assert_eq!(session.status(), "waiting");
    assert!(session.senders().is_none());
    assert!(session.key_package().len() > 100);
    assert_eq!(
        session.external_sender("AAAA", "someone-else").verdict(),
        "resync"
    );
    let server = rcord_mls::Delivery::new().expect("delivery");
    let key = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        server.signature_key(),
    );
    assert_eq!(
        session.external_sender(&key, "rcord-voice-ds").verdict(),
        "ok"
    );
    assert_eq!(session.create("not base64!").verdict(), "resync");
    let founded = session.create("AAECAwQFBgcICQoLDA0ODw==");
    assert_eq!(founded.verdict(), "ok");
    assert!(founded.group_info().is_some() && founded.ratchet_tree().is_some());
    assert_eq!(session.status(), "joined");
    assert_eq!(session.epoch(), Some(0));
    assert_eq!(session.members(), vec!["42".to_owned()]);
    assert_eq!(session.authenticator().map(|hex| hex.len()), Some(64));
    let mut senders = session.senders().expect("senders");
    assert_eq!((senders.epoch(), senders.own()), (0, 0));
    assert_eq!(senders.leaves(), vec![0]);
    assert_eq!(senders.users(), vec!["42".to_owned()]);
    assert_eq!(senders.signers().len(), 32);
    assert_eq!(
        base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            senders.signers()
        ),
        session.signature_key()
    );
    assert_eq!(Some(hex(&senders.authenticator())), session.authenticator());
    assert_eq!(senders.take_keys().len(), rcord_mls::SENDER_KEY_BYTES);
    assert!(senders.take_keys().is_empty());
    assert_eq!(
        session
            .commit("AAECAwQFBgcICQoLDA0ODw==", 1, "AAAA")
            .verdict(),
        "resync"
    );
    assert_eq!(
        session
            .commit("ZZECAwQFBgcICQoLDA0ODw==", 1, "AAAA")
            .verdict(),
        "ignored"
    );
}

#[test]
fn a_welcome_the_session_cannot_open_is_reported_as_corrupt() {
    let mut session = VoiceMls::open("42").expect("session");
    assert_eq!(
        session.welcome("AAAA", 1, "AAAA", "AAAA").verdict(),
        "resync"
    );
    let server = rcord_mls::Delivery::new().expect("delivery");
    let key = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        server.signature_key(),
    );
    assert_eq!(
        session.external_sender(&key, "rcord-voice-ds").verdict(),
        "ok"
    );
    assert_eq!(
        session.welcome("AAAA", 1, "AAAA", "AAAA").verdict(),
        "corrupt"
    );
    assert_eq!(
        session.welcome("AAAA", 1, "not base64!", "AAAA").verdict(),
        "resync"
    );
    assert_eq!(session.admission(), None);
    assert_eq!(session.status(), "waiting");
}
