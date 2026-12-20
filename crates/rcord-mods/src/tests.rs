use super::*;
use base64::Engine;

const VECTORS: &str = include_str!("../../../docs/protocol/rcordmod-vectors.json");
const CLIENT_MANIFEST: &str =
    include_str!("../../../apps/desktop/ui/src/lib/audio/soundManifest.ts");

fn cases() -> Vec<Value> {
    let parsed: Value = serde_json::from_str(VECTORS).expect("vecteurs lisibles");
    parsed["cases"].as_array().expect("liste de cas").clone()
}

fn archive_of(name: &str) -> Vec<u8> {
    let case = cases()
        .into_iter()
        .find(|case| case["name"] == name)
        .unwrap_or_else(|| panic!("cas {name} absent"));
    base64::engine::general_purpose::STANDARD
        .decode(case["archive"].as_str().expect("archive"))
        .expect("base64")
}

fn refused(name: &str) -> &'static str {
    match verify_archive(&archive_of(name)) {
        Ok(_) => panic!("{name} devait être refusé"),
        Err(refusal) => refusal.error.code(),
    }
}

#[test]
fn shared_vectors_match_the_client_verdicts() {
    let all = cases();
    assert!(all.len() >= 40);
    for case in all {
        let name = case["name"].as_str().expect("nom");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(case["archive"].as_str().expect("archive"))
            .expect("base64");
        let verdict = verify_archive(&bytes);
        if case["ok"] == true {
            let verified = verdict.unwrap_or_else(|refusal| panic!("{name} : {refusal}"));
            assert_eq!(verified.manifest.class, case["class"], "{name}");
            assert_eq!(verified.sha256, case["sha256"], "{name}");
            let mut expected: Vec<(String, String, i64)> = case["sounds"]
                .as_array()
                .expect("sons")
                .iter()
                .map(|sound| {
                    (
                        sound["id"].as_str().expect("id").to_owned(),
                        sound["container"].as_str().expect("conteneur").to_owned(),
                        sound["duration_ms"].as_i64().expect("durée"),
                    )
                })
                .collect();
            expected.sort();
            let mut actual: Vec<(String, String, i64)> = verified
                .sounds
                .iter()
                .map(|sound| {
                    (
                        sound.id.clone(),
                        sound.probe.container.label().to_owned(),
                        (sound.probe.duration * 1000.0).round() as i64,
                    )
                })
                .collect();
            actual.sort();
            assert_eq!(actual, expected, "{name}");
            let styles: Vec<&str> = case["styles"]
                .as_array()
                .expect("styles")
                .iter()
                .filter_map(Value::as_str)
                .collect();
            assert_eq!(verified.styles, styles, "{name}");
        } else {
            match verdict {
                Ok(_) => panic!("{name} devait être refusé"),
                Err(refusal) => {
                    assert_eq!(refusal.error.code(), case["code"], "{name} : {refusal}")
                }
            }
        }
    }
}

#[test]
fn zip_slip_paths_are_refused() {
    for name in [
        "zip-slip-parent",
        "zip-slip-absolute",
        "zip-slip-backslash",
        "zip-slip-drive",
    ] {
        assert_eq!(refused(name), "path-invalid", "{name}");
    }
    assert!(path_issue("../a.css"));
    assert!(path_issue("a/../b.css"));
    assert!(path_issue("/a.css"));
    assert!(path_issue("a\\b.css"));
    assert!(path_issue("c:/a.css"));
    assert!(path_issue(".hidden/a.css"));
    assert!(path_issue("a//b.css"));
    assert!(path_issue("a/b/c/d/e.css"));
    assert!(!path_issue("sounds/chat.message.ogg"));
}

#[test]
fn members_are_read_only_by_their_exact_listed_path() {
    let archive = archive_of("theme-with-preview");
    let verified = verify_archive(&archive).expect("thème valide");
    let manifest = read_member(&archive, "manifest.json").expect("manifeste");
    assert_eq!(
        parse_manifest(std::str::from_utf8(&manifest).expect("UTF-8")).expect("manifeste valide"),
        verified.manifest
    );
    for file in &verified.manifest.files {
        let content = read_member(&archive, &file.path).expect("fichier listé");
        assert_eq!(content.len() as u64, file.size, "{}", file.path);
        assert_eq!(sha256_hex(&content), file.sha256, "{}", file.path);
    }
    for absent in [
        "../manifest.json",
        "styles",
        "/manifest.json",
        "MANIFEST.JSON",
        "",
    ] {
        assert_eq!(
            read_member(&archive, absent).map(|_| ()).unwrap_err().error,
            ModError::FileMissing,
            "{absent}"
        );
    }
    assert_eq!(
        read_member(&archive_of("zip-bomb-ratio"), "manifest.json")
            .map(|_| ())
            .unwrap_err()
            .error,
        ModError::Ratio
    );
}

