use base64::Engine as _;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

pub const SANDBOX_ROUTE: &str = "/plugin-sandbox";
pub const SANDBOX_SCHEME: &str = "rcord-sandbox";
pub const SANDBOX_DESKTOP_ORIGINS: [&str; 2] = [
    "http://rcord-sandbox.localhost",
    "rcord-sandbox://localhost",
];
pub const SANDBOX_WEB_ANCESTORS: &str = "'self'";
pub const SANDBOX_DESKTOP_ANCESTORS: &str =
    "http://tauri.localhost https://tauri.localhost tauri://localhost";
pub const SANDBOX_PERMISSIONS_POLICY: &str = "accelerometer=(), autoplay=(), browsing-topics=(), camera=(), display-capture=(), encrypted-media=(), fullscreen=(), geolocation=(), gyroscope=(), hid=(), idle-detection=(), magnetometer=(), microphone=(), midi=(), payment=(), publickey-credentials-get=(), screen-wake-lock=(), serial=(), usb=(), xr-spatial-tracking=()";
pub const SANDBOX_CACHE_CONTROL: &str = "no-cache";
pub const SANDBOX_MESSAGE_MAX_BYTES: usize = 65_536;

const SANDBOX_SCRIPT_SOURCE: &str = include_str!("plugin_sandbox.js");

pub fn sandbox_script() -> &'static str {
    static SCRIPT: OnceLock<String> = OnceLock::new();
    SCRIPT.get_or_init(|| {
        SANDBOX_SCRIPT_SOURCE
            .replace("\r\n", "\n")
            .replace('\r', "\n")
    })
}

pub fn sandbox_script_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| {
        let digest = Sha256::digest(sandbox_script().as_bytes());
        format!(
            "sha256-{}",
            base64::engine::general_purpose::STANDARD.encode(digest)
        )
    })
}

pub fn sandbox_document() -> &'static str {
    static DOCUMENT: OnceLock<String> = OnceLock::new();
    DOCUMENT.get_or_init(|| {
        format!(
            "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><title>rcord</title></head><body><script>{}</script></body></html>",
            sandbox_script()
        )
    })
}

pub fn sandbox_policy(ancestors: &str) -> String {
    format!(
        "default-src 'none'; script-src '{}' blob:; worker-src blob:; connect-src 'none'; img-src 'none'; media-src 'none'; style-src 'none'; font-src 'none'; frame-src 'none'; manifest-src 'none'; object-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors {ancestors}; sandbox allow-scripts",
        sandbox_script_hash()
    )
}

