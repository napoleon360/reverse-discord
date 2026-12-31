use super::{platform, MAIN_WINDOW};
use crate::identity::VAULT_PREFIX;
use crate::vault::{Kept, Vault, VaultIssue};
use serde::Serialize;
use std::sync::Arc;
use tauri::async_runtime::Mutex;
use tauri::http::HeaderMap;
use tauri::ipc::Request;
use tauri::{State, WebviewWindow};

const PAGE_ORIGINS: [&str; 3] = [
    "http://tauri.localhost",
    "https://tauri.localhost",
    "tauri://localhost",
];

const FETCHED: &str = "tauri-invoke-key";

pub struct SessionVault {
    vault: Arc<Vault>,
    line: Mutex<()>,
}

impl SessionVault {
    pub fn open() -> SessionVault {
        SessionVault {
            vault: Arc::new(Vault::new(platform::vault(), VAULT_PREFIX)),
            line: Mutex::new(()),
        }
    }

    async fn within<T: Send + 'static>(
        &self,
        allowed: bool,
        work: impl FnOnce(&Vault) -> Result<T, VaultIssue> + Send + 'static,
    ) -> Result<T, VaultIssue> {
        if !allowed {
            return Err(VaultIssue::Refused);
        }
        let _turn = self.line.lock().await;
        let vault = Arc::clone(&self.vault);
        tauri::async_runtime::spawn_blocking(move || work(&vault))
            .await
            .map_err(|_| VaultIssue::Unavailable)?
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct VaultState {
    ready: bool,
}

fn admitted(label: &str, headers: &HeaderMap) -> bool {
    let mut origins = headers.get_all("origin").iter();
    let from_the_page = match (origins.next(), origins.next()) {
        (Some(origin), None) => origin
            .to_str()
            .is_ok_and(|origin| PAGE_ORIGINS.contains(&origin)),
        (None, _) => !headers.contains_key(FETCHED),
        _ => false,
    };
    label == MAIN_WINDOW && from_the_page
}

#[tauri::command]
pub async fn vault_state(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
) -> Result<VaultState, VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    vault
        .within(allowed, |vault| {
            Ok(VaultState {
                ready: vault.ready(),
            })
        })
        .await
}

#[tauri::command]
pub async fn vault_read(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
    server: String,
    account: String,
) -> Result<Option<Kept>, VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    vault
        .within(allowed, move |vault| vault.read(&server, &account))
        .await
}

#[tauri::command]
pub async fn vault_adopt(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
    server: String,
    account: String,
    token: String,
) -> Result<Kept, VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    vault
        .within(allowed, move |vault| vault.adopt(&server, &account, &token))
        .await
}

#[tauri::command]
pub async fn vault_store(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
    server: String,
    account: String,
    token: String,
    turn: u64,
) -> Result<Kept, VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    vault
        .within(allowed, move |vault| {
            vault.store(&server, &account, &token, turn)
        })
        .await
}

#[tauri::command]
pub async fn vault_erase(
    window: WebviewWindow,
    request: Request<'_>,
    vault: State<'_, SessionVault>,
    server: String,
    account: String,
) -> Result<(), VaultIssue> {
    let allowed = admitted(window.label(), request.headers());
    vault
        .within(allowed, move |vault| vault.erase(&server, &account))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::http::HeaderValue;

    fn from(origins: &[&'static str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for origin in origins {
            headers.append("origin", HeaderValue::from_static(origin));
        }
        headers
    }

    #[test]
    fn the_vault_answers_only_to_the_page_of_the_main_window() {
        for origin in PAGE_ORIGINS {
            assert!(admitted("main", &from(&[origin])));
            assert!(!admitted("voice-overlay", &from(&[origin])));
            assert!(!admitted("stream-pip", &from(&[origin])));
        }
        for refused in [
            "null",
            "http://rcord-sandbox.localhost",
            "http://tauri.localhost.example.org",
            "http://tauri.localhost:8080",
            "https://example.org",
            "",
        ] {
            assert!(!admitted("main", &from(&[refused])), "{refused}");
        }
        assert!(!admitted(
            "main",
            &from(&["http://tauri.localhost", "https://example.org"])
        ));
    }

    #[test]
    fn the_second_way_of_tauri_stays_open_to_the_page_and_a_fetch_without_origin_does_not() {
        let posted = HeaderMap::new();
        assert!(admitted("main", &posted));
        assert!(!admitted("voice-overlay", &posted));
        assert!(!admitted("stream-pip", &posted));
        let mut fetched = HeaderMap::new();
        fetched.insert("Tauri-Invoke-Key", HeaderValue::from_static("key"));
        assert!(!admitted("main", &fetched));
        fetched.insert(
            "origin",
            HeaderValue::from_static("http://rcord-sandbox.localhost"),
        );
        assert!(!admitted("main", &fetched));
        fetched.insert("origin", HeaderValue::from_static("http://tauri.localhost"));
        assert!(admitted("main", &fetched));
    }
}