#[test]
fn symlinks_nested_archives_and_duplicates_are_refused() {
    assert_eq!(refused("symlink"), "symlink");
    assert_eq!(refused("nested-by-name"), "nested-archive");
    assert_eq!(refused("nested-by-content"), "nested-archive");
    assert_eq!(refused("duplicate-entry"), "duplicate-entry");
}

#[test]
fn zip_bombs_and_unsupported_archives_are_refused() {
    assert_eq!(refused("zip-bomb-ratio"), "ratio");
    assert_eq!(refused("too-many-entries"), "entry-count");
    assert_eq!(refused("crc-altered"), "zip-invalid");
    assert_eq!(refused("trailing-data"), "zip-invalid");
    assert_eq!(refused("data-descriptor"), "zip-unsupported");
    assert_eq!(refused("encrypted"), "zip-unsupported");
    let huge = vec![0u8; ARCHIVE_MAX_BYTES + 1];
    assert_eq!(
        verify_archive(&huge).map(|_| ()).unwrap_err().error,
        ModError::ArchiveSize
    );
}

#[test]
fn fake_audio_and_overlong_sounds_are_refused() {
    assert_eq!(refused("fake-audio-html"), "audio-format");
    assert_eq!(refused("audio-too-long"), "audio-duration");
    assert_eq!(refused("ring-too-long-elsewhere"), "audio-duration");
    assert_eq!(refused("sound-unknown"), "sound-unknown");
    assert_eq!(refused("sound-wrong-extension"), "type-forbidden");
    let html = b"<!doctype html><script>alert(1)</script>";
    assert_eq!(probe_audio(html).unwrap_err().error, ModError::AudioFormat);
}

#[test]
fn hostile_webm_headers_and_deep_css_are_refused_without_panicking() {
    assert_eq!(refused("webm-doctype-past-header"), "audio-format");
    assert_eq!(refused("webm-duration-past-info"), "audio-format");
    assert_eq!(refused("webm-track-type-past-track"), "audio-format");
    assert_eq!(refused("css-deep-nesting"), "css-syntax");
    assert_eq!(css_issue(&"(".repeat(200_000)), Some("syntax"));
    assert_eq!(css_issue(&"@media screen {".repeat(10_000)), Some("syntax"));
}

#[test]
fn a_proto_sound_key_is_refused_like_any_unknown_sound() {
    assert_eq!(refused("manifest-proto-sound"), "sound-unknown");
}

#[test]
fn a_manifest_nested_too_deep_is_refused_before_its_class() {
    assert_eq!(refused("manifest-deep-json"), "manifest-invalid");
}

#[test]
fn css_import_scripts_and_sensitive_selectors_are_refused() {
    assert_eq!(refused("css-import"), "css-import");
    assert_eq!(refused("css-javascript"), "css-script");
    assert_eq!(refused("css-network-url"), "css-url");
    assert_eq!(refused("css-password-selector"), "css-sensitive");
    assert_eq!(refused("css-expression"), "css-forbidden");
    assert_eq!(css_issue("@import 'x.css';"), Some("import"));
    assert_eq!(
        css_issue("a { background: url(javascript:void) }"),
        Some("script-scheme")
    );
    assert_eq!(
        css_issue("a { background: url(javascript:alert(1)) }"),
        Some("syntax")
    );
    assert_eq!(
        css_issue("input[type=\"password\"] { color: red }"),
        Some("sensitive-selector")
    );
    assert_eq!(
        css_issue("input:not([type=text]) { color: red }"),
        Some("sensitive-selector")
    );
    assert_eq!(css_issue(":root { --rcord-brand: #8b5cf6; }"), None);
    assert_eq!(css_issue("* { display: none !important; }"), None);
}

#[test]
fn protected_zones_and_reserved_z_index_are_refused() {
    assert_eq!(refused("css-protected-target"), "css-protected");
    assert_eq!(refused("css-protected-escaped"), "css-protected");
    assert_eq!(refused("css-reserved-z-index"), "css-protected");
    assert_eq!(refused("css-reserved-custom-property"), "css-protected");
    assert_eq!(
        css_issue("rcord-safe-guard { display: none }"),
        Some("protected")
    );
    assert_eq!(
        css_issue("body:has([data-rcord-protected]) .x { opacity: 0 }"),
        Some("protected")
    );
    assert_eq!(css_issue(".a { z-index: calc(1 + 1); }"), Some("protected"));
    assert_eq!(css_issue(".a { z-index: var(--z-modal); }"), None);
    assert_eq!(css_issue(".a { z-index: 99999; }"), None);
    assert_eq!(css_issue(":root { --x: pow(10, 12); }"), Some("protected"));
}