pub fn sandbox_headers(ancestors: &str) -> [(&'static str, String); 5] {
    [
        ("content-type", "text/html; charset=utf-8".to_string()),
        ("cache-control", SANDBOX_CACHE_CONTROL.to_string()),
        ("content-security-policy", sandbox_policy(ancestors)),
        ("x-content-type-options", "nosniff".to_string()),
        ("permissions-policy", SANDBOX_PERMISSIONS_POLICY.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directive(policy: &str, name: &str) -> Vec<String> {
        policy
            .split(';')
            .map(str::trim)
            .find_map(|entry| {
                entry
                    .strip_prefix(name)
                    .filter(|rest| rest.is_empty() || rest.starts_with(' '))
            })
            .map(|sources| sources.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default()
    }

    #[test]
    fn the_sandbox_policy_denies_every_fetch_and_runs_only_the_hashed_bootstrap() {
        let policy = sandbox_policy(SANDBOX_WEB_ANCESTORS);
        for denied in [
            "default-src",
            "connect-src",
            "img-src",
            "media-src",
            "style-src",
            "font-src",
            "frame-src",
            "manifest-src",
            "object-src",
            "form-action",
            "base-uri",
        ] {
            assert_eq!(directive(&policy, denied), ["'none'"], "{denied}");
        }
        assert_eq!(
            directive(&policy, "script-src"),
            [format!("'{}'", sandbox_script_hash()), "blob:".to_string()]
        );
        assert_eq!(directive(&policy, "worker-src"), ["blob:"]);
        assert_eq!(directive(&policy, "frame-ancestors"), ["'self'"]);
        assert_eq!(directive(&policy, "sandbox"), ["allow-scripts"]);
        assert!(!policy.contains("unsafe"));
        assert!(!policy.contains("allow-same-origin"));
        assert!(!policy.contains("https:"));
        assert!(!policy.contains('*'));
        let desktop = sandbox_policy(SANDBOX_DESKTOP_ANCESTORS);
        assert_eq!(
            directive(&desktop, "frame-ancestors"),
            [
                "http://tauri.localhost",
                "https://tauri.localhost",
                "tauri://localhost"
            ]
        );
        assert_eq!(policy.split("; ").count(), desktop.split("; ").count());
    }

    #[test]
    fn the_bootstrap_hash_matches_the_normalized_script_served_in_the_document() {
        let script = sandbox_script();
        assert!(!script.contains('\r'));
        assert!(!script.to_ascii_lowercase().contains("</script"));
        assert!(!script.contains("<!--"));
        let digest = Sha256::digest(script.as_bytes());
        assert_eq!(
            sandbox_script_hash(),
            format!(
                "sha256-{}",
                base64::engine::general_purpose::STANDARD.encode(digest)
            )
        );
        let document = sandbox_document();
        assert!(document.contains(&format!("<script>{script}</script>")));
        assert_eq!(document.matches("<script").count(), 1);
        assert!(document.starts_with("<!doctype html>"));
    }

    #[test]
    fn the_bootstrap_hardens_every_network_and_storage_entry_point_before_plugin_code() {
        let script = sandbox_script();
        for name in [
            "\"RTCPeerConnection\"",
            "\"webkitRTCPeerConnection\"",
            "\"WebSocket\"",
            "\"EventSource\"",
            "\"fetch\"",
            "\"XMLHttpRequest\"",
            "\"BroadcastChannel\"",
            "\"Worker\"",
            "\"SharedWorker\"",
            "\"WebAssembly\"",
            "\"Notification\"",
            "\"importScripts\"",
            "\"sendBeacon\"",
            "\"WebTransport\"",
            "\"WebSocketStream\"",
        ] {
            assert!(script.contains(name), "{name}");
        }
        let hardened = script.find("harden(window);").expect("frame hardening");
        let listener = script
            .find("window.addEventListener(\"message\"")
            .expect("message listener");
        assert!(hardened < listener);
        let worker_boot = script
            .find("(self.importScripts.bind(self))")
            .expect("worker boot");
        assert!(script[..worker_boot].contains("(${harden.toString()})(self);"));
        assert!(script.contains("configurable: false"));
        assert!(script.contains("Object.freeze"));
        assert!(script.contains("String(scope.origin) !== \"null\""));
        assert!(script.contains("error.name !== \"SecurityError\""));
        assert_eq!(SANDBOX_MESSAGE_MAX_BYTES, 65_536);
        assert!(script.contains("const LIMIT = 65536;"));
    }

    #[test]
    fn the_sandbox_denies_every_powerful_feature_and_names_fixed_desktop_origins() {
        for entry in SANDBOX_PERMISSIONS_POLICY.split(", ") {
            assert!(entry.ends_with("=()"), "{entry}");
        }
        for needed in [
            "camera=()",
            "microphone=()",
            "display-capture=()",
            "geolocation=()",
        ] {
            assert!(SANDBOX_PERMISSIONS_POLICY.contains(needed), "{needed}");
        }
        assert_eq!(
            SANDBOX_DESKTOP_ORIGINS,
            [
                format!("http://{SANDBOX_SCHEME}.localhost"),
                format!("{SANDBOX_SCHEME}://localhost")
            ]
        );
        assert!(SANDBOX_ROUTE.starts_with('/') && !SANDBOX_ROUTE.starts_with("/api/"));
    }

    #[test]
    fn the_desktop_sandbox_headers_only_let_the_application_window_frame_it() {
        let headers = sandbox_headers(SANDBOX_DESKTOP_ANCESTORS);
        let value = |name: &str| {
            headers
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        assert_eq!(value("content-type"), "text/html; charset=utf-8");
        assert_eq!(value("x-content-type-options"), "nosniff");
        assert_eq!(value("permissions-policy"), SANDBOX_PERMISSIONS_POLICY);
        let policy = value("content-security-policy");
        assert_eq!(policy, sandbox_policy(SANDBOX_DESKTOP_ANCESTORS));
        assert_eq!(
            directive(&policy, "frame-ancestors"),
            [
                "http://tauri.localhost",
                "https://tauri.localhost",
                "tauri://localhost"
            ]
        );
        assert_eq!(directive(&policy, "sandbox"), ["allow-scripts"]);
        assert_eq!(directive(&policy, "connect-src"), ["'none'"]);
        assert_eq!(
            directive(&sandbox_policy(SANDBOX_WEB_ANCESTORS), "frame-ancestors"),
            ["'self'"]
        );
    }
}
