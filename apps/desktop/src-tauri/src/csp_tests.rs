const CONFIG: &str = include_str!("../tauri.conf.json");
const LOCAL_SOURCES: [&str; 4] = [
    "http://localhost:*",
    "http://127.0.0.1:*",
    "ws://localhost:*",
    "ws://127.0.0.1:*",
];
const INTERNAL_SOURCES: [&str; 2] = ["ipc:", "http://ipc.localhost"];

fn directive(policy: &str, name: &str) -> Vec<String> {
    policy
        .split(';')
        .map(str::trim)
        .find_map(|entry| entry.strip_prefix(name))
        .map(|sources| sources.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

fn window_policy() -> String {
    let config: serde_json::Value = serde_json::from_str(CONFIG).expect("tauri.conf.json");
    config["app"]["security"]["csp"]
        .as_str()
        .expect("window content security policy")
        .to_string()
}

#[test]
fn the_window_reaches_servers_over_tls_or_on_this_machine_only() {
    let policy = window_policy();
    for name in ["connect-src", "img-src", "media-src"] {
        let sources = directive(&policy, name);
        assert!(!sources.is_empty(), "{name}");
        for source in &sources {
            let clear = source == "http:" || source == "ws:";
            let local_or_internal = LOCAL_SOURCES.contains(&source.as_str())
                || INTERNAL_SOURCES.contains(&source.as_str());
            assert!(!clear, "{name} allows every {source} address");
            assert!(
                !(source.starts_with("http://") || source.starts_with("ws://"))
                    || local_or_internal,
                "{name} allows {source} in clear"
            );
        }
    }
    let connect = directive(&policy, "connect-src");
    for needed in ["https:", "wss:", "ws://127.0.0.1:*", "http://127.0.0.1:*"] {
        assert!(connect.iter().any(|source| source == needed), "{needed}");
    }
    assert_eq!(
        directive(&policy, "script-src"),
        ["'self'", "'wasm-unsafe-eval'"]
    );
    assert_eq!(directive(&policy, "object-src"), ["'none'"]);
}

#[test]
fn the_window_frames_the_privacy_enhanced_video_player_and_the_plugin_sandbox_only() {
    let policy = window_policy();
    let [web, custom] = rcord_proto::plugins::SANDBOX_DESKTOP_ORIGINS;
    assert_eq!(
        directive(&policy, "frame-src"),
        [rcord_proto::embed::YOUTUBE_EMBED_ORIGIN, web, custom]
    );
    assert!(!policy.contains("unsafe-inline"));
    assert!(!policy.contains("'unsafe-eval'"));
    assert!(!policy.contains("unsafe-hashes"));
    assert_eq!(policy.matches("unsafe").count(), 1);
    assert_eq!(policy.matches("'wasm-unsafe-eval'").count(), 1);
    assert_eq!(directive(&policy, "style-src"), ["'self'"]);
    assert_eq!(directive(&policy, "default-src"), ["'self'"]);
    assert_eq!(policy.matches("youtube").count(), 1);
}

#[test]
fn third_party_activities_stay_on_the_web_client_because_the_window_policy_is_frozen() {
    let policy = window_policy();
    let frames = directive(&policy, "frame-src");
    assert_eq!(frames.len(), 3, "{frames:?}");
    for wide in ["https:", "http:", "*", "data:", "blob:", "'self'", "tauri:"] {
        assert!(!frames.iter().any(|source| source == wide), "{wide}");
    }
    let sandbox = rcord_proto::plugins::SANDBOX_DESKTOP_ORIGINS;
    assert!(frames.iter().all(|source| !source.contains('*')
        && (source.starts_with("https://") || sandbox.contains(&source.as_str()))));
    assert_eq!(
        frames
            .iter()
            .filter(|source| !source.starts_with("https://"))
            .count(),
        sandbox.len()
    );
    assert!(directive(&policy, "child-src").is_empty());
    assert!(!policy.contains("frame-src https: "));
    assert!(!policy.contains("frame-src https:;"));
}