#[test]
fn invalid_manifests_and_permissions_are_refused() {
    assert_eq!(refused("manifest-missing"), "manifest-missing");
    assert_eq!(refused("manifest-not-json"), "manifest-invalid");
    assert_eq!(refused("manifest-unknown-key"), "manifest-invalid");
    assert_eq!(refused("permission-unknown"), "permission-unknown");
    assert_eq!(refused("permission-on-declarative"), "permission-forbidden");
    assert_eq!(refused("permission-retired"), "permission-unknown");
    assert_eq!(
        refused("plugin-sound-without-permission"),
        "manifest-invalid"
    );
    assert_eq!(
        refused("plugin-style-without-permission"),
        "manifest-invalid"
    );
    assert_eq!(refused("class-unknown"), "class-unknown");
    assert_eq!(refused("hash-mismatch"), "hash-mismatch");
    assert_eq!(refused("file-unlisted"), "file-unlisted");
    assert_eq!(refused("file-missing"), "file-missing");
}

#[test]
fn valid_mods_of_each_class_pass() {
    let pack = verify_archive(&archive_of("soundpack-every-container")).expect("pack valide");
    assert_eq!(pack.sounds.len(), 7);
    let ring = pack
        .sounds
        .iter()
        .find(|sound| sound.id == RING_SOUND_ID)
        .expect("sonnerie");
    assert!(ring.probe.duration > SOUND_MAX_SECONDS && ring.probe.duration <= RING_MAX_SECONDS);
    let theme = verify_archive(&archive_of("theme-with-preview")).expect("thème valide");
    assert_eq!(theme.preview, Some(("preview.png".to_owned(), "image/png")));
    let plugin = verify_archive(&archive_of("plugin-structure")).expect("plugin valide");
    assert_eq!(
        plugin.manifest.permissions,
        vec!["notifications:toast".to_owned()]
    );
    let sounding = verify_archive(&archive_of("plugin-with-sound")).expect("plugin sonore valide");
    assert_eq!(sounding.sounds.len(), 1);
    assert_eq!(
        sounding.manifest.permissions,
        vec!["sounds:override".to_owned(), "commands:register".to_owned()]
    );
    assert_eq!(KNOWN_PERMISSIONS.len(), 12);
    assert!(KNOWN_PERMISSIONS
        .iter()
        .all(|permission| permission.contains(':') && !permission.contains("messages")));
}

#[test]
fn wav_durations_come_from_the_real_bytes() {
    let rate = 8000u32;
    let seconds = 11u32;
    let data = rate * seconds;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&8u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    wav.resize(wav.len() + data as usize, 0x80);
    let probe = probe_audio(&wav).expect("wav lisible");
    assert_eq!(probe.container, AudioContainer::Wav);
    assert!((probe.duration - 11.0).abs() < 1e-9);
    let ids = ["chat.message".to_owned()];
    assert_eq!(
        check_sound(&wav, &ids, "a.wav").unwrap_err().error,
        ModError::AudioDuration
    );
    let ring = [RING_SOUND_ID.to_owned()];
    assert!(check_sound(&wav, &ring, "a.wav").is_ok());
    let mut truncated = wav.clone();
    truncated.truncate(200);
    assert_eq!(
        probe_audio(&truncated).unwrap_err().error,
        ModError::AudioFormat
    );
}

#[test]
fn sound_ids_match_the_client_catalog() {
    let client: Vec<&str> = CLIENT_MANIFEST
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim_start();
            let rest = trimmed.strip_prefix('"')?;
            let end = rest.find('"')?;
            rest[end..].starts_with("\": {").then(|| &rest[..end])
        })
        .collect();
    let mut sorted = client.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, SOUND_IDS.to_vec());
}

#[test]
fn shared_css_vectors_match_the_client_sanitizer() {
    let parsed: Value = serde_json::from_str(VECTORS).expect("vecteurs lisibles");
    let sheets = parsed["css"].as_array().expect("feuilles CSS");
    assert!(sheets.len() >= 50);
    for sheet in sheets {
        let source = sheet["source"].as_str().expect("source");
        assert_eq!(css_issue(source), sheet["kind"].as_str(), "{source}");
    }
}
